// Boksen over ^-knappen i dokken: ikonene i systemstatusfeltet, som på oppgavelinja.
//   Klikk       = åpne (samme som et klikk på ikonet ved klokka)
//   Høyreklikk  = appens egen meny (f.eks. «Avslutt»)
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const COLS = 5, CELL = 40, GAP = 4, PAD = 8;
const exeIcons = new Map();

async function exeIcon(exe) {
  if (!exe) return null;
  if (exeIcons.has(exe)) return exeIcons.get(exe);
  let url = null;
  try {
    const ic = await invoke("dock_icon", { path: exe });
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
  exeIcons.set(exe, url);
  return url;
}

function place(n) {
  const cols = Math.max(1, Math.min(COLS, n));
  const rows = Math.max(1, Math.ceil(n / COLS));
  document.documentElement.style.setProperty("--cols", cols);
  const w = n ? cols * CELL + (cols - 1) * GAP + PAD * 2 + 2 : 170;
  const h = n ? rows * CELL + (rows - 1) * GAP + PAD * 2 + 2 + 10 : 52;
  return invoke("tray_flyout_place", { w, h }).catch(() => {});
}

// Apper du har sendt hit fra dokken ("Send to tray"): klikk = vis vinduet igjen.
async function parkedIcon(path) {
  const url = await invoke("app_icon_png", { path }).catch(() => null);
  return url || exeIcon(path);
}
function addParked(grid, p) {
  const b = document.createElement("button");
  b.className = "it";
  b.title = p.name;
  b.textContent = (p.name[0] || "?").toUpperCase();
  parkedIcon(p.path).then((url) => url && (b.innerHTML = `<img src="${url}" alt="" />`));
  const show = () => invoke("dock_unpark", { path: p.path }).catch(() => {});
  b.addEventListener("click", show);
  b.addEventListener("contextmenu", async (e) => {
    e.preventDefault();
    const m = await window.__TAURI__.menu.Menu.new({
      items: [
        { id: "open", text: `Show ${p.name}`, action: show },
        { item: "Separator" },
        { id: "kill", text: "Force end", action: () => { window.__TAURI__.window.getCurrentWindow().hide(); invoke("dock_unpark", { path: p.path }).then(() => invoke("dock_force_end", { path: p.path, hwnd: null })).catch(() => {}); } },
      ],
    });
    await m.popup();
  });
  grid.appendChild(b);
}

// Skjulte ikoner: samme liste som dokken (localStorage "dock-hidden-v1").
const HKEY = "dock-hidden-v1";
function hiddenList() {
  try {
    const l = JSON.parse(localStorage.getItem(HKEY));
    if (Array.isArray(l)) return l;
  } catch {}
  return ["dock:hwinfo64.exe", "dock:hwinfo32.exe", "tray:hwinfo64.exe", "tray:hwinfo32.exe"];
}
const trayKey = (it) => "tray:" + (it.exe ? it.exe.toLowerCase().split("\\").pop() : (it.name || "").toLowerCase());
const isHidden = (it) => hiddenList().includes(trayKey(it));
function setHidden(it, hide) {
  const l = hiddenList().filter((x) => x !== trayKey(it));
  if (hide) l.push(trayKey(it));
  localStorage.setItem(HKEY, JSON.stringify(l));
  load();
}
const showHidden = () => localStorage.getItem("dock-show-hidden") === "1";

async function load() {
  const parked = (await invoke("dock_parked").catch(() => [])) || [];
  const items = ((await invoke("dock_tray_items").catch(() => [])) || []).filter((it) => showHidden() || !isHidden(it));
  const grid = $("grid");
  grid.innerHTML = "";
  for (const p of parked) addParked(grid, p);
  $("empty").hidden = items.length + parked.length > 0;
  $("empty").textContent = "No icons by the clock";
  for (const it of items) {
    const b = document.createElement("button");
    b.className = "it";
    b.title = it.name;
    b.textContent = (it.name[0] || "?").toUpperCase();
    b.classList.toggle("hid", isHidden(it));
    const setImg = (url) => url && (b.innerHTML = `<img src="${url}" alt="" />`);
    if (it.png) setImg(it.png);
    else exeIcon(it.exe).then(setImg);
    const act = (right) => invoke("dock_tray_activate", { name: it.name, exe: it.exe, promoted: it.promoted, right }).catch(() => {});
    b.addEventListener("click", () => act(false));
    // Høyreklikk = vår egen meny. Appens egen meny kan bare vises fra den ekte
    // oppgavelinja (Windows 11), så den er tatt bort: Ruben vil ikke at den dukker opp.
    b.addEventListener("contextmenu", async (e) => {
      e.preventDefault();
      const hide = () => window.__TAURI__.window.getCurrentWindow().hide();
      const items = [
        { id: "open", text: `Open ${it.name}`, action: () => act(false) },
      ];
      items.push(
        isHidden(it)
          ? { id: "unhide", text: "Unhide", action: () => setHidden(it, false) }
          : { id: "hide", text: "Hide (keeps running)", action: () => setHidden(it, true) },
      );
      if (it.exe) {
        items.push(
          { item: "Separator" },
          { id: "loc", text: "Open file location", action: () => { hide(); invoke("dock_open_location", { path: it.exe }).catch(() => {}); } },
          { id: "kill", text: "Force end", action: () => { hide(); invoke("dock_force_end", { path: it.exe, hwnd: null }).catch((err) => console.warn(err)); } },
        );
      }
      const m = await window.__TAURI__.menu.Menu.new({ items });
      await m.popup();
    });
    grid.appendChild(b);
  }
  await place(items.length + parked.length);
}

document.addEventListener("contextmenu", (e) => e.preventDefault());
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") window.__TAURI__.window.getCurrentWindow().hide();
});
listen("tray-open", load);
load();
