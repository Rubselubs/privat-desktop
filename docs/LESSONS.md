# Lessons learned (mistake -> rule -> automatic check)

Every bug that came back more than once lands here. A rule that only lives in a
document gets forgotten, so each lesson should have a **check** in
`scripts/guard.js` (runs in CI on every PR and push; a red CI blocks auto-merge and
auto-publish). Lessons marked "manual" can't be checked cheaply; reviewers must watch them.

| Mistake that happened | Rule | Check |
|---|---|---|
| Sync Tauri command that built a window froze the whole app (0.4.1, 0.14.41 BDO test alert) | Commands that create/show windows are `async fn` | guard: `sync-window-command` |
| Panels forced always-on-top covering games | Only dock, Artex voice overlay, BDO alert, screensaver may force it | guard: `always-on-top` |
| BDO widget had no "Always on top" option after forced always-on-top was removed (it has its own settings, not the shared panel one) | Panels with custom settings must offer the checkbox themselves | guard: `bdo-on-top-option` |
| Tasks #69/#70 never reached GitHub and nothing said why: setup errors (no Git/token/folder) and Codex exit errors were swallowed (`.catch(() => false)`, `Ok(false)`, log-only) | Every failure in the Codex task flow is stored per task and shown as Failed with the reason in Tasks | guard: `task-failures-visible` |
| Version bumped in 2 of 3 files / parallel PRs colliding on version number | PRs never bump versions; publishing does, and all three files must match | CI rules guard (PR) + guard: `version-sync` |
| Updater breaks if repo/owner/branch renamed | Never rename; updater URL keeps `Rubselubs/privat-desktop` | guard: `updater-url` + CI updater-config guard |
| Apps autostarting (Ruben dislikes it) | Only Privat Desktop itself autostarts | guard: `autostart` |
| Windows built without the shared WebView2 folder (memory/perf, profile mixups) | New app windows use `shared_webview::dir` + `ARGS` | guard: `shared-webview` |
| Keys/tokens committed | Secrets only in Credential Manager | guard: `secrets` |
| Threads running publish-update.sh after merge, double publishing | Push to main auto-publishes; nobody else publishes | guard: `no-manual-publish` |
| Settings sections shipped empty / missing (0.15.12 collapsible settings) | After a UI change, check each panel's settings still shows its content | manual (needs a real window) |
| `app.manage()` after a window was created crashed startup | `manage()` first in `setup` | manual |
| Norwegian text shown in the UI | User-facing text is English | manual |
| Panels shifted position when opening from / shrinking back to a bubble (#70) | Remember the bubble spot (`BUBBLE_SPOT`) on expand, restore it on collapse | guard: `bubble-spot` |
| Desktop apps bubble sat under all windows, unreachable after alt-tab; then plain topmost floated over the game (0.15.x PR 74) | Bubble copies the dock/taskbar rule: topmost but hidden while a game is fullscreen (`fullscreen_app_on_primary`), visible on alt-tab/Windows key | guard: `bubble-fullscreen` |
| Dock/bubble stayed visible over borderless-fullscreen games (BDO) | Fullscreen check also asks Windows (`SHQueryUserNotificationState`), not only window-size heuristics | guard: `fullscreen-borderless` |
| Renaming productName could leave two installs / break updates | Keep identifier + updater URL; hooks.nsh PREINSTALL removes old "Privat Desktop" install and Run entry; publish.yml file name follows productName | guard: `product-rename` |
| Renaming the app (Privat Desktop -> Artex) left the old name/icon on Ruben's PC: updates only reinstall under the new productName, so old shortcuts, uninstall entry and icon cache can linger | Any productName change needs both the installer hook migration and the app's own startup cleanup (`legacy_autostart.rs`) | guard: `rename-cleanup` |
| Tasks showed "Working" forever for issues whose PR was merged without closing them, closed-PR branches, and dead tasks | dispatch_list hides issues done via merged PR (codex/task-N or "closes #N"), skips branches of closed PRs, marks 48h-idle issues "Stalled" | guard: `task-stale-working` |

## Habit: every bug fix adds a guard

When you fix a bug that could happen again:
1. Add a row to the table above.
2. If it can be detected by reading code, add a `check(...)` in `scripts/guard.js`.
3. Run `node scripts/guard.js` and make sure it fails without your fix and passes with it.
Put all three in the same PR as the fix.
| Brave music bridge lost after Artex rename: installed extension manifest still named "Jarvis for YouTube Music", so the app no longer found/updated it | When renaming anything matched by name on disk, accept old and new names | guard: `brave-ext-old-name` |
| Codex task failed with only "For more information, try --help" (EU Christmas boss task): CLI error was cut to the last 3 stderr lines, so the "unexpected argument" fallback never ran and the real error was hidden | Keep the error line of CLI failures, detect flag errors on it, and fall back through several flag spellings | guard: `codex-flag-fallback` |
| Music panel lost YouTube Music after long pauses ("Nothing playing"): it found the Brave tab only via Windows media, which disappears when Brave puts a paused background tab to sleep; the bridge also waited on tab timers that Brave slows to once a minute | Extension 1.3.0 reports now playing itself (title, art, time, volume), takes play/pause/next/seek/volume, sets the tab autoDiscardable:false and reloads itself when Artex writes newer files; auto mode prefers YouTube Music when nothing else plays; play with nothing found opens YT Music. YTMD removed | guard: `music-bridge-recovery` |
| Tasks panel showed only "Gemini: error sending request for url (…)": reqwest hides the cause, the brain shared the 60 s GitHub client timeout, and the key was not trimmed | Brain calls use a 180 s client, trim the key, retry once on transport errors, and show timeout/connect/key cause plus the error chain | guard: `brain-net-errors` |
| Music panel stayed empty (no sources, status line blank) after PR 87: every music command awaited Windows media (SMTC) first, and when that service hangs the whole panel hangs with it (log showed no "musikk:" line at all) | Never await SMTC without a timeout: `smtc_guard` runs it on its own thread, waits max 3 s and skips new calls while an old one hangs; YouTube Music playing via the extension skips SMTC entirely; bridge status loads first | guard: `music-smtc-guard` |
| YouTube Music bridge never connected on Ruben's PC (log: "bro: aldri sett") while the extension's CSS worked: Brave (Shields/localhost protection) blocks extension requests to 127.0.0.1, and Windows media hung too, so the panel had no source at all | Bridge goes through native messaging: Brave starts Artex.exe as host (`chrome-extension://` arg, handled in main.rs before Tauri) which relays to the local port; brave.rs registers the host (HKCU NativeMessagingHosts + manifest with the extension IDs); fetch stays as fallback | guard: `music-native-bridge` |
| Win key still opened the Windows Start instead of Artex Start (0.15.37+): the low-level keyboard hook was installed with an empty module handle, which some Windows versions refuse, and nothing caught the case where Windows' Start opened anyway | Install the hook with `GetModuleHandleW(None)` and log the result; after a lone Win press, if StartMenuExperienceHost/SearchHost takes focus within ~0.7 s, close it with Esc and show Artex Start | guard: `start-win-key` |
| Win key still opened Windows' Start after 0.15.43: masking a lone Win press with a dummy key (AutoHotkey style) did not stop Start on Ruben's Windows 11 26H2, and the "close it after" check only ran right after a Win press | Swallow Win always and replay Win+key only for real shortcuts, so Windows never sees a lone Win; keep the hook's setting check in an atomic (Windows drops slow hooks) and re-install the hook every minute; a foreground watcher closes StartMenuExperienceHost whenever it appears and shows Artex Start | guard: `start-win-key` |
| New KØ app icon (0.15.43) showed as a black blob with faint lines: the master PNG was rendered from an SVG loaded by `file://` inside a `setContent` page, so the image never loaded and the "icon" was a broken-image screenshot; it was never viewed before shipping | Render icon masters by inlining the SVG in the page, and open the generated 128x128@2x.png before committing; the small-size icon is a separate design (red rim, bigger mark) because 16-48 px icons sit on dark taskbars | guard: `icon-not-broken` |
| Win key log (0.15.44) showed the hook installed and the press seen, yet Windows' Start still showed and the watcher stayed silent: it only knew StartMenuExperienceHost.exe, but newer Windows 11 builds host Start elsewhere (e.g. ShellHost.exe), and nothing recorded which window took focus | After each lone Win press log every foreground change for 2.5 s (exe, class, title) and treat StartMenuExperienceHost, ShellHost or a Start CoreWindow in that window as Windows' Start; use the log to add the real process if still missed | guard: `start-win-key` |
