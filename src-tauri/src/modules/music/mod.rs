//! Musikkpanelets backend.
//!
//! To kilder:
//!  * YouTube Music i Brave (`bridge.rs`), via Artex-utvidelsen: leser spilleren direkte i siden,
//!    så den finnes også når Windows-medier har mistet økta (etter en lang pause).
//!  * Windows-medier (`smtc.rs`): alt som medietastene kan styre, f.eks. YouTube i nettleseren
//!    eller Spotify. Volum styres per app (`volume.rs`).
//!
//! "Automatisk" følger det som spiller. Står alt stille, holder den seg til det som spilte sist,
//! og YouTube Music vinner hvis den er åpen (det er der musikken nesten alltid kommer fra).

pub(crate) mod bridge;
pub(crate) mod native;
pub(crate) mod playlists;
mod smtc;
pub(crate) mod volume;
mod ytm;

use crate::settings::SettingsState;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

/// Kilde-ID for YouTube Music via utvidelsen.
const YTM: &str = "ytm";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    /// "ytm", "smtc:<app-id>" eller "none"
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
    /// "ytm" (volumet inne i YouTube Music), "app" (bare den appen) eller "system" (hele PC-en)
    pub volume_target: String,
    pub can_prev: bool,
    pub can_next: bool,
    pub has_media: bool,
    pub error: Option<String>,
    /// Tilfeldig rekkefølge på/av, hvis spilleren forteller det.
    pub shuffle: Option<bool>,
    /// "off", "all" eller "one", hvis kjent.
    pub repeat: Option<String>,
    /// Ingenting funnet, men YouTube Music-appen finnes: play-knappen åpner den.
    pub can_launch: bool,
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
    /// Gjenta-modus lest fra YouTube Music-vinduet (nettleser), og når.
    ytm_repeat: Arc<Mutex<(Option<Instant>, Option<String>)>>,
    /// Når noe annet enn YouTube Music sist spilte via Windows-medier.
    other_played: Mutex<Option<Instant>>,
    /// Siste svar fra Windows-medier (og når), hentet i bakgrunnen mens YouTube Music er pauset.
    smtc_last: Mutex<(Option<Instant>, Option<MediaState>)>,
    /// Kilden panelet viste sist, så knappene styrer det samme som du ser.
    shown: Mutex<String>,
}

enum Target {
    Ytm,
    Smtc(Option<String>),
}

/// Kjør Windows-kall på en egen tråd så appen ikke henger.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .expect("bakgrunnstråd krasjet")
}

/// Windows-medier kan henge for godt (tjenesten svarer ikke). Da må ikke panelet henge med:
/// kallet går på egen tråd, vi venter maks 3 s, og mens et gammelt kall henger hopper vi over nye.
static SMTC_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

async fn smtc_guard<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    use std::sync::atomic::Ordering;
    if SMTC_BUSY.swap(true, Ordering::SeqCst) {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = f();
        SMTC_BUSY.store(false, Ordering::SeqCst);
        let _ = tx.send(r);
    });
    let got = blocking(move || rx.recv_timeout(Duration::from_secs(3)).ok()).await;
    if got.is_none() {
        crate::logfile::write("musikk: Windows-medier svarer ikke (hopper over)");
    }
    got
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

fn ytm_state(n: &bridge::Now) -> MediaState {
    MediaState {
        source: YTM.into(),
        source_name: "YouTube Music".into(),
        title: n.title.clone(),
        artist: n.artist.clone(),
        album: n.album.clone(),
        playing: n.playing,
        thumbnail: Some(n.art.clone()).filter(|a| !a.is_empty()),
        position: n.position(),
        duration: n.duration,
        volume: n.volume,
        volume_target: if n.volume.is_some() { YTM.into() } else { String::new() },
        can_prev: n.can_prev,
        can_next: n.can_next,
        has_media: true,
        repeat: bridge::repeat(),
        ..Default::default()
    }
}

/// Er denne Windows-medieøkta egentlig YouTube Music-fanen (samme sang)?
fn same_song(st: &MediaState, n: &bridge::Now) -> bool {
    let norm = |s: &str| s.trim().to_lowercase();
    !st.title.is_empty() && norm(&st.title) == norm(&n.title)
}

/// Velg i automatisk modus mellom YouTube Music (utvidelsen) og Windows-medier.
/// `smtc` er det Windows-medier ville vist.
fn pick_auto(music: &MusicState, ytm: Option<&bridge::Now>, smtc: Option<&MediaState>) -> bool {
    let Some(n) = ytm else { return false };
    if n.playing {
        return true;
    }
    if let Some(st) = smtc.filter(|st| st.has_media && !same_song(st, n)) {
        if st.playing {
            *music.other_played.lock().unwrap() = Some(Instant::now());
            return false;
        }
        // Begge står stille: det som spilte sist vinner. Ukjent = YouTube Music.
        let other = *music.other_played.lock().unwrap();
        if let (Some(o), Some(y)) = (other, bridge::playing_seen()) {
            return y >= o;
        }
        return other.is_none();
    }
    true
}

/// Hva Windows-medier viste sist, uten å vente: svaret hentes i bakgrunnen til neste runde.
/// Brukes når YouTube Music er pauset. Før ventet panelet på Windows (opptil 3 s) hver gang og
/// viste så en status som var like gammel.
fn smtc_background(app: &AppHandle, music: &MusicState) -> Option<MediaState> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if !RUNNING.swap(true, Ordering::SeqCst) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let music = app.state::<MusicState>();
            let st = match smtc_guard(|| smtc::resolve_id(None)).await.flatten() {
                Some(id) => Some(smtc_state(&music, id).await),
                None => None,
            };
            *music.smtc_last.lock().unwrap() = (Some(Instant::now()), st);
            RUNNING.store(false, Ordering::SeqCst);
        });
    }
    let last = music.smtc_last.lock().unwrap();
    last.0.filter(|t| t.elapsed() < Duration::from_secs(5)).and(last.1.clone())
}

async fn smtc_state(music: &MusicState, id: String) -> MediaState {
    let cache = music.thumb_cache.clone();
    let id2 = id.clone();
    let res = smtc_guard(move || {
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
    .await
    .flatten();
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

/// Finn kilden for en knapp: helst den panelet viser akkurat nå.
async fn resolve(settings: &SettingsState, music: &MusicState) -> Target {
    let src = settings.get().music.source;
    if src == YTM || (!src.starts_with("smtc:") && *music.shown.lock().unwrap() == YTM) {
        if bridge::alive() {
            return Target::Ytm;
        }
    }
    let want = src.strip_prefix("smtc:").map(String::from);
    let found = smtc_guard(move || smtc::resolve_id(want.as_deref())).await.flatten();
    if found.is_none() && bridge::now().is_some() {
        return Target::Ytm;
    }
    Target::Smtc(found)
}

// ---------- Kommandoer for frontend ----------

#[tauri::command]
pub async fn music_get_state(
    app: AppHandle,
    settings: State<'_, SettingsState>,
    music: State<'_, MusicState>,
) -> Result<MediaState, String> {
    let src = settings.get().music.source;
    let ytm = bridge::now();
    let st = if src == YTM {
        match ytm.as_ref() {
            Some(n) => ytm_state(n),
            None => MediaState { error: ytm_hint(), ..empty_state() },
        }
    } else {
        let manual = src.starts_with("smtc:");
        let smtc = match ytm.as_ref() {
            // Spiller YouTube Music allerede (meldt av utvidelsen), trenger vi ikke spørre Windows.
            // Glem det gamle svaret, så en pause etterpå ikke viser noe fra forrige sang.
            Some(n) if !manual && n.playing => {
                *music.smtc_last.lock().unwrap() = Default::default();
                None
            }
            // Er den pauset, skal vi vite om noe annet spiller, men aldri vente på det.
            Some(_) if !manual => smtc_background(&app, &music),
            _ => {
                let want = src.strip_prefix("smtc:").map(String::from);
                match smtc_guard(move || smtc::resolve_id(want.as_deref())).await.flatten() {
                    Some(id) => Some(smtc_state(&music, id).await),
                    None => None,
                }
            }
        };
        if !manual && pick_auto(&music, ytm.as_ref(), smtc.as_ref()) {
            ytm_state(ytm.as_ref().unwrap())
        } else if let Some(st) = smtc.filter(|s| s.has_media) {
            st
        } else {
            empty_state()
        }
    };
    let mut st = st;
    if !st.has_media {
        st.can_launch = blocking(playlists::has_app).await;
        if st.error.is_none() {
            st.error = ytm_hint();
        }
    }
    let mut shown = music.shown.lock().unwrap();
    if *shown != st.source {
        // Til feilsøking: hvilken kilde panelet bytter til, og hva broen vet.
        crate::logfile::write(&format!(
            "musikk: viser {} (valgt: {src}, bro: {}, YT Music: {})",
            st.source,
            bridge_status(),
            ytm.as_ref().map_or("ingen sang".into(), |n| format!("{} ({})", n.title, if n.playing { "spiller" } else { "pause" })),
        ));
        *shown = st.source.clone();
    }
    Ok(st)
}

fn at_least(v: &str, min: [u32; 3]) -> bool {
    let mut p = v.split('.').map(|x| x.parse::<u32>().unwrap_or(0));
    let have = [p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0)];
    have >= min
}

fn bridge_status() -> String {
    match (bridge::alive(), bridge::ever_seen()) {
        (true, Some(v)) => format!("tilkoblet {v}"),
        (false, Some(v)) => format!("borte (var {v})"),
        (_, None) => "aldri sett".into(),
    }
}

/// Status for YouTube Music-broen, vist under ⚙ i musikkpanelet.
#[tauri::command]
pub fn music_bridge_status() -> String {
    match (bridge::alive(), bridge::ever_seen()) {
        (true, Some(v)) if at_least(&v, [1, 3, 0]) => match bridge::now() {
            Some(n) => format!("Connected (extension {v}) · {}", n.title),
            None => format!("Connected (extension {v}) · no song loaded"),
        },
        (true, Some(v)) => format!("Old extension {v}: restart Brave once to update it"),
        (false, Some(_)) => "Lost: is YouTube Music still open in Brave?".into(),
        (_, None) => "Not connected: restart Brave once (the Artex extension needs to reload), then play something in YouTube Music".into(),
    }
}

/// Hvorfor YouTube Music ikke er funnet (når du har valgt den som kilde).
fn ytm_hint() -> Option<String> {
    match bridge::ever_seen() {
        None => Some("Open YouTube Music in Brave. If it's already open, click Reload (⟳) on the Artex extension in brave://extensions.".into()),
        Some(v) if !at_least(&v, [1, 3, 0]) => Some("Restart Brave once so the Artex extension updates to the new music bridge.".into()),
        Some(_) => None,
    }
}

/// cmd: "play", "pause", "playPause", "next", "previous", "volume" (value 0–100), "seek" (value = sekunder),
/// "shuffle", "repeat"
#[tauri::command]
pub async fn music_command(
    cmd: String,
    value: Option<f64>,
    settings: State<'_, SettingsState>,
    music: State<'_, MusicState>,
) -> Result<(), String> {
    match resolve(&settings, &music).await {
        Target::Ytm => {
            let mut c = serde_json::json!({ "cmd": cmd });
            if let Some(v) = value {
                c["value"] = serde_json::json!(v);
            }
            bridge::send(c);
            Ok(())
        }
        Target::Smtc(None) => {
            // Ingenting å styre: play åpner YouTube Music-appen, så du slipper å lete den fram.
            if cmd == "playPause" || cmd == "play" {
                return blocking(playlists::open_app).await;
            }
            Err("Nothing is playing right now".into())
        }
        Target::Smtc(Some(id)) => {
            let rep = music.ytm_repeat.clone();
            blocking(move || match cmd.as_str() {
                "shuffle" | "repeat" => {
                    // Helst via Artex-utvidelsen i YouTube Music (trykker knappen inne i siden).
                    if bridge::alive() {
                        bridge::send(serde_json::json!({ "cmd": cmd }));
                        return Ok(());
                    }
                    if smtc::toggle_mode(Some(&id), &cmd)? {
                        return Ok(());
                    }
                    // Nettleseren støtter det ikke via Windows: trykk knappen i YouTube Music.
                    let m = ytm::press(&cmd).map_err(|_| match bridge::ever_seen() {
                        None => "The Artex extension in Brave isn't connected. Open brave://extensions and click Reload (⟳) on the Artex extension, then try again.".to_string(),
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
    }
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
    let mut out = Vec::new();
    if let Some(n) = bridge::now() {
        out.push(SourceInfo { id: YTM.into(), name: "YouTube Music (Brave)".into(), playing: n.playing });
    }
    out.extend(smtc_guard(smtc::list).await.unwrap_or_default());
    Ok(out)
}

#[tauri::command]
pub fn music_set_source(source: String, settings: State<'_, SettingsState>) {
    settings.update(|s| s.music.source = source);
}
