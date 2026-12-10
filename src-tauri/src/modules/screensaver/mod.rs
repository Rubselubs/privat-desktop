//! Jarvis-skjermsparer.
//!
//! Appen ser selv etter hvor lenge du har vært borte (mus, tastatur og
//! håndkontroll). Etter `delay_min` minutter dekkes alle skjermene av et
//! fullskjermvindu (`screensaver-N`, src/screensaver/) som blar gjennom bildene,
//! de levende bildene og videoene i bakgrunnsbiblioteket med Jarvis-HUD i
//! Jarvis-fargen. Første bevegelse eller tastetrykk lukker den.
//!
//! Den starter IKKE når:
//!   * et spill/program er i fullskjerm (Windows sier «opptatt»/D3D-fullskjerm,
//!     eller vinduet i fokus dekker hele skjermen),
//!   * noe ber Windows holde skjermen på (video som spilles i Brave, osv.),
//!   * PC-en er låst.
//!
//! Skjermen slås av etter Windows sin egen «Slå av skjermen etter»-tid, som kan
//! endres i dokkens ⚙ → Skjermsparer. Første gang løftes den hvis den er
//! kortere enn skjermsparer-tida (ellers ble alt bare svart før den rakk å starte).

#[cfg(windows)]
mod win;

use crate::modules::wallpaper::library::Item;
use crate::settings::SettingsState;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const PREFIX: &str = "screensaver-";
/// Hvis Windows slår av skjermen før dette, løftes tida (første gang).
const DEFAULT_DISPLAY_OFF_MIN: u32 = 20;

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Startet med «Vis nå»: sjekkene hoppes over.
static STOP: AtomicBool = AtomicBool::new(false);
/// Nettopp startet: neste runde husker aktivitets-telleren den skal sammenligne med.
static FRESH: AtomicBool = AtomicBool::new(false);
static LAST_REASON: Mutex<String> = Mutex::new(String::new());

#[derive(Serialize)]
pub struct Info {
    enabled: bool,
    delay_min: u32,
    /// Windows: minutter før skjermen slås av (0 = aldri). None = ukjent.
    display_off_min: Option<u32>,
    /// Samme i sekunder (for å vise f.eks. «30 sek»).
    display_off_sec: Option<u32>,
    active: bool,
}

#[derive(Serialize)]
pub struct Playlist {
    items: Vec<Item>,
    /// Hvilken skjerm (0 = første), så skjermene viser ulike bilder.
    monitor: usize,
}

fn log(line: &str) {
    crate::logfile::write(&format!("skjermsparer: {line}"));
}

fn note_reason(r: &str) {
    let mut g = LAST_REASON.lock().unwrap();
    if *g != r {
        *g = r.to_string();
        if !r.is_empty() {
            log(&format!("venter: {r}"));
        }
    }
}

pub fn start(app: &AppHandle) {
    let st = app.state::<SettingsState>();
    let s = st.get().screensaver;
    if !s.off {
        apply_windows_settings(app, !s.display_checked);
    }
    let h = app.clone();
    std::thread::spawn(move || run(h));
}

/// Slår av Windows sin egen skjermsparer (vår tar over) og, første gang,
/// løfter «slå av skjermen» hvis den kommer før skjermsparer-tida.
fn apply_windows_settings(app: &AppHandle, first: bool) {
    let st = app.state::<SettingsState>();
    #[cfg(windows)]
    {
        if win::windows_saver_active() {
            log("slår av Windows sin egen skjermsparer");
            win::set_windows_saver(false);
            st.update(|x| x.screensaver.win_saver_was_on = true);
        }
        if first {
            let delay = st.get().screensaver.delay_min;
            match win::display_off_min() {
                Some(cur) if cur != 0 && cur <= delay + 2 => {
                    log(&format!("Windows slo av skjermen etter {cur} min; setter {DEFAULT_DISPLAY_OFF_MIN} min"));
                    if let Err(e) = win::set_display_off_min(DEFAULT_DISPLAY_OFF_MIN) {
                        log(&format!("kunne ikke endre: {e}"));
                    }
                }
                Some(cur) => log(&format!("Windows slår av skjermen etter {cur} min (0 = aldri)")),
                None => log("fant ikke Windows sin skjermtid"),
            }
            if let Some(s) = win::display_off_seconds_raw() {
                log(&format!("Windows skjerm-av (sekunder): {s}"));
            }
        }
    }
    #[cfg(not(windows))]
    let _ = first;
    st.update(|x| x.screensaver.display_checked = true);
}

fn run(app: AppHandle) {
    let mut started_tick: u32 = 0;
    let mut off_sent = false;
    let mut idle = Idle::default();
    loop {
        let active = ACTIVE.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(if active { 120 } else { 1000 }));
        let (idle_ms, tick) = idle.read();

        if ACTIVE.load(Ordering::Relaxed) {
            if FRESH.swap(false, Ordering::Relaxed) {
                started_tick = tick;
                STOP.store(false, Ordering::Relaxed);
                continue;
            }
            if STOP.swap(false, Ordering::Relaxed) || tick != started_tick {
                stop(&app);
                off_sent = false;
                continue;
            }
            #[cfg(windows)]
            {
                win::keep_on_top(&app, PREFIX);
                // Windows slår av skjermen selv; skulle noe (f.eks. en video i
                // skjermspareren) holde den på, slår vi den av, og slutter å tegne.
                if let Some(min) = win::display_off_min() {
                    if min > 0 && !off_sent && idle_ms > min as u64 * 60_000 + 5_000 {
                        log("skjermen skal være av: lukker og slår av skjermen");
                        off_sent = true;
                        win::monitor_off(&app, PREFIX);
                        std::thread::sleep(Duration::from_millis(400));
                        close_windows(&app);
                        // ACTIVE beholdes til du rører musa, så den ikke starter igjen.
                    }
                }
            }
            continue;
        }
        STOP.store(false, Ordering::Relaxed);
        let s = app.state::<SettingsState>().get().screensaver;
        if s.off || idle_ms < s.delay_min.max(1) as u64 * 60_000 {
            note_reason("");
            continue;
        }
        if let Some(r) = blocked() {
            note_reason(&r);
            continue;
        }
        note_reason("");
        show(&app);
    }
}

/// Hvorfor skjermspareren ikke skal starte nå (None = fritt fram).
fn blocked() -> Option<String> {
    #[cfg(windows)]
    {
        return win::blocked();
    }
    #[allow(unreachable_code)]
    None
}

fn show(app: &AppHandle) {
    if ACTIVE.swap(true, Ordering::Relaxed) {
        return;
    }
    FRESH.store(true, Ordering::Relaxed);
    log("starter");
    let mons = crate::modules::wallpaper::desktop::stable_monitors();
    for (i, m) in mons.iter().enumerate() {
        if let Err(e) = create_window(app, i, m) {
            log(&format!("kunne ikke lage vindu {i}: {e}"));
        }
    }
}

fn close_windows(app: &AppHandle) {
    for (label, w) in app.webview_windows() {
        if label.starts_with(PREFIX) {
            let _ = w.destroy();
        }
    }
}

fn stop(app: &AppHandle) {
    if !ACTIVE.swap(false, Ordering::Relaxed) {
        return;
    }
    log("stopper");
    close_windows(app);
}

fn create_window(
    app: &AppHandle,
    i: usize,
    m: &crate::modules::wallpaper::desktop::Monitor,
) -> tauri::Result<()> {
    let label = format!("{PREFIX}{i}");
    if app.get_webview_window(&label).is_some() {
        return Ok(());
    }
    // Samme WebView2-oppsett (mappe + flagg) som bakgrunnen, så de deler nettleserprosess.
    let data_dir = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("wallpaper-webview");
    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("screensaver/screensaver.html".into()))
        .title("Privat Desktop – skjermsparer")
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .shadow(false)
        .inner_size(m.width as f64, m.height as f64)
        .background_color(tauri::window::Color(0, 0, 0, 255))
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .data_directory(data_dir)
        .additional_browser_args(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion \
             --autoplay-policy=no-user-gesture-required",
        )
        .build()?;
    #[cfg(windows)]
    {
        if let Ok(h) = win.hwnd() {
            win::cover(h.0 as isize, m.x, m.y, m.width, m.height, m.primary);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = win.set_position(tauri::PhysicalPosition::new(m.x, m.y));
        let _ = win.show();
    }
    Ok(())
}

// ---------- Hvor lenge har du vært borte ----------

#[derive(Default)]
struct Idle {
    /// Siste gang en håndkontroll ble brukt (ms, GetTickCount).
    pad_tick: u32,
    pads: Option<[u32; 4]>,
}

impl Idle {
    /// (ms siden siste aktivitet, «aktivitets-teller» som endres ved hver aktivitet)
    fn read(&mut self) -> (u64, u32) {
        #[cfg(windows)]
        {
            let (now, last) = win::last_input();
            if let Some(packets) = win::pad_packets() {
                if self.pads.is_some_and(|p| p != packets) {
                    self.pad_tick = now;
                }
                self.pads = Some(packets);
            }
            let last = if self.pad_tick != 0 && now.wrapping_sub(self.pad_tick) < now.wrapping_sub(last) {
                self.pad_tick
            } else {
                last
            };
            return (now.wrapping_sub(last) as u64, last);
        }
        #[allow(unreachable_code)]
        {
            let _ = &self.pads;
            (0, 0)
        }
    }
}

// ---------- Kommandoer ----------

#[tauri::command]
pub fn screensaver_get(app: AppHandle) -> Info {
    let s = app.state::<SettingsState>().get().screensaver;
    #[cfg(windows)]
    let display_off_sec = win::display_off_seconds_raw();
    #[cfg(not(windows))]
    let display_off_sec: Option<u32> = None;
    let display_off_min = display_off_sec.map(|s| s.div_ceil(60));
    Info { enabled: !s.off, delay_min: s.delay_min, display_off_min, display_off_sec, active: ACTIVE.load(Ordering::Relaxed) }
}

#[tauri::command]
pub async fn screensaver_set(app: AppHandle, enabled: Option<bool>, delay_min: Option<u32>) {
    let st = app.state::<SettingsState>();
    if let Some(d) = delay_min {
        st.update(|x| x.screensaver.delay_min = d.clamp(1, 120));
    }
    if let Some(on) = enabled {
        st.update(|x| x.screensaver.off = !on);
        if on {
            apply_windows_settings(&app, false);
        } else {
            #[cfg(windows)]
            if st.get().screensaver.win_saver_was_on {
                win::set_windows_saver(true);
                st.update(|x| x.screensaver.win_saver_was_on = false);
            }
        }
    }
}

/// Windows sin «Slå av skjermen etter» (minutter, 0 = aldri).
#[tauri::command]
pub async fn screensaver_set_display_off(minutes: u32) -> Result<(), String> {
    #[cfg(windows)]
    {
        log(&format!("skjermen slås av etter {minutes} min (valgt i menyen)"));
        return win::set_display_off_min(minutes);
    }
    #[allow(unreachable_code)]
    {
        let _ = minutes;
        Err("Bare på Windows".into())
    }
}

/// «Vis nå» (for å teste). Lukkes av første bevegelse som vanlig.
#[tauri::command]
pub async fn screensaver_show(app: AppHandle) {
    // Gi menyen tid til å lukke seg og musa tid til å stoppe.
    std::thread::sleep(Duration::from_millis(700));
    show(&app);
}

/// Vinduet merket bevegelse/tast (i tillegg til sjekken over).
#[tauri::command]
pub fn screensaver_stop() {
    if ACTIVE.load(Ordering::Relaxed) {
        STOP.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
pub async fn screensaver_playlist(app: AppHandle, window: tauri::WebviewWindow) -> Playlist {
    let monitor = window
        .label()
        .strip_prefix(PREFIX)
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    let items = crate::modules::wallpaper::items(&app)
        .into_iter()
        .filter(|i| i.kind != "builtin")
        .collect();
    Playlist { items, monitor }
}
