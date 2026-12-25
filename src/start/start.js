// Artex Start: festede apper i bokser, musikklinje, konto og av/på.
//   Klikk boks       = start appen (tom boks = velg app)
//   Dra boks         = bytt plass
//   Høyreklikk boks  = flere valg
//   Slipp filer på menyen = fest dem
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const SLOTS = 14; // 7 x 2
const KEY = "start-pins-v1"; // samme nøkkel brukes av dokken («Pin to Start»)

// ---------- Festede apper ----------

function loadPins() {
  let p = [];
  try { p = JSON.parse(localStorage.getItem(KEY) || "[]"); } catch {}
  if (!Array.isArray(p)) p = [];
  // Færre bokser enn før (18 → 14): flytt apper fra de fjernede boksene inn i ledige.
  const extra = p.slice(SLOTS).filter(Boolean);
  p = p.slice(0, SLOTS);
  while (p.length < SLOTS) p.push(null);
  for (const a of extra) {
    const i = p.findIndex((x) => !x);
    if (i < 0) break;
    p[i] = a;
  }
  return p;
}
let pins = loadPins();
function savePins() {
  localStorage.setItem(KEY, JSON.stringify(pins));
}

const icons = new Map();
async function iconFor(path) {
  if (icons.has(path)) return icons.get(path);
  let url = await invoke("app_icon_png", { path }).catch(() => null);
  if (!url) {
    try {
      const ic = await invoke("dock_icon", { path });
      if (ic) {
        const bin = atob(ic.rgba);
        const px = new Uint8ClampedArray(bin.length);
        for (let i = 0; i < bin.length; i++) px[i] = bin.charCodeAt(i);
        const c = document.createElement("canvas");
        c.width = ic.w;
        c.height = ic.h;
        c.getContext("2d").putImageData(new ImageData(px, ic.w, ic.h), 0, 0);
        url = c.toDataURL("image/png");
      }
    } catch {}
  }
  if (url) icons.set(path, url);
  return url;
}

function render() {
  const box = $("pins");
  box.innerHTML = "";
  pins.forEach((p, i) => {
    const t = document.createElement("button");
    t.className = "tile" + (p ? "" : " empty");
    t.dataset.i = i;
    if (p) {
      t.title = p.name;
      t.innerHTML = `<span class="letter">${esc((p.name[0] || "?").toUpperCase())}</span><span class="nm">${esc(p.name)}</span>`;
      iconFor(p.path).then((url) => {
        if (url && t.isConnected) t.querySelector(".letter")?.replaceWith(Object.assign(document.createElement("img"), { src: url, alt: "" }));
      });
      t.addEventListener("pointerdown", (e) => e.button === 0 && drag(e, t, i));
      t.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        menu(e.clientX, e.clientY, [
          { text: `Open ${p.name}`, action: () => launch(p) },
          { text: "Open file location", action: () => invoke("dock_open_location", { path: p.path }).catch(() => {}) },
          { text: "Change …", action: () => openPicker(i) },
          "-",
          { text: "Remove from Start", action: () => { pins[i] = null; savePins(); render(); } },
        ]);
      });
    } else {
      t.title = "Add an app";
      t.innerHTML = `<span class="plus">+</span>`;
      t.addEventListener("click", () => openPicker(i));
    }
    box.appendChild(t);
  });
}

function esc(s) {
  return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
}

function launch(p) {
  invoke("start_hide");
  invoke("dock_launch", { path: p.path }).catch((e) => console.warn("start", e));
}

// Dra en boks oppå en annen = bytt plass. Uten dragning = klikk.
function drag(e, el, i) {
  const sx = e.clientX, sy = e.clientY;
  let moving = false, over = null;
  const move = (ev) => {
    if (!moving && Math.hypot(ev.clientX - sx, ev.clientY - sy) > 6) {
      moving = true;
      el.classList.add("dragging");
    }
    if (!moving) return;
    const t = document.elementFromPoint(ev.clientX, ev.clientY)?.closest(".tile");
    if (over && over !== t) over.classList.remove("drop");
    over = t && t !== el ? t : null;
    over?.classList.add("drop");
  };
  const up = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    el.classList.remove("dragging");
    if (!moving) return launch(pins[i]);
    if (over) {
      const j = +over.dataset.i;
      [pins[i], pins[j]] = [pins[j], pins[i]];
      savePins();
    }
    render();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

function pinAt(slot, app) {
  if (slot == null || slot < 0) slot = pins.findIndex((x) => !x);
  if (slot < 0) return false;
  pins[slot] = { name: app.name, path: app.path };
  savePins();
  render();
  return true;
}

// Dokken (eller et annet vindu) endret listen.
window.addEventListener("storage", (e) => {
  if (e.key === KEY) {
    pins = loadPins();
    render();
  }
});

// ---------- Velg app ----------

let pickSlot = -1, allApps = null, sel = 0;

async function openPicker(slot) {
  closeMenu();
  pickSlot = slot;
  $("picker").classList.remove("hidden");
  $("pkSearch").value = "";
  $("pkSearch").focus();
  if (!allApps) {
    $("pkList").innerHTML = `<div class="pk-empty">Loading apps …</div>`;
    allApps = await invoke("start_apps", { refresh: false }).catch(() => []);
  }
  fillPicker();
}
function closePicker() {
  $("picker").classList.add("hidden");
}
function filtered() {
  const q = $("pkSearch").value.trim().toLowerCase();
  return (allApps || []).filter((a) => !q || a.name.toLowerCase().includes(q));
}
function fillPicker() {
  const list = $("pkList");
  const items = filtered();
  sel = 0;
  list.innerHTML = "";
  if (!items.length) {
    list.innerHTML = `<div class="pk-empty">${allApps?.length ? "No apps match." : "Couldn't read the apps list. Use Browse …"}</div>`;
    return;
  }
  items.forEach((a, k) => {
    const b = document.createElement("button");
    b.className = "pk-item" + (k === 0 ? " sel" : "");
    b.innerHTML = `<span class="ph"></span><span>${esc(a.name)}</span>`;
    b.addEventListener("click", () => choose(a));
    list.appendChild(b);
  });
  // Ikoner bare for det som synes, litt etter litt.
  const io = new IntersectionObserver((ents) => {
    for (const en of ents) {
      if (!en.isIntersecting) continue;
      io.unobserve(en.target);
      const a = items[[...list.children].indexOf(en.target)];
      if (a) iconFor(a.path).then((u) => u && en.target.querySelector(".ph")?.replaceWith(Object.assign(document.createElement("img"), { src: u, alt: "" })));
    }
  }, { root: list });
  [...list.children].forEach((c) => io.observe(c));
}
function choose(a) {
  pinAt(pickSlot, a);
  closePicker();
}
$("pkSearch").addEventListener("input", fillPicker);
$("pkSearch").addEventListener("keydown", (e) => {
  const items = [...$("pkList").querySelectorAll(".pk-item")];
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    items[sel]?.classList.remove("sel");
    sel = Math.max(0, Math.min(items.length - 1, sel + (e.key === "ArrowDown" ? 1 : -1)));
    items[sel]?.classList.add("sel");
    items[sel]?.scrollIntoView({ block: "nearest" });
  } else if (e.key === "Enter") {
    const a = filtered()[sel];
    if (a) choose(a);
  }
});
$("pkClose").addEventListener("click", closePicker);
$("pkBrowse").addEventListener("click", async () => {
  const a = await invoke("start_pick_file").catch(() => null);
  if (a) choose(a);
});

// ---------- Søk ----------

let hits = [], hitSel = 0;
async function search() {
  const q = $("q").value.trim();
  const box = $("results");
  if (!q) {
    box.classList.add("hidden");
    return;
  }
  closePicker();
  if (!allApps) allApps = await invoke("start_apps", { refresh: false }).catch(() => []);
  if ($("q").value.trim() !== q) return;
  const lq = q.toLowerCase();
  // Treff i starten av navnet eller et ord først, så resten.
  const score = (n) => { n = n.toLowerCase(); return n.startsWith(lq) ? 0 : n.includes(" " + lq) ? 1 : n.includes(lq) ? 2 : 9; };
  hits = (allApps || []).map((a) => [score(a.name), a]).filter(([s]) => s < 9).sort((x, y) => x[0] - y[0]).slice(0, 16).map(([, a]) => a);
  hitSel = 0;
  box.innerHTML = "";
  hits.forEach((a, k) => {
    const b = document.createElement("button");
    b.className = "pk-item" + (k === 0 ? " sel" : "");
    b.innerHTML = `<span class="ph"></span><span>${esc(a.name)}</span>`;
    b.addEventListener("click", () => launch(a));
    iconFor(a.path).then((u) => u && b.querySelector(".ph")?.replaceWith(Object.assign(document.createElement("img"), { src: u, alt: "" })));
    box.appendChild(b);
  });
  const w = document.createElement("button");
  w.className = "pk-item win" + (hits.length ? "" : " sel");
  w.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/></svg><span>Search Windows for “${esc(q)}”</span>`;
  w.addEventListener("click", () => winSearch(q));
  box.appendChild(w);
  box.classList.remove("hidden");
}
function winSearch(q) {
  clearSearch();
  invoke("start_windows_search", { text: q }).catch(() => {});
}
function clearSearch() {
  $("q").value = "";
  $("results").classList.add("hidden");
}
$("q").addEventListener("input", search);
$("q").addEventListener("keydown", (e) => {
  const items = [...$("results").querySelectorAll(".pk-item")];
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    items[hitSel]?.classList.remove("sel");
    hitSel = Math.max(0, Math.min(items.length - 1, hitSel + (e.key === "ArrowDown" ? 1 : -1)));
    items[hitSel]?.classList.add("sel");
    items[hitSel]?.scrollIntoView({ block: "nearest" });
  } else if (e.key === "Enter") {
    items[hitSel]?.click();
  }
});
// Skriv hvor som helst i menyen = søk (som i Windows sin Start).
document.addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.altKey || e.metaKey || e.key.length !== 1) return;
  if (document.activeElement?.tagName === "INPUT") return;
  $("q").focus();
});

// ---------- Musikk ----------

let mState = null, mAt = 0, mTimer = null;
// Som i musikkpanelet: én henting om gangen, og et trykk på play/pause vises med en gang.
let mBusy = false, mAgain = false, mWant = null, mWantUntil = 0;
async function mPoll() {
  if (mBusy) {
    mAgain = true;
    return;
  }
  mBusy = true;
  do {
    mAgain = false;
    try {
      const s = await invoke("music_get_state");
      mState = s;
      mAt = performance.now();
      if (mWant != null) {
        if ((s.playing === mWant && mAt > mWantUntil - 1500) || mAt > mWantUntil) mWant = null;
        else s.playing = mWant;
      }
      mRender();
    } catch {}
  } while (mAgain);
  mBusy = false;
}
window.__TAURI__?.event?.listen("music-changed", () => mTimer && mPoll());
function mRender() {
  const s = mState;
  if (!s) return;
  const has = s.hasMedia && s.title;
  $("mTitle").textContent = has ? s.title : "Nothing playing";
  $("mArtist").textContent = has ? (s.artist || " ") : (s.canLaunch ? "Press play to open YouTube Music" : "Start music in YouTube Music");
  const img = $("mArt");
  if (s.thumbnail) {
    if (img.getAttribute("src") !== s.thumbnail) img.src = s.thumbnail;
    img.classList.remove("hidden");
    $("mArtEmpty").classList.add("hidden");
  } else {
    img.removeAttribute("src");
    img.classList.add("hidden");
    $("mArtEmpty").classList.remove("hidden");
  }
  $("mPlayIcon").setAttribute("d", s.playing ? "M7 5h4v14H7zM13 5h4v14h-4z" : "M8 5v14l11-7z");
  $("mPlay").disabled = !s.hasMedia && !s.canLaunch;
  $("mPrev").disabled = !s.hasMedia || !s.canPrev;
  $("mNext").disabled = !s.hasMedia || !s.canNext;
  mProgress();
}
function mProgress() {
  const s = mState;
  let pct = 0;
  if (s && s.duration) {
    let pos = s.position + (s.playing ? (performance.now() - mAt) / 1000 : 0);
    pct = Math.min(100, (pos / s.duration) * 100);
  }
  $("mProg").style.width = pct + "%";
}
function mCmd(cmd) {
  invoke("music_command", { cmd, value: null }).catch(() => {});
  setTimeout(mPoll, 250);
}
$("mPlay").addEventListener("click", () => {
  if (!mState?.hasMedia) return mCmd("playPause"); // åpner YouTube Music
  const now = performance.now();
  if (mState.playing) mState.position += (now - mAt) / 1000;
  mAt = now;
  mState.playing = mWant = !mState.playing;
  mWantUntil = now + 2000;
  mRender();
  mCmd(mWant ? "play" : "pause");
});
$("mPrev").addEventListener("click", () => mCmd("previous"));
$("mNext").addEventListener("click", () => mCmd("next"));
function mStart() {
  mStop();
  mPoll();
  mTimer = setInterval(mPoll, 1000);
  const tick = () => { if (mTimer) { mProgress(); requestAnimationFrame(tick); } };
  requestAnimationFrame(tick);
}
function mStop() {
  clearInterval(mTimer);
  mTimer = null;
}

// ---------- Konto og av/på ----------

function power(action) {
  invoke("start_power", { action }).catch((e) => console.warn("power", e));
}
$("user").addEventListener("click", (e) => {
  const r = $("user").getBoundingClientRect();
  menu(r.left, r.top, [
    { text: "Account settings", action: () => power("account") },
    { text: "Lock", action: () => power("lock") },
    { text: "Sign out", action: () => power("signout") },
  ], true);
});
$("power").addEventListener("click", () => {
  const r = $("power").getBoundingClientRect();
  menu(r.right, r.top, [
    { text: "Sleep", action: () => power("sleep") },
    { text: "Shut down", action: () => power("shutdown"), danger: true },
    { text: "Restart", action: () => power("restart"), danger: true },
  ], true, true);
});

async function loadUser() {
  const n = await invoke("start_user").catch(() => "");
  if (n) $("userName").textContent = n;
}

// ---------- Liten meny ----------

function menu(x, y, items, above = false, alignRight = false) {
  const m = $("cmenu");
  m.innerHTML = "";
  for (const it of items) {
    if (it === "-") {
      m.appendChild(document.createElement("hr"));
      continue;
    }
    const b = document.createElement("button");
    b.textContent = it.text;
    if (it.danger) b.className = "danger";
    b.addEventListener("click", () => {
      closeMenu();
      it.action();
    });
    m.appendChild(b);
  }
  m.classList.remove("hidden");
  const w = m.offsetWidth, h = m.offsetHeight;
  let left = alignRight ? x - w : x;
  let top = above ? y - h - 6 : y;
  left = Math.max(6, Math.min(window.innerWidth - w - 6, left));
  top = Math.max(6, Math.min(window.innerHeight - h - 6, top));
  m.style.left = left + "px";
  m.style.top = top + "px";
}
function closeMenu() {
  $("cmenu").classList.add("hidden");
}
document.addEventListener("pointerdown", (e) => {
  if (!e.target.closest("#cmenu")) closeMenu();
}, true);
document.addEventListener("contextmenu", (e) => e.preventDefault());

document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  if (!$("cmenu").classList.contains("hidden")) closeMenu();
  else if (!$("picker").classList.contains("hidden")) closePicker();
  else if ($("q").value) clearSearch();
  else invoke("start_hide");
});

// ---------- Åpne / lukke ----------

function opened() {
  // Først: vis menyen igjen, selv om noe under skulle feile.
  $("menu").classList.remove("off");
  pins = loadPins();
  render();
  mStart();
  if ($("userName").textContent === "…") loadUser();
  $("q").focus();
  // Animasjonen spilles hver gang menyen vises.
  const m = $("menu");
  m.style.animation = "none";
  void m.offsetWidth;
  m.style.animation = "";
}
listen("start-open", opened);
listen("start-closed", () => {
  $("menu").classList.add("off");
  mStop();
  closeMenu();
  closePicker();
  clearSearch();
});

// Slipp snarveier/programmer på menyen = fest dem i boksen du slipper på.
(async () => {
  try {
    const wv = window.__TAURI__.webview.getCurrentWebview();
    await wv.onDragDropEvent(async (ev) => {
      if (ev.payload.type !== "drop" || !ev.payload.paths?.length) return;
      const ratio = window.devicePixelRatio || 1;
      const pos = ev.payload.position;
      const t = pos && document.elementFromPoint(pos.x / ratio, pos.y / ratio)?.closest(".tile");
      let slot = t ? +t.dataset.i : -1;
      for (const path of ev.payload.paths) {
        const name = path.split(/[\\/]/).pop().replace(/\.(lnk|exe|url|appref-ms)$/i, "");
        if (!pinAt(slot, { name, path })) break;
        slot = -1;
      }
    });
  } catch (e) {
    console.warn("drop", e);
  }
})();

render();
loadUser();
