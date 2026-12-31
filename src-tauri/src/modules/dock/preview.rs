//! Hover on an app in the dock that has two or more windows open: a small window above the icon
//! shows a live picture of each one, and a click brings that window forward.
//!
//! The pictures are DWM thumbnails, the same ones the Windows taskbar uses: Windows draws them
//! straight into our window, so nothing is captured and nothing touches the other program.
//! `preview.html` leaves a clear hole where each picture goes, so it does not matter whether
//! Windows draws it above or below the web page.
//!
//! Order: `dock_preview` finds the windows and works out the layout → `preview.html` draws it and
//! calls `dock_preview_ready` → the window is placed and shown. That way an old frame never shows.

use super::{dock_work_area, popup_position, win, DockState, LABEL};
use crate::settings::SettingsState;
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const PREVIEW: &str = "winpreview";
// Layout in logical pixels. preview.html gets finished rects and knows none of these.
const PAD: i32 = 10;
const GAP: i32 = 8;
const CARD_W: i32 = 212;
const TITLE_H: i32 = 28;
const INSET: i32 = 6;
const PIC_H: i32 = 114;
const CARD_H: i32 = TITLE_H + PIC_H + INSET;
const MAX_COLS: i32 = 6;
const MAX_WINDOWS: usize = 12;

/// x, y, width, height.
type Rect = [i32; 4];

#[derive(Clone, Serialize)]
pub struct Card {
    hwnd: isize,
    title: String,
    minimized: bool,
    rect: Rect,
    /// Where the live picture goes. None = Windows has no usable picture: show the app icon.
    pic: Option<Rect>,
}

#[derive(Clone, Serialize)]
pub struct View {
    gen: u32,
    w: i32,
    h: i32,
    icon: Option<String>,
    cards: Vec<Card>,
}

struct Open {
    view: View,
    /// DWM thumbnail per card (0 = none).
    thumbs: Vec<isize>,
    /// Icon in the dock, physical pixels: centre x, top, width, height.
    anchor: (i32, i32, i32, i32),
    scale: f64,
}

static CUR: Mutex<Option<Open>> = Mutex::new(None);
/// Newest request wins; closing also counts as one.
static REQ: AtomicU32 = AtomicU32::new(0);

fn hwnd_of(w: &WebviewWindow) -> isize {
    #[cfg(windows)]
    {
        w.hwnd().map(|h| h.0 as isize).unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        let _ = w;
        0
    }
}

fn drop_thumbs(o: Option<Open>) {
    for t in o.into_iter().flat_map(|o| o.thumbs) {
        win::thumb_remove(t);
    }
}

/// Closes the preview. Sleeps for a moment, so never call it on the main thread.
fn close(app: &AppHandle) {
    REQ.fetch_add(1, Ordering::Relaxed);
    {
        // Told while the lock is held, so the page can't get this after the next preview-open.
        let mut cur = CUR.lock().unwrap();
        if cur.is_none() {
            return;
        }
        drop_thumbs(cur.take());
        let _ = app.emit("preview-close", ());
    }
    let Some(w) = app.get_webview_window(PREVIEW) else { return };
    let hwnd = hwnd_of(&w);
    // Let the page empty itself first, or its last frame flashes the next time it opens.
    std::thread::sleep(Duration::from_millis(60));
    let cur = CUR.lock().unwrap();
    if cur.is_none() {
        // Shown with raw ShowWindow (no focus), so it must be hidden the same way.
        win::show_dock(hwnd, false);
    }
}

fn window(app: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(w) = app.get_webview_window(PREVIEW) {
        return Ok(w);
    }
    WebviewWindowBuilder::new(app, PREVIEW, WebviewUrl::App("dock/preview.html".into()))
        .title("Window previews")
        .data_directory(crate::shared_webview::dir(app))
        .additional_browser_args(crate::shared_webview::ARGS)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .inner_size(CARD_W as f64, CARD_H as f64)
        .build()
        .map_err(|e| e.to_string())
}

/// Largest size with the window's own shape that fits the picture area, centred in it.
fn fit(src: (i32, i32), area: Rect) -> Rect {
    let [x, y, w, h] = area;
    let k = (w as f64 / src.0 as f64).min(h as f64 / src.1 as f64);
    let fw = ((src.0 as f64 * k).round() as i32).clamp(1, w);
    let fh = ((src.1 as f64 * k).round() as i32).clamp(1, h);
    [x + (w - fw) / 2, y + (h - fh) / 2, fw, fh]
}

/// Number of columns and the size of the whole box, for `n` windows and this much width.
fn grid(n: i32, avail: i32) -> (i32, i32, i32) {
    let room = ((avail - 2 * PAD + GAP) / (CARD_W + GAP)).clamp(1, MAX_COLS);
    let cols = n.clamp(1, room);
    let rows = (n + cols - 1) / cols;
    (cols, 2 * PAD + cols * (CARD_W + GAP) - GAP, 2 * PAD + rows * (CARD_H + GAP) - GAP)
}

fn cursor_in(app: &AppHandle, l: i32, t: i32, r: i32, b: i32) -> bool {
    app.cursor_position().map(|c| {
        let (x, y) = (c.x as i32, c.y as i32);
        x >= l && x <= r && y >= t && y <= b
    }).unwrap_or(false)
}

fn on_anchor(app: &AppHandle, a: (i32, i32, i32, i32)) -> bool {
    cursor_in(app, a.0 - a.2 / 2, a.1, a.0 - a.2 / 2 + a.2, a.1 + a.3)
}

/// The mouse rests on a dock app. Opens the preview if it has two or more windows, otherwise
/// closes one that is open for another app. `hwnd` is set for apps that are not pinned.
#[tauri::command]
pub async fn dock_preview(
    app: AppHandle,
    path: String,
    hwnd: Option<isize>,
    icon: Option<String>,
    x: f64,
    y: f64,
    anchor_width: f64,
    anchor_height: f64,
) -> Result<bool, String> {
    let req = REQ.fetch_add(1, Ordering::Relaxed) + 1;
    let mut wins = tauri::async_runtime::spawn_blocking(move || win::app_instances(&path, hwnd.unwrap_or(0)))
        .await
        .map_err(|e| e.to_string())?;
    wins.truncate(MAX_WINDOWS);

    let dock = app.get_webview_window(LABEL).ok_or("no dock")?;
    let pos = dock.outer_position().map_err(|e| e.to_string())?;
    let scale = dock.scale_factor().unwrap_or(1.0);
    let px = |v: f64| (v * scale).round() as i32;
    let anchor = (pos.x + px(x), pos.y + px(y), px(anchor_width), px(anchor_height));
    if REQ.load(Ordering::Relaxed) != req {
        return Ok(false);
    }
    if wins.len() < 2 || !on_anchor(&app, anchor) || app.state::<DockState>().hidden_for_fullscreen.load(Ordering::Relaxed) {
        let a = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || close(&a)).await;
        return Ok(false);
    }
    let same = |o: &Open| o.view.cards.len() == wins.len() && o.view.cards.iter().zip(&wins).all(|(c, w)| c.hwnd == w.0 && c.minimized == w.2);
    if CUR.lock().unwrap().as_ref().is_some_and(same) {
        return Ok(true); // back on the icon from the preview: leave it as it is
    }

    let popup = window(&app)?;
    let dest = hwnd_of(&popup);
    let avail = dock_work_area(&app).map(|(l, _, r, _)| ((r - l) as f64 / scale) as i32).unwrap_or(1200);
    let (cols, w, h) = grid(wins.len() as i32, avail - 16);
    let mut thumbs = Vec::new();
    let mut cards = Vec::new();
    for (i, (hwnd, title, minimized)) in wins.into_iter().enumerate() {
        let i = i as i32;
        let (cx, cy) = (PAD + (i % cols) * (CARD_W + GAP), PAD + (i / cols) * (CARD_H + GAP));
        let area = [cx + INSET, cy + TITLE_H, CARD_W - 2 * INSET, PIC_H];
        let thumb = win::thumb_add(dest, hwnd);
        thumbs.push(thumb.map_or(0, |t| t.0));
        cards.push(Card { hwnd, title, minimized, rect: [cx, cy, CARD_W, CARD_H], pic: thumb.map(|t| fit(t.1, area)) });
    }
    let new = Open { view: View { gen: req, w, h, icon, cards }, thumbs, anchor, scale };
    {
        let mut cur = CUR.lock().unwrap();
        if REQ.load(Ordering::Relaxed) != req {
            drop(cur);
            drop_thumbs(Some(new));
            return Ok(false);
        }
        drop_thumbs(cur.replace(new));
    }
    // A page that is still loading asks for the view itself when it is ready.
    let _ = popup.emit("preview-open", ());
    watch(app, req);
    Ok(true)
}

/// What the preview should show now.
#[tauri::command]
pub async fn dock_preview_view() -> Option<View> {
    CUR.lock().unwrap().as_ref().map(|o| o.view.clone())
}

/// preview.html has drawn view `gen`: put the window in place, add the pictures and show it.
#[tauri::command]
pub async fn dock_preview_ready(app: AppHandle, gen: u32) -> Result<(), String> {
    let popup = app.get_webview_window(PREVIEW).ok_or("no preview")?;
    let hwnd = hwnd_of(&popup);
    let bounds = dock_work_area(&app);
    let s = app.state::<SettingsState>().get().dock;
    let place = |o: &Open| {
        let size = ((o.view.w as f64 * o.scale).round() as i32, (o.view.h as f64 * o.scale).round() as i32);
        (popup_position(o.anchor, size, bounds, &s.popup_direction, s.smart_popup_positioning, o.scale), size)
    };
    let Some((at, size)) = CUR.lock().unwrap().as_ref().filter(|o| o.view.gen == gen).map(place) else { return Ok(()) };
    let _ = popup.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
    let _ = popup.set_position(PhysicalPosition::new(at.0, at.1));
    let cur = CUR.lock().unwrap();
    let Some(o) = cur.as_ref().filter(|o| o.view.gen == gen) else { return Ok(()) };
    for (t, c) in o.thumbs.iter().zip(&o.view.cards) {
        if let Some(p) = c.pic {
            let f = |v: i32| (v as f64 * o.scale).round() as i32;
            win::thumb_show(*t, (f(p[0]), f(p[1]), f(p[0] + p[2]), f(p[1] + p[3])));
        }
    }
    win::show_dock(hwnd, true);
    Ok(())
}

/// Closes the preview once the mouse has been off both the icon and the preview for 300 ms.
/// (Mouse events in the web pages were unreliable for the volume popup, so ask for the cursor.)
fn watch(app: AppHandle, gen: u32) {
    std::thread::spawn(move || {
        let mut out = 0;
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let Some((anchor, scale)) = CUR.lock().unwrap().as_ref().filter(|o| o.view.gen == gen).map(|o| (o.anchor, o.scale)) else { return };
            // The gap between icon and preview counts as inside, so the mouse can cross it.
            let gap = (16.0 * scale).round() as i32;
            let on_popup = app.get_webview_window(PREVIEW).is_some_and(|w| {
                let (Ok(p), Ok(s)) = (w.outer_position(), w.inner_size()) else { return false };
                cursor_in(&app, p.x - gap, p.y - gap, p.x + s.width as i32 + gap, p.y + s.height as i32 + gap)
            });
            out = if on_popup || on_anchor(&app, anchor) { 0 } else { out + 1 };
            if out >= 3 || app.state::<DockState>().hidden_for_fullscreen.load(Ordering::Relaxed) {
                close(&app);
                return;
            }
        }
    });
}

/// A window was picked in the preview: bring it forward (also when minimized), then close.
#[tauri::command]
pub async fn dock_preview_pick(app: AppHandle, hwnd: isize) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        win::focus(hwnd);
        close(&app);
    })
    .await;
}

/// The dock was clicked, or the mouse moved on to an app that isn't open.
#[tauri::command]
pub async fn dock_preview_hide(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || close(&app)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_wraps_when_the_screen_is_narrow() {
        assert_eq!(grid(2, 2000), (2, 2 * PAD + 2 * CARD_W + GAP, 2 * PAD + CARD_H));
        assert_eq!(grid(5, 700).0, 3);
        assert_eq!(grid(5, 700).2, 2 * PAD + 2 * CARD_H + GAP);
        assert_eq!(grid(3, 50).0, 1);
    }

    #[test]
    fn pictures_keep_their_shape_and_stay_inside() {
        assert_eq!(fit((2560, 1440), [0, 0, 200, 114]), [0, 0, 200, 113]);
        assert_eq!(fit((500, 1000), [10, 20, 200, 114]), [81, 20, 57, 114]);
    }
}
