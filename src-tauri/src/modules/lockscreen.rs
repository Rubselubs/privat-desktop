//! Låseskjermen (og PIN-/innloggingsskjermen, som viser samme bilde uskarpt bak
//! PIN-feltet) i Jarvis-stil: bakgrunnsvinduet tegner det som vises nå med en
//! Jarvis-ramme i din farge og sender bildet hit. Vi setter det som låseskjermbilde
//! med Windows sitt eget API (samme som Innstillinger → Tilpassing → Låseskjerm → Bilde).
//! PIN-feltet, klokka og knappene der kan ikke endres av apper.

use crate::settings::SettingsState;
use tauri::{AppHandle, Emitter, Manager};

#[tauri::command]
pub fn lockscreen_enabled(app: AppHandle) -> bool {
    !app.state::<SettingsState>().get().lockscreen_off
}

#[tauri::command]
pub async fn lockscreen_set_enabled(app: AppHandle, on: bool) {
    app.state::<SettingsState>().update(|s| s.lockscreen_off = !on);
    // Be bakgrunnen lage et nytt bilde med en gang.
    let _ = app.emit("lockscreen-enabled", on);
}

/// Bilde (data-URL, JPEG eller PNG) fra bakgrunnsvinduet → låseskjermbilde.
#[tauri::command]
pub async fn lockscreen_set(app: AppHandle, image: String) -> Result<(), String> {
    if app.state::<SettingsState>().get().lockscreen_off {
        return Ok(());
    }
    use base64::Engine;
    let (head, data) = image.split_once(',').unwrap_or(("", image.as_str()));
    let ext = if head.contains("png") { "png" } else { "jpg" };
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())?;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let _ = std::fs::create_dir_all(&dir);
    // Bytt mellom to filnavn, ellers kan Windows tro at bildet ikke er endret.
    static FLIP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let f = FLIP.fetch_xor(true, std::sync::atomic::Ordering::SeqCst);
    let path = dir.join(format!("laaseskjerm-{}.{ext}", if f { "a" } else { "b" }));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || imp::set(&path)).await.map_err(|e| e.to_string())?
}

#[cfg(windows)]
mod imp {
    use windows::core::{Interface, HSTRING};
    use windows::Storage::{IStorageFile, StorageFile};
    use windows::System::UserProfile::LockScreen;

    pub fn set(path: &std::path::Path) -> Result<(), String> {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let r = (|| -> windows::core::Result<()> {
            let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.to_string_lossy().as_ref()))?.get()?;
            LockScreen::SetImageFileAsync(&f.cast::<IStorageFile>()?)?.get()?;
            Ok(())
        })();
        r.map_err(|e| {
            let m = format!("Låseskjerm: {} (0x{:08X})", e.message(), e.code().0 as u32);
            crate::logfile::write(&m);
            m
        })
    }
}
#[cfg(not(windows))]
mod imp {
    pub fn set(_p: &std::path::Path) -> Result<(), String> {
        Ok(())
    }
}
