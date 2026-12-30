//! Artex – hovedfil.
//!
//! Struktur:
//!   settings.rs        – lagring av innstillinger (JSON)
//!   panels.rs          – oppretter/viser/skjuler panelvinduer
//!   tray.rs            – tray-ikon og meny
//!   modules/music/     – musikkpanelets backend (Windows-medier + YouTube Music Desktop)
//!   modules/chat/      – AI-chat (Claude, OpenAI, Ollama)
//!   modules/wallpaper/ – animert bakgrunn bak skrivebordsikonene + bibliotek
//!   modules/dock/      – app-dokken nederst (med musikk/AI-knapper)

mod logfile;
mod modules;
mod panels;
mod shared_webview;
mod passthrough;
mod settings;
mod tray;
mod legacy_autostart;
mod updater;

use settings::SettingsState;
use tauri::Manager;
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

static SAFE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SAFE2: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Kalles når et vindu har lastet (dokken/et panel): oppstarten gikk bra.
pub fn startup_ok() {
    let flag = logfile::dir().join("oppstart-pagar");
    if flag.exists() && std::fs::remove_file(&flag).is_ok() {
        logfile::write("oppstart: vinduene lastet OK");
    }
}

/// Startet av Brave som YouTube Music-bro (native messaging)?
pub fn native_host_requested() -> bool {
    modules::music::native::requested()
}

/// Bare videresend meldinger mellom Brave-utvidelsen og appen som kjører, så avslutt.
pub fn native_host() {
    modules::music::native::run_host()
}

pub fn run() {
    logfile::init();
    // Sikker modus: lastet ikke vinduene forrige gang (krasj eller heng, f.eks. når
    // skjermkortet til Edge/WebView2 krasjer), start uten skjermkort og uten de nyeste
    // tilleggene til en ny versjon kommer. Da kan appen alltid oppdatere seg selv.
    {
        let ver = env!("CARGO_PKG_VERSION");
        let flag = logfile::dir().join("oppstart-pagar");
        let safe_file = logfile::dir().join("sikker-modus");
        // Innhold: "<versjon>:<nivå>". Nivå 1 = uten skjermkort og tillegg, 2 = også uten bakgrunn.
        let read = || {
            let t = std::fs::read_to_string(&safe_file).unwrap_or_default();
            let (v, l) = t.trim().split_once(':').unwrap_or((t.trim(), "1"));
            if v == ver { l.parse::<u8>().unwrap_or(1) } else { 0 }
        };
        let mut level = read();
        if flag.exists() {
            level = (level + 1).min(2);
            let _ = std::fs::write(&safe_file, format!("{ver}:{level}"));
        }
        let safe = level >= 1;
        SAFE.store(safe, std::sync::atomic::Ordering::SeqCst);
        SAFE2.store(level >= 2, std::sync::atomic::Ordering::SeqCst);
        let _ = std::fs::write(&flag, "");
        if safe {
            // Gjelder alle appens WebView2-vinduer (overstyrer valgene per vindu).
            std::env::set_var(
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                &format!("--disable-gpu {}", crate::shared_webview::ARGS),
            );
        }
    }
    tauri::Builder::default()
        // Starter du appen to ganger, vises bare musikkpanelet i den som kjører.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = panels::show_panel(app, "music");
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::Focused(false) = e {
                panels::note_blur(w.label());
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            logfile::write("oppstart: leser innstillinger");
            let state = SettingsState::load(&handle);
            modules::chat::providers::set_stt(&state.get().chat.stt);
            app.manage(state);
            app.manage(modules::music::MusicState::default());
            modules::music::bridge::start(app.handle().clone());
            app.manage(modules::chat::ChatState::default());
            app.manage(modules::wallpaper::WallpaperState::default());
            app.manage(modules::dock::DockState::default());
            // Må finnes før noe vindu lastes: chat/dokk spør Artex om status med en gang.
            app.manage(modules::jarvis::JarvisState::default());

            // Første gang: slå på "start med Windows".
            let st = app.state::<SettingsState>();
            // Ny versjon installert: slå alltid på «start med Windows» (Ruben vil ha det tvunget på).
            let ver = app.package_info().version.to_string();
            if !st.get().autostart_initialized || st.get().autostart_version != ver {
                let _ = app.autolaunch().enable();
                st.update(|s| {
                    s.autostart_initialized = true;
                    s.autostart_version = ver.clone();
                });
            }

            let safe = SAFE.load(std::sync::atomic::Ordering::SeqCst);
            if safe {
                logfile::write("SIKKER MODUS: en tidligere oppstart feilet. Uten skjermkort i appens vinduer, og uten boble, Artex, skjermsparer og lydvisualisering til neste versjon.");
            }

            logfile::write("oppstart: tray-ikon");
            tray::setup(&handle)?;
            logfile::write("oppstart: hurtigtaster");
            register_hotkeys(&handle);
            logfile::write("oppstart: paneler");
            panels::restore_panels(&handle);
            logfile::write("oppstart: bakgrunn");
            // Animert bakgrunn bak ikonene (egen tråd: skann bibliotek, pause, rotasjon).
            if !SAFE2.load(std::sync::atomic::Ordering::SeqCst) {
                modules::wallpaper::start(&handle);
            } else {
                logfile::write("SIKKER MODUS 2: hopper over den animerte bakgrunnen.");
            }
            // App-dokken på venstre side (erstatter skrivebordsikonene).
            logfile::write("oppstart: app-dokk");
            modules::dock::start(&handle);
            // Codex-arbeid i den lokale repo-mappen: commit, push og PR automatisk.
            modules::autogit::start(&handle);
            logfile::write("oppstart: røde vinduskanter");
            modules::borders::start(&handle);
            passthrough::start(&handle);
            updater::start(&handle);
            legacy_autostart::start();
            if !safe {
                modules::audioviz::start(&handle);
                logfile::write("oppstart: Artex");
                modules::jarvis::start(&handle);
                logfile::write("oppstart: skjermsparer");
                modules::screensaver::start(&handle);
                logfile::write("oppstart: fokusmodus");
                modules::focus::start(&handle);
            }
            // BDO-bosstider og koder (lett: én tråd, sjekker nettet hver 3. time).
            modules::bdo::start(&handle);
            logfile::watchdog(&handle);
            logfile::write("oppstart: ferdig");

            // Lagre flytting/størrelse på vinduer hvert 2. sekund ved behov.
            let h = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                h.state::<SettingsState>().save_if_dirty();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings::get_settings,
            settings::get_panel_settings,
            settings::save_panel_settings,
            panels::panel_collapse,
            panels::panel_bubbles_get,
            panels::panel_bubbles_set,
            panels::panel_inward_get,
            panels::panel_inward_set,
            settings::get_chat_settings,
            settings::save_chat_settings,
            panels::panel_hide,
            modules::music::music_get_state,
            modules::music::music_command,
            modules::music::music_list_sources,
            modules::music::music_playlists,
            modules::music::music_play_playlist,
            modules::music::music_playlist_add,
            modules::music::music_playlist_remove,
            modules::music::music_set_source,
            modules::music::music_bridge_status,
            modules::chat::chat_send,
            modules::chat::chat_cancel,
            modules::chat::chat_list_models,
            modules::chat::chat_key_status,
            modules::chat::chat_set_key,
            modules::chat::chat_delete_key,
            modules::chat::chat_history_load,
            modules::chat::chat_history_save,
            modules::wallpaper::wallpaper_library,
            modules::wallpaper::wallpaper_status,
            modules::wallpaper::wallpaper_view,
            modules::wallpaper::wallpaper_get_config,
            modules::wallpaper::wallpaper_save_config,
            modules::wallpaper::wallpaper_set,
            modules::wallpaper::wallpaper_next,
            modules::wallpaper::wallpaper_favorite,
            modules::wallpaper::wallpaper_toggle_pause,
            modules::wallpaper::wallpaper_save_thumb,
            modules::wallpaper::wallpaper_pick_folder,
            modules::wallpaper::wallpaper_open_folder,
            modules::wallpaper::wallpaper_create_folder,
            modules::wallpaper::studio::studio_generate,
            modules::wallpaper::studio::studio_open,
            modules::wallpaper::studio::studio_upscale,
            modules::wallpaper::studio::studio_categories,
            modules::wallpaper::studio::studio_save,
            modules::wallpaper::studio::studio_scene,
            modules::dock::dock_get,
            modules::dock::dock_popup_positioning_set,
            modules::dock::dock_scale_set,
            modules::dock::dock_hit_rect,
            modules::dock::dock_save_apps,
            modules::chat::chat_transcribe,
            modules::sysmon::sysmon_read,
            modules::bdo::bdo_get,
            modules::bdo::bdo_set,
            modules::bdo::bdo_used,
            modules::bdo::bdo_refresh,
            modules::bdo::bdo_copy,
            modules::bdo::bdo_alert_take,
            modules::bdo::bdo_alert_size,
            modules::bdo::bdo_fit,
            modules::bdo::bdo_alert_close,
            modules::bdo::bdo_alert_show,
            modules::bdo::bdo_test_alert,
            modules::borders::accent_get,
            modules::borders::accent_set,
            modules::borders::accent_auto_get,
            modules::borders::accent_auto_set,
            modules::borders::accent_auto_report,
            modules::borders::winaccent::win_accent_enabled,
            modules::borders::winaccent::win_accent_set_enabled,
            modules::chat::chat_open_url,
            modules::dispatch::dispatch_plan,
            modules::dispatch::dispatch_ask,
            modules::dispatch::dispatch_create,
            modules::dispatch::dispatch_list,
            modules::dispatch::dispatch_pr,
            modules::dispatch::dispatch_ai_review,
            modules::dispatch::dispatch_publish,
            modules::dispatch::dispatch_publish_status,
            modules::dispatch::dispatch_open_codex,
            modules::dispatch::dispatch_open_pr,
            modules::dispatch::dispatch_copy,
            modules::dispatch::dispatch_undo,
            modules::dispatch::dispatch_clear_stale,
            modules::autogit::dispatch_auto,
            modules::autogit::dispatch_auto_checkout,
            modules::autogit::dispatch_codex_run,
            modules::dock::dock_launch,
            modules::dock::dock_focus,
            modules::dock::dock_force_end,
            modules::dock::dock_to_tray,
            modules::dock::dock_parked,
            modules::dock::dock_unpark,
            modules::dock::dock_pin,
            modules::dock::dock_tray,
            modules::dock::dock_tray_list,
            modules::dock::dock_tray_click,
            modules::dock::dock_lang,
            modules::dock::dock_open_location,
            modules::dock::dock_icon,
            modules::dock::dock_add_apps,
            modules::dock::dock_import_desktop,
            modules::dock::dock_set_hide_icons,
            modules::dock::dock_toggle_panel,
            modules::dock::dock_set_hide_taskbar,
            modules::dock::dock_set_width,
            modules::dock::dock_volpop,
            modules::dock::dock_running,
            modules::dock::preview::dock_preview,
            modules::dock::preview::dock_preview_view,
            modules::dock::preview::dock_preview_ready,
            modules::dock::preview::dock_preview_pick,
            modules::dock::preview::dock_preview_hide,
            modules::dock::dock_import_taskbar,
            modules::dock::dock_volume,
            modules::dock::dock_keys,
            modules::dock::start::start_toggle,
            modules::dock::start::start_hide,
            modules::dock::start::start_apps,
            modules::dock::start::start_pick_file,
            modules::dock::start::start_user,
            modules::dock::start::start_power,
            modules::dock::start::start_windows_search,
            modules::dock::start::start_win_key_get,
            modules::dock::start::start_win_key_set,
            modules::dock::start::start_remap_get,
            modules::dock::start::open_log,
            modules::dock::start::start_remap_set,
            modules::dock::dock_quit,
            modules::borders::borders_get,
            modules::borders::borders_set,
            modules::dock::dock_hide,
            modules::dock::app_icon_png,
            modules::lockscreen::lockscreen_enabled,
            modules::lockscreen::lockscreen_set_enabled,
            modules::focus::focus_enabled,
            modules::focus::widgets_lock_get,
            modules::focus::widgets_lock_set,
            modules::focus::focus_set_enabled,
            modules::lockscreen::lockscreen_set,
            modules::dock::dock_tray_items,
            modules::dock::dock_tray_activate,
            modules::dock::dock_tray_flyout,
            modules::dock::tray_flyout_place,
            modules::dock::dock_boost_flyout,
            modules::dock::boost_flyout_place,
            modules::dock::dock_mixer_get,
            modules::dock::dock_mixer_set,
            modules::boost::boost_get,
            modules::boost::boost_set,
            modules::boost::boost_grant,
            modules::boost::boost_open,
            modules::jarvis::jarvis_get,
            modules::jarvis::jarvis_set_enabled,
            modules::jarvis::jarvis_status,
            modules::screensaver::screensaver_get,
            modules::screensaver::screensaver_set,
            modules::screensaver::screensaver_set_display_off,
            modules::screensaver::screensaver_show,
            modules::screensaver::screensaver_stop,
            modules::screensaver::screensaver_playlist,
        ])
        .build(tauri::generate_context!())
        .expect("Klarte ikke å starte Artex")
        .run(|_app, event| match event {
            // Appen skal leve i tray selv om ingen vinduer er åpne (f.eks. når
            // bakgrunnen slås av eller Utforsker starter på nytt). Bare "Avslutt"
            // i menyen (som gir en exit-kode) avslutter.
            tauri::RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            // Uansett hvordan appen avsluttes: vis Windows sin vanlige bakgrunn igjen.
            tauri::RunEvent::Exit => {
                modules::dock::shutdown(_app);
                modules::borders::shutdown();
                modules::wallpaper::desktop::refresh_desktop();
            }
            _ => {}
        });
}

fn register_hotkeys(app: &tauri::AppHandle) {
    let hk = app.state::<SettingsState>().get().hotkeys;
    let gs = app.global_shortcut();
    for (keys, label) in [
        (hk.toggle_music, "music"),
        (hk.toggle_chat, "chat"),
        (hk.toggle_wallpapers, "wallpapers"),
        (hk.toggle_claude, "claude"),
        (hk.toggle_sysmon, "sysmon"),
    ] {
        let res = gs.on_shortcut(keys.as_str(), move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let _ = panels::toggle_panel(app, label);
            }
        });
        if let Err(e) = res {
            log::warn!("Kunne ikke registrere hurtigtast {keys}: {e}");
        }
    }
    if !hk.toggle_panel_bubbles.trim().is_empty() {
        let keys = hk.toggle_panel_bubbles.clone();
        let res = gs.on_shortcut(keys.as_str(), move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let on = !app.state::<SettingsState>().get().panel_bubbles;
                panels::set_bubbles(app, on);
            }
        });
        if let Err(e) = res {
            log::warn!("Kunne ikke registrere hurtigtast {keys}: {e}");
        }
    }
    // Hold inne = snakk til Artex (uten vekkeord), slipp = utfør.
    if !hk.voice.trim().is_empty() {
        let keys = hk.voice.clone();
        let res = gs.on_shortcut(keys.as_str(), move |app, _shortcut, event| {
            modules::jarvis::push_to_talk(app, event.state == ShortcutState::Pressed);
        });
        if let Err(e) = res {
            log::warn!("Kunne ikke registrere hurtigtast {keys}: {e}");
        }
    }
}
