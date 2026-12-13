// Kjører i YouTube Music sin egen verden (trenger ytcfg). Leser gjenta-modus, om noe spiller,
// og spillelistene i biblioteket ditt, og utfører kommandoer fra musikkpanelet.
// Bruker klassenavn, ikke knappetekst, så det virker uansett språk i YouTube Music.
(() => {
  const TAG = "privat-desktop";

  // YouTube Music spør "Vil du forlate siden?" når den lastes på nytt mens noe spiller.
  // Vi noterer sidens beforeunload-lyttere så vi kan fjerne dem når panelet bytter spilleliste.
  const forlat = [];
  const add = EventTarget.prototype.addEventListener;
  EventTarget.prototype.addEventListener = function (type, fn, opt) {
    if (type === "beforeunload" && this === window) forlat.push([fn, opt]);
    return add.call(this, type, fn, opt);
  };
  function utenSporsmal() {
    for (const [fn, opt] of forlat) window.removeEventListener("beforeunload", fn, opt);
    forlat.length = 0;
    window.onbeforeunload = null;
  }

  // Bytt spilleliste inne i appen (uten å laste siden på nytt); ellers last siden uten spørsmål.
  function apne(id) {
    const app = document.querySelector("ytmusic-app");
    const endpoint = { watchEndpoint: { playlistId: id } };
    try {
      if (app && typeof app.navigate_ === "function") app.navigate_(endpoint);
      else if (app) app.dispatchEvent(new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail: { endpoint } }));
    } catch (e) {}
    setTimeout(() => {
      if (new URL(location.href).searchParams.get("list") === id) return;
      utenSporsmal();
      location.assign("https://music.youtube.com/watch?list=" + encodeURIComponent(id));
    }, 1500);
  }

  const bar = () => document.querySelector("ytmusic-player-bar");
  const knapp = (k) => {
    const b = bar();
    if (!b) return null;
    return b.querySelector(`.${k} button`) || b.querySelector(`.${k}`);
  };

  function repeatMode() {
    const b = bar();
    if (!b) return null;
    let m = b.repeatMode || b.getAttribute("repeat-mode_") || b.getAttribute("repeat-mode");
    if (!m) {
      const k = knapp("repeat");
      const t = (k && (k.closest(".repeat") || k).getAttribute("title")) || (k && k.getAttribute("aria-label")) || "";
      if (!t) return null;
      m = /one|1|én|en sang/i.test(t) ? "ONE" : /all|alle/i.test(t) ? "ALL" : "NONE";
    }
    return { NONE: "off", ALL: "all", ONE: "one" }[String(m).toUpperCase()] || null;
  }

  // ---- Spillelistene i biblioteket (YouTube Music sitt eget API, med innloggingen din) ----
  async function sapisidHash() {
    const c = document.cookie.match(/(?:^|;\s*)(?:__Secure-3PAPISID|SAPISID)=([^;]+)/);
    if (!c) return null;
    const ts = Math.floor(Date.now() / 1000);
    const buf = await crypto.subtle.digest("SHA-1", new TextEncoder().encode(`${ts} ${c[1]} ${location.origin}`));
    const hex = [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
    return `SAPISIDHASH ${ts}_${hex}`;
  }

  function finn(o, ut, tokens) {
    if (!o || typeof o !== "object") return;
    if (Array.isArray(o)) return o.forEach((x) => finn(x, ut, tokens));
    const r = o.musicTwoRowItemRenderer || o.musicResponsiveListItemRenderer;
    if (r) {
      const id =
        r.navigationEndpoint?.browseEndpoint?.browseId ||
        r.title?.runs?.[0]?.navigationEndpoint?.browseEndpoint?.browseId ||
        "";
      const navn = (r.title?.runs || r.flexColumns?.[0]?.musicResponsiveListItemFlexColumnRenderer?.text?.runs || [])
        .map((t) => t.text)
        .join("");
      if (id.startsWith("VL") && navn) ut.push({ id: id.slice(2), name: navn });
    }
    const tok = o.nextContinuationData?.continuation || o.continuationCommand?.token;
    if (tok) tokens.push(tok);
    for (const k in o) finn(o[k], ut, tokens);
  }

  async function bibliotek() {
    const ut = [];
    try {
      await fraApi(ut);
    } catch (e) {}
    // Lista i sidemenyen som reserve/tillegg.
    for (const a of document.querySelectorAll('ytmusic-guide-renderer a[href*="list="]')) {
      const id = new URL(a.href, location.href).searchParams.get("list");
      const navn = (a.querySelector(".title") || a).textContent.trim();
      if (id && navn) ut.push({ id, name: navn });
    }
    const sett = new Set();
    return ut.filter((p) => !sett.has(p.id) && sett.add(p.id));
  }

  async function fraApi(ut) {
    const cfg = window.ytcfg;
    if (!cfg || !cfg.get) return;
    const key = cfg.get("INNERTUBE_API_KEY");
    const context = cfg.get("INNERTUBE_CONTEXT");
    if (!key || !context) return;
    const auth = await sapisidHash();
    const headers = { "Content-Type": "application/json", "X-Goog-AuthUser": String(cfg.get("SESSION_INDEX") || 0), "X-Origin": location.origin };
    if (auth) headers.Authorization = auth;
    let body = { context, browseId: "FEmusic_liked_playlists" };
    for (let side = 0; side < 8; side++) {
      const r = await fetch(`/youtubei/v1/browse?key=${key}&prettyPrint=false`, { method: "POST", headers, body: JSON.stringify(body), credentials: "include" });
      if (!r.ok) break;
      const tokens = [];
      finn(await r.json(), ut, tokens);
      if (!tokens.length) break;
      body = { context, continuation: tokens[0] };
    }
  }

  let lister = null;
  let sistHentet = 0;
  async function oppdaterLister() {
    sistHentet = Date.now();
    try {
      const l = await bibliotek();
      if (l && l.length) lister = l;
    } catch (e) {}
  }

  function status() {
    const v = document.querySelector("video");
    const s = { [TAG]: "status", repeat: repeatMode(), playing: !!(v && !v.paused) };
    if (lister) {
      s.playlists = lister;
      lister = null; // sendes én gang; neste henting sender på nytt
    }
    window.postMessage(s, location.origin);
    if (Date.now() - sistHentet > 10 * 60 * 1000) oppdaterLister();
  }
  setInterval(status, 700);

  window.addEventListener("message", (e) => {
    if (e.source !== window || !e.data || e.data[TAG] !== "cmd") return;
    const c = e.data.cmd;
    if (c === "shuffle" || c === "repeat") {
      const k = knapp(c);
      if (k) k.click();
      setTimeout(status, 250);
    } else if (c === "open" && e.data.id) {
      apne(String(e.data.id));
    } else if (c === "refresh") {
      oppdaterLister();
    }
  });
})();
