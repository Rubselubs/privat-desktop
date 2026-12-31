// App-dokken nederst: erstatter Windows-oppgavelinja.
//   Start-knapp (venstre) · festede apper · åpne programmer · musikk/AI/Claude · lyd · klokke · ⚙
//   Klikk app      = start den (eller hent den fram hvis den er åpen)
//   Hold over app  = har den flere vinduer, vis dem så du kan velge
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
let smartPopupPositioning = true;
let popupDirection = "up";
let dockScale = 95;

// Meld den synlige dokken til Rust, som lar musa gå gjennom det gjennomsiktige området rundt
// (ellers kan du ikke gripe kantene på vinduer som ligger rett bak).
function reportHit() {
  const r = $("dock").getBoundingClientRect();
  invoke("dock_hit_rect", { left: r.left, top: r.top, right: r.right, bottom: r.bottom }).catch(() => {});
}
window.addEventListener("resize", reportHit);

function applyScale() {
  $("dock").style.transformOrigin = "50% 100%";
  $("dock").style.transform = dockScale === 100 ? "" : `scale(${dockScale / 100})`;
  reportHit();
}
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

function tile(name, path, title, hwnd) {
  const el = document.createElement("button");
  el.className = "app";
  el.dataset.name = title || name;
  el.innerHTML = `<span class="disc">${esc((name[0] || "?").toUpperCase())}</span><span class="dot"></span>`;
  setIcon(el, path);
  el.addEventListener("pointerenter", () => hoverApp(el, path, hwnd));
  el.addEventListener("pointerleave", () => {
    clearTimeout(previewTimer);
    previewTile = null;
  });
  return el;
}

// ---------- Forhåndsvisning: har appen flere vinduer, velg hvilket (eget vindu, preview.rs) ----------
let previewTimer = 0;
let previewOpen = false;
let previewTile = null; // ikonet forhåndsvisningen gjelder: der vises ikke navnet i tillegg

function hoverApp(el, path, hwnd) {
  clearTimeout(previewTimer);
  if (!el.classList.contains("running")) return hidePreview();
  // Kort pause, så den ikke spretter opp når musa bare er på vei forbi.
  previewTimer = setTimeout(async () => {
    if (!el.isConnected || document.querySelector(".dragging")) return;
    const r = el.getBoundingClientRect();
    const icon = el.querySelector(".disc img")?.src || null;
    const args = { path, hwnd: hwnd || null, icon, x: r.left + r.width / 2, y: r.top, anchorWidth: r.width, anchorHeight: r.height };
    const open = await invoke("dock_preview", args).catch(() => false);
    if (!open) return;
    previewOpen = true;
    if (el.matches(":hover")) {
      previewTile = el;
      showTip(null);
    }
  }, previewOpen ? 120 : 350);
}
function hidePreview(always) {
  clearTimeout(previewTimer);
  previewTile = null;
  if (previewOpen || always) invoke("dock_preview_hide").catch(() => {});
  previewOpen = false;
}
listen("preview-close", () => {
  previewOpen = false;
  previewTile = null;
});
// Klikk, høyreklikk eller dra i dokken: bort med den. Også hvis den er på vei opp.
document.addEventListener("pointerdown", () => hidePreview(true), true);

// Rett etter at PC-en er slått på er ikke alltid Windows klar til å gi fra seg ikonet.
// Prøv igjen noen ganger, så bokstaven ikke blir stående til neste omstart.
const ICON_RETRY = [3, 10, 30, 120];
async function setIcon(el, path, n = 0) {
  const url = await iconFor(path);
  if (url) el.querySelector(".disc").innerHTML = `<img src="${url}" alt="" />`;
  else if (n < ICON_RETRY.length) setTimeout(() => el.isConnected && setIcon(el, path, n + 1), ICON_RETRY[n] * 1000);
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
    const el = tile(o.name, o.path, o.title || o.name, o.hwnd);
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
  // offsetWidth: følger ikke dock-skalaen (transform), i motsetning til rect-målinger
  const dockW = $("dock").offsetWidth;
  const fixed = dockW - box.offsetWidth;
  const maxDock = Math.round(window.screen.width * 0.68);
  const avail = Math.max(120, maxDock - fixed - sepW);
  const slot = Math.max(46, Math.min(58, Math.floor(avail / Math.max(1, n))));
  box.style.setProperty("--slot", slot + "px");
  if (n * slot > avail) box.style.maxWidth = avail + sepW + "px";
  requestAnimationFrame(() => {
    const w = $("dock").offsetWidth + 70;
    invoke("dock_set_width", { width: w }).catch(() => {});
    reportHit();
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
  smartPopupPositioning = v.smart_popup_positioning !== false;
  popupDirection = v.popup_direction || "up";
  dockScale = Math.min(100, Math.max(85, v.scale_pct || 95));
  applyScale();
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
    claudeApp = !!r.claude;
    markClaude();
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

// ---------- Hover: bare utheving av ikonet under musa (ingen forstørrelse) ----------
// Forstørrelse som startet før musa var over ikonet gjorde dokken vanskelig å komme forbi.

$("dock").addEventListener("mouseleave", () => showTip(null));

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
  showTip(el && el !== previewTile && !document.querySelector(".dragging") ? el : null);
});

// ---------- Dra for å flytte (uten HTML-drag, så filslipp fortsatt virker) ----------

function startDrag(e, el, i) {
  if (e.button !== 0) return;
  if (window.WLock?.locked) {
    // Låst: ingen dra-og-slipp, men et klikk skal fortsatt starte appen.
    const done = () => {
      window.removeEventListener("pointerup", done);
      launch(i, el);
    };
    window.addEventListener("pointerup", done);
    return;
  }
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
    { id: "startpin", text: "Pin to Artex Start", action: () => pinToStart(a) },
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

// Artex Start leser samme liste (localStorage deles mellom vinduene).
function pinToStart(a) {
  let p = [];
  try { p = JSON.parse(localStorage.getItem("start-pins-v1") || "[]"); } catch {}
  if (!Array.isArray(p)) p = [];
  while (p.length < 14) p.push(null);
  if (p.some((x) => x && x.path.toLowerCase() === a.path.toLowerCase())) return;
  const i = p.findIndex((x, k) => k < 14 && !x);
  if (i < 0) return;
  p[i] = { name: a.name, path: a.path };
  localStorage.setItem("start-pins-v1", JSON.stringify(p));
}

async function dockMenu() {
  const winKey = await invoke("start_win_key_get").catch(() => true);
  const remap = await invoke("start_remap_get").catch(() => false);
  const jarvis = await invoke("jarvis_get").catch(() => ({ enabled: false }));
  const ss = await invoke("screensaver_get").catch(() => null);
  const lock = await invoke("lockscreen_enabled").catch(() => false);
  const focus = await invoke("focus_enabled").catch(() => false);
  const winAcc = await invoke("win_accent_enabled").catch(() => false);
  popup([
    // Som høyreklikk på Windows-oppgavelinjen. ShellExecute tar seg av UAC/auto-elevate,
    // og kjører Oppgavebehandling allerede, hentes det åpne vinduet fram.
    { id: "taskmgr", text: "Task Manager", action: () => invoke("dock_launch", { path: "taskmgr.exe" }).catch(() => {}) },
    { id: "openlog", text: "Open log", action: () => invoke("open_log").catch(() => {}) },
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
    {
      id: "dock-size",
      text: "Dock size",
      items: [100, 95, 90, 85].map((pct) => ({
        id: "dock-size-" + pct,
        text: pct + "%" + (pct === 100 ? " (largest)" : ""),
        checked: dockScale === pct,
        action: async () => {
          dockScale = pct;
          applyScale();
          await invoke("dock_scale_set", { pct });
        },
      })),
    },
    {
      id: "popup-position",
      text: "Widget popup positioning",
      items: [
        {
          id: "popup-smart",
          text: "Flip away from screen edges",
          checked: smartPopupPositioning,
          action: async () => {
            smartPopupPositioning = !smartPopupPositioning;
            await invoke("dock_popup_positioning_set", { smart: smartPopupPositioning, direction: null });
          },
        },
        { item: "Separator" },
        ...[["up", "Up"], ["down", "Down"], ["left", "Left"], ["right", "Right"]].map(([direction, name]) => ({
          id: "popup-direction-" + direction,
          text: `Prefer opening ${name.toLowerCase()}`,
          checked: popupDirection === direction,
          action: async () => {
            popupDirection = direction;
            await invoke("dock_popup_positioning_set", { smart: null, direction });
          },
        })),
      ],
    },
    { item: "Separator" },
    {
      id: "winkey",
      text: "Windows key opens Artex Start",
      checked: winKey,
      action: () => invoke("start_win_key_set", { on: !winKey }),
    },
    {
      id: "winkey-remap",
      text: "Block Windows Start completely (admin + restart)",
      checked: remap,
      action: () => invoke("start_remap_set", { on: !remap }).catch((e) => console.warn(e)),
    },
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
      text: "Artex borders on apps",
      checked: borders,
      action: async () => {
        borders = !borders;
        await invoke("borders_set", { on: borders });
      },
    },
    {
      id: "accent",
      text: "Artex-farge",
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
          text: "Windows color follows Artex",
          checked: !!winAcc,
          action: () => invoke("win_accent_set_enabled", { on: !winAcc }),
        },
      ],
    },
    {
      id: "lock",
      text: "Artex-style lock screen (follows the wallpaper)",
      checked: !!lock,
      action: () => invoke("lockscreen_set_enabled", { on: !lock }),
    },
    {
      id: "focus",
      text: "Focus mode in games (still image + Artex red)",
      checked: !!focus,
      action: () => invoke("focus_set_enabled", { on: !focus }),
    },
    {
      id: "jarvis",
      text: "«Artex» voice commands",
      checked: !!jarvis.enabled,
      action: () => invoke("jarvis_set_enabled", { on: !jarvis.enabled }),
    },
    {
      id: "lock",
      text: "Lock widgets and panels (no dragging or resizing)",
      checked: !!(window.WLock?.manual),
      action: async () => {
        const v = await invoke("widgets_lock_get");
        await invoke("widgets_lock_set", { manual: !v.manual });
      },
    },
    {
      id: "autolock",
      text: "Lock automatically while a game is active",
      checked: !!(window.WLock?.auto),
      action: async () => {
        const v = await invoke("widgets_lock_get");
        await invoke("widgets_lock_set", { auto: !v.auto });
      },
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
    { id: "quit", text: "Quit Artex", action: () => invoke("dock_quit") },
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
        text: "Artex screensaver",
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

// Klikk = Artex Start (Windows sin Start brukes ikke lenger).
$("btnStart").addEventListener("click", () => invoke("start_toggle"));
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
  invoke("dock_boost_flyout", { x: r.left + r.width / 2, y: r.top, anchorWidth: r.width, anchorHeight: r.height }).catch(() => {});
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
  invoke("dock_volpop", { who: "dock", on: true, x: r.left + r.width / 2, y: r.top, anchorWidth: r.width, anchorHeight: r.height }).catch(() => {});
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

// Claude-knappen lyser når skrivebordsappen er åpen, eller når nettpanelet (reserven) vises.
let claudeApp = false;
let claudePanel = false;
function markClaude() {
  document.querySelector('[data-panel="claude"]').classList.toggle("on", claudeApp || claudePanel);
}

function setPanels(music, chat, claude, sysmon, bdo) {
  document.querySelector('[data-panel="bdo"]')?.classList.toggle("on", !!bdo);
  document.querySelector('[data-panel="sysmon"]').classList.toggle("on", !!sysmon);
  document.querySelector('[data-panel="music"]').classList.toggle("on", !!music);
  document.querySelector('[data-panel="chat"]').classList.toggle("on", !!chat);
  claudePanel = !!claude;
  markClaude();
}

for (const b of document.querySelectorAll("[data-panel]")) {
  b.addEventListener("click", () => invoke("dock_toggle_panel", { label: b.dataset.panel }));
}
$("btnMenu").addEventListener("click", dockMenu);
$("btnTaskmgr").addEventListener("click", () => invoke("dock_launch", { path: "taskmgr.exe" }).catch(() => {}));

// ---------- Widgetene ----------
// layout = rekkefølgen på widgetene: [{ id, size }]. size = ikonstørrelse i px.
// Små ikoner (24) står to og to over hverandre; større ikoner får en hel kolonne.
// Ingen grense på antall: raden vokser sidelengs. Dra for å flytte, høyreklikk for størrelse.
// Lagres i dokkens localStorage. Nye widgets havner bakerst.
const WKEY = "dock-widgets-v2";
const SIZES = [["Small", 24], ["Medium", 32], ["Big", 40], ["Large", 48], ["Huge", 58]];
const WIDGETS = [...document.querySelectorAll("#pgrid [data-w]")].map((b) => b.dataset.w);
let layout = loadLayout();

function loadLayout() {
  let l = null;
  try {
    l = JSON.parse(localStorage.getItem(WKEY));
  } catch {}
  if (!Array.isArray(l)) {
    // Fra den gamle 6-plass-oppsettet (indeks = kolonne * 2 + rad).
    try {
      const old = JSON.parse(localStorage.getItem("dock-widgets-v1"));
      if (Array.isArray(old)) l = old.filter(Boolean).map((v) => ({ id: v.id, size: v.big ? 40 : 24 }));
    } catch {}
  }
  if (!Array.isArray(l)) {
    l = ["music", "chat", "claude", "sysmon", "taskmgr"].map((id) => ({ id, size: 24 }));
  }
  const seen = new Set();
  l = l.filter((v) => v && WIDGETS.includes(v.id) && !seen.has(v.id) && seen.add(v.id))
    .map((v) => ({ id: v.id, size: Math.max(24, Math.min(58, Math.round(Number(v.size) || 24))) }));
  for (const id of WIDGETS) if (!seen.has(id)) l.push({ id, size: 24 });
  return l;
}
function saveLayout() {
  localStorage.setItem(WKEY, JSON.stringify(layout));
  drawWidgets();
}
const slotOf = (id) => layout.findIndex((v) => v.id === id);

function drawWidgets() {
  const g = $("pgrid");
  let col = 0, half = false; // half = en liten står alene i kolonnen og kan få en over seg/under seg
  for (const v of layout) {
    const b = g.querySelector(`[data-w="${v.id}"]`);
    if (!b) continue;
    b.hidden = false;
    const small = v.size <= 24;
    if (small && half) {
      b.style.gridColumn = String(col);
      b.style.gridRow = "2";
      half = false;
    } else {
      col++;
      b.style.gridColumn = String(col);
      b.style.gridRow = small ? "1" : "1 / span 2";
      half = small;
    }
    b.classList.toggle("big", !small);
    b.style.width = b.style.height = v.size + "px";
    b.style.setProperty("--wi", Math.round(v.size * 0.52) + "px");
  }
  g.style.gridTemplateColumns = `repeat(${Math.max(1, col)}, minmax(24px, auto))`;
  fit();
}

// Flytt widget fra posisjon s til posisjon t.
function moveWidget(s, t) {
  if (s === t || s < 0 || t < 0) return;
  const [w] = layout.splice(s, 1);
  layout.splice(t, 0, w);
  saveLayout();
}
function setSize(id, size) {
  const i = slotOf(id);
  if (i < 0) return;
  layout[i].size = size;
  saveLayout();
}

let wDrag = null;
let wJustDragged = false;
function slotAt(x, y) {
  const items = [...$("pgrid").querySelectorAll("[data-w]")].filter((n) => !n.hidden);
  for (const n of items) {
    const r = n.getBoundingClientRect();
    const pad = 3;
    if (x >= r.left - pad && x <= r.right + pad && y >= r.top - pad && y <= r.bottom + pad) return slotOf(n.dataset.w);
  }
  // Til høyre for alle: sett bakerst.
  const last = items.reduce((m, n) => Math.max(m, n.getBoundingClientRect().right), 0);
  if (x > last && x < last + 40) return layout.length - 1;
  return -1;
}
for (const b of document.querySelectorAll("#pgrid [data-w]")) {
  b.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || window.WLock?.locked) return;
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
    if (t >= 0 && t !== slotOf(b.dataset.w)) $("pgrid").querySelector(`[data-w="${layout[t].id}"]`)?.classList.add("hot");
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
    const cur = layout[slotOf(id)]?.size;
    popup([
      ...SIZES.map(([name, px]) => ({ id: "s" + px, text: (cur === px ? "● " : "") + `${name} icon`, action: () => setSize(id, px) })),
      { item: "Separator" },
      { id: "tip", text: "Drag icons to move them", enabled: false },
      {
        id: "reset",
        text: "Reset widget layout",
        action: () => {
          localStorage.removeItem(WKEY);
          localStorage.removeItem("dock-widgets-v1");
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
  invoke("dock_tray_flyout", { x: r.left + r.width / 2, y: r.top, anchorWidth: r.width, anchorHeight: r.height }).catch(() => invoke("dock_tray").catch(() => {}));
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
