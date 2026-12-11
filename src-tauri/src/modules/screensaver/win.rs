//! Windows-delen av skjermspareren: inaktivitet, «skal den vente?», skjermtid
//! og plassering av vinduene.

use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::XboxController::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const SUB_VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const VIDEOIDLE: GUID = GUID::from_u128(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e);

fn h(v: isize) -> HWND {
    HWND(v as *mut _)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// (nå, siste mus/tastatur) i ms fra GetTickCount.
pub fn last_input() -> (u32, u32) {
    let mut lii = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        let now = GetTickCount();
        if !GetLastInputInfo(&mut lii).as_bool() {
            return (now, now);
        }
        (now, lii.dwTime)
    }
}

/// Pakkenummeret til hver håndkontroll (endres ved hver bevegelse/knapp).
pub fn pad_packets() -> Option<[u32; 4]> {
    static NEXT_SCAN: Mutex<Option<Instant>> = Mutex::new(None);
    let mut out = [0u32; 4];
    // Uten tilkoblede kontrollere er XInputGetState treg; sjekk da bare hvert 3. sekund.
    {
        let g = NEXT_SCAN.lock().unwrap();
        if let Some(t) = *g {
            if Instant::now() < t {
                return None;
            }
        }
    }
    let mut any = false;
    for (i, slot) in out.iter_mut().enumerate() {
        let mut st = XINPUT_STATE::default();
        if unsafe { XInputGetState(i as u32, &mut st) } == 0 {
            *slot = st.dwPacketNumber;
            any = true;
        }
    }
    *NEXT_SCAN.lock().unwrap() = if any { None } else { Some(Instant::now() + Duration::from_secs(3)) };
    Some(out)
}

// ---------- Skal den vente? ----------

fn locked() -> bool {
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) {
            Ok(d) => {
                let ok = SwitchDesktop(d).is_ok();
                let _ = CloseDesktop(d);
                !ok
            }
            Err(_) => true,
        }
    }
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    let t = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    if t.trim().is_empty() { "et program".into() } else { t.trim().to_string() }
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Vinduet i fokus dekker hele skjermen sin (spill i fullskjerm/borderless, video i F11).
/// Maksimerte vinduer teller ikke.
fn foreground_fullscreen() -> Option<String> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || !IsWindowVisible(fg).as_bool() || IsZoomed(fg).as_bool() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let cls = class_name(fg);
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&cls.as_str()) {
            return None;
        }
        let hm = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
        if hm.is_invalid() {
            return None;
        }
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(hm, &mut mi).as_bool() {
            return None;
        }
        let mut wr = RECT::default();
        GetWindowRect(fg, &mut wr).ok()?;
        let mr = mi.rcMonitor;
        if wr.left <= mr.left && wr.top <= mr.top && wr.right >= mr.right && wr.bottom >= mr.bottom {
            Some(format!("«{}» er i fullskjerm", window_title(fg)))
        } else {
            None
        }
    }
}

pub fn blocked() -> Option<String> {
    if locked() {
        return Some("PC-en er låst".into());
    }
    if let Ok(q) = unsafe { SHQueryUserNotificationState() } {
        if q == QUNS_RUNNING_D3D_FULL_SCREEN {
            return Some("et spill kjører i fullskjerm".into());
        }
        if q == QUNS_PRESENTATION_MODE {
            return Some("presentasjonsmodus".into());
        }
        if q == QUNS_BUSY {
            return Some("et program er i fullskjerm".into());
        }
    }
    if let Some(r) = foreground_fullscreen() {
        return Some(r);
    }
    // Noe ber Windows holde skjermen på (video i nettleseren, spill, film …).
    let mut es: u32 = 0;
    let st = unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            None,
            0,
            Some(&mut es as *mut u32 as *mut _),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if st.is_ok() && es & ES_DISPLAY_REQUIRED.0 != 0 {
        return Some("noe holder skjermen på (f.eks. en video som spilles)".into());
    }
    None
}

// ---------- Windows sin skjermtid («Slå av skjermen etter») ----------

fn active_scheme() -> Option<GUID> {
    unsafe {
        let mut p: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p) != ERROR_SUCCESS || p.is_null() {
            return None;
        }
        let g = *p;
        let _ = LocalFree(Some(HLOCAL(p as *mut _)));
        Some(g)
    }
}

/// Sekunder før skjermen slås av på strøm (0 = aldri).
pub fn display_off_seconds_raw() -> Option<u32> {
    let scheme = active_scheme()?;
    let mut v = 0u32;
    let r = unsafe { PowerReadACValueIndex(None, Some(&scheme), Some(&SUB_VIDEO), Some(&VIDEOIDLE), &mut v) };
    (r == ERROR_SUCCESS).then_some(v)
}

/// Minutter (rundet opp) før skjermen slås av, 0 = aldri.
pub fn display_off_min() -> Option<u32> {
    display_off_seconds_raw().map(|s| if s == 0 { 0 } else { s.div_ceil(60) })
}

pub fn set_display_off_min(min: u32) -> Result<(), String> {
    let scheme = active_scheme().ok_or("couldn't find the power plan")?;
    let secs = min * 60;
    unsafe {
        let r = PowerWriteACValueIndex(None, &scheme, Some(&SUB_VIDEO), Some(&VIDEOIDLE), secs);
        let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_VIDEO), Some(&VIDEOIDLE), secs);
        if r != ERROR_SUCCESS {
            return powercfg(min);
        }
        let _ = PowerSetActiveScheme(None, Some(&scheme));
    }
    Ok(())
}

/// Reserve: powercfg (fungerer uten administrator).
fn powercfg(min: u32) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let ok = std::process::Command::new("powercfg")
        .args(["/change", "monitor-timeout-ac", &min.to_string()])
        .creation_flags(0x0800_0000)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::process::Command::new("powercfg")
        .args(["/change", "monitor-timeout-dc", &min.to_string()])
        .creation_flags(0x0800_0000)
        .status();
    if ok { Ok(()) } else { Err("Windows wouldn't change the display timeout".into()) }
}

// ---------- Windows sin egen skjermsparer ----------

fn windows_saver_file() -> String {
    unsafe {
        let mut buf = [0u16; 260];
        let mut len = (buf.len() * 2) as u32;
        let key = wide("Control Panel\\Desktop");
        let name = wide("SCRNSAVE.EXE");
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut len),
        );
        if r != ERROR_SUCCESS {
            return String::new();
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        String::from_utf16_lossy(&buf[..n])
    }
}

/// Jarvis-skjermspareren (.scr fra ny-windows/jarvis-skjermsparer) er reserven
/// når appen er lukket. Den holder seg usynlig mens appen kjører, så den får stå på.
pub fn windows_saver_is_jarvis() -> bool {
    windows_saver_file().to_lowercase().contains("jarvis")
}

pub fn windows_saver_active() -> bool {
    let mut on = windows::core::BOOL(0);
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETSCREENSAVEACTIVE, 0, Some(&mut on as *mut windows::core::BOOL as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    ok.is_ok() && on.as_bool() && !windows_saver_file().trim().is_empty()
}

pub fn set_windows_saver(on: bool) {
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETSCREENSAVEACTIVE,
            on as u32,
            None,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        );
    }
}

// ---------- Vinduene ----------

/// Legg vinduet over hele skjermen, øverst. Hovedskjermen får fokus, så
/// tastetrykket som vekker PC-en ikke havner i et annet program.
pub fn cover(hwnd: isize, x: i32, y: i32, w: i32, hgt: i32, focus: bool) {
    unsafe {
        let hw = h(hwnd);
        let _ = SetWindowPos(hw, Some(HWND_TOPMOST), x, y, w, hgt, SWP_SHOWWINDOW | SWP_NOACTIVATE);
        if focus {
            force_foreground(hw);
        }
    }
}

unsafe fn force_foreground(hw: HWND) {
    if SetForegroundWindow(hw).as_bool() {
        return;
    }
    // Windows lar ikke bakgrunnsprogrammer ta fokus; lån tråden til vinduet i fokus.
    let fg = GetForegroundWindow();
    let fg_thread = GetWindowThreadProcessId(fg, None);
    let me = GetCurrentThreadId();
    let our_thread = GetWindowThreadProcessId(hw, None);
    if fg_thread != 0 && fg_thread != our_thread {
        let _ = AttachThreadInput(me, fg_thread, true);
        let _ = AttachThreadInput(our_thread, fg_thread, true);
        let _ = BringWindowToTop(hw);
        let _ = SetForegroundWindow(hw);
        let _ = AttachThreadInput(our_thread, fg_thread, false);
        let _ = AttachThreadInput(me, fg_thread, false);
    }
}

fn windows(app: &AppHandle, prefix: &str) -> Vec<HWND> {
    app.webview_windows()
        .into_iter()
        .filter(|(l, _)| l.starts_with(prefix))
        .filter_map(|(_, w)| w.hwnd().ok().map(|x| h(x.0 as isize)))
        .collect()
}

/// Andre «alltid øverst»-vinduer (dokken, paneler) skal ikke legge seg over.
pub fn keep_on_top(app: &AppHandle, prefix: &str) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut g = LAST.lock().unwrap();
        if g.is_some_and(|t| t.elapsed() < Duration::from_millis(1000)) {
            return;
        }
        *g = Some(Instant::now());
    }
    for hw in windows(app, prefix) {
        unsafe {
            let _ = SetWindowPos(hw, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

pub fn monitor_off(app: &AppHandle, prefix: &str) {
    if let Some(hw) = windows(app, prefix).into_iter().next() {
        unsafe {
            let _ = PostMessageW(Some(hw), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2));
        }
    }
}
