//! Automatiske oppdateringer.
//!
//! Appen spør GitHub om det finnes en ny versjon ved oppstart og hvert 30. minutt.
//! Finnes det en, lastes den ned (signert, så bare våre egne versjoner godtas),
//! installeres stille, og appen starter på nytt av seg selv.
//!
//! Installasjonen lukker appen. Derfor venter den mens et spill er i fokus (og litt til,
//! så en rask Alt+Tab ikke teller) og mens Codex jobber i bakgrunnen.

use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;

/// Så lenge må du ha vært ute av spillet før en oppdatering installeres.
const AFTER_GAME: Duration = Duration::from_secs(2 * 60);
/// Så ofte sjekkes det om ventingen er over (leser bare noen variabler).
const HOLD_POLL: Duration = Duration::from_secs(15);

/// Hvorfor en oppdatering må vente akkurat nå, eller None.
fn hold_reason() -> Option<&'static str> {
    if crate::modules::focus::game_within(AFTER_GAME) {
        Some("spill i fokus")
    } else if crate::modules::autogit::job_active() {
        Some("Codex jobber")
    } else {
        None
    }
}

/// Venter til ingenting er i veien. Gir true hvis den måtte vente.
async fn wait_until_free(version: &str) -> bool {
    let mut last = None;
    while let Some(why) = hold_reason() {
        if last != Some(why) {
            crate::logfile::write(&format!("Oppdatering: versjon {version} venter ({why})"));
            last = Some(why);
        }
        tokio_sleep(HOLD_POLL).await;
    }
    last.is_some()
}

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
    loop {
        let Some(update) = up.check().await.map_err(|e| e.to_string())? else {
            return Ok(());
        };
        // Ventet vi, kan det ha kommet en nyere versjon (eller en angring): spør på nytt.
        if wait_until_free(&update.version).await {
            continue;
        }
        crate::logfile::write(&format!("Oppdatering: laster ned versjon {}", update.version));
        let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
        // Startet du et spill mens den lastet ned?
        if wait_until_free(&update.version).await {
            continue;
        }
        update.install(bytes).map_err(|e| e.to_string())?;
        break;
    }
    // (På Windows kommer vi ikke hit: installasjonen starter appen på nytt.)
    app.restart();
}
