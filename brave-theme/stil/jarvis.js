// Jarvis-farge i YouTube Music og Google Docs: setter --jh/--js (fargetone/metning, som i
// Privat Desktop) og gir PWA-vinduets tittellinje en mørk Jarvis-farge (meta theme-color).
(() => {
  const html = document.documentElement;
  let a = { jh: 354, js: 1 };
  const style = document.createElement("style");
  style.id = "jarvis-accent";

  function tittelfarge() {
    return `hsl(${a.jh} ${Math.round(45 * a.js)}% 6%)`;
  }
  function sett(ny) {
    if (!ny || typeof ny.jh !== "number" || typeof ny.js !== "number") return;
    a = ny;
    style.textContent = `:root{--jh:${a.jh}deg !important;--js:${a.js} !important}`;
    if (!style.isConnected) html.appendChild(style);
    meta();
  }

  // Siden setter egen theme-color (tittellinja i appvinduet); vi overstyrer den.
  let egen = null;
  function meta() {
    if (!document.head) return;
    const farge = tittelfarge();
    for (const m of document.head.querySelectorAll('meta[name="theme-color"]')) {
      if (m !== egen) m.remove();
    }
    if (!egen) {
      egen = document.createElement("meta");
      egen.name = "theme-color";
    }
    if (egen.content !== farge) egen.content = farge;
    if (!egen.isConnected) document.head.appendChild(egen);
  }
  // Vakt: sidene bygger <head> om underveis. Følg bare html (barn) og head, ikke hele siden.
  let fulgtHead = null;
  const hodeVakt = new MutationObserver(meta);
  new MutationObserver(() => {
    if (!style.isConnected) html.appendChild(style);
    if (document.head && document.head !== fulgtHead) {
      fulgtHead = document.head;
      hodeVakt.observe(fulgtHead, { childList: true, subtree: true, attributes: true, attributeFilter: ["content"] });
      meta();
    }
  }).observe(html, { childList: true });

  sett(a);
  chrome.storage.local.get("accent").then((r) => sett(r.accent)).catch(() => {});
  chrome.storage.onChanged.addListener((c) => c.accent && sett(c.accent.newValue));

  // Spør etter fila hvert 3. sekund mens fanen vises (fanger fargebytte fra Privat Desktop).
  const sjekk = () => {
    if (document.visibilityState !== "visible") return;
    try {
      chrome.runtime.sendMessage("jarvis-accent").then(sett).catch(() => {});
    } catch (e) {
      clearInterval(t); // utvidelsen ble lastet på nytt
    }
  };
  const t = setInterval(sjekk, 3000);
  sjekk();
})();
