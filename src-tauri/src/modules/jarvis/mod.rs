//! «Jarvis»-stemmekommandoer.
//!
//! Si «Jarvis» (og gjerne kommandoen i samme slengen): «Jarvis, åpne Arena Breakout»,
//! «Jarvis, jeg vil se på CaseOh».
//!
//!  1. Vekkeordet høres LOKALT av Windows sin egen talegjenkjenning (wake.rs).
//!     Ingenting sendes noe sted før du har sagt «Jarvis».
//!  2. Mikrofonen holdes i et kort minne (ca. 12 s, bare i RAM, mic.rs), så kommandoen
//!     du sa rett etter «Jarvis» er med. Etter vekkeordet tas det opp til du er stille.
//!  3. Opptaket går til Groq Whisper (tale → tekst), og en rask Groq-modell gjør
//!     teksten om til en handling (intent.rs).
//!  4. Handlingen utføres (actions.rs): starte spill/programmer (Steam, Start-menyen,
//!     dokken), åpne YouTube-kanal/søk, nettsider, Google-søk, musikk, eller spørre AI-chatten.
//!
//! Windows deler mikrofonen, så Discord virker som før. Et lite «Lytter …»-felt
//! øverst på skjermen (vinduet "voice") viser hva som skjer, uten å ta fokus fra spill.

pub(crate) mod actions;
#[cfg(windows)]
mod mic;
#[cfg(windows)]
mod wake;

use crate::settings::SettingsState;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
#[cfg(windows)]
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "voice";
const W: f64 = 520.0;
const H: f64 = 110.0;

/// Hint til Whisper om ord og navn som ofte dukker opp.
const WHISPER_HINT: &str = "Artex, åpne Steam. Artex, jeg vil se på CaseOh. Artex, start Arena Breakout Infinite.";

#[derive(Serialize, Clone, Default)]
pub struct Status {
    /// off | idle | listening | thinking | done | error
    pub state: String,
    pub text: String,
    /// Det Jarvis hørte (vises lite under).
    pub heard: String,
}

#[derive(Default)]
pub struct JarvisState {
    gen: AtomicU32,
    busy: AtomicBool,
    shown: AtomicU32,
    status: Mutex<Status>,
    problem: Mutex<String>,
    #[cfg(windows)]
    mic: Mutex<Option<Arc<mic::Mic>>>,
    /// Trykk-og-snakk: opptaket startet her (None = ikke holdt inne).
    ptt: Mutex<Option<u64>>,
}

pub fn start(app: &AppHandle) {
    if !app.state::<SettingsState>().get().jarvis_off {
        enable(app);
    }
}

fn enable(app: &AppHandle) {
    let st = app.state::<JarvisState>();
    let g = st.gen.fetch_add(1, Ordering::SeqCst) + 1;
    *st.problem.lock().unwrap() = String::new();
    #[cfg(windows)]
    {
        let m = Arc::new(mic::Mic::new());
        *st.mic.lock().unwrap() = Some(m.clone());
        let a = app.clone();
        std::thread::spawn(move || m.run(move || alive(&a, g)));
        let a = app.clone();
        std::thread::spawn(move || wake::run(a, g));
    }
    #[cfg(not(windows))]
    let _ = g;
}

fn disable(app: &AppHandle) {
    let st = app.state::<JarvisState>();
    st.gen.fetch_add(1, Ordering::SeqCst);
    #[cfg(windows)]
    {
        *st.mic.lock().unwrap() = None;
    }
    hide(app);
}

/// Lever tråden fortsatt (ikke slått av/på igjen siden)?
pub(crate) fn alive(app: &AppHandle, g: u32) -> bool {
    app.state::<JarvisState>().gen.load(Ordering::SeqCst) == g
}

/// Noe gikk galt ved oppstart (f.eks. mangler engelsk talegjenkjenning).
pub(crate) fn report_problem(app: &AppHandle, msg: &str) {
    crate::logfile::write(&format!("Jarvis: {msg}"));
    *app.state::<JarvisState>().problem.lock().unwrap() = msg.to_string();
    show_status(app, "error", &format!("Artex isn't working: {msg}"), "");
    hide_later(app, 12);
}

/// Kalles når Windows har hørt «Jarvis». `phrase_secs` = hvor lang hele setningen var.
#[cfg(windows)]
pub(crate) fn on_wake(app: &AppHandle, g: u32, phrase_secs: f32) {
    let st = app.state::<JarvisState>();
    if !alive(app, g) || st.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let a = app.clone();
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(&a, phrase_secs)));
        if r.is_err() {
            show_status(&a, "error", "Noe gikk galt", "");
            hide_later(&a, 4);
        }
        a.state::<JarvisState>().busy.store(false, Ordering::SeqCst);
    });
}

#[cfg(windows)]
fn handle(app: &AppHandle, phrase_secs: f32) {
    let Some(m) = app.state::<JarvisState>().mic.lock().unwrap().clone() else { return };
    show_status(app, "listening", "Listening …", "");
    let Some(samples) = m.record_command(phrase_secs) else {
        show_status(app, "error", "Didn't hear a command", "");
        hide_later(app, 3);
        return;
    };
    process(app, samples);
}

/// Lyd → tekst → handling (brukes av både vekkeordet og trykk-og-snakk).
#[cfg(windows)]
fn process(app: &AppHandle, samples: Vec<f32>) {
    show_status(app, "thinking", "One moment …", "");
    let wav = mic::wav(&samples);
    let text = match tauri::async_runtime::block_on(crate::modules::chat::providers::transcribe_with(
        wav,
        "audio/wav",
        Some(WHISPER_HINT),
    )) {
        Ok(t) => t,
        Err(e) => {
            show_status(app, "error", &e, "");
            hide_later(app, 6);
            return;
        }
    };
    let cmd = strip_wake(&text);
    if cmd.is_empty() || is_hallucination(&cmd) {
        show_status(app, "error", "Didn't hear a command", &text);
        hide_later(app, 3);
        return;
    }
    show_status(app, "thinking", "One moment …", &cmd);
    match actions::run(app, &cmd) {
        Ok(msg) => {
            show_status(app, "done", &msg, &cmd);
            hide_later(app, 3);
        }
        Err(e) => {
            show_status(app, "error", &e, &cmd);
            hide_later(app, 6);
        }
    }
}

/// Hold inne hurtigtasten (Ctrl+Alt+V) og snakk, slipp = utfør. Ingen vekkeord nødvendig,
/// så det virker selv når Windows ikke hører «Jarvis».
pub fn push_to_talk(app: &AppHandle, pressed: bool) {
    #[cfg(windows)]
    {
        let st = app.state::<JarvisState>();
        let Some(m) = st.mic.lock().unwrap().clone() else {
            if pressed {
                show_status(app, "error", "Turn on Artex voice commands first (dock ⚙)", "");
                hide_later(app, 4);
            }
            return;
        };
        if pressed {
            if st.busy.load(Ordering::SeqCst) {
                return;
            }
            *st.ptt.lock().unwrap() = Some(m.mark());
            show_status(app, "listening", "Listening … release to send", "");
            return;
        }
        let Some(start) = st.ptt.lock().unwrap().take() else { return };
        if st.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let a = app.clone();
        std::thread::spawn(move || {
            // Litt ekstra så siste ord kommer med.
            std::thread::sleep(Duration::from_millis(250));
            match m.take_since(start) {
                Some(s) => {
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| process(&a, s)));
                    if r.is_err() {
                        show_status(&a, "error", "Something went wrong", "");
                        hide_later(&a, 4);
                    }
                }
                None => {
                    show_status(&a, "error", "Too short. Hold the keys while you talk.", "");
                    hide_later(&a, 3);
                }
            }
            a.state::<JarvisState>().busy.store(false, Ordering::SeqCst);
        });
    }
    #[cfg(not(windows))]
    let _ = (app, pressed);
}

/// Fjerner «Jarvis» (og «hei/hey/ok») først i teksten.
fn strip_wake(text: &str) -> String {
    let mut t = text.trim().to_string();
    loop {
        let low = t.to_lowercase();
        let mut cut = None;
        for w in ["hey", "hei", "ok", "okay", "artex", "arctex", "artecs", "jarvis", "jarvisen", "javis", "jervis", "jarvi"] {
            if low.starts_with(w) && !low[w.len()..].starts_with(|c: char| c.is_alphanumeric()) {
                cut = Some(w.len());
                break;
            }
        }
        match cut {
            Some(n) => t = t[n..].trim_start_matches(|c: char| !c.is_alphanumeric()).to_string(),
            None => break,
        }
    }
    t.trim().trim_end_matches('.').trim().to_string()
}

/// Whisper finner av og til på tekst når det er stille (særlig på norsk).
fn is_hallucination(t: &str) -> bool {
    let l = t.to_lowercase();
    ["teksting av", "tekstet av", "takk for att", "takk for at du så", "subtitles by", "thanks for watching", "undertekster"]
        .iter()
        .any(|p| l.contains(p))
}

// ---------------- Feltet øverst på skjermen ----------------

pub(crate) fn show_status(app: &AppHandle, state: &str, text: &str, heard: &str) {
    let s = Status { state: state.into(), text: text.into(), heard: heard.into() };
    *app.state::<JarvisState>().status.lock().unwrap() = s.clone();
    app.state::<JarvisState>().shown.fetch_add(1, Ordering::SeqCst);
    if let Err(e) = ensure_window(app) {
        log::warn!("Jarvis-feltet: {e}");
        return;
    }
    let _ = app.emit_to(LABEL, "jarvis-state", &s);
    if let Some(w) = app.get_webview_window(LABEL) {
        #[cfg(windows)]
        if let Ok(h) = w.hwnd() {
            show_noactivate(h.0 as isize);
        }
        #[cfg(not(windows))]
        let _ = w.show();
    }
}

/// Skjul feltet etter noen sekunder (hvis ingenting nytt har skjedd).
pub(crate) fn hide_later(app: &AppHandle, secs: u64) {
    let n = app.state::<JarvisState>().shown.load(Ordering::SeqCst);
    let a = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(secs));
        if a.state::<JarvisState>().shown.load(Ordering::SeqCst) == n {
            hide(&a);
        }
    });
}

fn hide(app: &AppHandle) {
    let s = Status { state: "idle".into(), ..Default::default() };
    *app.state::<JarvisState>().status.lock().unwrap() = s.clone();
    let _ = app.emit_to(LABEL, "jarvis-state", &s);
    if let Some(w) = app.get_webview_window(LABEL) {
        // La ut-animasjonen bli ferdig først.
        let w = w.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(350));
            let _ = w.hide();
        });
    }
}

fn ensure_window(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("voice/voice.html".into()))
        .title("Artex")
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
        .inner_size(W, H)
        .build()?;
    let _ = win.set_ignore_cursor_events(true);
    if let Some(m) = app.primary_monitor()?.or(win.current_monitor()?) {
        let scale = m.scale_factor();
        let x = m.position().x + (m.size().width as i32 - (W * scale) as i32) / 2;
        let y = m.position().y + (28.0 * scale) as i32;
        win.set_position(tauri::PhysicalPosition::new(x, y))?;
    }
    Ok(())
}

#[cfg(windows)]
fn show_noactivate(hwnd_raw: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let hwnd = HWND(hwnd_raw as _);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

// ---------------- Kommandoer fra grensesnittet ----------------

#[derive(Serialize)]
pub struct Info {
    enabled: bool,
    problem: String,
}

#[tauri::command]
pub fn jarvis_get(app: AppHandle) -> Info {
    Info {
        enabled: !app.state::<SettingsState>().get().jarvis_off,
        problem: app.state::<JarvisState>().problem.lock().unwrap().clone(),
    }
}

#[tauri::command]
pub async fn jarvis_set_enabled(app: AppHandle, on: bool) -> Result<(), String> {
    app.state::<SettingsState>().update(|s| s.jarvis_off = !on);
    if on {
        enable(&app);
        show_status(&app, "done", "Artex is on. Say “Artex” and what you want.", "");
        hide_later(&app, 3);
    } else {
        disable(&app);
    }
    let _ = app.emit("jarvis-enabled", on);
    Ok(())
}

/// Feltet spør om siste tilstand når det lastes.
#[tauri::command]
pub fn jarvis_status(app: AppHandle) -> Status {
    app.state::<JarvisState>().status.lock().unwrap().clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips() {
        assert_eq!(strip_wake("Jarvis, åpne Arena Breakout."), "åpne Arena Breakout");
        assert_eq!(strip_wake("Hey Jarvis jeg vil se på CaseOh"), "jeg vil se på CaseOh");
        assert_eq!(strip_wake("Jarvisen åpne steam"), "åpne steam");
        assert_eq!(strip_wake("Jarvis."), "");
    }
}
