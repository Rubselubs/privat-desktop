//! App-dokken: en vannrett dokk nederst på skjermen (litt som på Mac), med runde
//! app-ikoner, prikk under apper som er åpne, og knapper for musikk og AI-chat.
//!
//!   mod.rs – (denne fila) vinduet, innstillinger og kommandoer
//!   preview.rs – forhåndsvisning av vinduene når musa er over en app
//!   win.rs – Windows: ikoner, start/fokus av apper, hvilke apper som er åpne,
//!            skjul oppgavelinja/skrivebordsikoner, fullskjerm-sjekk
//!
//! Dokken er IKKE et vanlig panel: den ligger midt nederst på hovedskjermen,
//! alltid synlig, men skjules mens et spill/program er i fullskjerm.
//! Frontend: `src/dock/`.
//!
//! VIKTIG: alle kommandoer her er `async`. En vanlig (synkron) kommando kjører
//! på hovedtråden, og hvis den lager et nytt vindu (f.eks. åpner AI-chatten
//! første gang) henger hele appen på Windows. Det var feilen i 0.4.0.

pub mod preview;
pub mod start;
mod tray;
pub(crate) mod win;

use crate::panels;
use crate::settings::{DockApp, SettingsState};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder, WindowEvent};

pub const LABEL: &str = "dock";
/// Høyde i logiske piksler (inkl. plass over ikonene til forstørrelse og navn).
const HEIGHT: f64 = 104.0;
/// Avstand fra bunnen av skjermen.
const MARGIN: f64 = 6.0;
/// Hvor mye plass nederst som holdes av til dokken når den erstatter oppgavelinja.
const RESERVE: f64 = 76.0;
/// Sendes når dokkens innstillinger/apper endres.
pub const EVT_DOCK: &str = "dock-changed";

#[derive(Default)]
pub struct DockState {
    icons: Mutex<HashMap<String, Option<Icon>>>,
    /// Har vi skjult skrivebordsikonene? (Da viser vi dem igjen når dokken slås av.)
    we_hid_icons: AtomicBool,
    /// Har vi slått på auto-skjul av oppgavelinja? (Da slås det av igjen ved avslutning.)
    we_hid_taskbar: AtomicBool,
    /// Bredden dokken trenger (logiske piksler), meldt fra dock.js.
    width: Mutex<f64>,
    /// Skjult fordi et spill/program er i fullskjerm.
    hidden_for_fullscreen: AtomicBool,
    /// Dokken holder av plass nederst (som oppgavelinja).
    appbar: AtomicBool,
    /// Synlig dokk i vinduets logiske piksler (left, top, right, bottom), meldt fra dock.js.
    hit: Mutex<[f64; 4]>,
}

fn dock_hwnd(app: &AppHandle) -> isize {
    #[cfg(windows)]
    {
        app.get_webview_window(LABEL)
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as isize)
            .unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        0
    }
}

/// Hold av / slipp plassen nederst (bare når oppgavelinja er skjult).
fn update_appbar(app: &AppHandle) {
    let st = app.state::<DockState>();
    let want = st.we_hid_taskbar.load(Ordering::Relaxed) && app.get_webview_window(LABEL).is_some();
    let hwnd = dock_hwnd(app);
    if want {
        let scale = app
            .primary_monitor()
            .ok()
            .flatten()
            .map(|m| m.scale_factor())
            .unwrap_or(1.0);
        win::appbar_set(hwnd, (RESERVE * scale).round() as i32);
        st.appbar.store(true, Ordering::Relaxed);
    } else if st.appbar.swap(false, Ordering::Relaxed) {
        win::appbar_remove(hwnd);
    }
}

#[derive(Clone, Serialize)]
pub struct Icon {
    w: u32,
    h: u32,
    /// RGBA-piksler, base64.
    rgba: String,
}

#[derive(Serialize)]
pub struct DockView {
    apps: Vec<DockApp>,
    hide_desktop_icons: bool,
    hide_taskbar: bool,
    smart_popup_positioning: bool,
    popup_direction: String,
    scale_pct: u32,
    music: bool,
    chat: bool,
    claude: bool,
    sysmon: bool,
    bdo: bool,
}

const EXTS: &[&str] = &["lnk", "url", "exe", "appref-ms", "bat", "cmd"];

pub(crate) fn is_app_file(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// "Discord - Snarvei.lnk" → "Discord"
pub(crate) fn nice_name(p: &Path) -> String {
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut n = stem.as_str();
    for suf in [" - Snarvei", " - Shortcut", " – Snarvei", " – Shortcut"] {
        if let Some(x) = n.strip_suffix(suf) {
            n = x;
        }
    }
    n.trim().to_string()
}

pub(crate) fn app_entry(path: &Path) -> DockApp {
    DockApp { path: path.to_string_lossy().to_string(), name: nice_name(path) }
}

fn panel_visible(app: &AppHandle, label: &str) -> bool {
    app.get_webview_window(label)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

fn notify(app: &AppHandle) {
    let _ = app.emit(EVT_DOCK, ());
}

// ---------- Skrivebordssnarveier ----------

fn desktop_dirs(app: &AppHandle) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(d) = app.path().desktop_dir() {
        v.push(d);
    }
    if let Ok(p) = std::env::var("PUBLIC") {
        v.push(PathBuf::from(p).join("Desktop"));
    }
    v
}

/// Appene som er festet til Windows-oppgavelinja, i samme rekkefølge som der (så godt det går).
fn taskbar_pins() -> Vec<DockApp> {
    let Ok(ad) = std::env::var("APPDATA") else { return Vec::new() };
    let dir = PathBuf::from(ad).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut v: Vec<(std::time::SystemTime, DockApp)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_app_file(p))
        .map(|p| {
            let t = std::fs::metadata(&p).and_then(|m| m.created()).unwrap_or(std::time::UNIX_EPOCH);
            (t, app_entry(&p))
        })
        .collect();
    // Eldste først er omtrent rekkefølgen de ble festet i.
    v.sort_by_key(|(t, _)| *t);
    v.into_iter().map(|(_, a)| a).collect()
}

/// Bytter dokkens apper ut med appene fra oppgavelinja. Returnerer antall.
fn import_taskbar(app: &AppHandle, replace: bool) -> usize {
    let pins = taskbar_pins();
    if pins.is_empty() {
        return 0;
    }
    let n = pins.len();
    app.state::<SettingsState>().update(|s| {
        if replace {
            s.dock.apps = pins;
        } else {
            for a in pins {
                if !s.dock.apps.iter().any(|x| x.path.eq_ignore_ascii_case(&a.path)) {
                    s.dock.apps.push(a);
                }
            }
        }
        s.dock.imported = true;
    });
    n
}

/// Henter snarveier fra skrivebordet (ditt eget + "Felles skrivebord").
/// Returnerer hvor mange nye som ble lagt til.
fn import_desktop(app: &AppHandle) -> usize {
    let mut found: Vec<DockApp> = Vec::new();
    for dir in desktop_dirs(app) {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && is_app_file(&p) {
                found.push(app_entry(&p));
            }
        }
    }
    found.sort_by_key(|a| a.name.to_lowercase());
    let mut added = 0;
    app.state::<SettingsState>().update(|s| {
        for a in found {
            let dup = s.dock.apps.iter().any(|x| x.path.eq_ignore_ascii_case(&a.path) || x.name.eq_ignore_ascii_case(&a.name));
            if !dup {
                s.dock.apps.push(a);
                added += 1;
            }
        }
        s.dock.imported = true;
    });
    added
}

// ---------- Vinduet ----------

pub fn start(app: &AppHandle) {
    // Hovedtråden: følg med på hvilket vindu som er aktivt (klikk = minimer når fremst).
    win::watch_foreground();
    // Artex Start (egen Start-meny + Win-tasten).
    start::start(app);
    let mut s = app.state::<SettingsState>().get().dock;
    // 0.7: dokken erstatter oppgavelinja: bruk appene som er festet der, og skjul linja.
    if s.source_version < 2 {
        let n = import_taskbar(app, true);
        log::info!("dokk: hentet {n} apper fra oppgavelinja");
        app.state::<SettingsState>().update(|x| {
            x.dock.source_version = 2;
            x.dock.hide_taskbar = true;
        });
        s = app.state::<SettingsState>().get().dock;
    }
    if !s.imported {
        import_desktop(app);
    }
    if s.enabled {
        log::info!("dokk: lager vindu ({} apper)", s.apps.len());
        if let Err(e) = create_window(app) {
            log::error!("Kunne ikke lage app-dokken: {e}");
        }
    }
    apply_desktop_icons(app);
    apply_taskbar(app);

    spawn_passthrough(app);

    // Skjul dokken mens et spill/program er i fullskjerm, og hold den på plass.
    let h = app.clone();
    std::thread::spawn(move || {
        let mut tick = 0u32;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            tick += 1;
            let Some(w) = h.get_webview_window(LABEL) else { continue };
            #[cfg(windows)]
            let hwnd = w.hwnd().map(|x| x.0 as isize).unwrap_or(0);
            #[cfg(not(windows))]
            let hwnd = 0isize;
            let h2 = h.clone();
            let _ = h.run_on_main_thread(move || {
                let st = h2.state::<DockState>();
                let full = win::fullscreen_app_on_primary();
                if full != st.hidden_for_fullscreen.swap(full, Ordering::Relaxed) {
                    log::info!("dokk: {}", if full { "skjules (fullskjerm)" } else { "vises igjen" });
                }
                win::show_dock(hwnd, !full);
            });
            // Skjermoppsett/oppgavelinje kan endres: plasser på nytt av og til.
            // Oppgavelinja holdes skjult hele tiden (sjekkes hvert halve sekund, billig).
            if h.state::<DockState>().we_hid_taskbar.load(Ordering::Relaxed) {
                win::ensure_taskbar_hidden();
            }
            if tick % 6 == 0 {
                let _ = place(&h, &w);
            }
            // Utforsker kan glemme plassen (f.eks. etter omstart): be om den igjen.
            if tick % 60 == 0 {
                update_appbar(&h);
            }
        }
    });
}

fn create_window(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let w0 = {
        let st = app.state::<DockState>();
        let mut g = st.width.lock().unwrap();
        if *g < 1.0 {
            *g = 600.0;
        }
        *g
    };
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("dock/dock.html".into()))
        .title("Artex – apps")
        .data_directory(crate::shared_webview::dir(app))
        .additional_browser_args(crate::shared_webview::ARGS)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .inner_size(w0, HEIGHT)
        .build()?;
    place(app, &win)?;
    win.show()?;
    let w = win.clone();
    win.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            // Alt+F4 på dokken: bare skjul den (slå på igjen fra ikonet ved klokka).
            api.prevent_close();
            let a = w.app_handle().clone();
            std::thread::spawn(move || set_enabled(&a, false));
        }
    });
    Ok(())
}

/// Midt nederst på hovedskjermen, rett over oppgavelinja (eller helt nederst
/// når oppgavelinja er skjult).
fn place(app: &AppHandle, win: &tauri::WebviewWindow) -> tauri::Result<()> {
    if crate::modules::wallpaper::desktop::monitors_settling() {
        return Ok(()); // vent til skjermene har roet seg
    }
    let Some(m) = app.primary_monitor()?.or(win.current_monitor()?) else { return Ok(()) };
    let scale = m.scale_factor();
    let wa = m.work_area();
    let mon = m.size();
    let want = *app.state::<DockState>().width.lock().unwrap();
    let w = ((want * scale).round() as u32).min(wa.size.width.saturating_sub(40)).max(200);
    let h = (HEIGHT * scale).round() as u32;
    let margin = (MARGIN * scale).round() as i32;
    // Holder dokken av plass selv (oppgavelinja skjult): helt nederst på skjermen.
    // Ellers rett over oppgavelinja.
    let bottom = if app.state::<DockState>().appbar.load(Ordering::Relaxed) {
        m.position().y + mon.height as i32
    } else {
        wa.position.y + wa.size.height as i32
    };
    let x = m.position().x + (mon.width as i32 - w as i32) / 2;
    let pos = PhysicalPosition::new(x, bottom - h as i32 - margin);
    let size = PhysicalSize::new(w, h);
    if win.outer_position().ok() != Some(pos) {
        win.set_position(pos)?;
    }
    if win.inner_size().ok() != Some(size) {
        win.set_size(size)?;
    }
    Ok(())
}

pub fn set_enabled(app: &AppHandle, on: bool) {
    app.state::<SettingsState>().update(|s| s.dock.enabled = on);
    if on {
        let _ = create_window(app);
    } else if let Some(w) = app.get_webview_window(LABEL) {
        if app.state::<DockState>().appbar.swap(false, Ordering::Relaxed) {
            win::appbar_remove(dock_hwnd(app));
        }
        let _ = w.destroy();
    }
    apply_desktop_icons(app);
    apply_taskbar(app);
    let _ = app.emit("dock-enabled", on);
}

/// Skjuler Windows-ikonene når dokken er på og valget er slått på;
/// viser dem igjen hvis det var vi som skjulte dem.
fn apply_desktop_icons(app: &AppHandle) {
    let s = app.state::<SettingsState>().get().dock;
    let st = app.state::<DockState>();
    let hide = s.enabled && s.hide_desktop_icons;
    if hide {
        if win::set_desktop_icons_visible(false) {
            st.we_hid_icons.store(true, Ordering::Relaxed);
        }
    } else if st.we_hid_icons.swap(false, Ordering::Relaxed) {
        win::set_desktop_icons_visible(true);
    }
}

/// Kalles når appen avsluttes: vis skrivebordsikonene igjen hvis vi skjulte dem.
pub fn shutdown(app: &AppHandle) {
    // Vinduer vi har sendt til tray må tilbake, ellers blir de usynlige for godt.
    for p in std::mem::take(&mut *PARKED.lock().unwrap()) {
        win::restore_windows(&p.hwnds);
    }
    let st = app.state::<DockState>();
    if st.appbar.swap(false, Ordering::Relaxed) {
        win::appbar_remove(dock_hwnd(app));
    }
    if st.we_hid_icons.swap(false, Ordering::Relaxed) {
        win::set_desktop_icons_visible(true);
    }
    if st.we_hid_taskbar.swap(false, Ordering::Relaxed) {
        win::set_taskbar_hidden(false);
    }
}

/// Oppgavelinja: auto-skjul når dokken er på og valget er slått på (den kommer
/// fram når du peker helt nederst eller trykker Windows-tasten).
fn apply_taskbar(app: &AppHandle) {
    let s = app.state::<SettingsState>().get().dock;
    let st = app.state::<DockState>();
    if s.enabled && s.hide_taskbar {
        // Auto-skjul + skjul linja helt (auto-skjul alene virket ikke hos alle).
        win::set_taskbar_hidden(true);
        st.we_hid_taskbar.store(true, Ordering::Relaxed);
    } else if st.we_hid_taskbar.swap(false, Ordering::Relaxed) {
        win::set_taskbar_hidden(false);
    }
    // Arbeidsområdet endres litt etter; hold av plass og flytt dokken når det har skjedd.
    let a = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        update_appbar(&a);
        std::thread::sleep(Duration::from_millis(300));
        if let Some(w) = a.get_webview_window(LABEL) {
            let _ = place(&a, &w);
        }
    });
}

/// Kalles fra panels.rs når musikk/chat vises eller skjules (lyser opp knappene).
pub fn panel_changed(app: &AppHandle) {
    let _ = app.emit(
        "dock-panels",
        (
            panel_visible(app, "music"),
            panel_visible(app, "chat"),
            panel_visible(app, "claude"),
            panel_visible(app, "sysmon"),
            panel_visible(app, "bdo"),
        ),
    );
}

// ---------- Kommandoer ----------

#[tauri::command]
pub async fn dock_get(app: AppHandle) -> DockView {
    crate::startup_ok();
    let s = app.state::<SettingsState>().get().dock;
    DockView {
        apps: s.apps,
        hide_desktop_icons: s.hide_desktop_icons,
        hide_taskbar: s.hide_taskbar,
        smart_popup_positioning: s.smart_popup_positioning,
        popup_direction: s.popup_direction,
        scale_pct: s.scale_pct.clamp(85, 100),
        music: panel_visible(&app, "music"),
        chat: panel_visible(&app, "chat"),
        claude: panel_visible(&app, "claude"),
        sysmon: panel_visible(&app, "sysmon"),
        bdo: panel_visible(&app, "bdo"),
    }
}

#[tauri::command]
pub async fn dock_popup_positioning_set(
    app: AppHandle,
    smart: Option<bool>,
    direction: Option<String>,
) {
    app.state::<SettingsState>().update(|s| {
        if let Some(smart) = smart {
            s.dock.smart_popup_positioning = smart;
        }
        if let Some(direction) = direction {
            if matches!(direction.as_str(), "up" | "down" | "left" | "right") {
                s.dock.popup_direction = direction;
            }
        }
    });
}

/// Dock size in percent, kept between 85 and 100 so the UI cannot break.
/// The visible dock rectangle (logical px in the dock window). The rest of the window lets the mouse through.
#[tauri::command]
pub async fn dock_hit_rect(app: AppHandle, left: f64, top: f64, right: f64, bottom: f64) {
    *app.state::<DockState>().hit.lock().unwrap() = [left, top, right, bottom];
}

#[tauri::command]
pub async fn dock_scale_set(app: AppHandle, pct: u32) {
    app.state::<SettingsState>().update(|s| s.dock.scale_pct = pct.clamp(85, 100));
}

/// Lagrer ny rekkefølge / fjernede apper.
#[tauri::command]
pub async fn dock_save_apps(app: AppHandle, apps: Vec<DockApp>) {
    app.state::<SettingsState>().update(|s| s.dock.apps = apps);
}

#[tauri::command]
pub async fn dock_launch(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || if unpark(&path) { Ok(()) } else { win::launch_or_focus(&path) })
        .await
        .map_err(|e| e.to_string())?
}

// ---------- Originale ikoner for nettleser-apper (PWA) ----------
// Brave/Chrome/Edge lagrer appens egne ikoner (fra nettsiden, f.eks. Google Dokumenter sitt
// blå ark) som PNG opptil 512 px. De er mye skarpere enn ikonet Windows lager av snarveien.

fn user_data_dirs(browser: &str) -> Vec<PathBuf> {
    let Ok(la) = std::env::var("LOCALAPPDATA") else { return Vec::new() };
    let la = PathBuf::from(la);
    let b = browser.to_lowercase();
    let mut v = Vec::new();
    if b.contains("brave") {
        v.push(la.join("BraveSoftware\\Brave-Browser\\User Data"));
    }
    if b.contains("chrome") && !b.contains("brave") {
        v.push(la.join("Google\\Chrome\\User Data"));
    }
    if b.contains("edge") {
        v.push(la.join("Microsoft\\Edge\\User Data"));
    }
    if v.is_empty() {
        v.push(la.join("BraveSoftware\\Brave-Browser\\User Data"));
        v.push(la.join("Google\\Chrome\\User Data"));
        v.push(la.join("Microsoft\\Edge\\User Data"));
    }
    v
}

/// (nettleser, app-id, profil) for en nettleser-app, fra snarveien eller AppUserModelID.
fn pwa_of(path: &str) -> Option<(String, String, Option<String>)> {
    if let Some(i) = path.find("_crx_") {
        let id: String = path[i + 5..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let browser = path.get(..i).unwrap_or("").to_string();
        return (id.len() >= 16).then_some((browser, id, None));
    }
    let (target, args) = win::link_target_args(path)?;
    let arg = |k: &str| {
        args.split_whitespace()
            .find_map(|a| a.trim_matches('"').strip_prefix(k).map(|v| v.trim_matches('"').to_string()))
    };
    let id = arg("--app-id=")?;
    Some((target, id, arg("--profile-directory=")))
}

/// Bredde i en PNG (fra headeren).
fn png_width(b: &[u8]) -> u32 {
    if b.len() > 24 && b.starts_with(&[0x89, b'P', b'N', b'G']) {
        u32::from_be_bytes([b[16], b[17], b[18], b[19]])
    } else {
        0
    }
}

/// Største PNG i en mappe (og undermapper), maks 512 px.
fn best_png(dir: &Path, depth: u32, best: &mut Option<(u32, Vec<u8>)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 3 && !p.file_name().map(|n| n.to_string_lossy().contains("Monochrome")).unwrap_or(false) {
                best_png(&p, depth + 1, best);
            }
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) {
            if let Ok(b) = std::fs::read(&p) {
                let w = png_width(&b);
                if w > 0 && w <= 512 && best.as_ref().map_or(true, |(bw, _)| w > *bw) {
                    *best = Some((w, b));
                }
            }
        }
    }
}

/// Største bilde i en .ico som er lagret som PNG (moderne ikoner er det).
fn ico_png(b: &[u8]) -> Option<Vec<u8>> {
    if b.len() < 6 || b[0..4] != [0, 0, 1, 0] {
        return None;
    }
    let n = u16::from_le_bytes([b[4], b[5]]) as usize;
    let mut best: Option<(u32, Vec<u8>)> = None;
    for i in 0..n {
        let d = 6 + i * 16;
        if d + 16 > b.len() {
            break;
        }
        let size = u32::from_le_bytes([b[d + 8], b[d + 9], b[d + 10], b[d + 11]]) as usize;
        let off = u32::from_le_bytes([b[d + 12], b[d + 13], b[d + 14], b[d + 15]]) as usize;
        let Some(img) = b.get(off..off + size) else { continue };
        let w = png_width(img);
        if w > 0 && best.as_ref().map_or(true, |(bw, _)| w > *bw) {
            best = Some((w, img.to_vec()));
        }
    }
    best.map(|(_, v)| v)
}

/// Ikoner vi har funnet før lagres på disk, så de overlever omstart/oppdatering
/// selv om nettleseren en gang ikke gir dem fra seg.
fn icon_cache_file(path: &str) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.to_lowercase().hash(&mut h);
    crate::logfile::dir().join("ikon-cache").join(format!("{:016x}.png", h.finish()))
}

pub(crate) fn pwa_icon_png(path: &str) -> Option<Vec<u8>> {
    let cache = icon_cache_file(path);
    let r = pwa_icon_inner(path);
    if let Some(b) = &r {
        if std::fs::read(&cache).ok().as_deref() != Some(b.as_slice()) {
            let _ = std::fs::create_dir_all(cache.parent().unwrap());
            let _ = std::fs::write(&cache, b);
        }
        return r;
    }
    if let Ok(b) = std::fs::read(&cache) {
        if png_width(&b) > 0 {
            return Some(b);
        }
    }
    if r.is_none() && (path.contains("_crx_") || path.to_lowercase().ends_with(".lnk")) {
        if let Some((t, id, _)) = pwa_of(path) {
            crate::logfile::write(&format!("ikon: fant ikke app-ikon for {path} ({t}, {id})"));
        }
    }
    r
}

fn pwa_icon_inner(path: &str) -> Option<Vec<u8>> {
    let (browser, id, profile) = pwa_of(path)?;
    // Først nettleseren snarveien peker på, så alle de andre (hvis gjenkjenningen bommer).
    let mut dirs = user_data_dirs(&browser);
    for d in user_data_dirs("") {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    for ud in dirs {
        let mut profiles: Vec<PathBuf> = Vec::new();
        if let Some(p) = &profile {
            profiles.push(ud.join(p));
        }
        if let Ok(rd) = std::fs::read_dir(&ud) {
            profiles.extend(rd.flatten().map(|e| e.path()).filter(|p| p.join("Web Applications").is_dir()));
        }
        for prof in &profiles {
            let wa = prof.join("Web Applications");
            // 1) Ikonene fra nettsidens manifest (PNG opptil 512 px).
            let mut best = None;
            for d in id_dirs(&wa.join("Manifest Resources"), &id, "") {
                best_png(&d, 0, &mut best);
            }
            if let Some((_, b)) = best {
                return Some(b);
            }
        }
        for prof in &profiles {
            // 2) Ikonet nettleseren lagde til snarveien (.ico i _crx_<id>).
            for d in id_dirs(&prof.join("Web Applications"), &id, "_crx_") {
            let Ok(rd) = std::fs::read_dir(d) else { continue };
            for e in rd.flatten() {
                if e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("ico")) {
                    if let Some(png) = std::fs::read(e.path()).ok().and_then(|b| ico_png(&b)) {
                        return Some(png);
                    }
                }
            }
            }
        }
    }
    None
}

/// Mapper for app-id-en. Windows-ID-en (AUMID) kan ha en forkortet id
/// (f.eks. 26 av 32 tegn), så godta mapper som starter med den.
fn id_dirs(parent: &Path, id: &str, prefix: &str) -> Vec<PathBuf> {
    let exact = parent.join(format!("{prefix}{id}"));
    if exact.is_dir() {
        return vec![exact];
    }
    let want = format!("{prefix}{id}").to_lowercase();
    std::fs::read_dir(parent)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(&want)))
                .collect()
        })
        .unwrap_or_default()
}

/// Appens originale ikon som PNG (data-URL), bare for nettleser-apper. Ellers null.
#[tauri::command]
pub async fn app_icon_png(path: String) -> Option<String> {
    let b = tauri::async_runtime::spawn_blocking(move || pwa_icon_png(&path)).await.ok()??;
    use base64::Engine;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
}

/// For «Artex»: start (eller hent fram) et program fra en snarvei/sti.
pub fn launch_path(path: &str) -> Result<(), String> {
    win::launch_or_focus(path)
}

/// Henter frem et bestemt åpent vindu (fra listen over andre åpne programmer).
#[tauri::command]
pub async fn dock_focus(hwnd: isize) -> bool {
    tauri::async_runtime::spawn_blocking(move || win::focus_or_minimize(hwnd)).await.unwrap_or(false)
}

/// "Force end" på en app i dokken (festet: path, åpent vindu: hwnd).
#[tauri::command]
pub async fn dock_force_end(path: String, hwnd: Option<isize>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || win::force_end(&path, hwnd.unwrap_or(0)))
        .await
        .map_err(|e| e.to_string())?
}

/// Fester et åpent program i dokken (også Store-apper og nettleser-apper).
#[tauri::command]
pub async fn dock_pin(app: AppHandle, path: String, name: String) -> bool {
    let path = win::steam_fix(&path);
    let is_shell = path.to_ascii_lowercase().starts_with("shell:appsfolder\\");
    let p = PathBuf::from(&path);
    if !is_shell && !(p.is_file() && is_app_file(&p)) {
        return false;
    }
    let name = if name.trim().is_empty() { nice_name(&p) } else { name };
    let mut added = false;
    app.state::<SettingsState>().update(|s| {
        if !s.dock.apps.iter().any(|x| x.path.eq_ignore_ascii_case(&path)) {
            s.dock.apps.push(DockApp { path: path.clone(), name });
            added = true;
        }
    });
    notify(&app);
    added
}

/// Viser de skjulte ikonene i systemstatusfeltet (^) ved å vise oppgavelinja et øyeblikk.
/// Brukes bare hvis lista under ikke virker.
#[tauri::command]
pub async fn dock_tray() {
    let _ = tauri::async_runtime::spawn_blocking(win::tray_peek).await;
}

/// Ikonene i systemstatusfeltet (navn), så dokken kan vise dem i sin egen meny.
#[tauri::command]
pub async fn dock_tray_list() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(win::tray_list).await.unwrap_or_default()
}

/// Klikker på et ikon i systemstatusfeltet uten å vise oppgavelinja.
#[tauri::command]
pub async fn dock_tray_click(name: String) -> bool {
    tauri::async_runtime::spawn_blocking(move || win::tray_click(&name)).await.unwrap_or(false)
}

// ---------- Tray-boksen over ^-knappen (som «Vis skjulte ikoner» på oppgavelinja) ----------

const TRAY: &str = "trayflyout";

/// Tray-ikonene med ekte bilder.
#[tauri::command]
pub async fn dock_tray_items() -> Vec<tray::TrayItem> {
    tauri::async_runtime::spawn_blocking(tray::items).await.unwrap_or_default()
}

// ---------- "Send to tray": skjulte vinduer i vår egen tray (^) ----------

#[derive(Clone, serde::Serialize)]
pub struct Parked {
    pub path: String,
    pub name: String,
    hwnds: Vec<isize>,
}
static PARKED: std::sync::Mutex<Vec<Parked>> = std::sync::Mutex::new(Vec::new());

fn parked_pruned() -> Vec<Parked> {
    let mut l = PARKED.lock().unwrap();
    for p in l.iter_mut() {
        p.hwnds.retain(|h| win::still_parked(*h));
    }
    l.retain(|p| !p.hwnds.is_empty());
    l.clone()
}

/// Hent fram et vindu som ligger i tray. Gir true hvis path var der.
fn unpark(path: &str) -> bool {
    let p = {
        let mut l = PARKED.lock().unwrap();
        let Some(i) = l.iter().position(|p| p.path.eq_ignore_ascii_case(path)) else { return false };
        l.remove(i)
    };
    crate::logfile::write(&format!("dokk: hent fram «{}» fra tray", p.path));
    win::restore_windows(&p.hwnds)
}

/// Hent fram et vindu i tray ut fra programmets exe (brukes av tray-ikonene, f.eks.
/// Black Desert sitt eget ikon når spillet er sendt til tray fra dokken).
pub(crate) fn unpark_exe(exe: &str) -> bool {
    let exe = exe.to_lowercase();
    if exe.is_empty() {
        return false;
    }
    let path = PARKED
        .lock()
        .unwrap()
        .iter()
        .find(|p| {
            // Samme exe, eller launcheren til spillet (BlackDesertLauncher.exe ↔ BlackDesert64.exe).
            p.path.eq_ignore_ascii_case(&exe)
                || p.hwnds.iter().any(|h| {
                    let w = win::window_exe(*h).unwrap_or_default();
                    w == exe || win::game_launcher(&w).as_deref() == Some(exe.as_str())
                })
        })
        .map(|p| p.path.clone());
    path.map(|p| unpark(&p)).unwrap_or(false)
}

#[tauri::command]
pub async fn dock_to_tray(path: String, name: String, hwnd: Option<isize>) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        let hwnds = win::hide_to_tray(&path, hwnd.unwrap_or(0));
        if hwnds.is_empty() {
            return false;
        }
        let mut l = PARKED.lock().unwrap();
        if let Some(p) = l.iter_mut().find(|p| p.path.eq_ignore_ascii_case(&path)) {
            p.hwnds.extend(hwnds);
        } else {
            l.push(Parked { path, name, hwnds });
        }
        true
    })
    .await
    .unwrap_or(false)
}

#[tauri::command]
pub async fn dock_parked() -> Vec<Parked> {
    tauri::async_runtime::spawn_blocking(parked_pruned).await.unwrap_or_default()
}

#[tauri::command]
pub async fn dock_unpark(app: AppHandle, path: String) -> bool {
    if let Some(w) = app.get_webview_window(TRAY) {
        let _ = w.hide();
    }
    tauri::async_runtime::spawn_blocking(move || unpark(&path)).await.unwrap_or(false)
}

/// Venstreklikk (åpne) eller høyreklikk (appens egen meny) på det ekte tray-ikonet.
#[tauri::command]
pub async fn dock_tray_activate(app: AppHandle, name: String, exe: Option<String>, promoted: bool, right: bool) -> bool {
    let exe = exe.unwrap_or_default();
    if let Some(w) = app.get_webview_window(TRAY) {
        let _ = w.hide();
    }
    let ok = tauri::async_runtime::spawn_blocking(move || tray::activate(&name, &exe, promoted, right))
        .await
        .unwrap_or(false);
    if !ok {
        // Fant ikke ikonet: vis Windows sitt eget felt i stedet.
        let _ = tauri::async_runtime::spawn_blocking(win::tray_peek).await;
    }
    ok
}

/// Åpner tray-boksen over ^-knappen. `x`/`y` = midten/toppen av knappen i dokken (logiske piksler).
#[tauri::command]
pub async fn dock_tray_flyout(
    app: AppHandle,
    x: f64,
    y: f64,
    anchor_width: f64,
    anchor_height: f64,
) -> Result<(), String> {
    open_flyout(&app, TRAY, "dock/tray.html", "System tray", "tray-open", x, y, anchor_width, anchor_height)
}

/// Boksen vet hvor stor den blir; plasser den over ^-knappen og vis den.
#[tauri::command]
pub async fn tray_flyout_place(app: AppHandle, w: f64, h: f64) -> Result<(), String> {
    place_flyout(&app, TRAY, w, h)
}

const BOOST: &str = "boostflyout";

/// Lydboost-panelet over volumknappen (Equalizer APO).
#[tauri::command]
pub async fn dock_boost_flyout(
    app: AppHandle,
    x: f64,
    y: f64,
    anchor_width: f64,
    anchor_height: f64,
) -> Result<(), String> {
    volpop_hide(&app);
    open_flyout(&app, BOOST, "dock/boost.html", "Sound boost", "boost-open", x, y, anchor_width, anchor_height)
}

/// Lydmikseren i lydboost-panelet: åpne programmer med eget volum.
#[tauri::command]
pub async fn dock_mixer_get() -> Vec<crate::modules::music::volume::MixApp> {
    tauri::async_runtime::spawn_blocking(crate::modules::music::volume::mixer).await.unwrap_or_default()
}

#[tauri::command]
pub async fn dock_mixer_set(exe: String, volume: Option<u8>, mute: Option<bool>) {
    let _ = tauri::async_runtime::spawn_blocking(move || crate::modules::music::volume::mixer_set(&exe, volume, mute)).await;
}

#[tauri::command]
pub async fn boost_flyout_place(app: AppHandle, w: f64, h: f64) -> Result<(), String> {
    place_flyout(&app, BOOST, w, h)
}

static FLY_ANCHOR: Mutex<Option<(String, i32, i32, i32, i32)>> = Mutex::new(None);

fn open_flyout(
    app: &AppHandle,
    label: &str,
    url: &str,
    title: &str,
    ev: &str,
    x: f64,
    y: f64,
    anchor_width: f64,
    anchor_height: f64,
) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(label) {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
            return Ok(());
        }
    }
    let dock = app.get_webview_window(LABEL).ok_or("ingen dokk")?;
    let pos = dock.outer_position().map_err(|e| e.to_string())?;
    let scale = dock.scale_factor().unwrap_or(1.0);
    let anchor = (
        pos.x + (x * scale).round() as i32,
        pos.y + (y * scale).round() as i32,
        (anchor_width * scale).round() as i32,
        (anchor_height * scale).round() as i32,
    );
    *FLY_ANCHOR.lock().unwrap() = Some((label.to_string(), anchor.0, anchor.1, anchor.2, anchor.3));
    match app.get_webview_window(label) {
        Some(w) => {
            let _ = w.emit(ev, ());
        }
        None => {
            let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
                .title(title)
                .data_directory(crate::shared_webview::dir(app))
                .additional_browser_args(crate::shared_webview::ARGS)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .resizable(false)
                .skip_taskbar(true)
                .always_on_top(true)
                .visible(false)
                .inner_size(240.0, 120.0)
                .build()
                .map_err(|e| e.to_string())?;
            let w2 = w.clone();
            w.on_window_event(move |e| match e {
                WindowEvent::Focused(false) => {
                    let _ = w2.hide();
                }
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let _ = w2.hide();
                }
                _ => {}
            });
        }
    }
    Ok(())
}

fn place_flyout(app: &AppHandle, label: &str, w: f64, h: f64) -> Result<(), String> {
    let win = app.get_webview_window(label).ok_or("ingen boks")?;
    let scale = win.scale_factor().unwrap_or(1.0);
    let (ax, top, anchor_width, anchor_height) = FLY_ANCHOR
        .lock()
        .unwrap()
        .clone()
        .filter(|(l, ..)| l == label)
        .map(|(_, x, y, w, h)| (x, y, w, h))
        .ok_or("ingen anker for boksen")?;
    let (pw, ph) = ((w * scale) as i32, (h * scale) as i32);
    let settings = app.state::<SettingsState>().get().dock;
    let bounds = dock_work_area(app);
    let (x, y) = popup_position(
        (ax, top, anchor_width, anchor_height),
        (pw, ph),
        bounds,
        &settings.popup_direction,
        settings.smart_popup_positioning,
        scale,
    );
    win.set_size(PhysicalSize::new(pw as u32, ph as u32)).map_err(|e| e.to_string())?;
    win.set_position(PhysicalPosition::new(x, y)).map_err(|e| e.to_string())?;
    win.show().map_err(|e| e.to_string())?;
    let _ = win.set_focus();
    Ok(())
}

fn dock_work_area(app: &AppHandle) -> Option<(i32, i32, i32, i32)> {
    let dock = app.get_webview_window(LABEL)?;
    let monitor = dock.current_monitor().ok().flatten().or(app.primary_monitor().ok().flatten())?;
    let area = monitor.work_area();
    Some((
        area.position.x,
        area.position.y,
        area.position.x + area.size.width as i32,
        area.position.y + area.size.height as i32,
    ))
}

fn popup_position(
    anchor: (i32, i32, i32, i32),
    popup: (i32, i32),
    bounds: Option<(i32, i32, i32, i32)>,
    preferred: &str,
    smart: bool,
    scale: f64,
) -> (i32, i32) {
    let (cx, top, aw, ah) = anchor;
    let (pw, ph) = popup;
    let gap = (14.0 * scale).round() as i32;
    let side = match preferred {
        "down" | "left" | "right" => preferred,
        _ => "up",
    };
    let opposite = match side {
        "up" => "down",
        "down" => "up",
        "left" => "right",
        _ => "left",
    };
    let candidate = |direction: &str| match direction {
        "down" => (cx - pw / 2, top + ah + gap),
        "left" => (cx - aw / 2 - gap - pw, top + ah / 2 - ph / 2),
        "right" => (cx + aw / 2 + gap, top + ah / 2 - ph / 2),
        _ => (cx - pw / 2, top - gap - ph),
    };
    let mut pos = candidate(side);
    if let Some((left, upper, right, lower)) = bounds {
        let fits = |(x, y): (i32, i32)| x >= left + 4 && y >= upper + 4 && x + pw <= right - 4 && y + ph <= lower - 4;
        if smart && !fits(pos) {
            let flipped = candidate(opposite);
            if fits(flipped) {
                pos = flipped;
            } else {
                let (first, second) = if side == "up" || side == "down" {
                    let left_space = cx - aw / 2 - left;
                    let right_space = right - (cx + aw / 2);
                    if left_space >= right_space { ("left", "right") } else { ("right", "left") }
                } else {
                    let up_space = top - upper;
                    let down_space = lower - (top + ah);
                    if up_space >= down_space { ("up", "down") } else { ("down", "up") }
                };
                if fits(candidate(first)) {
                    pos = candidate(first);
                } else if fits(candidate(second)) {
                    pos = candidate(second);
                }
            }
        }
        let min_x = left + 4;
        let min_y = upper + 4;
        pos.0 = pos.0.clamp(min_x, (right - pw - 4).max(min_x));
        pos.1 = pos.1.clamp(min_y, (lower - ph - 4).max(min_y));
    }
    pos
}

/// Språket du skriver på nå (f.eks. "NOR").
#[tauri::command]
pub async fn dock_lang() -> String {
    tauri::async_runtime::spawn_blocking(win::input_lang).await.unwrap_or_default()
}

#[tauri::command]
pub async fn dock_open_location(path: String) -> Result<(), String> {
    win::open_location(&path)
}

#[tauri::command]
pub async fn dock_icon(app: AppHandle, path: String) -> Option<Icon> {
    if let Some(i) = app.state::<DockState>().icons.lock().unwrap().get(&path) {
        return i.clone();
    }
    let p = path.clone();
    let icon = tauri::async_runtime::spawn_blocking(move || {
        win::icon_rgba(&p).or_else(|| {
            let r = win::icon_source(&p).iter().find_map(|alt| win::icon_rgba(alt));
            if r.is_none() {
                crate::logfile::write(&format!("ikon: fant ikke ikon for {p}"));
            }
            r
        })
    })
        .await
        .ok()
        .flatten()
        .map(|(w, h, px)| {
            use base64::Engine;
            Icon { w, h, rgba: base64::engine::general_purpose::STANDARD.encode(px) }
        });
    // Husk bare treff, så et ikon som ikke fantes ved oppstart kan dukke opp senere.
    if icon.is_some() {
        app.state::<DockState>().icons.lock().unwrap().insert(path, icon.clone());
    }
    icon
}

/// Legger til apper. Uten `paths` åpnes Windows sin filvelger i Start-menyen.
#[tauri::command]
pub async fn dock_add_apps(app: AppHandle, paths: Option<Vec<String>>) -> usize {
    let paths: Vec<PathBuf> = match paths {
        Some(p) => p.into_iter().map(PathBuf::from).collect(),
        None => {
            use tauri_plugin_dialog::DialogExt;
            let mut d = app
                .dialog()
                .file()
                .set_title("Choose apps for the dock (shortcuts or programs)")
                .add_filter("Apps and shortcuts", &["lnk", "exe", "url", "appref-ms"]);
            if let Ok(ad) = std::env::var("APPDATA") {
                let sm = PathBuf::from(ad).join("Microsoft\\Windows\\Start Menu\\Programs");
                if sm.is_dir() {
                    d = d.set_directory(sm);
                }
            }
            d.blocking_pick_files()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|f| f.into_path().ok())
                .collect()
        }
    };
    let mut added = 0;
    app.state::<SettingsState>().update(|s| {
        for p in paths {
            if !(p.is_file() && is_app_file(&p)) {
                continue;
            }
            let a = app_entry(&p);
            if !s.dock.apps.iter().any(|x| x.path.eq_ignore_ascii_case(&a.path)) {
                s.dock.apps.push(a);
                added += 1;
            }
        }
    });
    notify(&app);
    added
}

#[tauri::command]
pub async fn dock_import_desktop(app: AppHandle) -> usize {
    let n = import_desktop(&app);
    notify(&app);
    n
}

#[tauri::command]
pub async fn dock_set_hide_icons(app: AppHandle, hide: bool) {
    app.state::<SettingsState>().update(|s| s.dock.hide_desktop_icons = hide);
    apply_desktop_icons(&app);
    notify(&app);
}

#[tauri::command]
pub async fn dock_set_hide_taskbar(app: AppHandle, hide: bool) {
    app.state::<SettingsState>().update(|s| s.dock.hide_taskbar = hide);
    apply_taskbar(&app);
    notify(&app);
}

/// Loddrett volum-glidebryter i et eget lite vindu over volumknappen.
/// (Å endre dokkvinduet selv ga et blink.) Vises mens musa er over knappen
/// eller over glidebryteren; skjules 300 ms etter at den har forlatt begge.
const VOLPOP: &str = "volpop";
const VOLPOP_W: f64 = 48.0;
const VOLPOP_H: f64 = 146.0;
static VP_GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn volpop_hide(app: &AppHandle) {
    VP_GEN.fetch_add(1, Ordering::Relaxed);
    if let Some(w) = app.get_webview_window(VOLPOP) {
        // Vist med ShowWindow direkte (uten fokus), så Tauri tror vinduet allerede er
        // skjult og w.hide() gjør ingenting. Skjul det på samme måte som det ble vist.
        #[cfg(windows)]
        win::show_dock(w.hwnd().map(|h| h.0 as isize).unwrap_or(0), false);
        #[cfg(not(windows))]
        let _ = w.hide();
    }
}

/// Viser glidebryteren over volumknappen. Skjules av en tråd som følger musa:
/// når den har vært utenfor både knappen og glidebryteren i ~300 ms.
/// (Musehendelser i vinduene var upålitelige: den kunne bli stående åpen.)
#[tauri::command]
pub async fn dock_volpop(
    app: AppHandle,
    who: String,
    on: bool,
    x: Option<f64>,
    y: Option<f64>,
    anchor_width: Option<f64>,
    anchor_height: Option<f64>,
) -> Result<(), String> {
    if who != "dock" || !on {
        return Ok(()); // musa-tråden avgjør når den skjules
    }
    let (Some(x), Some(y)) = (x, y) else { return Ok(()) };
    let dock = app.get_webview_window(LABEL).ok_or("ingen dokk")?;
    let pos = dock.outer_position().map_err(|e| e.to_string())?;
    let scale = dock.scale_factor().unwrap_or(1.0);
    let anchor_width = anchor_width.unwrap_or(40.0);
    let anchor_height = anchor_height.unwrap_or(40.0);
    let (pw, ph) = ((VOLPOP_W * scale).round() as i32, (VOLPOP_H * scale).round() as i32);
    let anchor = (
        pos.x + (x * scale).round() as i32,
        pos.y + (y * scale).round() as i32,
        (anchor_width * scale).round() as i32,
        (anchor_height * scale).round() as i32,
    );
    let settings = app.state::<SettingsState>().get().dock;
    let (px, py) = popup_position(
        anchor,
        (pw, ph),
        dock_work_area(&app),
        &settings.popup_direction,
        settings.smart_popup_positioning,
        scale,
    );
    let win = match app.get_webview_window(VOLPOP) {
        Some(w) => w,
        None => WebviewWindowBuilder::new(&app, VOLPOP, WebviewUrl::App("dock/volpop.html".into()))
            .title("Volume")
            .data_directory(crate::shared_webview::dir(&app))
            .additional_browser_args(crate::shared_webview::ARGS)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .focused(false)
            .visible(false)
            .inner_size(VOLPOP_W, VOLPOP_H)
            .build()
            .map_err(|e| e.to_string())?,
    };
    let _ = win.set_size(PhysicalSize::new(pw as u32, ph as u32));
    let _ = win.set_position(PhysicalPosition::new(px, py));
    let _ = win.emit("volpop-open", ());
    #[cfg(windows)]
    win::show_dock(win.hwnd().map(|h| h.0 as isize).unwrap_or(0), true);
    #[cfg(not(windows))]
    let _ = win.show();
    // Område som holder den åpen: glidebryteren + volumknappen (fysiske piksler).
    let anchor_left = anchor.0 - anchor.2 / 2;
    let anchor_right = anchor_left + anchor.2;
    let anchor_bottom = anchor.1 + anchor.3;
    let (l, r) = (px.min(anchor_left), (px + pw).max(anchor_right));
    let (t, b) = (py.min(anchor.1), (py + ph).max(anchor_bottom));
    let gen = VP_GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let a = app.clone();
    std::thread::spawn(move || {
        let mut out = 0;
        loop {
            std::thread::sleep(Duration::from_millis(100));
            if VP_GEN.load(Ordering::Relaxed) != gen {
                return;
            }
            let inside = a.cursor_position().map(|c| {
                let (cx, cy) = (c.x as i32, c.y as i32);
                cx >= l && cx <= r && cy >= t && cy <= b
            });
            out = if inside.unwrap_or(false) { 0 } else { out + 1 };
            if out >= 3 {
                volpop_hide(&a);
                return;
            }
        }
    });
    Ok(())
}

/// dock.js melder hvor bred dokken må være (logiske piksler).
#[tauri::command]
pub async fn dock_set_width(app: AppHandle, width: f64) {
    *app.state::<DockState>().width.lock().unwrap() = width.clamp(200.0, 4000.0);
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = place(&app, &w);
    }
}

#[derive(Serialize)]
pub struct OpenWin {
    path: String,
    name: String,
    title: String,
    hwnd: isize,
}

#[derive(Serialize)]
pub struct Running {
    running: Vec<bool>,
    /// Åpne programmer som ikke er festet i dokken (vises til høyre med prikk).
    others: Vec<OpenWin>,
    /// Claude-skrivebordsappen er åpen (lyser opp Claude-knappen).
    claude: bool,
}

/// Hvilke av appene er åpne nå, og hvilke andre programmer er åpne?
#[tauri::command]
pub async fn dock_running(paths: Vec<String>) -> Running {
    tauri::async_runtime::spawn_blocking(move || {
        let running = win::running(&paths);
        let others = win::other_windows(&paths)
            .into_iter()
            .map(|(path, name, title, hwnd)| OpenWin { path, name, title, hwnd })
            .collect();
        Running { running, others, claude: win::claude_open() }
    })
    .await
    .unwrap_or(Running { running: Vec::new(), others: Vec::new(), claude: false })
}

#[tauri::command]
pub async fn dock_import_taskbar(app: AppHandle) -> usize {
    let n = import_taskbar(&app, false);
    notify(&app);
    n
}

#[derive(Serialize)]
pub struct Volume {
    percent: u8,
    muted: bool,
}

#[tauri::command]
pub async fn dock_volume(set: Option<u8>, mute: Option<bool>) -> Option<Volume> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(p) = set {
            win::volume_set(p);
        }
        if let Some(m) = mute {
            win::volume_mute(m);
        }
        win::volume_get().map(|(percent, muted)| Volume { percent, muted })
    })
    .await
    .ok()
    .flatten()
}

/// Start-menyen, søk, hurtiginnstillinger eller varsler.
#[tauri::command]
pub async fn dock_keys(combo: String) {
    // Litt pause så klikket i dokken er ferdig før Windows-tasten "trykkes".
    std::thread::sleep(Duration::from_millis(60));
    start::forget_win();
    win::send_keys(&combo);
}

#[tauri::command]
pub async fn dock_quit(app: AppHandle) {
    app.state::<SettingsState>().save_now();
    crate::modules::wallpaper::shutdown(&app);
    shutdown(&app);
    crate::modules::borders::shutdown();
    app.exit(0);
}

#[tauri::command]
pub async fn dock_toggle_panel(app: AppHandle, label: String) -> Result<(), String> {
    if !["music", "chat", "claude", "wallpapers", "sysmon", "bdo"].contains(&label.as_str()) {
        return Err("ukjent panel".into());
    }
    panels::toggle_panel(&app, &label).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn dock_hide(app: AppHandle) {
    let a = app.clone();
    // Ikke ødelegg vinduet midt i et kall fra det samme vinduet.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        set_enabled(&a, false);
    });
}

pub fn is_enabled(app: &AppHandle) -> bool {
    app.state::<SettingsState>().get().dock.enabled
}


/// The dock window is taller than the dock (room for names), and sat on top of the bottom edge of
/// the windows behind it, so their edges could not be grabbed. While the cursor is over the
/// transparent part, make the window ignore the mouse. Not while a button is held (dragging apps
/// inside the dock) or Ctrl is down (`passthrough.rs` owns the flag then).
#[cfg(windows)]
fn spawn_passthrough(app: &AppHandle) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let h = app.clone();
    std::thread::spawn(move || {
        let mut ignoring = false;
        loop {
            std::thread::sleep(Duration::from_millis(30));
            let Some(w) = h.get_webview_window(LABEL) else { continue };
            let down = |k: u16| unsafe { (GetAsyncKeyState(k as i32) as u16 & 0x8000) != 0 };
            if down(VK_LBUTTON.0) || down(VK_RBUTTON.0) || down(VK_CONTROL.0) {
                continue;
            }
            // Dokken skjules med rå ShowWindow mens et spill er i fullskjerm. Tao tror da at vinduet
            // er synlig, og et flaggskifte (set_ignore_cursor_events) viser det igjen over spillet.
            if h.state::<DockState>().hidden_for_fullscreen.load(Ordering::Relaxed) || !w.is_visible().unwrap_or(false) {
                continue;
            }
            let hit = *h.state::<DockState>().hit.lock().unwrap();
            if hit == [0.0; 4] {
                continue; // ikke meldt ennå: la dokken ta imot musa
            }
            let (Ok(pos), Ok(size), Ok(scale)) = (w.outer_position(), w.inner_size(), w.scale_factor()) else { continue };
            let mut p = POINT::default();
            if unsafe { GetCursorPos(&mut p) }.is_err() {
                continue;
            }
            let (x, y) = ((p.x - pos.x) as f64 / scale, (p.y - pos.y) as f64 / scale);
            let in_window = p.x >= pos.x && p.y >= pos.y && p.x < pos.x + size.width as i32 && p.y < pos.y + size.height as i32;
            if !in_window {
                continue; // utenfor vinduet: ingenting å gjøre, flagget beholdes
            }
            // Litt luft rundt dokken så hover-uthevingen rekker å slutte før musa slippes gjennom.
            let m = 6.0;
            let over = x >= hit[0] - m && x <= hit[2] + m && y >= hit[1] - m && y <= hit[3] + m;
            if over == ignoring {
                ignoring = !over;
                let _ = w.set_ignore_cursor_events(ignoring);
            }
        }
    });
}
#[cfg(not(windows))]
fn spawn_passthrough(_app: &AppHandle) {}
