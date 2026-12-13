//! YouTube Music som nettleser-app (Brave/Chrome/Edge).
//!
//! Windows-medier (SMTC) fra nettleseren kan bare spill/pause/neste/forrige.
//! Tilfeldig rekkefølge og gjenta trykkes derfor via UI Automation (samme som
//! skjermlesere) på knappene i YouTube Music-vinduet, uten å hente det fram.
//! Spillelister åpnes ved å starte appen på nytt med lenken til spillelista.

#[cfg(windows)]
mod imp {
    use std::time::{Duration, Instant};
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    fn text(hwnd: HWND, class: bool) -> String {
        let mut buf = [0u16; 512];
        let n = unsafe {
            if class {
                GetClassNameW(hwnd, &mut buf)
            } else {
                GetWindowTextW(hwnd, &mut buf)
            }
        };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    /// YouTube Music-vinduer: (vindu, er egen app). Appen først.
    fn windows() -> Vec<(HWND, bool)> {
        unsafe extern "system" fn cb(hwnd: HWND, data: LPARAM) -> BOOL {
            let out = &mut *(data.0 as *mut Vec<(HWND, bool)>);
            if IsWindowVisible(hwnd).as_bool() && text(hwnd, true) == "Chrome_WidgetWin_1" {
                let t = text(hwnd, false);
                if t.contains("YouTube Music") {
                    let tab = ["- Brave", "- Google Chrome", "Edge"].iter().any(|b| t.trim_end().ends_with(b));
                    out.push((hwnd, !tab));
                }
            }
            BOOL(1)
        }
        let mut v: Vec<(HWND, bool)> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize));
        }
        v.sort_by_key(|(_, app)| !*app);
        v
    }

    /// Alle knapper (navn, element) i vinduet. Chromium slår på tilgjengelighet
    /// første gang noen spør, så treet kan være tomt i starten: prøv litt til.
    fn buttons(hwnd: HWND) -> Vec<(String, IUIAutomationElement)> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(ua) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else {
                return Vec::new();
            };
            let Ok(root) = ua.ElementFromHandle(hwnd) else { return Vec::new() };
            let Ok(cond) = ua.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0))
            else {
                return Vec::new();
            };
            for _ in 0..8 {
                let mut out = Vec::new();
                if let Ok(all) = root.FindAll(TreeScope_Descendants, &cond) {
                    for i in 0..all.Length().unwrap_or(0) {
                        if let Ok(e) = all.GetElement(i) {
                            let name = e.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                            if !name.is_empty() {
                                out.push((name, e));
                            }
                        }
                    }
                }
                if out.iter().any(|(n, _)| is_repeat(n) || n == "Shuffle") {
                    return out;
                }
                std::thread::sleep(Duration::from_millis(300));
            }
            Vec::new()
        }
    }

    fn is_repeat(name: &str) -> bool {
        name.starts_with("Repeat ")
    }

    /// "off", "all" eller "one" fra knappenavnet.
    fn mode_of(name: &str) -> String {
        name.trim_start_matches("Repeat ").to_lowercase()
    }

    /// Nåværende gjenta-modus i YouTube Music, hvis vi finner knappen.
    pub fn repeat_mode() -> Option<String> {
        let (hwnd, _) = *windows().first()?;
        buttons(hwnd).iter().rev().find(|(n, _)| is_repeat(n)).map(|(n, _)| mode_of(n))
    }

    /// Trykk på "Shuffle" eller gjenta-knappen. Svarer med ny gjenta-modus.
    pub fn press(kind: &str) -> Result<Option<String>, String> {
        let (hwnd, _) = *windows().first().ok_or("Couldn't find the YouTube Music window")?;
        let list = buttons(hwnd);
        // Spillerlinja ligger sist i siden (spillelistesiden har også en "Shuffle"-knapp).
        let found = list.iter().rev().find(|(n, _)| if kind == "shuffle" { n == "Shuffle" } else { is_repeat(n) });
        let (_, el) = found.ok_or("Couldn't find that button in YouTube Music (is the window very narrow?)")?;
        unsafe {
            let inv: IUIAutomationInvokePattern =
                el.GetCurrentPatternAs(UIA_InvokePatternId).map_err(|e| e.to_string())?;
            inv.Invoke().map_err(|e| e.to_string())?;
        }
        if kind == "shuffle" {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(250));
        Ok(repeat_mode())
    }

    /// Lukk YouTube Music-appens vinduer (ikke faner i nettleseren) og vent til de er borte.
    pub fn close_app_windows() {
        let wins: Vec<HWND> = windows().into_iter().filter(|(_, app)| *app).map(|(h, _)| h).collect();
        for h in &wins {
            unsafe {
                let _ = PostMessageW(Some(*h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(3) && wins.iter().any(|h| unsafe { IsWindow(Some(*h)).as_bool() }) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn repeat_mode() -> Option<String> {
        None
    }
    pub fn press(_kind: &str) -> Result<Option<String>, String> {
        Err("Only available on Windows".into())
    }
    pub fn close_app_windows() {}
}

pub use imp::*;
