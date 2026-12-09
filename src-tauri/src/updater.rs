//! Automatiske oppdateringer.
//!
//! Appen spør GitHub om det finnes en ny versjon ved oppstart og hvert 30. minutt.
//! Finnes det en, lastes den ned (signert, så bare våre egne versjoner godtas),
//! installeres stille, og appen starter på nytt av seg selv.

use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;

pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Vent litt etter oppstart, så alt annet rekker å starte først.
        tokio_sleep(Duration::from_secs(20)).await;
        loop {
            if let Err(e) = check(&app).await {
                crate::logfile::write(&format!("Oppdatering: {e}"));
            }
            tokio_sleep(Duration::from_secs(30 * 60)).await;
        }
    });
}

async fn tokio_sleep(d: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

async fn check(app: &AppHandle) -> Result<(), String> {
    let a = app.clone();
    let up = app
        .updater_builder()
        // Windows avslutter appen før installasjonen: rydd opp først
        // (få tilbake oppgavelinja, ikonene og vanlige vinduskanter).
        .on_before_exit(move || {
            crate::logfile::write("Oppdatering: installerer og starter på nytt");
            a.state::<crate::settings::SettingsState>().save_now();
            crate::modules::wallpaper::shutdown(&a);
            crate::modules::dock::shutdown(&a);
            crate::modules::borders::shutdown();
        })
        .build()
        .map_err(|e| e.to_string())?;
    let Some(update) = up.check().await.map_err(|e| e.to_string())? else {
        return Ok(());
    };
    crate::logfile::write(&format!("Oppdatering: laster ned versjon {}", update.version));
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    // (På Windows kommer vi ikke hit: installasjonen starter appen på nytt.)
    app.restart();
}
