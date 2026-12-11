//! Windows-aksentfargen (Start, innstillinger, markering i apper som Files) følger Jarvis-fargen.
//!
//! Skriver bare brukerens egne fargeverdier i HKCU (samme verdier som Innstillinger →
//! Tilpassing → Farger skriver) og sier fra til åpne programmer. Ingen systemfiler.
//! Første gang tas det vare på de gamle verdiene, og de settes tilbake når du skrur det av.
//! Fargen skrives tidligst 8 s etter siste endring og maks hvert 30. s, så «Følg bakgrunnen»
//! ikke får hele Windows til å tegne på nytt hele tiden.

use crate::settings::SettingsState;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

static PENDING: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// 8 farger fra lys til mørk (RGBA, A=0) slik Windows lagrer AccentPalette.
pub fn palette(hex: &str) -> [u8; 32] {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xff3347);
    let (r, g, b) = (((v >> 16) & 255) as f64 / 255.0, ((v >> 8) & 255) as f64 / 255.0, (v & 255) as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let (mut h, mut s) = (0.0, 0.0);
    if max != min {
        let d = max - min;
        s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
        h = if max == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        h *= 60.0;
    }
    let rgb = |h: f64, s: f64, l: f64| -> [u8; 3] {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let f = |t: f64| {
            let t = (t + 1.0) % 1.0;
            let x = if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p };
            (x * 255.0).round().clamp(0.0, 255.0) as u8
        };
        let h = h / 360.0;
        [f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)]
    };
    // Lyshet for hvert trinn (indeks 3 = selve aksentfargen).
    let ls = [0.80, 0.70, 0.62, l.clamp(0.35, 0.60), 0.40, 0.30, 0.20, 0.45];
    let mut out = [0u8; 32];
    for (i, li) in ls.iter().enumerate() {
        let c = if i == 7 { rgb(0.0, 0.0, *li) } else { rgb(h, s.max(0.0), *li) };
        out[i * 4..i * 4 + 3].copy_from_slice(&c);
    }
    out
}

/// Ny Jarvis-farge: skrives litt senere av løkka i start().
pub fn set(hex: &str) {
    *PENDING.lock().unwrap() = Some((hex.to_string(), Instant::now()));
}

pub fn start(app: &AppHandle) {
    let h = app.clone();
    std::thread::spawn(move || {
        let mut last: Option<Instant> = None;
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let s = h.state::<SettingsState>().get();
            if s.win_accent_off {
                continue;
            }
            let ready = {
                let p = PENDING.lock().unwrap();
                match &*p {
                    Some((c, t)) if t.elapsed() >= Duration::from_secs(8) && last.map_or(true, |l| l.elapsed() >= Duration::from_secs(30)) => Some(c.clone()),
                    _ => None,
                }
            };
            let Some(c) = ready else { continue };
            *PENDING.lock().unwrap() = None;
            if s.win_accent_backup.is_empty() {
                let b = imp::backup();
                if b.is_empty() {
                    continue;
                }
                h.state::<SettingsState>().update(|x| x.win_accent_backup = b);
            }
            if imp::apply(&c) {
                log::info!("windows-farge: satt til {c}");
            }
            last = Some(Instant::now());
        }
    });
}

#[tauri::command]
pub fn win_accent_enabled(app: AppHandle) -> bool {
    !app.state::<SettingsState>().get().win_accent_off
}

#[tauri::command]
pub async fn win_accent_set_enabled(app: AppHandle, on: bool) {
    let st = app.state::<SettingsState>();
    st.update(|s| s.win_accent_off = !on);
    if on {
        let a = st.get().accent;
        *PENDING.lock().unwrap() = Some((if a.is_empty() { "#ff3347".into() } else { a }, Instant::now() - Duration::from_secs(8)));
    } else {
        let b = st.get().win_accent_backup;
        if !b.is_empty() {
            imp::restore(&b);
            st.update(|s| s.win_accent_backup.clear());
            log::info!("windows-farge: gamle farger satt tilbake");
        }
    }
}

#[cfg(windows)]
mod imp {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Registry::*;
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};

    const ACCENT: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent");
    const DWM: PCWSTR = w!("Software\\Microsoft\\Windows\\DWM");
    const DESK: PCWSTR = w!("Control Panel\\Desktop");

    fn open(path: PCWSTR) -> Option<HKEY> {
        let mut k = HKEY::default();
        unsafe { RegCreateKeyW(HKEY_CURRENT_USER, path, &mut k).is_ok().then_some(k) }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    fn get(k: HKEY, name: &str) -> Option<(u32, Vec<u8>)> {
        let n = wide(name);
        let mut ty = REG_VALUE_TYPE::default();
        let mut buf = vec![0u8; 256];
        let mut len = buf.len() as u32;
        unsafe { RegQueryValueExW(k, PCWSTR(n.as_ptr()), None, Some(&mut ty), Some(buf.as_mut_ptr()), Some(&mut len)).ok().ok()? };
        buf.truncate(len as usize);
        Some((ty.0, buf))
    }
    fn put(k: HKEY, name: &str, ty: u32, data: &[u8]) {
        let n = wide(name);
        unsafe {
            let _ = RegSetValueExW(k, PCWSTR(n.as_ptr()), None, REG_VALUE_TYPE(ty), Some(data));
        }
    }
    fn del(k: HKEY, name: &str) {
        let n = wide(name);
        unsafe {
            let _ = RegDeleteValueW(k, PCWSTR(n.as_ptr()));
        }
    }
    fn hexs(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }
    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect()
    }

    const VALUES: [(u8, &str); 7] = [
        (0, "AccentPalette"),
        (0, "AccentColorMenu"),
        (0, "StartColorMenu"),
        (1, "AccentColor"),
        (1, "ColorizationColor"),
        (1, "ColorizationAfterglow"),
        (2, "AutoColorization"),
    ];
    fn keys() -> Option<[HKEY; 3]> {
        Some([open(ACCENT)?, open(DWM)?, open(DESK)?])
    }
    fn close(ks: [HKEY; 3]) {
        for k in ks {
            unsafe {
                let _ = RegCloseKey(k);
            }
        }
    }
    fn notify() {
        let s = wide("ImmersiveColorSet");
        // Egen tråd: hengende vinduer får maks 300 ms hver, og appen venter ikke på dem.
        unsafe {
            let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(s.as_ptr() as isize), SMTO_ABORTIFHUNG, 300, None);
        }
    }

    /// De gamle verdiene som JSON-tekst: {"navn": "type:hex"} (mangler = "-").
    pub fn backup() -> String {
        let Some(ks) = keys() else { return String::new() };
        let mut m = serde_json::Map::new();
        for (ki, name) in VALUES {
            let v = get(ks[ki as usize], name).map(|(t, b)| format!("{t}:{}", hexs(&b))).unwrap_or_else(|| "-".into());
            m.insert(name.into(), v.into());
        }
        close(ks);
        serde_json::Value::Object(m).to_string()
    }

    pub fn restore(json: &str) {
        let Ok(serde_json::Value::Object(m)) = serde_json::from_str::<serde_json::Value>(json) else { return };
        let Some(ks) = keys() else { return };
        for (ki, name) in VALUES {
            let k = ks[ki as usize];
            match m.get(name).and_then(|v| v.as_str()) {
                Some("-") => del(k, name),
                Some(v) => {
                    if let Some((t, h)) = v.split_once(':') {
                        if let Ok(t) = t.parse::<u32>() {
                            put(k, name, t, &unhex(h));
                        }
                    }
                }
                None => {}
            }
        }
        close(ks);
        notify();
    }

    pub fn apply(hex: &str) -> bool {
        let p = super::palette(hex);
        let Some(ks) = keys() else { return false };
        let abgr = |i: usize| 0xff00_0000u32 | ((p[i * 4 + 2] as u32) << 16) | ((p[i * 4 + 1] as u32) << 8) | p[i * 4] as u32;
        let argb = |i: usize, a: u32| (a << 24) | ((p[i * 4] as u32) << 16) | ((p[i * 4 + 1] as u32) << 8) | p[i * 4 + 2] as u32;
        put(ks[0], "AccentPalette", REG_BINARY.0, &p);
        put(ks[0], "AccentColorMenu", REG_DWORD.0, &abgr(4).to_le_bytes());
        put(ks[0], "StartColorMenu", REG_DWORD.0, &abgr(5).to_le_bytes());
        put(ks[1], "AccentColor", REG_DWORD.0, &abgr(3).to_le_bytes());
        put(ks[1], "ColorizationColor", REG_DWORD.0, &argb(3, 0xc4).to_le_bytes());
        put(ks[1], "ColorizationAfterglow", REG_DWORD.0, &argb(3, 0xc4).to_le_bytes());
        // Slå av «velg aksentfarge automatisk fra bakgrunnen» i Windows, ellers skriver Windows over.
        let zero: Vec<u8> = "0\0".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        put(ks[2], "AutoColorization", REG_SZ.0, &zero);
        close(ks);
        notify();
        true
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn backup() -> String {
        String::new()
    }
    pub fn restore(_: &str) {}
    pub fn apply(_: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn red_palette() {
        let p = super::palette("#ff3347");
        // Indeks 3 = aksentfargen (lyshet 0.60 = selve fargen).
        assert_eq!(&p[12..15], &[255, 51, 71]);
        assert!(p[0] > p[24]);
    }
}
