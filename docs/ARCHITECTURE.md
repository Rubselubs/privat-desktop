# Architecture

Tauri 2 app. Rust in `src-tauri/src`, plain HTML/CSS/JS in `src/` (no bundler). Every panel,
popup and wallpaper is its own window, created from Rust.

## Map

| Part | Rust | Web |
|---|---|---|
| Startup, order of `manage()`, safe mode | `lib.rs`, `main.rs` | |
| Panels: list, show, hide, shrink to circle | `panels.rs` | `shared/panel.js`, `shared/panel.css` |
| Settings and hotkeys | `settings.rs` | |
| Updater, cleanup after the rename | `updater.rs`, `legacy_autostart.rs`, `windows/hooks.nsh` | |
| Log | `logfile.rs` | |
| Shared WebView2 folder and arguments | `shared_webview.rs` | |
| Dock, tray flyout, volume popup | `modules/dock/{mod,win,tray}.rs` | `dock/` |
| Window previews on dock hover (live DWM thumbnails) | `modules/dock/preview.rs` | `dock/preview.*` |
| Artex Start and Win key | `modules/dock/start.rs` | `start/` |
| Widget lock | `settings.rs` | `shared/lock.js` |
| Music | `modules/music/` | `music/`, `brave-theme/stil` |
| Tasks panel (window label `chat`) | `modules/dispatch.rs`, `modules/autogit.rs`, `modules/chat/` | `chat/tasks.js` |
| Voice commands | `modules/jarvis/` | `voice/` |
| Wallpapers, image studio | `modules/wallpaper/` | `wallpaper/` |
| Screensaver, lock screen image | `modules/screensaver/`, `modules/lockscreen.rs`, `screensaver-scr/` | `screensaver/` |
| System monitor | `modules/sysmon.rs`, `hwinfo-setup/` | `sysmon/` |
| Black Desert timer | `modules/bdo.rs` | `bdo/` |
| Focus mode in games | `modules/focus.rs` | |
| Window borders, Windows color, colors for other apps | `modules/borders/` | `*-theme/` |
| Sound boost and app mixer | `modules/boost.rs`, `modules/music/volume.rs` | `dock/boost.*` |

To add a panel: an entry in `PANELS` (`panels.rs`), an HTML file that uses
`shared/panel.js`, and a menu item in `tray.rs`.

## Data on the PC

- Everything is in `%APPDATA%\com.privatdesktop.app\`: `settings.json`,
  `chat_history.json`, `privat-desktop.log`, `ikon-cache`. The WebView2 folder is in local
  app data. An update or reinstall keeps them because the identifier never changes.
- `settings.json` is written to a temporary file first and then swapped in. A good
  file is copied to `settings.backup.json` at start. If it can't be parsed, the copy is used
  and the bad file is kept as `settings.broken.json`. If the copy can't be parsed either, the
  app starts with defaults. So never change the type of an existing field, and give every new field a default.
- Dock layout, Start pins and hidden apps are in localStorage: `dock-widgets-v2`,
  `start-pins-v1`, `dock-hidden-v1`. Keep the names, or move the data when you change them.
- API keys and the GitHub token are in Windows Credential Manager (service
  `privat-desktop`).
- Log: dock settings, "Open log". Log lines are Norwegian.

## Safe mode

A start that never loads a window leaves the flag `oppstart-pagar`. The next start then runs
without graphics acceleration, bubble, voice, screensaver and sound visuals (level 1), and
after another failure also without wallpaper (level 2). A new version resets it.

## Decisions that stand

- **Names that must never change**: repository, owner, `updates` branch, identifier
  `com.privatdesktop.app` and `privat-desktop.exe`. Updates and settings depend on them.
  "Jarvis" is still accepted as a voice wake word and in old file names.
- The dock replaces the Windows taskbar. It is hidden in fullscreen and borderless games.
- Widgets can be locked, because they were moved by accident in BDO.
- The owner uses Win only for Artex Start and Win+R. Artex runs Win+R/L/E/D itself.
- The Claude button opens the installed Claude desktop app.
- YouTube Music in Brave is the main music source, through the Artex extension. YTMD support
  was removed.
- CPU temperature comes from HWiNFO. The free version switches shared memory off after 12 h, so
  Artex restarts HWiNFO's task itself when it sees that (at most every 5 min, only while the
  System widget is open). LibreHardwareMonitor was rejected because its driver is
  blocked by anti-cheat software.
- BDO alerts are voice and timer only, no popups. The boss schedule is a fixed table:
  Garmoth's terms forbid collecting its data.
- The app bubble is archived in `archive/bubble/`. It must stay restorable but inactive.
- Only Artex starts with Windows.
- UI text is English. Code comments and logs may be Norwegian.
