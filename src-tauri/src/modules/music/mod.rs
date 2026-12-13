//! Musikkpanelets backend.
//!
//! To kilder:
//!  * Windows-medier (`smtc.rs`): alt som medietastene kan styre, f.eks.
//!    YouTube i nettleseren. Volum styres per app (`volume.rs`).
//!  * YouTube Music Desktop (`ytmd.rs`): eget API med volum direkte i appen.
//!
//! "Automatisk" følger den økta som spiller, og holder seg til den mens den er pauset,
//! og bytter til YTMD-API-et når det er YTMD som spiller og du har koblet til.

pub(crate) mod bridge;
pub(crate) mod playlists;
mod smtc;
pub(crate) mod volume;
mod ytm;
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
    /// Tilfeldig rekkefølge på/av, hvis spilleren forteller det.
    pub shuffle: Option<bool>,
    /// "off", "all" eller "one", hvis kjent.
    pub repeat: Option<String>,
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
    /// Gjenta-modus lest fra YouTube Music-vinduet (nettleser), og når.
    ytm_repeat: Arc<Mutex<(Option<Instant>, Option<String>)>>,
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
            let mut st = res.unwrap_or_else(empty_state);
            if st.has_media && st.repeat.is_none() && bridge::alive() {
                st.repeat = bridge::repeat();
            } else if st.has_media && st.repeat.is_none() {
                // Nettleseren sier ikke noe om gjenta; les knappen i YouTube Music av og til.
                let c = music.ytm_repeat.clone();
                let stale = c.lock().unwrap().0.map_or(true, |t| t.elapsed() > Duration::from_secs(60));
                if stale {
                    c.lock().unwrap().0 = Some(Instant::now());
                    std::thread::spawn(move || {
                        let m = ytm::repeat_mode();
                        c.lock().unwrap().1 = m;
                    });
                }
                st.repeat = music.ytm_repeat.lock().unwrap().1.clone();
            }
            st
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
                "shuffle" => client.command("shuffle", None).await,
                "repeat" => {
                    let cur = ytmd_state(&settings, &music).await.ok().and_then(|s| s.repeat);
                    let next = match cur.as_deref() {
                        Some("all") => 2,
                        Some("one") => 0,
                        _ => 1,
                    };
                    client.command("repeatMode", Some(serde_json::json!(next))).await
                }
                other => client.command(other, None).await,
            }
        }
        Target::Smtc(None) => Err("Nothing is playing right now".into()),
        Target::Smtc(Some(id)) => {
            let rep = music.ytm_repeat.clone();
            blocking(move || match cmd.as_str() {
                "shuffle" | "repeat" => {
                    // Helst via Jarvis-utvidelsen i YouTube Music (trykker knappen inne i siden).
                    if bridge::alive() {
                        bridge::send(serde_json::json!({ "cmd": cmd }));
                        return Ok(());
                    }
                    if smtc::toggle_mode(Some(&id), &cmd)? {
                        return Ok(());
                    }
                    // Nettleseren støtter det ikke via Windows: trykk knappen i YouTube Music.
                    let m = ytm::press(&cmd).map_err(|_| match bridge::ever_seen() {
                        None => "The Jarvis extension in Brave isn't connected. Open brave://extensions and click Reload (⟳) on the Jarvis extension, then try again.".to_string(),
                        Some(_) => "Lost the connection to YouTube Music in Brave. Is it still open?".to_string(),
                    })?;
                    if cmd == "repeat" {
                        *rep.lock().unwrap() = (Some(Instant::now()), m);
                    }
                    Ok(())
                }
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

// ---------- Spillelister ----------

/// Innlimte spillelister først, så de fra nettleserloggen (minus de du har fjernet).
#[tauri::command]
pub async fn music_playlists(settings: State<'_, SettingsState>) -> Result<Vec<playlists::Playlist>, String> {
    let m = settings.get().music;
    let found = blocking(playlists::from_history).await;
    // Biblioteket ditt fra YouTube Music (via utvidelsen) først, så innlimte, så loggen.
    let mut out: Vec<playlists::Playlist> = Vec::new();
    for p in bridge::playlists().into_iter().chain(m.playlists.clone()) {
        if !out.iter().any(|x| x.id == p.id) && !m.hidden_playlists.contains(&p.id) {
            out.push(p);
        }
    }
    for p in found {
        if !out.iter().any(|x| x.id == p.id) && !m.hidden_playlists.contains(&p.id) {
            out.push(p);
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn music_play_playlist(id: String) -> Result<(), String> {
    if bridge::alive() {
        bridge::send(serde_json::json!({ "cmd": "open", "id": id }));
        return Ok(());
    }
    blocking(move || playlists::play(&id)).await
}

/// Legg til en spilleliste fra en lenke.
#[tauri::command]
pub async fn music_playlist_add(url: String, settings: State<'_, SettingsState>) -> Result<playlists::Playlist, String> {
    let id = playlists::parse_id(&url).ok_or("That doesn't look like a playlist link (it needs list=…)")?;
    let known = blocking(playlists::from_history).await;
    let n = settings.get().music.playlists.len() + 1;
    let name = known
        .into_iter()
        .find(|p| p.id == id)
        .map(|p| p.name)
        .unwrap_or_else(|| if id == "LM" { "Liked music".into() } else { format!("Playlist {n}") });
    let p = playlists::Playlist { id: id.clone(), name };
    settings.update(|s| {
        s.music.hidden_playlists.retain(|x| *x != id);
        if !s.music.playlists.iter().any(|x| x.id == id) {
            s.music.playlists.insert(0, p.clone());
        }
    });
    Ok(p)
}

#[tauri::command]
pub fn music_playlist_remove(id: String, settings: State<'_, SettingsState>) {
    settings.update(|s| {
        s.music.playlists.retain(|x| x.id != id);
        if !s.music.hidden_playlists.contains(&id) {
            s.music.hidden_playlists.push(id);
        }
    });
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
