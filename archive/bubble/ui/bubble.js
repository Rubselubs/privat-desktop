// Såpeboblen på skrivebordet: hold musa over, så vokser en linje med appene dine ut nedover.
//   Klikk app      = start den (eller hent den fram)
//   Høyreklikk     = flytt/fjern, legg til app, skjul boblen
//   Slipp en snarvei på boblen = legg den til
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { Menu } = window.__TAURI__.menu;
const { getCurrentWindow } = window.__TAURI__.window;
const $ = (id) => document.getElementById(id);
const win = getCurrentWindow();

const BASE = 96, SLOT = 56;
let apps = [];
let isOpen = false;
let closeT = 0;
const iconCache = new Map();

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
  if (url) iconCache.set(path, url); // ikke husk bommer: prøv igjen neste gang
  return url;
}

async function popup(items) {
  const m = await Menu.new({ items });
  await m.popup();
}

function save() {
  invoke("bubble_save", { apps: apps.map(({ path, name }) => ({ path, name })) }).catch(() => {});
}

function move(i, to) {
  if (to < 0 || to >= apps.length) return;
  const [a] = apps.splice(i, 1);
  apps.splice(to, 0, a);
  save();
  render();
}

function render() {
  const box = $("apps");
  box.innerHTML = "";
  apps.forEach((a, i) => {
    const b = document.createElement("button");
    b.className = "app";
    b.title = a.name;
    b.style.setProperty("--i", i);
    b.textContent = (a.name[0] || "?").toUpperCase();
    iconFor(a.path).then((url) => {
      if (url) b.innerHTML = `<img src="${url}" alt="" />`;
    });
    if (a.missing) {
      b.classList.add("missing");
      b.title = `${a.name} no longer exists on this PC. Right-click to remove it, or add it again.`;
    }
    b.addEventListener("click", async () => {
      if (a.missing) return;
      const ok = await invoke("dock_launch", { path: a.path }).then(() => true).catch(() => false);
      if (!ok) b.classList.add("missing");
      close(true);
    });
    b.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      e.stopPropagation();
      popup([
        { id: "open", text: `Open ${a.name}`, action: () => invoke("dock_launch", { path: a.path }) },
        { item: "Separator" },
        { id: "up", text: "Move up", enabled: i > 0, action: () => move(i, i - 1) },
        { id: "down", text: "Move down", enabled: i < apps.length - 1, action: () => move(i, i + 1) },
        { item: "Separator" },
        { id: "rm", text: "Remove from the bubble", action: () => { apps.splice(i, 1); save(); render(); } },
      ]);
    });
    box.appendChild(b);
  });
  // Tom boble: vis en «+» så det er lett å komme i gang.
  if (!apps.length) {
    const b = document.createElement("button");
    b.className = "app add";
    b.title = "Add app (or right-click an app in the dock → Add to bubble)";
    b.style.setProperty("--i", 0);
    b.textContent = "+";
    b.addEventListener("click", addApps);
    box.appendChild(b);
  }
  if (isOpen) invoke("bubble_resize", { height: height() }).catch(() => {});
}

function height() {
  return BASE + Math.max(1, apps.length) * SLOT + 16;
}

async function open() {
  clearTimeout(closeT);
  if (isOpen) return;
  isOpen = true;
  await invoke("bubble_resize", { height: height() }).catch(() => {});
  requestAnimationFrame(() => $("wrap").classList.add("open"));
}

function close(now) {
  clearTimeout(closeT);
  closeT = setTimeout(() => {
    if (!isOpen) return;
    isOpen = false;
    $("wrap").classList.remove("open");
    setTimeout(() => !isOpen && invoke("bubble_resize", { height: BASE }).catch(() => {}), 380);
  }, now ? 150 : 450);
}

async function addApps() {
  await invoke("bubble_add_apps", { paths: null }).catch(() => {});
  load();
}

async function load() {
  apps = (await invoke("bubble_get").catch(() => [])) || [];
  render();
}

$("bubble").addEventListener("mouseenter", open);
$("bubble").addEventListener("mousedown", (e) => {
  if (e.button !== 0 || !e.altKey || window.WLock?.locked) return;
  e.preventDefault();
  e.stopPropagation();
  win.startDragging().catch(() => {});
});
document.body.addEventListener("mouseenter", () => isOpen && clearTimeout(closeT));
document.documentElement.addEventListener("mouseleave", () => close(false));
$("bubble").addEventListener("click", (e) => {
  if (e.altKey) return;
  isOpen ? close(true) : open();
});
document.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  popup([
    { id: "add", text: "Add app …", action: addApps },
    { item: "Separator" },
    { id: "off", text: "Hide the bubble (turn it back on under ⚙ in the dock)", action: () => invoke("bubble_set_enabled", { on: false }) },
  ]);
});

listen("bubble-changed", load);
(async () => {
  try {
    const wv = window.__TAURI__.webview.getCurrentWebview();
    await wv.onDragDropEvent(async (ev) => {
      const t = ev.payload.type;
      $("wrap").classList.toggle("drop", t === "enter" || t === "over");
      if (t === "drop" && ev.payload.paths?.length) {
        await invoke("bubble_add_apps", { paths: ev.payload.paths });
        load();
      }
    });
  } catch {}
})();
load();
