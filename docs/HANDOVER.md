# Handover

Current state of Artex and what comes next. Keep this file short: replace old state instead
of adding to it. Version history is `git log --first-parent main`.

_Last updated 2026-12-24, version 0.15.67._

## Baseline

- Stable point: commit `30e4e1d` (0.15.65, published 2026-12-21). The signature of the live
  installer was checked against the app's public key on 2026-12-22.
  SHA-256 of the installer:
  `ce983afc2711c0f8709aa7e7dfec7c35d821c2904bb94fe100bc848fd6b36c05`. A copy is kept in the
  Claude project files under `artex/checkpoints/`.
- GitHub `main` is the only source. `updates` holds the live installer. ZIP files with source
  code outside Git are old and must not be used.
- 0.15.67 (commit `cfe926d`, #121) runs on the owner's PC: clean start in the log on
  2026-12-23. `settings.backup.json` exists since 0.15.66.

## Merged but not confirmed on Windows

Ask the owner, or check locally, before building on these:

| PR | What to check |
|---|---|
| #83, #97 | Name and icon are Artex everywhere |
| #89 | The Tasks panel answers without a Gemini error |
| #99, #107 | Widget lock blocks moving, but dock apps still open |
| #100 | The gift box boss shows in the BDO timer |
| #109 | "Clear stale" removes old tasks |
| #117, #118 | Win key still works after the code tidy, and the Claude button opens the desktop app |
| #121 | The Files icon shows after a full PC restart, the Claude button lights up while the desktop app is open, and "Follow the wallpaper" gives silver on a black and white wallpaper |
| Music widget controls | Pause, play, pause, play and Previous react at once every time, also after a pause of a few minutes. ⚙ on the widget says "extension 1.5.0" |
| Lock in the boss timer | ⚙ on the boss timer shows the two lock switches, and the timer moves when both are off |
| Win key in games | In BDO, one Win press does nothing and two quick presses open Artex Start. One press closes it again, and one press still opens it on the desktop |
| Right-click on widgets | Right-clicking the music widget, boss timer or system monitor opens no browser menu, in BDO and on the desktop. Dock and tray right-click menus still work |
| Window previews | Resting the mouse on a dock app with two or more windows shows a live picture of each. A click opens the right one, also a minimized one. It closes when the mouse leaves, and never shows over a fullscreen game |

Confirmed by the owner: Win key block with remap (2026-12-20), music widget with YouTube
Music (2026-12-19), BDO back from the tray (2026-12-14), CPU temperature through HWiNFO.
Confirmed in the log on 2026-12-23: an update waits for a game (0.15.67 waited 21 minutes for
Black Desert, #120). That it also waits for Codex is not confirmed.
Checked on the PC on 2026-12-23: no WebView2 group from the old install (#103).

## Known limits

- Inside a game, Win must be pressed twice to open Artex Start, so button mashing can't open it.
- Windows media control (SMTC) hangs on the owner's PC. The 3 second limit must stay.
- The Snipping Tool freeze was never diagnosed. The owner uses Print Screen instead.

## Next steps

Each needs the owner's go-ahead. One at a time, in this order:

1. **Startup test before publishing**: install and start the built app on a Windows runner
   and require `oppstart: ferdig` in the log. Then test "Undo last update" once with a
   harmless change.
2. **Simpler Tasks panel**: the fixes listed in [TASKS.md](TASKS.md).
3. **Local verification**: go through the table above on the owner's PC.
4. Features the owner asks for.

## Working locally on the owner's PC

- **Never work in the folder that Artex's Tasks panel uses.** `autogit.rs` commits every
  changed file there after 8 quiet minutes when it knows a task, and green CI then publishes
  it. Git worktrees of that folder are included. Use a separate clone at least four folders
  below the user folder (on the owner's PC: `Documents\GitHub\Artex Claude\privat-desktop`),
  because the app searches three levels deep for a clone.
- Don't start a development build beside the installed app. Both use the identifier
  `com.privatdesktop.app`, the same settings, log, WebView2 folder and keyboard hook.
- Installed there (2026-12-23): Git, Node 26 and Python 3.12. Rust and the C++ build tools are
  missing, so the app can't be built locally. Ask before installing anything.
- Test installs and updates somewhere isolated: a Windows runner on GitHub, the owner's
  second PC or a separate Windows account the owner has approved.

## Where work happens

| Work | Where |
|---|---|
| Code, docs, reviews, UI previews with mocked Tauri, `cargo check`, cross-built installer | Cloud |
| Install, update, startup and crash checks without a real desktop setup | Windows runner on GitHub |
| Dock, focus, games, sound, several monitors, Win key, speed and memory | The owner's PC |

When cloud work needs a Windows check, add it to the table above in the same PR.
