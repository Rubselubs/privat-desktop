// Leser accent.json fra utvidelsesmappa (Artex skriver den når Artex-fargen endres)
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

// Musikkpanelet i Artex: spiller.js sender status hit, vi sender den videre til appen
// (lokalt, 127.0.0.1) og får tilbake kommandoer (tilfeldig, gjenta, play/pause, spilleliste).
const vent = (ms) => new Promise((r) => setTimeout(r, ms));
const vernet = new Set();

chrome.runtime.onMessage.addListener((msg, sender, svar) => {
  if (msg && msg.t === "pd-bridge") {
    // Brave kan "sove" (kaste) bakgrunnsfaner som ikke spiller lyd. Etter en lang pause var
    // YouTube Music da borte for panelet. Be Brave la denne fanen være.
    const tab = sender.tab && sender.tab.id;
    if (tab != null && !vernet.has(tab)) {
      vernet.add(tab);
      chrome.tabs.update(tab, { autoDiscardable: false }).catch(() => vernet.delete(tab));
    }
    sjekkOppdatering();
    fetch("http://127.0.0.1:47811/ytm", {
      method: "POST",
      headers: { "X-PD": "1", "Content-Type": "application/json" },
      body: JSON.stringify(msg.body || {}),
    })
      .then((r) => (r.ok ? r.json() : null))
      .catch(() => null)
      // Appen kjører ikke (eller PC-en har nettopp våknet): vent litt her, ikke i fanen,
      // der tidtakere bremses til én gang i minuttet.
      .then(async (r) => (r || !msg.body?.wait ? r : (await vent(3000), null)))
      .then(svar);
    return true;
  }
});

// ---- Oppdaterer seg selv ----
// Artex skriver nye utgaver av filene rett inn i utvidelsesmappa. En upakket utvidelse leser dem
// først når den lastes på nytt, så vi sjekker versjonen på disken og laster oss selv på nytt.
let sistSjekket = 0;
async function sjekkOppdatering() {
  if (Date.now() - sistSjekket < 5 * 60 * 1000) return;
  sistSjekket = Date.now();
  try {
    const r = await fetch(chrome.runtime.getURL("manifest.json") + "?t=" + Date.now(), { cache: "no-store" });
    const disk = (await r.json()).version;
    if (nyere(disk, chrome.runtime.getManifest().version)) chrome.runtime.reload();
  } catch (e) {}
}
function nyere(a, b) {
  const x = String(a).split(".").map(Number), y = String(b).split(".").map(Number);
  for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
  return false;
}

// Etter en omlasting legges skriptene bare inn i nye faner. Legg dem inn i YouTube Music-faner
// som allerede er åpne, så du slipper å laste siden på nytt (og musikken ikke stopper).
async function leggInn() {
  try {
    const tabs = await chrome.tabs.query({ url: "https://music.youtube.com/*" });
    for (const t of tabs) {
      if (t.discarded) continue;
      chrome.scripting.executeScript({ target: { tabId: t.id }, files: ["spiller-side.js"], world: "MAIN" }).catch(() => {});
      chrome.scripting.executeScript({ target: { tabId: t.id }, files: ["spiller.js"] }).catch(() => {});
    }
  } catch (e) {}
}
chrome.runtime.onInstalled.addListener(leggInn);
chrome.runtime.onStartup.addListener(sjekkOppdatering);
