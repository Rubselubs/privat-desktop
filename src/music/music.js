// Musikkpanelet: henter status fra Rust hvert sekund og sender knappetrykk.

const $ = (id) => document.getElementById(id);

const el = {
  art: $("art"), artEmpty: $("artEmpty"), title: $("title"), artist: $("artist"),
  progress: $("progress"), play: $("play"), prev: $("prev"), next: $("next"),
  volume: $("volume"), volIcon: $("volIcon"), volTarget: $("volTarget"), volBox: document.querySelector(".volume"),
  error: $("error"), source: $("source"), refreshSources: $("refreshSources"),
  shuffle: $("shuffle"), repeat: $("repeat"),
};

const seek = { drag: null, hover: null, to: 0, at: 0, until: 0 };
let state = null;           // siste status fra Rust
let lastPoll = 0;           // når vi sist fikk status
let volumeBusyUntil = 0;    // ikke overskriv volum-slideren mens du drar i den
let lastVolumeBeforeMute = 50;

const VOLUME_LABEL = { ytm: "YTM", app: "App", system: "PC" };
const VOLUME_HINT = {
  ytm: "The volume inside YouTube Music",
  app: "The volume of just this app (like in the Windows volume mixer). The game isn't affected.",
  system: "The master volume of the whole PC (couldn't find the app in the volume mixer)",
};

// Du trykket nettopp play/pause: vis det med en gang, til spilleren har rukket å svare.
// Holdes minst til `from`: ved raske trykk kan et gammelt svar tilfeldigvis stemme.
const want = { playing: null, from: 0, until: 0 };

// Bare én henting om gangen, ellers kan et gammelt svar komme sist og overskrive et nytt.
let polling = false, pollAgain = false;
async function poll() {
  if (polling) {
    pollAgain = true;
    return;
  }
  polling = true;
  do {
    pollAgain = false;
    try {
      const s = await invoke("music_get_state");
      state = s;
      lastPoll = performance.now();
      if (want.playing != null) {
        if ((s.playing === want.playing && lastPoll > want.from) || lastPoll > want.until) want.playing = null;
        else s.playing = want.playing;
      }
      render();
    } catch (e) {
      showError(String(e));
    }
  } while (pollAgain);
  polling = false;
}

function showError(msg) {
  el.error.textContent = msg || "";
  el.error.classList.toggle("hidden", !msg);
}

function render() {
  const s = state;
  if (!s) return;
  panel.setTitle(s.sourceName ? `Music · ${s.sourceName}` : "Music");

  if (s.hasMedia && s.title) {
    el.title.textContent = s.title;
    el.artist.textContent = [s.artist, s.album].filter(Boolean).join(" · ") || " ";
  } else {
    el.title.textContent = "Nothing playing";
    el.artist.textContent = s.canLaunch ? "Press play to open YouTube Music" : "Start music in YouTube Music or the browser";
  }

  if (s.thumbnail) {
    if (el.art.getAttribute("src") !== s.thumbnail) el.art.src = s.thumbnail;
    el.art.classList.remove("hidden");
    el.artEmpty.classList.add("hidden");
  } else {
    el.art.removeAttribute("src");
    el.art.classList.add("hidden");
    el.artEmpty.classList.remove("hidden");
  }

  panel?.setBubbleClass("paused", !s.playing);
  document.getElementById("playIcon").setAttribute("d", s.playing ? "M7 5h4v14H7zM13 5h4v14h-4z" : "M8 5v14l11-7z");
  el.play.disabled = !s.hasMedia && !s.canLaunch;
  el.prev.disabled = !s.hasMedia || !s.canPrev;
  el.next.disabled = !s.hasMedia || !s.canNext;

  const hasVol = s.volume !== null && s.volume !== undefined;
  el.volBox.classList.toggle("disabled", !hasVol);
  if (hasVol && performance.now() > volumeBusyUntil) {
    el.volume.value = s.volume;
    setVolIcon(s.volume);
  }
  el.volTarget.textContent = VOLUME_LABEL[s.volumeTarget] || "";
  el.volBox.title = VOLUME_HINT[s.volumeTarget] || "Volume";

  for (const b of [el.shuffle, el.repeat]) b.disabled = !s.hasMedia;
  el.shuffle.classList.toggle("on", s.shuffle === true);
  el.repeat.classList.toggle("on", s.repeat === "all" || s.repeat === "one");
  el.repeat.classList.toggle("one", s.repeat === "one");
  el.repeat.title = { all: "Repeat: all", one: "Repeat: one song", off: "Repeat: off" }[s.repeat] || "Repeat";

  showError(s.error);
  renderProgress();
}

// Fremdriftslinja går jevnt mellom hver henting.
function renderProgress() {
  const s = state;
  if (!s || !s.duration) {
    el.progress.style.width = "0";
    return;
  }
  let pos = s.position;
  if (s.playing) pos += (performance.now() - lastPoll) / 1000;
  if (seek.drag != null) pos = seek.drag * s.duration;
  else if (seek.until > performance.now()) pos = seek.to + (s.playing ? (performance.now() - seek.at) / 1000 : 0);
  const pct = Math.min(100, (pos / s.duration) * 100);
  el.progress.style.width = pct + "%";
  $("progressKnob").style.left = pct + "%";
  if (seek.hover == null && seek.drag == null) setTimeLabel(pct / 100, s.duration, pos);
}

function setVolIcon(v) {
  const waves = document.getElementById("volWaves");
  waves.setAttribute("d", v == 0 ? "M16 9l6 6M22 9l-6 6" : v < 50 ? "M16 8.5a5 5 0 0 1 0 7" : "M16 8.5a5 5 0 0 1 0 7M18.5 6a8.5 8.5 0 0 1 0 12");
}

async function command(cmd, value) {
  try {
    await invoke("music_command", { cmd, value });
    showError("");
  } catch (e) {
    showError(String(e));
  }
  setTimeout(poll, 250);
}

// Sier "play" eller "pause" ut fra det du ser, ikke "bytt": da kan to trykk aldri oppheve hverandre.
function playPause() {
  if (!state?.hasMedia) return command("playPause"); // åpner YouTube Music
  const now = performance.now();
  if (state.playing) state.position += (now - lastPoll) / 1000;
  lastPoll = now;
  state.playing = !state.playing;
  want.playing = state.playing;
  want.from = now + 500;
  want.until = now + 2000;
  render();
  command(state.playing ? "play" : "pause");
}
el.play.addEventListener("click", playPause);
el.prev.addEventListener("click", () => {
  // Enten starter sangen på nytt eller så kommer den forrige: begge begynner på 0.
  seek.to = 0;
  seek.at = performance.now();
  seek.until = seek.at + 1000;
  renderProgress();
  command("previous");
});
el.next.addEventListener("click", () => command("next"));
el.shuffle.addEventListener("click", () => {
  // YouTube Music sier ikke om tilfeldig er på, så blink knappen kort.
  if (state && state.shuffle == null) {
    el.shuffle.classList.add("on");
    setTimeout(() => el.shuffle.classList.toggle("on", state?.shuffle === true), 600);
  }
  command("shuffle");
});
el.repeat.addEventListener("click", () => command("repeat"));

let volTimer = null;
el.volume.addEventListener("input", () => {
  volumeBusyUntil = performance.now() + 1500;
  setVolIcon(el.volume.value);
  clearTimeout(volTimer);
  volTimer = setTimeout(() => command("volume", Number(el.volume.value)), 80);
});
// Scroll med musehjulet over panelet for å endre volum.
document.querySelector(".player").addEventListener("wheel", (e) => {
  if (el.volBox.classList.contains("disabled")) return;
  e.preventDefault();
  const v = Math.max(0, Math.min(100, Number(el.volume.value) + (e.deltaY < 0 ? 5 : -5)));
  el.volume.value = v;
  el.volume.dispatchEvent(new Event("input"));
}, { passive: false });
el.volIcon.addEventListener("click", () => {
  const v = Number(el.volume.value);
  if (v > 0) lastVolumeBeforeMute = v;
  el.volume.value = v > 0 ? 0 : lastVolumeBeforeMute;
  el.volume.dispatchEvent(new Event("input"));
});

// ---------- Innstillinger: kilde ----------

async function loadSources() {
  // Broen først: den svarer selv om Windows-medier henger.
  invoke("music_bridge_status").then((t) => ($("bridgeStatus").textContent = t), (e) => ($("bridgeStatus").textContent = "error: " + e));
  const settings = await invoke("get_settings");
  const sources = await invoke("music_list_sources");
  // "ytmd" (YouTube Music Desktop) er fjernet; den betyr nå Automatisk.
  const current = settings.music.source === "ytmd" ? "auto" : settings.music.source;
  const opts = [
    { id: "auto", name: "Automatic (YouTube Music first)" },
    ...sources.map((s) => ({ id: s.id, name: s.name + (s.playing ? " ▶" : "") })),
  ];
  if (!opts.some((o) => o.id === current)) {
    opts.push({ id: current, name: current === "ytm" ? "YouTube Music (Brave, not open now)" : "(not open now)" });
  }
  el.source.innerHTML = "";
  for (const o of opts) {
    const opt = document.createElement("option");
    opt.value = o.id;
    opt.textContent = o.name;
    opt.selected = o.id === current;
    el.source.appendChild(opt);
  }
}

el.source.addEventListener("change", async () => {
  await invoke("music_set_source", { source: el.source.value });
  poll();
});
el.refreshSources.addEventListener("click", loadSources);

// ---------- Spillelister ----------

const pl = { view: document.querySelector("[data-view=playlists]"), btn: $("plBtn"), list: $("plList"), add: $("plAdd"), empty: $("plEmpty") };
const mainView = document.querySelector("[data-view=main]");
const gearBtn = document.querySelector("[data-action=settings]");

function showPlaylists(open) {
  if (open && !document.querySelector("[data-view=settings]").classList.contains("hidden")) gearBtn.click();
  pl.view.classList.toggle("hidden", !open);
  mainView.classList.toggle("hidden", open);
  pl.btn.classList.toggle("active", open);
  if (open) loadPlaylists();
}

async function loadPlaylists() {
  let items = [];
  try {
    items = await invoke("music_playlists");
  } catch (e) {
    showError(String(e));
  }
  pl.list.innerHTML = "";
  for (const p of items) {
    const row = document.createElement("div");
    row.className = "pl";
    row.title = "Play " + p.name;
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = p.name;
    const x = document.createElement("button");
    x.className = "x";
    x.textContent = "×";
    x.title = "Remove from this list";
    x.addEventListener("click", async (e) => {
      e.stopPropagation();
      await invoke("music_playlist_remove", { id: p.id });
      row.remove();
      pl.empty.classList.toggle("hidden", pl.list.children.length > 0);
    });
    row.addEventListener("click", async () => {
      row.classList.add("busy");
      try {
        await invoke("music_play_playlist", { id: p.id });
        showError("");
        showPlaylists(false);
        setTimeout(poll, 2500);
      } catch (e) {
        showPlaylists(false);
        showError(String(e));
      }
      row.classList.remove("busy");
    });
    row.append(name, x);
    pl.list.appendChild(row);
  }
  pl.empty.classList.toggle("hidden", items.length > 0);
}

pl.btn.addEventListener("click", () => showPlaylists(pl.view.classList.contains("hidden")));
gearBtn.addEventListener("click", () => {
  if (!pl.view.classList.contains("hidden")) {
    pl.view.classList.add("hidden");
    pl.btn.classList.remove("active");
  }
});
pl.add.addEventListener("keydown", async (e) => {
  if (e.key === "Escape") return showPlaylists(false);
  if (e.key !== "Enter" || !pl.add.value.trim()) return;
  try {
    await invoke("music_playlist_add", { url: pl.add.value });
    pl.add.value = "";
    pl.add.placeholder = "Paste a playlist link and press Enter";
    loadPlaylists();
  } catch (err) {
    pl.add.value = "";
    pl.add.placeholder = String(err);
  }
});

// ---------- Start ----------

let panel;
(async () => {
  panel = await Panel.init("music", {
    title: "Music",
    onSettingsOpen: loadSources,
    bubble: {
      modes: [["ctrl", "Ctrl+click (click = play/pause)"], ["hover", "Hover over it"], ["click", "Click it"]],
      defaultMode: "ctrl",
      onClick: playPause,
    },
  });
  // Rust sier fra når YouTube Music endrer seg (ny sang, play/pause, hopp).
  window.__TAURI__.event.listen("music-changed", () => document.visibilityState === "visible" && poll());
  poll();
  setInterval(() => {
    // Spør sjeldnere når panelet ikke er synlig, for å spare ressurser.
    if (document.visibilityState === "visible") poll();
  }, 1000);
  setInterval(() => document.visibilityState === "visible" && renderProgress(), 250);
})();

// ---------- Dra i tidslinja for å hoppe i sangen ----------
const fmt = (t) => {
  t = Math.max(0, Math.round(t));
  const m = Math.floor(t / 60), s = t % 60;
  return m + ":" + String(s).padStart(2, "0");
};
function setTimeLabel(frac, dur, pos) {
  const tl = $("progressTime");
  tl.textContent = `${fmt(pos)} / ${fmt(dur)}`;
  tl.style.left = Math.min(85, Math.max(15, frac * 100)) + "%";
}
(function () {
  const bar = $("progressBar");
  const frac = (e) => {
    const r = bar.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
  };
  bar.addEventListener("pointermove", (e) => {
    if (!state?.duration) return;
    const f = frac(e);
    seek.hover = f;
    if (seek.drag != null) seek.drag = f;
    setTimeLabel(f, state.duration, f * state.duration);
    renderProgress();
  });
  bar.addEventListener("pointerleave", () => {
    seek.hover = null;
  });
  bar.addEventListener("pointerdown", (e) => {
    if (!state?.duration) return;
    bar.setPointerCapture(e.pointerId);
    seek.drag = frac(e);
    bar.classList.add("dragging");
    renderProgress();
  });
  const done = async (e) => {
    if (seek.drag == null) return;
    const to = frac(e) * state.duration;
    seek.drag = null;
    bar.classList.remove("dragging");
    // Vis det nye stedet med en gang, selv om spilleren bruker litt tid.
    seek.to = to;
    seek.at = performance.now();
    seek.until = performance.now() + 2500;
    renderProgress();
    try {
      await invoke("music_command", { cmd: "seek", value: to });
    } catch (err) {
      seek.until = 0;
      showError(String(err));
      setTimeout(() => showError(""), 3000);
    }
  };
  bar.addEventListener("pointerup", done);
  bar.addEventListener("pointercancel", () => {
    seek.drag = null;
    bar.classList.remove("dragging");
  });
})();
