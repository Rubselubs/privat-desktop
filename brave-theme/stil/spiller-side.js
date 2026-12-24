// Kjører i YouTube Music sin egen verden (trenger ytcfg). Leser gjenta-modus, om noe spiller,
// og spillelistene i biblioteket ditt, og utfører kommandoer fra musikkpanelet.
// Bruker klassenavn, ikke knappetekst, så det virker uansett språk i YouTube Music.
// 1.3.0: sender også hva som spilles (tittel, artist, bilde, tid, volum), så panelet finner
// YouTube Music selv om Windows-medier har mistet økta etter en lang pause.
(() => {
  // Ny merkelapp i 1.3.0, så en gammel kopi av skriptet som fortsatt kjører i fanen
  // (etter at utvidelsen ble lastet på nytt) ikke også reagerer på kommandoene.
  const TAG = "artex";
  // Hvis utvidelsen legger skriptet inn på nytt i samme fane, er det bare den nyeste som teller.
  const meg = {};
  window.__artexSpiller = meg;
  const aktiv = () => window.__artexSpiller === meg;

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
    return b.querySelector(`.${k} button`) || b.querySelector(`.${k}`) || b.querySelector(`#${k}`);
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

  // ---- Hva som spilles ----
  const video = () => document.querySelector("video");
  const spiller = () => document.getElementById("movie_player");

  function naa() {
    const v = video();
    const md = navigator.mediaSession && navigator.mediaSession.metadata;
    const b = bar();
    let title = (md && md.title) || "";
    let artist = (md && md.artist) || "";
    let album = (md && md.album) || "";
    let art = "";
    if (md && md.artwork && md.artwork.length) {
      const best = [...md.artwork].sort((a, c) => (parseInt(c.sizes) || 0) - (parseInt(a.sizes) || 0))[0];
      art = best.src || "";
    }
    if (!title && b) {
      title = (b.querySelector(".title") || {}).textContent || "";
      const by = b.querySelector(".byline");
      if (by) artist = by.textContent.split("•")[0].trim();
      const img = b.querySelector("img.image, .thumbnail img");
      if (img && img.src && !img.src.startsWith("data:")) art = img.src;
    }
    let vol = null;
    try {
      const p = spiller();
      if (p && typeof p.getVolume === "function") vol = Math.round(p.getVolume());
    } catch (e) {}
    if (vol == null && v) vol = Math.round(v.volume * 100);
    const dur = v && isFinite(v.duration) ? v.duration : 0;
    return {
      title: title.trim(),
      artist: artist.trim(),
      album: album.trim(),
      art,
      pos: v ? v.currentTime || 0 : 0,
      dur,
      playing: !!(v && !v.paused && !v.ended),
      vol,
      next: !!knapp("next-button"),
      prev: !!knapp("previous-button"),
    };
  }

  let sist = "";
  function status(haster) {
    if (!aktiv()) return;
    const n = naa();
    // t = når dette ble lest, så appen kan kaste meldinger som kommer fram i feil rekkefølge.
    const s = { [TAG]: "status", t: performance.timeOrigin + performance.now(), repeat: repeatMode(), playing: n.playing, now: n };
    // "haster" = noe du merker endret seg (ny sang, play/pause, volum): send med en gang,
    // ikke vent på neste runde. Resten går med den vanlige runden.
    const nokkel = [n.title, n.artist, n.playing, n.vol, n.art].join("|");
    s.urgent = !!haster || nokkel !== sist;
    sist = nokkel;
    if (lister) {
      s.playlists = lister;
      lister = null; // sendes én gang; neste henting sender på nytt
    }
    window.postMessage(s, location.origin);
    if (Date.now() - sistHentet > 10 * 60 * 1000) oppdaterLister();
  }
  setInterval(() => status(false), 700);
  // Mediehendelser kommer også når fanen ligger i bakgrunnen (der tidtakere bremses til én gang i minuttet).
  for (const ev of ["play", "playing", "pause", "ended", "loadedmetadata", "seeked", "volumechange", "emptied"]) {
    document.addEventListener(ev, () => status(true), true);
  }

  function trykk(k) {
    const el = knapp(k);
    if (el) el.click();
    return !!el;
  }

  function settVolum(v) {
    v = Math.max(0, Math.min(100, Math.round(Number(v) || 0)));
    const p = spiller();
    try {
      if (p && typeof p.setVolume === "function") {
        p.setVolume(v);
        if (v > 0 && typeof p.unMute === "function") p.unMute();
      } else if (video()) video().volume = v / 100;
    } catch (e) {}
    // Hold YouTube Music sin egen volumslider i takt, ellers hopper den tilbake.
    const sl = document.querySelector("ytmusic-player-bar #volume-slider");
    if (sl) {
      try {
        sl.value = v;
        sl.dispatchEvent(new CustomEvent("change", { bubbles: true, composed: true }));
      } catch (e) {}
    }
  }

  window.addEventListener("message", (e) => {
    if (!aktiv() || e.source !== window || !e.data || e.data[TAG] !== "cmd") return;
    const c = e.data.cmd;
    const v = video();
    if (c === "shuffle" || c === "repeat") {
      trykk(c);
    } else if (c === "playPause" || c === "play" || c === "pause") {
      const paused = !v || v.paused;
      if ((c === "play" && !paused) || (c === "pause" && paused)) return status(true);
      if (!trykk("play-pause-button") && v) paused ? v.play() : v.pause();
    } else if (c === "next") {
      trykk("next-button");
    } else if (c === "previous") {
      trykk("previous-button");
    } else if (c === "seek" && v) {
      const t = Math.max(0, Number(e.data.value) || 0);
      const p = spiller();
      if (p && typeof p.seekTo === "function") p.seekTo(t, true);
      else v.currentTime = t;
    } else if (c === "volume") {
      settVolum(e.data.value);
    } else if (c === "open" && e.data.id) {
      apne(String(e.data.id));
    } else if (c === "refresh") {
      oppdaterLister();
    }
    setTimeout(() => status(true), 250);
  });
  status(true);
})();
