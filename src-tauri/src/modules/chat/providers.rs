//! Snakker med de tre AI-leverandørene og strømmer svaret tilbake.
//!
//!  * Claude:  https://api.anthropic.com/v1/messages   (Server-Sent Events)
//!  * OpenAI:  https://api.openai.com/v1/responses     (Server-Sent Events)
//!  * Ollama:  http://localhost:11434/api/chat         (én JSON-linje per bit)
//!  * Groq:    https://api.groq.com/openai/v1/chat/completions (SSE, gratis nøkkel)
//!  * Gemini:  https://generativelanguage.googleapis.com/v1beta (SSE, gratis nøkkel)
//!
//! Fra 0.7.3 viser chatten bare Groq og Gemini; de tre første er skjult.

use super::{keys, ChatMessage};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::time::Duration;

const CLAUDE_URL: &str = "https://api.anthropic.com/v1";
const CLAUDE_VERSION: &str = "2026-10-21";
const OPENAI_URL: &str = "https://api.openai.com/v1";
const GROQ_URL: &str = "https://api.groq.com/openai/v1";
const GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

pub struct Request {
    pub provider: String,
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub system: String,
    pub claude_effort: String,
    pub ollama_url: String,
    /// La Ollama-modeller som qwen3 "tenke" først (tregere).
    pub ollama_think: bool,
}

/// En bit av svaret: selve teksten, eller tankene (bare Ollama med tenking på).
pub enum Piece {
    Text(String),
    Think(String),
    /// Kilder fra nettsøket: (tittel, lenke).
    Sources(Vec<(String, String)>),
    /// Kort merknad under svaret (f.eks. at nettsøket ikke virket).
    Note(String),
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_default()
}

fn key(provider: &str, name: &str) -> Result<String, String> {
    keys::get(provider).ok_or_else(|| {
        format!("Missing API key for {name}. Click ⚙ and paste the key under “API keys”.")
    })
}

/// Strømmer svaret og kaller `on_text` for hver bit. Returnerer stoppgrunn.
pub async fn stream(
    req: Request,
    mut on: impl FnMut(Piece) + Send,
) -> Result<Option<String>, String> {
    if req.model.trim().is_empty() {
        return Err("No model selected. Pick a model in the list above the message box.".into());
    }
    match req.provider.as_str() {
        "claude" => claude(req, move |t| on(Piece::Text(t))).await,
        "openai" => openai(req, move |t| on(Piece::Text(t))).await,
        "groq" => groq(req, &mut on).await,
        "gemini" => gemini(req, &mut on).await,
        "ollama" => {
            let think = req.ollama_think;
            match ollama(&req, think, &mut on).await {
                // Modellen kan ikke tenke (f.eks. llama3): prøv igjen uten.
                Err(e) if think && e.to_lowercase().contains("think") => ollama(&req, false, &mut on).await,
                r => r,
            }
        }
        other => Err(format!("Unknown provider: {other}")),
    }
}

// ---------------- Claude ----------------

/// Nyere Claude-modeller som forstår `effort` og 64k-svar.
fn claude_is_new(model: &str) -> bool {
    ["claude-opus-5", "claude-sonnet-5", "claude-haiku-5", "claude-fable-5", "claude-mythos-5", "claude-opus-4-7", "claude-opus-4-8"]
        .iter()
        .any(|p| model.starts_with(p))
}

/// Modeller der Claude automatisk prøver en annen modell hvis den avslår.
fn claude_has_fallback(model: &str) -> bool {
    ["claude-opus-5-5", "claude-opus-5", "claude-sonnet-5-5", "claude-fable-5-1", "claude-fable-5-2"]
        .iter()
        .any(|m| model == *m)
}

async fn claude(req: Request, mut on_text: impl FnMut(String) + Send) -> Result<Option<String>, String> {
    let api_key = key("claude", "Claude")?;
    let messages: Vec<Value> = req
        .messages
        .iter()
        .map(|m| json!({ "role": m.role, "content": m.content }))
        .collect();
    let new = claude_is_new(&req.model);
    let mut body = json!({
        "model": req.model,
        "max_tokens": if new { 64000 } else { 8192 },
        "stream": true,
        "messages": messages,
    });
    if !req.system.is_empty() {
        body["system"] = json!(req.system);
    }
    if new && ["low", "medium", "high"].contains(&req.claude_effort.as_str()) {
        body["output_config"] = json!({ "effort": req.claude_effort });
    }
    let mut http = client()
        .post(format!("{CLAUDE_URL}/messages"))
        .header("x-api-key", api_key)
        .header("anthropic-version", CLAUDE_VERSION)
        .header("content-type", "application/json");
    if claude_has_fallback(&req.model) {
        body["fallbacks"] = json!("default");
        http = http.header("anthropic-beta", "server-side-fallback-2026-07-01");
    }
    let resp = http.json(&body).send().await.map_err(net_err)?;
    let resp = check_status(resp, "Claude").await?;

    let mut stop = None;
    read_sse(resp, |data| {
        let v: Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };
        match v["type"].as_str() {
            Some("content_block_delta") => {
                if v["delta"]["type"] == "text_delta" {
                    if let Some(t) = v["delta"]["text"].as_str() {
                        on_text(t.to_string());
                    }
                }
            }
            Some("message_delta") => {
                if let Some(r) = v["delta"]["stop_reason"].as_str() {
                    stop = Some(r.to_string());
                }
            }
            Some("error") => {
                return Err(format!("Claude: {}", v["error"]["message"].as_str().unwrap_or("ukjent feil")));
            }
            _ => {}
        }
        Ok(())
    })
    .await?;
    Ok(stop)
}

// ---------------- OpenAI ----------------

async fn openai(req: Request, mut on_text: impl FnMut(String) + Send) -> Result<Option<String>, String> {
    let api_key = key("openai", "OpenAI")?;
    let input: Vec<Value> = req
        .messages
        .iter()
        .map(|m| json!({ "role": m.role, "content": m.content }))
        .collect();
    let mut body = json!({
        "model": req.model,
        "stream": true,
        "store": false,
        "input": input,
    });
    if !req.system.is_empty() {
        body["instructions"] = json!(req.system);
    }
    let resp = client()
        .post(format!("{OPENAI_URL}/responses"))
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .map_err(net_err)?;
    let resp = check_status(resp, "OpenAI").await?;

    let mut stop = None;
    read_sse(resp, |data| {
        let v: Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };
        match v["type"].as_str() {
            Some("response.output_text.delta") => {
                if let Some(t) = v["delta"].as_str() {
                    on_text(t.to_string());
                }
            }
            Some("response.incomplete") => {
                stop = v["response"]["incomplete_details"]["reason"]
                    .as_str()
                    .map(|r| if r == "max_output_tokens" { "max_tokens".into() } else { r.to_string() });
            }
            Some("response.refusal.delta") => {
                if let Some(t) = v["delta"].as_str() {
                    on_text(t.to_string());
                }
            }
            Some("response.failed") => {
                return Err(format!(
                    "OpenAI: {}",
                    v["response"]["error"]["message"].as_str().unwrap_or("svaret feilet")
                ));
            }
            Some("error") => {
                return Err(format!("OpenAI: {}", v["message"].as_str().unwrap_or("ukjent feil")));
            }
            _ => {}
        }
        Ok(())
    })
    .await?;
    Ok(stop)
}

// ---------------- Groq (OpenAI-kompatibel) ----------------

/// Modeller hos Groq som kan søke på nettet (innebygd "browser_search").
pub fn groq_can_search(model: &str) -> bool {
    model.contains("gpt-oss")
}

/// Groq sitt gratisnivå tillater ca. 8000 tokens i minuttet for gpt-oss (desember 2026),
/// og hele forespørselen (samtale + nettsøk + plass til svaret) må få plass. Derfor sendes
/// bare de siste meldingene, og vi prøver igjen med mindre hvis Groq svarer 413.
const GROQ_MAX_ANSWER: u32 = 3000;

async fn groq(req: Request, on: &mut (impl FnMut(Piece) + Send)) -> Result<Option<String>, String> {
    let api_key = key("groq", "Groq")?;
    let can_search = groq_can_search(&req.model);
    if !can_search {
        on(Piece::Note(format!("{} can't search the web. Pick a gpt-oss model for web search.", req.model)));
    }
    // (nettsøk, tokens til samtalen). Prøves i rekkefølge ved 413/429.
    let mut steps: Vec<(bool, usize)> = Vec::new();
    if can_search {
        steps.push((true, 1500));
        steps.push((true, 500));
    }
    steps.push((false, 3500));
    steps.push((false, 800));

    let mut last_err = String::new();
    let mut i = 0;
    while i < steps.len() {
        let (search, budget) = steps[i];
        let mut r = groq_once(&req, &api_key, search, true, budget, on).await;
        // Noen ganger godtas ikke strømming sammen med nettsøk: prøv uten strømming.
        if search && matches!(&r, Err(e) if e.starts_with("Groq svarte 400")) {
            r = groq_once(&req, &api_key, true, false, budget, on).await;
        }
        match r {
            Ok(stop) => {
                if i > 0 {
                    let mut why = Vec::new();
                    if can_search && !search {
                        why.push("without web search");
                    }
                    if trimmed(&req.messages, budget) {
                        why.push("with only the latest messages");
                    }
                    if !why.is_empty() {
                        on(Piece::Note(format!(
                            "Groq's free limit was reached, so this reply was made {}.",
                            why.join(" and ")
                        )));
                    }
                }
                return Ok(stop);
            }
            Err(e) if e.starts_with("Groq svarte 413") || e.starts_with("Groq svarte 429") => {
                let rate = e.starts_with("Groq svarte 429");
                last_err = e;
                // 429 med nettsøk: hopp rett til uten nettsøk.
                if rate && search {
                    while i < steps.len() && steps[i].0 {
                        i += 1;
                    }
                    continue;
                }
                i += 1;
            }
            Err(e) if search && e.starts_with("Groq svarte") => {
                last_err = e;
                while i < steps.len() && steps[i].0 {
                    i += 1;
                }
            }
            Err(e) => return Err(e),
        }
    }
    if last_err.starts_with("Groq svarte 429") {
        Err("Groq sin gratisgrense er brukt opp for akkurat nå (ca. 30 spørsmål og 8000 tokens i minuttet). \
             Vent et minutt og prøv igjen, eller bytt til Gemini."
            .into())
    } else {
        Err("Samtalen ble for stor for Groq sin gratisgrense. Start en ny fane (Ctrl + T) og spør der, \
             eller vent et minutt og prøv igjen."
            .into())
    }
}

/// Grovt anslag: ca. 3,5 tegn per token.
fn est_tokens(s: &str) -> usize {
    s.chars().count() * 2 / 7 + 4
}

/// Om noen meldinger må utelates for å holde seg under `budget`.
fn trimmed(msgs: &[super::ChatMessage], budget: usize) -> bool {
    recent(msgs, budget).len() < msgs.len()
}

/// De siste meldingene som får plass innenfor `budget` tokens. Den siste meldingen
/// (spørsmålet ditt) tas alltid med, og kortes ned hvis den alene er for lang.
fn recent(msgs: &[super::ChatMessage], budget: usize) -> Vec<Value> {
    let clean = |t: &str| {
        // Fjern Groq sine kildemerker (【1†L5-L9】) fra gamle svar.
        let mut out = String::with_capacity(t.len());
        let mut skip = false;
        for c in t.chars() {
            match c {
                '【' => skip = true,
                '】' if skip => skip = false,
                _ if !skip => out.push(c),
                _ => {}
            }
        }
        out
    };
    let mut out: Vec<Value> = Vec::new();
    let mut used = 0;
    for (k, m) in msgs.iter().rev().enumerate() {
        let mut text = clean(&m.content);
        let t = est_tokens(&text);
        if k == 0 {
            if t > budget {
                let keep = budget * 7 / 2;
                text = text.chars().take(keep).collect::<String>() + " …";
            }
        } else if used + t > budget {
            break;
        }
        used += est_tokens(&text);
        out.push(json!({ "role": m.role, "content": text }));
    }
    out.reverse();
    // Samtalen må starte med en melding fra deg.
    while out.len() > 1 && out[0]["role"] != "user" {
        out.remove(0);
    }
    out
}

/// Henter kilder (tittel + lenke) fra Groq sine `executed_tools`.
fn groq_sources(tools: &Value, out: &mut Vec<(String, String)>) {
    for t in tools.as_array().into_iter().flatten() {
        for r in t["search_results"]["results"].as_array().into_iter().flatten() {
            if let Some(url) = r["url"].as_str() {
                let title = r["title"].as_str().unwrap_or(url).to_string();
                out.push((title, url.to_string()));
            }
        }
    }
}

async fn groq_once(
    req: &Request,
    api_key: &str,
    search: bool,
    stream: bool,
    budget: usize,
    on: &mut (impl FnMut(Piece) + Send),
) -> Result<Option<String>, String> {
    let mut messages: Vec<Value> = Vec::new();
    let system = system_with_search(&req.system, search);
    if !system.is_empty() {
        messages.push(json!({ "role": "system", "content": system }));
    }
    messages.extend(recent(&req.messages, budget));
    let mut body = json!({
        "model": req.model,
        "messages": messages,
        "stream": stream,
        // Groq regner plassen til svaret med i grensen, så hold den nede.
        "max_completion_tokens": GROQ_MAX_ANSWER,
    });
    // gpt-oss tenker litt før svaret; "low" holder det raskt (også med nettsøk).
    if groq_can_search(&req.model) {
        body["reasoning_effort"] = json!("low");
    }
    if search {
        body["tools"] = json!([{ "type": "browser_search" }]);
        body["tool_choice"] = json!("required");
    }
    let resp = client()
        .post(format!("{GROQ_URL}/chat/completions"))
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .map_err(net_err)?;
    let resp = check_status(resp, "Groq").await?;

    let mut sources: Vec<(String, String)> = Vec::new();
    let mut stop = None;
    if !stream {
        let v: Value = resp.json().await.map_err(|e| e.to_string())?;
        let c = &v["choices"][0];
        if let Some(t) = c["message"]["reasoning"].as_str() {
            if !t.is_empty() {
                on(Piece::Think(t.to_string()));
            }
        }
        if let Some(t) = c["message"]["content"].as_str() {
            on(Piece::Text(t.to_string()));
        }
        groq_sources(&c["message"]["executed_tools"], &mut sources);
        stop = c["finish_reason"].as_str().map(|r| if r == "length" { "max_tokens".into() } else { r.to_string() });
    } else {
        read_sse(resp, |data| {
            let v: Value = match serde_json::from_str(data) {
                Ok(v) => v,
                Err(_) => return Ok(()),
            };
            if let Some(e) = v["error"]["message"].as_str() {
                return Err(format!("Groq: {e}"));
            }
            let c = &v["choices"][0];
            if let Some(t) = c["delta"]["reasoning"].as_str() {
                if !t.is_empty() {
                    on(Piece::Think(t.to_string()));
                }
            }
            if let Some(t) = c["delta"]["content"].as_str() {
                if !t.is_empty() {
                    on(Piece::Text(t.to_string()));
                }
            }
            groq_sources(&c["delta"]["executed_tools"], &mut sources);
            if let Some(r) = c["finish_reason"].as_str() {
                stop = Some(if r == "length" { "max_tokens".into() } else { r.to_string() });
            }
            Ok(())
        })
        .await?;
    }
    send_sources(sources, on);
    Ok(stop)
}

fn send_sources(mut list: Vec<(String, String)>, on: &mut (impl FnMut(Piece) + Send)) {
    let mut seen = std::collections::HashSet::new();
    list.retain(|(_, u)| (u.starts_with("https://") || u.starts_with("http://")) && seen.insert(u.clone()));
    list.truncate(8);
    if !list.is_empty() {
        on(Piece::Sources(list));
    }
}

/// Dagens dato (UTC) som "2026-12-09", så AI-en vet hva "nå" er.
fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0) as i64;
    // Kalenderdato fra antall dager siden 1970 (Howard Hinnant sin metode).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// Legger til at AI-en alltid skal sjekke nettet før den svarer.
fn system_with_search(system: &str, search: bool) -> String {
    let date = today();
    let extra = if search {
        format!(
            "Dagens dato er {date}. Søk alltid på nettet etter oppdatert og korrekt informasjon før du svarer, \
             også når du tror du vet svaret. Bruk det du finner, og si fra hvis kildene er uenige eller usikre."
        )
    } else {
        format!("Dagens dato er {date}.")
    };
    if system.trim().is_empty() { extra } else { format!("{}\n\n{extra}", system.trim()) }
}

/// Tale til tekst (Groq Whisper). Returnerer teksten.
pub async fn transcribe(audio: Vec<u8>, mime: &str) -> Result<String, String> {
    transcribe_with(audio, mime, None).await
}

static STT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Hvilken talegjenkjenning som brukes: "auto", "openai", "groq" eller "gemini".
pub fn set_stt(pref: &str) {
    *STT.lock().unwrap() = pref.to_string();
}

/// Som `transcribe`, men med et hint om ord som kan dukke opp (stavemåte).
/// Rekkefølge i "auto": OpenAI (best på norsk aksent) → Groq Whisper → Gemini.
pub async fn transcribe_with(audio: Vec<u8>, mime: &str, prompt: Option<&str>) -> Result<String, String> {
    let pref = STT.lock().unwrap().clone();
    let order: &[&str] = match pref.as_str() {
        "openai" => &["openai", "groq", "gemini"],
        "groq" => &["groq", "openai", "gemini"],
        "gemini" => &["gemini", "openai", "groq"],
        _ => &["openai", "groq", "gemini"],
    };
    let Some((who, key)) = order.iter().find_map(|p| keys::get(p).map(|k| (*p, k))) else {
        return Err("Voice needs an OpenAI, Groq or Gemini key under ⚙ in the Tasks panel.".to_string());
    };
    match who {
        "gemini" => gemini_transcribe(&key, audio, mime, prompt).await,
        "openai" => whisper_like(OPENAI_URL, "gpt-transcribe", "OpenAI (voice)", key, audio, mime, prompt).await,
        _ => whisper_like(GROQ_URL, "whisper-large-v3-turbo", "Groq (voice)", key, audio, mime, prompt).await,
    }
}

/// OpenAI-kompatibel /audio/transcriptions (OpenAI og Groq).
async fn whisper_like(
    base: &str,
    model: &str,
    name: &str,
    api_key: String,
    audio: Vec<u8>,
    mime: &str,
    prompt: Option<&str>,
) -> Result<String, String> {
    let ext = if mime.contains("ogg") { "ogg" } else if mime.contains("mp4") { "m4a" } else if mime.contains("wav") { "wav" } else { "webm" };
    let part = reqwest::multipart::Part::bytes(audio)
        .file_name(format!("tale.{ext}"))
        .mime_str(mime.split(';').next().unwrap_or("audio/webm"))
        .map_err(|e| e.to_string())?;
    let form = reqwest::multipart::Form::new()
        .text("model", model.to_string())
        .text("response_format", "json")
        .part("file", part);
    let form = match prompt {
        Some(p) => form.text("prompt", p.to_string()),
        None => form,
    };
    let resp = client()
        .post(format!("{base}/audio/transcriptions"))
        .bearer_auth(api_key)
        .multipart(form)
        .send()
        .await
        .map_err(net_err)?;
    let v: Value = check_status(resp, name).await?.json().await.map_err(|e| e.to_string())?;
    Ok(v["text"].as_str().unwrap_or("").trim().to_string())
}

/// «Jarvis»: gjør en talt kommando om til JSON (handling + mål) med en rask Groq-modell.
pub async fn jarvis_intent(system: &str, command: &str) -> Result<Value, String> {
    let Some(api_key) = keys::get("groq") else {
        if let Some(g) = keys::get("gemini") {
            return gemini_intent(&g, system, command).await;
        }
        return Err("Jarvis needs a Groq or Gemini key in the Tasks panel under ⚙.".to_string());
    };
    let mut last = String::new();
    for model in ["openai/gpt-oss-20b", "openai/gpt-oss-120b"] {
        let body = json!({
            "model": model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": command },
            ],
            "response_format": { "type": "json_object" },
            "reasoning_effort": "low",
            "temperature": 0.2,
            "max_completion_tokens": 400,
        });
        let resp = client()
            .post(format!("{GROQ_URL}/chat/completions"))
            .bearer_auth(&api_key)
            .timeout(Duration::from_secs(20))
            .json(&body)
            .send()
            .await
            .map_err(net_err)?;
        let resp = match check_status(resp, "Groq").await {
            Ok(r) => r,
            Err(e) => {
                last = e;
                continue;
            }
        };
        let v: Value = resp.json().await.map_err(|e| e.to_string())?;
        let text = v["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string();
        // Plukk ut {...} selv om modellen skulle skrive noe rundt.
        let (a, b) = (text.find('{'), text.rfind('}'));
        if let (Some(a), Some(b)) = (a, b) {
            if let Ok(j) = serde_json::from_str::<Value>(&text[a..=b]) {
                return Ok(j);
            }
        }
        last = "Groq gave a reply Jarvis didn't understand".into();
    }
    Err(last)
}

// ---------------- Google Gemini ----------------

/// Én ikke-strømmet Gemini-forespørsel; gir teksten i svaret.
async fn gemini_text(api_key: &str, body: Value) -> Result<String, String> {
    let model = crate::settings::GEMINI_DEFAULT;
    let resp = client()
        .post(format!("{GEMINI_URL}/models/{model}:generateContent"))
        .header("x-goog-api-key", api_key)
        .timeout(Duration::from_secs(30))
        .json(&body)
        .send()
        .await
        .map_err(net_err)?;
    let v: Value = check_status(resp, "Gemini").await?.json().await.map_err(|e| e.to_string())?;
    let mut out = String::new();
    for p in v["candidates"][0]["content"]["parts"].as_array().into_iter().flatten() {
        if p["thought"].as_bool() != Some(true) {
            out.push_str(p["text"].as_str().unwrap_or(""));
        }
    }
    Ok(out.trim().to_string())
}

/// Tale til tekst med Gemini (brukes når det ikke finnes noen Groq-nøkkel).
async fn gemini_transcribe(api_key: &str, audio: Vec<u8>, mime: &str, prompt: Option<&str>) -> Result<String, String> {
    use base64::Engine;
    let mut ask = String::from(
        "Transcribe this audio exactly, in the language spoken (often Norwegian or English). \
         Reply with only the transcript, no quotes or comments. If nothing is said, reply with nothing.",
    );
    if let Some(p) = prompt {
        ask.push_str(&format!(" Words that may appear: {p}"));
    }
    let body = json!({
        "contents": [{ "role": "user", "parts": [
            { "inline_data": { "mime_type": mime.split(';').next().unwrap_or("audio/webm"),
                               "data": base64::engine::general_purpose::STANDARD.encode(&audio) } },
            { "text": ask },
        ]}],
        "generationConfig": { "temperature": 0 },
    });
    gemini_text(api_key, body).await
}

/// «Jarvis»-kommando til JSON med Gemini (når det ikke finnes noen Groq-nøkkel).
async fn gemini_intent(api_key: &str, system: &str, command: &str) -> Result<Value, String> {
    let body = json!({
        "systemInstruction": { "parts": [{ "text": system }] },
        "contents": [{ "role": "user", "parts": [{ "text": command }] }],
        "generationConfig": { "temperature": 0.2, "responseMimeType": "application/json" },
    });
    let text = gemini_text(api_key, body).await?;
    let (a, b) = (text.find('{'), text.rfind('}'));
    if let (Some(a), Some(b)) = (a, b) {
        if let Ok(j) = serde_json::from_str::<Value>(&text[a..=b]) {
            return Ok(j);
        }
    }
    Err("Gemini gave a reply Jarvis didn't understand".into())
}

async fn gemini(req: Request, on: &mut (impl FnMut(Piece) + Send)) -> Result<Option<String>, String> {
    let api_key = key("gemini", "Gemini")?;
    match gemini_once(&req, &api_key, true, on).await {
        // Google Search er ikke med i gratisnivået for alle modeller, eller grensen er nådd.
        Err(e) if e.starts_with("Gemini svarte") => {
            let why = if e.starts_with("Gemini svarte 429") {
                "Gemini's free web search limit has been reached for now"
            } else {
                "Your Gemini key can't use Google Search (not in the free tier for this model)"
            };
            on(Piece::Note(format!("{why}, so this reply is without the web. Groq always searches the web.")));
            gemini_once(&req, &api_key, false, on).await
        }
        r => r,
    }
}

async fn gemini_once(
    req: &Request,
    api_key: &str,
    search: bool,
    on: &mut (impl FnMut(Piece) + Send),
) -> Result<Option<String>, String> {
    let contents: Vec<Value> = req
        .messages
        .iter()
        .map(|m| {
            let role = if m.role == "assistant" { "model" } else { "user" };
            json!({ "role": role, "parts": [{ "text": m.content }] })
        })
        .collect();
    let mut body = json!({ "contents": contents });
    let system = system_with_search(&req.system, search);
    if !system.is_empty() {
        body["systemInstruction"] = json!({ "parts": [{ "text": system }] });
    }
    if search {
        body["tools"] = json!([{ "google_search": {} }]);
    }
    let model = req.model.trim_start_matches("models/");
    let resp = client()
        .post(format!("{GEMINI_URL}/models/{model}:streamGenerateContent?alt=sse"))
        .header("x-goog-api-key", api_key)
        .json(&body)
        .send()
        .await
        .map_err(net_err)?;
    let resp = check_status(resp, "Gemini").await?;

    let mut sources: Vec<(String, String)> = Vec::new();
    let mut stop = None;
    read_sse(resp, |data| {
        let v: Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };
        if let Some(e) = v["error"]["message"].as_str() {
            return Err(format!("Gemini: {e}"));
        }
        let c = &v["candidates"][0];
        if let Some(parts) = c["content"]["parts"].as_array() {
            for p in parts {
                if let Some(t) = p["text"].as_str() {
                    if t.is_empty() {
                        continue;
                    }
                    if p["thought"].as_bool() == Some(true) {
                        on(Piece::Think(t.to_string()));
                    } else {
                        on(Piece::Text(t.to_string()));
                    }
                }
            }
        }
        for g in c["groundingMetadata"]["groundingChunks"].as_array().into_iter().flatten() {
            if let Some(uri) = g["web"]["uri"].as_str() {
                let title = g["web"]["title"].as_str().unwrap_or(uri).to_string();
                sources.push((title, uri.to_string()));
            }
        }
        match c["finishReason"].as_str() {
            Some("MAX_TOKENS") => stop = Some("max_tokens".into()),
            Some("SAFETY") | Some("PROHIBITED_CONTENT") | Some("BLOCKLIST") => stop = Some("refusal".into()),
            Some(r) => stop = Some(r.to_lowercase()),
            None => {}
        }
        if let Some(r) = v["promptFeedback"]["blockReason"].as_str() {
            return Err(format!("Gemini rejected the question ({r})."));
        }
        Ok(())
    })
    .await?;
    send_sources(sources, on);
    Ok(stop)
}

// ---------------- Ollama ----------------

fn ollama_base(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.is_empty() { "http://localhost:11434".into() } else { u.to_string() }
}

async fn ollama(req: &Request, think: bool, on: &mut (impl FnMut(Piece) + Send)) -> Result<Option<String>, String> {
    let mut messages: Vec<Value> = Vec::new();
    if !req.system.is_empty() {
        messages.push(json!({ "role": "system", "content": req.system }));
    }
    messages.extend(req.messages.iter().map(|m| json!({ "role": m.role, "content": m.content })));
    // "think": false gjør qwen3 og lignende modeller mye raskere (ingen lang tenkefase).
    let body = json!({ "model": req.model, "messages": messages, "stream": true, "think": think });
    let resp = client()
        .post(format!("{}/api/chat", ollama_base(&req.ollama_url)))
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            if e.is_connect() {
                "Can't reach Ollama. Is Ollama running? (Its icon should be down by the clock.)".to_string()
            } else {
                net_err(e)
            }
        })?;
    let resp = check_status(resp, "Ollama").await?;

    let mut stop = None;
    read_lines(resp, |line| {
        let v: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };
        if let Some(e) = v["error"].as_str() {
            return Err(format!("Ollama: {e}"));
        }
        if let Some(t) = v["message"]["thinking"].as_str() {
            if !t.is_empty() {
                on(Piece::Think(t.to_string()));
            }
        }
        if let Some(t) = v["message"]["content"].as_str() {
            if !t.is_empty() {
                on(Piece::Text(t.to_string()));
            }
        }
        if v["done"].as_bool() == Some(true) {
            stop = v["done_reason"].as_str().map(|r| if r == "length" { "max_tokens".into() } else { r.to_string() });
        }
        Ok(())
    })
    .await?;
    Ok(stop)
}

// ---------------- Modell-lister ----------------

pub async fn list_models(provider: &str, ollama_url: &str) -> Result<Vec<String>, String> {
    let c = client();
    let mut ids: Vec<String> = match provider {
        "claude" => {
            let k = key("claude", "Claude")?;
            let resp = c
                .get(format!("{CLAUDE_URL}/models?limit=100"))
                .header("x-api-key", k)
                .header("anthropic-version", CLAUDE_VERSION)
                .send()
                .await
                .map_err(net_err)?;
            let v: Value = check_status(resp, "Claude").await?.json().await.map_err(|e| e.to_string())?;
            ids_from(&v["data"], "id")
        }
        "openai" => {
            let k = key("openai", "OpenAI")?;
            let resp = c
                .get(format!("{OPENAI_URL}/models"))
                .bearer_auth(k)
                .send()
                .await
                .map_err(net_err)?;
            let v: Value = check_status(resp, "OpenAI").await?.json().await.map_err(|e| e.to_string())?;
            // Bare chat-modeller (ikke bilde, lyd, embeddings osv.).
            ids_from(&v["data"], "id")
                .into_iter()
                .filter(|id| {
                    (id.starts_with("gpt-") || id.starts_with('o'))
                        && !["image", "audio", "realtime", "tts", "transcribe", "embedding", "search", "moderation"]
                            .iter()
                            .any(|bad| id.contains(bad))
                })
                .collect()
        }
        "ollama" => {
            let resp = c
                .get(format!("{}/api/tags", ollama_base(ollama_url)))
                .send()
                .await
                .map_err(|_| "Can't reach Ollama. Is Ollama running?".to_string())?;
            let v: Value = check_status(resp, "Ollama").await?.json().await.map_err(|e| e.to_string())?;
            ids_from(&v["models"], "name")
        }
        "groq" => {
            let k = key("groq", "Groq")?;
            let resp = c.get(format!("{GROQ_URL}/models")).bearer_auth(k).send().await.map_err(net_err)?;
            let v: Value = check_status(resp, "Groq").await?.json().await.map_err(|e| e.to_string())?;
            // Bare chat-modeller (ikke tale, lyd eller sikkerhetsfiltre).
            let mut ids: Vec<String> = ids_from(&v["data"], "id")
                .into_iter()
                .filter(|id| !["whisper", "orpheus", "guard", "safeguard", "tts", "playai", "compound"].iter().any(|bad| id.contains(bad)))
                // Bare modeller som kan søke på nettet.
                .filter(|id| groq_can_search(id))
                .collect();
            ids.sort();
            // Standardmodellen først.
            if let Some(i) = ids.iter().position(|m| m == crate::settings::GROQ_DEFAULT) {
                let m = ids.remove(i);
                ids.insert(0, m);
            }
            ids
        }
        "gemini" => {
            let k = key("gemini", "Gemini")?;
            let resp = c
                .get(format!("{GEMINI_URL}/models?pageSize=200"))
                .header("x-goog-api-key", k)
                .send()
                .await
                .map_err(net_err)?;
            let v: Value = check_status(resp, "Gemini").await?.json().await.map_err(|e| e.to_string())?;
            let mut ids: Vec<String> = v["models"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|m| {
                            m["supportedGenerationMethods"]
                                .as_array()
                                .is_some_and(|g| g.iter().any(|x| x == "generateContent"))
                        })
                        .filter_map(|m| m["name"].as_str())
                        .map(|n| n.trim_start_matches("models/").to_string())
                        .filter(|n| {
                            n.starts_with("gemini")
                                && !["embedding", "tts", "image", "audio", "live", "robotics", "computer-use"].iter().any(|bad| n.contains(bad))
                        })
                        .collect()
                })
                .unwrap_or_default();
            ids.sort();
            ids.reverse();
            if let Some(i) = ids.iter().position(|m| m == crate::settings::GEMINI_DEFAULT) {
                let m = ids.remove(i);
                ids.insert(0, m);
            }
            ids
        }
        other => return Err(format!("Unknown provider: {other}")),
    };
    if provider == "openai" {
        ids.sort();
        ids.reverse(); // nyeste (høyeste versjon) først
    }
    Ok(ids)
}

fn ids_from(list: &Value, field: &str) -> Vec<String> {
    list.as_array()
        .map(|a| a.iter().filter_map(|m| m[field].as_str().map(String::from)).collect())
        .unwrap_or_default()
}

// ---------------- Hjelpere ----------------

fn net_err(e: reqwest::Error) -> String {
    if e.is_connect() || e.is_timeout() {
        "Can't reach the server. Check your internet connection.".into()
    } else {
        format!("Nettverksfeil: {e}")
    }
}

/// Gjør HTTP-feil om til en forståelig melding.
async fn check_status(resp: reqwest::Response, name: &str) -> Result<reqwest::Response, String> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let text = resp.text().await.unwrap_or_default();
    let detail = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| {
            v["error"]["message"]
                .as_str()
                .or(v["error"].as_str())
                .map(String::from)
        })
        .unwrap_or_else(|| text.chars().take(200).collect());
    let hint = match status.as_u16() {
        401 | 403 => "The API key wasn't accepted. Check the key under ⚙ → API keys.",
        404 => "Model not found. Pick another model in the list.",
        413 => "The chat is too long. Start a new tab (Ctrl + T).",
        429 => "Too many requests, or the account is out of credit. Wait a bit and try again.",
        529 | 503 => "The service is overloaded right now. Try again in a bit.",
        _ => "",
    };
    Err(format!("{name} svarte {status}. {hint}\n{detail}").trim().to_string())
}

/// Leser en Server-Sent-Events-strøm og gir `data:`-linjene videre.
async fn read_sse(
    resp: reqwest::Response,
    mut on_data: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    read_lines(resp, |line| match line.strip_prefix("data:") {
        Some(d) => {
            let d = d.trim_start();
            if d == "[DONE]" { Ok(()) } else { on_data(d) }
        }
        None => Ok(()),
    })
    .await
}

/// Leser svaret linje for linje mens det kommer inn.
async fn read_lines(
    resp: reqwest::Response,
    mut on_line: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Tilkoblingen ble brutt: {e}"))?;
        buf.extend_from_slice(&chunk);
        while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end_matches(['\n', '\r']);
            if !line.is_empty() {
                on_line(line)?;
            }
        }
    }
    let rest = String::from_utf8_lossy(&buf);
    let rest = rest.trim();
    if !rest.is_empty() {
        on_line(rest)?;
    }
    Ok(())
}
