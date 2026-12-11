//! Animert bakgrunn.
//!
//!   library.rs – finner bakgrunner i bibliotek-mappene (undermapper = kategorier)
//!   desktop.rs – Windows: legger vinduet bak ikonene, finner skjermer, ser etter
//!                fullskjerm/maksimerte programmer og batteri
//!   mod.rs     – (denne fila) innstillinger, bytte/rotasjon, pause og kommandoer
//!
//! Hver skjerm får sitt eget bakgrunnsvindu (`wallpaper-0`, `wallpaper-1` …) som
//! viser `src/wallpaper/wallpaper.html`. Biblioteket er et vanlig panel
//! (`wallpapers`) som viser `src/wallpaper/library.html`.

pub mod desktop;
pub mod library;
pub mod studio;

use crate::settings::{SettingsState, WallpaperSettings};
use base64::Engine;
use desktop::Monitor;
use library::{FolderStatus, Item};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// Hendelse som sendes til alle vinduer når noe endres (bakgrunn, pause, innstillinger).
pub const EVT_CHANGED: &str = "wallpaper-changed";
/// Hendelse når biblioteket har fått nye/fjernede filer.
/// Står alle bakgrunnene stille (spill i fullskjerm, pause …)? Da trengs ikke lyddata.
pub fn all_paused(app: &AppHandle) -> bool {
    match app.try_state::<WallpaperState>() {
        Some(st) => {
            let rt = st.rt.lock().unwrap();
            rt.attached.is_empty() || rt.manual_pause || (!rt.paused.is_empty() && rt.paused.iter().all(|p| p.is_some()))
        }
        None => true,
    }
}

pub const EVT_LIBRARY: &str = "wallpaper-library-changed";

#[derive(Default)]
struct Runtime {
    monitors: Vec<Monitor>,
    /// monitor-indeks → (hwnd, foreldrevindu)
    attached: HashMap<usize, (isize, isize)>,
    /// Pause-grunn per skjerm (None = spiller).
    paused: Vec<Option<String>>,
    manual_pause: bool,
    last_rotate: Option<Instant>,
    error: Option<String>,
}

#[derive(Default)]
struct Library {
    items: Vec<Item>,
    folders: Vec<FolderStatus>,
    signature: u64,
    scanned: bool,
}

#[derive(Default)]
pub struct WallpaperState {
    lib: Mutex<Library>,
    rt: Mutex<Runtime>,
}

// ---------- Data som sendes til JavaScript ----------

#[derive(Serialize)]
pub struct LibraryItem {
    #[serde(flatten)]
    item: Item,
    favorite: bool,
    /// Sti til ferdig miniatyrbilde, hvis det er laget.
    thumb: Option<String>,
}

#[derive(Serialize)]
pub struct LibraryView {
    items: Vec<LibraryItem>,
    folders: Vec<FolderStatus>,
    thumb_dir: String,
}

#[derive(Serialize)]
pub struct Status {
    enabled: bool,
    monitors: Vec<Monitor>,
    /// Hva som vises på hver skjerm (sti), i samme rekkefølge som `monitors`.
    showing: Vec<Option<String>>,
    paused: Vec<Option<String>>,
    manual_pause: bool,
    error: Option<String>,
}

#[derive(Serialize)]
pub struct ViewState {
    item: Option<Item>,
    animate: bool,
    muted: bool,
    volume: u8,
    fit: String,
    speed: f64,
    transition: bool,
    paused: Option<String>,
    frame: bool,
    frame_size: u8,
    /// Fokusmodus: ikke lag låseskjermbilde eller meld farge fra dette bildet.
    focus: bool,
}

// ---------- Hjelpere ----------

fn cfg(app: &AppHandle) -> WallpaperSettings {
    app.state::<SettingsState>().get().wallpaper
}

fn thumb_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_cache_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("thumbs")
}

fn label(i: usize) -> String {
    format!("wallpaper-{i}")
}

fn rand_u64() -> u64 {
    let mut x = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42)
        | 1;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// Leser bibliotek-mappene på nytt. Returnerer true hvis noe har endret seg.
fn rescan(app: &AppHandle) -> bool {
    let c = cfg(app);
    let (items, folders) = library::scan(&c.folders);
    // Gi webvisningen lov til å lese filer i bibliotek-mappene (og bare der).
    let scope = app.asset_protocol_scope();
    for f in &folders {
        if f.exists {
            let _ = scope.allow_directory(&f.path, true);
        }
    }
    let td = thumb_dir(app);
    let _ = std::fs::create_dir_all(&td);
    let _ = scope.allow_directory(&td, false);

    let sig = library::signature(&items);
    let st = app.state::<WallpaperState>();
    let mut lib = st.lib.lock().unwrap();
    let changed = !lib.scanned || lib.signature != sig;
    *lib = Library { items, folders, signature: sig, scanned: true };
    changed
}

fn ensure_scanned(app: &AppHandle) {
    let scanned = app.state::<WallpaperState>().lib.lock().unwrap().scanned;
    if !scanned {
        rescan(app);
    }
}

pub(crate) fn items(app: &AppHandle) -> Vec<Item> {
    ensure_scanned(app);
    app.state::<WallpaperState>().lib.lock().unwrap().items.clone()
}

fn find_item(app: &AppHandle, path: &str) -> Option<Item> {
    if let Some(i) = items(app).into_iter().find(|i| i.path == path) {
        return Some(i);
    }
    // Fil utenfor biblioteket (skal ikke skje, men vær snill).
    let p = Path::new(path);
    let kind = library::kind_of(p)?;
    p.is_file().then(|| Item {
        path: path.to_string(),
        name: p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        category: String::new(),
        kind: kind.into(),
        size: 0,
        mtime: 0,
        thumb_key: String::new(),
    })
}

/// Hvilke skjermer som skal ha bakgrunnsvindu.
fn wanted_monitors(c: &WallpaperSettings, mons: &[Monitor]) -> Vec<usize> {
    if !c.enabled {
        return vec![];
    }
    if c.monitor_mode == "primary" {
        return vec![0];
    }
    (0..mons.len()).collect()
}

/// "Plass" i `current` som bestemmer bakgrunnen på skjerm `i`.
fn slot_for(c: &WallpaperSettings, i: usize) -> usize {
    if c.monitor_mode == "each" {
        i
    } else {
        0
    }
}

/// Hva som skal vises på skjerm `i`.
fn showing(app: &AppHandle, c: &WallpaperSettings, i: usize) -> Option<Item> {
    // Fokusmodus (spill i fokus): samme stillbilde på alle skjermer.
    if crate::modules::focus::active() {
        if let Some(p) = crate::modules::focus::image_path(app) {
            return Some(Item {
                path: p.to_string_lossy().into_owned(),
                name: "Fokusmodus".into(),
                category: String::new(),
                kind: "image".into(),
                size: 0,
                mtime: 0,
                thumb_key: "fokusmodus".into(),
            });
        }
    }
    let slot = slot_for(c, i);
    let wanted = c.current.get(slot).or_else(|| c.current.first()).cloned();
    if let Some(p) = wanted {
        if let Some(it) = find_item(app, &p) {
            return Some(it);
        }
    }
    // Ingenting valgt ennå: ta den første i biblioteket.
    items(app).into_iter().next()
}

fn notify(app: &AppHandle) {
    let _ = app.emit(EVT_CHANGED, ());
}

// ---------- Vinduer ----------

/// Lager/fjerner bakgrunnsvinduer så det stemmer med innstillingene og skjermene.
fn ensure_windows(app: &AppHandle) {
    let c = cfg(app);
    let mons = desktop::stable_monitors();
    let wanted = wanted_monitors(&c, &mons);
    let st = app.state::<WallpaperState>();
    {
        let mut rt = st.rt.lock().unwrap();
        if rt.monitors != mons {
            // Skjermoppsettet er endret: lag alle vinduene på nytt.
            for (i, _) in rt.attached.drain() {
                if let Some(w) = app.get_webview_window(&label(i)) {
                    let _ = w.destroy();
                }
            }
            rt.monitors = mons.clone();
            rt.paused = vec![None; mons.len()];
        }
    }
    // Fjern vinduer som ikke trengs lenger.
    for (lbl, w) in app.webview_windows() {
        if let Some(i) = lbl.strip_prefix("wallpaper-").and_then(|n| n.parse::<usize>().ok()) {
            if !wanted.contains(&i) {
                let _ = w.destroy();
                st.rt.lock().unwrap().attached.remove(&i);
            }
        }
    }
    if wanted.is_empty() {
        desktop::refresh_desktop();
        return;
    }
    for i in wanted {
        let lbl = label(i);
        match app.get_webview_window(&lbl) {
            None => {
                if let Err(e) = create_window(app, i, &mons[i]) {
                    log::error!("Kunne ikke lage bakgrunnsvindu {i}: {e}");
                    st.rt.lock().unwrap().error = Some(e.to_string());
                }
            }
            Some(w) => {
                let attached = st.rt.lock().unwrap().attached.get(&i).copied();
                let ok = attached.map(|(hw, p)| desktop::is_attached(hw, p)).unwrap_or(false);
                if !ok {
                    // F.eks. etter at Utforsker (explorer.exe) har startet på nytt.
                    crate::logfile::write(&format!("bakgrunn: kobler skjerm {i} på igjen"));
                    attach_on_main(app, i, &w, mons[i].clone());
                }
            }
        }
    }
}

fn create_window(app: &AppHandle, i: usize, m: &Monitor) -> tauri::Result<()> {
    // Eget WebView2-oppsett for bakgrunnen, så vi kan slå av at Edge/WebView2
    // stopper videoen fordi den tror vinduet er skjult bak noe.
    let win = WebviewWindowBuilder::new(app, label(i), WebviewUrl::App("wallpaper/wallpaper.html".into()))
        .title("Privat Desktop – wallpaper")
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .shadow(false)
        .inner_size(m.width as f64, m.height as f64)
        .background_color(tauri::window::Color(0, 0, 0, 255))
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .data_directory(crate::shared_webview::dir(app))
        .additional_browser_args(crate::shared_webview::ARGS)
        .build()?;

    let w = win.clone();
    win.on_window_event(move |e| match e {
        WindowEvent::CloseRequested { api, .. } => api.prevent_close(),
        WindowEvent::Destroyed => {
            w.state::<WallpaperState>().rt.lock().unwrap().attached.remove(&i);
        }
        _ => {}
    });
    attach_on_main(app, i, &win, m.clone());
    Ok(())
}

fn attach_on_main(app: &AppHandle, i: usize, win: &tauri::WebviewWindow, m: Monitor) {
    #[cfg(windows)]
    let hwnd = match win.hwnd() {
        Ok(h) => h.0 as isize,
        Err(_) => return,
    };
    #[cfg(not(windows))]
    let hwnd = {
        let _ = win;
        0isize
    };
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        let st = a.state::<WallpaperState>();
        match desktop::attach(hwnd, &m) {
            Ok(parent) => {
                let mut rt = st.rt.lock().unwrap();
                rt.attached.insert(i, (hwnd, parent));
                rt.error = None;
            }
            Err(e) => {
                log::error!("Bakgrunn: {e}");
                st.rt.lock().unwrap().error = Some(e);
            }
        }
    });
}

/// Fjerner alle bakgrunnsvinduer og viser Windows sin vanlige bakgrunn igjen.
pub fn shutdown(app: &AppHandle) {
    for (lbl, w) in app.webview_windows() {
        if lbl.starts_with("wallpaper-") {
            let _ = w.destroy();
        }
    }
    desktop::refresh_desktop();
}

// ---------- Bytte og rotasjon ----------

fn set_current(app: &AppHandle, slot: usize, path: String) {
    app.state::<SettingsState>().update(|s| {
        let cur = &mut s.wallpaper.current;
        if cur.len() <= slot {
            let fill = cur.first().cloned().unwrap_or_default();
            cur.resize(slot + 1, fill);
        }
        cur[slot] = path;
    });
    app.state::<WallpaperState>().rt.lock().unwrap().last_rotate = Some(Instant::now());
    notify(app);
}

/// Bytter til neste bakgrunn (tilfeldig eller i rekkefølge) på alle skjermer.
fn next(app: &AppHandle) {
    let c = cfg(app);
    let all = items(app);
    let mut pool: Vec<Item> = match c.rotate_source.as_str() {
        "favorites" => all.iter().filter(|i| c.favorites.contains(&i.path)).cloned().collect(),
        "category" => all.iter().filter(|i| i.category == c.rotate_category).cloned().collect(),
        _ => all.clone(),
    };
    if pool.is_empty() {
        pool = all;
    }
    if pool.is_empty() {
        return;
    }
    let mons = app.state::<WallpaperState>().rt.lock().unwrap().monitors.len().max(1);
    let slots = if c.monitor_mode == "each" { mons } else { 1 };
    let mut taken: Vec<String> = Vec::new();
    for slot in 0..slots {
        let cur = showing(app, &c, slot).map(|i| i.path);
        let pos = cur.as_ref().and_then(|p| pool.iter().position(|i| &i.path == p));
        let pick = if c.rotate_order == "order" {
            pool[pos.map(|p| (p + 1) % pool.len()).unwrap_or(0)].path.clone()
        } else {
            // Tilfeldig, men ikke den samme som nå (og ulik på hver skjerm hvis mulig).
            let mut choice = pool[(rand_u64() % pool.len() as u64) as usize].path.clone();
            for k in 0..12u64 {
                let bad = Some(&choice) == cur.as_ref() || taken.contains(&choice);
                if !bad || pool.len() <= slots {
                    break;
                }
                choice = pool[((rand_u64().wrapping_add(k * 7919)) % pool.len() as u64) as usize].path.clone();
            }
            choice
        };
        taken.push(pick.clone());
        app.state::<SettingsState>().update(|s| {
            let cur = &mut s.wallpaper.current;
            if cur.len() <= slot {
                cur.resize(slot + 1, String::new());
            }
            cur[slot] = pick;
        });
    }
    app.state::<WallpaperState>().rt.lock().unwrap().last_rotate = Some(Instant::now());
    notify(app);
}

// ---------- Bakgrunnstråd: pause, rotasjon, ny-skanning ----------

pub fn start(app: &AppHandle) {
    // v0.4: pause bare for fullskjerm (ikke når f.eks. Discord er maksimert),
    // og bare på skjermen der programmet er.
    app.state::<SettingsState>().update(|s| {
        let w = &mut s.wallpaper;
        if w.settings_version < 4 {
            if w.pause_when == "maximized" {
                w.pause_when = "fullscreen".into();
            }
            if w.pause_scope == "all" {
                w.pause_scope = "monitor".into();
            }
            w.settings_version = 4;
        }
        // v0.7.1: biblioteket flyttet fra D:\WallpaperLibrary til Dokumenter.
        if w.settings_version < 5 {
            let new = crate::settings::default_library();
            for f in w.folders.iter_mut() {
                if f.trim_end_matches('\\').eq_ignore_ascii_case("D:\\WallpaperLibrary") {
                    *f = new.clone();
                }
            }
            // Gamle valgte bakgrunner/favoritter peker på den gamle mappa: flytt stiene også.
            let fix = |p: &mut String| {
                const OLD: &str = "D:\\WallpaperLibrary";
                let matches = p.get(..OLD.len()).map(|h| h.eq_ignore_ascii_case(OLD)).unwrap_or(false);
                if matches {
                    *p = format!("{new}{}", &p[OLD.len()..]);
                }
            };
            w.current.iter_mut().for_each(fix);
            w.favorites.iter_mut().for_each(fix);
            w.settings_version = 5;
        }
    });
    let h = app.clone();
    std::thread::spawn(move || {
        rescan(&h);
        ensure_windows(&h);
        let mut tick: u64 = 0;
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            tick += 1;
            let c = cfg(&h);
            if !c.enabled {
                continue;
            }
            // Sjekk skjermer og at vinduene henger bak ikonene (hvert 3. sekund).
            if tick.is_multiple_of(3) {
                let mons = desktop::stable_monitors();
                let changed = h.state::<WallpaperState>().rt.lock().unwrap().monitors != mons;
                ensure_windows(&h);
                if changed {
                    notify(&h);
                }
            }
            update_pause(&h, &c);

            // Automatisk bytte.
            if c.rotate {
                let st = h.state::<WallpaperState>();
                let (due, all_paused) = {
                    let mut rt = st.rt.lock().unwrap();
                    let last = *rt.last_rotate.get_or_insert_with(Instant::now);
                    let due = last.elapsed() >= Duration::from_secs(c.rotate_minutes.max(1) as u64 * 60);
                    let all_paused = !rt.paused.is_empty() && rt.paused.iter().all(|p| p.is_some());
                    (due, all_paused)
                };
                // Ikke bytt mens du spiller; det tar igjen når du er tilbake.
                if due && !all_paused {
                    next(&h);
                }
            }

            // Se etter nye filer i biblioteket hvert 20. sekund.
            if tick.is_multiple_of(20) && rescan(&h) {
                let _ = h.emit(EVT_LIBRARY, ());
                notify(&h);
            }
        }
    });
}

fn update_pause(app: &AppHandle, c: &WallpaperSettings) {
    let st = app.state::<WallpaperState>();
    let (mons, manual) = {
        let rt = st.rt.lock().unwrap();
        (rt.monitors.clone(), rt.manual_pause)
    };
    if mons.is_empty() {
        return;
    }
    let mut reasons: Vec<Option<String>> = if manual {
        vec![Some("Paused by you".into()); mons.len()]
    } else if c.pause_on_battery && desktop::on_battery() {
        vec![Some("The PC is on battery / power saving".into()); mons.len()]
    } else {
        desktop::busy_monitors(&c.pause_when, &mons)
    };
    if c.pause_scope != "monitor" {
        if let Some(r) = reasons.iter().flatten().next().cloned() {
            reasons = vec![Some(r); mons.len()];
        }
    }
    let changed = {
        let mut rt = st.rt.lock().unwrap();
        let changed = rt.paused != reasons;
        rt.paused = reasons.clone();
        changed
    };
    if changed {
        notify(app);
        // Pauset (f.eks. spill i fullskjerm): be WebView2 frigjøre det den kan.
        for (i, r) in reasons.iter().enumerate() {
            if let Some(w) = app.get_webview_window(&label(i)) {
                crate::shared_webview::set_low_memory(&w, r.is_some());
            }
        }
    }
}

// ---------- Kommandoer for frontend ----------

#[tauri::command]
pub async fn wallpaper_library(app: AppHandle, rescan_now: bool) -> LibraryView {
    if rescan_now {
        if rescan(&app) {
            notify(&app);
        }
    } else {
        ensure_scanned(&app);
    }
    let c = cfg(&app);
    let td = thumb_dir(&app);
    let lib = app.state::<WallpaperState>();
    let lib = lib.lib.lock().unwrap();
    let items = lib
        .items
        .iter()
        .map(|i| {
            let t = td.join(format!("{}.jpg", i.thumb_key));
            LibraryItem {
                favorite: c.favorites.contains(&i.path),
                thumb: t.is_file().then(|| t.to_string_lossy().to_string()),
                item: i.clone(),
            }
        })
        .collect();
    LibraryView {
        items,
        folders: lib.folders.clone(),
        thumb_dir: td.to_string_lossy().to_string(),
    }
}

#[tauri::command]
pub fn wallpaper_status(app: AppHandle) -> Status {
    let c = cfg(&app);
    let st = app.state::<WallpaperState>();
    let (monitors, paused, manual_pause, error) = {
        let rt = st.rt.lock().unwrap();
        (rt.monitors.clone(), rt.paused.clone(), rt.manual_pause, rt.error.clone())
    };
    let wanted = wanted_monitors(&c, &monitors);
    let showing_list = (0..monitors.len())
        .map(|i| wanted.contains(&i).then(|| showing(&app, &c, i).map(|it| it.path)).flatten())
        .collect();
    Status { enabled: c.enabled, monitors, showing: showing_list, paused, manual_pause, error }
}

/// Det et bakgrunnsvindu trenger for å tegne seg selv.
#[tauri::command]
pub fn wallpaper_view(app: AppHandle, window: tauri::WebviewWindow) -> ViewState {
    let i: usize = window
        .label()
        .strip_prefix("wallpaper-")
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    let c = cfg(&app);
    let focus = crate::modules::focus::active();
    let paused = app
        .state::<WallpaperState>()
        .rt
        .lock()
        .unwrap()
        .paused
        .get(i)
        .cloned()
        .flatten();
    ViewState {
        item: showing(&app, &c, i),
        animate: c.animate,
        muted: c.muted,
        volume: c.volume,
        fit: c.fit.clone(),
        speed: c.speed,
        transition: c.transition,
        paused,
        frame: c.frame && !focus,
        frame_size: c.frame_size.min(40),
        focus,
    }
}

#[tauri::command]
pub fn wallpaper_get_config(app: AppHandle) -> WallpaperSettings {
    cfg(&app)
}

#[tauri::command]
pub async fn wallpaper_save_config(app: AppHandle, mut config: WallpaperSettings) {
    config.volume = config.volume.min(100);
    config.speed = config.speed.clamp(0.25, 2.0);
    config.rotate_minutes = config.rotate_minutes.clamp(1, 24 * 60);
    config.frame_size = config.frame_size.min(40);
    let old = cfg(&app);
    // Disse styres av egne kommandoer; ikke overskriv med en gammel kopi.
    config.current = old.current.clone();
    config.favorites = old.favorites.clone();
    let folders_changed = old.folders != config.folders;
    app.state::<SettingsState>().update(|s| s.wallpaper = config);
    if folders_changed {
        rescan(&app);
        let _ = app.emit(EVT_LIBRARY, ());
    }
    ensure_windows(&app);
    notify(&app);
}

/// Velg bakgrunn. `monitor` = None betyr alle skjermer.
#[tauri::command]
pub async fn wallpaper_set(app: AppHandle, path: String, monitor: Option<usize>) {
    crate::modules::focus::user_override(&app);
    let c = cfg(&app);
    match monitor {
        Some(m) if c.monitor_mode == "each" => set_current(&app, m, path),
        _ => {
            app.state::<SettingsState>().update(|s| {
                let n = s.wallpaper.current.len().max(1);
                s.wallpaper.current = vec![path.clone(); n];
            });
            app.state::<WallpaperState>().rt.lock().unwrap().last_rotate = Some(Instant::now());
            notify(&app);
        }
    }
}

#[tauri::command]
pub async fn wallpaper_next(app: AppHandle) {
    crate::modules::focus::user_override(&app);
    next(&app);
}

#[tauri::command]
pub fn wallpaper_favorite(app: AppHandle, path: String) -> bool {
    let mut now_fav = false;
    app.state::<SettingsState>().update(|s| {
        let f = &mut s.wallpaper.favorites;
        if let Some(pos) = f.iter().position(|p| p == &path) {
            f.remove(pos);
        } else {
            f.push(path.clone());
            now_fav = true;
        }
    });
    now_fav
}

#[tauri::command]
pub fn wallpaper_toggle_pause(app: AppHandle) -> bool {
    toggle_pause(&app)
}

pub fn toggle_pause(app: &AppHandle) -> bool {
    let on = {
        let st = app.state::<WallpaperState>();
        let mut rt = st.rt.lock().unwrap();
        rt.manual_pause = !rt.manual_pause;
        rt.manual_pause
    };
    update_pause(app, &cfg(app));
    notify(app);
    on
}

pub fn next_from_tray(app: &AppHandle) {
    let a = app.clone();
    std::thread::spawn(move || next(&a));
}

pub fn set_enabled(app: &AppHandle, enabled: bool) {
    app.state::<SettingsState>().update(|s| s.wallpaper.enabled = enabled);
    let a = app.clone();
    std::thread::spawn(move || {
        ensure_windows(&a);
        notify(&a);
    });
}

/// Lagrer et miniatyrbilde (JPEG, base64) som biblioteket har laget.
#[tauri::command]
pub fn wallpaper_save_thumb(app: AppHandle, key: String, data: String) -> Result<String, String> {
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("invalid key".into());
    }
    let b64 = data.split_once(',').map(|(_, b)| b).unwrap_or(&data);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| e.to_string())?;
    let dir = thumb_dir(&app);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join(format!("{key}.jpg"));
    std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().to_string())
}

/// Lar deg velge en mappe i Windows sin vanlige mappevelger.
#[tauri::command]
pub async fn wallpaper_pick_folder(app: AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog()
        .file()
        .set_title("Choose a folder with wallpapers")
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.to_string_lossy().to_string())
}

/// Åpner en mappe i Utforsker.
#[tauri::command]
pub fn wallpaper_open_folder(path: String) -> Result<(), String> {
    if !Path::new(&path).is_dir() {
        return Err("The folder doesn't exist".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Lager bibliotek-mappa med noen eksempel-kategorier.
#[tauri::command]
pub async fn wallpaper_create_folder(app: AppHandle, path: String) -> Result<(), String> {
    let root = PathBuf::from(&path);
    std::fs::create_dir_all(&root).map_err(|e| format!("Couldn't create {path}: {e}"))?;
    for cat in ["Natur", "Anime", "Spill", "Rolig"] {
        let _ = std::fs::create_dir_all(root.join(cat));
    }
    rescan(&app);
    let _ = app.emit(EVT_LIBRARY, ());
    Ok(())
}
