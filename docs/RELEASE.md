# Release and update

**Merging to `main` is a production release.** The owner's PC checks 20 seconds after start
and then every 30 minutes, installs quietly and restarts Artex. It waits while a game is in
front or Codex is working.

## Flow

1. A `claude/`, `codex/` or `copilot/` PR gets green CI (`ci.yml`, about 3 minutes): JS
   syntax, `scripts/guard.js`, `cargo check` for Windows. CI does not start the app.
2. `auto-merge.yml` merges it unless it is a draft, and starts `publish.yml`, except when
   only `*.md` or `.github/**` changed.
3. `publish.yml` (about 3.5 minutes) takes the highest of the live and repo version plus one,
   builds with MinGW on Ubuntu, signs, stops if `updates` changed meanwhile, replaces the
   `updates` branch (the new installer plus the four before it) and commits the version to `main`.
4. `updater.rs` reads `latest.json` from `updates` (raw.githubusercontent.com, cached for a
   few minutes), checks the signature and installs. It holds the installation until 2 minutes
   after a game last had focus, and until a background Codex job is pushed (at most 75
   minutes). The log says `Oppdatering: versjon X venter (…)`. After a wait it asks for the
   newest version again. "Game" is the same detection as focus mode (`focus.rs`). In safe
   mode games are not detected, so a fix installs at once.

A push to `main` that only changes `*.md` or `.github/**` does not publish by itself. To
merge docs without a release, keep the PR as a draft until CI is green, mark it ready and
merge it with the owner's approval. Marking it ready does not run CI again.

## What protects the owner

- Only installers signed with our key are accepted. The key is the GitHub secret
  `TAURI_SIGNING_PRIVATE_KEY`. **If it is lost, installed apps can't be updated any more.**
  Changing it needs one release signed with the old key that contains the new public key.
- Before installing, the app saves settings and restores the taskbar and window borders.
- `settings.json` is copied to `settings.backup.json` at every good start, and restored from
  it if it can't be read. The unreadable file is kept as `settings.broken.json`.
- Settings survive because the identifier is fixed. Safe mode catches a failed start
  ([ARCHITECTURE.md](ARCHITECTURE.md)).

## Undo and recovery

- **"Undo last update"** (`rollback.yml`, also in the Tasks panel) reverts the newest
  change to app files on `main` and publishes a new, higher version. It is not a downgrade. It takes roughly 10
  minutes plus the wait for the next check. It leaves `*.md` and
  `.github/**` as they are. Pressing it again undoes the change before that. As of
  2026-12-22 it has never been run for real, only simulated on a copy of the repository.
- **If Artex doesn't start**, the updater can't help: install a known good installer by hand.
  Settings are kept. The `updates` branch holds the last five (from the first release after
  0.15.65); the baseline copy is listed in [HANDOVER.md](HANDOVER.md).
- An older installer updates itself again after 20 seconds. So undo the bad change on GitHub
  first, or stay offline.

## Known gaps (2026-12-22)

| Gap | Evidence |
|---|---|
| Nothing starts the app before it is published | CI only compiles |
| A borderless game outside the known game folders isn't seen as a game | `GAME_DIRS` in `focus.rs` |

The updater itself works: 46 updates in that log and no updater errors. Don't redesign it.

## Building by hand (for testing only)

- Linux: `mingw-w64`, `nsis`, `libayatana-appindicator3-dev`, `libwebkit2gtk-4.1-dev`,
  `libgtk-3-dev`, `librsvg2-dev`, Rust target `x86_64-pc-windows-gnu`, then
  `npx tauri build --target x86_64-pc-windows-gnu`.
- Windows: see `LES-MEG.md`. Don't install the result over the owner's daily app.
