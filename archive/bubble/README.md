# Archived: desktop apps bubble

Removed from the app when the Artex Start menu replaced it. Nothing here is compiled or loaded, so it costs no memory.

To restore:
1. `git mv archive/bubble/bubble.rs src-tauri/src/modules/bubble/mod.rs` and `git mv archive/bubble/ui src/bubble`
2. Add `pub mod bubble;` to `src-tauri/src/modules/mod.rs`.
3. In `lib.rs` call `modules::bubble::start(&handle);` in setup (inside `if !safe`) and register `bubble_get`, `bubble_save`, `bubble_add_apps`, `bubble_pin`, `bubble_enabled`, `bubble_set_enabled`, `bubble_resize`.
4. In `src/dock/dock.js` re-add the "Add to the desktop bubble" menu items and the "App bubble on the desktop" toggle (see git history of this PR).

Keep the fullscreen-hide rule (guard `bubble-fullscreen`). Settings (`BubbleSettings`) were left in `settings.rs` so old settings still load.
