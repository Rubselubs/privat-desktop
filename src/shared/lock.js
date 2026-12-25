// Widgetlås: når det er på, kan paneler, bobler og dock-widgets ikke dras/flyttes (klikk virker som vanlig).
// Låsen er på manuelt (⚙ i dock / panelinnstillinger) eller automatisk mens et spill har fokus.
(() => {
  const T = window.__TAURI__;
  const W = { locked: false, subs: [] };
  window.WLock = W;
  W.onChange = (f) => { W.subs.push(f); f(W.locked); };
  const set = (v) => { W.locked = !!v; document.documentElement.classList.toggle("wlocked", W.locked); W.subs.forEach((f) => f(W.locked)); };
  // Blokker Tauris dra-på-topplinje (og alt annet med data-tauri-drag-region) mens låst.
  window.addEventListener("mousedown", (e) => {
    if (W.locked && e.target instanceof Element && e.target.hasAttribute("data-tauri-drag-region")) e.stopPropagation();
  }, true);
  // Nettleserens egen høyreklikkmeny (Back / Refresh / Save as / Print) skal aldri vises: et
  // høyreklikk i BDO som traff en widget åpnet den og tok fokus fra spillet. Tekstfelt beholder
  // den (lim inn), men ikke mens et spill har fokus. Egne menyer (dock, tray, Start) virker som før.
  window.addEventListener("contextmenu", (e) => {
    const text = e.target instanceof Element && e.target.closest("input, textarea, [contenteditable]");
    if (W.locked || !text) e.preventDefault();
  }, true);
  if (!T) return;
  const load = () => T.core.invoke("widgets_lock_get").then((v) => { W.manual = v.manual; W.auto = v.auto; set(v.locked); });
  load().catch(() => {});
  T.event.listen("widgets-locked", () => load().catch(() => {}));
})();
