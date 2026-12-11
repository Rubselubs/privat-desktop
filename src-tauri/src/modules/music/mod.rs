//! Musikkpanelets backend.
//!
//! To kilder:
//!  * Windows-medier (`smtc.rs`): alt som medietastene kan styre, f.eks.
//!    YouTube i nettleseren. Volum styres per app (`volume.rs`).
//!  * YouTube Music Desktop (`ytmd.rs`): eget API med volum direkte i appen.
//!
//! "Automatisk" følger den økta som spiller, og holder seg til den mens den er pauset,
//! og bytter til YTMD-API-et når det er YTMD som spiller og du har koblet til.

mod smtc;
pub(crate) mod volume;
mod ytmd;

use crate::settings::SettingsState;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::State;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    /// "ytmd", "smtc:<app-id>" eller "none"
    pub source: String,
    pub source_name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Albumbilde som URL eller data-URL.
    pub thumbnail: Option<String>,
    /// Sekunder
    pub position: f64,
    pub duration: f64,
    /// 0–100. `None` hvis ukjent.
    pub volume: Option<u8>,
    /// "ytmd", "app" (bare den appen) eller "system" (hele PC-en)
    pub volume_target: String,
    pub can_prev: bool,
    pub can_next: bool,
    pub has_media: bool,
    pub ytmd_connected: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SourceInfo {
    pub id: String,
    pub name: String,
    pub playing: bool,
}

#[derive(Default)]
pub struct MusicState {
    /// (nøkkel, albumbilde) for siste sang fra Windows-medier.
    thumb_cache: Arc<Mutex<(String, Option<String>)>>,
    /// Siste svar fra YTMD, så vi ikke spør oftere enn nødvendig.
    ytmd_cache: Mutex<Option<(Instant, Result<MediaState, String>)>>,
}

enum Target {
    Ytmd,
    Smtc(Option<String>),
}

fn ytmd_client(settings: &SettingsState) -> ytmd::Ytmd {
    let m = settings.get().music;
    ytmd::Ytmd::new(&m.ytmd_host, m.ytmd_port, m.ytmd_token)
}

/// Finn ut hvilken kilde som skal styres akkurat nå.
async fn resolve(settings: &SettingsState) -> (Target, bool) {
    let m = settings.get().music;
    let has_token = m.ytmd_token.is_some();
    let target = if m.source == "ytmd" {
        Target::Ytmd
    } else if let Some(id) = m.source.strip_prefix("smtc:") {
        let id = id.to_string();
        let found = blocking(move || smtc::resolve_id(Some(&id))).await;
        Target::Smtc(found)
    } else {
        // Automatisk
        let id = blocking(|| smtc::resolve_id(None)).await;
        match id {
            Some(ref i) if has_token && smtc::is_ytmd(i) => Target::Ytmd,
            None if has_token => Target::Ytmd,
            other => Target::Smtc(other),
        }
    };
    (target, m.source != "ytmd" && !m.source.starts_with("smtc:"))
}

/// Kjør Windows-kall på en egen tråd så appen ikke henger.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .expect("bakgrunnstråd krasjet")
}

async fn ytmd_state(settings: &SettingsState, music: &MusicState) -> Result<MediaState, String> {
    {
        let cache = music.ytmd_cache.lock().unwrap();
        if let Some((t, res)) = cache.as_ref() {
            // YTMD har en grense på hvor ofte man kan spørre.
            let max_age = if matches!(res, Err(e) if e.contains("For mange")) {
                Duration::from_secs(5)
            } else {
                Duration::from_millis(900)
            };
            if t.elapsed() < max_age {
                return res.clone();
            }
        }
    }
    let res = ytmd_client(settings).state().await;
    *music.ytmd_cache.lock().unwrap() = Some((Instant::now(), res.clone()));
    res
}

fn empty_state() -> MediaState {
    MediaState {
        source: "none".into(),
        source_name: String::new(),
        can_prev: false,
        can_next: false,
        ..Default::default()
    }
}

// ---------- Kommandoer for frontend ----------

#[tauri::command]
pub async fn music_get_state(
    settings: State<'_, SettingsState>,
    music: State<'_, MusicState>,
) -> Result<MediaState, String> {
    let ytmd_connected = settings.get().music.ytmd_token.is_some();
    let (target, auto) = resolve(&settings).await;
    let mut st = match target {
        Target::Ytmd => match ytmd_state(&settings, &music).await {
            Ok(s) => s,
            // I automatisk modus: vis bare "ingenting spilles" hvis YTMD er av.
            Err(_) if auto => empty_state(),
            Err(e) => MediaState {
                error: Some(e),
                ..empty_state()
            },
        },
        Target::Smtc(None) => empty_state(),
        Target::Smtc(Some(id)) => {
            let cache = music.thumb_cache.clone();
            let id2 = id.clone();
            let res = blocking(move || {
                let cached_key = cache.lock().unwrap().clone();
                let want = |key: &str| key != cached_key.0 || cached_key.1.is_none();
                let r = smtc::state(Some(&id2), &want);
                r.map(|(mut s, thumb)| {
                    let key = format!("{}|{}|{}", id2, s.title, s.artist);
                    let mut c = cache.lock().unwrap();
                    if want(&key) {
                        *c = (key, thumb);
                    }
                    s.thumbnail = c.1.clone();
                    if let Some((v, kind)) = volume::get(&id2) {
                        s.volume = Some(v);
                        s.volume_target = kind.into();
                    }
                    s
                })
            })
            .await;
            res.unwrap_or_else(empty_state)
        }
    };
    st.ytmd_connected = ytmd_connected;
    Ok(st)
}

/// cmd: "playPause", "next", "previous", "volume" (value 0–100), "seek" (value = sekunder)
#[tauri::command]
pub async fn music_command(
    cmd: String,
    value: Option<f64>,
    settings: State<'_, SettingsState>,
    music: State<'_, MusicState>,
) -> Result<(), String> {
    let (target, _) = resolve(&settings).await;
    let res = match target {
        Target::Ytmd => {
            let client = ytmd_client(&settings);
            match cmd.as_str() {
                "volume" => {
                    let v = value.unwrap_or(50.0).round().clamp(0.0, 100.0) as i64;
                    client.command("setVolume", Some(serde_json::json!(v))).await
                }
                "seek" => client.command("seekTo", Some(serde_json::json!(value.unwrap_or(0.0).max(0.0)))).await,
                other => client.command(other, None).await,
            }
        }
        Target::Smtc(None) => Err("Nothing is playing right now".into()),
        Target::Smtc(Some(id)) => {
            blocking(move || match cmd.as_str() {
                "volume" => volume::set(&id, value.unwrap_or(50.0).round().clamp(0.0, 100.0) as u8),
                "seek" => smtc::seek(Some(&id), value.unwrap_or(0.0)),
                other => smtc::command(Some(&id), other),
            })
            .await
        }
    };
    // Tving ny henting av status etter en kommando.
    *music.ytmd_cache.lock().unwrap() = None;
    res
}

/// Alle kilder som kan velges i innstillingene.
#[tauri::command]
pub async fn music_list_sources() -> Result<Vec<SourceInfo>, String> {
    Ok(blocking(smtc::list).await)
}

#[tauri::command]
pub fn music_set_source(source: String, settings: State<'_, SettingsState>) {
    settings.update(|s| s.music.source = source);
}

/// Steg 1: be YTMD om en kode. Koden vises i panelet og i YTMD.
#[tauri::command]
pub async fn ytmd_request_code(settings: State<'_, SettingsState>) -> Result<String, String> {
    ytmd_client(&settings).request_code().await
}

/// Steg 2: vent på at du trykker "Allow" i YTMD, og lagre token.
#[tauri::command]
pub async fn ytmd_request_token(
    code: String,
    settings: State<'_, SettingsState>,
    music: State<'_, MusicState>,
) -> Result<(), String> {
    let token = ytmd_client(&settings).request_token(&code).await?;
    settings.update(|s| s.music.ytmd_token = Some(token));
    *music.ytmd_cache.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]
pub fn ytmd_disconnect(settings: State<'_, SettingsState>, music: State<'_, MusicState>) {
    settings.update(|s| s.music.ytmd_token = None);
    *music.ytmd_cache.lock().unwrap() = None;
}
