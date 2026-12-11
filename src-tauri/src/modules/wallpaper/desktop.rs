//! Windows-delen av bakgrunnen:
//!   * legger bakgrunnsvinduet BAK skrivebordsikonene (samme teknikk som Lively),
//!   * finner skjermene,
//!   * ser om et spill/program er i fullskjerm eller maksimert (for å pause),
//!   * ser om PC-en går på batteri.
//!
//! Vi leser bare vindusposisjoner og titler, akkurat som oppgavelinja gjør.
//! Ingenting legges inn i spill og ingen minne leses.

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Monitor {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
    pub name: String,
}

/// Skjermene, men en endring godtas først når den har holdt seg i 20 sekunder.
/// En TV som går i dvale forsvinner og kommer tilbake; vi skal ikke flytte
/// vinduer fram og tilbake (det vekker TV-en igjen og gir en løkke).
pub fn stable_monitors() -> Vec<Monitor> {
    use std::time::{Duration, Instant};
    static ST: std::sync::Mutex<Option<(Vec<Monitor>, Option<(Vec<Monitor>, Instant)>)>> =
        std::sync::Mutex::new(None);
    let raw = monitors();
    let mut g = ST.lock().unwrap();
    let (stable, pending) = g.get_or_insert_with(|| (raw.clone(), None));
    if raw == *stable || stable.is_empty() {
        *stable = raw;
        *pending = None;
    } else if raw.is_empty() {
        // Ingen skjermer akkurat nå: behold det vi hadde.
    } else {
        match pending {
            Some((p, t)) if *p == raw => {
                if t.elapsed() >= Duration::from_secs(20) {
                    crate::logfile::write("skjermer: nytt oppsett tatt i bruk");
                    *stable = raw;
                    *pending = None;
                }
            }
            _ => *pending = Some((raw, Instant::now())),
        }
    }
    stable.clone()
}

/// Er skjermoppsettet midt i en endring (f.eks. TV som går i dvale)?
pub fn monitors_settling() -> bool {
    stable_monitors() != monitors()
}

#[cfg(windows)]
pub use imp::*;

#[cfg(not(windows))]
pub use stub::*;

#[cfg(not(windows))]
mod stub {
    use super::Monitor;
    pub fn monitors() -> Vec<Monitor> {
        vec![Monitor { x: 0, y: 0, width: 1920, height: 1080, primary: true, name: "Skjerm".into() }]
    }
    pub fn attach(_hwnd: isize, _m: &Monitor) -> Result<isize, String> {
        Err("Only supported on Windows".into())
    }
    pub fn is_attached(_hwnd: isize, _parent: isize) -> bool {
        true
    }
    pub fn busy_monitors(_mode: &str, mons: &[Monitor]) -> Vec<Option<String>> {
        vec![None; mons.len()]
    }
    pub fn on_battery() -> bool {
        false
    }
    pub fn refresh_desktop() {}
}

#[cfg(windows)]
mod imp {
    use super::Monitor;
    use windows::core::{w, BOOL, PCWSTR};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, RedrawWindow, ScreenToClient,
        HDC, HMONITOR, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONULL, RDW_ALLCHILDREN,
        RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW,
    };
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::*;

    const MONITORINFOF_PRIMARY: u32 = 1;

    fn h(v: isize) -> HWND {
        HWND(v as _)
    }

    // ---------- Skjermer ----------

    pub fn monitors() -> Vec<Monitor> {
        unsafe extern "system" fn cb(hm: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
            let list = &mut *(data.0 as *mut Vec<Monitor>);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(hm, &mut info as *mut _ as *mut MONITORINFO).as_bool() {
                let r = info.monitorInfo.rcMonitor;
                let len = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
                list.push(Monitor {
                    x: r.left,
                    y: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                    primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                    name: String::from_utf16_lossy(&info.szDevice[..len]),
                });
            }
            BOOL(1)
        }
        let mut list: Vec<Monitor> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut list as *mut _ as isize));
        }
        // Hovedskjermen først, så fra venstre mot høyre.
        list.sort_by_key(|m| (!m.primary, m.x, m.y));
        if list.is_empty() {
            list.push(Monitor { x: 0, y: 0, width: 1920, height: 1080, primary: true, name: "Skjerm".into() });
        }
        list
    }

    // ---------- Legg vinduet bak ikonene ----------

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let n = unsafe { GetClassNameW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn find_child(parent: Option<HWND>, after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
        unsafe { FindWindowExW(parent, after, class, PCWSTR::null()) }
            .ok()
            .filter(|w| !w.is_invalid())
    }

    /// Finner (vinduet som eier ikonene, SHELLDLL_DefView).
    fn find_defview(progman: HWND) -> Option<(HWND, HWND)> {
        if let Some(dv) = find_child(Some(progman), None, w!("SHELLDLL_DefView")) {
            return Some((progman, dv));
        }
        // Eldre oppsett: ikonene ligger i et WorkerW-vindu på toppnivå.
        let mut after: Option<HWND> = None;
        for _ in 0..64 {
            let ww = find_child(None, after, w!("WorkerW"))?;
            if let Some(dv) = find_child(Some(ww), None, w!("SHELLDLL_DefView")) {
                return Some((ww, dv));
            }
            after = Some(ww);
        }
        None
    }

    /// Legger vinduet bak skrivebordsikonene og over Windows sin vanlige bakgrunn,
    /// dekker skjermen `m`. Returnerer foreldrevinduet (brukes til å sjekke at det
    /// fortsatt henger på plass, f.eks. etter at Utforsker har startet på nytt).
    pub fn attach(hwnd_raw: isize, m: &Monitor) -> Result<isize, String> {
        unsafe {
            let hwnd = h(hwnd_raw);
            let progman = FindWindowW(w!("Progman"), PCWSTR::null())
                .map_err(|_| "Couldn't find the desktop (Progman). Is Explorer running?".to_string())?;

            // Ber Utforsker lage et eget lag for bakgrunnen (udokumentert melding 0x052C,
            // den samme som Windows selv bruker ved bytte av bakgrunn).
            let mut res = 0usize;
            let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, Some(&mut res));
            let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0), LPARAM(0), SMTO_NORMAL, 1000, Some(&mut res));

            let (host, defview) = find_defview(progman)
                .ok_or_else(|| "Couldn't find the desktop icons (SHELLDLL_DefView).".to_string())?;

            // Windows 11 24H2 og nyere: ikonene ligger rett i Progman.
            // Da må vinduet være et "layered" barn av Progman, rett under ikonene.
            // Eldre: vinduet legges i WorkerW-vinduet som ligger bak ikonene.
            let (parent, insert_after, layered) = if host == progman {
                (progman, Some(defview), true)
            } else {
                match find_child(None, Some(host), w!("WorkerW")) {
                    Some(ww) => (ww, Some(HWND_TOP), false),
                    None => (progman, Some(defview), true),
                }
            };

            // Gjør om til et barnevindu uten ramme.
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            let style = (style
                & !(WS_POPUP.0 | WS_CAPTION.0 | WS_THICKFRAME.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0 | WS_SYSMENU.0))
                | WS_CHILD.0
                | WS_CLIPCHILDREN.0;
            SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
            let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            ex &= !WS_EX_APPWINDOW.0;
            ex |= WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;
            if layered {
                ex |= WS_EX_LAYERED.0;
            }
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
            if layered {
                // Må settes FØR SetParent, ellers tegnes ingenting på 24H2.
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            }

            SetParent(hwnd, Some(parent)).map_err(|e| format!("SetParent feilet: {e}"))?;
            place(hwnd, parent, insert_after, m);
            Ok(parent.0 as isize)
        }
    }

    unsafe fn place(hwnd: HWND, parent: HWND, insert_after: Option<HWND>, m: &Monitor) {
        // Barnevinduer plasseres i forhold til foreldrevinduet, ikke skjermen.
        let mut pt = POINT { x: m.x, y: m.y };
        let _ = ScreenToClient(parent, &mut pt);
        let _ = SetWindowPos(
            hwnd,
            insert_after,
            pt.x,
            pt.y,
            m.width,
            m.height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    /// Henger vinduet fortsatt bak ikonene, synlig og rett under dem?
    /// (Bytter du bakgrunnstype i Windows, f.eks. til ensfarget, lager/flytter Utforsker
    /// sine egne lag, og vårt vindu kan havne bak dem eller bli skjult.)
    pub fn is_attached(hwnd: isize, parent: isize) -> bool {
        unsafe {
            let (me, par) = (h(hwnd), h(parent));
            if !IsWindow(Some(par)).as_bool() || GetParent(me).map(|p| p != par).unwrap_or(true) {
                return false;
            }
            if !IsWindowVisible(me).as_bool() || !IsWindowVisible(par).as_bool() {
                return false;
            }
            if class_name(par) == "Progman" {
                // 24H2: skal ligge rett under ikonene i Progman.
                match find_child(Some(par), None, w!("SHELLDLL_DefView")) {
                    Some(dv) => {
                        // Flere skjermer: våre andre bakgrunnsvinduer kan ligge imellom.
                        let mine = GetCurrentProcessId();
                        let mut cur = GetWindow(dv, GW_HWNDNEXT).ok();
                        loop {
                            match cur {
                                Some(w) if w == me => break,
                                Some(w) => {
                                    let mut pid = 0u32;
                                    GetWindowThreadProcessId(w, Some(&mut pid));
                                    if pid != mine {
                                        return false;
                                    }
                                    cur = GetWindow(w, GW_HWNDNEXT).ok();
                                }
                                None => return false,
                            }
                        }
                    }
                    None => return false,
                }
            } else {
                // Eldre: foreldre-WorkerW skal ligge rett bak vinduet med ikonene.
                let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null()) else { return false };
                match find_defview(progman) {
                    Some((host, _)) if host != par => {
                        if find_child(None, Some(host), w!("WorkerW")) != Some(par) {
                            return false;
                        }
                    }
                    _ => return false,
                }
            }
            !desktop_changed()
        }
    }

    static LAST_SIG: std::sync::Mutex<Option<(String, u32)>> = std::sync::Mutex::new(None);

    /// Har du byttet Windows-bakgrunn (bilde ↔ ensfarget ↔ lysbildefremvisning)?
    fn desktop_changed() -> bool {
        unsafe {
            let mut buf = [0u16; 520];
            let _ = SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                buf.len() as u32,
                Some(buf.as_mut_ptr() as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
            let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
            let sig = (
                String::from_utf16_lossy(&buf[..n]),
                windows::Win32::Graphics::Gdi::GetSysColor(windows::Win32::Graphics::Gdi::COLOR_BACKGROUND),
            );
            let mut g = LAST_SIG.lock().unwrap();
            let changed = g.as_ref().is_some_and(|old| *old != sig);
            *g = Some(sig);
            changed
        }
    }

    /// Tegner Windows sin vanlige bakgrunn på nytt (når vi slutter å vise vår).
    pub fn refresh_desktop() {
        unsafe {
            let mut buf = [0u16; 520];
            let ok = SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                buf.len() as u32,
                Some(buf.as_mut_ptr() as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_ok();
            if ok && buf[0] != 0 {
                let _ = SystemParametersInfoW(
                    SPI_SETDESKWALLPAPER,
                    0,
                    Some(buf.as_mut_ptr() as *mut _),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                );
            }
            if let Ok(progman) = FindWindowW(w!("Progman"), PCWSTR::null()) {
                let _ = RedrawWindow(
                    Some(progman),
                    None,
                    None,
                    RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
                );
            }
        }
    }

    // ---------- Fullskjerm / maksimert ----------

    const SHELL_CLASSES: &[&str] = &[
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "Windows.UI.Core.CoreWindow",
        "XamlExplorerHostIslandWindow",
        "TopLevelWindowForOverflowXamlIsland",
        "NotifyIconOverflowWindow",
    ];

    struct Scan {
        mode: String,
        own_pid: u32,
        fg: HWND,
        mons: Vec<Monitor>,
        out: Vec<Option<(u8, String)>>,
    }

    fn title(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        let t = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let t = t.trim();
        if t.is_empty() {
            "A program".into()
        } else if t.chars().count() > 40 {
            format!("{}…", t.chars().take(40).collect::<String>())
        } else {
            t.to_string()
        }
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, data: LPARAM) -> BOOL {
        let s = &mut *(data.0 as *mut Scan);
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == s.own_pid {
            return BOOL(1);
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        // Overlegg (Discord, NVIDIA, Steam osv.) er gjennomsiktige/verktøyvinduer: ignorer.
        if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0) != 0 {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        if cloaked != 0 {
            return BOOL(1);
        }
        let cls = super::imp::class_name(hwnd);
        if SHELL_CLASSES.contains(&cls.as_str()) {
            return BOOL(1);
        }
        let hm = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        if hm.is_invalid() {
            return BOOL(1);
        }
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(hm, &mut mi).as_bool() {
            return BOOL(1);
        }
        let mr = mi.rcMonitor;
        let Some(idx) = s.mons.iter().position(|m| m.x == mr.left && m.y == mr.top) else {
            return BOOL(1);
        };
        let mut wr = RECT::default();
        if GetWindowRect(hwnd, &mut wr).is_err() {
            return BOOL(1);
        }
        let fullscreen =
            wr.left <= mr.left && wr.top <= mr.top && wr.right >= mr.right && wr.bottom >= mr.bottom;
        let zoomed = IsZoomed(hwnd).as_bool();
        let focused = hwnd == s.fg;

        // prioritet: 3 = fullskjerm, 2 = maksimert, 1 = i fokus
        let hit = match s.mode.as_str() {
            "fullscreen" if fullscreen => Some((3, "is fullscreen")),
            "maximized" | "focused" if fullscreen => Some((3, "is fullscreen")),
            "maximized" | "focused" if zoomed => Some((2, "is maximized")),
            "focused" if focused => Some((1, "is focused")),
            _ => None,
        };
        if let Some((prio, what)) = hit {
            let better = s.out[idx].as_ref().map(|(p, _)| prio > *p).unwrap_or(true);
            if better {
                s.out[idx] = Some((prio, format!("«{}» {what}", title(hwnd))));
            }
        }
        BOOL(1)
    }

    /// For hver skjerm: `Some(grunn)` hvis noe dekker den (og bakgrunnen bør pause).
    pub fn busy_monitors(mode: &str, mons: &[Monitor]) -> Vec<Option<String>> {
        if mode == "never" {
            return vec![None; mons.len()];
        }
        let mut s = Scan {
            mode: mode.to_string(),
            own_pid: unsafe { GetCurrentProcessId() },
            fg: unsafe { GetForegroundWindow() },
            mons: mons.to_vec(),
            out: vec![None; mons.len()],
        };
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM(&mut s as *mut _ as isize));
        }
        s.out.into_iter().map(|o| o.map(|(_, r)| r)).collect()
    }

    // ---------- Strøm ----------

    pub fn on_battery() -> bool {
        let mut st = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut st) }.is_err() {
            return false;
        }
        // ACLineStatus: 0 = batteri, 1 = strøm, 255 = ukjent (stasjonær PC).
        // SystemStatusFlag 1 = Strømsparing er på.
        st.ACLineStatus == 0 || st.SystemStatusFlag == 1
    }
}
