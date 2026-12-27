// Guard checks: every rule here exists because a real mistake happened before.
// Runs in CI on every push/PR (fast, no build). Run locally: node scripts/guard.js
// To add a rule: add a check() below + a line in docs/LESSONS.md.
const fs = require('fs');
const path = require('path');
const root = path.join(__dirname, '..');
const fails = [];
const check = (name, fn) => { try { const m = fn(); if (m && m.length) m.forEach(x => fails.push(`[${name}] ${x}`)); } catch (e) { fails.push(`[${name}] guard crashed: ${e.message}`); } };
const walk = (d, ext, out = []) => { for (const f of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, f.name); if (f.isDirectory()) { if (!['target', 'node_modules', '.git'].includes(f.name)) walk(p, ext, out); } else if (ext.some(e => f.name.endsWith(e))) out.push(p); } return out; };
const rel = p => path.relative(root, p).replace(/\\/g, '/');
const rs = walk(path.join(root, 'src-tauri/src'), ['.rs']);
// Git on Windows can check files out with CRLF; the checks below expect LF.
const read = p => fs.readFileSync(p, 'utf8').replace(/\r\n/g, '\n');

// 1. Sync Tauri commands must not create windows (froze the app: 0.4.1, 0.14.41).
check('sync-window-command', () => {
  const out = [];
  for (const f of rs) {
    const lines = read(f).split('\n');
    for (let i = 0; i < lines.length; i++) {
      if (!/#\[tauri::command\]/.test(lines[i])) continue;
      let j = i + 1; while (j < lines.length && !/\bfn\s+\w+/.test(lines[j])) j++;
      const sig = lines[j] || ''; if (/\basync\s+fn\b/.test(sig)) continue;
      let k = j + 1; while (k < lines.length && !/^}/.test(lines[k])) k++;
      const body = lines.slice(j, k + 1).join('\n');
      if (/WebviewWindowBuilder|WebviewWindow::builder|panels::(create|open|show|ensure|toggle)|\.show\(\)/.test(body))
        out.push(`${rel(f)}:${j + 1} sync #[tauri::command] creates/shows a window -> make it "async fn" (sync ones deadlock the app)`);
    }
  }
  return out;
});

// 2. Only these may force always_on_top(true): dock, apps bubble (hidden in fullscreen like the dock), Artex voice overlay, BDO alert, screensaver.
check('always-on-top', () => {
  const ok = ['modules/dock/', 'modules/bubble/', 'modules/jarvis/', 'modules/bdo.rs', 'modules/screensaver/', 'modules/lockscreen.rs'];
  return rs.filter(f => /\.always_on_top\(true\)/.test(read(f)) && !ok.some(o => rel(f).includes(o)))
    .map(f => `${rel(f)} forces always_on_top(true). Panels must not (only dock, apps bubble, Artex, BDO alert, screensaver).`);
});

// 2b. The BDO widget has its own settings (no shared panel.js), so it must keep its own checkbox.
check('bdo-on-top-option', () => {
  const html = read(path.join(root, 'src/bdo/bdo.html'));
  return /id="onTop"/.test(html) ? [] : ['src/bdo/bdo.html lost the "Always on top" checkbox (BDO has no shared settings).'];
});

// 2b. Codex CLI flag fallback must see the real error line.
check('codex-flag-fallback', () => {
  const ag = read(path.join(root, 'src-tauri/src/modules/autogit.rs'));
  const out = [];
  if (!/CLI_USAGE_ERR/.test(ag) || !/fn codex_help/.test(ag) || !/"--sandbox", "workspace-write"/.test(ag)) out.push('autogit.rs run_codex must probe `codex exec --help` and fall back through --full-auto, --sandbox workspace-write, and no flag.');
  if (/errtxt\.lines\(\)\.rev\(\)\.take\(3\)\.collect::<Vec<_>>\(\)\.join\(" \| "\)/.test(ag)) out.push('autogit.rs trims codex errors to the last 3 lines, hiding the "unexpected argument" line.');
  return out;
});

// 2b. Brain (Gemini) transport errors must be readable and not die at 60s.
check('brain-net-errors', () => {
  const d = read(path.join(root, 'src-tauri/src/modules/dispatch.rs'));
  const out = [];
  if (!/fn net_msg/.test(d) || !/fn brain_client/.test(d)) out.push('dispatch.rs brain must use brain_client() (long timeout) and net_msg() (readable cause) instead of raw reqwest errors.');
  return out;
});

// 2c. Codex task failures must be visible: no swallowed invoke errors, no silent fallback, state shown in the list.
check('task-failures-visible', () => {
  const js = read(path.join(root, 'src/chat/tasks.js'));
  const ag = read(path.join(root, 'src-tauri/src/modules/autogit.rs'));
  const dp = read(path.join(root, 'src-tauri/src/modules/dispatch.rs'));
  const out = [];
  if (/dispatch_codex_run[^\n]*\.catch\(\(\) => false\)/.test(js)) out.push('tasks.js swallows dispatch_codex_run errors with .catch(() => false) (silent copy fallback).');
  if (/let Some\(\(app, _g, dir\)\) = dir else \{ return Ok\(false\) \}/.test(ag)) out.push('autogit.rs returns Ok(false) when setup fails; return the error and set_state(failed).');
  if (!/task_state\(/.test(dp)) out.push('dispatch.rs no longer shows autogit task_state (failure reasons) in the list.');
  return out;
});

// 11. Product rename must keep the installer migration and the in-app cleanup.
check('rename-cleanup', () => {
  const f = [];
  if (!/Uninstall\\Privat Desktop/.test(read(path.join(root, 'src-tauri/windows/hooks.nsh')))) f.push('hooks.nsh lost the old-install migration.');
  if (!fs.existsSync(path.join(root, 'src-tauri/src/legacy_autostart.rs')) || !/legacy_autostart::start/.test(read(path.join(root, 'src-tauri/src/lib.rs')))) f.push('legacy_autostart cleanup is not started in lib.rs.');
  return f;
});

// 2d. Tasks must not show "Working" forever: finished/closed/stale work has to clear.
check('task-stale-working', () => {
  const dp = read(path.join(root, 'src-tauri/src/modules/dispatch.rs'));
  const out = [];
  if (!/task_done\(/.test(dp)) out.push('dispatch.rs: open issues whose PR is merged must be hidden (task_done).');
  if (!/"stalled"/.test(dp)) out.push('dispatch.rs: old issues with no activity must become "stalled", not "working".');
  if (!/closed_prs\.iter\(\)\.any/.test(dp)) out.push('dispatch.rs: codex/ branches that belong to a closed PR must not show as Working.');
  return out;
});

// 3. Version numbers must agree across the three files.
check('version-sync', () => {
  const a = JSON.parse(read(path.join(root, 'package.json'))).version;
  const b = JSON.parse(read(path.join(root, 'src-tauri/tauri.conf.json'))).version;
  const c = (read(path.join(root, 'src-tauri/Cargo.toml')).match(/^version\s*=\s*"([^"]+)"/m) || [])[1];
  return a === b && b === c ? [] : [`versions differ: package.json ${a}, tauri.conf.json ${b}, Cargo.toml ${c}`];
});

// 4. Updater URL depends on the repo name (never rename).
check('updater-url', () => {
  const t = read(path.join(root, 'src-tauri/tauri.conf.json'));
  return /Rubselubs\/privat-desktop/i.test(t) ? [] : ['updater endpoint no longer points to Rubselubs/privat-desktop'];
});

// 5. No new autostart entries besides the app's own plugin.
check('autostart', () => rs.filter(f => /CurrentVersion\\+Run|schtasks[^;]*\"\/create\"|RunOnce|shell:startup|\\Startup\\/i.test(read(f)) && !/lockscreen|autostart/.test(rel(f)))
  .map(f => `${rel(f)} looks like it adds a Windows startup entry. Only Privat Desktop itself may autostart.`));

// 6. Windows must use the shared WebView2 folder (and not be built without it).
check('shared-webview', () => rs.filter(f => !/shared_webview\.rs/.test(f)).flatMap(f => {
  const t = read(f); const n = (t.match(/WebviewWindowBuilder::new\([^)]*WebviewUrl::App/g) || []).length; const s = (t.match(/shared_webview::dir/g) || []).length;
  return n > s ? [`${rel(f)}: ${n} app window builders (external login windows are exempt) but only ${s} use shared_webview::dir (rule 8 in AGENTS.md)`] : [];
}));

// 6b. The rename cleanup must also kill the old app's orphaned WebView2 processes.
check('legacy-webview-orphans', () => /msedgewebview2\.exe[\s\S]*webview-exe-name/.test(read(path.join(root, 'src-tauri/src/legacy_autostart.rs'))) ? [] : ['legacy_autostart.rs no longer kills orphaned old msedgewebview2 processes']);

// 6c. Tasks panel must be able to clear stalled tasks and expire abandoned ones, or the list fills up with dead entries.
check('tasks-clear-stale', () => {
  const d = read(path.join(root, 'src-tauri/src/modules/dispatch.rs'));
  const errs = [];
  if (!/fn dispatch_clear_stale/.test(d)) errs.push('dispatch_clear_stale missing');
  if (!/> 168\.0/.test(d)) errs.push('dispatch_list no longer hides issues idle for 7 days');
  if (!/dispatch_clear_stale/.test(read(path.join(root, 'src-tauri/src/lib.rs')))) errs.push('dispatch_clear_stale not registered in lib.rs');
  if (!/clearStale/.test(read(path.join(root, 'src/chat/tasks.js')))) errs.push('Clear stale button not wired in tasks.js');
  return errs;
});

// 7. No secrets in the repo.
check('secrets', () => {
  const files = [...walk(path.join(root, 'src'), ['.js', '.html', '.css', '.json']), ...rs, path.join(root, 'src-tauri/tauri.conf.json')];
  return files.filter(f => /ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|sk-[A-Za-z0-9]{32,}|AIza[0-9A-Za-z_-]{35}|BEGIN (RSA |EC )?PRIVATE KEY/.test(read(f)))
    .map(f => `${rel(f)} contains something that looks like a secret/API key`);
});

// 8. Publishing is automatic: nothing but the publish workflow may run the publish script.
check('no-manual-publish', () => {
  const wf = path.join(root, '.github/workflows');
  return fs.readdirSync(wf).filter(n => n !== 'publish.yml' && n !== 'rollback.yml' && /publish-update\.sh/.test(read(path.join(wf, n))))
    .map(n => `${n} runs publish-update.sh; only publish.yml publishes`);
});

// 9. Collapsing a panel to a bubble must restore the remembered bubble spot (not keep top-left fixed).
check('bubble-spot', () => {
  const f = rs.find(f => /panels\.rs$/.test(f));
  return f && !/BUBBLE_SPOT/.test(read(f)) ? ['panels.rs: panel_collapse must remember/restore the bubble position (BUBBLE_SPOT), else bubbles drift when opening/closing'] : [];
});

// 10b. Fullscreen detection must also catch borderless-fullscreen games (BDO).
check('fullscreen-borderless', () => {
  const f = rs.find(f => /modules\/dock\/win\.rs$/.test(f));
  return f && !/SHQueryUserNotificationState/.test(read(f)) ? ['dock/win.rs: fullscreen_app_on_primary must use SHQueryUserNotificationState so borderless fullscreen games count'] : [];
});

// 10. The apps bubble must follow the dock's fullscreen-hide rule, not float over games (PR 74 mistake).
check('bubble-fullscreen', () => {
  // Archived (not compiled) since the Start menu replaced it; the rule applies if it is ever restored to src-tauri/src/modules/bubble/.
  const f = rs.find(f => /modules\/bubble\/mod\.rs$/.test(f));
  return f && !/fullscreen_app_on_primary/.test(read(f)) ? ['bubble/mod.rs: topmost bubble must hide with win::fullscreen_app_on_primary() like the dock'] : [];
});

// 11. Rename safety: productName Artex needs the migration hook (old "Privat Desktop" install removed, autostart moved),
// and identifier/updater must stay so existing installs still auto-update.
check('product-rename', () => {
  const out = []; const c = read(path.join(root, 'src-tauri/tauri.conf.json'));
  if (!/"identifier":\s*"com\.privatdesktop\.app"/.test(c)) out.push('tauri.conf.json: identifier must stay com.privatdesktop.app (settings + updater depend on it)');
  const h = read(path.join(root, 'src-tauri/windows/hooks.nsh'));
  if (/"productName":\s*"Artex"/.test(c) && !/NSIS_HOOK_PREINSTALL[\s\S]*Uninstall\\Privat Desktop/.test(h)) out.push('hooks.nsh: PREINSTALL must remove the old "Privat Desktop" install (else two installs after update)');
  const pw = read(path.join(root, '.github/workflows/publish.yml'));
  const name = (c.match(/"productName":\s*"([^"]+)"/) || [])[1];
  if (name && !pw.includes(`$B/${name}_`)) out.push(`publish.yml must copy "$B/${name}_<ver>_x64-setup.exe" (productName is "${name}")`);
  return out;
});

// 12. Already-installed Brave extension still carries the old manifest name until the app rewrites it.
check('brave-ext-old-name', () => /Jarvis for YouTube Music/.test(read(path.join(root, 'src-tauri/src/modules/borders/brave.rs'))) ? [] : ['borders/brave.rs must still match the old "Jarvis for YouTube Music" extension name, else installed extensions never get updated after the rename']);

// 13. Music panel lost YouTube Music after long pauses: it only knew it via Windows media (SMTC), which
// Brave drops when the tab sleeps/discards. The extension must report "now playing" itself, keep the tab
// from being discarded, update itself, and the long-poll loop must not wait on throttled tab timers.
check('music-bridge-recovery', () => {
  const out = [];
  const side = read(path.join(root, 'brave-theme/stil/spiller-side.js'));
  const bro = read(path.join(root, 'brave-theme/stil/spiller.js'));
  const sw = read(path.join(root, 'brave-theme/stil/bakgrunn.js'));
  const bridge = read(path.join(root, 'src-tauri/src/modules/music/bridge.rs'));
  if (!/now:\s*n\b/.test(side) || !/navigator\.mediaSession/.test(side)) out.push('spiller-side.js must send what is playing (now) from navigator.mediaSession');
  if (!/body\["now"\]/.test(bridge)) out.push('music/bridge.rs must read "now" from the extension');
  if (!/autoDiscardable:\s*false/.test(sw)) out.push('bakgrunn.js must mark YouTube Music tabs autoDiscardable:false');
  if (!/chrome\.runtime\.reload\(\)/.test(sw)) out.push('bakgrunn.js must reload itself when Artex writes a newer version to disk');
  if (/setTimeout\(ok,\s*3000\)|vent\(3000\)/.test(bro)) out.push('spiller.js must not wait 3 s in the tab between polls (tab timers sleep in the background); wait in bakgrunn.js');
  return out;
});

// 14. Windows media (SMTC) calls can hang forever; the music panel must never await them directly.
check('music-smtc-guard', () => {
  const t = read(path.join(root, 'src-tauri/src/modules/music/mod.rs'));
  return /blocking\(\s*(move\s*\|\|\s*)?smtc::(resolve_id|list|state)/.test(t) ? ['music/mod.rs: call smtc::resolve_id/list/state through smtc_guard (timeout), not blocking()'] : [];
});

// 14b. Presses in the music widget got stuck for up to 20 s when the bridge only gave commands to a tab that "is playing".
check('music-command-owner', () => {
  const out = [];
  const bridge = read(path.join(root, 'src-tauri/src/modules/music/bridge.rs'));
  const mod = read(path.join(root, 'src-tauri/src/modules/music/mod.rs'));
  if (!/b\.queue\.is_empty\(\) \|\| !b\.owns\(tab\)/.test(bridge) || !/if b\.owns\(tab\)/.test(bridge)) out.push('music/bridge.rs must hand commands to the tab that owns the player (owns), not only to one that is playing');
  if (!/t <= self\.last_t/.test(bridge)) out.push('music/bridge.rs must ignore status older than the last one (t)');
  if (!/body\.tab\s*=/.test(read(path.join(root, 'brave-theme/stil/bakgrunn.js')))) out.push('bakgrunn.js must send the tab id with every report');
  if (!/Some\(_\) if !manual => smtc_background\(/.test(mod)) out.push('music/mod.rs must not wait for Windows media while YouTube Music is paused');
  if (!/command\(state\.playing \? "play" : "pause"\)/.test(read(path.join(root, 'src/music/music.js')))) out.push('music.js must send play/pause explicitly, not a blind toggle');
  return out;
});

// 15. Brave blocks extension requests to 127.0.0.1, so the YouTube Music bridge must keep its native-messaging route.
check('music-native-bridge', () => {
  const out = [];
  const main = read(path.join(root, 'src-tauri/src/main.rs'));
  const sw = read(path.join(root, 'brave-theme/stil/bakgrunn.js'));
  const man = read(path.join(root, 'brave-theme/stil/manifest.json'));
  const brave = read(path.join(root, 'src-tauri/src/modules/borders/brave.rs'));
  if (!/native_host_requested\(\)/.test(main)) out.push('main.rs must run the native-messaging host before Tauri starts');
  if (!/connectNative\("com\.artex\.ytm"\)/.test(sw)) out.push('bakgrunn.js must try chrome.runtime.connectNative("com.artex.ytm")');
  if (!/"nativeMessaging"/.test(man)) out.push('extension manifest needs the nativeMessaging permission');
  if (!/native::register\(/.test(brave)) out.push('borders/brave.rs must register the native-messaging host');
  return out;
});

// Artex Start: Win key hook needs a module handle and a fallback that closes Windows' own Start.
check('start-win-key', () => {
  const f = path.join(root, 'src-tauri/src/modules/dock/start.rs');
  if (!fs.existsSync(f)) return [];
  const t = read(f); const out = [];
  if (!/GetModuleHandleW\(None\)[\s\S]*SetWindowsHookExW\(WH_KEYBOARD_LL/.test(t)) out.push('start.rs: install WH_KEYBOARD_LL with GetModuleHandleW(None), not an empty module');
  if (!/EVENT_SYSTEM_FOREGROUND/.test(t)) out.push('start.rs: the foreground watcher that closes Windows\' own Start (SetWinEventHook EVENT_SYSTEM_FOREGROUND) is gone');
  if (/fn win_key_enabled\(\)[^}]*SettingsState/.test(t)) out.push('start.rs: win_key_enabled() must read an atomic, not Settings (Windows drops slow hooks)');
  if (!/name == "searchhost\.exe"/.test(t) || !/fn forget_win/.test(t)) out.push('start.rs: Windows\' Start on 26H2 is SearchHost "Search"; the guard must close it after a lone Win press and spare intentional searches (forget_win)');
  if (!/fn release_if_stale/.test(t) || !/SetTimer\(None, 0, 250/.test(t)) out.push('start.rs: Win must be released by a watchdog when its key-up is missed (release_if_stale + 250 ms timer), else every key becomes a Win shortcut');
  if (!/let is_f24 = k\.vkCode == VK_F24/.test(t) || !/fn remap_active/.test(t)) out.push('start.rs: with "Block Windows Start completely" the physical Win key arrives as F24 (Scancode Map); the hook must treat F24 as Win');
  const hook = t.slice(t.indexOf('unsafe extern "system" fn proc_'), t.indexOf('fn win_combo'));
  if (/key\(win_vk\(\)|key\(VK_LWIN\.0, 0, KEYEVENTF_EXTENDEDKEY\)\s*,\s*key\(k\./.test(hook)) out.push('start.rs: the hook must never inject Win-down for Win+key combos (a missed Win-up locked every key as a Win shortcut); run the shortcut itself in win_combo');
  if (!/forget_win\(\);\s*hide_win\(&w\);\s*return;/.test(t)) out.push('start.rs: closing Artex Start with Win must call forget_win() first, else the Start watcher sees the next foreground window and re-opens it');
  if (!/DWMWA_TRANSITIONS_FORCEDISABLED/.test(t) || !/static HIDING/.test(t)) out.push('start.rs: Artex Start must blank itself before hiding and disable DWM fades, else the old menu flashes when it opens');
  if (!/fn spawn_kb/.test(t) || !/static BEAT/.test(t)) out.push('start.rs: the keyboard hook needs its own thread with a heartbeat and a restart guard (Win and Win+R died until Artex restarted in 0.15.57)');
  if (/fn proc_[\s\S]*?crate::logfile::write[\s\S]*?fn win_combo/.test(t)) out.push('start.rs: no file logging inside the keyboard hook callback; use log() (async)');
  if (!/static OPEN/.test(t) || !/fn present/.test(t)) out.push('start.rs: toggle must use its own OPEN state and present() (forced focus over games), else a second Win press reopened instead of closing');
  if (/fn present[\s\S]*?win::focus\(/.test(t.slice(t.indexOf('fn present'), t.indexOf('fn force_foreground')))) out.push('start.rs: present() must not use the Alt-key focus trick (it put the menu in menu mode, lost focus and closed it at once)');
  if (!/RegisterHotKey\(None, 0xA57/.test(t)) out.push('start.rs: keep the F24 RegisterHotKey fallback; the keyboard hook can\'t see keys while an admin window (BDO) has focus');
  if (!/HOOK_F24\.load/.test(t)) out.push('start.rs: the F24 hotkey fallback must ignore presses the hook already saw (else one press opened and closed the menu)');
  if (!/fn win_alone[\s\S]*?!open && crate::modules::focus::game_in_front\(\)[\s\S]*?DOUBLE_MS/.test(t) || (t.match(/super::toggle_async\(/g) || []).length !== 1) out.push('start.rs: every lone Win press must go through win_alone(), which needs a double press while a game has focus (button mashing in BDO opened Artex Start)');
  if (/game_in_front|win_alone\((?!app, at\)\))/.test(hook)) out.push('start.rs: the game check opens a process and is too slow for the keyboard hook callback; run win_alone() on its own thread');
  if (!/LockWorkStation/.test(t)) out.push('start.rs: Win+L can\'t be injected with SendInput; the hook must call LockWorkStation itself');
  if (!/startmenuexperiencehost\.exe/.test(t)) out.push('start.rs: lost the fallback that closes Windows\' own Start after a lone Win press');
  return out;
});

// Every window shares lock.js, which turns off the browser's own right-click menu.
check('no-browser-menu', () => {
  const out = [];
  const lock = read(path.join(root, 'src/shared/lock.js'));
  if (!/addEventListener\("contextmenu"[\s\S]*?preventDefault\(\)[\s\S]*?if \(!T\) return;/.test(lock)) out.push('shared/lock.js must block the browser right-click menu (right-clicks in BDO opened it on the widgets)');
  for (const d of fs.readdirSync(path.join(root, 'src'))) {
    const dir = path.join(root, 'src', d); if (!fs.statSync(dir).isDirectory()) continue;
    for (const f of fs.readdirSync(dir).filter((x) => x.endsWith('.html'))) {
      if (!/shared\/lock\.js/.test(read(path.join(dir, f)))) out.push(`src/${d}/${f} must load shared/lock.js`);
    }
  }
  return out;
});

// App icon must not be the broken-image render that shipped in 0.15.43 (rendered the SVG via file:// and never looked).
check('icon-not-broken', () => {
  const crypto = require('crypto'); const out = [];
  for (const f of ['icon.png', 'app-icon.png', '128x128@2x.png']) {
    const p = path.join(root, 'src-tauri/icons', f); if (!fs.existsSync(p)) continue;
    if (crypto.createHash('md5').update(fs.readFileSync(p)).digest('hex') === '58998c8aae230c03592223df293cc96f') out.push(`${f} is the broken-image render; regenerate the icon (inline the SVG, look at the PNG)`);
  }
  return out;
});

// A locked dock must still launch apps on click (the lock early-returned before the click handler existed, 0.15.53).
check('dock-lock-click', () => {
  const t = read('src/dock/dock.js');
  const m = t.match(/function startDrag[\s\S]*?\n}\n/);
  if (!m) return ['dock.js: startDrag missing'];
  return /WLock\?\.locked\)\s*\{[\s\S]*?launch\(/.test(m[0]) ? [] : ['dock.js: when widgets are locked startDrag must still launch the app on pointerup'];
});

// The transparent part of the dock window must let the mouse through, and fit() must measure the dock
// with offsetWidth (getBoundingClientRect follows the scale transform and clipped the last app).
check('dock-passthrough', () => {
  const m = [];
  const rsT = read('src-tauri/src/modules/dock/mod.rs');
  const js = read('src/dock/dock.js');
  if (!/fn spawn_passthrough[\s\S]*set_ignore_cursor_events/.test(rsT)) m.push('dock/mod.rs: transparent dock area must pass the mouse through');
  if (!/fn spawn_passthrough[\s\S]*hidden_for_fullscreen[\s\S]*set_ignore_cursor_events/.test(rsT)) m.push('dock/mod.rs: passthrough must not toggle the window flag while the dock is hidden for fullscreen (tao re-shows it over the game)');
  if (!/invoke\("dock_hit_rect"/.test(js)) m.push('dock.js: must report the visible dock rect (dock_hit_rect)');
  const f = js.match(/function fit\(\)[\s\S]*?\n}\n/);
  if (!f || /getBoundingClientRect/.test(f[0])) m.push('dock.js: fit() must use offsetWidth, not getBoundingClientRect');
  if (/function magnify/.test(js)) m.push('dock.js: icons must not grow on hover (cursor near the dock triggered it)');
  return m;
});

// Icons that Windows can't give right after boot must be retried, or the letter stays until restart.
check('dock-icon-retry', () => /ICON_RETRY\.length\) setTimeout/.test(read('src/dock/dock.js')) ? [] : ['dock.js: setIcon must retry when iconFor gives nothing']);

// The Claude button opens the desktop app, so it must light up for that app, not only for the web panel.
check('claude-button-on', () => /claudeApp \|\| claudePanel/.test(read('src/dock/dock.js')) && /claude: win::claude_open\(\)/.test(read('src-tauri/src/modules/dock/mod.rs')) ? [] : ['the Claude button must light up when the Claude desktop app is open']);

// "Follow the wallpaper": grey wallpapers give silver, and turning it on applies the color at once.
check('accent-follow', () => {
  const t = read('src/wallpaper/wallpaper.js');
  return /GREY_ACCENT;/.test(t) && /listen\("accent-auto"/.test(t) ? [] : ['wallpaper.js: grey wallpapers must give GREY_ACCENT, and accent-auto must report the color at once'];
});

// The boss timer obeys the widget lock but has its own settings page, so it needs the lock switches too.
check('bdo-lock-option', () => {
  const h = read('src/bdo/bdo.html'), j = read('src/bdo/bdo.js');
  return /id="lock"/.test(h) && /id="autolock"/.test(h) && /widgets_lock_set", \{ manual/.test(j) && /widgets_lock_set", \{ auto/.test(j) ? [] : ['the boss timer settings must have both widget lock switches'];
});

// Updates must not interrupt a game or a Codex job, and there must be a way back.
check('safe-updates', () => {
  const out = [];
  const up = read(path.join(root, 'src-tauri/src/updater.rs'));
  const wf = n => read(path.join(root, '.github/workflows', n));
  if (/\.download_and_install\(/.test(up) || !/focus::game_within/.test(up) || !/autogit::job_active/.test(up)) out.push('updater.rs must wait for games and Codex (hold_reason), also between download and install');
  if (!/let _job = JobGuard;/.test(read(path.join(root, 'src-tauri/src/modules/autogit.rs')))) out.push('autogit.rs: the Codex thread must hold JobGuard, else updates wait after a crash');
  if (!/tail -n 4/.test(wf('publish.yml'))) out.push('publish.yml must keep the last five installers on the updates branch');
  if (!/outputs\.app != '0'/.test(wf('auto-merge.yml'))) out.push('auto-merge.yml must not publish docs-only merges');
  if (!/APP=\(\. ':!\*\.md' ':!\.github'\)/.test(wf('rollback.yml'))) out.push('rollback.yml must skip docs-only merges, else Undo reverts docs instead of the app change');
  return out;
});

// Unreadable settings.json must be restored from the copy, never silently replaced by defaults.
check('settings-backup', () => {
  const s = read(path.join(root, 'src-tauri/src/settings.rs'));
  return /read_or_restore\(&path\)/.test(s) && /settings\.backup\.json/.test(s) && /settings\.broken\.json/.test(s) ? [] : ['settings.rs must load through read_or_restore (backup + broken copy)'];
});

// The .bat files must start scripts that exist (the Artex rename left them pointing at old names).
check('bat-targets', () => walk(root, ['.bat']).filter(p => !rel(p).startsWith('archive/')).flatMap(p =>
  [...read(p).matchAll(/%~dp0([^"%\r\n]+\.ps1)/g)].filter(m => !fs.existsSync(path.join(path.dirname(p), m[1].replace(/\\/g, '/')))).map(m => `${rel(p)} starts ${m[1]}, which doesn't exist`)));

if (fails.length) { console.error('GUARD FAILED:\n' + fails.join('\n')); process.exit(1); }
console.log('guard: all checks passed');
