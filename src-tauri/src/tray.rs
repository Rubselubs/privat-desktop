//! Ikonet nede ved klokka (system tray) med meny.

use crate::panels;
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};
use tauri_plugin_autostart::ManagerExt;

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let music = MenuItem::with_id(app, "toggle_music", "Vis/skjul musikk", true, None::<&str>)?;
    let chat = MenuItem::with_id(app, "toggle_chat", "Vis/skjul AI-chat", true, None::<&str>)?;
    let claude = MenuItem::with_id(app, "toggle_claude", "Vis/skjul Claude.ai (Ctrl+Alt+A)", true, None::<&str>)?;
    let sysmon = MenuItem::with_id(app, "toggle_sysmon", "Vis/skjul systemmåler (Ctrl+Alt+S)", true, None::<&str>)?;
    let sep0 = PredefinedMenuItem::separator(app)?;
    let wp_lib = MenuItem::with_id(app, "wp_library", "Bakgrunner (bibliotek og innstillinger)", true, None::<&str>)?;
    let wp_next = MenuItem::with_id(app, "wp_next", "Neste bakgrunn", true, None::<&str>)?;
    let wp_pause = MenuItem::with_id(app, "wp_pause", "Pause/fortsett bakgrunn", true, None::<&str>)?;
    let wp_on = app
        .state::<crate::settings::SettingsState>()
        .get()
        .wallpaper
        .enabled;
    let wp_enabled = CheckMenuItem::with_id(app, "wp_enabled", "Animert bakgrunn på", true, wp_on, None::<&str>)?;
    let dock_on = crate::modules::dock::is_enabled(app);
    let dock = CheckMenuItem::with_id(app, "dock", "App-dokk nederst", true, dock_on, None::<&str>)?;
    let borders_on = crate::modules::borders::is_enabled(app);
    let borders = CheckMenuItem::with_id(app, "borders", "Røde vinduskanter (Jarvis)", true, borders_on, None::<&str>)?;
    let autostart_on = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Start når Windows starter",
        true,
        autostart_on,
        None::<&str>,
    )?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Avslutt", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&music, &chat, &claude, &sysmon, &dock, &borders, &sep0, &wp_lib, &wp_next, &wp_pause, &wp_enabled, &sep, &autostart, &sep2, &quit],
    )?;

    let autostart_item = autostart.clone();
    let wp_enabled_item = wp_enabled.clone();
    let dock_item = dock.clone();
    let borders_item = borders.clone();
    {
        let b = borders.clone();
        use tauri::Listener;
        app.listen("borders-enabled", move |e| {
            let _ = b.set_checked(e.payload() == "true");
        });
    }
    // Hold avkrysningen i takt når dokken skjules fra selve dokken.
    {
        let d = dock.clone();
        use tauri::Listener;
        app.listen("dock-enabled", move |e| {
            let _ = d.set_checked(e.payload() == "true");
        });
    }
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Privat Desktop")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "toggle_music" => {
                let _ = panels::toggle_panel(app, "music");
            }
            "toggle_chat" => {
                let _ = panels::toggle_panel(app, "chat");
            }
            "toggle_sysmon" => {
                let _ = panels::toggle_panel(app, "sysmon");
            }
            "toggle_claude" => {
                let a = app.clone();
                std::thread::spawn(move || {
                    let _ = panels::toggle_panel(&a, "claude");
                });
            }
            "wp_library" => {
                let _ = panels::toggle_panel(app, "wallpapers");
            }
            "wp_next" => crate::modules::wallpaper::next_from_tray(app),
            "borders" => {
                let on = !crate::modules::borders::is_enabled(app);
                crate::modules::borders::set_enabled(app, on);
                let _ = borders_item.set_checked(on);
            }
            "dock" => {
                let on = !crate::modules::dock::is_enabled(app);
                let _ = dock_item.set_checked(on);
                let a = app.clone();
                std::thread::spawn(move || crate::modules::dock::set_enabled(&a, on));
            }
            "wp_pause" => {
                crate::modules::wallpaper::toggle_pause(app);
            }
            "wp_enabled" => {
                let on = !app
                    .state::<crate::settings::SettingsState>()
                    .get()
                    .wallpaper
                    .enabled;
                crate::modules::wallpaper::set_enabled(app, on);
                let _ = wp_enabled_item.set_checked(on);
            }
            "autostart" => {
                let al = app.autolaunch();
                let enabled = al.is_enabled().unwrap_or(false);
                let _ = if enabled { al.disable() } else { al.enable() };
                let _ = autostart_item.set_checked(al.is_enabled().unwrap_or(false));
            }
            "quit" => {
                app.state::<crate::settings::SettingsState>().save_now();
                // Fjern bakgrunnen og vis Windows sin vanlige bakgrunn igjen.
                crate::modules::wallpaper::shutdown(app);
                crate::modules::dock::shutdown(app);
                crate::modules::borders::shutdown();
                app.exit(0);
            }
            _ => {}
        })
        // Venstreklikk på ikonet = vis/skjul musikkpanelet.
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = panels::toggle_panel(tray.app_handle(), "music");
            }
        })
        .build(app)?;
    Ok(())
}
