//! Jarvis-tema i filutforskeren «Files» (files.community): farger + HUD-bakgrunnsbilde
//! i Files sin egen innstillingsfil, så Files følger Jarvis-fargen.
//!
//! Gjør bare noe hvis Installer-Files-Jarvis.ps1 er kjørt: den lager
//! %LOCALAPPDATA%\PrivatDesktop\Files-Jarvis\sti.txt med stien til Files sin user_settings.json.
//! Angre-skriptet sletter mappa, og da rører appen ikke Files lenger.
//! Files leser fila bare når den starter, og skriver over den mens den kjører.
//! Derfor ventes det til Files er lukket før fila endres.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

static PENDING: Mutex<Option<String>> = Mutex::new(None);

fn base() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var("LOCALAPPDATA").ok()?).join("PrivatDesktop"))
}

/// Files sin innstillingsfil: LocalState\settings\user_settings.json i pakkemappa
/// (winget/files.community: Files_…, Store: …FilesUWP_…). Den sist brukte vinner.
fn find_settings() -> Option<PathBuf> {
    let pk = PathBuf::from(std::env::var("LOCALAPPDATA").ok()?).join("Packages");
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for e in std::fs::read_dir(&pk).ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let ok = n.starts_with("files_") || n.starts_with("filesstable_") || n.starts_with("filespreview_") || n.contains(".filesuwp_");
        if !ok || !e.path().join("LocalState").is_dir() {
            continue;
        }
        let f = e.path().join("LocalState").join("settings").join("user_settings.json");
        let t = std::fs::metadata(&f).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
        if best.as_ref().map_or(true, |(bt, _)| t > *bt) {
            best = Some((t, f));
        }
    }
    best.map(|(_, f)| f)
}

/// Mappa med sti.txt, bilde og kopi. Finnes den ikke, men Files er installert, settes den opp her
/// (med kopi av Files sine gamle innstillinger). Ikke hvis Angre-skriptet har skrudd det av.
fn dir() -> Option<PathBuf> {
    let b = base()?;
    let d = b.join("Files-Jarvis");
    if d.join("sti.txt").is_file() {
        // Stien kan bli gammel (Files installert på nytt / Store-versjon): finn den på nytt.
        let old = std::fs::read_to_string(d.join("sti.txt")).unwrap_or_default();
        let old = PathBuf::from(old.trim_start_matches('\u{feff}').trim());
        if !old.parent().and_then(|p| p.parent()).map_or(false, |p| p.is_dir()) {
            if let Some(f) = find_settings() {
                let _ = std::fs::write(d.join("sti.txt"), f.to_string_lossy().as_bytes());
                log::info!("Files-tema: ny sti {}", f.display());
            }
        }
        return Some(d);
    }
    if b.join("Files-Jarvis.av").exists() {
        return None;
    }
    let f = find_settings()?;
    std::fs::create_dir_all(&d).ok()?;
    if f.is_file() {
        let _ = std::fs::copy(&f, d.join("user_settings.original.json"));
    } else {
        let _ = std::fs::write(d.join("user_settings.fantes-ikke"), "Files hadde ingen innstillingsfil.");
    }
    std::fs::write(d.join("sti.txt"), f.to_string_lossy().as_bytes()).ok()?;
    log::info!("Files-tema: satt opp for {}", f.display());
    Some(d)
}

fn hsl(h: f64, s: f64, l: f64) -> [u8; 3] {
    let h = ((h % 360.0) + 360.0) % 360.0 / 360.0;
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |t: f64| {
        let t = (t + 1.0) % 1.0;
        let x = if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p };
        (x * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)]
}

fn hue_sat(hex: &str) -> (f64, f64, [u8; 3]) {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xff3347);
    let c = [((v >> 16) & 255) as u8, ((v >> 8) & 255) as u8, (v & 255) as u8];
    let (r, g, b) = (c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    if max == min {
        return (0.0, 0.0, c);
    }
    let d = max - min;
    let l = (max + min) / 2.0;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h * 60.0, if s < 0.25 { s } else { 1.0 }, c)
}

/// Fargene Files skal ha ("#AARRGGBB"), samme tabell som i Installer-Files-Jarvis.ps1.
pub fn colors(hex: &str) -> Vec<(&'static str, String)> {
    let (h, js, _) = hue_sat(hex);
    let t: [(&str, u8, f64, f64); 6] = [
        ("AppThemeBackgroundColor", 0xff, 0.45, 0.035),
        ("AppThemeAddressBarBackgroundColor", 0xd9, 0.40, 0.075),
        ("AppThemeToolbarBackgroundColor", 0xb3, 0.40, 0.065),
        ("AppThemeSidebarBackgroundColor", 0xb3, 0.40, 0.055),
        ("AppThemeFileAreaBackgroundColor", 0x80, 0.35, 0.040),
        ("AppThemeInfoPaneBackgroundColor", 0xb3, 0.40, 0.055),
    ];
    t.iter()
        .map(|(k, a, s, l)| {
            let c = hsl(h, s * js, *l);
            (*k, format!("#{a:02X}{:02X}{:02X}{:02X}", c[0], c[1], c[2]))
        })
        .collect()
}

/// HUD-bakgrunn (gjennomsiktig PNG): rutenett, lyse kanter oppe/nede, hjørner og en sirkel.
/// Files fyller vinduet med bildet og kutter sidene på smale vinduer, så det viktigste går i full bredde.
pub fn hud_png(hex: &str) -> Vec<u8> {
    let (_, _, c) = hue_sat(hex);
    let (w, hgt) = (1920u32, 1080u32);
    let mut img = image::RgbaImage::new(w, hgt);
    let mut px = |x: i64, y: i64, a: f64| {
        if x < 0 || y < 0 || x >= w as i64 || y >= hgt as i64 {
            return;
        }
        let p = img.get_pixel_mut(x as u32, y as u32);
        let na = (p[3] as f64 + a * (255.0 - p[3] as f64) / 255.0).min(255.0);
        *p = image::Rgba([c[0], c[1], c[2], na.round() as u8]);
    };
    // Rutenett
    for y in 0..hgt as i64 {
        for x in 0..w as i64 {
            if x % 48 == 0 || y % 48 == 0 {
                px(x, y, 13.0);
            }
        }
    }
    // Glød oppe og nede + linjer
    for y in 0..140i64 {
        let a = 55.0 * (1.0 - y as f64 / 140.0).powi(2);
        for x in 0..w as i64 {
            px(x, y, a);
            px(x, hgt as i64 - 1 - y, a * 0.6);
        }
    }
    for x in 0..w as i64 {
        px(x, 0, 200.0);
        px(x, 1, 120.0);
        px(x, hgt as i64 - 1, 140.0);
    }
    // Hjørner
    let (len, th) = (90i64, 3i64);
    for (cx, cy, dx, dy) in [(14i64, 14i64, 1i64, 1i64), (w as i64 - 15, 14, -1, 1), (14, hgt as i64 - 15, 1, -1), (w as i64 - 15, hgt as i64 - 15, -1, -1)] {
        for i in 0..len {
            for t in 0..th {
                px(cx + dx * i, cy + dy * t, 190.0);
                px(cx + dx * t, cy + dy * i, 190.0);
            }
        }
    }
    // Sirkel med streker (sikte) nede til høyre
    let (ox, oy) = (1480.0f64, 700.0f64);
    for (r, a, tw) in [(300.0f64, 40.0, 2.0), (240.0, 22.0, 1.0), (170.0, 16.0, 1.0)] {
        let steps = (r * 7.0) as i64;
        for i in 0..steps {
            let ang = i as f64 / steps as f64 * std::f64::consts::TAU;
            for t in 0..tw as i64 {
                px((ox + (r + t as f64) * ang.cos()) as i64, (oy + (r + t as f64) * ang.sin()) as i64, a);
            }
        }
    }
    for i in 0..72 {
        let ang = i as f64 / 72.0 * std::f64::consts::TAU;
        let l = if i % 6 == 0 { 26.0 } else { 10.0 };
        for d in 0..l as i64 {
            let r = 306.0 + d as f64;
            px((ox + r * ang.cos()) as i64, (oy + r * ang.sin()) as i64, if i % 6 == 0 { 60.0 } else { 30.0 });
        }
    }
    let mut out = Vec::new();
    let _ = image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

/// Setter verdien og beholder typen Files allerede bruker (tekst eller tall).
fn set_key(m: &mut serde_json::Map<String, serde_json::Value>, k: &str, v: serde_json::Value) -> bool {
    if m.get(k) == Some(&v) {
        return false;
    }
    m.insert(k.to_string(), v);
    true
}

/// Oppdaterer innholdet i user_settings.json. Returnerer None hvis ingenting endres.
pub fn patch(text: &str, hex: &str, image: &str) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let m = v.as_object_mut()?;
    let mut changed = false;
    for (k, c) in colors(hex) {
        changed |= set_key(m, k, c.into());
    }
    changed |= set_key(m, "AppThemeBackgroundImageSource", image.into());
    if !changed {
        return None;
    }
    serde_json::to_string_pretty(&v).ok()
}

fn apply(hex: &str) -> bool {
    let Some(d) = dir() else { return true };
    let Ok(sti) = std::fs::read_to_string(d.join("sti.txt")) else { return true };
    let file = PathBuf::from(sti.trim_start_matches('\u{feff}').trim());
    let text = std::fs::read_to_string(&file).unwrap_or_else(|_| "{}".into());
    // Files leser fila bare når den starter og skriver over den mens den kjører.
    // Ligger den bare i bakgrunnen (ingen vinduer), lukkes den, så neste mappe åpnes med ny farge.
    match imp::files_state() {
        imp::Files::Windows => {
            log::debug!("Files-tema: venter til Files-vinduene er lukket");
            return false;
        }
        imp::Files::Background => imp::close_files(),
        imp::Files::NotRunning => {}
    }
    let name = format!("bakgrunn-{}.png", hex.trim_start_matches('#').to_lowercase());
    let img = d.join(&name);
    if !img.exists() {
        if let Err(e) = std::fs::write(&img, hud_png(hex)) {
            log::warn!("Files-tema: kunne ikke lagre bilde: {e}");
            return true;
        }
    }
    if let Ok(rd) = std::fs::read_dir(&d) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("bakgrunn-") && n.ends_with(".png") && n != name {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if let Some(new) = patch(&text, hex, &img.to_string_lossy()) {
        if let Some(p) = file.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        match std::fs::write(&file, new) {
            Ok(_) => log::info!("Files-tema: farge {hex} skrevet til {}", file.display()),
            Err(e) => log::warn!("Files-tema: kunne ikke skrive {}: {e}", file.display()),
        }
    }
    true
}

/// Ny Jarvis-farge. Skrives med en gang, eller når Files lukkes.
pub fn set(hex: &str) {
    *PENDING.lock().unwrap() = Some(hex.to_string());
}

pub fn start() {
    std::thread::spawn(|| loop {
        let p = PENDING.lock().unwrap().clone();
        if let Some(h) = p {
            if apply(&h) {
                let mut g = PENDING.lock().unwrap();
                if g.as_deref() == Some(h.as_str()) {
                    *g = None;
                }
            }
        }
        std::thread::sleep(Duration::from_secs(10));
    });
}

#[cfg(windows)]
mod imp {
    use std::collections::HashSet;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};

    pub enum Files {
        NotRunning,
        Background,
        Windows,
    }

    fn pids() -> HashSet<u32> {
        let mut set = HashSet::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return set };
            let mut pe = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut pe).is_ok();
            while ok {
                let n = pe.szExeFile.iter().position(|c| *c == 0).unwrap_or(pe.szExeFile.len());
                let name = String::from_utf16_lossy(&pe.szExeFile[..n]).to_lowercase();
                if name == "files.exe" || name == "files.app.server.exe" {
                    set.insert(pe.th32ProcessID);
                }
                ok = Process32NextW(snap, &mut pe).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        set
    }

    unsafe extern "system" fn visit(h: HWND, l: LPARAM) -> BOOL {
        let st = &mut *(l.0 as *mut (HashSet<u32>, bool));
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if st.0.contains(&pid) && IsWindowVisible(h).as_bool() {
            st.1 = true;
            return BOOL(0);
        }
        BOOL(1)
    }

    pub fn files_state() -> Files {
        let p = pids();
        if p.is_empty() {
            return Files::NotRunning;
        }
        let mut st = (p, false);
        unsafe {
            let _ = EnumWindows(Some(visit), LPARAM(&mut st as *mut _ as isize));
        }
        if st.1 { Files::Windows } else { Files::Background }
    }

    /// Bare når Files ikke har noen synlige vinduer (ligger i systemstatusfeltet).
    pub fn close_files() {
        for pid in pids() {
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                    let _ = TerminateProcess(h, 0);
                    let _ = CloseHandle(h);
                }
            }
        }
        log::info!("Files-tema: lukket Files i bakgrunnen for å bytte farge");
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }
}

#[cfg(not(windows))]
mod imp {
    pub enum Files {
        NotRunning,
        #[allow(dead_code)]
        Background,
        #[allow(dead_code)]
        Windows,
    }
    pub fn files_state() -> Files {
        Files::NotRunning
    }
    pub fn close_files() {}
}

#[cfg(test)]
mod tests {
    #[test]
    fn patch_keeps_other_keys() {
        let t = "{\"ShowHiddenItems\": true, \"AppThemeBackgroundColor\": \"#00000000\"}";
        let n = super::patch(t, "#ff3347", "C:\\x\\b.png").unwrap();
        let v: serde_json::Value = serde_json::from_str(&n).unwrap();
        assert_eq!(v["ShowHiddenItems"], true);
        assert_eq!(v["AppThemeBackgroundColor"], "#FF0D0506");
        assert_eq!(v["AppThemeBackgroundImageSource"], "C:\\x\\b.png");
        assert!(super::patch(&n, "#ff3347", "C:\\x\\b.png").is_none());
    }
    #[test]
    fn png() {
        let p = super::hud_png("#ff3347");
        assert!(p.len() > 1000 && p.starts_with(b"\x89PNG"));
    }
}
