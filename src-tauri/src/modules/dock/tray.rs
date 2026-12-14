//! Systemstatusfeltet (tray) i dokken, som på oppgavelinja:
//!  * ikonene: Windows 11 lagrer et bilde av hvert tray-ikon i registeret
//!    (HKCU\Control Panel\NotifyIconSettings\…\IconSnapshot). Vi viser de som hører
//!    til programmer som kjører nå. Mangler bildet, brukes programmets eget ikon.
//!  * klikk: vi viser Windows-oppgavelinja et øyeblikk og klikker på det ekte ikonet
//!    (venstre- eller høyreklikk). Da får du nøyaktig det samme som på oppgavelinja,
//!    også appens egen høyreklikkmeny med «Avslutt». Etterpå skjules linja igjen.

use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct TrayItem {
    pub name: String,
    /// Program (.exe), brukes til ikon hvis bildet mangler.
    pub exe: String,
    /// PNG som data-URL.
    pub png: Option<String>,
    /// Ligger rett på oppgavelinja (ikke under «Vis skjulte ikoner»).
    pub promoted: bool,
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Passer navnet fra Windows (verktøytipset) til dette programmet?
pub fn name_match(a: &str, b: &str) -> i32 {
    let (a, b) = (norm(a), norm(b));
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    if a == b {
        return 100;
    }
    if a.starts_with(&b) || b.starts_with(&a) {
        return 80;
    }
    if a.contains(&b) || b.contains(&a) {
        return 60;
    }
    // Uten mellomrom og tall: «BlackDesert64» ~ «Black Desert Online».
    let squash = |x: &str| x.chars().filter(|c| c.is_alphabetic()).collect::<String>();
    let (sa, sb) = (squash(&a), squash(&b));
    if sa.len() >= 4 && sb.len() >= 4 && (sa.contains(&sb) || sb.contains(&sa)) {
        return 55;
    }
    let fa = a.split(' ').next().unwrap_or("");
    let fb = b.split(' ').next().unwrap_or("");
    if fa.len() >= 3 && fa == fb {
        return 50;
    }
    0
}

#[cfg(not(windows))]
pub fn items() -> Vec<TrayItem> {
    Vec::new()
}
#[cfg(not(windows))]
pub fn activate(_name: &str, _exe: &str, _promoted: bool, _right: bool) -> bool {
    false
}

#[cfg(windows)]
pub use imp::*;

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::HashSet;
    use std::time::{Duration, Instant};
    use windows::core::{w, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, POINT};
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Registry::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    struct Entry {
        exe: String,
        tip: String,
        promoted: bool,
        png: Option<Vec<u8>>,
    }

    unsafe fn reg_string(k: HKEY, name: PCWSTR) -> Option<String> {
        let mut buf = vec![0u16; 2048];
        let mut size = (buf.len() * 2) as u32;
        let r = RegGetValueW(k, PCWSTR::null(), name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size));
        if r != ERROR_SUCCESS {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(&buf[..n]))
    }

    unsafe fn reg_dword(k: HKEY, name: PCWSTR) -> Option<u32> {
        let mut v = 0u32;
        let mut size = 4u32;
        let r = RegGetValueW(k, PCWSTR::null(), name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut size));
        (r == ERROR_SUCCESS).then_some(v)
    }

    unsafe fn reg_binary(k: HKEY, name: PCWSTR) -> Option<Vec<u8>> {
        let mut size = 0u32;
        if RegGetValueW(k, PCWSTR::null(), name, RRF_RT_REG_BINARY, None, None, Some(&mut size)) != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let r = RegGetValueW(k, PCWSTR::null(), name, RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size));
        (r == ERROR_SUCCESS).then(|| {
            buf.truncate(size as usize);
            buf
        })
    }

    /// "{6D809377-…}\Steam\steam.exe" → "C:\Program Files (x86)\Steam\steam.exe"
    fn resolve(path: &str) -> String {
        if let Some(rest) = path.strip_prefix('{') {
            if let Some(end) = rest.find('}') {
                if let Ok(g) = windows::core::GUID::try_from(&rest[..end]) {
                    unsafe {
                        if let Ok(p) = windows::Win32::UI::Shell::SHGetKnownFolderPath(
                            &g,
                            windows::Win32::UI::Shell::KNOWN_FOLDER_FLAG(0),
                            None,
                        ) {
                            let base = p.to_string().unwrap_or_default();
                            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
                            return format!("{base}{}", &rest[end + 1..]);
                        }
                    }
                }
            }
        }
        path.to_string()
    }

    fn registry() -> Vec<Entry> {
        let mut out = Vec::new();
        unsafe {
            let mut root = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Control Panel\\NotifyIconSettings"), Some(0), KEY_READ, &mut root) != ERROR_SUCCESS {
                return out;
            }
            for i in 0..2000u32 {
                let mut name = [0u16; 128];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(root, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS {
                    break;
                }
                let mut k = HKEY::default();
                if RegOpenKeyExW(root, PCWSTR(name.as_ptr()), Some(0), KEY_READ, &mut k) != ERROR_SUCCESS {
                    continue;
                }
                if let Some(exe) = reg_string(k, w!("ExecutablePath")) {
                    let png = reg_binary(k, w!("IconSnapshot")).filter(|b| b.starts_with(&[0x89, b'P', b'N', b'G']));
                    out.push(Entry {
                        exe: resolve(&exe),
                        tip: reg_string(k, w!("InitialTooltip")).unwrap_or_default(),
                        promoted: reg_dword(k, w!("IsPromoted")).unwrap_or(0) == 1,
                        png,
                    });
                }
                let _ = RegCloseKey(k);
            }
            let _ = RegCloseKey(root);
        }
        out
    }

    /// Fulle stier (små bokstaver) til alle programmer som kjører.
    pub fn running_exes() -> HashSet<String> {
        let mut set = HashSet::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return set };
            let mut pe = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut pe).is_ok();
            while ok {
                if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pe.th32ProcessID) {
                    let mut buf = [0u16; 1024];
                    let mut n = buf.len() as u32;
                    if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok() {
                        set.insert(String::from_utf16_lossy(&buf[..n as usize]).to_lowercase());
                    }
                    let _ = CloseHandle(h);
                }
                ok = Process32NextW(snap, &mut pe).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        set
    }

    fn stem(p: &str) -> String {
        std::path::Path::new(p).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
    }

    pub fn items() -> Vec<TrayItem> {
        use base64::Engine;
        let running = running_exes();
        // Det oppgavelinja faktisk viser nå (kan være tomt når den er skjult).
        let live: Vec<String> = super::super::win::tray_buttons().into_iter().map(|(n, _)| n).collect();
        let mut out: Vec<TrayItem> = Vec::new();
        let mut seen = HashSet::new();
        let mut used_live = HashSet::new();
        for e in registry() {
            if !running.contains(&e.exe.to_lowercase()) {
                continue;
            }
            let tip = e.tip.lines().next().unwrap_or("").trim().to_string();
            let fallback = if tip.is_empty() { stem(&e.exe) } else { tip };
            // Finn navnet slik det står på oppgavelinja nå.
            let live_name = live
                .iter()
                .map(|n| (name_match(n, &fallback).max(name_match(n, &stem(&e.exe))), n))
                .filter(|(s, _)| *s >= 50)
                .max_by_key(|(s, _)| *s)
                .map(|(_, n)| n.clone());
            if e.promoted && !live.is_empty() && live_name.is_none() {
                // Skal ligge rett på oppgavelinja, men er ikke der: programmet kjører uten tray-ikon.
                continue;
            }
            let name = live_name.clone().unwrap_or(fallback);
            if !seen.insert(format!("{}|{}", e.exe.to_lowercase(), norm(&name))) {
                continue;
            }
            if let Some(n) = live_name {
                used_live.insert(n);
            }
            out.push(TrayItem {
                name,
                exe: e.exe.clone(),
                png: e.png.map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))),
                promoted: e.promoted,
            });
        }
        // Ikoner oppgavelinja viser som vi ikke fant i registeret: vis navnet likevel.
        for n in live {
            if !used_live.contains(&n) && !out.iter().any(|i| i.name == n) {
                out.push(TrayItem { name: n, exe: String::new(), png: None, promoted: true });
            }
        }
        out
    }

    fn click_at(x: i32, y: i32, right: bool) {
        let (down, up) = if right { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) } else { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) };
        let m = |f: MOUSE_EVENT_FLAGS| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, ..Default::default() } },
        };
        unsafe {
            let _ = SetCursorPos(x, y);
            std::thread::sleep(Duration::from_millis(40));
            SendInput(&[m(down)], std::mem::size_of::<INPUT>() as i32);
            std::thread::sleep(Duration::from_millis(30));
            SendInput(&[m(up)], std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn find(name: &str) -> Option<(i32, i32)> {
        let best = super::super::win::tray_buttons()
            .into_iter()
            .map(|(n, e)| (name_match(&n, name), e))
            .filter(|(s, _)| *s >= 50)
            .max_by_key(|(s, _)| *s)?;
        let r = unsafe { best.1.CurrentBoundingRectangle().ok()? };
        if r.right - r.left < 4 || r.bottom - r.top < 4 {
            return None;
        }
        Some(((r.left + r.right) / 2, (r.top + r.bottom) / 2))
    }

    fn peek(secs: u64) {
        *super::super::win::PEEK_UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_secs(secs));
    }

    /// Klikker på det ekte tray-ikonet (venstre = åpne, høyre = appens egen meny).
    pub fn activate(name: &str, exe: &str, promoted: bool, right: bool) -> bool {
        // Venstreklikk uten å vise Windows-oppgavelinja:
        //  1) appen har et synlig vindu → hent det fram (som dokken),
        //  2) «trykk» på det ekte ikonet via UI Automation (linja forblir skjult),
        //  3) start programmet på nytt (Discord/Steam o.l. viser da vinduet sitt).
        if !right {
            // Sendt til tray fra dokken ("Send to tray"): vis det vinduet.
            if super::super::unpark_exe(exe) {
                crate::logfile::write(&format!("tray: hentet fram {exe} fra tray"));
                return true;
            }
            let w = super::super::win::has_window(exe);
            if !exe.is_empty() && w && super::super::win::launch_or_focus(exe).is_ok() {
                return true;
            }
            let game = super::super::win::game_launcher(&exe.to_lowercase()).is_some();
            // Spill som ligger skjult i sin egen tray (Black Desert): hent fram vinduet selv.
            // UIA-«trykket» på ikonet fant aldri BDO (ligger i overflow-boksen, som bare finnes
            // når den er åpen), så spillet gikk alltid hit uansett.
            if game && super::super::win::tray_message_restore(exe) {
                return true;
            }
            if game && super::super::win::show_hidden(exe) {
                crate::logfile::write(&format!("tray: viste skjult vindu {exe}"));
                return true;
            }
            if super::super::win::tray_invoke(name) {
                crate::logfile::write(&format!("tray: invoke {name}"));
                return true;
            }
            // Spill (Black Desert) kan ikke startes på nytt direkte: vis det skjulte vinduet.
            if super::super::win::game_launcher(&exe.to_lowercase()).is_some() {
                if super::super::win::show_hidden(exe) {
                    crate::logfile::write(&format!("tray: viste skjult vindu {exe}"));
                    return true;
                }
                // Aldri flytt musa og klikk på oppgavelinja mens et spill kjører:
                // spillet fanger musepekeren, og du får to pekere / en fastlåst peker.
                crate::logfile::write(&format!("tray: fant ikke vinduet til {exe}"));
                return false;
            } else if !exe.is_empty() && std::path::Path::new(exe).exists() && super::super::win::launch_or_focus(exe).is_ok() {
                crate::logfile::write(&format!("tray: startet {exe}"));
                return true;
            }
        }
        // Hold oppgavelinja framme mens vi klikker (dokken skjuler den ellers hvert halve sekund).
        peek(4);
        for t in super::super::win::taskbars() {
            unsafe {
                let _ = ShowWindow(t, SW_SHOWNA);
            }
        }
        std::thread::sleep(Duration::from_millis(300));
        let mut back = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut back);
        }
        let mut pos = if promoted { find(name) } else { None };
        if pos.is_none() {
            pos = find(name);
        }
        if pos.is_none() {
            // Ligger under «Vis skjulte ikoner»: åpne den lille boksen først (Win + B, Enter).
            super::super::win::send_keys("tray");
            std::thread::sleep(Duration::from_millis(200));
            let ent = |up: bool| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: VK_RETURN, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() },
                },
            };
            unsafe {
                SendInput(&[ent(false), ent(true)], std::mem::size_of::<INPUT>() as i32);
            }
            std::thread::sleep(Duration::from_millis(450));
            pos = find(name);
        }
        let Some((x, y)) = pos else {
            peek(0);
            return false;
        };
        click_at(x, y, right);
        if right {
            // Menyen åpner der musa er; la musa stå så du kan velge i den.
            peek(3);
        } else {
            std::thread::sleep(Duration::from_millis(60));
            unsafe {
                let _ = SetCursorPos(back.x, back.y);
            }
            peek(1);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matching() {
        assert_eq!(name_match("Discord", "Discord"), 100);
        assert!(name_match("Steam", "steam") >= 80);
        assert!(name_match("Black Desert Online", "BlackDesert64") >= 50);
        assert!(name_match("NVIDIA GeForce Experience", "NVIDIA") >= 50);
    }
}
