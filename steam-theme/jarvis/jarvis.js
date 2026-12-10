// Jarvis-tema for Steam: henter accent.css på nytt med jevne mellomrom, så Steam
// bytter farge med en gang du velger ny Jarvis-farge i Privat Desktop
// (uten å starte Steam på nytt). Gjør ingenting annet.
const ACCENT_URL = new URL("./accent.css", import.meta.url).href;
const STYLE_ID = "jarvis-accent-live";
let last = null;

async function refresh() {
  if (document.hidden) return;
  try {
    const res = await fetch(ACCENT_URL + "?t=" + Date.now(), { cache: "no-store" });
    if (!res.ok) return;
    const css = await res.text();
    if (css === last || !css.includes(":root")) return;
    last = css;
    let el = document.getElementById(STYLE_ID);
    if (!el) {
      el = document.createElement("style");
      el.id = STYLE_ID;
    }
    el.textContent = css;
    // Sist i <head>, så den vinner over den gamle fargen
    document.head.appendChild(el);
  } catch (_) {
    /* Steam laster fortsatt, prøv igjen neste gang */
  }
}

refresh();
setInterval(refresh, 3000);
document.addEventListener("visibilitychange", refresh);
