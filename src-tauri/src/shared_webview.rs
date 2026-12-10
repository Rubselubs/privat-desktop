//! Alle våre vinduer deler ÉN WebView2-mappe og de samme innstillingene.
//! Hver egen mappe starter en hel nettleser (5–8 prosesser og flere hundre MB),
//! så dette holder Privat Desktop liten. (WebView2 krever like innstillinger
//! for vinduer som deler mappe.) Claude-panelet har sin egen mappe med vilje.

use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// --process-per-site: alle våre vinduer (samme «nettsted») deler én renderer-prosess
/// i stedet for én hver. SpareRenderer…: ikke hold en ekstra tom prosess klar.
pub const ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion,SpareRendererForSitePerProcess \
     --autoplay-policy=no-user-gesture-required --process-per-site";

/// Skjult/pauset vindu: be WebView2 bruke minst mulig minne (frigjør cacher o.l.).
pub fn set_low_memory(win: &tauri::WebviewWindow, low: bool) {
    #[cfg(windows)]
    {
        let _ = win.with_webview(move |wv| unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
            };
            use windows_core_62::Interface;
            if let Ok(core) = wv.controller().CoreWebView2() {
                if let Ok(c) = core.cast::<ICoreWebView2_19>() {
                    let _ = c.SetMemoryUsageTargetLevel(if low {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                    } else {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                    });
                }
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (win, low);
}

pub fn dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("wallpaper-webview")
}

