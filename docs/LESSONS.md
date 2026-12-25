# Lessons learned (mistake -> rule -> automatic check)

This is the bug history. **Read only the section for the area you are changing.** Each row
says what went wrong, the cause, what fixed it and which attempts failed. Don't undo a fix
listed here without a tested replacement. "guard" rows are checked by `scripts/guard.js`
in CI (red CI blocks auto-merge); "manual" rows have to be checked by you.

Sections: [Windows, dock and panels](#windows-dock-and-panels) ·
[Win key and Artex Start](#win-key-and-artex-start) · [Music](#music) ·
[Tasks and Codex](#tasks-and-codex) · [Release, rename and icons](#release-rename-and-icons)

## Habit: every bug fix adds a guard

When you fix a bug that could happen again:
1. Add a row to the right table below, including attempts that failed.
2. If it can be detected by reading code, add a `check(...)` in `scripts/guard.js`.
3. Run `node scripts/guard.js` and make sure it fails without your fix and passes with it.
Put all three in the same PR as the fix.

## Windows, dock and panels

| Mistake that happened | Rule | Check |
|---|---|---|
| Sync Tauri command that built a window froze the whole app (0.4.1, 0.14.41 BDO test alert) | Commands that create/show windows are `async fn` | guard: `sync-window-command` |
| Panels forced always-on-top covering games | Only dock, Artex voice overlay, BDO alert, screensaver may force it | guard: `always-on-top` |
| BDO widget had no "Always on top" option after forced always-on-top was removed (it has its own settings, not the shared panel one) | Panels with custom settings must offer the checkbox themselves | guard: `bdo-on-top-option` |
| Apps autostarting (Ruben dislikes it) | Only Privat Desktop itself autostarts | guard: `autostart` |
| Windows built without the shared WebView2 folder (memory/perf, profile mixups) | New app windows use `shared_webview::dir` + `ARGS` | guard: `shared-webview` |
| Keys/tokens committed | Secrets only in Credential Manager | guard: `secrets` |
| Settings sections shipped empty / missing (0.15.12 collapsible settings) | After a UI change, check each panel's settings still shows its content | manual (needs a real window) |
| `app.manage()` after a window was created crashed startup | `manage()` first in `setup` | manual |
| Norwegian text shown in the UI | User-facing text is English | manual |
| Panels shifted position when opening from / shrinking back to a bubble (#70) | Remember the bubble spot (`BUBBLE_SPOT`) on expand, restore it on collapse | guard: `bubble-spot` |
| Desktop apps bubble sat under all windows, unreachable after alt-tab; then plain topmost floated over the game (0.15.x PR 74) | Bubble copies the dock/taskbar rule: topmost but hidden while a game is fullscreen (`fullscreen_app_on_primary`), visible on alt-tab/Windows key | guard: `bubble-fullscreen` |
| Dock/bubble stayed visible over borderless-fullscreen games (BDO) | Fullscreen check also asks Windows (`SHQueryUserNotificationState`), not only window-size heuristics | guard: `fullscreen-borderless` |
| Files and Steam did nothing when clicked in the dock (0.15.53): the widget lock (PR 99/105) made `startDrag` return early when locked, and the click-to-launch handler is registered inside `startDrag`, so locked docks never launched apps | A lock may only block dragging, never clicks: when locked still register a pointerup that launches | guard: `dock-lock-click` |
| The Files icon was only a letter after the PC started: Artex asked for the icon one second after boot, Windows had none to give (likely not ready yet), and the dock asked only once per start | Retry icons that fail (`ICON_RETRY`). Store apps pinned by their versioned `WindowsApps` path fall back to the fixed `shell:AppsFolder` address (`store_ids`), since that folder disappears when the app updates | guard: `dock-icon-retry` |
| The Claude button never lit up after it started opening the desktop app (PR 118): the light only followed the web panel | When a button gets a new target, move its "open" light too (`claude_open` in `dock_running`) | guard: `claude-button-on` |
| "Follow the wallpaper" kept an old orange on a black and white wallpaper: too little color meant "keep the current color". Turning it on also did nothing until the wallpaper changed | Gray wallpapers give silver (`GREY_ACCENT`); a video must be gray three checks in a row. `accent-auto` reports the color at once | guard: `accent-follow` |
| The boss timer was stuck: it obeyed the widget lock, but its own settings page had no lock switches, so nothing on it showed why or how to unlock | A widget that obeys a shared setting must show it, also when it has its own settings page | guard: `bdo-lock-option` |
| Panel commands ran before their state existed: "state() called before manage()" panic right after "oppstart: paneler" (0.13.2-0.13.5). Safe mode and a separate WebView2 folder were tried first and did not help; the log showed the cause | `app.manage()` first in `setup` (0.13.6). Read the log before guessing | manual |
| Volume slider made the dock flash blank: the dock window was resized, then clipped with `SetWindowRgn` (0.14.21-0.14.22); both failed | Popups own their window (`volpop`, 0.14.25). Never resize or re-region the dock | manual |
| Volume popup stayed open: it was shown with raw `ShowWindow`, so Tauri's `hide()` believed it was already hidden and did nothing (0.14.27). Webview `mouseleave` was unreliable too | Hide a window the same way it was shown. Close hover popups from Rust cursor polling | manual |
| Drag and drop of dock widgets did nothing: Tauri's file drop swallows HTML5 drag events (0.14.36) | Use pointer events for dragging inside windows | manual |
| BDO could not be brought back from the tray. 0.14.43 and 0.14.49 fixed the dock's own Send to tray, but Ruben used the game's tray mode; showing the window by force made the game hide it again (0.14.50) | Post the game's own tray message to its hidden window (`tray_message_restore`, 0.15.1, confirmed). Find out from the log which path the user takes first | manual |
| Peek at the real taskbar + `SetCursorPos` + click left two cursors in BDO | Never move the real cursor for a game | manual |
| Starting a game's child exe directly gave a white screen (0.14.30); `steam://open` broke a cold start of Steam (0.14.9) | Start games through their launcher or `steam://rungameid`. Use `steam://open` only when steam.exe already runs. Steam's windows belong to steamwebhelper.exe: map them to steam.exe | manual |
| A sleeping TV made windows move, which woke the TV, in a loop (0.13.7) | Accept a monitor change only after it has been stable for 20 s (`stable_monitors`) | manual |
| Focus mode got stuck after a game because the desktop (explorer.exe) counted as a fullscreen game (0.14.18) | The Windows fullscreen signal counts only when the front window covers its monitor and is not explorer.exe | manual |
| The app used 31 processes and 1.5 GB (0.14.1) | One shared WebView2 folder, same browser arguments everywhere, `--process-per-site` (0.14.5) | guard: `shared-webview` (folder only) |
| Files (file manager) ignored new colors while running (0.14.8) | It reads colors only at startup: write them when it has no visible windows | manual |
| A right-click menu with a few odd options popped up while playing BDO (Ruben, 2026-12-25): the widgets had no contextmenu handler, so a right-click that hit one opened WebView2's own browser menu and took focus from the game. Likely cause from the code, not reproduced on Windows | `shared/lock.js`, loaded by every window, blocks the browser menu; text fields keep it (paste) except while widgets are locked | guard: `no-browser-menu` |

## Win key and Artex Start

Oldest first. What works today, confirmed by Ruben on 2026-12-20: the Scancode Map remap
(dock settings, "Block Windows Start completely") plus a hook that never sends Win to
Windows. Swallowing or masking the key without the remap was not enough on Windows 11
26H2. The hook sees the Win key inside BDO (log, 2026-12-21 to 12-24), except when the game runs
as administrator: then only the F24 hotkey can see it. If the log has no "Win alene" lines, check the keyboard's game mode first.

| Mistake that happened | Rule | Check |
|---|---|---|
| Win key still opened the Windows Start instead of Artex Start (0.15.37+): the low-level keyboard hook was installed with an empty module handle, which some Windows versions refuse, and nothing caught the case where Windows' Start opened anyway | Install the hook with `GetModuleHandleW(None)` and log the result; after a lone Win press, if StartMenuExperienceHost/SearchHost takes focus within ~0.7 s, close it with Esc and show Artex Start | guard: `start-win-key` |
| Win key still opened Windows' Start after 0.15.43: masking a lone Win press with a dummy key (AutoHotkey style) did not stop Start on Ruben's Windows 11 26H2, and the "close it after" check only ran right after a Win press | Swallow Win always and replay Win+key only for real shortcuts, so Windows never sees a lone Win; keep the hook's setting check in an atomic (Windows drops slow hooks) and re-install the hook every minute; a foreground watcher closes StartMenuExperienceHost whenever it appears and shows Artex Start | guard: `start-win-key` |
| Win key log (0.15.44) showed the hook installed and the press seen, yet Windows' Start still showed and the watcher stayed silent: it only knew StartMenuExperienceHost.exe, but newer Windows 11 builds host Start elsewhere (e.g. ShellHost.exe), and nothing recorded which window took focus | After each lone Win press log every foreground change for 2.5 s (exe, class, title) and treat StartMenuExperienceHost, ShellHost or a Start CoreWindow in that window as Windows' Start; use the log to add the real process if still missed | guard: `start-win-key` |
| Win key opened both menus and Artex Start flickered (0.15.48): Ruben's log showed the vanilla Start as `searchhost.exe \| Windows.UI.Core.CoreWindow \| Search` right after a lone Win press, and the guard excluded SearchHost on purpose (to spare Win+S) | Close SearchHost/"Search" CoreWindows that take focus within 3 s of a lone Win press; intentional searches (Artex "Search Windows", dock right-click) reset the Win timestamp first; re-show Artex Start if focus falls back to the game after Esc | guard: `start-win-key` |
| After Win + alt-tabbing, every key became a Win shortcut (D opened things, typing died) (0.15.48): the hook sends Win-down to Windows when a combo starts and only sends Win-up when it sees the real Win release; when that release was missed (e.g. an admin/game window had focus) Win stayed held forever | Track the last real key event while Win is "held"; after 1.5 s without any (held keys autorepeat) release Win ourselves, checked on every key and by a 250 ms watchdog timer on the hook thread | guard: `start-win-key` |
| Even with the hook swallowing Win and a watcher closing SearchHost, Windows 11 26H2 still opened its own Start next to Artex Start (0.15.48-0.15.51), and Win+L stopped locking because injected Win+L is ignored | Offer "Block Windows Start completely": a Scancode Map turns the physical Win keys into F24 in the keyboard driver (admin + restart, old map backed up and restored on undo); the hook treats F24 as Win and calls LockWorkStation for Win+L | guard: `start-win-key` |
| Win+R then Enter (0.15.53) still left every key acting as a Win shortcut until Ctrl+Alt+Del, even with the 1.5 s watchdog: the hook injected Win-down for every Win+key combo and relied on catching the real Win-up to inject the matching Win-up | The hook never sends Win to Windows; Win+R/L/E/D are run by Artex itself (Run dialog, LockWorkStation, Explorer, Show desktop) and other keys pass through without Win | guard: `start-win-key` |
| With the Win key remapped, Win opened Artex Start but a second Win press didn't close it (0.15.54): the close counted as a "lone Win press", so the watcher saw focus return to the previous window within 3 s, treated it as Windows' Start (empty-title CoreWindow etc.) and re-showed Artex Start | Closing via toggle() calls forget_win() first; the watcher does nothing when the Scancode Map remap is active (Windows can't open its Start then) | guard: `start-win-key` |
| Artex Start "glitched" when opened (0.15.56 video): Windows showed the last frame of the hidden window (the full old menu) and a DWM fade ghost, then the CSS rise animation restarted from opacity 0 | Emit start-closed (adds .off = opacity 0) and hide the window 60 ms later; emit start-open before show(); DWMWA_TRANSITIONS_FORCEDISABLED on the window | guard: `start-win-key` |
| After a while Win and Win+R did nothing at all (0.15.57) until Artex restarted: the keyboard hook shared its thread with the foreground watcher and wrote log files inside the hook callback, so a slow moment let Windows drop the hook, and a stuck thread could never re-install it | Keyboard hook on its own thread (no other work), logs written from a spawned thread, re-hook every 15 s, and a heartbeat guard that unhooks and starts a fresh hook thread if the old one stops answering for 3 s | guard: `start-win-key` |
| Win opened Artex Start but a second press didn't close it, and it didn't come up over games (0.15.59). Separately, Win "stopped working" because the keyboard's game mode blocked the key before Windows saw it (not an Artex bug) | toggle() decides from its own OPEN flag (set in present(), cleared in hide_win) and logs each decision; present() forces focus with the dock's Alt/AttachThreadInput trick when set_focus fails. If the log shows no Win presses at all, check keyboard game mode / Win-lock first | guard: `start-win-key` |
| 0.15.61 log: every Win press found the menu already closed (open=false, visible=false), so Win never closed it and over Claude/BDO it never seemed to open: present() checked is_focused() right after set_focus (always false before the focus message is processed) and sent an Alt tap every time, which put the window in menu mode, lost focus and hid it. In BDO (runs as admin) the hook sees no keys at all (UIPI) | present() forces focus only via AttachThreadInput 120 ms later if still not foreground; a focus loss within 600 ms of opening is ignored; every close is logged; F24 is also a RegisterHotKey, which fires only when the hook was bypassed (admin windows) | guard: `start-win-key` |
| Sometimes Win needed two presses to close (0.15.62 log): the RegisterHotKey(F24) fallback also fired when the hook had swallowed F24, so one press opened the menu (hook) and closed it again (hotkey) | The hotkey handler waits 150 ms and does nothing if the hook saw F24 in the last 1.5 s; it only acts when the hook was bypassed (admin window) | guard: `start-win-key` |
| Artex Start opened by itself while button mashing in BDO (0.15.67 log: "Win alene" and `åpen=false` with BlackDesert64.exe in focus, closed again 1-3 s later): the Win key sits between Ctrl and Alt, and one accidental press opened the menu and took focus from the game | While a game has focus, Win must be pressed twice within 500 ms to open the menu; one press still closes an open menu, and one press still opens it outside games. The game check runs on its own thread, never in the hook callback | guard: `start-win-key` |

## Music

| Mistake that happened | Rule | Check |
|---|---|---|
| Brave music bridge lost after Artex rename: installed extension manifest still named "Jarvis for YouTube Music", so the app no longer found/updated it | When renaming anything matched by name on disk, accept old and new names | guard: `brave-ext-old-name` |
| Music panel lost YouTube Music after long pauses ("Nothing playing"): it found the Brave tab only via Windows media, which disappears when Brave puts a paused background tab to sleep; the bridge also waited on tab timers that Brave slows to once a minute | Extension 1.3.0 reports now playing itself (title, art, time, volume), takes play/pause/next/seek/volume, sets the tab autoDiscardable:false and reloads itself when Artex writes newer files; auto mode prefers YouTube Music when nothing else plays; play with nothing found opens YT Music. YTMD removed | guard: `music-bridge-recovery` |
| Music panel stayed empty (no sources, status line blank) after PR 87: every music command awaited Windows media (SMTC) first, and when that service hangs the whole panel hangs with it (log showed no "musikk:" line at all) | Never await SMTC without a timeout: `smtc_guard` runs it on its own thread, waits max 3 s and skips new calls while an old one hangs; YouTube Music playing via the extension skips SMTC entirely; bridge status loads first | guard: `music-smtc-guard` |
| YouTube Music bridge never connected on Ruben's PC (log: "bro: aldri sett") while the extension's CSS worked: Brave (Shields/localhost protection) blocks extension requests to 127.0.0.1, and Windows media hung too, so the panel had no source at all | Bridge goes through native messaging: Brave starts Artex.exe as host (`chrome-extension://` arg, handled in main.rs before Tauri) which relays to the local port; brave.rs registers the host (HKCU NativeMessagingHosts + manifest with the extension IDs); fetch stays as fallback | guard: `music-native-bridge` |
| Every second press in the music widget got stuck, and it kept showing "playing" after a pause: the bridge decided which tab gets commands from "is playing now", but the waiting request is always sent with the status from before the press, so commands lay up to 20 s in the queue; pause reports within 2 s of playing were also thrown away. While paused, the panel also waited up to 3 s on Windows media and then showed that old status | One tab owns the player and keeps it while paused (`tab` from bakgrunn.js, `owns`/`report` in bridge.rs); status has a timestamp so old reports are ignored; commands older than 5 s are dropped; Windows media is read in the background while YouTube Music is paused; the widget sends "play"/"pause", never a blind toggle | guard: `music-command-owner` |

## Tasks and Codex

How the pipeline works: [TASKS.md](TASKS.md).

| Mistake that happened | Rule | Check |
|---|---|---|
| Tasks #69/#70 never reached GitHub and nothing said why: setup errors (no Git/token/folder) and Codex exit errors were swallowed (`.catch(() => false)`, `Ok(false)`, log-only) | Every failure in the Codex task flow is stored per task and shown as Failed with the reason in Tasks | guard: `task-failures-visible` |
| Tasks showed "Working" forever for issues whose PR was merged without closing them, closed-PR branches, and dead tasks | dispatch_list hides issues done via merged PR (codex/task-N or "closes #N"), skips branches of closed PRs, marks 48h-idle issues "Stalled" | guard: `task-stale-working` |
| Codex task failed with only "For more information, try --help" (EU Christmas boss task): CLI error was cut to the last 3 stderr lines, so the "unexpected argument" fallback never ran and the real error was hidden | Keep the error line of CLI failures, detect flag errors on it, and fall back through several flag spellings | guard: `codex-flag-fallback` |
| Tasks panel showed only "Gemini: error sending request for url (…)": reqwest hides the cause, the brain shared the 60 s GitHub client timeout, and the key was not trimmed | Brain calls use a 180 s client, trim the key, retry once on transport errors, and show timeout/connect/key cause plus the error chain | guard: `brain-net-errors` |
| Tasks panel filled up with old "Working"/stalled entries that were abandoned or already solved (open GitHub issues nobody closed) | Added a "Clear stale" button (closes task issues idle >48 h or failed) and hide issues idle >7 days from the list | guard: `tasks-clear-stale` |

## Release, rename and icons

How releases work: [RELEASE.md](RELEASE.md).

| Mistake that happened | Rule | Check |
|---|---|---|
| Version bumped in 2 of 3 files / parallel PRs colliding on version number | PRs never bump versions; publishing does, and all three files must match | CI rules guard (PR) + guard: `version-sync` |
| Updater breaks if repo/owner/branch renamed | Never rename; updater URL keeps `Rubselubs/privat-desktop` | guard: `updater-url` + CI updater-config guard |
| Threads running publish-update.sh after merge, double publishing | Push to main auto-publishes; nobody else publishes | guard: `no-manual-publish` |
| Renaming productName could leave two installs / break updates | Keep identifier + updater URL; hooks.nsh PREINSTALL removes old "Privat Desktop" install and Run entry; publish.yml file name follows productName | guard: `product-rename` |
| Renaming the app (Privat Desktop -> Artex) left the old name/icon on Ruben's PC: updates only reinstall under the new productName, so old shortcuts, uninstall entry and icon cache can linger | Any productName change needs both the installer hook migration and the app's own startup cleanup (`legacy_autostart.rs`) | guard: `rename-cleanup` |
| New KØ app icon (0.15.43) showed as a black blob with faint lines: the master PNG was rendered from an SVG loaded by `file://` inside a `setContent` page, so the image never loaded and the "icon" was a broken-image screenshot; it was never viewed before shipping | Render icon masters by inlining the SVG in the page, and open the generated 128x128@2x.png before committing; the small-size icon is a separate design (red rim, bigger mark) because 16-48 px icons sit on dark taskbars | guard: `icon-not-broken` |
| Task Manager showed a second "Microsoft Edge WebView2" group (~800 MB, windows titled "Privat Desktop") next to Artex after the rename: the old app's WebView2 browser survived its host being killed (it lives in the WebView2 runtime folder, not the install folder) | At startup also kill msedgewebview2 trees whose parent is gone and whose `--webview-exe-name` is not our exe | guard: `legacy-webview-orphans` |
| `guard.js` failed in a fresh Windows clone ("dock.js: startDrag missing") although the code was fine: Git on Windows had checked files out with CRLF, and a check searched for `\n}\n` | `read()` in `guard.js` turns CRLF into LF before any check | manual (run the guard in a clone made with `core.autocrlf=true`) |
| Two threads published at the same time and one version overwrote the other (0.14.44/0.14.45) | One code-changing thread at a time. Only the workflow publishes, and it stops if `updates` changed meanwhile | guard: `no-manual-publish` |
| 22 of 46 logged updates restarted Artex while a game was in front, and an update could stop a running Codex job | The updater waits until 2 minutes after the last game focus and until Codex's work is pushed, and checks again after the download | guard: `safe-updates` |
| "Undo last update" would have reverted a docs-only merge instead of the app change, and could not undo a PR that also changed workflows (found in review 2026-12-22, before it was ever used) | Undo picks the newest change to app files that isn't already undone, and puts back app files only | guard: `safe-updates` |
| An unreadable `settings.json` silently became default settings, and the next save overwrote the old file (found in review, not seen on the PC) | Load through `read_or_restore`: restore the copy, keep the broken file | guard: `settings-backup` |
| After the Artex rename the Files theme's `.bat` files started scripts with the old name, so nothing ran | A `.bat` may only start a script that exists | guard: `bat-targets` |
