//! AI-chattens backend.
//!
//!  * `providers.rs` – snakker med Groq og Gemini (og de skjulte Claude/OpenAI/Ollama) og strømmer svaret
//!  * `keys.rs`      – API-nøkler i Windows Credential Manager
//!  * `history.rs`   – samtalene lagres i chat_history.json
//!
//! Svaret sendes bit for bit til chatvinduet gjennom en Tauri `Channel`,
//! slik at teksten dukker opp mens den skrives (streaming).

mod history;
pub mod keys;
pub mod providers;

use crate::settings::SettingsState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{async_runtime::JoinHandle, ipc::Channel, AppHandle, Manager, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    /// "user" eller "assistant"
    pub role: String,
    pub content: String,
}

/// Hendelser som sendes til chatvinduet mens et svar strømmer inn.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChatEvent {
    /// En bit tekst av svaret.
    Delta { text: String },
    /// En bit av tankene (Ollama med tenking på). Vises dempet.
    Thinking { text: String },
    /// Svaret er ferdig. `stop_reason` f.eks. "max_tokens" eller "refusal".
    #[serde(rename_all = "camelCase")]
    Done { stop_reason: Option<String> },
    Error { message: String },
    /// Kilder fra nettsøket.
    Sources { items: Vec<Source> },
    /// Merknad under svaret.
    Note { text: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct Source {
    pub title: String,
    pub url: String,
}

/// Svar som er i gang, så de kan stoppes med "Stopp"-knappen.
#[derive(Default)]
pub struct ChatState {
    running: Mutex<HashMap<String, JoinHandle<()>>>,
}

// ---------- Kommandoer for frontend ----------

/// Start et svar. Returnerer med en gang; teksten kommer via `on_event`.
#[tauri::command]
pub async fn chat_send(
    app: AppHandle,
    request_id: String,
    provider: String,
    model: String,
    messages: Vec<ChatMessage>,
    on_event: Channel<ChatEvent>,
    settings: State<'_, SettingsState>,
) -> Result<(), String> {
    let cfg = settings.get().chat;
    let req = providers::Request {
        provider,
        model,
        messages,
        system: cfg.system_prompt.trim().to_string(),
        claude_effort: cfg.claude_effort.clone(),
        ollama_url: cfg.ollama_url.clone(),
        ollama_think: cfg.ollama_think,
    };

    let id = request_id.clone();
    let app2 = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let ev = on_event.clone();
        let result = providers::stream(req, move |piece| {
            let _ = ev.send(match piece {
                providers::Piece::Text(text) => ChatEvent::Delta { text },
                providers::Piece::Think(text) => ChatEvent::Thinking { text },
                providers::Piece::Sources(list) => ChatEvent::Sources {
                    items: list.into_iter().map(|(title, url)| Source { title, url }).collect(),
                },
                providers::Piece::Note(text) => ChatEvent::Note { text },
            });
        })
        .await;
        let _ = match result {
            Ok(stop_reason) => on_event.send(ChatEvent::Done { stop_reason }),
            Err(message) => on_event.send(ChatEvent::Error { message }),
        };
        app2.state::<ChatState>().running.lock().unwrap().remove(&id);
    });
    app.state::<ChatState>()
        .running
        .lock()
        .unwrap()
        .insert(request_id, task);
    Ok(())
}

/// Stopp et svar som er i gang.
#[tauri::command]
pub fn chat_cancel(request_id: String, state: State<'_, ChatState>) {
    if let Some(task) = state.running.lock().unwrap().remove(&request_id) {
        task.abort();
    }
}

/// Modeller som finnes hos leverandøren (krever nøkkel for Claude/OpenAI).
#[tauri::command]
pub async fn chat_list_models(
    provider: String,
    settings: State<'_, SettingsState>,
) -> Result<Vec<String>, String> {
    let url = settings.get().chat.ollama_url;
    providers::list_models(&provider, &url).await
}

#[derive(Serialize)]
pub struct KeyStatus {
    pub claude: bool,
    pub openai: bool,
    pub groq: bool,
    pub gemini: bool,
    pub github: bool,
}

/// Bare om nøkkelen finnes. Selve nøkkelen sendes aldri tilbake til vinduet.
#[tauri::command]
pub async fn chat_key_status() -> KeyStatus {
    tauri::async_runtime::spawn_blocking(|| KeyStatus {
        claude: keys::get("claude").is_some(),
        openai: keys::get("openai").is_some(),
        groq: keys::get("groq").is_some(),
        gemini: keys::get("gemini").is_some(),
        github: keys::get("github").is_some(),
    })
    .await
    .unwrap_or(KeyStatus {
        claude: false,
        openai: false,
        groq: false,
        gemini: false,
        github: false,
    })
}

#[tauri::command]
pub async fn chat_set_key(provider: String, key: String) -> Result<(), String> {
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err("The key is empty".into());
    }
    tauri::async_runtime::spawn_blocking(move || keys::set(&provider, &key))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn chat_delete_key(provider: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || keys::delete(&provider))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn chat_history_load(app: AppHandle) -> serde_json::Value {
    history::load(&app)
}

#[tauri::command]
pub fn chat_history_save(app: AppHandle, data: serde_json::Value) -> Result<(), String> {
    history::save(&app, &data)
}

/// Tale til tekst med Groq Whisper (samme gratis Groq-nøkkel). Språket finnes automatisk.
#[tauri::command]
pub async fn chat_transcribe(audio: String, mime: String) -> Result<String, String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(audio)
        .map_err(|e| format!("Ugyldig lyd: {e}"))?;
    if bytes.len() < 1000 {
        return Ok(String::new());
    }
    providers::transcribe(bytes, &mime).await
}

/// Åpner en kilde-lenke i standard nettleser.
#[tauri::command]
pub async fn chat_open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.contains('"') {
        return Err("Ugyldig lenke".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe").arg(&url).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}
