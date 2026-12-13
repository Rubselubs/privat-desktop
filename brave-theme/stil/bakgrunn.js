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

// Musikkpanelet i Privat Desktop: spiller.js sender status hit, vi sender den videre til appen
// (lokalt, 127.0.0.1) og får tilbake kommandoer (tilfeldig, gjenta, åpne spilleliste).
chrome.runtime.onMessage.addListener((msg, _sender, svar) => {
  if (msg && msg.t === "pd-bridge") {
    fetch("http://127.0.0.1:47811/ytm", {
      method: "POST",
      headers: { "X-PD": "1", "Content-Type": "application/json" },
      body: JSON.stringify(msg.body || {}),
    })
      .then((r) => (r.ok ? r.json() : null))
      .then(svar, () => svar(null));
    return true;
  }
});
