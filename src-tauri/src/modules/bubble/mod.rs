//! Såpeboblen på skrivebordet (venstre kant).
//!
//! En liten, roterende boble som bare ligger på skrivebordet: den holdes rett over
//! skrivebordet i Z-rekkefølgen, så alle vanlige vinduer (og spill) dekker den.
//! Hold musa over den, så vokser en loddrett linje ut nedover med appene du har
//! festet (f.eks. YouTube Music og Google Dokumenter fra Brave).
//!
//! Første gang hentes nettleser-appene dine (Brave/Chrome/Edge-apper i Start-menyen).

use crate::modules::dock::{app_entry, is_app_file, nice_name};
use crate::settings::{DockApp, SettingsState};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "bubble";
const EVT: &str = "bubble-changed";
/// Bredden på vinduet (boblen + litt luft til gløden).
pub const W: f64 = 96.0;
pub const H: f64 = 96.0;

pub fn start(app: &AppHandle) {
    // Reparer gamle stier i bakgrunnen (aldri krasj oppstarten for dette).
    let a = app.clone();
    std::thread::spawn(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| repair(&a))).is_ok() {
            let _ = a.emit(EVT, ());
        }
    });
    let s = app.state::<SettingsState>().get().bubble;
    if !s.imported {
        let found = browser_apps();
        log::info!("boble: fant {} nettleser-apper", found.len());
        app.state::<SettingsState>().update(|x| {
            for a in found {
                if !x.bubble.apps.iter().any(|y| y.path.eq_ignore_ascii_case(&a.path)) {
                    x.bubble.apps.push(a);
                }
            }
            x.bubble.imported = true;
        });
    }
    if !s.off {
        if let Err(e) = create_window(app) {
            log::error!("Kunne ikke lage boblen: {e}");
        }
    }
    // Hold boblen nede på skrivebordet (under alle vanlige vinduer).
    let h = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        let Some(w) = h.get_webview_window(LABEL) else { continue };
        #[cfg(windows)]
        if let Ok(hwnd) = w.hwnd() {
            imp::keep_on_desktop(hwnd.0 as isize);
        }
        #[cfg(not(windows))]
        let _ = w;
    });
}

fn create_window(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("bubble/bubble.html".into()))
        .title("Privat Desktop – bubble")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .always_on_top(false)
        .focused(false)
        .visible(false)
        .inner_size(W, H)
        // Boblen ligger under alle vinduer. Da kan WebView2 tro at den er dekket til og
        // slutte å tegne/svare (ikonene blir grå og kan ikke klikkes). Slå av den sjekken,
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .data_directory(crate::shared_webview::dir(app))
        .additional_browser_args(crate::shared_webview::ARGS)
        .build()?;
    if let Some(m) = app.primary_monitor()?.or(win.current_monitor()?) {
        let scale = m.scale_factor();
        let wa = m.work_area();
        let x = wa.position.x + (6.0 * scale) as i32;
        let y = wa.position.y + (wa.size.height as f64 * 0.22) as i32;
        win.set_position(tauri::PhysicalPosition::new(x, y))?;
    }
    #[cfg(windows)]
    {
        if let Ok(h) = win.hwnd() {
            imp::show_noactivate(h.0 as isize);
            imp::keep_on_desktop(h.0 as isize);
        }
    }
    #[cfg(not(windows))]
    win.show()?;
    Ok(())
}

/// Snarveiene Brave/Chrome/Edge lager for installerte nettside-apper
/// (Start-meny → «Brave Apps» / «Brave-apper» osv.).
fn browser_apps() -> Vec<DockApp> {
    let mut out = Vec::new();
    for root in [std::env::var("APPDATA").ok(), std::env::var("ProgramData").ok()].into_iter().flatten() {
        let sm = PathBuf::from(root).join("Microsoft\\Windows\\Start Menu\\Programs");
        let Ok(rd) = std::fs::read_dir(&sm) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            let browser = ["brave", "chrome", "edge", "chromium", "vivaldi", "opera"].iter().any(|b| n.contains(b));
            if !(browser && (n.contains("app") || n.contains("apper"))) || !e.path().is_dir() {
                continue;
            }
            let Ok(files) = std::fs::read_dir(e.path()) else { continue };
            for f in files.flatten() {
                let p = f.path();
                if p.is_file() && is_app_file(&p) {
                    out.push(app_entry(&p));
                }
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

fn exists(path: &str) -> bool {
    if path.to_ascii_lowercase().starts_with("shell:") {
        return crate::modules::dock::win::shell_item_ok(path);
    }
    std::path::Path::new(path).exists()
}

/// Etter ny Windows/ny bruker: snarveiene i innstillingene kan peke til gamle stier.
/// Finn appen igjen (samme fil under din brukermappe, eller samme navn i Start-menyen).
fn find_again(old: &str, name: &str, menu: &[(String, String)]) -> Option<String> {
    // C:\Users\gammel\… → C:\Users\deg\…
    if let Ok(home) = std::env::var("USERPROFILE") {
        let low = old.to_ascii_lowercase();
        if let Some(i) = low.find("\\users\\") {
            let rest = &old[i + 7..];
            if let Some(j) = rest.find('\\') {
                let cand = format!("{home}{}", &rest[j..]);
                if std::path::Path::new(&cand).exists() {
                    return Some(cand);
                }
            }
        }
    }
    let n = name.trim().to_lowercase();
    let stem = std::path::Path::new(old).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    menu.iter()
        .find(|(m, _)| m.to_lowercase() == n || (!stem.is_empty() && m.to_lowercase() == stem))
        .map(|(_, p)| p.clone())
}

/// Reparer stier i boblen og dokken som ikke finnes lenger.
pub fn repair(app: &AppHandle) {
    let s = app.state::<SettingsState>().get();
    let fix = crate::modules::dock::win::steam_fix;
    let webhelper = s.bubble.apps.iter().chain(s.dock.apps.iter()).any(|a| fix(&a.path) != a.path);
    if webhelper {
        app.state::<SettingsState>().update(|x| {
            for a in x.bubble.apps.iter_mut().chain(x.dock.apps.iter_mut()) {
                let p = fix(&a.path);
                if p != a.path {
                    crate::logfile::write(&format!("boble/dokk: {} → {p}", a.path));
                    a.path = p;
                    if a.name.to_lowercase().contains("steamwebhelper") {
                        a.name = "Steam".into();
                    }
                }
            }
        });
    }
    let s = app.state::<SettingsState>().get();
    let broken = s.bubble.apps.iter().chain(s.dock.apps.iter()).any(|a| !exists(&a.path));
    if !broken {
        return;
    }
    let mut menu = crate::modules::jarvis::actions::start_menu();
    for a in browser_apps() {
        menu.push((a.name, a.path));
    }
    let mut fixed = 0;
    app.state::<SettingsState>().update(|x| {
        for a in x.bubble.apps.iter_mut().chain(x.dock.apps.iter_mut()) {
            if !exists(&a.path) {
                let alt = || crate::modules::dock::win::icon_source(&a.path).into_iter().find(|p| exists(p));
                if let Some(p) = find_again(&a.path, &a.name, &menu).or_else(alt) {
                    a.path = p;
                    fixed += 1;
                }
            }
        }
    });
    log::info!("boble/dokk: reparerte {fixed} snarveier");
    crate::logfile::write(&format!("boble/dokk: reparerte {fixed} snarveier som pekte til gamle stier"));
}

#[derive(serde::Serialize)]
pub struct BubbleApp {
    path: String,
    name: String,
    /// Snarveien finnes ikke (lenger) på denne PC-en.
    missing: bool,
}

fn notify(app: &AppHandle) {
    let _ = app.emit(EVT, ());
}

// ---------------- Kommandoer ----------------

#[tauri::command]
pub fn bubble_get(app: AppHandle) -> Vec<BubbleApp> {
    app.state::<SettingsState>()
        .get()
        .bubble
        .apps
        .into_iter()
        .map(|a| BubbleApp { missing: !exists(&a.path), path: a.path, name: a.name })
        .collect()
}

#[tauri::command]
pub fn bubble_save(app: AppHandle, apps: Vec<DockApp>) {
    app.state::<SettingsState>().update(|s| s.bubble.apps = apps);
    notify(&app);
}

/// Legg til apper: fra filvelgeren (paths = null) eller dratt inn.
#[tauri::command]
pub async fn bubble_add_apps(app: AppHandle, paths: Option<Vec<String>>) -> usize {
    let paths: Vec<PathBuf> = match paths {
        Some(p) => p.into_iter().map(PathBuf::from).collect(),
        None => {
            use tauri_plugin_dialog::DialogExt;
            let mut d = app
                .dialog()
                .file()
                .set_title("Choose apps for the bubble (shortcuts or programs)")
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
            if !s.bubble.apps.iter().any(|x| x.path.eq_ignore_ascii_case(&a.path)) {
                s.bubble.apps.push(a);
                added += 1;
            }
        }
    });
    notify(&app);
    added
}

/// «Legg i boblen» fra dokken (også Store-apper og nettleser-apper).
#[tauri::command]
pub async fn bubble_pin(app: AppHandle, path: String, name: String) -> bool {
    let path = crate::modules::dock::win::steam_fix(&path);
    let is_shell = path.to_ascii_lowercase().starts_with("shell:appsfolder\\");
    let p = PathBuf::from(&path);
    if !is_shell && !(p.is_file() && is_app_file(&p)) {
        return false;
    }
    let name = if name.trim().is_empty() { nice_name(&p) } else { name };
    let mut added = false;
    app.state::<SettingsState>().update(|s| {
        if !s.bubble.apps.iter().any(|x| x.path.eq_ignore_ascii_case(&path)) {
            s.bubble.apps.push(DockApp { path: path.clone(), name });
            added = true;
        }
    });
    notify(&app);
    added
}

#[tauri::command]
pub fn bubble_enabled(app: AppHandle) -> bool {
    !app.state::<SettingsState>().get().bubble.off
}

#[tauri::command]
pub async fn bubble_set_enabled(app: AppHandle, on: bool) -> Result<(), String> {
    app.state::<SettingsState>().update(|s| s.bubble.off = !on);
    if on {
        create_window(&app).map_err(|e| e.to_string())?;
    } else if let Some(w) = app.get_webview_window(LABEL) {
        w.destroy().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Boblen vokser nedover når den åpnes (høyde i logiske piksler).
#[tauri::command]
pub async fn bubble_resize(app: AppHandle, height: f64) -> Result<(), String> {
    let Some(w) = app.get_webview_window(LABEL) else { return Ok(()) };
    let max = w
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let wa = m.work_area();
            let bottom = (wa.position.y + wa.size.height as i32) as f64;
            let top = w.outer_position().map(|p| p.y as f64).unwrap_or(0.0);
            (bottom - top) / m.scale_factor() - 8.0
        })
        .unwrap_or(900.0);
    w.set_size(tauri::LogicalSize::new(W, height.clamp(H, max.max(H))))
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub fn show_noactivate(hwnd_raw: isize) {
        unsafe {
            let _ = ShowWindow(HWND(hwnd_raw as _), SW_SHOWNOACTIVATE);
        }
    }

    /// Skjulte UWP-vinduer er «synlige», men usynlige på skjermen (cloaked).
    fn cloaked(h: HWND) -> bool {
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        let mut v = 0u32;
        unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as *mut _, 4).is_ok() && v != 0 }
    }

    fn class_of(h: HWND) -> String {
        let mut buf = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    /// Legger boblen rett over skrivebordet: under det laveste vanlige vinduet.
    /// Da dekker alle åpne programmer den, og den synes bare på skrivebordet.
    pub fn keep_on_desktop(hwnd_raw: isize) {
        unsafe {
            let me = HWND(hwnd_raw as _);
            if GetForegroundWindow() == me {
                return; // du bruker den akkurat nå
            }
            // Fra bunnen og opp: hopp over skrivebordet (Progman/WorkerW), skjulte vinduer og oss selv.
            let Ok(mut h) = GetWindow(me, GW_HWNDLAST) else { return };
            let mut lowest = None;
            for _ in 0..2000 {
                if h.0.is_null() {
                    break;
                }
                let c = class_of(h);
                let skip = h == me
                    || !IsWindowVisible(h).as_bool()
                    || IsIconic(h).as_bool()
                    || cloaked(h)
                    || c == "Progman"
                    || c == "WorkerW"
                    || c == "Shell_TrayWnd"
                    || c == "Shell_SecondaryTrayWnd";
                if !skip {
                    lowest = Some(h);
                    break;
                }
                match GetWindow(h, GW_HWNDPREV) {
                    Ok(p) => h = p,
                    Err(_) => break,
                }
            }
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            match lowest {
                // Allerede rett under det vinduet: ingenting å gjøre.
                Some(l) if GetWindow(me, GW_HWNDPREV).ok() == Some(l) => {}
                Some(l) => {
                    // Topp-vinduer (dokk, paneler) kan ikke ha oss under seg uten å gjøre oss til topp-vindu.
                    if GetWindowLongW(l, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
                        let _ = SetWindowPos(me, Some(l), 0, 0, 0, 0, flags);
                    }
                }
                None => {
                    let _ = SetWindowPos(me, Some(HWND_TOP), 0, 0, 0, 0, flags);
                }
            }
        }
    }
}
