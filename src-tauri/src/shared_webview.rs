//! Alle våre vinduer deler ÉN WebView2-mappe og de samme innstillingene.
//! Hver egen mappe starter en hel nettleser (5–8 prosesser og flere hundre MB),
//! så dette holder Privat Desktop liten. (WebView2 krever like innstillinger
//! for vinduer som deler mappe.) Claude-panelet har sin egen mappe med vilje.

use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub const ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion \
     --autoplay-policy=no-user-gesture-required";

pub fn dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("wallpaper-webview")
}

