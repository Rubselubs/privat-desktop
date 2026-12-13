//! Røde vinduskanter i Jarvis-stil på andre programmer (Brave, Discord, Utforsker …).
//!
//! Bruker Windows 11 sin egen innstilling for kantfarge (DWMWA_BORDER_COLOR),
//! samme som Windows bruker for aksentfarge. Ingenting legges inn i programmene.
//!   * Aktivt vindu: klar rød. Andre vinduer: mørk rød.
//!   * Fullskjerm/borderless (spill) og programmer i unntakslista røres aldri.
//!   * Når du slår det av eller avslutter, får vinduene vanlige farger igjen.
//!
//! Virker bare på Windows 11 (på Windows 10 skjer det ingenting).

mod brave;
mod files;
mod steam;
pub mod winaccent;
use crate::settings::SettingsState;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Jarvis-fargen som "#rrggbb" → (aktiv kant, inaktiv kant, tittellinje) som COLORREF (0x00BBGGRR).
fn colors(hex: &str) -> (u32, u32, u32) {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xff3347);
    let (r, g, b) = ((v >> 16) & 255, (v >> 8) & 255, v & 255);
    let pack = |f: f32| {
        let c = |x: u32| ((x as f32 * f).round() as u32).min(255);
        (c(b) << 16) | (c(g) << 8) | c(r)
    };
    (pack(1.0), pack(0.44), pack(0.235))
}

/// Ny Jarvis-farge: kantene males på nytt av løkka under.
pub fn set_accent(app: &AppHandle, hex: &str) {
    // Steam (Millennium), Discord og Brave/YT Music/Docs (Jarvis-temaer) følger fargen.
    let h = hex.to_string();
    std::thread::spawn(move || {
        steam::write(&h);
        steam::write_discord(&h);
        brave::write(&h);
    });
    files::set(hex);
    winaccent::set(hex);
    let (a, i, c) = colors(hex);
    imp::set_colors(a, i, c);
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window("claude") {
        if let Ok(h) = w.hwnd() {
            imp::style_own(h.0 as isize);
        }
    }
}

#[tauri::command]
pub async fn accent_get(app: AppHandle) -> String {
    if crate::modules::focus::active() {
        return crate::modules::focus::FOCUS_ACCENT.into();
    }
    let a = app.state::<SettingsState>().get().accent;
    if a.len() == 7 && a.starts_with('#') { a } else { "#ff3347".into() }
}

#[tauri::command]
pub async fn accent_set(app: AppHandle, color: String) -> Result<(), String> {
    let ok = color.len() == 7 && color.starts_with('#') && u32::from_str_radix(&color[1..], 16).is_ok();
    if !ok {
        return Err("Ugyldig farge".into());
    }
    let color = color.to_ascii_lowercase();
    let was_auto = app.state::<SettingsState>().get().accent_auto;
    app.state::<SettingsState>().update(|s| {
        s.accent = color.clone();
        s.accent_auto = false;
    });
    if was_auto {
        let _ = tauri::Emitter::emit(&app, "accent-auto", false);
    }
    set_accent(&app, &color);
    let _ = tauri::Emitter::emit(&app, "accent-changed", color);
    Ok(())
}

#[tauri::command]
pub async fn accent_auto_get(app: AppHandle) -> bool {
    app.state::<SettingsState>().get().accent_auto
}

#[tauri::command]
pub async fn accent_auto_set(app: AppHandle, on: bool) {
    app.state::<SettingsState>().update(|s| s.accent_auto = on);
    let _ = tauri::Emitter::emit(&app, "accent-auto", on);
}

fn hue(hex: &str) -> f32 {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let (r, g, b) = (((v >> 16) & 255) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    if max == min {
        return 0.0;
    }
    let c = max - min;
    let h = if max == r { ((g - b) / c).rem_euclid(6.0) } else if max == g { (b - r) / c + 2.0 } else { (r - g) / c + 4.0 };
    h * 60.0
}

/// Hvor fargerik fargen er (0 = grå/sølv, 1 = full farge).
fn chroma(hex: &str) -> f32 {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let (r, g, b) = (((v >> 16) & 255) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32);
    (r.max(g).max(b) - r.min(g).min(b)) / 255.0
}

/// Bakgrunnsvinduet melder hovedfargen i bakgrunnen ("Følg bakgrunnen").
#[tauri::command]
pub async fn accent_auto_report(app: AppHandle, color: String) {
    let s = app.state::<SettingsState>().get();
    if crate::modules::focus::active() || !s.accent_auto || color.len() != 7 || !color.starts_with('#') || u32::from_str_radix(&color[1..], 16).is_err() {
        return;
    }
    // Små endringer (video som skifter litt) ignoreres, så fargen ikke vandrer hele tiden.
    // (Sølv/grå mot farget teller som en stor endring, selv om fargetonen er lik.)
    let d = (hue(&color) - hue(&s.accent)).rem_euclid(360.0);
    let grey_change = (chroma(&color) < 0.25) != (chroma(&s.accent) < 0.25);
    if !s.accent.is_empty() && !grey_change && d.min(360.0 - d) < 12.0 {
        return;
    }
    let color = color.to_ascii_lowercase();
    app.state::<SettingsState>().update(|x| x.accent = color.clone());
    set_accent(&app, &color);
    let _ = tauri::Emitter::emit(&app, "accent-changed", color);
}

pub fn start(app: &AppHandle) {
    let acc = app.state::<SettingsState>().get().accent;
    {
        let a = acc.clone();
        std::thread::spawn(move || {
            let a = if a.is_empty() { "#ff3347".to_string() } else { a };
            steam::write(&a);
            steam::write_discord(&a);
            brave::write(&a);
        });
    }
    {
        let a = if acc.is_empty() { "#ff3347".to_string() } else { acc.clone() };
        files::set(&a);
        files::start();
        winaccent::set(&a);
        winaccent::start(app);
    }
    if !acc.is_empty() {
        let (a, i, c) = colors(&acc);
        imp::set_colors(a, i, c);
    }
    let h = app.clone();
    std::thread::spawn(move || {
        let mut was_on = false;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let s = h.state::<SettingsState>().get().borders;
            if s.enabled {
                imp::paint(&s.exclude);
                was_on = true;
            } else if was_on {
                imp::reset_all();
                was_on = false;
            }
        }
    });
}

pub fn set_enabled(app: &AppHandle, on: bool) {
    app.state::<SettingsState>().update(|s| s.borders.enabled = on);
}

pub fn is_enabled(app: &AppHandle) -> bool {
    app.state::<SettingsState>().get().borders.enabled
}

/// Kalles når appen avsluttes.
pub fn shutdown() {
    imp::reset_all();
}

#[tauri::command]
pub async fn borders_get(app: AppHandle) -> bool {
    is_enabled(&app)
}

#[tauri::command]
pub async fn borders_set(app: AppHandle, on: bool) {
    set_enabled(&app, on);
    let _ = tauri::Emitter::emit(&app, "borders-enabled", on);
}

/// Rød tittellinje og kant på våre egne vanlige vinduer (Claude-vinduet).
#[cfg(windows)]
pub fn style_own_window(hwnd: isize) {
    imp::style_own(hwnd);
}

#[cfg(not(windows))]
mod imp {
    pub fn paint(_exclude: &[String]) {}
    pub fn set_colors(_a: u32, _i: u32, _c: u32) {}
    pub fn style_own(_h: isize) {}
    pub fn reset_all() {}
}

#[cfg(windows)]
mod imp {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, COLORREF, HWND, LPARAM, MAX_PATH, RECT};
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;

    // COLORREF er 0x00BBGGRR
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    // Standard: #FF2A3E / #700A20 / mørk rød tittellinje. Byttes med Jarvis-fargen.
    static ACTIVE: AtomicU32 = AtomicU32::new(0x003E2AFF);
    static INACTIVE: AtomicU32 = AtomicU32::new(0x00200A70);
    static CAPTION: AtomicU32 = AtomicU32::new(0x0014063C);

    pub fn set_colors(a: u32, i: u32, c: u32) {
        ACTIVE.store(a, Relaxed);
        INACTIVE.store(i, Relaxed);
        CAPTION.store(c, Relaxed);
    }
    const DEFAULT: u32 = 0xFFFFFFFF; // DWMWA_COLOR_DEFAULT

    /// Vinduer vi har farget: hwnd → farge.
    static PAINTED: Mutex<Option<HashMap<isize, u32>>> = Mutex::new(None);
    /// pid → exe-navn (små bokstaver), så vi slipper å spørre hele tiden.
    static EXE: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);

    fn set_color(hwnd: HWND, c: u32) -> bool {
        let v = COLORREF(c);
        unsafe {
            DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &v as *const _ as *const _, 4).is_ok()
        }
    }

    fn exe_name(pid: u32) -> String {
        let mut g = EXE.lock().unwrap();
        let map = g.get_or_insert_with(HashMap::new);
        if map.len() > 500 {
            map.clear();
        }
        map.entry(pid)
            .or_insert_with(|| unsafe {
                let Ok(hp) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
                let mut buf = [0u16; MAX_PATH as usize * 2];
                let mut len = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(hp, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
                let _ = CloseHandle(hp);
                if !ok {
                    return String::new();
                }
                let full = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
                full.rsplit('\\').next().unwrap_or("").to_string()
            })
            .clone()
    }

    fn covers_monitor(hwnd: HWND) -> bool {
        unsafe {
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_err() {
                return false;
            }
            let hm = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(hm, &mut mi).as_bool() {
                return false;
            }
            let m = mi.rcMonitor;
            r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
        }
    }

    struct Ctx<'a> {
        exclude: &'a [String],
        own: u32,
        fg: HWND,
        out: Vec<(isize, u32)>,
    }

    unsafe extern "system" fn cb(hwnd: HWND, data: LPARAM) -> BOOL {
        let c = &mut *(data.0 as *mut Ctx);
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        // Bare vanlige programvinduer med kant (ikke spill i borderless, menyer, overlegg).
        if style & WS_CAPTION.0 != WS_CAPTION.0 && style & WS_THICKFRAME.0 == 0 {
            return BOOL(1);
        }
        if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) != 0 {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == c.own {
            return BOOL(1);
        }
        // Fullskjerm uten tittellinje = spill/video: ikke rør.
        if !IsZoomed(hwnd).as_bool() && style & WS_CAPTION.0 != WS_CAPTION.0 && covers_monitor(hwnd) {
            return BOOL(1);
        }
        let exe = exe_name(pid);
        if exe.is_empty() || c.exclude.iter().any(|e| e.eq_ignore_ascii_case(&exe)) {
            return BOOL(1);
        }
        c.out.push((hwnd.0 as isize, if hwnd == c.fg { ACTIVE.load(Relaxed) } else { INACTIVE.load(Relaxed) }));
        BOOL(1)
    }

    pub fn paint(exclude: &[String]) {
        let mut ctx = Ctx {
            exclude,
            own: unsafe { GetCurrentProcessId() },
            fg: unsafe { GetForegroundWindow() },
            out: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
        }
        let mut g = PAINTED.lock().unwrap();
        let painted = g.get_or_insert_with(HashMap::new);
        let now: HashMap<isize, u32> = ctx.out.into_iter().collect();
        // Vinduer som ikke skal farges lenger (f.eks. gått i fullskjerm): tilbake til vanlig.
        painted.retain(|h, _| {
            if now.contains_key(h) {
                return true;
            }
            let hwnd = HWND(*h as _);
            if unsafe { IsWindow(Some(hwnd)).as_bool() } {
                set_color(hwnd, DEFAULT);
            }
            false
        });
        for (h, col) in now {
            if painted.get(&h) != Some(&col) && set_color(HWND(h as _), col) {
                painted.insert(h, col);
            }
        }
    }

    pub fn style_own(h: isize) {
        use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR};
        let hwnd = HWND(h as _);
        unsafe {
            for (attr, c) in [(DWMWA_CAPTION_COLOR, CAPTION.load(Relaxed)), (DWMWA_TEXT_COLOR, 0x00EBE9FFu32), (DWMWA_BORDER_COLOR, ACTIVE.load(Relaxed))] {
                let v = COLORREF(c);
                let _ = DwmSetWindowAttribute(hwnd, attr, &v as *const _ as *const _, 4);
            }
        }
    }

    pub fn reset_all() {
        let mut g = PAINTED.lock().unwrap();
        if let Some(p) = g.as_mut() {
            for (h, _) in p.drain() {
                let hwnd = HWND(h as _);
                if unsafe { IsWindow(Some(hwnd)).as_bool() } {
                    set_color(hwnd, DEFAULT);
                }
            }
        }
    }
}
