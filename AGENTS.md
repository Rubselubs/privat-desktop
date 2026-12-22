# Rules for AI coding agents (Copilot, Codex, Claude, …)

Artex (formerly Privat Desktop; repo, bundle identifier and updater URL keep the old name on purpose so auto-update keeps working; productName is Artex, with hooks.nsh migrating the old install) is a Windows 11 desktop overlay app (Tauri 2). One person uses it
every day, so a broken build or a frozen app is a real problem. Read this before
you change anything.

## Stack

- Tauri 2. Rust in `src-tauri/`, plain HTML/CSS/JS in `src/` (no bundler, no
  framework, `window.__TAURI__` global).
- Each panel is its own frameless window, created in Rust (`src-tauri/src/panels.rs`).
- Settings live in `src-tauri/src/settings.rs` (`#[serde(default)]` structs, so
  new fields need a `Default`).
- Code comments and log lines may be Norwegian. **All user-facing UI text must be
  English.**

## Hard rules (never break these)

1. **Never publish by hand.** Do not run `publish-update.sh`, do not push to the
   `updates` branch, do not touch `latest.json`, and do not bump the version in
   `tauri.conf.json` / `Cargo.toml` / `package.json`. Merging to `main` publishes through
   the workflow, and the owner's PC installs it within about 30 minutes
   ([docs/RELEASE.md](docs/RELEASE.md)). So a merge is a production release.
2. **Any Tauri command that can create, show or build a window must be `async`.**
   A sync command that built a window deadlocked the whole app on Windows (0.4.1,
   0.14.41). If unsure, make it async.
3. Every `app.manage(...)` goes at the top of `setup` in `lib.rs`, before any
   window is created. Calling `state()` before `manage()` crashed the app at start.
4. Don't rename the repository, the `Rubselubs` owner or the `updates` branch. The
   auto-updater URL in `tauri.conf.json` depends on them.
5. No new autostart entries, background services or scheduled tasks. Only Artex itself
   starts with Windows.
6. Never put API keys, tokens or the signing key in code, settings.json or logs.
   Keys go in Windows Credential Manager via `modules/chat/keys.rs`.
7. Never resize or re-region the dock window. Popups get their own window.
8. New windows must use the shared WebView2 folder:
   `.data_directory(crate::shared_webview::dir(app)).additional_browser_args(crate::shared_webview::ARGS)`.
9. Keep it light: no heavy new dependencies, no polling faster than needed. The
   owner plays games on this PC.
10. **Ask the owner first** (open the PR as a draft) for: architecture changes, removing or
    changing how an established feature works, changes to the updater, installer or
    workflows, new services or costs, and anything that deletes data. Drafts are never
    auto-merged. Ordinary bug fixes and small requested changes can go out as normal PRs.
11. One code-changing piece of work at a time. Start from the latest `main`, and check for
    open PRs that touch the same files.
12. On the owner's PC, stay inside the project folder. Don't change Windows settings, other
    apps or the installed Artex, and don't read personal files or credentials.

## Mistakes are guarded automatically

Past mistakes and the rule that stops each one are listed by area in
[`docs/LESSONS.md`](docs/LESSONS.md). Read the section for the area you
change. Many have an automatic check in `scripts/guard.js`, which CI runs on every PR (red
CI = no auto-merge). Run `node scripts/guard.js` before opening a PR.

**When you fix a bug, in the same PR add a row to `docs/LESSONS.md` and, if it can be
detected from code, a check in `scripts/guard.js`.**

## Before you open a pull request

- `node scripts/guard.js` must pass.
- `cd src-tauri && cargo check --target x86_64-pc-windows-gnu` must pass (CI runs it).
- Every changed `.js` file must pass `node --check`.
- Keep the change small and focused on the issue. Don't reformat unrelated code.
- Describe in the PR what you changed and how the owner can test it on Windows.
  Most code here can't be run on Linux, so say clearly what is untested. Never write
  "tested" for something that was only compiled or previewed.

## Codex on the owner's PC

The app (`modules/autogit.rs`) handles git for Codex: when the files in the local
folder have been quiet for 8 minutes it commits them to `codex/task-N`, pushes, and
opens the PR. So Codex should only edit files and should not run git commands that change
anything. Green CI on a `codex/`, `claude/` or `copilot/` PR (not a draft) makes
`auto-merge.yml` merge and publish it. The whole flow: [docs/TASKS.md](docs/TASKS.md).

## Code Review Rules

- Flag any sync `#[tauri::command]` that may create or show a window.
- Flag secrets, version bumps, changes to the updater config, or new autostart.
- Flag English-UI violations (Norwegian text shown to the user).
- Flag anything that could freeze the main thread or spin a tight loop.
