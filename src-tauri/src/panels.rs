//! Panelvinduer. Hvert panel er et eget, vanlig vindu uten ramme.
//!
//! For å legge til et nytt panel:
//!   1. Legg en ny `PanelDef` i `PANELS` under.
//!   2. Lag HTML-fila i `src/` (se `src/chat/chat.html` som eksempel).
//!   3. Legg den til i tray-menyen i `tray.rs`.
//!
//! (Selve bakgrunnsvinduene bak ikonene er IKKE paneler; de lages i
//! `modules/wallpaper/mod.rs`. Bakgrunnsbiblioteket er et vanlig panel.)

use crate::settings::SettingsState;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

pub struct PanelDef {
    /// Intern ID, brukes også som nøkkel i settings.json.
    pub label: &'static str,
    pub title: &'static str,
    /// HTML-fil relativt til `src/`-mappen.
    pub url: &'static str,
    pub min_width: f64,
    pub min_height: f64,
    /// Størrelse og synlighet første gang panelet brukes.
    pub default_width: f64,
    pub default_height: f64,
    pub default_visible: bool,
    /// Om panelet skal ligge over andre vinduer første gang.
    pub default_on_top: bool,
}

pub const PANELS: &[PanelDef] = &[
    PanelDef {
        label: "music",
        title: "Music",
        url: "music/music.html",
        min_width: 260.0,
        min_height: 110.0,
        default_width: 380.0,
        default_height: 150.0,
        default_visible: true,
        default_on_top: true,
    },
    PanelDef {
        label: "chat",
        title: "Tasks",
        url: "chat/chat.html",
        min_width: 320.0,
        min_height: 300.0,
        default_width: 440.0,
        default_height: 600.0,
        // Chatten åpnes med Ctrl+Alt+C eller fra tray-menyen.
        default_visible: false,
        default_on_top: true,
    },
    PanelDef {
        label: "claude",
        title: "Claude",
        // Nettside, ikke en fil i src/: vises i et eget vindu med Windows-tittellinje.
        url: "https://claude.ai/new",
        min_width: 340.0,
        min_height: 400.0,
        default_width: 440.0,
        default_height: 640.0,
        default_visible: false,
        default_on_top: true,
    },
    PanelDef {
        label: "sysmon",
        title: "System",
        url: "sysmon/sysmon.html",
        min_width: 200.0,
        min_height: 120.0,
        default_width: 250.0,
        default_height: 200.0,
        // Åpnes med Ctrl+Alt+S eller fra dokken.
        default_visible: false,
        default_on_top: true,
    },
    PanelDef {
        label: "bdo",
        title: "BDO timer",
        url: "bdo/bdo.html",
        min_width: 300.0,
        min_height: 46.0,
        default_width: 340.0,
        default_height: 46.0,
        // Liten tidtakerlinje over spillet; åpnes fra dokken.
        default_visible: false,
        default_on_top: true,
    },
    PanelDef {
        label: "wallpapers",
        title: "Wallpapers",
        url: "wallpaper/library.html",
        min_width: 560.0,
        min_height: 400.0,
        default_width: 920.0,
        default_height: 640.0,
        // Biblioteket åpnes fra tray-menyen eller med Ctrl+Alt+B.
        default_visible: false,
        // Et vanlig vindu, ikke et overlegg.
        default_on_top: false,
    },
];

/// Sørger for at hvert panel har en oppføring i settings.json med riktige
/// standardverdier (størrelse/synlighet) før det brukes første gang.
pub fn ensure_defaults(app: &AppHandle) {
    let state = app.state::<SettingsState>();
    let missing: Vec<&PanelDef> = {
        let s = state.get();
        PANELS.iter().filter(|p| !s.panels.contains_key(p.label)).collect()
    };
    if missing.is_empty() {
        return;
    }
    state.update(|s| {
        for p in missing {
            s.panels.insert(
                p.label.to_string(),
                crate::settings::PanelSettings {
                    visible: p.default_visible,
                    width: p.default_width,
                    height: p.default_height,
                    always_on_top: false,
                    opacity: if p.default_on_top { 90 } else { 100 },
                    ..Default::default()
                },
            );
        }
    });
}

fn def(label: &str) -> Option<&'static PanelDef> {
    PANELS.iter().find(|p| p.label == label)
}


/// Monitorens arbeidsområde (uten oppgavelinja) for vinduet, i fysiske piksler: (venstre, topp, høyre, bunn).
fn work_bounds(win: &WebviewWindow) -> Option<(i32, i32, i32, i32)> {
    let m = win.current_monitor().ok().flatten().or(win.primary_monitor().ok().flatten())?;
    let a = m.work_area();
    Some((a.position.x, a.position.y, a.position.x + a.size.width as i32, a.position.y + a.size.height as i32))
}

/// Flytter (og om nødvendig krymper) panelet slik at det ligger helt inne på skjermen.
/// `from` = (x, y, bredde, høyde) panelet vokser ut fra (sirkelen), slik at det kan åpne
/// seg bort fra skjermkanten (venstre/opp) når det ikke er plass til høyre/ned.
fn keep_on_screen(app: &AppHandle, win: &WebviewWindow, from: Option<(i32, i32, i32, i32)>) {
    let Some((l, t, r, b)) = work_bounds(win) else { return };
    let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) else { return };
    let margin = 4;
    let mut w = size.width as i32;
    let mut h = size.height as i32;
    let max_w = (r - l - 2 * margin).max(100);
    let max_h = (b - t - 2 * margin).max(100);
    if w > max_w || h > max_h {
        w = w.min(max_w);
        h = h.min(max_h);
        let _ = win.set_size(tauri::PhysicalSize::new(w as u32, h as u32));
    }
    let (mut x, mut y) = (pos.x, pos.y);
    let smart = app.state::<SettingsState>().get().dock.smart_popup_positioning;
    if let (true, Some((fx, fy, fw, fh))) = (smart, from) {
        if fx + w > r - margin && fx + fw - w >= l + margin {
            x = fx + fw - w;
        }
        if fy + h > b - margin && fy + fh - h >= t + margin {
            y = fy + fh - h;
        }
    }
    x = x.clamp(l + margin, (r - w - margin).max(l + margin));
    y = y.clamp(t + margin, (b - h - margin).max(t + margin));
    if (x, y) != (pos.x, pos.y) {
        let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

/// Lager vinduet hvis det ikke finnes, og viser det.
pub fn show_panel(app: &AppHandle, label: &str) -> tauri::Result<()> {
    let state = app.state::<SettingsState>();
    if let Some(win) = app.get_webview_window(label) {
        if win.is_minimized().unwrap_or(false) {
            win.unminimize()?;
        }
        win.show()?;
        crate::shared_webview::set_low_memory(&win, false);
        if state.get().panel(label).always_on_top {
            // Windows kan glemme "alltid øverst"; sett det på nytt.
            let _ = win.set_always_on_top(false);
            let _ = win.set_always_on_top(true);
        }
        win.set_focus()?;
        keep_on_screen(app, &win, None);
    } else {
        let win = create_panel(app, label)?;
        keep_on_screen(app, &win, None);
    }
    state.update(|s| s.panels.entry(label.to_string()).or_default().visible = true);
    crate::modules::dock::panel_changed(app);
    Ok(())
}

pub fn hide_panel(app: &AppHandle, label: &str) -> tauri::Result<()> {
    if let Some(win) = app.get_webview_window(label) {
        win.hide()?;
        crate::shared_webview::set_low_memory(&win, true);
        // Skjulte paneler bruker minne (Claude-panelet en hel nettleser). Har det vært
        // skjult i 5 minutter, lukkes det helt; neste gang lages det på nytt.
        // (Chatten beholdes: Artex sender spørsmål dit.)
        if ["music", "sysmon", "wallpapers", "claude", "bdo"].contains(&label) {
            let (a, l) = (app.clone(), label.to_string());
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(300));
                if let Some(w) = a.get_webview_window(&l) {
                    if !w.is_visible().unwrap_or(true) {
                        let _ = w.destroy();
                    }
                }
            });
        }
    }
    let state = app.state::<SettingsState>();
    state.update(|s| s.panels.entry(label.to_string()).or_default().visible = false);
    crate::modules::dock::panel_changed(app);
    Ok(())
}

static BLUR: std::sync::Mutex<Vec<(String, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

/// Kalles når et vindu mister fokus (fra lib.rs).
pub fn note_blur(label: &str) {
    let mut b = BLUR.lock().unwrap();
    b.retain(|(l, _)| l != label);
    b.push((label.to_string(), std::time::Instant::now()));
}

fn blurred_just_now(label: &str) -> bool {
    BLUR.lock().unwrap().iter().any(|(l, t)| l == label && t.elapsed().as_millis() < 700)
}

/// Starter (eller henter fram) den installerte Claude-skrivebordsappen via Start-menyen
/// (virker også for Store/MSIX-apper). Returnerer false hvis den ikke finnes.
#[cfg(windows)]
fn open_claude_desktop() -> bool {
    use std::os::windows::process::CommandExt;
    let ps = "Get-StartApps | Where-Object { $_.Name -eq 'Claude' } | Select-Object -First 1 -ExpandProperty AppID";
    let Ok(out) = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(0x0800_0000)
        .output()
    else {
        return false;
    };
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if id.is_empty() || id.contains('"') || id.contains('\n') {
        return false;
    }
    std::process::Command::new("explorer.exe")
        .arg(format!("shell:AppsFolder\\{id}"))
        .spawn()
        .is_ok()
}

pub fn toggle_panel(app: &AppHandle, label: &str) -> tauri::Result<()> {
    // Claude: bruk den installerte skrivebordsappen; nettpanelet er reserve.
    #[cfg(windows)]
    if label == "claude" {
        let visible_web = app
            .get_webview_window("claude")
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if !visible_web {
            let a = app.clone();
            std::thread::spawn(move || {
                if !open_claude_desktop() {
                    let _ = toggle_panel_inner(&a, "claude");
                }
            });
            return Ok(());
        }
    }
    toggle_panel_inner(app, label)
}

fn toggle_panel_inner(app: &AppHandle, label: &str) -> tauri::Result<()> {
    let win = app.get_webview_window(label);
    let visible = win.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(false);
    let minimized = win.as_ref().and_then(|w| w.is_minimized().ok()).unwrap_or(false);
    // Skjul bare hvis panelet faktisk var fremst (hadde fokus til nettopp, f.eks. før
    // du trykket i dokken). Ligger det bak andre vinduer, hentes det fram i stedet.
    let in_front = win.as_ref().and_then(|w| w.is_focused().ok()).unwrap_or(false) || blurred_just_now(label);
    if visible && !minimized && in_front {
        hide_panel(app, label)
    } else {
        show_panel(app, label)
    }
}

/// Åpner alle paneler som var synlige sist appen ble lukket.
pub fn restore_panels(app: &AppHandle) {
    ensure_defaults(app);
    let settings = app.state::<SettingsState>().get();
    for p in PANELS {
        if settings.panel(p.label).visible {
            if let Err(e) = create_panel(app, p.label) {
                log::error!("Kunne ikke åpne panel {}: {e}", p.label);
            }
        }
    }
}

fn create_panel(app: &AppHandle, label: &str) -> tauri::Result<WebviewWindow> {
    let d = def(label).expect("ukjent panel");
    let ps = app.state::<SettingsState>().get().panel(label);
    COLLAPSED.lock().unwrap().retain(|l| l != label);
    if d.url.starts_with("https://") {
        return create_web_panel(app, d, &ps);
    }

    let mut builder = WebviewWindowBuilder::new(app, d.label, WebviewUrl::App(d.url.into()))
        .title(d.title)
        .data_directory(crate::shared_webview::dir(app))
        .additional_browser_args(crate::shared_webview::ARGS)
        // Vanlig vindu uten Windows-ramme: vi tegner vår egen topplinje.
        .decorations(false)
        // Gjennomsiktig bakgrunn, slik at opacity-innstillingen virker.
        .transparent(true)
        .shadow(false)
        .always_on_top(ps.always_on_top)
        // Vises ikke på oppgavelinja; bruk tray-ikonet eller hurtigtasten.
        .skip_taskbar(true)
        .resizable(!crate::modules::focus::widgets_locked(app))
        .min_inner_size(d.min_width, d.min_height)
        .inner_size(ps.width.max(d.min_width), ps.height.max(d.min_height));

    builder = match (ps.x, ps.y) {
        (Some(x), Some(y)) => builder.position(x, y),
        _ => builder.center(),
    };

    // Chatten får bruke mikrofonen (tale-input) uten at WebView2 spør hver gang.
    if label == "chat" {
        builder = builder.on_permission_request(|_, kind| {
            use tauri::webview::{PermissionKind, PermissionResponse};
            if matches!(kind, PermissionKind::Microphone) {
                PermissionResponse::Allow
            } else {
                PermissionResponse::Default
            }
        });
    }

    let win = builder.build()?;

    // Husk posisjon og størrelse når brukeren flytter/endrer vinduet.
    let w = win.clone();
    let lbl = label.to_string();
    win.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            let scale = w.scale_factor().unwrap_or(1.0);
            let pos: Option<LogicalPosition<f64>> =
                w.outer_position().ok().map(|p| p.to_logical(scale));
            let size: Option<LogicalSize<f64>> =
                w.inner_size().ok().map(|s| s.to_logical(scale));
            let minimized = w.is_minimized().unwrap_or(false);
            if minimized {
                return;
            }
            // Som sirkel: bare posisjonen lagres (flytter du sirkelen, flyttes panelet).
            let bubble = is_collapsed(&lbl);
            w.state::<SettingsState>().update_later(|s| {
                let p = s.panels.entry(lbl.clone()).or_default();
                if let Some(pos) = pos {
                    p.x = Some(pos.x);
                    p.y = Some(pos.y);
                }
                if bubble {
                    return;
                }
                if let Some(size) = size {
                    p.width = size.width;
                    p.height = size.height;
                }
            });
        }
        // Alt+F4 / lukk: bare skjul vinduet, appen fortsetter i tray.
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = hide_panel(w.app_handle(), &lbl);
        }
        _ => {}
    });

    Ok(win)
}

/// Claude.ai i et lite vindu. Du logger inn én gang med ditt eget abonnement;
/// innloggingen lagres av WebView2 i en egen mappe på PC-en (appen leser den ikke).
/// Siden får ingen tilgang til appens funksjoner (ingen IPC for eksterne sider).
fn create_web_panel(
    app: &AppHandle,
    d: &PanelDef,
    ps: &crate::settings::PanelSettings,
) -> tauri::Result<WebviewWindow> {
    let url: tauri::Url = d.url.parse().expect("gyldig adresse");
    let data_dir = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."))
        .join(format!("{}-webview", d.label));
    let mut builder = WebviewWindowBuilder::new(app, d.label, WebviewUrl::External(url))
        .title(d.title)
        // Vanlig Windows-tittellinje (farget rød under), så du kan flytte, minimere og lukke.
        .decorations(true)
        .always_on_top(ps.always_on_top)
        .skip_taskbar(false)
        .resizable(true)
        .data_directory(data_dir)
        // Innlogging med Google o.l. åpner et lite vindu: tillat det.
        .on_new_window(|_url, _features| tauri::webview::NewWindowResponse::Allow)
        .min_inner_size(d.min_width, d.min_height)
        .inner_size(ps.width.max(d.min_width), ps.height.max(d.min_height));
    builder = match (ps.x, ps.y) {
        (Some(x), Some(y)) => builder.position(x, y),
        _ => builder.center(),
    };
    let win = builder.build()?;
    #[cfg(windows)]
    if let Ok(h) = win.hwnd() {
        crate::modules::borders::style_own_window(h.0 as isize);
    }
    let w = win.clone();
    let lbl = d.label.to_string();
    win.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if w.is_minimized().unwrap_or(false) {
                return;
            }
            let scale = w.scale_factor().unwrap_or(1.0);
            let pos: Option<LogicalPosition<f64>> = w.outer_position().ok().map(|p| p.to_logical(scale));
            let size: Option<LogicalSize<f64>> = w.inner_size().ok().map(|s| s.to_logical(scale));
            w.state::<SettingsState>().update_later(|s| {
                let p = s.panels.entry(lbl.clone()).or_default();
                if let Some(pos) = pos {
                    p.x = Some(pos.x);
                    p.y = Some(pos.y);
                }
                if let Some(size) = size {
                    p.width = size.width;
                    p.height = size.height;
                }
            });
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = hide_panel(w.app_handle(), &lbl);
        }
        _ => {}
    });
    Ok(win)
}

// ---------- Kommandoer for frontend ----------

#[tauri::command]
pub fn panel_hide(app: AppHandle, label: String) -> Result<(), String> {
    hide_panel(&app, &label).map_err(|e| e.to_string())
}

// ---------- Sirkel-modus: panelet krymper når musen har vært borte en stund ----------

static COLLAPSED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Per panel: (sirkelens x, y, bredde, høyde, panelets x, y etter åpning), alt i fysiske piksler.
/// Brukes slik at panelet krymper tilbake til nøyaktig samme sirkelplass.
static BUBBLE_SPOT: std::sync::Mutex<Vec<(String, [i32; 6])>> = std::sync::Mutex::new(Vec::new());

pub fn is_collapsed(label: &str) -> bool {
    COLLAPSED.lock().unwrap().iter().any(|l| l == label)
}

/// Krymper panelet til en sirkel (øvre venstre hjørne står stille) eller gjør det stort igjen.
#[tauri::command]
pub async fn panel_collapse(app: AppHandle, label: String, collapse: bool, size: f64) -> Result<(), String> {
    let Some(win) = app.get_webview_window(&label) else { return Ok(()) };
    let d = def(&label).ok_or("ukjent panel")?;
    let e = |e: tauri::Error| e.to_string();
    if collapse {
        if is_collapsed(&label) {
            return Ok(());
        }
        COLLAPSED.lock().unwrap().push(label.clone());
        // Pass på at sirkelen havner der den lå før panelet ble åpnet (ikke øvre venstre hjørne).
        let bs = (size * win.scale_factor().unwrap_or(1.0)).round() as i32;
        let target = match (win.outer_position(), win.outer_size()) {
            (Ok(p), Ok(sz)) => {
                let spot = BUBBLE_SPOT.lock().unwrap().iter().find(|(l, _)| l == &label).map(|(_, v)| *v);
                match spot {
                    // Panelet står der det ble åpnet: tilbake til den nøyaktige sirkelplassen.
                    Some(v) if (p.x - v[4]).abs() <= 3 && (p.y - v[5]).abs() <= 3 => Some((v[0], v[1])),
                    // Flyttet av brukeren: behold hjørnet sirkelen åpnet fra.
                    Some(v) => {
                        let right = v[4] != v[0] && v[0] > v[4];
                        let bottom = v[5] != v[1] && v[1] > v[5];
                        Some((
                            if right { p.x + sz.width as i32 - bs } else { p.x },
                            if bottom { p.y + sz.height as i32 - bs } else { p.y },
                        ))
                    }
                    None => Some((p.x, p.y)),
                }
            }
            _ => None,
        };
        win.set_min_size(None::<LogicalSize<f64>>).map_err(e)?;
        win.set_resizable(false).map_err(e)?;
        win.set_size(LogicalSize::new(size, size)).map_err(e)?;
        if let Some((x, y)) = target {
            win.set_position(tauri::PhysicalPosition::new(x, y)).map_err(e)?;
        }
    } else {
        if !is_collapsed(&label) {
            return Ok(());
        }
        let st = app.state::<SettingsState>().get();
        let ps = st.panel(&label);
        let (lw, lh) = (ps.width.max(d.min_width), ps.height.max(d.min_height));
        let scale = win.scale_factor().unwrap_or(1.0);
        let (mut w, mut h) = ((lw * scale).round() as i32, (lh * scale).round() as i32);
        let placed = match (win.outer_position(), win.outer_size(), work_bounds(&win)) {
            (Ok(p), Ok(sz), Some((l, t, r, b))) => {
                let margin = 4;
                w = w.min((r - l - 2 * margin).max(100));
                h = h.min((b - t - 2 * margin).max(100));
                let (cw, ch) = (sz.width as i32, sz.height as i32);
                let (mut x, mut y) = (p.x, p.y);
                if !st.panel_inward_off {
                    // Sirkelen ligger nærmest en kant: åpne innover mot midten av skjermen.
                    if p.x + cw / 2 > (l + r) / 2 {
                        x = p.x + cw - w;
                    }
                    if p.y + ch / 2 > (t + b) / 2 {
                        y = p.y + ch - h;
                    }
                }
                x = x.clamp(l + margin, (r - w - margin).max(l + margin));
                y = y.clamp(t + margin, (b - h - margin).max(t + margin));
                Some((x, y))
            }
            _ => None,
        };
        if let (Ok(p), Ok(sz), Some((x, y))) = (win.outer_position(), win.outer_size(), placed) {
            let mut v = BUBBLE_SPOT.lock().unwrap();
            v.retain(|(l, _)| l != &label);
            v.push((label.clone(), [p.x, p.y, sz.width as i32, sz.height as i32, x, y]));
        }
        win.set_size(tauri::PhysicalSize::new(w as u32, h as u32)).map_err(e)?;
        if let Some((x, y)) = placed {
            win.set_position(tauri::PhysicalPosition::new(x, y)).map_err(e)?;
        }
        win.set_min_size(Some(LogicalSize::new(d.min_width, d.min_height))).map_err(e)?;
        win.set_resizable(!crate::modules::focus::widgets_locked(&app)).map_err(e)?;
        // Først nå, så Resized-hendelsene over ikke lagrer sirkelstørrelsen.
        let lbl = label.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            COLLAPSED.lock().unwrap().retain(|l| l != &lbl);
        });
    }
    Ok(())
}

pub fn set_bubbles(app: &AppHandle, on: bool) {
    use tauri::Emitter;
    app.state::<SettingsState>().update(|s| s.panel_bubbles = on);
    let _ = app.emit("panel-bubbles", on);
}

#[tauri::command]
pub fn panel_inward_get(app: AppHandle) -> bool {
    !app.state::<SettingsState>().get().panel_inward_off
}

#[tauri::command]
pub fn panel_inward_set(app: AppHandle, on: bool) {
    app.state::<SettingsState>().update(|s| s.panel_inward_off = !on);
}

#[tauri::command]
pub fn panel_bubbles_get(app: AppHandle) -> bool {
    app.state::<SettingsState>().get().panel_bubbles
}

#[tauri::command]
pub fn panel_bubbles_set(app: AppHandle, on: bool) {
    set_bubbles(&app, on);
}
