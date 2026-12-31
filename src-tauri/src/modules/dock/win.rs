//! Windows-delen av app-dokken.

/// Steam sine vinduer kjører fra steamwebhelper.exe (særlig med Artex-temaet via
/// Millennium). Ble den lagret som snarvei (fra et åpent vindu, eller ved reparasjon),
/// skjer ingenting når den startes. Bytt den ut med steam.exe i Steam-mappa.
pub fn steam_fix(path: &str) -> String {
    if !path.to_ascii_lowercase().ends_with("\\steamwebhelper.exe") {
        return path.to_string();
    }
    for dir in std::path::Path::new(path).ancestors().skip(1) {
        let exe = dir.join("steam.exe");
        if exe.is_file() {
            return exe.to_string_lossy().to_string();
        }
    }
    path.to_string()
}

/// Store-app festet fra et åpent vindu (`…\WindowsApps\Navn_versjon_x64__utgiver\app.exe`):
/// de mulige faste adressene til appen, uten versjonsnummer. Tom liste for andre stier.
pub fn store_ids(path: &str) -> Vec<String> {
    let parts: Vec<&str> = path.split('\\').collect();
    let Some(i) = parts.iter().position(|p| p.eq_ignore_ascii_case("WindowsApps")) else { return Vec::new() };
    let Some(pkg) = parts.get(i + 1) else { return Vec::new() };
    let f: Vec<&str> = pkg.split('_').collect();
    // Navn_versjon_arkitektur_ressurs_utgiver (ressurs er som regel tom).
    if f.len() != 5 {
        return Vec::new();
    }
    ["App", f[0]].iter().map(|app| format!("shell:AppsFolder\\{}_{}!{app}", f[0], f[4])).collect()
}

/// Spill der selve spill-exe-en ikke kan startes direkte (Black Desert:
/// BlackDesert64.exe gir en ja/nei-boks og hvit skjerm). Gir det som skal startes i
/// stedet: steam://rungameid/<id> for Steam-utgaven, ellers launcheren i en mappe over.
/// `exe` i små bokstaver. Svaret caches (kalles ofte fra matches()).
pub fn game_launcher(exe: &str) -> Option<String> {
    const CHILDREN: [&str; 2] = ["\\blackdesert64.exe", "\\blackdesert32.exe"];
    if !CHILDREN.iter().any(|c| exe.ends_with(c)) {
        return None;
    }
    static CACHE: std::sync::Mutex<Option<std::collections::HashMap<String, Option<String>>>> = std::sync::Mutex::new(None);
    if let Some(v) = CACHE.lock().unwrap().get_or_insert_with(Default::default).get(exe) {
        return v.clone();
    }
    let found = find_game_launcher(exe);
    CACHE.lock().unwrap().get_or_insert_with(Default::default).insert(exe.to_string(), found.clone());
    found
}

fn find_game_launcher(exe: &str) -> Option<String> {
    // Steam: …\steamapps\common\<mappe>\… → appmanifest med samme installdir.
    if let Some(i) = exe.find("\\steamapps\\common\\") {
        let apps = &exe[..i + "\\steamapps".len()];
        let dir = exe[i + "\\steamapps\\common\\".len()..].split('\\').next().unwrap_or("");
        if let Ok(rd) = std::fs::read_dir(apps) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                let Some(id) = name.strip_prefix("appmanifest_").and_then(|n| n.strip_suffix(".acf")) else { continue };
                let txt = std::fs::read_to_string(e.path()).unwrap_or_default().to_lowercase();
                if txt.contains(&format!("\"installdir\"\t\t\"{dir}\"")) || txt.lines().any(|l| {
                    let l = l.trim();
                    l.starts_with("\"installdir\"") && l.trim_start_matches("\"installdir\"").trim().trim_matches('"') == dir
                }) {
                    return Some(format!("steam://rungameid/{id}"));
                }
            }
        }
    }
    // Pearl Abyss-utgaven: launcheren ligger i en mappe over (BlackDesertLauncher.exe).
    for dir in std::path::Path::new(exe).ancestors().skip(1).take(3) {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut hits: Vec<String> = rd
            .flatten()
            .map(|e| e.path().to_string_lossy().to_lowercase())
            .filter(|p| p.ends_with(".exe") && p.rsplit('\\').next().unwrap_or("").contains("launcher"))
            .collect();
        hits.sort_by_key(|p| !p.ends_with("\\blackdesertlauncher.exe"));
        if let Some(h) = hits.into_iter().next() {
            return Some(h);
        }
    }
    None
}

#[cfg(not(windows))]
pub use stub::*;
#[cfg(windows)]
pub use imp::*;

#[cfg(not(windows))]
mod stub {
    pub fn has_window(_path: &str) -> bool {
        false
    }
    pub fn launch_or_focus(_path: &str) -> Result<(), String> {
        Err("Only supported on Windows".into())
    }
    pub fn claude_open() -> bool {
        false
    }
    pub fn running(paths: &[String]) -> Vec<bool> {
        vec![false; paths.len()]
    }
    pub fn set_taskbar_autohide(_on: bool) -> bool {
        false
    }
    pub fn fullscreen_app_on_primary() -> bool {
        false
    }
    pub fn show_dock(_hwnd: isize, _show: bool) {}
    pub fn app_instances(_path: &str, _hwnd: isize) -> Vec<(isize, String, bool)> {
        Vec::new()
    }
    pub fn thumb_add(_dest: isize, _src: isize) -> Option<(isize, (i32, i32))> {
        None
    }
    pub fn thumb_show(_thumb: isize, _rect: (i32, i32, i32, i32)) {}
    pub fn thumb_remove(_thumb: isize) {}
    pub fn show_hidden(_exe: &str) -> bool {
        false
    }
    pub fn hide_to_tray(_path: &str, _hwnd: isize) -> Vec<isize> {
        Vec::new()
    }
    pub fn restore_window(_hwnd: isize) -> bool {
        false
    }
    pub fn restore_windows(_hwnds: &[isize]) -> bool {
        false
    }
    pub fn still_parked(_hwnd: isize) -> bool {
        false
    }
    pub fn window_alive(_hwnd: isize) -> bool {
        false
    }
    pub fn window_exe(_hwnd: isize) -> Option<String> {
        None
    }
    pub fn other_windows(_skip: &[String]) -> Vec<(String, String, String, isize)> {
        Vec::new()
    }
    pub fn focus(_hwnd: isize) -> bool {
        false
    }
    pub fn tray_peek() {}
    pub fn link_target_args(_path: &str) -> Option<(String, String)> {
        None
    }
    pub fn tray_list() -> Vec<String> {
        Vec::new()
    }
    pub fn tray_click(_name: &str) -> bool {
        false
    }
    pub fn input_lang() -> String {
        String::new()
    }
    pub fn tray_peek_active() -> bool {
        false
    }
    pub fn volume_get() -> Option<(u8, bool)> {
        None
    }
    pub fn volume_set(_p: u8) {}
    pub fn volume_mute(_m: bool) {}
    pub fn send_keys(_combo: &str) {}
    pub fn set_taskbar_hidden(_hide: bool) {}
    pub fn ensure_taskbar_hidden() {}
    pub fn appbar_set(_hwnd: isize, _height: i32) {}
    pub fn appbar_remove(_hwnd: isize) {}
    pub fn open_location(_path: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn icon_rgba(_path: &str) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
    pub fn icon_source(_path: &str) -> Vec<String> {
        Vec::new()
    }
    pub fn shell_item_ok(_path: &str) -> bool {
        true
    }
    pub fn watch_foreground() {}
    pub fn focus_or_minimize(_hwnd: isize) -> bool {
        false
    }
    pub fn force_end(_path: &str, _hwnd: isize) -> Result<usize, String> {
        Err("Only supported on Windows".into())
    }
    pub fn set_desktop_icons_visible(_visible: bool) -> bool {
        false
    }
}

#[cfg(windows)]
mod imp {
    use std::collections::HashSet;
    use windows::core::{w, Interface, BOOL, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN,
    };
    use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyStore, SHGetPropertyStoreForWindow, SHGetPropertyStoreFromParsingName, GPS_DEFAULT,
    };
    use windows::Win32::UI::Shell::{
        IShellLinkW, SHAppBarMessage, ShellLink, ABE_BOTTOM, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS,
        ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE, APPBARDATA,
    };
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
    use windows::Win32::UI::Shell::{
        SHGetFileInfoW, SHGetImageList, ShellExecuteW, SHFILEINFOW, SHGFI_SYSICONINDEX,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;

    // ---------- Start app ----------

    // ---------- Klikk på en app som allerede er fremst = minimer (som oppgavelinja) ----------
    // Når du klikker i dokken, blir dokken selv det aktive vinduet. Derfor husker vi
    // hvilket vindu (fra et annet program) som var aktivt sist.
    static LAST_FG: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    unsafe extern "system" fn on_foreground(
        _h: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
        _ev: u32,
        hwnd: HWND,
        _obj: i32,
        _child: i32,
        _thread: u32,
        _time: u32,
    ) {
        LAST_FG.store(hwnd.0 as isize, std::sync::atomic::Ordering::Relaxed);
    }

    /// Kalles én gang fra hovedtråden (den har meldingsløkka som hendelsene kommer via).
    pub fn watch_foreground() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| unsafe {
            use windows::Win32::UI::Accessibility::SetWinEventHook;
            let h = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(on_foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            if h.is_invalid() {
                crate::logfile::write("dokk: fikk ikke fulgt med på aktivt vindu (minimer ved klikk virker ikke)");
            }
        });
    }

    /// Var dette vinduet (eller et av dem) fremst rett før du klikket i dokken?
    fn was_in_front(hwnds: &[HWND]) -> bool {
        let last = LAST_FG.load(std::sync::atomic::Ordering::Relaxed);
        if last == 0 {
            return false;
        }
        let last = HWND(last as _);
        unsafe {
            let root = GetAncestor(last, GA_ROOTOWNER);
            hwnds.iter().any(|h| (*h == last || *h == root) && !IsIconic(*h).as_bool() && IsWindowVisible(*h).as_bool())
        }
    }

    /// Det aktive vinduet før klikket, hvis det hører til appen (samme program/app-ID),
    /// selv om det ikke er et av vinduene vi listet (Steam, Discord har egne hjelpevinduer).
    fn front_window_of(k: &Key) -> Option<HWND> {
        let last = LAST_FG.load(std::sync::atomic::Ordering::Relaxed);
        if last == 0 {
            return None;
        }
        let last = HWND(last as _);
        unsafe {
            if !IsWindow(Some(last)).as_bool() || !IsWindowVisible(last).as_bool() || IsIconic(last).as_bool() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(last, Some(&mut pid));
            let w = Win { hwnd: last, exe: exe_of_pid(pid)?, aumid: aumid_of_window(last) };
            matches(k, &w).then_some(last)
        }
    }

    fn minimize(hwnds: &[HWND]) {
        unsafe {
            for h in hwnds {
                let _ = ShowWindow(*h, SW_MINIMIZE);
            }
        }
    }

    /// For åpne vinduer uten festet app (høyre del av dokken).
    pub fn focus_or_minimize(hwnd: isize) -> bool {
        let h = HWND(hwnd as _);
        if was_in_front(&[h]) {
            minimize(&[h]);
            return true;
        }
        focus(hwnd)
    }

    /// Har appen et synlig vindu (det dokken ville hentet fram)?
    pub fn has_window(path: &str) -> bool {
        let k = key_of(path);
        app_windows().into_iter().any(|w| matches(&k, &w))
    }

    /// Er appen allerede åpen, hentes vinduet fram. Ellers startes den.
    /// Er den allerede fremst, minimeres den (som oppgavelinja i Windows).
    pub fn launch_or_focus(path: &str) -> Result<(), String> {
        let k = key_of(path);
        let mut found: Vec<Win> = app_windows().into_iter().filter(|w| matches(&k, w)).collect();
        let mut hwnds: Vec<HWND> = found.iter().map(|w| w.hwnd).collect();
        // Feilsøking (Steam/Discord minimeres ikke): skriv hva dokken ser til loggen.
        {
            let last = HWND(LAST_FG.load(std::sync::atomic::Ordering::Relaxed) as _);
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(last, Some(&mut pid)) };
            crate::logfile::write(&format!(
                "dokk-klikk: {path} | nøkkel exe={:?} aumid={:?} | fant {} vindu(er) | aktivt før: exe={:?} klasse={} aumid={:?} minimert={}",
                k.exe, k.aumid, found.len(),
                exe_of_pid(pid), class_name(last), aumid_of_window(last),
                unsafe { IsIconic(last).as_bool() },
            ));
        }
        if let Some(front) = front_window_of(&k) {
            if !hwnds.contains(&front) {
                hwnds.push(front);
            }
            minimize(&hwnds);
            return Ok(());
        }
        if !hwnds.is_empty() && was_in_front(&hwnds) {
            minimize(&hwnds);
            return Ok(());
        }
        // Flere vinduer (f.eks. Steam + vennelista): ta hovedvinduet (tittel = appnavnet) først.
        let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        found.sort_by_key(|w| {
            let mut buf = [0u16; 256];
            let n = unsafe { GetWindowTextW(w.hwnd, &mut buf) };
            String::from_utf16_lossy(&buf[..n.max(0) as usize]).to_lowercase() != stem
        });
        if let Some(w) = found.first() {
            if focus(w.hwnd.0 as isize) {
                return Ok(());
            }
        }
        // Spillet kjører allerede men er skjult (minimert til tray): vis det i stedet
        // for å starte launcheren på nytt.
        if let Some(t) = target_exe(path) {
            let game: Vec<String> = crate::modules::dock::tray::running_exes()
                .into_iter()
                .filter(|e| *e == t || super::game_launcher(e).as_deref() == Some(t.as_str()))
                .filter(|e| super::game_launcher(e).is_some())
                .collect();
            if game.iter().any(|e| show_hidden(e)) {
                return Ok(());
            }
        }
        // Virker ikke den lagrede stien (gammel versjonsmappe, app-ID Windows ikke
        // kjenner igjen …), prøv samme app via Start-menyen o.l.
        let shell_ok = !path.to_ascii_lowercase().starts_with("shell:") || shell_item_ok(path);
        if shell_ok {
            if launch(path).is_ok() {
                return Ok(());
            }
        }
        for alt in icon_source(path) {
            if alt != path && launch(&alt).is_ok() {
                crate::logfile::write(&format!("start: {path} virket ikke, startet {alt}"));
                return Ok(());
            }
        }
        Err(format!("Couldn't start {path}"))
    }

    /// Viser et skjult hovedvindu (spill som er "minimert til tray") for exe-en.
    /// Black Desert sin EGEN "minimer til tray" skjuler vinduet; klikk på ikonet havner her.
    /// Før: ett ShowWindow + ett fokusforsøk, og vinduet ble valgt etter GetWindowRect, som
    /// for et minimert vindu er en bitteliten boks (kunne velge feil vindu). Nå velges det
    /// etter normal størrelse, og restore_windows prøver til spillet faktisk er fremst.
    pub fn show_hidden(exe: &str) -> bool {
        unsafe extern "system" fn cb(hwnd: HWND, data: LPARAM) -> BOOL {
            let out = &mut *(data.0 as *mut Vec<(u32, HWND)>);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let owned = GetWindow(hwnd, GW_OWNER).map(|o| !o.is_invalid()).unwrap_or(false);
            if owned || ex & WS_EX_TOOLWINDOW.0 != 0 || GetWindowTextLengthW(hwnd) == 0 {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            out.push((pid, hwnd));
            BOOL(1)
        }
        let exe = exe.to_lowercase();
        let mut list: Vec<(u32, HWND)> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut list as *mut _ as isize));
        }
        let area = |h: HWND| {
            let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            unsafe {
                let _ = GetWindowPlacement(h, &mut p);
            }
            let r = p.rcNormalPosition;
            (r.right - r.left).max(0) as i64 * (r.bottom - r.top).max(0) as i64
        };
        let mine: Vec<HWND> = list
            .into_iter()
            .filter(|(pid, _)| exe_of_pid(*pid).as_deref() == Some(exe.as_str()))
            .map(|(_, h)| h)
            .collect();
        for h in &mine {
            crate::logfile::write(&format!("tray: kandidat {} normal={}", describe(*h), area(*h)));
        }
        let Some(h) = mine.into_iter().max_by_key(|h| area(*h)) else { return false };
        restore_windows(&[h.0 as isize])
    }

    /// Sist fungerende blokk for tray-beskjeden (startmelding), prøves først neste gang.
    static TRAY_MSG_HIT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    /// Spill med EGEN tray-modus (Black Desert: vinduet skjules, spillet går videre med lav FPS).
    /// Viser vi vinduet med makt, skjuler spillet det igjen med en gang (loggen 2026-12-14:
    /// fikk fokus, men synlig=false). Spillet kommer bare tilbake når tray-ikonet «klikkes».
    /// Ikonets beskjeder går til spillets skjulte TRAY_ICON_MESSAGE_PROCESSOR_WND, men hvilket
    /// meldingsnummer spillet bruker vet vi ikke (Windows 11 viser det ikke). Derfor sender vi
    /// et venstreklikk på de vanlige numrene (WM_USER.., WM_APP..) i blokker, og stopper når
    /// spillvinduet er synlig igjen.
    pub fn tray_message_restore(exe: &str) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
        unsafe extern "system" fn cb(hwnd: HWND, data: LPARAM) -> BOOL {
            let out = &mut *(data.0 as *mut Vec<(u32, HWND)>);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            out.push((pid, hwnd));
            BOOL(1)
        }
        let exe = exe.to_lowercase();
        let mut list: Vec<(u32, HWND)> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut list as *mut _ as isize));
        }
        let mut cache: std::collections::HashMap<u32, bool> = Default::default();
        let mine: Vec<(u32, HWND)> = list
            .into_iter()
            .filter(|(pid, _)| *cache.entry(*pid).or_insert_with(|| exe_of_pid(*pid).as_deref() == Some(exe.as_str())))
            .collect();
        let trays: Vec<HWND> = mine.iter().map(|x| x.1).filter(|h| class_name(*h).to_lowercase().contains("tray")).collect();
        let area = |h: HWND| {
            let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            unsafe {
                let _ = GetWindowPlacement(h, &mut p);
            }
            let r = p.rcNormalPosition;
            (r.right - r.left).max(0) as i64 * (r.bottom - r.top).max(0) as i64
        };
        let Some(&(pid, main)) = mine.iter().filter(|(_, h)| !trays.contains(h)).max_by_key(|(_, h)| area(*h)) else {
            return false;
        };
        let visible = || unsafe { IsWindowVisible(main).as_bool() && !IsIconic(main).as_bool() };
        if trays.is_empty() || visible() {
            return false;
        }
        unsafe {
            let _ = AllowSetForegroundWindow(pid);
        }
        // Blokker på 64 meldinger. Venstreklikk først (ned+opp, + NIN_SELECT for nye ikoner),
        // dobbeltklikk bare hvis enkeltklikk ikke virket noe sted.
        let mut starts: Vec<u32> = Vec::new();
        let hit = TRAY_MSG_HIT.load(std::sync::atomic::Ordering::Relaxed);
        if hit != 0 {
            starts.push(hit);
        }
        for base in [WM_USER, WM_APP] {
            let mut m = base;
            while m < base + 0x400 {
                if m != hit {
                    starts.push(m);
                }
                m += 64;
            }
        }
        const NIN_SELECT: u32 = WM_USER;
        for events in [&[WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT][..], &[WM_LBUTTONDBLCLK][..]] {
            for &start in &starts {
                for msg in start..start + 64 {
                    for &t in &trays {
                        for &ev in events {
                            unsafe {
                                // Gammel form: wParam = ikon-ID, lParam = hendelse (ID 0 og 1).
                                let _ = PostMessageW(Some(t), msg, WPARAM(0), LPARAM(ev as isize));
                                let _ = PostMessageW(Some(t), msg, WPARAM(1), LPARAM(ev as isize));
                                // Versjon 4: lParam = hendelse | (ikon-ID << 16).
                                let _ = PostMessageW(Some(t), msg, WPARAM(0), LPARAM((ev | (1 << 16)) as isize));
                            }
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(120));
                if visible() {
                    TRAY_MSG_HIT.store(start, std::sync::atomic::Ordering::Relaxed);
                    crate::logfile::write(&format!("tray: spillet kom tilbake via tray-beskjed (blokk {start:#x}, hendelse {:#x})", events[0]));
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    unsafe {
                        force_foreground(main);
                    }
                    return true;
                }
            }
        }
        crate::logfile::write(&format!("tray: ingen tray-beskjed virket for {exe} ({} tray-vindu)", trays.len()));
        false
    }

    /// Kjenner Windows igjen denne shell:AppsFolder\…-stien?
    pub fn shell_item_ok(path: &str) -> bool {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut pidl: *mut windows::Win32::UI::Shell::Common::ITEMIDLIST = std::ptr::null_mut();
            let ok = windows::Win32::UI::Shell::SHParseDisplayName(&HSTRING::from(path), None, &mut pidl, 0, None).is_ok()
                && !pidl.is_null();
            if !pidl.is_null() {
                CoTaskMemFree(Some(pidl as *const _));
            }
            ok
        }
    }

    fn launch(path: &str) -> Result<(), String> {
        let mut fixed = super::steam_fix(path);
        // Store-app festet med versjonsmappe: mappen forsvinner når appen oppdateres.
        if !std::path::Path::new(&fixed).exists() {
            if let Some(id) = super::store_ids(&fixed).into_iter().find(|p| shell_item_ok(p)) {
                crate::logfile::write(&format!("start: {fixed} finnes ikke, bruker {id}"));
                fixed = id;
            }
        }
        let path = fixed.as_str();
        // Steam: å starte steam.exe på nytt mens den kjører (i systemstatusfeltet)
        // blir ofte ignorert. steam://open/main viser alltid hovedvinduet (og starter
        // Steam hvis den ikke kjører).
        let steam = target_exe(path).filter(|e| e.ends_with("\\steam.exe"));
        let steam_running = steam.is_some()
            && crate::modules::dock::tray::running_exes().iter().any(|e| e.ends_with("\\steam.exe"));
        let path = if steam_running { "steam://open/main" } else { path };
        // Spill som må startes via launcheren (Black Desert).
        let game = target_exe(path).and_then(|e| super::game_launcher(&e));
        if let Some(g) = &game {
            crate::logfile::write(&format!("start: {path} → {g}"));
        }
        let path = game.as_deref().unwrap_or(path);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let p = HSTRING::from(path);
            let r = ShellExecuteW(None, w!("open"), &p, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
            // ShellExecute gir et tall > 32 når det gikk bra.
            if r.0 as isize > 32 {
                if steam_running {
                    // Steam viser vinduet, men ofte bak andre: vent litt og hent det fram.
                    let k = Key { aumid: None, exe: steam.clone() };
                    for _ in 0..20 {
                        std::thread::sleep(std::time::Duration::from_millis(200));
                        if let Some(w) = app_windows().into_iter().find(|w| matches(&k, w)) {
                            focus(w.hwnd.0 as isize);
                            break;
                        }
                    }
                }
                Ok(())
            } else {
                Err(format!("Couldn't start {path}"))
            }
        }
    }

    pub fn open_location(path: &str) -> Result<(), String> {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{path}"))
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    // ---------- Ikon (48×48, samme som Utforsker viser) ----------

    const SHIL_EXTRALARGE: i32 = 2;
    const SHIL_JUMBO: i32 = 4;

    pub fn icon_rgba(path: &str) -> Option<(u32, u32, Vec<u8>)> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut info = SHFILEINFOW::default();
            let p = HSTRING::from(path);
            let ok = if path.get(..17).is_some_and(|x| x.eq_ignore_ascii_case("shell:AppsFolder\\")) {
                // Store-apper og nettleser-apper (PWA) har ingen fil; hent ikonet via skallet.
                let mut pidl: *mut windows::Win32::UI::Shell::Common::ITEMIDLIST = std::ptr::null_mut();
                if windows::Win32::UI::Shell::SHParseDisplayName(&p, None, &mut pidl, 0, None).is_err() || pidl.is_null() {
                    return None;
                }
                let r = SHGetFileInfoW(
                    PCWSTR(pidl as *const u16),
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    Some(&mut info),
                    std::mem::size_of::<SHFILEINFOW>() as u32,
                    SHGFI_SYSICONINDEX | windows::Win32::UI::Shell::SHGFI_PIDL,
                );
                CoTaskMemFree(Some(pidl as *const _));
                r
            } else {
                SHGetFileInfoW(
                    &p,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    Some(&mut info),
                    std::mem::size_of::<SHFILEINFOW>() as u32,
                    SHGFI_SYSICONINDEX,
                )
            };
            if ok == 0 {
                return None;
            }
            // Prøv det store ikonet (256 px) først, så det blir skarpt i dokken.
            // Noen gamle apper har bare et lite ikon; da ligger det i hjørnet av
            // det store, og vi bruker 48 px i stedet.
            for (size, small_limit) in [(SHIL_JUMBO, Some(48u32)), (SHIL_EXTRALARGE, None)] {
                let Ok(list) = SHGetImageList::<IImageList>(size) else { continue };
                let Ok(hicon) = list.GetIcon(info.iIcon, ILD_TRANSPARENT.0) else { continue };
                let out = hicon_to_rgba(hicon);
                let _ = DestroyIcon(hicon);
                let Some((w, h, px)) = out else { continue };
                if let Some(lim) = small_limit {
                    let outside = (0..h).any(|y| {
                        (0..w).any(|x| (x >= lim || y >= lim) && px[((y * w + x) * 4 + 3) as usize] > 0)
                    });
                    if !outside {
                        continue;
                    }
                }
                return Some((w, h, px));
            }
            None
        }
    }

    unsafe fn bitmap_bits(hbm: windows::Win32::Graphics::Gdi::HBITMAP, w: i32, h: i32) -> Option<Vec<u8>> {
        let dc = CreateCompatibleDC(None);
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // ovenfra og ned
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let n = GetDIBits(dc, hbm, 0, h as u32, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        (n != 0).then_some(buf)
    }

    unsafe fn hicon_to_rgba(hicon: HICON) -> Option<(u32, u32, Vec<u8>)> {
        let mut ii = ICONINFO::default();
        GetIconInfo(hicon, &mut ii).ok()?;
        let color = ii.hbmColor;
        let mask = ii.hbmMask;
        let result = (|| {
            if color.is_invalid() {
                return None;
            }
            let mut bm = BITMAP::default();
            if GetObjectW(HGDIOBJ(color.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
                return None;
            }
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            let mut px = bitmap_bits(color, w, h)?;
            // BGRA → RGBA
            let mut has_alpha = false;
            for c in px.chunks_exact_mut(4) {
                c.swap(0, 2);
                has_alpha |= c[3] != 0;
            }
            // Gamle ikoner uten alfakanal: bruk masken (svart = synlig).
            if !has_alpha {
                if let Some(m) = bitmap_bits(mask, w, h) {
                    for (c, mm) in px.chunks_exact_mut(4).zip(m.chunks_exact(4)) {
                        c[3] = if mm[0] == 0 { 255 } else { 0 };
                    }
                } else {
                    for c in px.chunks_exact_mut(4) {
                        c[3] = 255;
                    }
                }
            }
            Some((w as u32, h as u32, px))
        })();
        if !color.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(color.0));
        }
        if !mask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(mask.0));
        }
        result
    }

    // ---------- Skrivebordsikonene ----------

    fn find(parent: Option<HWND>, after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
        unsafe { FindWindowExW(parent, after, class, PCWSTR::null()) }
            .ok()
            .filter(|w| !w.is_invalid())
    }

    /// (vinduet som eier ikonene, SHELLDLL_DefView)
    fn defview() -> Option<(HWND, HWND)> {
        let progman = find(None, None, w!("Progman"))?;
        if let Some(dv) = find(Some(progman), None, w!("SHELLDLL_DefView")) {
            return Some((progman, dv));
        }
        let mut after = None;
        for _ in 0..64 {
            let ww = find(None, after, w!("WorkerW"))?;
            if let Some(dv) = find(Some(ww), None, w!("SHELLDLL_DefView")) {
                return Some((ww, dv));
            }
            after = Some(ww);
        }
        None
    }

    /// Samme som høyreklikk på skrivebordet → Vis → Vis skrivebordsikoner.
    /// Returnerer true hvis noe ble endret.
    pub fn set_desktop_icons_visible(visible: bool) -> bool {
        unsafe {
            let Some((_, dv)) = defview() else { return false };
            let Some(list) = find(Some(dv), None, w!("SysListView32")) else { return false };
            if IsWindowVisible(list).as_bool() == visible {
                return false;
            }
            // 0x7402 = Utforskers egen "Vis skrivebordsikoner"-kommando.
            let _ = SendMessageTimeoutW(dv, WM_COMMAND, WPARAM(0x7402), LPARAM(0), SMTO_NORMAL, 1000, None);
            true
        }
    }

    // ---------- Hvilke apper er åpne ----------

    fn exe_of_pid(pid: u32) -> Option<String> {
        unsafe {
            let hp = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; MAX_PATH as usize * 2];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(hp, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(hp);
            ok.then(|| String::from_utf16_lossy(&buf[..len as usize]).to_lowercase())
        }
    }

    /// Et programvindu slik oppgavelinja ser det.
    struct Win {
        hwnd: HWND,
        /// exe-sti i små bokstaver
        exe: String,
        /// AppUserModelID (samme ID som oppgavelinja grupperer etter), f.eks.
        /// "Brave._crx_abc…" for en app installert fra Brave (YouTube Music).
        aumid: Option<String>,
    }

    fn prop_string(store: &IPropertyStore) -> Option<String> {
        unsafe {
            let pv = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
            let p = PropVariantToStringAlloc(&pv).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s.filter(|x| !x.is_empty())
        }
    }

    fn aumid_of_window(hwnd: HWND) -> Option<String> {
        unsafe {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
            prop_string(&store)
        }
    }

    /// AppUserModelID for en snarvei (eller "shell:AppsFolder\<id>").
    fn aumid_of_path(path: &str) -> Option<String> {
        if let Some(id) = path.strip_prefix("shell:AppsFolder\\") {
            return Some(id.to_string());
        }
        if !path.to_lowercase().ends_with(".lnk") {
            return None;
        }
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let store: IPropertyStore =
                SHGetPropertyStoreFromParsingName(&HSTRING::from(path), None, GPS_DEFAULT).ok()?;
            prop_string(&store)
        }
    }

    /// Andre steder å hente ikonet fra når selve stien ikke gir noe
    /// (Discord/Medal/Brave festet fra et åpent vindu, eller en gammel versjonsmappe).
    pub fn icon_source(path: &str) -> Vec<String> {
        let mut out: Vec<String> = super::store_ids(path).into_iter().filter(|p| shell_item_ok(p)).collect();
        // 1) Et åpent vindu med samme app-ID: bruk exe-en det kjører fra.
        let k = key_of(path);
        if let Some(w) = app_windows().into_iter().find(|w| matches(&k, w)) {
            out.push(super::steam_fix(&w.exe));
        }
        // 2) Squirrel-apper (Discord, Medal …): exe i en gammel app-x.y.z-mappe.
        let pb = std::path::Path::new(path);
        if !path.to_ascii_lowercase().starts_with("shell:") && !pb.exists() {
            if let (Some(name), Some(ver)) = (pb.file_name(), pb.parent()) {
                if let Some(root) = ver.parent() {
                    let mut dirs: Vec<_> = std::fs::read_dir(root)
                        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| {
                            p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("app-")) && p.join(name).is_file()
                        }).collect())
                        .unwrap_or_default();
                    dirs.sort();
                    if let Some(d) = dirs.last() {
                        out.push(d.join(name).to_string_lossy().to_string());
                    }
                }
            }
        }
        // 3) Start-menyen: snarvei med samme app-ID, ellers samme navn.
        let id = aumid_of_path(path).unwrap_or_default();
        let last = id.rsplit(['.', '\\']).next().unwrap_or("").to_lowercase();
        let stem = pb.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        let menu = crate::modules::jarvis::actions::start_menu();
        if !id.is_empty() {
            for (_, lnk) in &menu {
                if lnk.to_lowercase().ends_with(".lnk") && aumid_of_path(lnk).is_some_and(|a| a.eq_ignore_ascii_case(&id)) {
                    out.push(lnk.clone());
                }
            }
        }
        for want in [last, stem] {
            if want.len() >= 3 {
                if let Some((_, lnk)) = menu.iter().find(|(n, _)| n.to_lowercase() == want) {
                    out.push(lnk.clone());
                }
            }
        }
        out.dedup();
        out
    }

    /// Alle vinduer som oppgavelinja ville vist.
    fn app_windows() -> Vec<Win> {
        unsafe extern "system" fn cb(hwnd: HWND, data: LPARAM) -> BOOL {
            let out = &mut *(data.0 as *mut Vec<(u32, HWND)>);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let owned = GetWindow(hwnd, GW_OWNER).map(|o| !o.is_invalid()).unwrap_or(false);
            // Samme regel som oppgavelinja: eget vindu uten eier og ikke verktøyvindu,
            // eller merket "vis på oppgavelinja" (WS_EX_APPWINDOW).
            let shown = ex & WS_EX_APPWINDOW.0 != 0 || (!owned && ex & WS_EX_TOOLWINDOW.0 == 0);
            if !shown || ex & WS_EX_NOACTIVATE.0 != 0 {
                return BOOL(1);
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
            if cloaked != 0 {
                return BOOL(1);
            }
            let cls = class_name(hwnd);
            if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow"].contains(&cls.as_str()) {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            out.push((pid, hwnd));
            BOOL(1)
        }
        let mut list: Vec<(u32, HWND)> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut list as *mut _ as isize));
        }
        let mut cache: std::collections::HashMap<u32, Option<String>> = Default::default();
        list.into_iter()
            .filter(|(_, h)| !is_parked_min(*h))
            .filter_map(|(pid, h)| {
                let exe = cache.entry(pid).or_insert_with(|| exe_of_pid(pid)).clone()?;
                Some(Win { hwnd: h, exe, aumid: aumid_of_window(h) })
            })
            .collect()
    }

    /// "Force end" fra dokken: avslutter programmet bak en festet app (path) eller et
    /// bestemt vindu (hwnd ≠ 0), som "Avslutt oppgave" i Oppgavebehandling.
    /// Nettleser-apper (PWA) og Store-apper (ApplicationFrameHost) deler prosess med
    /// andre vinduer, så der lukkes bare vinduene (WM_CLOSE) i stedet. Utforsker og
    /// Artex selv drepes aldri. Gir antall prosesser/vinduer som ble avsluttet.
    pub fn force_end(path: &str, hwnd: isize) -> Result<usize, String> {
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
        };
        use windows::Win32::System::Threading::{TerminateProcess, PROCESS_TERMINATE};
        let wins: Vec<Win> = if hwnd != 0 {
            app_windows().into_iter().filter(|w| w.hwnd.0 as isize == hwnd).collect()
        } else {
            let k = key_of(path);
            app_windows().into_iter().filter(|w| matches(&k, w)).collect()
        };
        let own = exe_of_pid(unsafe { GetCurrentProcessId() }).unwrap_or_default();
        // Tray-apper har ofte ingen synlige vinduer: avslutt da selve exe-en.
        let lone_exe = (wins.is_empty() && hwnd == 0)
            .then(|| super::steam_fix(path).to_lowercase())
            .filter(|e| e.ends_with(".exe") && !e.ends_with("\\explorer.exe") && *e != own);
        if wins.is_empty() && lone_exe.is_none() {
            return Err("It isn't running".into());
        }
        let shared = |w: &Win| {
            w.aumid.as_deref().map(is_pwa).unwrap_or(false)
                || w.exe.ends_with("\\applicationframehost.exe")
                || w.exe.ends_with("\\explorer.exe")
                || w.exe == own
        };
        let mut n = 0;
        let mut exes: HashSet<String> = lone_exe.into_iter().collect();
        for w in &wins {
            if shared(w) {
                if w.exe != own && unsafe { PostMessageW(Some(w.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok() {
                    n += 1;
                }
            } else {
                exes.insert(w.exe.clone());
            }
        }
        // Steam-vinduene tilhører steamwebhelper.exe; avslutt selve Steam også.
        if exes.iter().any(|e| e.ends_with("\\steamwebhelper.exe")) {
            if let Some(s) = steam_exe() {
                exes.insert(s);
            }
        }
        if exes.is_empty() {
            return Ok(n);
        }
        let mut denied = false;
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(|e| e.to_string())?;
            let mut pe = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut pe).is_ok();
            while ok {
                let pid = pe.th32ProcessID;
                if exe_of_pid(pid).map(|e| exes.contains(&e)).unwrap_or(false) {
                    match OpenProcess(PROCESS_TERMINATE, false, pid) {
                        Ok(h) => {
                            if TerminateProcess(h, 1).is_ok() {
                                n += 1;
                            } else {
                                denied = true;
                            }
                            let _ = CloseHandle(h);
                        }
                        Err(_) => denied = true,
                    }
                }
                ok = Process32NextW(snap, &mut pe).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        crate::logfile::write(&format!("dokk: force end {path} {hwnd}: {n} avsluttet, nektet={denied}"));
        if n == 0 && denied {
            return Err("Windows refused (the app runs as administrator). Use Task Manager.".into());
        }
        Ok(n)
    }

    /// Spillvinduer "i tray" er bare minimert (ikke SW_HIDE): et skjult Direct3D-vindu
    /// (Black Desert) ble ikke vist igjen på en pålitelig måte. Disse filtreres bort fra
    /// dokken mens de ligger i tray, så de oppfører seg som skjulte for deg.
    static PARKED_MIN: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());

    fn is_parked_min(h: HWND) -> bool {
        let mut l = PARKED_MIN.lock().unwrap();
        let hi = h.0 as isize;
        if !l.contains(&hi) {
            return false;
        }
        // Hentet fram på annen måte (Alt+Tab, spillet selv): ikke lenger i tray.
        if unsafe { !IsWindow(Some(h)).as_bool() || !IsIconic(h).as_bool() } {
            l.retain(|x| *x != hi);
            return false;
        }
        true
    }

    /// Ligger vinduet fortsatt i tray (skjult, eller et minimert spill vi parkerte)?
    pub fn still_parked(hwnd: isize) -> bool {
        let h = HWND(hwnd as *mut _);
        unsafe {
            if !IsWindow(Some(h)).as_bool() {
                return false;
            }
            !IsWindowVisible(h).as_bool() || is_parked_min(h)
        }
    }

    fn is_game(exe: &str) -> bool {
        super::game_launcher(exe).is_some() || crate::modules::focus::is_game_exe(exe)
    }

    fn describe(h: HWND) -> String {
        let mut buf = [0u16; 128];
        let n = unsafe { GetWindowTextW(h, &mut buf) }.max(0) as usize;
        let title = String::from_utf16_lossy(&buf[..n]);
        let (vis, ico) = unsafe { (IsWindowVisible(h).as_bool(), IsIconic(h).as_bool()) };
        format!("{} [{}] \"{}\" synlig={vis} min={ico}", h.0 as isize, class_name(h), title)
    }

    /// "Send to tray": skjuler vinduene (SW_HIDE). Programmet kjører videre (musikk
    /// spiller), men forsvinner fra dokken fordi den bare viser synlige vinduer.
    /// Spill minimeres i stedet (se PARKED_MIN).
    pub fn hide_to_tray(path: &str, hwnd: isize) -> Vec<isize> {
        let wins: Vec<Win> = if hwnd != 0 {
            app_windows().into_iter().filter(|w| w.hwnd.0 as isize == hwnd).collect()
        } else {
            let k = key_of(path);
            app_windows().into_iter().filter(|w| matches(&k, w)).collect()
        };
        let own = exe_of_pid(unsafe { GetCurrentProcessId() }).unwrap_or_default();
        let mut out = Vec::new();
        for w in wins {
            if w.exe == own || w.exe.ends_with("\\explorer.exe") {
                continue;
            }
            let game = is_game(&w.exe);
            crate::logfile::write(&format!(
                "dokk: til tray ({}) {} {}",
                if game { "minimer" } else { "skjul" },
                w.exe,
                describe(w.hwnd)
            ));
            unsafe {
                if game {
                    PARKED_MIN.lock().unwrap().push(w.hwnd.0 as isize);
                    if !IsIconic(w.hwnd).as_bool() {
                        let _ = ShowWindow(w.hwnd, SW_MINIMIZE);
                    }
                } else {
                    let _ = ShowWindow(w.hwnd, SW_HIDE);
                }
            }
            out.push(w.hwnd.0 as isize);
        }
        out
    }

    /// Gi vinduet fokus selv om Windows sin "foreground lock" nekter oss: lån tråden til
    /// vinduet som har fokus nå, og bruk til slutt det Alt+Tab selv bruker.
    unsafe fn force_foreground(h: HWND) {
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        if SetForegroundWindow(h).as_bool() && GetForegroundWindow() == h {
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
        if GetForegroundWindow() != h {
            focus(h.0 as isize);
        }
        if GetForegroundWindow() != h {
            SwitchToThisWindow(h, true);
        }
    }

    pub fn restore_window(hwnd: isize) -> bool {
        restore_windows(&[hwnd])
    }

    /// Henter fram vinduer fra tray. Alle vises uten å ta fokus, og bare HOVEDvinduet
    /// (det største) får fokus til slutt. Før fikk hvert vindu fokus etter tur, og et
    /// spill som minimerer seg når det mister fokus (Black Desert) tapte da mot det siste.
    pub fn restore_windows(hwnds: &[isize]) -> bool {
        let live: Vec<HWND> = hwnds
            .iter()
            .map(|h| HWND(*h as *mut _))
            .filter(|h| unsafe { IsWindow(Some(*h)).as_bool() })
            .collect();
        PARKED_MIN.lock().unwrap().retain(|x| !hwnds.contains(x));
        if live.is_empty() {
            crate::logfile::write(&format!("dokk: hent fram {hwnds:?}: vinduene finnes ikke lenger"));
            return false;
        }
        let area = |h: HWND| {
            let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            unsafe {
                let _ = GetWindowPlacement(h, &mut p);
            }
            let r = p.rcNormalPosition;
            (r.right - r.left).max(0) as i64 * (r.bottom - r.top).max(0) as i64
        };
        let main = *live.iter().max_by_key(|h| area(**h)).unwrap();
        for &h in &live {
            crate::logfile::write(&format!("dokk: hent fram {}{}", describe(h), if h == main { " (hoved)" } else { "" }));
            if h != main {
                unsafe {
                    let _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_SHOWMINNOACTIVE } else { SW_SHOWNA });
                }
            }
        }
        let mut ok = false;
        for i in 0..15 {
            unsafe {
                if !IsWindowVisible(main).as_bool() {
                    let _ = ShowWindow(main, SW_SHOW);
                }
                if IsIconic(main).as_bool() {
                    let _ = ShowWindow(main, SW_RESTORE);
                }
                force_foreground(main);
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
            unsafe {
                let fg = GetForegroundWindow();
                if IsWindowVisible(main).as_bool() && !IsIconic(main).as_bool() && fg == main {
                    ok = true;
                    crate::logfile::write(&format!("dokk: hentet fram {} etter {} forsøk, fremst=true", main.0 as isize, i + 1));
                    break;
                }
                if i == 0 || i == 14 {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(fg, Some(&mut pid));
                    crate::logfile::write(&format!(
                        "dokk: forsøk {}: {} | i fokus: {} {}",
                        i + 1,
                        describe(main),
                        exe_of_pid(pid).unwrap_or_default(),
                        describe(fg)
                    ));
                }
            }
        }
        if !ok {
            crate::logfile::write(&format!("dokk: hentet fram {}, fremst=false", main.0 as isize));
        }
        // Vinduet finnes og er vist selv om Windows ikke ga det fokus: ikke meld feil.
        unsafe { IsWindowVisible(main).as_bool() }
    }

    pub fn window_alive(hwnd: isize) -> bool {
        unsafe { IsWindow(Some(HWND(hwnd as *mut _))).as_bool() }
    }

    /// exe-sti (små bokstaver) for programmet som eier vinduet.
    pub fn window_exe(hwnd: isize) -> Option<String> {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
        }
        (pid != 0).then(|| exe_of_pid(pid)).flatten()
    }

    /// (exe, vindu) – brukes der vi bare trenger programmet.
    fn windows_by_exe() -> Vec<(String, HWND)> {
        app_windows().into_iter().map(|w| (w.exe, w.hwnd)).collect()
    }

    /// Hva en festet app "er": AppUserModelID og/eller exe.
    struct Key {
        aumid: Option<String>,
        exe: Option<String>,
    }

    fn key_of(path: &str) -> Key {
        let mut exe = target_exe(path).map(|e| super::steam_fix(&e).to_lowercase());
        // Steam festet som app-ID/URL (ingen .exe å lese): bruk steam.exe fra registeret,
        // så Steam-vinduene (steamwebhelper.exe) hører til den festede Steam-knappen.
        if exe.is_none() && path.to_lowercase().contains("steam") && !path.to_lowercase().contains("rungameid") {
            exe = steam_exe();
        }
        Key { aumid: aumid_of_path(path), exe }
    }

    /// steam.exe fra HKCU\Software\Valve\Steam\SteamExe (små bokstaver, \ som skille).
    fn steam_exe() -> Option<String> {
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
        static CACHE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        CACHE
            .get_or_init(|| unsafe {
                let mut buf = [0u16; 1024];
                let mut len = (buf.len() * 2) as u32;
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    w!("Software\\Valve\\Steam"),
                    w!("SteamExe"),
                    RRF_RT_REG_SZ,
                    None,
                    Some(buf.as_mut_ptr() as *mut _),
                    Some(&mut len),
                )
                .ok()
                .ok()?;
                let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
                let p = String::from_utf16_lossy(&buf[..n]).replace('/', "\\").to_lowercase();
                p.ends_with("steam.exe").then_some(p)
            })
            .clone()
    }

    /// Nettleser-apper (PWA) har "_crx_" i ID-en: de er egne apper, ikke selve nettleseren.
    fn is_pwa(id: &str) -> bool {
        id.contains("_crx_")
    }

    fn matches(k: &Key, w: &Win) -> bool {
        match (&k.aumid, &w.aumid) {
            (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => return true,
            _ => {}
        }
        let Some(exe) = &k.exe else { return false };
        // Steam: vinduene tilhører steamwebhelper.exe, ikke steam.exe.
        if exe.ends_with("\\steam.exe") && w.exe.ends_with("\\steamwebhelper.exe") {
            return true;
        }
        // Launcher festet, spillet kjører (BlackDesertLauncher.exe ↔ BlackDesert64.exe).
        if exe.ends_with(".exe") && super::game_launcher(&w.exe).as_deref() == Some(exe.as_str()) {
            return true;
        }
        if *exe != w.exe {
            return false;
        }
        // Samme exe: treff, med mindre en av dem er en nettleser-app (PWA).
        let k_pwa = k.aumid.as_deref().map(is_pwa).unwrap_or(false);
        let w_pwa = w.aumid.as_deref().map(is_pwa).unwrap_or(false);
        !k_pwa && !w_pwa
    }

    pub fn focus(hwnd_raw: isize) -> bool {
        let hwnd = HWND(hwnd_raw as _);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return false;
            }
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd {
                return true;
            }
            // Windows lar ikke alltid et annet program hente fram vinduer. Et kort
            // Alt-trykk (som ikke gjør noe annet) gir oss lov, så prøver vi igjen.
            let key = |up: bool| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0x12),
                        dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                        ..Default::default()
                    },
                },
            };
            SendInput(&[key(false), key(true)], std::mem::size_of::<INPUT>() as i32);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            GetForegroundWindow() == hwnd
        }
    }

    /// Program og argumenter i en snarvei (.lnk).
    pub fn link_target_args(path: &str) -> Option<(String, String)> {
        if !path.to_lowercase().ends_with(".lnk") {
            return None;
        }
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let pf: IPersistFile = link.cast().ok()?;
            pf.Load(&HSTRING::from(path), STGM_READ).ok()?;
            let mut buf = [0u16; MAX_PATH as usize * 2];
            let _ = link.GetPath(&mut buf, std::ptr::null_mut(), 0);
            let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            let t = String::from_utf16_lossy(&buf[..n]);
            let mut ab = [0u16; 2048];
            let _ = link.GetArguments(&mut ab);
            let n = ab.iter().position(|c| *c == 0).unwrap_or(ab.len());
            Some((t, String::from_utf16_lossy(&ab[..n])))
        }
    }

    /// Hvilket program en snarvei peker på (små bokstaver). .exe gir seg selv.
    fn target_exe(path: &str) -> Option<String> {
        let lower = path.to_lowercase();
        if lower.ends_with(".exe") {
            return Some(lower);
        }
        if !lower.ends_with(".lnk") {
            return None;
        }
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let pf: IPersistFile = link.cast().ok()?;
            pf.Load(&HSTRING::from(path), STGM_READ).ok()?;
            let mut buf = [0u16; MAX_PATH as usize * 2];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
            let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            let t = String::from_utf16_lossy(&buf[..n]).to_lowercase();
            if !t.ends_with(".exe") {
                return None;
            }
            // Discord o.l. (Squirrel): snarveien starter Update.exe --processStart Discord.exe,
            // men vinduet tilhører app-x.y.z\Discord.exe. Bruk den nyeste av dem.
            if t.ends_with("\\update.exe") {
                let mut ab = [0u16; 2048];
                let _ = link.GetArguments(&mut ab);
                let n = ab.iter().position(|c| *c == 0).unwrap_or(ab.len());
                let args = String::from_utf16_lossy(&ab[..n]);
                let mut it = args.split_whitespace();
                while let Some(a) = it.next() {
                    if a.eq_ignore_ascii_case("--processStart") {
                        if let (Some(exe), Some(root)) = (it.next(), std::path::Path::new(&t).parent()) {
                            let exe = exe.trim_matches('"');
                            let mut dirs: Vec<_> = std::fs::read_dir(root)
                                .map(|rd| rd.flatten().map(|e| e.path())
                                    .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("app-")) && p.join(exe).is_file())
                                    .collect())
                                .unwrap_or_default();
                            dirs.sort();
                            if let Some(d) = dirs.last() {
                                return Some(d.join(exe).to_string_lossy().to_lowercase());
                            }
                        }
                    }
                }
            }
            Some(t)
        }
    }

    /// Åpne programmer som ikke er festet i dokken, gruppert som på oppgavelinja.
    /// (sti å starte/feste, navn, vindustittel, vindu)
    pub fn other_windows(skip: &[String]) -> Vec<(String, String, String, isize)> {
        let own = unsafe { GetCurrentProcessId() };
        let keys: Vec<Key> = skip.iter().map(|p| key_of(p)).collect();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for w in app_windows() {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(w.hwnd, Some(&mut pid)) };
            if pid == own || w.exe.ends_with("\\textinputhost.exe") || keys.iter().any(|k| matches(k, &w)) {
                continue;
            }
            let group = w.aumid.clone().unwrap_or_else(|| w.exe.clone());
            if !seen.insert(group.to_lowercase()) {
                continue;
            }
            let mut buf = [0u16; 256];
            let n = unsafe { GetWindowTextW(w.hwnd, &mut buf) };
            let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            // Store-apper og nettleser-apper startes via ID-en; vanlige programmer via exe.
            let special = w.exe.ends_with("\\applicationframehost.exe")
                || w.aumid.as_deref().map(is_pwa).unwrap_or(false);
            let (path, name) = match (&w.aumid, special) {
                (Some(id), true) => (format!("shell:AppsFolder\\{id}"), title.clone()),
                _ => {
                    let stem = std::path::Path::new(&w.exe)
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let mut n: String = stem.chars().take(1).flat_map(|c| c.to_uppercase()).collect();
                    n.push_str(&stem.chars().skip(1).collect::<String>());
                    (w.exe.clone(), n)
                }
            };
            out.push((path, name, title, w.hwnd.0 as isize));
        }
        out
    }

    // ---------- Forhåndsvisning av vinduer (preview.rs) ----------

    /// Vinduene til én app i dokken: (hwnd, tittel, minimert). Festet app: samme regel som prikken
    /// under ikonet. Ikke festet (hwnd ≠ 0): samme gruppering som other_windows.
    pub fn app_instances(path: &str, hwnd: isize) -> Vec<(isize, String, bool)> {
        let all = app_windows();
        let group = |w: &Win| w.aumid.as_ref().unwrap_or(&w.exe).to_lowercase();
        let mine: Vec<&Win> = if hwnd != 0 {
            let Some(g) = all.iter().find(|w| w.hwnd.0 as isize == hwnd).map(group) else { return Vec::new() };
            all.iter().filter(|w| group(w) == g).collect()
        } else {
            let k = key_of(path);
            all.iter().filter(|w| matches(&k, w)).collect()
        };
        let mut out: Vec<(isize, String, bool)> = mine
            .into_iter()
            .filter_map(|w| {
                let mut buf = [0u16; 256];
                let n = unsafe { GetWindowTextW(w.hwnd, &mut buf) };
                let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                // Uten tittel: hjelpevinduer (Steam, Discord), ikke noe å velge.
                (!title.trim().is_empty()).then(|| (w.hwnd.0 as isize, title, unsafe { IsIconic(w.hwnd).as_bool() }))
            })
            .collect();
        // EnumWindows gir sist brukte først. Fast rekkefølge, så vinduene ikke bytter plass.
        out.sort_by_key(|w| w.0);
        out
    }

    /// Levende miniatyrbilde (DWM, som oppgavelinja) av `src` i vinduet `dest`. Gir ID og størrelsen
    /// på kilden. Usynlig til thumb_show. None når Windows ikke har noe brukbart bilde: et minimert
    /// vindu kan være bare en tittellinje.
    pub fn thumb_add(dest: isize, src: isize) -> Option<(isize, (i32, i32))> {
        use windows::Win32::Graphics::Dwm::{DwmQueryThumbnailSourceSize, DwmRegisterThumbnail};
        unsafe {
            let id = DwmRegisterThumbnail(HWND(dest as _), HWND(src as _)).ok()?;
            match DwmQueryThumbnailSourceSize(id) {
                Ok(s) if s.cx >= 100 && s.cy >= 60 => Some((id, (s.cx, s.cy))),
                _ => {
                    thumb_remove(id);
                    None
                }
            }
        }
    }

    /// Viser bildet i dette området (left, top, right, bottom; fysiske piksler i `dest`).
    pub fn thumb_show(thumb: isize, rect: (i32, i32, i32, i32)) {
        use windows::Win32::Graphics::Dwm::{
            DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
        };
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
            rcDestination: RECT { left: rect.0, top: rect.1, right: rect.2, bottom: rect.3 },
            fVisible: true.into(),
            ..Default::default()
        };
        if let Err(e) = unsafe { DwmUpdateThumbnailProperties(thumb, &p) } {
            crate::logfile::write(&format!("dokk: forhåndsvisning av vindu feilet: {e}"));
        }
    }

    pub fn thumb_remove(thumb: isize) {
        if thumb != 0 {
            let _ = unsafe { windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail(thumb) };
        }
    }

    // ---------- Lyd (hovedvolum) ----------

    fn endpoint() -> Option<IAudioEndpointVolume> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
        }
    }

    pub fn volume_get() -> Option<(u8, bool)> {
        let ep = endpoint()?;
        unsafe {
            let v = ep.GetMasterVolumeLevelScalar().ok()?;
            let m = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            Some(((v * 100.0).round() as u8, m))
        }
    }

    pub fn volume_set(p: u8) {
        if let Some(ep) = endpoint() {
            unsafe {
                let _ = ep.SetMasterVolumeLevelScalar(p.min(100) as f32 / 100.0, std::ptr::null());
                if p > 0 {
                    let _ = ep.SetMute(false, std::ptr::null());
                }
            }
        }
    }

    pub fn volume_mute(m: bool) {
        if let Some(ep) = endpoint() {
            unsafe {
                let _ = ep.SetMute(m, std::ptr::null());
            }
        }
    }

    // ---------- Windows-taster (Start, hurtiginnstillinger, varsler) ----------

    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() },
            },
        }
    }

    /// "start" = Start-menyen (med søk), "search" = Win+S, "quick" = Win+A, "notif" = Win+N.
    pub fn send_keys(combo: &str) {
        let extra = match combo {
            "tray" => Some(b'B'),
            "search" => Some(b'S'),
            "quick" => Some(b'A'),
            "notif" => Some(b'N'),
            "lang" => Some(b' '),
            _ => None,
        };
        let mut v = vec![key(VK_LWIN, false)];
        if let Some(c) = extra {
            v.push(key(VIRTUAL_KEY(c as u16), false));
            v.push(key(VIRTUAL_KEY(c as u16), true));
        }
        v.push(key(VK_LWIN, true));
        unsafe {
            SendInput(&v, std::mem::size_of::<INPUT>() as i32);
        }
    }

    // ---------- Språk (tastaturoppsett) ----------

    /// Språket til vinduet du skriver i nå, f.eks. "NOR" eller "ENG".
    pub fn input_lang() -> String {
        use windows::Win32::Globalization::{GetLocaleInfoEx, LCIDToLocaleName};
        use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
        unsafe {
            let fg = GetForegroundWindow();
            let tid = GetWindowThreadProcessId(fg, None);
            let hkl = GetKeyboardLayout(tid);
            let lcid = (hkl.0 as usize & 0xFFFF) as u32;
            let mut name = [0u16; 85];
            if LCIDToLocaleName(lcid, Some(&mut name), 0) == 0 {
                return String::new();
            }
            let mut ab = [0u16; 16];
            // LOCALE_SABBREVLANGNAME = 3 → "NOR", "ENU" …
            let n = GetLocaleInfoEx(PCWSTR(name.as_ptr()), 3, Some(&mut ab));
            if n <= 1 {
                return String::new();
            }
            let s = String::from_utf16_lossy(&ab[..(n - 1) as usize]).to_uppercase();
            // "ENU"/"ENG" → "ENG", "NOR"/"NON" → "NOR"
            match &s[..s.len().min(2)] {
                "EN" => "ENG".into(),
                "NO" => "NOR".into(),
                _ => s,
            }
        }
    }

    // ---------- Systemstatusfeltet (tray) uten oppgavelinja ----------
    // Windows har ikke noe vanlig API for å lese andres tray-ikoner. Vi bruker
    // UI Automation (samme som skjermlesere) til å finne knappene i feltet og
    // "trykke" på dem, uten å vise oppgavelinja.

    pub fn tray_buttons() -> Vec<(String, windows::Win32::UI::Accessibility::IUIAutomationElement)> {
        use windows::Win32::System::Variant::VARIANT;
        use windows::Win32::UI::Accessibility::*;
        let mut out = Vec::new();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let Ok(ua) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else {
                return out;
            };
            let id = VARIANT::from(windows::core::BSTR::from("NotifyItemIcon"));
            let cls = VARIANT::from(windows::core::BSTR::from("SystemTray.NormalButton"));
            let (Ok(c1), Ok(c2)) = (
                ua.CreatePropertyCondition(UIA_AutomationIdPropertyId, &id),
                ua.CreatePropertyCondition(UIA_ClassNamePropertyId, &cls),
            ) else {
                return out;
            };
            let Ok(cond) = ua.CreateOrCondition(&c1, &c2) else { return out };
            let mut roots: Vec<HWND> = Vec::new();
            if let Ok(t) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
                roots.push(t);
            }
            for cls in [w!("TopLevelWindowForOverflowXamlIsland"), w!("NotifyIconOverflowWindow")] {
                if let Ok(h) = FindWindowW(cls, PCWSTR::null()) {
                    roots.push(h);
                }
            }
            let mut seen = HashSet::new();
            for r in roots {
                let Ok(root) = ua.ElementFromHandle(r) else { continue };
                let Ok(arr) = root.FindAll(TreeScope_Descendants, &cond) else { continue };
                for i in 0..arr.Length().unwrap_or(0) {
                    let Ok(e) = arr.GetElement(i) else { continue };
                    let name = e.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                    let name = name.trim().to_string();
                    if name.is_empty() || !seen.insert(name.clone()) {
                        continue;
                    }
                    out.push((name, e));
                }
            }
        }
        out
    }

    /// Navnene på ikonene i systemstatusfeltet (det samme som står når du holder musa over).
    pub fn tray_list() -> Vec<String> {
        tray_buttons().into_iter().map(|(n, _)| n).collect()
    }

    /// "Klikker" på et tray-ikon (som et vanlig venstreklikk).
    pub fn tray_click(name: &str) -> bool {
        use windows::Win32::UI::Accessibility::*;
        for (n, e) in tray_buttons() {
            if n == name {
                unsafe {
                    if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                        return p.Invoke().is_ok();
                    }
                }
            }
        }
        false
    }

    /// Som tray_click, men med løs navnematch (tray-tipset kan ha ekstra tekst).
    pub fn tray_invoke(name: &str) -> bool {
        use windows::Win32::UI::Accessibility::*;
        let best = tray_buttons()
            .into_iter()
            .map(|(n, e)| (super::super::tray::name_match(&n, name), e))
            .filter(|(sc, _)| *sc >= 50)
            .max_by_key(|(sc, _)| *sc);
        let Some((_, e)) = best else { return false };
        unsafe {
            match e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                Ok(p) => p.Invoke().is_ok(),
                Err(_) => false,
            }
        }
    }

    // ---------- Skjul oppgavelinja helt ----------

    pub fn taskbars() -> Vec<HWND> {
        let mut v = Vec::new();
        if let Ok(t) = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) } {
            v.push(t);
        }
        let mut after = None;
        for _ in 0..8 {
            match find(None, after, w!("Shell_SecondaryTrayWnd")) {
                Some(h) => {
                    v.push(h);
                    after = Some(h);
                }
                None => break,
            }
        }
        v
    }

    /// Auto-skjul (så vinduer får hele skjermen) + skjul selve linja helt.
    pub fn set_taskbar_hidden(hide: bool) {
        set_taskbar_autohide(hide);
        for t in taskbars() {
            unsafe {
                let _ = ShowWindow(t, if hide { SW_HIDE } else { SW_SHOWNA });
            }
        }
    }

    /// Reserverer en stripe nederst på hovedskjermen til dokken (som oppgavelinja gjør),
    /// så maksimerte vinduer stopper over dokken. `height` i fysiske piksler.
    pub fn appbar_set(hwnd_raw: isize, height: i32) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let hwnd = HWND(hwnd_raw as _);
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: hwnd,
                uCallbackMessage: WM_USER + 77,
                ..Default::default()
            };
            SHAppBarMessage(ABM_NEW, &mut abd); // false hvis allerede registrert: greit
            let hm = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(hm, &mut mi).as_bool() {
                return;
            }
            let m = mi.rcMonitor;
            abd.uEdge = ABE_BOTTOM;
            abd.rc = RECT { left: m.left, right: m.right, top: m.bottom - height, bottom: m.bottom };
            SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            abd.rc.top = abd.rc.bottom - height;
            SHAppBarMessage(ABM_SETPOS, &mut abd);
        }
    }

    pub fn appbar_remove(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: HWND(hwnd_raw as _),
                ..Default::default()
            };
            SHAppBarMessage(ABM_REMOVE, &mut abd);
        }
    }

    /// Kalles jevnlig: Utforsker viser linja igjen av og til (f.eks. etter omstart).
    pub fn ensure_taskbar_hidden() {
        if tray_peek_active() {
            return;
        }
        for t in taskbars() {
            unsafe {
                if IsWindowVisible(t).as_bool() {
                    let _ = ShowWindow(t, SW_HIDE);
                }
            }
        }
    }

    /// Er Claude-skrivebordsappen åpen (et vanlig vindu, også minimert)?
    pub fn claude_open() -> bool {
        app_windows().iter().any(|w| w.exe.to_lowercase().ends_with("\\claude.exe"))
    }

    pub fn running(paths: &[String]) -> Vec<bool> {
        let wins = app_windows();
        paths
            .iter()
            .map(|p| {
                let k = key_of(p);
                wins.iter().any(|w| matches(&k, w))
            })
            .collect()
    }

    // ---------- Systemstatusfeltet (ikonene ved klokka, f.eks. BDO) ----------

    pub static PEEK_UNTIL: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

    /// Viser Windows-oppgavelinja et øyeblikk og åpner "Vis skjulte ikoner",
    /// så du kan klikke på ikonene der (f.eks. Black Desert). Skjules igjen etterpå.
    pub fn tray_peek() {
        *PEEK_UNTIL.lock().unwrap() = Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
        for t in taskbars() {
            unsafe {
                let _ = ShowWindow(t, SW_SHOWNA);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
        send_keys("tray");
        std::thread::sleep(std::time::Duration::from_millis(250));
        let ent = [key(VIRTUAL_KEY(0x0D), false), key(VIRTUAL_KEY(0x0D), true)];
        unsafe {
            SendInput(&ent, std::mem::size_of::<INPUT>() as i32);
        }
    }

    /// Skal oppgavelinja få være synlig nå (du bruker statusfeltet)?
    pub fn tray_peek_active() -> bool {
        let mut g = PEEK_UNTIL.lock().unwrap();
        let Some(until) = *g else { return false };
        let fg = unsafe { GetForegroundWindow() };
        let cls = class_name(fg);
        let in_tray = [
            "Shell_TrayWnd",
            "NotifyIconOverflowWindow",
            "TopLevelWindowForOverflowXamlIsland",
            "XamlExplorerHostIslandWindow",
            "#32768", // høyreklikkmeny fra et ikon
        ]
        .contains(&cls.as_str());
        if std::time::Instant::now() < until || in_tray {
            if in_tray {
                *g = Some(std::time::Instant::now() + std::time::Duration::from_secs(3));
            }
            return true;
        }
        *g = None;
        false
    }

    // ---------- Oppgavelinja ----------

    const ABS_AUTOHIDE: u32 = 0x1;

    /// Slår auto-skjul av oppgavelinja av/på (samme som i Windows-innstillingene).
    /// Returnerer true hvis noe ble endret.
    pub fn set_taskbar_autohide(on: bool) -> bool {
        unsafe {
            let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) else { return false };
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: tray,
                ..Default::default()
            };
            let state = SHAppBarMessage(ABM_GETSTATE, &mut abd) as u32;
            let is_on = state & ABS_AUTOHIDE != 0;
            if is_on == on {
                return false;
            }
            abd.lParam = LPARAM(if on { (state | ABS_AUTOHIDE) as isize } else { (state & !ABS_AUTOHIDE) as isize });
            SHAppBarMessage(ABM_SETSTATE, &mut abd);
            true
        }
    }

    // ---------- Fullskjerm (spill) ----------

    const SHELL: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow"];

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 64];
        let n = unsafe { GetClassNameW(hwnd, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    /// Er programmet i fokus i fullskjerm på hovedskjermen (spill, video i fullskjerm)?
    /// Maksimerte vinduer teller ikke.
    pub fn fullscreen_app_on_primary() -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_invalid() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if pid == GetCurrentProcessId() || SHELL.contains(&class_name(fg).as_str()) {
                return false;
            }
            // Windows' egen fullskjerm-sjekk fanger også «borderless fullscreen»-spill
            // (vindu uten ramme som dekker skjermen), som BDO.
            {
                use windows::Win32::UI::Shell::{
                    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
                };
                if let Ok(q) = SHQueryUserNotificationState() {
                    if q == QUNS_RUNNING_D3D_FULL_SCREEN || q == QUNS_BUSY || q == QUNS_PRESENTATION_MODE {
                        return true;
                    }
                }
            }
            // Vanlige maksimerte vinduer (med tittellinje) skal ikke skjule dokken.
            // Nettleser-fullskjerm (YouTube i Brave/Chrome) kan derimot stå som
            // "maksimert" uten tittellinje, og noen spill beholder stilbitene,
            // så det avgjørende er at vinduet dekker hele skjermen.
            let style = GetWindowLongPtrW(fg, GWL_STYLE) as u32;
            if IsZoomed(fg).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0 {
                return false;
            }
            let hm = MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(hm, &mut mi).as_bool() || mi.dwFlags & 1 == 0 {
                return false; // ikke hovedskjermen
            }
            let mut r = RECT::default();
            if GetWindowRect(fg, &mut r).is_err() {
                return false;
            }
            let m = mi.rcMonitor;
            r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
        }
    }

    /// Viser/skjuler dokken uten å ta fokus fra spillet.
    pub fn show_dock(hwnd_raw: isize, show: bool) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let hwnd = HWND(hwnd_raw as _);
            let visible = IsWindowVisible(hwnd).as_bool();
            if show && !visible {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            } else if !show && visible {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::store_ids;

    #[test]
    fn store_path_gives_versionless_ids() {
        let files = store_ids(r"c:\program files\windowsapps\files_4.4.0.0_x64__1y0xx7n9077q4\files.exe");
        assert_eq!(files[0], r"shell:AppsFolder\files_1y0xx7n9077q4!App");
        let claude = store_ids(r"C:\Program Files\WindowsApps\Claude_19.56994.1.0_x64__pzs8sxrjxfjjc\app\Claude.exe");
        assert_eq!(claude[1], r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude");
        assert!(store_ids(r"c:\program files (x86)\steam\steam.exe").is_empty());
    }
}
