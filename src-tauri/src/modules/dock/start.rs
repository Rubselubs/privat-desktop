//! Artex Start: egen Start-meny i Artex-stil som erstatter Windows sin.
//!
//! - Start-knappen i dokken åpner den (Shift+klikk = Windows sin vanlige Start).
//! - Win-tasten åpner den også (kan slås av i dokk-⚙). Win+E, Win+S osv. virker som før:
//!   bare et rent trykk på Win alene blir fanget opp.
//! - Vinduet lages én gang og gjemmes (ikke ødelegges), så det åpner raskt.

use crate::settings::SettingsState;
use serde::Serialize;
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
static PICKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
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
    APP.get().map(|a| a.state::<SettingsState>().get().dock.start_win_key).unwrap_or(false)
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
    let w2 = w.clone();
    w.on_window_event(move |e| match e {
        WindowEvent::Focused(false) => {
            if !PICKING.load(std::sync::atomic::Ordering::Relaxed) {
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
    if w.is_visible().unwrap_or(false) {
        *HIDDEN_AT.lock().unwrap() = Some(std::time::Instant::now());
        let _ = w.hide();
        let _ = w.emit("start-closed", ());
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
    if w.is_visible().unwrap_or(false) {
        hide_win(&w);
        return;
    }
    // Klikket på Start-knappen tok fokus fra menyen og gjemte den akkurat nå: bli lukket.
    if HIDDEN_AT.lock().unwrap().map(|t| t.elapsed().as_millis() < 300).unwrap_or(false) {
        return;
    }
    place(app, &w);
    let _ = w.show();
    let _ = w.set_focus();
    let _ = w.emit("start-open", ());
}

/// Vis menyen (uansett om den nettopp ble gjemt).
fn show(app: &AppHandle) {
    let Ok(w) = ensure(app) else { return };
    let was = w.is_visible().unwrap_or(false);
    place(app, &w);
    let _ = w.show();
    let _ = w.set_focus();
    if !was {
        let _ = w.emit("start-open", ());
    }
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
    PICKING.store(true, std::sync::atomic::Ordering::Relaxed);
    let picked = app
        .dialog()
        .file()
        .set_title("Choose an app for Artex Start")
        .add_filter("Apps and shortcuts", &["lnk", "exe", "url", "appref-ms"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok());
    PICKING.store(false, std::sync::atomic::Ordering::Relaxed);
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

/// Dokk-⚙: skal Win-tasten åpne Artex Start?
#[tauri::command]
pub async fn start_win_key_get(app: AppHandle) -> bool {
    app.state::<SettingsState>().get().dock.start_win_key
}

#[tauri::command]
pub async fn start_win_key_set(app: AppHandle, on: bool) {
    app.state::<SettingsState>().update(|s| s.dock.start_win_key = on);
}

/// «Search Windows»: åpner Windows-søket (Win+S) og skriver inn teksten.
#[tauri::command]
pub async fn start_windows_search(app: AppHandle, text: String) {
    if let Some(w) = app.get_webview_window(LABEL) {
        hide_win(&w);
    }
    let _ = tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_millis(120));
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

// ---------- Win-tasten ----------
// En lavnivå tastaturkrok på egen tråd. Den slipper alt gjennom, unntatt når Win trykkes
// og slippes ALENE: da sendes en «maske-tast» (0xE8, ubrukt) før Win slippes, så Windows
// ikke åpner sin Start, og vi åpner vår i stedet. Kombinasjoner (Win+E, Win+Shift+S …)
// går urørt til Windows. Våre egne tastetrykk (SendInput) ignoreres.
#[cfg(windows)]
mod hook {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN, VK_RWIN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, SetWindowsHookExW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL,
        WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    static WIN_DOWN: AtomicBool = AtomicBool::new(false);
    static COMBO: AtomicBool = AtomicBool::new(false);
    const MASK: u16 = 0xE8;

    pub fn install() {
        std::thread::spawn(|| unsafe {
            // Ikke alle Windows-versjoner godtar en tom modul for en global krok.
            let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).ok();
            let h: HHOOK = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc_), module.map(|m| m.into()), 0) {
                Ok(h) => {
                    crate::logfile::write("start: Win-tasten fanges (Artex Start)");
                    h
                }
                Err(e) => {
                    crate::logfile::write(&format!("start: fikk ikke fanget Win-tasten: {e}"));
                    return;
                }
            };
            let _ = h;
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        });
    }

    fn key(vk: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                    ..Default::default()
                },
            },
        }
    }

    /// Reserve: åpnet Windows sin egen Start seg likevel (f.eks. fordi den reagerte før
    /// maske-tasten), lukk den med Esc og gi fokus tilbake til Artex Start.
    fn close_windows_start() {
        use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION};
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(60));
            let exe = unsafe {
                let mut pid = 0u32;
                GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
                let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
                let mut buf = [0u16; 260];
                let mut n = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
                let _ = windows::Win32::Foundation::CloseHandle(h);
                if !ok { continue }
                String::from_utf16_lossy(&buf[..n as usize]).to_lowercase()
            };
            if exe.ends_with("startmenuexperiencehost.exe") || exe.ends_with("searchhost.exe") {
                crate::logfile::write("start: Windows sin Start åpnet likevel, lukker den");
                const VK_ESCAPE: u16 = 0x1B;
                let v = [key(VK_ESCAPE, false), key(VK_ESCAPE, true)];
                unsafe { SendInput(&v, std::mem::size_of::<INPUT>() as i32) };
                std::thread::sleep(std::time::Duration::from_millis(120));
                if let Some(app) = super::APP.get() {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || super::show(&a));
                }
                return;
            }
        }
    }

    unsafe extern "system" fn proc_(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code >= 0 {
            let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
            let injected = k.flags.0 & LLKHF_INJECTED.0 != 0;
            let is_win = k.vkCode == VK_LWIN.0 as u32 || k.vkCode == VK_RWIN.0 as u32;
            let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let up = matches!(wp.0 as u32, WM_KEYUP | WM_SYSKEYUP);
            if !injected {
                if is_win && down {
                    if !WIN_DOWN.swap(true, Ordering::Relaxed) {
                        COMBO.store(false, Ordering::Relaxed);
                    }
                } else if !is_win && down && WIN_DOWN.load(Ordering::Relaxed) {
                    COMBO.store(true, Ordering::Relaxed);
                } else if is_win && up {
                    WIN_DOWN.store(false, Ordering::Relaxed);
                    if !COMBO.load(Ordering::Relaxed) && super::win_key_enabled() {
                        // Slukk Win-slippet, send maske-tast + Win opp selv: Windows ser
                        // «Win + annen tast» og lar sin Start være.
                        let v = [key(MASK, false), key(MASK, true), key(k.vkCode as u16, true)];
                        SendInput(&v, std::mem::size_of::<INPUT>() as i32);
                        if let Some(app) = super::APP.get() {
                            super::toggle_async(app.clone());
                        }
                        std::thread::spawn(close_windows_start);
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}
