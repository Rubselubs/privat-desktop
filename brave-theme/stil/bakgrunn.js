// Leser accent.json fra utvidelsesmappa (Privat Desktop skriver den når Jarvis-fargen endres)
// og lagrer fargen i chrome.storage, så alle YT Music-/Docs-faner bytter farge med en gang.
async function hent() {
  try {
    const r = await fetch(chrome.runtime.getURL("accent.json") + "?t=" + Date.now(), { cache: "no-store" });
    const a = await r.json();
    if (typeof a.jh !== "number" || typeof a.js !== "number") return null;
    const { accent } = await chrome.storage.local.get("accent");
    if (!accent || accent.jh !== a.jh || accent.js !== a.js) await chrome.storage.local.set({ accent: a });
    return a;
  } catch (e) {
    return null;
  }
}

chrome.runtime.onMessage.addListener((msg, _sender, svar) => {
  if (msg === "jarvis-accent") {
    hent().then(svar);
    return true;
  }
});
chrome.runtime.onStartup.addListener(hent);
chrome.runtime.onInstalled.addListener(hent);
