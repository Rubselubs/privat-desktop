# Copilot instructions

Follow every rule in [`AGENTS.md`](../AGENTS.md) at the repository root. The most important ones:

- Never publish, bump the version, or touch the `updates` branch / `latest.json`.
- Tauri commands that can create or show a window must be `async` (sync ones deadlock the app).
- All user-facing UI text in English.
- No new autostart apps, services or scheduled tasks.
- No secrets in code. Don't rename the repo (the updater URL depends on it).
- Run `cd src-tauri && cargo check --target x86_64-pc-windows-gnu` and `node --check` on changed JS before finishing.
- Run `node scripts/guard.js`. When you fix a bug, add a row to `docs/LESSONS.md` and a check in `scripts/guard.js` in the same PR.
