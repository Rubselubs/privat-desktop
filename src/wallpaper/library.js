// Bakgrunnsbiblioteket: velg bakgrunn, favoritter, kategorier og innstillinger.

const { listen } = window.__TAURI__.event;
const { convertFileSrc } = window.__TAURI__.core;

const $ = (id) => document.getElementById(id);
const KIND = { video: "VIDEO", gif: "GIF", image: "IMAGE", builtin: "LIVE", live: "ANIMATED" };
const ICON = { video: "▶", gif: "◎", image: "▣", builtin: "◈", live: "≈" };

let lib = { items: [], folders: [] };
let cfg = null;
let status = null;
let filterCat = "__all"; // "__all", "__fav" eller kategorinavn
let search = "";

// ---------- Hjelpere ----------

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
}

function fmtSize(b) {
  if (!b) return "";
  if (b > 1e9) return (b / 1e9).toFixed(1) + " GB";
  if (b > 1e6) return (b / 1e6).toFixed(1) + " MB";
  return Math.max(1, Math.round(b / 1e3)) + " kB";
}

function categories() {
  const map = new Map();
  for (const it of lib.items) map.set(it.category, (map.get(it.category) || 0) + 1);
  return [...map.entries()];
}

function monitorName(i) {
  const m = status?.monitors?.[i];
  if (!m) return `Screen ${i + 1}`;
  return `Screen ${i + 1}${m.primary ? " (main)" : ""} – ${m.width}×${m.height}`;
}

// ---------- Status ----------

async function loadStatus() {
  status = await invoke("wallpaper_status");
  const box = $("status");
  const text = $("statusText");
  box.className = "status";
  const reasons = (status.paused || []).filter(Boolean);
  if (!status.enabled) {
    box.classList.add("off");
    text.textContent = "Animated wallpaper is off";
  } else if (status.error) {
    box.classList.add("err");
    text.textContent = "Error: " + status.error;
  } else if (reasons.length) {
    box.classList.add("paused");
    text.textContent = "Paused to save GPU: " + reasons[0];
  } else {
    text.textContent = "Playing";
  }
  text.title = text.textContent;
  $("btnPause").textContent = status.manual_pause ? "▶ Resume" : "⏸ Pause";

  // "Bruk på"-valg bare når hver skjerm har sin egen bakgrunn.
  const each = cfg?.monitor_mode === "each" && status.monitors.length > 1;
  $("targetRow").classList.toggle("hidden", !each);
  const sel = $("target");
  const prev = sel.value;
  sel.innerHTML =
    `<option value="">All screens</option>` +
    status.monitors.map((_, i) => `<option value="${i}">${esc(monitorName(i))}</option>`).join("");
  sel.value = prev;
  $("monitorInfo").textContent =
    status.monitors.length === 1
      ? "Found 1 screen."
      : `Found ${status.monitors.length} screens: ` + status.monitors.map((_, i) => monitorName(i)).join(", ") + ".";
  markCurrent();
}

function markCurrent() {
  const showing = new Set((status?.showing || []).filter(Boolean));
  for (const card of document.querySelectorAll(".card")) {
    const on = showing.has(card.dataset.path);
    card.classList.toggle("current", on);
    card.querySelector(".now")?.classList.toggle("hidden", !on);
  }
}

// ---------- Bibliotek ----------

async function loadLibrary(rescan = false) {
  lib = await invoke("wallpaper_library", { rescanNow: rescan });
  renderCats();
  renderGrid();
  renderFolders();
}

function renderCats() {
  const favCount = lib.items.filter((i) => i.favorite).length;
  const cats = categories();
  const btn = (id, label, n) =>
    `<button class="cat ${filterCat === id ? "active" : ""}" data-cat="${esc(id)}"><span>${esc(label)}</span><span class="n">${n}</span></button>`;
  $("cats").innerHTML =
    btn("__all", "All", lib.items.length) +
    btn("__fav", "★ Favorites", favCount) +
    `<div class="cat-sep"></div>` +
    cats.map(([c, n]) => btn(c, c, n)).join("");
  for (const b of $("cats").querySelectorAll(".cat")) {
    b.addEventListener("click", () => {
      filterCat = b.dataset.cat;
      renderCats();
      renderGrid();
    });
  }
  // Kategori-lista under Automatisk bytte.
  const rc = $("rotateCat");
  rc.innerHTML = cats.map(([c]) => `<option value="${esc(c)}">${esc(c)}</option>`).join("");
  if (cfg) rc.value = cfg.rotate_category;
}

function visibleItems() {
  const q = search.trim().toLowerCase();
  return lib.items.filter((it) => {
    if (filterCat === "__fav" && !it.favorite) return false;
    if (filterCat !== "__all" && filterCat !== "__fav" && it.category !== filterCat) return false;
    if (q && !(it.name.toLowerCase().includes(q) || it.category.toLowerCase().includes(q))) return false;
    return true;
  });
}

function renderEmpty(list) {
  const empty = $("empty");
  const main = lib.folders[0];
  // Innebygde bakgrunner teller ikke som "filer i biblioteket".
  const files = lib.items.filter((i) => i.kind !== "builtin");
  const noFiles = !files.length && filterCat === "__all";
  if (list.length && !noFiles) {
    empty.classList.add("hidden");
    return;
  }
  empty.classList.remove("hidden");
  if (noFiles && main && !main.exists) {
    empty.innerHTML = `The library folder <b>${esc(main.path)}</b> doesn't exist yet.<br>
      <button class="btn" id="btnCreate">Create the folder (with the categories Natur, Anime, Spill, Rolig)</button><br>
      <span class="hint">Or choose another folder under <b>Settings</b>.</span>`;
    $("btnCreate").addEventListener("click", async () => {
      try {
        await invoke("wallpaper_create_folder", { path: main.path });
        await loadLibrary(true);
      } catch (e) {
        empty.insertAdjacentHTML("beforeend", `<p class="status-err">${esc(e)}</p>`);
      }
    });
  } else if (noFiles) {
    empty.innerHTML = `No wallpapers of your own yet.<br>Put MP4, WebM, GIF or image files in
      <b>${esc(main?.path || "the library folder")}</b>, ideally in subfolders (they become categories).<br>
      <button class="btn secondary" id="btnOpenMain">Open the folder</button>`;
    $("btnOpenMain")?.addEventListener("click", () => invoke("wallpaper_open_folder", { path: main.path }));
  } else {
    empty.textContent = filterCat === "__fav" ? "No favorites yet. Click ☆ on a wallpaper." : "No matches.";
  }
}

function renderGrid() {
  const list = visibleItems();
  renderEmpty(list);
  const grid = $("grid");
  grid.innerHTML = "";
  for (const it of list) {
    const card = document.createElement("div");
    card.className = "card";
    card.dataset.path = it.path;
    card.title = it.path;
    card.innerHTML = `
      <div class="thumb">${ICON[it.kind]}
        <span class="badge">${KIND[it.kind]}</span>
        <span class="now hidden">Showing now</span>
      </div>
      <button class="fav ${it.favorite ? "on" : ""}" title="Favorite">${it.favorite ? "★" : "☆"}</button>
      ${it.kind === "image" || it.kind === "live" ? `<button class="fav edit" title="Open in “Create new” (edit, 4K, animate)">✦</button>` : ""}
      <div class="meta"><div class="name">${esc(it.name)}</div>
        <div class="sub">${esc(it.category)} · ${it.kind === "builtin" ? "drawn live, light on the GPU" : fmtSize(it.size)}</div></div>`;
    card.addEventListener("click", () => choose(it));
    card.querySelector(".edit")?.addEventListener("click", (e) => {
      e.stopPropagation();
      window.Studio?.openFromLibrary(it);
    });
    card.querySelector(".fav").addEventListener("click", async (e) => {
      e.stopPropagation();
      it.favorite = await invoke("wallpaper_favorite", { path: it.path });
      const b = e.currentTarget;
      b.classList.toggle("on", it.favorite);
      b.textContent = it.favorite ? "★" : "☆";
      renderCats();
      if (filterCat === "__fav") renderGrid();
    });
    // Forhåndsvisning: video spilles av (uten lyd) når musa er over kortet.
    if (it.kind === "video" || it.kind === "gif" || it.kind === "builtin" || it.kind === "live") {
      card.addEventListener("mouseenter", () => startPreview(card, it));
      card.addEventListener("mouseleave", () => stopPreview(card));
    }
    grid.appendChild(card);
    thumbObserver.observe(card);
  }
  markCurrent();
}

async function choose(it) {
  const t = $("target").value;
  await invoke("wallpaper_set", { path: it.path, monitor: t === "" ? null : Number(t) });
}

function startPreview(card, it) {
  const box = card.querySelector(".thumb");
  if (box.querySelector(".preview")) return;
  let el;
  if (it.kind === "builtin") {
    el = document.createElement("canvas");
    el.className = "preview";
    box.appendChild(el);
    el._scene = BuiltinScenes.create(it.path.replace(/^builtin:/, ""), el, { stillClock: false });
    el._scene?.start(1);
    return;
  }
  if (it.kind === "live") {
    el = document.createElement("canvas");
    el.className = "preview";
    box.appendChild(el);
    fetch(convertFileSrc(it.path + ".live.json"))
      .then((r) => r.json())
      .then((sc) => {
        if (!el.isConnected) return;
        el._scene = LiveScene.create(el, { url: convertFileSrc(it.path), scene: sc, maxW: 640 });
        el._scene.ready.then(() => el.isConnected && el._scene.start(1)).catch(() => {});
      })
      .catch(() => {});
    return;
  }
  if (it.kind === "video") {
    el = document.createElement("video");
    el.muted = true;
    el.loop = true;
    el.playsInline = true;
    el.src = convertFileSrc(it.path);
    el.play().catch(() => {});
  } else {
    el = document.createElement("img");
    el.src = convertFileSrc(it.path);
  }
  el.className = "preview";
  box.appendChild(el);
}

function stopPreview(card) {
  const el = card.querySelector(".preview");
  if (!el) return;
  el._scene?.destroy();
  if (el.tagName === "VIDEO") {
    el.pause();
    el.removeAttribute("src");
    el.load();
  }
  el.remove();
}

// ---------- Miniatyrbilder ----------
// Lages én gang per fil (første bilde i video/GIF, eller nedskalert bilde)
// og lagres i appens cache-mappe, så biblioteket åpner raskt neste gang.

const thumbQueue = [];
let thumbsRunning = 0;

const thumbObserver = new IntersectionObserver(
  (entries) => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      thumbObserver.unobserve(e.target);
      const it = lib.items.find((i) => i.path === e.target.dataset.path);
      if (!it) continue;
      if (it.thumb) setThumb(e.target, convertFileSrc(it.thumb));
      else {
        thumbQueue.push([e.target, it]);
        pumpThumbs();
      }
    }
  },
  { root: null, rootMargin: "200px" }
);

function setThumb(card, url) {
  const box = card.querySelector(".thumb");
  const img = document.createElement("img");
  img.className = "thumb-img";
  img.src = url;
  box.insertBefore(img, box.firstChild);
}

function pumpThumbs() {
  while (thumbsRunning < 2 && thumbQueue.length) {
    const [card, it] = thumbQueue.shift();
    thumbsRunning++;
    makeThumb(it)
      .then(async (dataUrl) => {
        if (!dataUrl) return;
        setThumb(card, dataUrl);
        try {
          it.thumb = await invoke("wallpaper_save_thumb", { key: it.thumb_key, data: dataUrl });
        } catch {}
      })
      .catch(() => {})
      .finally(() => {
        thumbsRunning--;
        pumpThumbs();
      });
  }
}

function drawThumb(src, w, h) {
  const W = 384, H = 216;
  const c = document.createElement("canvas");
  c.width = W;
  c.height = H;
  const s = Math.max(W / w, H / h);
  const dw = w * s, dh = h * s;
  c.getContext("2d").drawImage(src, (W - dw) / 2, (H - dh) / 2, dw, dh);
  return c.toDataURL("image/jpeg", 0.8);
}

function makeThumb(it) {
  if (it.kind === "builtin") {
    const c = document.createElement("canvas");
    c.width = 384;
    c.height = 216;
    const sc = BuiltinScenes.create(it.path.replace(/^builtin:/, ""), c, { stillClock: false });
    if (!sc) return Promise.resolve(null);
    sc.setTime(23.4);
    sc.drawOnce();
    sc.destroy();
    return Promise.resolve(c.toDataURL("image/jpeg", 0.85));
  }
  const url = convertFileSrc(it.path);
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve(null), 10000);
    const done = (v) => {
      clearTimeout(timer);
      resolve(v);
    };
    if (it.kind === "video") {
      const v = document.createElement("video");
      v.crossOrigin = "anonymous";
      v.muted = true;
      v.preload = "auto";
      v.addEventListener("loadeddata", () => {
        v.currentTime = Math.min(1, (v.duration || 2) * 0.1);
      });
      v.addEventListener("seeked", () => {
        let out = null;
        try { out = drawThumb(v, v.videoWidth, v.videoHeight); } catch {}
        v.removeAttribute("src");
        v.load();
        done(out);
      });
      v.addEventListener("error", () => done(null));
      v.src = url;
    } else {
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => {
        try { done(drawThumb(img, img.naturalWidth, img.naturalHeight)); } catch { done(null); }
      };
      img.onerror = () => done(null);
      img.src = url;
    }
  });
}

// ---------- Innstillinger ----------

async function loadConfig() {
  cfg = await invoke("wallpaper_get_config");
  for (const el of document.querySelectorAll("[data-c]")) {
    const k = el.dataset.c;
    if (el.type === "checkbox") el.checked = !!cfg[k];
    else el.value = cfg[k];
    showVal(k);
  }
  updateDependent();
}

function showVal(k) {
  const v = document.querySelector(`[data-v=${k}]`);
  if (!v) return;
  if (k === "speed") v.textContent = Number(cfg.speed).toFixed(2).replace(/0$/, "") + "×";
  if (k === "volume") v.textContent = cfg.volume + " %";
  if (k === "frame_size") v.textContent = cfg.frame_size + " %";
}

function updateDependent() {
  $("rotateCatRow").classList.toggle("hidden", cfg.rotate_source !== "category");
  document.querySelector("[data-c=volume]").disabled = cfg.muted;
  document.querySelector("[data-c=frame_size]").disabled = !cfg.frame;
}

let saveTimer = null;
function saveConfig() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => invoke("wallpaper_save_config", { config: cfg }), 250);
}

for (const el of document.querySelectorAll("[data-c]")) {
  const k = el.dataset.c;
  el.addEventListener(el.type === "range" ? "input" : "change", () => {
    if (el.type === "checkbox") cfg[k] = el.checked;
    else if (el.type === "range" || el.type === "number") cfg[k] = Number(el.value);
    else cfg[k] = el.value;
    showVal(k);
    updateDependent();
    saveConfig();
  });
}

function renderFolders() {
  const box = $("folders");
  box.innerHTML = "";
  (cfg?.folders || []).forEach((path, i) => {
    const st = lib.folders.find((f) => f.path === path);
    const row = document.createElement("div");
    row.className = "folder";
    const info = !st ? "" : st.exists ? `${st.count} files` : "doesn't exist";
    row.innerHTML = `<span class="path" title="${esc(path)}">${i === 0 ? "🏠 " : ""}${esc(path)}</span>
      <span class="info ${st && !st.exists ? "bad" : ""}">${info}</span>
      ${st && !st.exists ? `<button class="btn small" data-a="create">Create</button>` : `<button class="btn secondary small" data-a="open">Open</button>`}
      <button class="btn secondary small" data-a="remove" title="Remove from the list (the files aren't deleted)">Remove</button>`;
    row.querySelector("[data-a=open]")?.addEventListener("click", () => invoke("wallpaper_open_folder", { path }));
    row.querySelector("[data-a=create]")?.addEventListener("click", async () => {
      await invoke("wallpaper_create_folder", { path }).catch(() => {});
      await loadLibrary(true);
    });
    row.querySelector("[data-a=remove]").addEventListener("click", async () => {
      cfg.folders.splice(i, 1);
      await invoke("wallpaper_save_config", { config: cfg });
      await loadLibrary(true);
    });
    box.appendChild(row);
  });
}

$("btnAddFolder").addEventListener("click", async () => {
  const path = await invoke("wallpaper_pick_folder");
  if (!path || cfg.folders.includes(path)) return;
  cfg.folders.push(path);
  await invoke("wallpaper_save_config", { config: cfg });
  await loadLibrary(true);
});

// ---------- Knapper og faner ----------

function showTab(name) {
  for (const x of document.querySelectorAll(".tab")) x.classList.toggle("active", x.dataset.tab === name);
  for (const p of document.querySelectorAll(".pane")) p.classList.toggle("hidden", p.dataset.pane !== name);
  window.dispatchEvent(new CustomEvent("tab-shown", { detail: name }));
}
for (const t of document.querySelectorAll(".tab")) {
  t.addEventListener("click", () => showTab(t.dataset.tab));
}
$("btnPause").addEventListener("click", async () => {
  await invoke("wallpaper_toggle_pause");
  loadStatus();
});
$("btnNext").addEventListener("click", () => invoke("wallpaper_next"));
$("btnRescan").addEventListener("click", () => loadLibrary(true));
// Åpner valgt kategori-mappe, ellers hovedmappa.
$("btnOpenFolder").addEventListener("click", async () => {
  const main = cfg?.folders?.[0];
  if (!main) return;
  const isCat = !["__all", "__fav", "Innebygd", "Uten kategori"].includes(filterCat);
  if (isCat) {
    try {
      await invoke("wallpaper_open_folder", { path: main.replace(/[\\/]+$/, "") + "\\" + filterCat });
      return;
    } catch {}
    // Kategori fra en ekstra mappe: finn mappa med samme navn.
    const extra = cfg.folders.find((f) => f.replace(/[\\/]+$/, "").split(/[\\/]/).pop() === filterCat);
    if (extra) {
      await invoke("wallpaper_open_folder", { path: extra }).catch(() => {});
      return;
    }
  }
  try {
    await invoke("wallpaper_open_folder", { path: main });
  } catch {
    await invoke("wallpaper_create_folder", { path: main }).catch(() => {});
    await invoke("wallpaper_open_folder", { path: main }).catch(() => {});
    loadLibrary(true);
  }
});
$("search").addEventListener("input", (e) => {
  search = e.target.value;
  renderGrid();
});

// ---------- Start ----------

(async () => {
  await Panel.init("wallpapers", { title: "Wallpapers" });
  await loadConfig();
  await loadLibrary(false);
  await loadStatus();
  listen("wallpaper-changed", () => loadStatus());
  listen("wallpaper-library-changed", () => loadLibrary(false));
})();
