//! Hold inne Ctrl = klikk gjennom panelene (musikk, chat, Claude) og dokken.
//! Klikkene går da til vinduet/spillet under. Panelene dempes litt så du ser det.
//! Vi spør bare Windows om Ctrl er nede (ingen tastatur-hooks).

use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const LABELS: &[&str] = &["music", "chat", "claude", "dock", "sysmon", "bdo"];

#[cfg(windows)]
fn ctrl_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    // Bare Ctrl alene: Ctrl+Alt (hurtigtaster, f.eks. hold-for-tale) skal ikke dimme panelene.
    let down = |k: u16| unsafe { (GetAsyncKeyState(k as i32) as u16 & 0x8000) != 0 };
    down(VK_CONTROL.0) && !down(VK_MENU.0) && !down(VK_SHIFT.0)
}
#[cfg(not(windows))]
fn ctrl_down() -> bool {
    false
}

pub fn start(app: &AppHandle) {
    let h = app.clone();
    std::thread::spawn(move || {
        let mut on = false;
        loop {
            std::thread::sleep(Duration::from_millis(40));
            let down = ctrl_down();
            if down == on {
                continue;
            }
            on = down;
            for l in LABELS {
                // Krympet til sirkel: Ctrl+klikk skal treffe sirkelen (musikk: åpne panelet).
                if on && crate::panels::is_collapsed(l) {
                    continue;
                }
                if let Some(w) = h.get_webview_window(l) {
                    let _ = w.set_ignore_cursor_events(on);
                }
            }
            let _ = h.emit("ctrl-through", on);
        }
    });
}
