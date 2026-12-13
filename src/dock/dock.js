// App-dokken nederst: erstatter Windows-oppgavelinja.
//   Start-knapp (venstre) · festede apper · åpne programmer · musikk/AI/Claude · lyd · klokke · ⚙
//   Klikk app      = start den (eller hent den fram hvis den er åpen)
//   Dra sidelengs  = endre rekkefølge
//   Høyreklikk     = flere valg
//   Rull med musa  = bla i appene når det er mange

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { Menu } = window.__TAURI__.menu;
const $ = (id) => document.getElementById(id);

let apps = [];
let others = []; // åpne programmer som ikke er festet
let hideIcons = false;
let hideTaskbar = false;
let borders = false;
const iconCache = new Map(); // sti → dataURL (eller null)

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
}

// ---------- Ikoner (appenes egne ikoner, hentet fra Windows) ----------

async function iconFor(path) {
  if (iconCache.has(path)) return iconCache.get(path);
  // Nettleser-apper (YouTube Music, Google Dokumenter …): appens eget, skarpe ikon.
  let url = await invoke("app_icon_png", { path }).catch(() => null);
  if (url) {
    iconCache.set(path, url);
    return url;
  }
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
  if (url) iconCache.set(path, url);
  return url;
}

function tile(name, path, title) {
  const el = document.createElement("button");
  el.className = "app";
  el.dataset.name = title || name;
  el.innerHTML = `<span class="disc">${esc((name[0] || "?").toUpperCase())}</span><span class="dot"></span>`;
  iconFor(path).then((url) => {
    if (url) el.querySelector(".disc").innerHTML = `<img src="${url}" alt="" />`;
  });
  return el;
}

// ---------- Tegn dokken ----------

function render() {
  const box = $("apps");
  box.innerHTML = "";
  apps.forEach((a, i) => {
    const el = tile(a.name, a.path);
    el.dataset.i = i;
    el.addEventListener("pointerdown", (e) => startDrag(e, el, i));
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      appMenu(i);
    });
    box.appendChild(el);
  });
  renderOthers();
  checkRunning();
}

// ---------- Skjulte apper/tray-ikoner (lagres i localStorage, delt med tray-boksen) ----------
// Nøkkel = exe-navnet (f.eks. "hwinfo64.exe") eller hele stien for Store-/nettleser-apper.
// HWiNFO (CPU-temp) er skjult fra start. ⚙ → "Show hidden apps and tray icons" viser dem
// dempet, så de kan høyreklikkes → Unhide.
const HKEY = "dock-hidden-v1";
function hiddenList() {
  try {
    const l = JSON.parse(localStorage.getItem(HKEY));
    if (Array.isArray(l)) return l;
  } catch {}
  return ["dock:hwinfo64.exe", "dock:hwinfo32.exe", "tray:hwinfo64.exe", "tray:hwinfo32.exe"];
}
const hideKey = (path) => {
  const p = (path || "").toLowerCase();
  return p.endsWith(".exe") ? p.split("\\").pop() : p;
};
const isHidden = (where, path) => hiddenList().includes(`${where}:${hideKey(path)}`);
function setHidden(where, path, hide) {
  const k = `${where}:${hideKey(path)}`;
  const l = hiddenList().filter((x) => x !== k);
  if (hide) l.push(k);
  localStorage.setItem(HKEY, JSON.stringify(l));
}
const showHidden = () => localStorage.getItem("dock-show-hidden") === "1";

function renderOthers() {
  const box = $("apps");
  box.querySelectorAll(".sep, .other").forEach((n) => n.remove());
  const list = others.filter((o) => showHidden() || !isHidden("dock", o.path));
  if (!list.length) return fit();
  const sep = document.createElement("div");
  sep.className = "sep";
  box.appendChild(sep);
  for (const o of list) {
    const el = tile(o.name, o.path, o.title || o.name);
    el.classList.add("other", "running");
    const hid = isHidden("dock", o.path);
    el.classList.toggle("hid", hid);
    el.addEventListener("click", async () => {
      const ok = o.hwnd ? await invoke("dock_focus", { hwnd: o.hwnd }).catch(() => false) : false;
      if (!ok) invoke("dock_launch", { path: o.path }).catch(() => {});
    });
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      popup([
        {
          id: "pin",
          text: `Pin ${o.name} to the dock`,
          action: async () => {
            await invoke("dock_pin", { path: o.path, name: o.name });
            load();
          },
        },
        {
          id: "bubble",
          text: "Add to the desktop bubble",
          action: () => invoke("bubble_pin", { path: o.path, name: o.name }),
        },
        { item: "Separator" },
        { id: "totray", text: "Send to tray (keeps running)", action: () => invoke("dock_to_tray", { path: o.path, name: o.name, hwnd: null }) },
        hid
          ? { id: "unhide", text: "Unhide in the dock", action: () => { setHidden("dock", o.path, false); renderOthers(); } }
          : { id: "hide", text: "Hide from the dock (keeps running)", action: () => { setHidden("dock", o.path, true); renderOthers(); } },
        { id: "kill", text: "Force end", action: () => forceEnd(o.path, o.hwnd || null) },
      ]);
    });
    box.appendChild(el);
  }
  fit();
}

// Dokken vokser med antall apper opp til ca. 68 % av skjermbredden. Blir det flere,
// krymper ikonene litt, og så kan du rulle sidelengs med musehjulet.
function fit() {
  const box = $("apps");
  const n = box.querySelectorAll(".app").length;
  const sepW = box.querySelector(".sep") ? 13 : 0;
  box.style.maxWidth = "none";
  box.style.setProperty("--slot", "58px");
  const dockW = $("dock").getBoundingClientRect().width;
  const fixed = dockW - box.getBoundingClientRect().width;
  const maxDock = Math.round(window.screen.width * 0.68);
  const avail = Math.max(120, maxDock - fixed - sepW);
  const slot = Math.max(46, Math.min(58, Math.floor(avail / Math.max(1, n))));
  box.style.setProperty("--slot", slot + "px");
  if (n * slot > avail) box.style.maxWidth = avail + sepW + "px";
  requestAnimationFrame(() => {
    const w = Math.ceil($("dock").getBoundingClientRect().width) + 70;
    invoke("dock_set_width", { width: w }).catch(() => {});
  });
}
$("apps").addEventListener(
  "wheel",
  (e) => {
    const box = $("apps");
    if (box.scrollWidth <= box.clientWidth) return;
    e.preventDefault();
    box.scrollLeft += e.deltaY + e.deltaX;
  },
  { passive: false }
);

async function load() {
  const v = await invoke("dock_get");
  apps = v.apps;
  hideIcons = v.hide_desktop_icons;
  hideTaskbar = v.hide_taskbar;
  borders = await invoke("borders_get").catch(() => false);
  setPanels(v.music, v.chat, v.claude, v.sysmon, v.bdo);
  render();
}

function save() {
  invoke("dock_save_apps", { apps });
}

async function launch(i, el) {
  const a = apps[i];
  if (!a) return;
  el?.classList.remove("launching");
  void el?.offsetWidth;
  el?.classList.add("launching");
  try {
    await invoke("dock_launch", { path: a.path });
  } catch (e) {
    console.error(e);
  }
  setTimeout(checkRunning, 1500);
}

// ---------- Hvilke apper er åpne ----------

async function checkRunning() {
  try {
    const r = await invoke("dock_running", { paths: apps.map((a) => a.path) });
    [...$("apps").querySelectorAll(".app:not(.other)")].forEach((el, k) => el.classList.toggle("running", !!r.running[k]));
    const key = (list) => list.map((o) => o.path + "#" + o.hwnd).join("|");
    // Behold rekkefølgen: et program som nettopp ble hentet fram skal ikke hoppe
    // til en ny plass. Nye legges til på slutten.
    const pos = new Map(others.map((o, k) => [o.path + "#" + o.hwnd, k]));
    const next = [...r.others].sort((a, b) => (pos.get(a.path + "#" + a.hwnd) ?? 1e9) - (pos.get(b.path + "#" + b.hwnd) ?? 1e9));
    if (key(next) !== key(others)) {
      others = next;
      renderOthers();
    }
  } catch {}
}
setInterval(() => !document.hidden && checkRunning(), 2000);

// ---------- Forstørrelse ved hover (som på Mac, men litt roligere) ----------

const MAX = 1.28;
const RANGE = 110; // px

function magnify(x) {
  for (const el of document.querySelectorAll(".apps .app, .app.add")) {
    if (el.classList.contains("dragging")) continue;
    const r = el.getBoundingClientRect();
    const d = Math.abs(x - (r.left + r.width / 2));
    const s = x == null ? 1 : 1 + (MAX - 1) * Math.max(0, 1 - d / RANGE) ** 2;
    el.style.setProperty("--s", s.toFixed(3));
  }
}
$("dock").addEventListener("mousemove", (e) => magnify(e.clientX));
$("dock").addEventListener("mouseleave", () => {
  magnify(null);
  showTip(null);
});

// Navn over det musa peker på
function showTip(el) {
  const tip = $("tip");
  if (!el) return tip.classList.add("hidden");
  const r = el.getBoundingClientRect();
  tip.textContent = el.dataset.name;
  tip.classList.remove("hidden");
  const w = tip.offsetWidth;
  const x = Math.max(w / 2 + 4, Math.min(window.innerWidth - w / 2 - 4, r.left + r.width / 2));
  tip.style.left = `${x}px`;
}
document.addEventListener("mouseover", (e) => {
  const el = e.target.closest("[data-name]");
  showTip(el && !document.querySelector(".dragging") ? el : null);
});

// ---------- Dra for å flytte (uten HTML-drag, så filslipp fortsatt virker) ----------

function startDrag(e, el, i) {
  if (e.button !== 0) return;
  const startX = e.clientX;
  const tiles = [...$("apps").querySelectorAll(".app:not(.other)")];
  const w = el.offsetWidth;
  let dragging = false;
  let target = i;

  const move = (ev) => {
    const dx = ev.clientX - startX;
    if (!dragging && Math.abs(dx) < 6) return;
    if (!dragging) {
      dragging = true;
      showTip(null);
      el.classList.add("dragging");
      el.setPointerCapture(e.pointerId);
      tiles.forEach((t) => {
        t.style.setProperty("--s", "1");
        if (t !== el) t.classList.add("shift");
      });
    }
    el.style.transform = `translateX(${dx}px) scale(1.1)`;
    target = Math.max(0, Math.min(apps.length - 1, i + Math.round(dx / w)));
    tiles.forEach((t, k) => {
      if (t === el) return;
      let off = 0;
      if (k > i && k <= target) off = -w;
      if (k < i && k >= target) off = w;
      t.style.transform = off ? `translateX(${off}px)` : "";
    });
  };
  const up = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    if (!dragging) {
      launch(i, el);
      return;
    }
    if (target !== i) {
      const [a] = apps.splice(i, 1);
      apps.splice(target, 0, a);
      save();
    }
    render();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

// ---------- Menyer (Windows sine egne høyreklikkmenyer) ----------

async function popup(items) {
  const m = await Menu.new({ items });
  await m.popup();
}

function moveApp(i, to) {
  if (to < 0 || to >= apps.length) return;
  const [a] = apps.splice(i, 1);
  apps.splice(to, 0, a);
  save();
  render();
}

// Som "Avslutt oppgave" i Oppgavebehandling. Feil (f.eks. app som kjører som admin)
// vises kort som hint over dokken.
async function forceEnd(path, hwnd) {
  try {
    await invoke("dock_force_end", { path, hwnd });
  } catch (e) {
    console.warn("Force end", e);
    const tip = $("tip");
    tip.textContent = String(e);
    tip.classList.remove("hidden");
    tip.style.left = `${window.innerWidth / 2}px`;
    setTimeout(() => tip.classList.add("hidden"), 4000);
  }
  setTimeout(checkRunning, 800);
}

function appMenu(i) {
  const a = apps[i];
  popup([
    { id: "open", text: `Open ${a.name}`, action: () => launch(i, $("apps").children[i]) },
    { item: "Separator" },
    { id: "left", text: "Move left", enabled: i > 0, action: () => moveApp(i, i - 1) },
    { id: "right", text: "Move right", enabled: i < apps.length - 1, action: () => moveApp(i, i + 1) },
    { id: "loc", text: "Open file location", action: () => invoke("dock_open_location", { path: a.path }) },
    { id: "bubble", text: "Add to the desktop bubble", action: () => invoke("bubble_pin", { path: a.path, name: a.name }) },
    { item: "Separator" },
    {
      id: "totray",
      text: "Send to tray (keeps running)",
      enabled: !!$("apps").children[i]?.classList.contains("running"),
      action: () => invoke("dock_to_tray", { path: a.path, name: a.name, hwnd: null }).then(() => setTimeout(checkRunning, 300)),
    },
    {
      id: "kill",
      text: "Force end",
      enabled: !!$("apps").children[i]?.classList.contains("running"),
      action: () => forceEnd(a.path, null),
    },
    {
      id: "remove",
      text: "Remove from the dock",
      action: () => {
        apps.splice(i, 1);
        save();
        render();
      },
    },
  ]);
}

async function dockMenu() {
  const jarvis = await invoke("jarvis_get").catch(() => ({ enabled: false }));
  const bubble = await invoke("bubble_enabled").catch(() => false);
  const ss = await invoke("screensaver_get").catch(() => null);
  const lock = await invoke("lockscreen_enabled").catch(() => false);
  const focus = await invoke("focus_enabled").catch(() => false);
  const winAcc = await invoke("win_accent_enabled").catch(() => false);
  popup([
    // Som høyreklikk på Windows-oppgavelinjen. ShellExecute tar seg av UAC/auto-elevate,
    // og kjører Oppgavebehandling allerede, hentes det åpne vinduet fram.
    { id: "taskmgr", text: "Task Manager", action: () => invoke("dock_launch", { path: "taskmgr.exe" }).catch(() => {}) },
    { item: "Separator" },
    { id: "add", text: "Add app …", action: addApps },
    {
      id: "pins",
      text: "Import apps from the Windows taskbar",
      action: async () => {
        await invoke("dock_import_taskbar");
        load();
      },
    },
    { item: "Separator" },
    { id: "wp", text: "Wallpapers …", action: () => invoke("dock_toggle_panel", { label: "wallpapers" }) },
    ...(ss ? [screensaverMenu(ss)] : []),
    {
      id: "taskbar",
      text: "Hide the Windows taskbar",
      checked: hideTaskbar,
      action: () => invoke("dock_set_hide_taskbar", { hide: !hideTaskbar }),
    },
    {
      id: "borders",
      text: "Jarvis borders on apps",
      checked: borders,
      action: async () => {
        borders = !borders;
        await invoke("borders_set", { on: borders });
      },
    },
    {
      id: "accent",
      text: "Jarvis-farge",
      items: [
        {
          id: "acc-auto",
          text: "Follow the wallpaper",
          checked: !!window.Accent?.auto,
          action: () => window.Accent.setAuto(!window.Accent.auto),
        },
        { item: "Separator" },
        ...(window.Accent?.PRESETS || []).map(([name, c]) => ({
          id: "acc-" + c,
          text: name,
          checked: !window.Accent.auto && window.Accent.hex === c,
          action: () => window.Accent.set(c),
        })),
        { item: "Separator" },
        {
          id: "acc-win",
          text: "Windows color follows Jarvis",
          checked: !!winAcc,
          action: () => invoke("win_accent_set_enabled", { on: !winAcc }),
        },
      ],
    },
    {
      id: "bubble-on",
      text: "App bubble on the desktop",
      checked: !!bubble,
      action: () => invoke("bubble_set_enabled", { on: !bubble }),
    },
    {
      id: "lock",
      text: "Jarvis-style lock screen (follows the wallpaper)",
      checked: !!lock,
      action: () => invoke("lockscreen_set_enabled", { on: !lock }),
    },
    {
      id: "focus",
      text: "Focus mode in games (still image + Jarvis red)",
      checked: !!focus,
      action: () => invoke("focus_set_enabled", { on: !focus }),
    },
    {
      id: "jarvis",
      text: "«Jarvis»-stemmekommandoer",
      checked: !!jarvis.enabled,
      action: () => invoke("jarvis_set_enabled", { on: !jarvis.enabled }),
    },
    {
      id: "showhidden",
      text: "Show hidden apps and tray icons",
      checked: showHidden(),
      action: () => {
        localStorage.setItem("dock-show-hidden", showHidden() ? "0" : "1");
        renderOthers();
      },
    },
    {
      id: "icons",
      text: "Hide desktop icons",
      checked: hideIcons,
      action: () => invoke("dock_set_hide_icons", { hide: !hideIcons }),
    },
    { item: "Separator" },
    { id: "off", text: "Hide the dock (turn it back on from the icon by the clock)", action: () => invoke("dock_hide") },
    { id: "quit", text: "Quit Privat Desktop", action: () => invoke("dock_quit") },
  ]);
}

// ⚙ → Skjermsparer: på/av, når den starter, og når Windows slår av skjermen.
function screensaverMenu(ss) {
  const fmt = (m) => (m >= 60 ? `${m / 60} h` : `${m} min`);
  const offSec = ss.display_off_sec;
  const offChoices = [5, 10, 15, 20, 30, 60, 120];
  const offItems = offChoices.map((m) => ({
    id: "ss-off-" + m,
    text: fmt(m),
    checked: offSec === m * 60,
    action: () => invoke("screensaver_set_display_off", { minutes: m }),
  }));
  offItems.push({
    id: "ss-off-0",
    text: "Never",
    checked: offSec === 0,
    action: () => invoke("screensaver_set_display_off", { minutes: 0 }),
  });
  if (offSec != null && offSec !== 0 && !offChoices.some((m) => m * 60 === offSec)) {
    const now = offSec < 60 ? `${offSec} sec` : fmt(Math.round(offSec / 60));
    offItems.unshift({ id: "ss-off-now", text: `Now: ${now}`, checked: true, enabled: false }, { item: "Separator" });
  }
  return {
    id: "ss",
    text: "Screensaver",
    items: [
      {
        id: "ss-on",
        text: "Jarvis screensaver",
        checked: !!ss.enabled,
        action: () => invoke("screensaver_set", { enabled: !ss.enabled }),
      },
      {
        id: "ss-delay",
        text: `Starts after (${fmt(ss.delay_min)})`,
        items: [1, 2, 3, 5, 10, 15, 30].map((m) => ({
          id: "ss-d-" + m,
          text: fmt(m),
          checked: ss.delay_min === m,
          action: () => invoke("screensaver_set", { delayMin: m }),
        })),
      },
      { id: "ss-disp", text: "Turn off the display after", enabled: offSec != null, items: offItems },
      { item: "Separator" },
      { id: "ss-test", text: "Show now", action: () => invoke("screensaver_show") },
    ],
  };
}

async function addApps() {
  await invoke("dock_add_apps", { paths: null });
  load();
}

// ---------- Start, lyd og klokke ----------

$("btnStart").addEventListener("click", () => invoke("dock_keys", { combo: "start" }));
$("btnStart").addEventListener("contextmenu", (e) => {
  e.preventDefault();
  e.stopPropagation();
  invoke("dock_keys", { combo: "search" });
});

let vol = { percent: 0, muted: false };
function showVol(v) {
  if (!v) return;
  vol = v;
  $("volWave").classList.toggle("hidden", v.muted || v.percent === 0);
  $("volMute").classList.toggle("hidden", !(v.muted || v.percent === 0));
}
async function refreshVol() {
  showVol(await invoke("dock_volume", { set: null, mute: null }).catch(() => null));
}
// Klikk = lydboost-panelet (Equalizer APO). Midtklikk = demp. Hover/rull = vanlig volum.
$("btnVol").addEventListener("click", () => {
  const r = $("btnVol").getBoundingClientRect();
  invoke("dock_boost_flyout", { x: r.left + r.width / 2, y: r.top }).catch(() => {});
});
$("btnVol").addEventListener("auxclick", async (e) => {
  if (e.button !== 1) return;
  e.preventDefault();
  showVol(await invoke("dock_volume", { set: null, mute: !vol.muted }));
});
$("vol").addEventListener("contextmenu", (e) => {
  e.preventDefault();
  e.stopPropagation();
  invoke("dock_keys", { combo: "quick" });
});
// Hover: loddrett glidebryter i et eget lite vindu over knappen (dokken endres ikke).
$("vol").addEventListener("mouseenter", () => {
  const r = $("btnVol").getBoundingClientRect();
  invoke("dock_volpop", { who: "dock", on: true, x: r.left + r.width / 2, y: r.top }).catch(() => {});
});
$("vol").addEventListener("mouseleave", () => invoke("dock_volpop", { who: "dock", on: false, x: null, y: null }).catch(() => {}));
$("vol").addEventListener(
  "wheel",
  async (e) => {
    e.preventDefault();
    const p = Math.max(0, Math.min(100, vol.percent + (e.deltaY < 0 ? 2 : -2)));
    showVol(await invoke("dock_volume", { set: p, mute: null }));
  },
  { passive: false }
);
setInterval(() => !document.hidden && refreshVol(), 3000);
refreshVol();

const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
function tick() {
  const d = new Date();
  $("clockTime").textContent = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  $("clockDate").textContent = `${DAYS[d.getDay()]} ${d.getDate()}.${d.getMonth() + 1}.${d.getFullYear()}`;
}
tick();
setInterval(tick, 5000);
$("clock").addEventListener("click", () => invoke("dock_keys", { combo: "notif" }));

// ---------- Musikk, AI-chat og Claude ----------

function setPanels(music, chat, claude, sysmon, bdo) {
  document.querySelector('[data-panel="bdo"]')?.classList.toggle("on", !!bdo);
  document.querySelector('[data-panel="sysmon"]').classList.toggle("on", !!sysmon);
  document.querySelector('[data-panel="music"]').classList.toggle("on", !!music);
  document.querySelector('[data-panel="chat"]').classList.toggle("on", !!chat);
  document.querySelector('[data-panel="claude"]').classList.toggle("on", !!claude);
}

for (const b of document.querySelectorAll("[data-panel]")) {
  b.addEventListener("click", () => invoke("dock_toggle_panel", { label: b.dataset.panel }));
}
$("btnMenu").addEventListener("click", dockMenu);
$("btnTaskmgr").addEventListener("click", () => invoke("dock_launch", { path: "taskmgr.exe" }).catch(() => {}));

// ---------- Widget-plassene (2 rader x 3 kolonner) ----------
// layout = 6 plasser, indeks = kolonne * 2 + rad. Verdi: { id, big } eller null.
// Et stort ikon står i øverste plass og bruker hele kolonnen (nederste er da tom).
// Dra et ikon til en annen plass for å flytte det; høyreklikk for stort/lite.
// Lagres i dokkens localStorage. Nye widgets havner i første ledige plass.
const WKEY = "dock-widgets-v1";
const WIDGETS = [...document.querySelectorAll("#pgrid [data-w]")].map((b) => b.dataset.w);
let layout = loadLayout();

function loadLayout() {
  let l = null;
  try {
    l = JSON.parse(localStorage.getItem(WKEY));
  } catch {}
  if (!Array.isArray(l) || l.length !== 6) {
    // Standard: musikk, chat, Claude øverst; system og Oppgavebehandling under.
    l = Array(6).fill(null);
    ["music", "chat", "claude"].forEach((id, c) => (l[c * 2] = { id, big: false }));
    ["sysmon", "taskmgr"].forEach((id, c) => (l[c * 2 + 1] = { id, big: false }));
  }
  l = l.map((v) => (v && WIDGETS.includes(v.id) ? { id: v.id, big: !!v.big } : null));
  for (let c = 0; c < 3; c++) if (l[c * 2]?.big) l[c * 2 + 1] = null;
  for (const id of WIDGETS) {
    if (l.some((v) => v?.id === id)) continue;
    const free = l.findIndex((v, i) => !v && !(i % 2 === 1 && l[i - 1]?.big));
    if (free >= 0) l[free] = { id, big: false };
  }
  return l;
}
function saveLayout() {
  localStorage.setItem(WKEY, JSON.stringify(layout));
  drawWidgets();
}
const slotOf = (id) => layout.findIndex((v) => v?.id === id);
const isFree = (i) => !layout[i] && !(i % 2 === 1 && layout[i - 1]?.big);

function drawWidgets() {
  const g = $("pgrid");
  g.querySelectorAll(".slot").forEach((n) => n.remove());
  for (const b of g.querySelectorAll("[data-w]")) {
    const i = slotOf(b.dataset.w);
    b.hidden = i < 0;
    if (i < 0) continue;
    const big = layout[i].big;
    b.classList.toggle("big", big);
    b.style.gridColumn = String(Math.floor(i / 2) + 1);
    b.style.gridRow = big ? "1 / span 2" : String((i % 2) + 1);
  }
  for (let i = 0; i < 6; i++) {
    if (!isFree(i)) continue;
    const d = document.createElement("div");
    d.className = "slot";
    d.dataset.slot = i;
    d.style.gridColumn = String(Math.floor(i / 2) + 1);
    d.style.gridRow = String((i % 2) + 1);
    g.appendChild(d);
  }
  fit();
}

// Flytt widget fra plass s til plass t (bytter med det som står der).
function moveWidget(s, t) {
  if (s === t || !layout[s]) return;
  const sc = Math.floor(s / 2), tc = Math.floor(t / 2);
  const w = layout[s];
  if (layout[t]?.big && sc === tc) return;
  // Stort ikon flyttes, eller målet ligger i en kolonne med et stort ikon: bytt hele kolonnene.
  if (w.big || layout[tc * 2]?.big) {
    if (sc === tc) return;
    [layout[sc * 2], layout[tc * 2]] = [layout[tc * 2], layout[sc * 2]];
    [layout[sc * 2 + 1], layout[tc * 2 + 1]] = [layout[tc * 2 + 1], layout[sc * 2 + 1]];
  } else {
    [layout[s], layout[t]] = [layout[t] || null, w];
  }
  saveLayout();
}

function setBig(id, big) {
  const i = slotOf(id);
  if (i < 0) return;
  const c = Math.floor(i / 2);
  const w = layout[i];
  if (big) {
    // Den andre i kolonnen må flytte til en ledig plass.
    const other = layout[c * 2 + 1 - (i % 2)];
    layout[c * 2] = layout[c * 2 + 1] = null;
    layout[c * 2] = { id: w.id, big: true };
    if (other) {
      const free = [0, 1, 2, 3, 4, 5].find(isFree);
      if (free === undefined) return (layout = loadLayout());
      layout[free] = other;
    }
  } else {
    layout[i] = { id: w.id, big: false };
  }
  saveLayout();
}
function canBeBig(id) {
  const i = slotOf(id);
  const c = Math.floor(i / 2);
  const other = layout[c * 2 + 1 - (i % 2)];
  if (!other) return true;
  // Trenger en ledig plass i en annen kolonne.
  return [0, 1, 2, 3, 4, 5].some((k) => Math.floor(k / 2) !== c && isFree(k));
}

let wDrag = null;
let wJustDragged = false;
function slotAt(x, y) {
  for (const n of $("pgrid").querySelectorAll(".slot, [data-w]")) {
    if (n.hidden) continue;
    const r = n.getBoundingClientRect();
    const pad = 3;
    if (x >= r.left - pad && x <= r.right + pad && y >= r.top - pad && y <= r.bottom + pad) {
      if (n.dataset.slot) return Number(n.dataset.slot);
      const i = slotOf(n.dataset.w);
      // Stort ikon: øverste eller nederste halvdel teller ikke, kolonnen byttes uansett.
      return i;
    }
  }
  return -1;
}
for (const b of document.querySelectorAll("#pgrid [data-w]")) {
  b.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    wDrag = { b, x: e.clientX, y: e.clientY, on: false, t: -1 };
    b.setPointerCapture(e.pointerId);
  });
  b.addEventListener("pointermove", (e) => {
    if (!wDrag || wDrag.b !== b) return;
    if (!wDrag.on && Math.hypot(e.clientX - wDrag.x, e.clientY - wDrag.y) < 6) return;
    wDrag.on = true;
    $("pgrid").classList.add("dragging");
    b.classList.add("lift");
    showTip(null);
    const t = slotAt(e.clientX, e.clientY);
    wDrag.t = t;
    $("pgrid").querySelectorAll(".hot").forEach((n) => n.classList.remove("hot"));
    if (t >= 0 && t !== slotOf(b.dataset.w)) {
      const n = $("pgrid").querySelector(`.slot[data-slot="${t}"]`) ||
        $("pgrid").querySelector(`[data-w="${layout[t]?.id ?? layout[t - (t % 2)]?.id}"]`);
      n?.classList.add("hot");
    }
  });
  const end = () => {
    if (!wDrag || wDrag.b !== b) return;
    const d = wDrag;
    wDrag = null;
    $("pgrid").classList.remove("dragging");
    b.classList.remove("lift");
    $("pgrid").querySelectorAll(".hot").forEach((n) => n.classList.remove("hot"));
    if (!d.on) return;
    wJustDragged = true;
    setTimeout(() => (wJustDragged = false), 50);
    if (d.t >= 0) moveWidget(slotOf(b.dataset.w), d.t);
  };
  b.addEventListener("pointerup", end);
  b.addEventListener("pointercancel", end);
  // Et drag skal ikke også telle som klikk.
  b.addEventListener("click", (e) => {
    if (wJustDragged) {
      e.stopImmediatePropagation();
      e.preventDefault();
    }
  }, true);
  b.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    e.stopPropagation();
    const id = b.dataset.w;
    const big = layout[slotOf(id)]?.big;
    popup([
      big
        ? { id: "small", text: "Small icon", action: () => setBig(id, false) }
        : { id: "big", text: "Big icon (uses 2 slots)", enabled: canBeBig(id), action: () => setBig(id, true) },
      { item: "Separator" },
      { id: "tip", text: "Drag icons to move them", enabled: false },
      {
        id: "reset",
        text: "Reset widget layout",
        action: () => {
          localStorage.removeItem(WKEY);
          layout = loadLayout();
          saveLayout();
        },
      },
    ]);
  });
}
drawWidgets();
$("btnAdd").addEventListener("click", addApps);
document.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  if (e.target.closest("#dock")) dockMenu();
});

// ---------- Slipp filer på dokken ----------

(async () => {
  try {
    const wv = window.__TAURI__.webview.getCurrentWebview();
    await wv.onDragDropEvent(async (ev) => {
      const t = ev.payload.type;
      $("dock").classList.toggle("drop", t === "enter" || t === "over");
      if (t === "drop" && ev.payload.paths?.length) {
        await invoke("dock_add_apps", { paths: ev.payload.paths });
        load();
      }
    });
  } catch (e) {
    console.warn("Filslipp ikke tilgjengelig", e);
  }
})();

listen("dock-changed", load);
listen("dock-panels", (e) => setPanels(...e.payload));
listen("ctrl-through", (e) => document.documentElement.classList.toggle("ctrl-through", !!e.payload));
load();

// ^ = systemstatusfeltet (programmer ved klokka, f.eks. Black Desert).
// Åpner en liten boks over knappen med de ekte ikonene, som «Vis skjulte ikoner»
// på oppgavelinja. Klikk = åpne, høyreklikk = appens egen meny.
$("btnTray").addEventListener("click", () => {
  const r = $("btnTray").getBoundingClientRect();
  invoke("dock_tray_flyout", { x: r.left + r.width / 2, y: r.top }).catch(() => invoke("dock_tray").catch(() => {}));
});

// ---------- Språk ----------
async function checkLang() {
  try {
    const l = await invoke("dock_lang");
    if (l) $("btnLang").textContent = l;
  } catch {}
}
$("btnLang").addEventListener("click", async () => {
  await invoke("dock_keys", { combo: "lang" });
  setTimeout(checkLang, 400);
});
setInterval(() => !document.hidden && checkLang(), 1500);
// Skjult dokk (spill i fullskjerm) spør ikke; oppdater med en gang den vises igjen.
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) { checkRunning(); refreshVol(); checkLang(); tick(); }
});
checkLang();
