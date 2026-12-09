//! Samtalehistorikk: `%APPDATA%\com.privatdesktop.app\chat_history.json`.
//! Chatvinduet bestemmer innholdet (faner og meldinger); her bare leser og
//! skriver vi fila trygt.

use std::path::PathBuf;
use tauri::{AppHandle, Manager};

fn path(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&dir);
    dir.join("chat_history.json")
}

pub fn load(app: &AppHandle) -> serde_json::Value {
    std::fs::read_to_string(path(app))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null)
}

pub fn save(app: &AppHandle, data: &serde_json::Value) -> Result<(), String> {
    let p = path(app);
    let json = serde_json::to_string(data).map_err(|e| e.to_string())?;
    // Skriv til en midlertidig fil først, så historikken aldri blir halvskrevet.
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}
