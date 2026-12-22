# Claude

Artex is a Windows 11 desktop overlay app (Tauri 2, Rust and plain JavaScript). One person
uses it every day, so a broken build or a frozen app is a real problem.

Always read [AGENTS.md](AGENTS.md): every rule applies. Then read only what the task needs:

| Doc | Read it when |
|---|---|
| [docs/HANDOVER.md](docs/HANDOVER.md) | You start: current state, what is unconfirmed, next steps |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | You need to find code or understand a design decision |
| [docs/LESSONS.md](docs/LESSONS.md) | You change something: only the section for that area |
| [docs/RELEASE.md](docs/RELEASE.md) | You touch versions, workflows, the installer or the updater |
| [docs/TASKS.md](docs/TASKS.md) | You touch the Tasks panel or the Codex flow |

- Run `node scripts/guard.js` before pushing. When you fix a bug, add a guard check and a
  lessons row in the same PR.
- Do not bump the version or publish: **merging to main publishes to the owner's PC.**
- Say exactly what you tested and where. `cargo check` on Linux is not a Windows test, and a
  browser preview with mocked Tauri is not the real app.
- When a change alters the state, architecture or release flow, update that doc in the same
  PR. Don't create a second document for the same subject.
