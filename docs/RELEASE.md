# Release and update

**Merging to `main` is a production release.** The owner's PC checks 20 seconds after start
and then every 30 minutes, installs quietly and restarts Artex.

## Flow

1. A `claude/`, `codex/` or `copilot/` PR gets green CI (`ci.yml`, about 3 minutes): JS
   syntax, `scripts/guard.js`, `cargo check` for Windows. CI does not start the app.
2. `auto-merge.yml` merges it unless it is a draft, and starts `publish.yml`. This also
   happens for docs-only PRs today.
3. `publish.yml` (about 3.5 minutes) takes the highest of the live and repo version plus one,
   builds with MinGW on Ubuntu, signs, stops if `updates` changed meanwhile, replaces the
   `updates` branch and commits the version to `main`.
4. `updater.rs` reads `latest.json` from `updates` (raw.githubusercontent.com, cached for a
   few minutes), checks the signature and installs.

A push to `main` that only changes `*.md` or `.github/**` does not publish by itself. To
merge docs without a release, keep the PR as a draft until CI is green, mark it ready and
merge it with the owner's approval. Marking it ready does not run CI again.

## What protects the owner

- Only installers signed with our key are accepted. The key is the GitHub secret
  `TAURI_SIGNING_PRIVATE_KEY`. **If it is lost, installed apps can't be updated any more.**
  Changing it needs one release signed with the old key that contains the new public key.
- Before installing, the app saves settings and restores the taskbar and window borders.
- Settings survive because the identifier is fixed. Safe mode catches a failed start
  ([ARCHITECTURE.md](ARCHITECTURE.md)).

## Undo and recovery

- **"Undo last update"** (`rollback.yml`, also in the Tasks panel) reverts the newest change
  on `main` and publishes a new, higher version. It is not a downgrade. It takes roughly 10
  minutes plus the wait for the next check. As of 2026-12-22 it has never been run.
- **If Artex doesn't start**, the updater can't help: install a known good installer by hand.
  Settings are kept. `updates` holds only the newest one; the baseline copy is listed in
  [HANDOVER.md](HANDOVER.md).
- An older installer updates itself again after 20 seconds. So undo the bad change on GitHub
  first, or stay offline.

## Known gaps (2026-12-22)

| Gap | Evidence |
|---|---|
| Updates install during games | 22 of 46 updates in the owner's log (13 to 20 December) came while a game was in front |
| An update can restart Artex while Codex is working | `updater.rs` doesn't check `CODEX_BUSY` |
| Nothing starts the app before it is published | CI only compiles |
| Docs-only merges publish a new version | `auto-merge.yml` always starts `publish.yml` |
| No older installers and no tags | `updates` is replaced every time |

The updater itself works: 46 updates in that log and no updater errors. Don't redesign it.

## Building by hand (for testing only)

- Linux: `mingw-w64`, `nsis`, `libayatana-appindicator3-dev`, `libwebkit2gtk-4.1-dev`,
  `libgtk-3-dev`, `librsvg2-dev`, Rust target `x86_64-pc-windows-gnu`, then
  `npx tauri build --target x86_64-pc-windows-gnu`.
- Windows: see `LES-MEG.md`. Don't install the result over the owner's daily app.
