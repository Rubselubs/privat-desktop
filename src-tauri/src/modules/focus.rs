//! Fokusmodus: når et spill har vært i fokus i 10 sekunder, bytter alle
//! bakgrunnene til ett stillbilde (mørkt Artex-bilde, ingen video = mer FPS),
//! og appen går over i Artex-rødt. Når du har vært ute av spillet i 4 sekunder,
//! kommer alt tilbake som før. Ingenting lagres i innstillingene mens det står på
//! (fargen, låseskjermen og «Følg bakgrunnen» røres ikke).

use crate::settings::SettingsState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Du valgte bakgrunn selv mens fokusmodus sto på: ikke gå inn igjen før neste gang
/// et spill kommer i fokus.
static OVERRIDE: AtomicBool = AtomicBool::new(false);
/// Fargen hele appen bruker i fokusmodus.
pub const FOCUS_ACCENT: &str = "#e8132e";
const ENTER_AFTER: Duration = Duration::from_secs(10);
const LEAVE_AFTER: Duration = Duration::from_secs(4);
const IMAGE: &[u8] = include_bytes!("../../assets/fokus.jpg");

/// Et spill har fokus akkurat nå (uavhengig av fokusmodus), brukes til auto-lås av widgets.
static GAME: AtomicBool = AtomicBool::new(false);
/// Sist et spill hadde fokus (None = ikke siden appen startet).
static LAST_GAME: Mutex<Option<Instant>> = Mutex::new(None);
static LOCK_SENT: AtomicBool = AtomicBool::new(false);

/// Widgets/paneler er låst: manuelt, eller automatisk mens et spill har fokus.
pub fn widgets_locked(app: &AppHandle) -> bool {
    let s = app.state::<SettingsState>().get();
    s.widgets_locked || (!s.widgets_autolock_off && GAME.load(Ordering::Relaxed))
}

/// Har et spill fokus nå, eller hadde det i løpet av den siste tiden `d`?
/// (I sikker modus går ikke denne tråden, så da er svaret alltid nei.)
pub fn game_within(d: Duration) -> bool {
    GAME.load(Ordering::Relaxed) || LAST_GAME.lock().unwrap().is_some_and(|t| t.elapsed() < d)
}

/// Er vinduet i fokus et spill akkurat nå? Spør Windows direkte (GAME henger opptil 1 s etter).
/// Ikke kall denne fra tastaturkroken: den åpner prosessen.
#[cfg(windows)]
pub fn game_in_front() -> bool {
    imp::foreground_game().is_some()
}

/// Sender hendelse og låser/åpner vindusstørrelsen hvis låsen har endret seg.
pub fn sync_lock(app: &AppHandle) {
    let on = widgets_locked(app);
    if LOCK_SENT.swap(on, Ordering::SeqCst) == on {
        return;
    }
    let _ = app.emit("widgets-locked", on);
    for p in crate::panels::PANELS.iter().filter(|p| !p.url.starts_with("https://")) {
        if let Some(w) = app.get_webview_window(p.label) {
            let _ = w.set_resizable(!on && !crate::panels::is_collapsed(p.label));
        }
    }
}

#[tauri::command]
pub fn widgets_lock_get(app: AppHandle) -> serde_json::Value {
    let s = app.state::<SettingsState>().get();
    serde_json::json!({ "locked": widgets_locked(&app), "manual": s.widgets_locked, "auto": !s.widgets_autolock_off })
}

#[tauri::command]
pub fn widgets_lock_set(app: AppHandle, manual: Option<bool>, auto: Option<bool>) {
    app.state::<SettingsState>().update(|s| {
        if let Some(m) = manual {
            s.widgets_locked = m;
        }
        if let Some(a) = auto {
            s.widgets_autolock_off = !a;
        }
    });
    sync_lock(&app);
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

fn log(s: &str) {
    crate::logfile::write(&format!("fokusmodus: {s}"));
}

/// Stien til fokusbildet (skrives ut fra exe-fila første gang).
pub fn image_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_local_data_dir().ok()?.join("fokus");
    let p = dir.join("Jarvis-fokus.jpg");
    let ok = std::fs::metadata(&p).map(|m| m.len() == IMAGE.len() as u64).unwrap_or(false);
    if !ok {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&p, IMAGE).ok()?;
    }
    let _ = app.asset_protocol_scope().allow_directory(&dir, false);
    Some(p)
}

/// Kalles når du bytter/pauser bakgrunnen selv: fokusmodus viker til neste spill.
pub fn user_override(app: &AppHandle) {
    if active() {
        OVERRIDE.store(true, Ordering::SeqCst);
        set(app, false, "du valgte bakgrunn selv");
    }
}

#[tauri::command]
pub fn focus_enabled(app: AppHandle) -> bool {
    !app.state::<SettingsState>().get().focus_off
}

#[tauri::command]
pub async fn focus_set_enabled(app: AppHandle, on: bool) {
    app.state::<SettingsState>().update(|s| s.focus_off = !on);
    if !on {
        set(&app, false, "skrudd av");
    }
}

fn set(app: &AppHandle, on: bool, why: &str) {
    if ACTIVE.swap(on, Ordering::SeqCst) == on {
        return;
    }
    if on && image_path(app).is_none() {
        ACTIVE.store(false, Ordering::SeqCst);
        log("fant ikke plass til bildet; hopper over");
        return;
    }
    log(&format!("{} ({why})", if on { "på" } else { "av" }));
    let _ = app.emit(crate::modules::wallpaper::EVT_CHANGED, ());
    let color = if on {
        FOCUS_ACCENT.to_string()
    } else {
        let a = app.state::<SettingsState>().get().accent;
        if a.len() == 7 && a.starts_with('#') { a } else { "#ff3347".into() }
    };
    let _ = app.emit("accent-changed", color);
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut game_since: Option<Instant> = None;
        let mut away_since: Option<Instant> = None;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            #[cfg(windows)]
            let game = imp::foreground_game();
            #[cfg(not(windows))]
            let game: Option<String> = None;
            GAME.store(game.is_some(), Ordering::Relaxed);
            if game.is_some() {
                *LAST_GAME.lock().unwrap() = Some(Instant::now());
            }
            sync_lock(&app);
            if app.state::<SettingsState>().get().focus_off {
                game_since = None;
                set(&app, false, "skrudd av");
                continue;
            }
            match game {
                Some(name) => {
                    away_since = None;
                    let t = *game_since.get_or_insert_with(Instant::now);
                    if !active() && !OVERRIDE.load(Ordering::SeqCst) && t.elapsed() >= ENTER_AFTER {
                        set(&app, true, &name);
                    }
                }
                None => {
                    game_since = None;
                    OVERRIDE.store(false, Ordering::SeqCst);
                    if active() {
                        let t = *away_since.get_or_insert_with(Instant::now);
                        if t.elapsed() >= LEAVE_AFTER {
                            away_since = None;
                            set(&app, false, "ute av spillet");
                        }
                    }
                }
            }
        }
    });
}

/// Mapper der spill ligger (Steam, Xbox/Game Pass, Epic, Riot, EA, Ubisoft, GOG, Black Desert).
const GAME_DIRS: &[&str] = &[
    "\\steamapps\\common\\",
    "\\xboxgames\\",
    "\\epic games\\",
    "\\riot games\\",
    "\\ea games\\",
    "\\ubisoft game launcher\\games\\",
    "\\gog galaxy\\games\\",
    "\\pearl abyss\\",
    "\\black desert",
];
/// Programmer i spillmappene som ikke er spill.
const NOT_GAMES: &[&str] = &["wallpaper_engine", "wallpaper32.exe", "wallpaper64.exe", "crashreport", "launcher.exe"];

/// Ligger exe-en i en spillmappe (og er ikke en launcher o.l.)? `exe` i hvilken som helst kasus.
pub fn is_game_exe(exe: &str) -> bool {
    let low = exe.to_lowercase();
    !NOT_GAMES.iter().any(|n| low.contains(n)) && GAME_DIRS.iter().any(|d| low.contains(d))
}

#[cfg(windows)]
mod imp {
    use super::{GAME_DIRS, NOT_GAMES};
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};


    /// Dekker vinduet hele skjermen sin?
    fn covers_monitor(fg: HWND) -> bool {
        unsafe {
            let mut r = RECT::default();
            if GetWindowRect(fg, &mut r).is_err() {
                return false;
            }
            let hm = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
            if hm.0.is_null() {
                return false;
            }
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(hm, &mut mi).as_bool() {
                return false;
            }
            let m = mi.rcMonitor;
            r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
        }
    }

    fn exe_of_foreground() -> Option<(String, HWND)> {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if pid == 0 || pid == GetCurrentProcessId() {
                return None;
            }
            let hp = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(hp, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(hp);
            ok.then(|| (String::from_utf16_lossy(&buf[..len as usize]), fg))
        }
    }

    /// Navnet på spillet i fokus, eller None.
    pub fn foreground_game() -> Option<String> {
        let (exe, fg) = exe_of_foreground()?;
        let low = exe.to_lowercase();
        let name = exe.rsplit('\\').next().unwrap_or(&exe).to_string();
        if NOT_GAMES.iter().any(|n| low.contains(n)) {
            return None;
        }
        if GAME_DIRS.iter().any(|d| low.contains(d)) {
            return Some(name);
        }
        // Andre spill i ekte fullskjerm (Direct3D) teller også, men bare når vinduet i
        // fokus faktisk dekker skjermen (Windows kan henge igjen på «D3D-fullskjerm»
        // etter et spill, og da ble skrivebordet regnet som spill).
        if low.ends_with("\\explorer.exe") || !covers_monitor(fg) {
            return None;
        }
        let full = unsafe { SHQueryUserNotificationState() }.map(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN).unwrap_or(false);
        full.then_some(name)
    }
}
