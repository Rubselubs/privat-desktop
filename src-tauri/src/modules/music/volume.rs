//! Volum via Windows sin lydmikser.
//!
//! Medie-kontrollene i Windows kan ikke styre volum, så vi justerer
//! volumet til selve appen (f.eks. bare Chrome), akkurat som i
//! Windows sin "Volummikser". Spillet ditt blir ikke påvirket.
//! Finner vi ikke appen, brukes hovedvolumet i Windows.

/// Hvilke .exe-filer hører til en medie-app-ID?
#[allow(dead_code)]
fn exe_candidates(app_id: &str) -> Vec<String> {
    let l = app_id.to_lowercase();
    let map = [
        ("chrome", "chrome.exe"),
        ("msedge", "msedge.exe"),
        ("firefox", "firefox.exe"),
        ("308046b0af4a39cb", "firefox.exe"),
        ("opera", "opera.exe"),
        ("brave", "brave.exe"),
        ("vivaldi", "vivaldi.exe"),
        ("spotify", "spotify.exe"),
        ("ytmd", "youtube music desktop app.exe"),
        ("youtube", "youtube music desktop app.exe"),
    ];
    let mut out: Vec<String> = map
        .iter()
        .filter(|(k, _)| l.contains(k))
        .map(|(_, v)| v.to_string())
        .collect();
    let base = l.rsplit(['\\', '/']).next().unwrap_or(&l).to_string();
    if base.ends_with(".exe") {
        out.push(base);
    }
    out
}

#[cfg(windows)]
mod imp {
    use super::exe_candidates;
    use windows::core::{Interface, PWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
        IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    fn device() -> windows::core::Result<IMMDevice> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            en.GetDefaultAudioEndpoint(eRender, eConsole)
        }
    }

    fn process_exe(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            ok.ok()?;
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            Some(path.rsplit('\\').next().unwrap_or(&path).to_lowercase())
        }
    }

    /// Alle lydøkter som tilhører appen.
    fn app_volumes(app_id: &str) -> Vec<ISimpleAudioVolume> {
        let exes = exe_candidates(app_id);
        if exes.is_empty() {
            return vec![];
        }
        let mut out = Vec::new();
        unsafe {
            let Ok(dev) = device() else { return out };
            let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { return out };
            let Ok(list) = mgr.GetSessionEnumerator() else { return out };
            let count = list.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(ctl) = list.GetSession(i) else { continue };
                let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                let Ok(pid) = ctl2.GetProcessId() else { continue };
                let Some(exe) = process_exe(pid) else { continue };
                if exes.iter().any(|e| *e == exe) {
                    if let Ok(v) = ctl.cast::<ISimpleAudioVolume>() {
                        out.push(v);
                    }
                }
            }
        }
        out
    }

    fn master() -> windows::core::Result<IAudioEndpointVolume> {
        unsafe { device()?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
    }

    /// Returnerer (volum 0–100, "app" eller "system").
    pub fn get(app_id: &str) -> Option<(u8, &'static str)> {
        unsafe {
            if let Some(v) = app_volumes(app_id).first() {
                if let Ok(level) = v.GetMasterVolume() {
                    return Some(((level * 100.0).round() as u8, "app"));
                }
            }
            let level = master().ok()?.GetMasterVolumeLevelScalar().ok()?;
            Some(((level * 100.0).round() as u8, "system"))
        }
    }

    pub fn set(app_id: &str, percent: u8) -> Result<(), String> {
        let level = percent.min(100) as f32 / 100.0;
        unsafe {
            let vols = app_volumes(app_id);
            if !vols.is_empty() {
                for v in vols {
                    let _ = v.SetMasterVolume(level, std::ptr::null());
                }
                return Ok(());
            }
            master()
                .and_then(|m| m.SetMasterVolumeLevelScalar(level, std::ptr::null()))
                .map_err(|e| e.to_string())
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn get(_app_id: &str) -> Option<(u8, &'static str)> {
        None
    }
    pub fn set(_app_id: &str, _percent: u8) -> Result<(), String> {
        Err("Volum er bare tilgjengelig på Windows".into())
    }
}

pub use imp::*;
