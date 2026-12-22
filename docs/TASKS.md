# Tasks panel and Codex flow

The Tasks panel (`src/chat/tasks.js`, window label `chat`) turns a message into a GitHub
issue and lets Codex solve it on the owner's PC. It is **optional**: use it for small,
clearly described changes. Everything else goes to Claude.

## Flow

1. The owner writes or says what they want. The "brain" (Gemini by default) rewrites it into
   a title and description, and `modules/dispatch.rs` creates an issue labelled `task`.
2. The panel starts `codex exec` in the local clone (`modules/autogit.rs`, limit 45 minutes).
   Without the Codex CLI it copies the prompt and opens the Codex app.
3. `autogit.rs` checks every 2 minutes. When Codex is done, or files have been quiet for 8
   minutes, it commits **everything** in the folder to `codex/task-N`, pushes and opens a PR.
4. CI, merge and publishing: [RELEASE.md](RELEASE.md).

## Why it has been unreliable

Codex delivered 3 of the 10 task issues made between 14 and 19 December.

| Cause | Evidence |
|---|---|
| The brain rewrites the request without seeing the code, and the original text isn't saved | Issue #50 only says "Fulfill the latest user request" |
| Codex CLI changed its options | 3 runs failed on unknown flags (#69, #70, #84). Fixed in PR 85 and 86 |
| The Codex plan ran out | "usage limit" on 19 December |
| Screenshots can't be attached | No image support in the flow |
| No retry or resume, and progress is lost when Artex restarts | `TASK_STATE` is only in memory |
| Nobody checks the result before it is published | PR 65 shipped empty settings sections |

## Proposed direction (waiting for the owner's yes): simplify, don't extend

- Save the owner's exact words in the issue, with the rewritten version below them.
- Keep the task state on disk and offer "Try again".
- Show "usage limit" as its own status.
- Commit only files that Codex changed, not everything in the folder.
- Don't build automatic model routing, and don't add paid APIs without the owner's approval.
- Don't sign Artex in with a Claude subscription. Claude work is started in Claude itself.
