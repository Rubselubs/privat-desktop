//! Artex Start: egen Start-meny i Artex-stil som erstatter Windows sin.
//!
//! - Start-knappen i dokken åpner den.
//! - Win-tasten åpner/lukker den også (kan slås av i dokk-⚙). Win+R/L/E/D utføres av Artex,
//!   og Windows sin egen Start lukkes hvis den likevel dukker opp (se «Win-tasten» nederst).
//! - Vinduet lages én gang og gjemmes (ikke ødelegges), så det åpner raskt.

use crate::settings::SettingsState;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder, WindowEvent};

pub const LABEL: &str = "startmenu";
/// Litt bredere enn Windows 11 sin Start (7 kolonner), og lavere.
const W: f64 = 720.0;
const H: f64 = 424.0;
const GAP: f64 = 10.0;

static APP: OnceLock<AppHandle> = OnceLock::new();
/// Når menyen sist ble gjemt (et klikk på Start-knappen mens den er åpen skal lukke den,
/// men klikket fjerner fokus først, så vi må huske at den nettopp var åpen).
static HIDDEN_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
/// Filvelgeren er åpen: ikke gjem menyen når den mister fokus.
static PICKING: AtomicBool = AtomicBool::new(false);
/// Menyen er åpen (vår egen sannhet; is_visible kan henge etter mens den gjemmes/vises).
static OPEN: AtomicBool = AtomicBool::new(false);
/// Menyen er på vei ned (venter på at siden er tømt).
static HIDING: AtomicBool = AtomicBool::new(false);
/// Menyen ble åpnet igjen mens den var på vei ned: ikke gjem den likevel.
static SHOWN_SINCE: AtomicBool = AtomicBool::new(false);
/// Når menyen sist ble vist: et fokustap rett etter (vinduet som hadde fokus tar det
/// tilbake) skal ikke lukke menyen.
static SHOWN_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
/// Kopi av Settings.dock.start_win_key, så tastaturkroken svarer på mikrosekunder
/// (Windows fjerner en krok som bruker for lang tid, uten å si fra).
static WIN_KEY_ON: AtomicBool = AtomicBool::new(true);
/// Win-tasten er gjort om til F24 (Scancode Map): Windows kan ikke åpne sin Start, så vakten trengs ikke.
static REMAP_ON: AtomicBool = AtomicBool::new(false);

pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
    REMAP_ON.store(remap_active(), Relaxed);
    WIN_KEY_ON.store(app.state::<SettingsState>().get().dock.start_win_key, Relaxed);
    #[cfg(windows)]
    hook::install();
    // Lag vinduet litt etter oppstart, så første trykk på Start åpner med en gang.
    let a = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(8));
        let a2 = a.clone();
        let _ = a.run_on_main_thread(move || {
            let _ = ensure(&a2);
        });
    });
}

fn win_key_enabled() -> bool {
    WIN_KEY_ON.load(Relaxed)
}

fn ensure(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Ok(w);
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("start/start.html".into()))
        .title("Start")
        .data_directory(crate::shared_webview::dir(app))
        .additional_browser_args(crate::shared_webview::ARGS)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .inner_size(W, H)
        .build()?;
    #[cfg(windows)]
    no_dwm_fade(&w);
    let w2 = w.clone();
    w.on_window_event(move |e| match e {
        WindowEvent::Focused(false) => {
            let fresh = SHOWN_AT.lock().unwrap().map(|t| t.elapsed().as_millis() < 600).unwrap_or(false);
            if fresh {
                crate::logfile::write("start: mistet fokus rett etter åpning, blir stående");
            } else if !PICKING.load(Relaxed) {
                hide_win(&w2);
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_win(&w2);
        }
        _ => {}
    });
    Ok(w)
}

fn hide_win(w: &tauri::WebviewWindow) {
    if OPEN.load(Relaxed) {
        crate::logfile::write("start: lukker menyen");
    }
    OPEN.store(false, Relaxed);
    if w.is_visible().unwrap_or(false) && !HIDING.swap(true, Relaxed) {
        *HIDDEN_AT.lock().unwrap() = Some(std::time::Instant::now());
        // Tøm menyen FØR vinduet gjemmes: Windows viser siste bilde av vinduet i et øyeblikk
        // neste gang det vises, og da blinket den gamle menyen før animasjonen (0.15.56).
        let _ = w.emit("start-closed", ());
        let w2 = w.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            let w3 = w2.clone();
            let _ = w2.run_on_main_thread(move || {
                HIDING.store(false, Relaxed);
                if !SHOWN_SINCE.swap(false, Relaxed) {
                    let _ = w3.hide();
                }
            });
        });
    }
}

/// Ingen fade-animasjon fra Windows når menyen vises/gjemmes (den ga et gjennomsiktig spøkelse).
#[cfg(windows)]
fn no_dwm_fade(w: &tauri::WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
    if let Ok(h) = w.hwnd() {
        let on: i32 = 1;
        unsafe {
            let _ = DwmSetWindowAttribute(
                windows::Win32::Foundation::HWND(h.0 as _),
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &on as *const _ as *const _,
                4,
            );
        }
    }
}

/// Midt på skjermen der dokken er, rett over dokken (dokken er en AppBar, så
/// arbeidsområdet slutter over den).
fn place(app: &AppHandle, w: &tauri::WebviewWindow) {
    let mon = app
        .get_webview_window(super::LABEL)
        .and_then(|d| d.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(mon) = mon else { return };
    let scale = mon.scale_factor();
    let area = mon.work_area();
    let (pw, ph) = ((W * scale).round() as i32, (H * scale).round() as i32);
    let x = area.position.x + (area.size.width as i32 - pw) / 2;
    let y = area.position.y + area.size.height as i32 - ph - (GAP * scale).round() as i32;
    let _ = w.set_size(PhysicalSize::new(pw as u32, ph as u32));
    let _ = w.set_position(PhysicalPosition::new(x, y.max(area.position.y)));
}

/// Åpner menyen, eller lukker den hvis den er åpen.
pub fn toggle(app: &AppHandle) {
    let Ok(w) = ensure(app) else { return };
    let vis = w.is_visible().unwrap_or(false);
    let hiding = HIDING.load(Relaxed);
    let recent = HIDDEN_AT.lock().unwrap().map(|t| t.elapsed().as_millis() < 300).unwrap_or(false);
    let open = OPEN.load(Relaxed);
    crate::logfile::write(&format!("start: toggle åpen={open} synlig={vis} gjemmer={hiding} nettopp_gjemt={recent} fokus={}", w.is_focused().unwrap_or(false)));
    if open || (vis && !hiding) {
        // Lukking med Win: fokuset går tilbake til et annet vindu, og vakten mot Windows sin
        // Start må ikke tro at det er Windows sin Start og åpne Artex Start igjen (0.15.54).
        forget_win();
        hide_win(&w);
        return;
    }
    // Klikket på Start-knappen tok fokus fra menyen og gjemte den akkurat nå: bli lukket.
    if !recent {
        show(app);
    }
}

/// Vis og gi fokus, også over spill i (kantløs) fullskjerm: Windows nekter ofte et
/// bakgrunnsprogram å ta fokus, så force_foreground (AttachThreadInput) tar det 120 ms etter.
fn present(w: &tauri::WebviewWindow) {
    OPEN.store(true, Relaxed);
    *SHOWN_AT.lock().unwrap() = Some(std::time::Instant::now());
    let _ = w.show();
    let _ = w.set_always_on_top(true);
    let _ = w.set_focus();
    // Sjekk litt etter om vi faktisk fikk fokus (is_focused rett her er alltid usann, fordi
    // fokusmeldingen ikke er behandlet ennå). 0.15.61 sendte da et Alt-trykk hver gang, som
    // satte vinduet i menymodus, mistet fokus og gjemte menyen igjen med en gang.
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        let h = h.0 as isize;
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            force_foreground(h);
        });
    }
}

/// Lån fokus fra vinduet som har det (spill, Claude …) uten tastetrykk: AttachThreadInput.
#[cfg(windows)]
fn force_foreground(h: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow};
    unsafe {
        let h = HWND(h as _);
        if !OPEN.load(Relaxed) || !IsWindowVisible(h).as_bool() || GetForegroundWindow() == h {
            return;
        }
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        if fg_thread != 0 && fg_thread != me {
            let _ = AttachThreadInput(me, fg_thread, true);
            let _ = BringWindowToTop(h);
            let _ = SetForegroundWindow(h);
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        crate::logfile::write(&format!("start: tok fokus selv: {}", GetForegroundWindow() == h));
    }
}

/// Vis menyen (uansett om den nettopp ble gjemt).
fn show(app: &AppHandle) {
    let Ok(w) = ensure(app) else { return };
    let hiding = HIDING.load(Relaxed);
    let was = w.is_visible().unwrap_or(false) && !hiding;
    place(app, &w);
    if hiding {
        SHOWN_SINCE.store(true, Relaxed);
    }
    if !was {
        let _ = w.emit("start-open", ());
    }
    present(&w);
}

fn toggle_async(app: AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || toggle(&a));
}

// ---------- Kommandoer ----------

#[tauri::command]
pub async fn start_toggle(app: AppHandle) {
    toggle_async(app);
}

#[tauri::command]
pub async fn start_hide(app: AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        hide_win(&w);
    }
}

#[derive(Serialize, Clone)]
pub struct StartApp {
    pub name: String,
    pub path: String,
}

static APPS: Mutex<Option<Vec<StartApp>>> = Mutex::new(None);

/// Alle apper i Windows sin Start-meny (også Store-apper), til «legg til»-lista.
#[tauri::command]
pub async fn start_apps(refresh: bool) -> Vec<StartApp> {
    if !refresh {
        if let Some(v) = APPS.lock().unwrap().clone() {
            return v;
        }
    }
    let v = tauri::async_runtime::spawn_blocking(list_apps).await.unwrap_or_default();
    if !v.is_empty() {
        *APPS.lock().unwrap() = Some(v.clone());
    }
    v
}

#[cfg(windows)]
fn list_apps() -> Vec<StartApp> {
    use std::os::windows::process::CommandExt;
    let ps = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | ForEach-Object { $_.Name + [char]9 + $_.AppID }";
    let Ok(out) = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(0x0800_0000)
        .output()
    else {
        return Vec::new();
    };
    let mut v: Vec<StartApp> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let (name, id) = l.split_once('\t')?;
            let (name, id) = (name.trim(), id.trim());
            if name.is_empty() || id.is_empty() || id.contains('"') {
                return None;
            }
            // Vanlige programmer har en ekte sti som AppID: bruk den (bedre ikon og
            // «åpne filplassering»). Resten startes via shell:AppsFolder.
            let path = if std::path::Path::new(id).is_file() { id.to_string() } else { format!("shell:AppsFolder\\{id}") };
            Some(StartApp { name: name.to_string(), path })
        })
        .collect();
    v.sort_by_key(|a| a.name.to_lowercase());
    v.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    v
}

#[cfg(not(windows))]
fn list_apps() -> Vec<StartApp> {
    Vec::new()
}

/// Velg en app med Windows sin filvelger (for ting som ikke er i Start-menyen).
#[tauri::command]
pub async fn start_pick_file(app: AppHandle) -> Option<StartApp> {
    use tauri_plugin_dialog::DialogExt;
    PICKING.store(true, Relaxed);
    let picked = app
        .dialog()
        .file()
        .set_title("Choose an app for Artex Start")
        .add_filter("Apps and shortcuts", &["lnk", "exe", "url", "appref-ms"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok());
    PICKING.store(false, Relaxed);
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_focus();
    }
    let p = picked?;
    Some(StartApp { name: super::nice_name(&p), path: p.to_string_lossy().into_owned() })
}

/// Navnet på Windows-kontoen (Microsoft-kontoen sitt fulle navn når det finnes).
#[tauri::command]
pub async fn start_user() -> String {
    tauri::async_runtime::spawn_blocking(user_name).await.unwrap_or_default()
}

#[cfg(windows)]
fn user_name() -> String {
    use windows::core::PCWSTR;
    use windows::Win32::NetworkManagement::NetManagement::{NetApiBufferFree, NetUserGetInfo, USER_INFO_10};
    let login = std::env::var("USERNAME").unwrap_or_default();
    let wide: Vec<u16> = login.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut buf: *mut u8 = std::ptr::null_mut();
        if NetUserGetInfo(PCWSTR::null(), PCWSTR(wide.as_ptr()), 10, &mut buf) == 0 && !buf.is_null() {
            let info = &*(buf as *const USER_INFO_10);
            let full = info.usri10_full_name.to_string().unwrap_or_default();
            let _ = NetApiBufferFree(Some(buf as _));
            if !full.trim().is_empty() {
                return full.trim().to_string();
            }
        }
    }
    login
}

#[cfg(not(windows))]
fn user_name() -> String {
    std::env::var("USER").unwrap_or_default()
}

/// Av/på-knappen og kontomenyen.
#[tauri::command]
pub async fn start_power(app: AppHandle, action: String) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(LABEL) {
        hide_win(&w);
    }
    if matches!(action.as_str(), "shutdown" | "restart" | "signout") {
        // Lagre innstillinger og gi oppgavelinja tilbake før Windows lukker alt.
        app.state::<SettingsState>().save_now();
    }
    tauri::async_runtime::spawn_blocking(move || power(&action)).await.map_err(|e| e.to_string())?
}

#[cfg(windows)]
fn power(action: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let run = |exe: &str, args: &[&str]| {
        std::process::Command::new(exe)
            .args(args)
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    match action {
        "shutdown" => run("shutdown.exe", &["/s", "/hybrid", "/t", "0"]),
        "restart" => run("shutdown.exe", &["/r", "/t", "0"]),
        "signout" => run("shutdown.exe", &["/l"]),
        "lock" => run("rundll32.exe", &["user32.dll,LockWorkStation"]),
        "sleep" => {
            // Litt pause så menyen rekker å forsvinne.
            std::thread::sleep(std::time::Duration::from_millis(300));
            let ok = unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) };
            if ok { Ok(()) } else { Err("Windows didn't go to sleep".into()) }
        }
        "account" => run("explorer.exe", &["ms-settings:yourinfo"]),
        _ => Err("unknown action".into()),
    }
}

#[cfg(not(windows))]
fn power(_action: &str) -> Result<(), String> {
    Err("Only supported on Windows".into())
}

/// Dokk-⚙ «Open log»: viser loggfila valgt i Filutforsker (uten Win-tasten), så den kan dras inn i chatten.
#[tauri::command]
pub async fn open_log() {
    let p = crate::logfile::dir().join("privat-desktop.log");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", p.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = p;
}

/// Dokk-⚙: skal Win-tasten åpne Artex Start?
#[tauri::command]
pub async fn start_win_key_get(app: AppHandle) -> bool {
    app.state::<SettingsState>().get().dock.start_win_key
}

#[tauri::command]
pub async fn start_win_key_set(app: AppHandle, on: bool) {
    app.state::<SettingsState>().update(|s| s.dock.start_win_key = on);
    WIN_KEY_ON.store(on, Relaxed);
}

/// Skuddsikker blokkering av Windows sin Start: «Scancode Map» i registeret gjør den fysiske
/// Win-tasten om til F24 i tastaturdriveren, så Windows aldri ser et Win-trykk og ikke kan
/// åpne sin egen Start. Kroken behandler F24 som Win (Artex Start alene, Win+tast sendes
/// videre). Krever administrator og omstart. Tidligere Scancode Map tas vare på og settes tilbake.
const REMAP_KEY: &str = r"HKLM:\SYSTEM\CurrentControlSet\Control\Keyboard Layout";
/// Header (8 nullbytes), antall = 3, LWin(E0 5B)→F24(76), RWin(E0 5C)→F24, terminator.
const REMAP_BYTES: [u8; 24] = [0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0x76, 0, 0x5B, 0xE0, 0x76, 0, 0x5C, 0xE0, 0, 0, 0, 0];

#[cfg(windows)]
fn remap_active() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::*;
    let mut buf = [0u8; 512];
    let mut size = buf.len() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Control\\Keyboard Layout"),
            w!("Scancode Map"),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    r == ERROR_SUCCESS && buf[..size as usize].windows(4).any(|w| w == [0x76, 0, 0x5B, 0xE0])
}

#[cfg(not(windows))]
fn remap_active() -> bool {
    false
}

#[tauri::command]
pub async fn start_remap_get() -> bool {
    remap_active()
}

/// Slår blokkeringen på/av. Spør om administrator (UAC) og ber om omstart.
#[tauri::command]
pub async fn start_remap_set(app: AppHandle, on: bool) -> Result<(), String> {
    let r = remap_set(&app, on).await;
    if let Err(e) = &r {
        use tauri_plugin_dialog::DialogExt;
        app.dialog().message(format!("Couldn't change the Win key: {e}")).title("Artex Start").show(|_| {});
    }
    r
}

async fn remap_set(app: &AppHandle, on: bool) -> Result<(), String> {
    let bytes = REMAP_BYTES.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(",");
    let k = REMAP_KEY;
    let inner = if on {
        format!(
            "$k='{k}'; $o=(Get-ItemProperty $k -Name 'Scancode Map' -EA SilentlyContinue).'Scancode Map'; \
             if ($o -and -not (Get-ItemProperty $k -Name 'Scancode Map Artex Backup' -EA SilentlyContinue)) \
             {{ New-ItemProperty $k -Name 'Scancode Map Artex Backup' -PropertyType Binary -Value $o -Force | Out-Null }}; \
             New-ItemProperty $k -Name 'Scancode Map' -PropertyType Binary -Value ([byte[]]({bytes})) -Force | Out-Null"
        )
    } else {
        format!(
            "$k='{k}'; $b=(Get-ItemProperty $k -Name 'Scancode Map Artex Backup' -EA SilentlyContinue).'Scancode Map Artex Backup'; \
             if ($b) {{ New-ItemProperty $k -Name 'Scancode Map' -PropertyType Binary -Value $b -Force | Out-Null; \
             Remove-ItemProperty $k -Name 'Scancode Map Artex Backup' }} \
             else {{ Remove-ItemProperty $k -Name 'Scancode Map' -EA SilentlyContinue }}"
        )
    };
    tauri::async_runtime::spawn_blocking(move || run_elevated(&inner)).await.map_err(|e| e.to_string())??;
    if remap_active() != on {
        return Err("Windows didn't save the change (was the admin prompt cancelled?)".into());
    }
    use tauri_plugin_dialog::DialogExt;
    app.dialog()
        .message(if on {
            "Done. Restart your PC to finish.\n\nAfter the restart, Windows can't open its own Start: the Win key only opens Artex Start, and Win shortcuts (Win+D, Win+E, Win+L …) still work. While Artex isn't running, the Win key does nothing. Untick this in the dock ⚙ to undo."
        } else {
            "Done. Restart your PC to give Windows its normal Win key back."
        })
        .title("Artex Start")
        .show(|_| {});
    Ok(())
}

#[cfg(windows)]
fn run_elevated(script: &str) -> Result<(), String> {
    use base64::Engine;
    use std::os::windows::process::CommandExt;
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let enc = base64::engine::general_purpose::STANDARD.encode(utf16);
    let outer = format!(
        "Start-Process powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile -ExecutionPolicy Bypass -EncodedCommand {enc}'"
    );
    let st = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &outer])
        .creation_flags(0x0800_0000)
        .status()
        .map_err(|e| e.to_string())?;
    if st.success() { Ok(()) } else { Err("The admin prompt was cancelled".into()) }
}

#[cfg(not(windows))]
fn run_elevated(_script: &str) -> Result<(), String> {
    Err("Only supported on Windows".into())
}

/// «Search Windows»: åpner Windows-søket (Win+S) og skriver inn teksten.
#[tauri::command]
pub async fn start_windows_search(app: AppHandle, text: String) {
    if let Some(w) = app.get_webview_window(LABEL) {
        hide_win(&w);
    }
    let _ = tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_millis(120));
        forget_win();
        super::win::send_keys("search");
        #[cfg(windows)]
        if !text.is_empty() {
            // Søkeboksen trenger et øyeblikk på å åpne.
            std::thread::sleep(std::time::Duration::from_millis(650));
            type_text(&text);
        }
        #[cfg(not(windows))]
        let _ = text;
    })
    .await;
}

#[cfg(windows)]
fn type_text(text: &str) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    };
    let mut v = Vec::new();
    for u in text.encode_utf16() {
        for up in [false, true] {
            v.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: u,
                        dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE },
                        ..Default::default()
                    },
                },
            });
        }
    }
    unsafe {
        SendInput(&v, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Søket åpnes med vilje: vakten mot Windows sin Start skal ikke lukke det.
pub fn forget_win() {
    #[cfg(windows)]
    hook::forget_win();
}

// ---------- Win-tasten ----------
// Windows sin Start skal aldri vises, bare Artex Start. To lag:
//
// 1. Lavnivå tastaturkrok (egen tråd, ingen annen jobb): Win (og F24 med «Block Windows Start
//    completely») slukes ALLTID, og Win sendes aldri videre til Windows. Win alene = åpne/lukke
//    Artex Start. Win+R/L/E/D utfører Artex selv (run_combo); andre taster går videre uten Win.
//    Har et spill fokus, må Win trykkes to ganger for å åpne menyen (win_alone).
//    En 250 ms-timer slipper Win hvis key-up ble borte, kroken settes på nytt hvert 15. s,
//    og en livvakt starter en ny krok-tråd hvis hjerteslaget stopper i 3 s.
// 2. F24-hurtigtast: reserve når et administratorvindu (BDO) har fokus og kroken ikke ser tasten.
// 3. Vakt: åpner Windows sin Start seg likevel (Ctrl+Esc, krok borte …), lukkes den med Esc og
//    Artex Start vises. Står av når F24-ommappingen er aktiv.
#[cfg(windows)]
mod hook {
    use tauri::Manager;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
        VIRTUAL_KEY, VK_LWIN, VK_RWIN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, GetWindowThreadProcessId, SetTimer, SetWindowsHookExW,
        UnhookWindowsHookEx, EVENT_SYSTEM_FOREGROUND, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
        WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WM_HOTKEY,
    };

    /// Win holdes nede (ekte tast).
    static WIN_DOWN: AtomicBool = AtomicBool::new(false);
    /// Tidspunkt (GetTickCount) for siste ekte tastetrykk mens Win holdes. Holdte taster
    /// gjentar seg (autorepetisjon), så lang stillhet betyr at vi gikk glipp av at Win ble
    /// sluppet (f.eks. mens et administratorvindu hadde fokus). Da slippes Win, ellers ble
    /// alle taster til Win-snarveier (Win+D …) – bug i 0.15.48.
    static LAST_KEY_TICK: AtomicU32 = AtomicU32::new(0);
    const STALE_MS: u32 = 1500;
    /// En annen tast ble trykket mens Win ble holdt (da åpner ikke Win-slipp Artex Start).
    static WIN_SENT: AtomicBool = AtomicBool::new(false);
    const VK_F24: u16 = 0x87;
    static SEEN: AtomicBool = AtomicBool::new(false);
    /// Når Win sist ble trykket alene (ms siden Unix-epoken). Brukes av vakten under.
    static LAST_WIN_MS: AtomicU64 = AtomicU64::new(0);

    fn now_ms() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
    }

    fn set_hook() -> Option<HHOOK> {
        unsafe {
            let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).ok();
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc_), module.map(|m| m.into()), 0).ok()
        }
    }

    /// Logg uten å bremse krok-tråden (filskriving i krok-kallet kan ta lang tid, og da
    /// fjerner Windows kroken uten å si fra).
    fn log(s: String) {
        std::thread::spawn(move || crate::logfile::write(&s));
    }

    /// Når kroken sist så F24 (GetTickCount). Hurtigtast-reserven skal ikke også reagere da.
    static HOOK_F24: AtomicU32 = AtomicU32::new(0);
    /// Hjerteslag fra krok-tråden (GetTickCount), oppdatert av en 250 ms-timer.
    static BEAT: AtomicU32 = AtomicU32::new(0);
    /// Gjeldende krok (HHOOK som tall), så vaktene kan ta den bort.
    static HOOK: AtomicIsize = AtomicIsize::new(0);
    /// Hvilken krok-tråd som er den gjeldende (gamle, hengte tråder skal ikke gjøre noe).
    static GEN: AtomicU32 = AtomicU32::new(0);

    fn tick() -> u32 {
        unsafe { windows::Win32::System::SystemInformation::GetTickCount() }
    }

    pub fn install() {
        // Vakten mot Windows sin Start får sin egen tråd, så tastaturkroken aldri venter på den.
        std::thread::spawn(|| unsafe {
            let ev: HWINEVENTHOOK = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_fg), 0, 0, WINEVENT_OUTOFCONTEXT);
            if ev.is_invalid() {
                crate::logfile::write("start: vakt mot Windows-Start kom ikke i gang");
            }
            // Reserve for administrator-vinduer (BDO): Windows skjuler tastetrykk i dem for
            // tastaturkroken vår, men en registrert hurtigtast (F24 = Win med «Block Windows
            // Start completely») kommer fram. Når kroken ser F24 svelger den den, så denne
            // utløses bare når kroken ble forbigått.
            use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, HOT_KEY_MODIFIERS};
            const MOD_NOREPEAT: u32 = 0x4000;
            let hk = RegisterHotKey(None, 0xA57, HOT_KEY_MODIFIERS(MOD_NOREPEAT), VK_F24 as u32).is_ok();
            if !hk {
                crate::logfile::write("start: fikk ikke registrert F24-hurtigtast (adminvinduer)");
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_HOTKEY && msg.wParam.0 == 0xA57 && super::win_key_enabled() {
                    // Hurtigtasten kommer også når kroken så tasten (0.15.62-loggen: kroken åpnet,
                    // hurtigtasten lukket igjen med en gang). Bruk den bare hvis kroken IKKE så F24.
                    std::thread::spawn(|| {
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        if tick().wrapping_sub(HOOK_F24.load(Ordering::Relaxed)) < 1500 {
                            return;
                        }
                        if let Some(app) = super::APP.get() {
                            log("start: Win i administrator-vindu (hurtigtast)".into());
                            win_alone(app.clone(), tick());
                        }
                    });
                }
                DispatchMessageW(&msg);
            }
        });
        spawn_kb();
        // Livvakt: står krok-tråden fast (ingen hjerteslag på 3 s), start en ny. Før dette
        // sluttet Win og Win+R å virke til Artex ble startet på nytt (0.15.57).
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if tick().wrapping_sub(BEAT.load(Ordering::Relaxed)) > 3000 {
                crate::logfile::write("start: tastaturkroken svarte ikke, starter den på nytt");
                let old = HOOK.swap(0, Ordering::Relaxed);
                if old != 0 {
                    unsafe {
                        let _ = UnhookWindowsHookEx(HHOOK(old as _));
                    }
                }
                WIN_DOWN.store(false, Ordering::Relaxed);
                spawn_kb();
            }
        });
    }

    fn spawn_kb() {
        let gen = GEN.fetch_add(1, Ordering::Relaxed) + 1;
        BEAT.store(tick(), Ordering::Relaxed);
        std::thread::spawn(move || unsafe {
            let first = set_hook();
            if let Some(h) = first {
                HOOK.store(h.0 as isize, Ordering::Relaxed);
            }
            crate::logfile::write(if first.is_some() {
                "start: Win-tasten fanges (Artex Start)"
            } else {
                "start: fikk ikke fanget Win-tasten"
            });
            // Sett kroken på nytt ofte: Windows fjerner den stille hvis den en gang var treg.
            let rehook = SetTimer(None, 0, 15_000, None);
            let _watchdog = SetTimer(None, 0, 250, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if GEN.load(Ordering::Relaxed) != gen {
                    break; // en nyere krok-tråd har tatt over
                }
                if msg.message == WM_TIMER {
                    BEAT.store(tick(), Ordering::Relaxed);
                    release_if_stale(tick());
                }
                if msg.message == WM_TIMER && msg.wParam.0 == rehook && !WIN_DOWN.load(Ordering::Relaxed) {
                    if let Some(new) = set_hook() {
                        let old = HOOK.swap(new.0 as isize, Ordering::Relaxed);
                        if old != 0 {
                            let _ = UnhookWindowsHookEx(HHOOK(old as _));
                        }
                    }
                }
                DispatchMessageW(&msg);
            }
        });
    }

    fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, ..Default::default() } },
        }
    }

    fn send(v: &[INPUT]) {
        unsafe { SendInput(v, std::mem::size_of::<INPUT>() as i32) };
    }

    /// Slipp Win hvis vi ikke har sett noe ekte tastetrykk på lenge mens den «holdes».
    fn release_if_stale(now: u32) {
        if !WIN_DOWN.load(Ordering::Relaxed) || now.wrapping_sub(LAST_KEY_TICK.load(Ordering::Relaxed)) < STALE_MS {
            return;
        }
        WIN_DOWN.store(false, Ordering::Relaxed);
        WIN_SENT.store(false, Ordering::Relaxed);
    }

    unsafe extern "system" fn proc_(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code < 0 {
            return CallNextHookEx(None, code, wp, lp);
        }
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if k.flags.0 & LLKHF_INJECTED.0 != 0 {
            return CallNextHookEx(None, code, wp, lp);
        }
        let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let up = matches!(wp.0 as u32, WM_KEYUP | WM_SYSKEYUP);
        // Med «Block Windows Start completely» kommer den fysiske Win-tasten som F24.
        let is_f24 = k.vkCode == VK_F24 as u32;
        if !super::win_key_enabled() {
            if is_f24 {
                // Artex Start er slått av: la F24 være en vanlig Win-tast.
                let f = if up { KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY } else { KEYEVENTF_EXTENDEDKEY };
                send(&[key(VK_LWIN.0, 0, f)]);
                return LRESULT(1);
            }
            return CallNextHookEx(None, code, wp, lp);
        }
        let is_win = k.vkCode == VK_LWIN.0 as u32 || k.vkCode == VK_RWIN.0 as u32 || is_f24;
        if is_f24 {
            HOOK_F24.store(k.time, Ordering::Relaxed);
        }
        // Gikk vi glipp av at Win ble sluppet? Da er dette et vanlig tastetrykk.
        release_if_stale(k.time);
        LAST_KEY_TICK.store(k.time, Ordering::Relaxed);
        if is_win && down {
            if !WIN_DOWN.swap(true, Ordering::Relaxed) {
                WIN_SENT.store(false, Ordering::Relaxed);
                if !SEEN.swap(true, Ordering::Relaxed) {
                    log("start: første Win-trykk sett av kroken".into());
                }
            }
            return LRESULT(1); // også autorepetisjon
        }
        if is_win && up {
            // Allerede sluppet av vakthunden: ikke åpne Artex Start av et gammelt slipp.
            if !WIN_DOWN.swap(false, Ordering::Relaxed) {
                return LRESULT(1);
            }
            if !WIN_SENT.swap(false, Ordering::Relaxed) {
                if let Some(app) = super::APP.get() {
                    LAST_WIN_MS.store(now_ms(), Ordering::Relaxed);
                    let (app, at) = (app.clone(), k.time);
                    // Egen tråd: spillsjekken og loggen er for trege for krok-kallet.
                    std::thread::spawn(move || win_alone(app, at));
                }
            }
            return LRESULT(1);
        }
        if down {
            GAME_TAP.store(0, Ordering::Relaxed); // en annen tast imellom: ikke et dobbelttrykk
        }
        if down && WIN_DOWN.load(Ordering::Relaxed) {
            // Win + tast. Vi sender ALDRI Win videre til Windows: et Win-ned uten matchende
            // Win-opp (f.eks. når fokus hoppet til Kjør-boksen eller et adminvindu) låste alle
            // taster som Win-snarveier til Ctrl+Alt+Del (0.15.53, Win+R → Enter). De snarveiene
            // Ruben bruker, gjør vi selv; andre taster går videre uten Win.
            let first = !WIN_SENT.swap(true, Ordering::Relaxed);
            if let Some(what) = win_combo(k.vkCode) {
                if first {
                    // Bare én gang per Win-trykk (holdt R gjentar seg og ville åpnet mange Kjør-bokser).
                    std::thread::spawn(move || run_combo(what));
                }
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }

    /// Win+tast-snarveier som Artex utfører selv (uten å sende Win til Windows).
    fn win_combo(vk: u32) -> Option<char> {
        match vk {
            0x52 => Some('R'), // Kjør
            0x4C => Some('L'), // Lås
            0x45 => Some('E'), // Filutforsker
            0x44 => Some('D'), // Vis skrivebordet
            _ => None,
        }
    }

    /// Så tett må to Win-trykk komme for å åpne Artex Start mens et spill har fokus.
    const DOUBLE_MS: u32 = 500;
    /// Forrige Win-trykk som ble holdt tilbake i et spill (GetTickCount, 0 = ingen).
    static GAME_TAP: AtomicU32 = AtomicU32::new(0);

    /// Win ble trykket alene. I et spill treffer man lett Win når man hamrer på tastene (ved
    /// siden av Ctrl og Alt), og da tok menyen fokus fra BDO. Der må Win derfor trykkes to
    /// ganger. En åpen meny lukkes alltid med ett trykk. Kalles aldri rett fra krok-kallet.
    fn win_alone(app: tauri::AppHandle, at: u32) {
        let open = super::OPEN.load(Ordering::Relaxed);
        if !open && crate::modules::focus::game_in_front() {
            let prev = GAME_TAP.swap(at.max(1), Ordering::Relaxed);
            if prev == 0 || at.wrapping_sub(prev) > DOUBLE_MS {
                crate::logfile::write("start: ett Win-trykk i et spill, åpner ikke (trykk to ganger)");
                return;
            }
        }
        GAME_TAP.store(0, Ordering::Relaxed);
        crate::logfile::write("start: Win alene → Artex Start");
        super::toggle_async(app);
    }

    fn run_combo(what: char) {
        use std::os::windows::process::CommandExt;
        let explorer = |arg: &str| {
            let _ = std::process::Command::new("explorer.exe").arg(arg).creation_flags(0x0800_0000).spawn();
        };
        crate::logfile::write(&format!("start: Win+{what}"));
        match what {
            'R' => explorer("shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}"),
            'L' => unsafe {
                let _ = windows::Win32::System::Shutdown::LockWorkStation();
            },
            'E' => explorer(","),
            'D' => explorer("shell:::{3080F90D-D7AD-11D9-BD98-0000947B0257}"),
            _ => {}
        }
    }

    fn exe_of(hwnd: HWND) -> String {
        use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION};
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
            let mut buf = [0u16; 260];
            let mut n = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
            let _ = windows::Win32::Foundation::CloseHandle(h);
            if ok { String::from_utf16_lossy(&buf[..n as usize]).to_lowercase() } else { String::new() }
        }
    }

    /// Windows-søket åpnes med vilje (Win+S fra Artex): ikke la vakten lukke det.
    pub fn forget_win() {
        LAST_WIN_MS.store(0, Ordering::Relaxed);
    }

    fn class_and_title(hwnd: HWND) -> (String, String) {
        use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowTextW};
        let (mut c, mut t) = ([0u16; 128], [0u16; 128]);
        unsafe {
            let cn = GetClassNameW(hwnd, &mut c) as usize;
            let tn = GetWindowTextW(hwnd, &mut t) as usize;
            (String::from_utf16_lossy(&c[..cn]), String::from_utf16_lossy(&t[..tn]))
        }
    }

    /// Vakt: hvilket vindu som tar fokus rett etter et Win-trykk. Windows sin Start bor i
    /// ulike prosesser på ulike Windows-versjoner (StartMenuExperienceHost, ShellHost, SearchHost),
    /// så alt som tar fokus innen 3 s etter et Win-trykk alene logges, og kjente Start-vinduer lukkes.
    unsafe extern "system" fn on_fg(_h: HWINEVENTHOOK, _ev: u32, hwnd: HWND, _o: i32, _c: i32, _t: u32, _ms: u32) {
        // Med Win-tasten gjort om til F24 kan Windows ikke åpne sin Start: ikke gjør noe.
        if !super::win_key_enabled() || super::REMAP_ON.load(Ordering::Relaxed) {
            return;
        }
        let since = now_ms().saturating_sub(LAST_WIN_MS.load(Ordering::Relaxed));
        let exe = exe_of(hwnd);
        let name = exe.rsplit('\\').next().unwrap_or("").to_string();
        let near = since < 3000;
        let (class, title) = class_and_title(hwnd);
        if near {
            log(format!("start: fokus {since} ms etter Win: {name} | {class} | {title}"));
        }
        // På Rubens Windows 11 (26H2) er Start et «Search»-vindu i SearchHost.exe (loggen
        // 0.15.48: «searchhost.exe | Windows.UI.Core.CoreWindow | Search» rett etter Win).
        // Bare rett etter et Win-trykk ALENE, så Win+S og «Search Windows» i Artex Start
        // (som nullstiller LAST_WIN_MS) får være i fred.
        let start_host = name == "startmenuexperiencehost.exe"
            || (near && (name == "shellhost.exe" || name == "searchhost.exe"))
            || (near && class == "Windows.UI.Core.CoreWindow" && (title == "Start" || title == "Search" || title.is_empty()));
        if !start_host {
            return;
        }
        std::thread::spawn(|| {
            crate::logfile::write("start: Windows sin Start åpnet seg, lukker den og viser Artex Start");
            const VK_ESCAPE: u16 = 0x1B;
            send(&[key(VK_ESCAPE, 0, KEYBD_EVENT_FLAGS(0)), key(VK_ESCAPE, 0, KEYEVENTF_KEYUP)]);
            // Windows gir fokuset tilbake til forrige vindu (f.eks. spillet) litt etter Esc,
            // og da ville Artex Start lukket seg igjen: vis den, og en gang til om den mistet fokus.
            for wait in [180u64, 400] {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                if let Some(app) = super::APP.get() {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let focused = a.get_webview_window(super::LABEL).and_then(|w| w.is_focused().ok()).unwrap_or(false);
                        if !focused {
                            super::show(&a);
                        }
                    });
                }
            }
        });
    }
}
