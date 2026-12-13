// Bro mellom YouTube Music og musikkpanelet i Privat Desktop.
// spiller-side.js (i sidens egen verden) leser spilleren og trykker knappene;
// denne fila snakker med utvidelsen, som snakker med appen på 127.0.0.1.
// Long-poll: appen holder svaret til den har en kommando (maks 20 s). Det virker også når
// fanen ligger i bakgrunnen, der Brave bremser vanlige tidtakere til én gang i minuttet.
(() => {
  const TAG = "privat-desktop";
  const version = chrome.runtime.getManifest().version;
  let status = {};
  let lists = null;
  window.addEventListener("message", (e) => {
    if (e.source !== window || !e.data || e.data[TAG] !== "status") return;
    status = e.data;
    if (e.data.playlists) lists = e.data.playlists;
  });
  const vent = (ms) => new Promise((r) => setTimeout(r, ms));

  async function loop() {
    await vent(1500); // la siden og spiller-side.js starte
    for (;;) {
      const body = { repeat: status.repeat ?? null, playing: !!status.playing, wait: true, version };
      if (lists) {
        body.playlists = lists;
        lists = null;
      }
      let r;
      try {
        r = await chrome.runtime.sendMessage({ t: "pd-bridge", body });
      } catch (e) {
        return; // utvidelsen ble lastet på nytt
      }
      if (!r) {
        await vent(3000); // appen kjører ikke
        continue;
      }
      const cmds = r.cmds || [];
      for (const c of cmds) window.postMessage({ [TAG]: "cmd", ...c }, location.origin);
      if (cmds.length) await vent(500); // send ny gjenta-modus etter trykket
    }
  }
  loop();
})();
