// Bro mellom YouTube Music og musikkpanelet i Artex.
// spiller-side.js (i sidens egen verden) leser spilleren og trykker knappene;
// denne fila snakker med utvidelsen, som snakker med appen på 127.0.0.1.
// Long-poll: appen holder svaret til den har en kommando (maks 20 s). Det virker også når
// fanen ligger i bakgrunnen, der Brave bremser vanlige tidtakere til én gang i minuttet.
// Endringer du merker (ny sang, play/pause, volum) sendes i tillegg med en gang.
(() => {
  // Kan bli lagt inn på nytt i samme fane når utvidelsen oppdaterer seg selv: bare den nyeste teller.
  const meg = {};
  window.__artexBro = meg;
  const TAG = "artex";
  const version = chrome.runtime.getManifest().version;
  let status = {};
  let lists = null;
  let dod = false;

  const kropp = (wait) => {
    const now = status.now ? { ...status.now } : null;
    if (now && status.t) now.age = Math.max(0, Math.round(performance.timeOrigin + performance.now() - status.t));
    const body = { repeat: status.repeat ?? null, playing: !!status.playing, now, wait, version, t: status.t };
    if (lists) {
      body.playlists = lists;
      lists = null;
    }
    return body;
  };

  const utfor = (cmds) => {
    for (const c of cmds || []) window.postMessage({ [TAG]: "cmd", ...c }, location.origin);
  };

  async function send(body) {
    try {
      return await chrome.runtime.sendMessage({ t: "pd-bridge", body });
    } catch (e) {
      dod = true; // utvidelsen ble lastet på nytt; den nye kopien tar over
      return null;
    }
  }

  window.addEventListener("message", (e) => {
    if (window.__artexBro !== meg) dod = true;
    if (dod || e.source !== window || !e.data || e.data[TAG] !== "status") return;
    status = e.data;
    if (e.data.playlists) lists = e.data.playlists;
    if (e.data.urgent) send(kropp(false)).then((r) => r && utfor(r.cmds));
  });

  async function loop() {
    while (!dod && window.__artexBro === meg) {
      // Utvidelsen venter selv litt hvis appen ikke svarer, så vi trenger ingen tidtaker her
      // (de bremses i bakgrunnsfaner og var grunnen til at broen sovnet etter lange pauser).
      const r = await send(kropp(true));
      if (r) utfor(r.cmds);
      else if (!dod) await new Promise((ok) => setTimeout(ok, 1000));
    }
  }
  setTimeout(loop, 1500); // la siden og spiller-side.js starte
})();
