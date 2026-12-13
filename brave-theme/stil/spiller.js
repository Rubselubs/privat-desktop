// Bro mellom YouTube Music og musikkpanelet i Privat Desktop.
// spiller-side.js (i sidens egen verden) leser spilleren og trykker knappene;
// denne fila snakker med utvidelsen, som snakker med appen på 127.0.0.1.
(() => {
  const TAG = "privat-desktop";
  let status = {};
  let lists = null;
  let sentLists = 0;
  window.addEventListener("message", (e) => {
    if (e.source !== window || !e.data || e.data[TAG] !== "status") return;
    status = e.data;
    if (e.data.playlists) {
      lists = e.data.playlists;
      sentLists = 0;
    }
  });
  let busy = false;
  async function tick() {
    if (busy) return;
    busy = true;
    const body = { repeat: status.repeat ?? null, playing: !!status.playing };
    if (lists && Date.now() - sentLists > 30000) {
      body.playlists = lists;
      sentLists = Date.now();
    }
    try {
      const r = await chrome.runtime.sendMessage({ t: "pd-bridge", body });
      for (const c of (r && r.cmds) || []) window.postMessage({ [TAG]: "cmd", ...c }, location.origin);
    } catch (e) {
      clearInterval(timer); // utvidelsen ble lastet på nytt
    }
    busy = false;
  }
  const timer = setInterval(tick, 700);
})();
