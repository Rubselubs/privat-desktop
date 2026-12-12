// Lydboost-panelet over volumknappen i dokken. Styrer Equalizer APO via appen
// (skriver privat-desktop.txt i APO sin config-mappe). Peace kan brukes ved siden av.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const KEYS = ["boost", "bass", "mid", "treble"];
let vals = { boost: 0, bass: 0, mid: 0, treble: 0 };
let saveT = 0;

const fmt = (v) => (v > 0 ? "+" : "") + Number(v).toFixed(1).replace(".0", "") + " dB";

function paint() {
  for (const k of KEYS) {
    $(k).value = vals[k];
    $(k + "V").textContent = fmt(vals[k]);
  }
  $("warn").hidden = vals.boost <= 6;
  document.querySelectorAll("#presets .chip").forEach((b) => b.classList.toggle("on", Number(b.dataset.b) === vals.boost));
  $("st").textContent = vals.boost > 0 ? "on " + fmt(vals.boost) : "off";
}

// Høyden måles fra innholdet (ikke fra boksen, som fyller hele vinduet:
// da vokste panelet litt for hver gang det ble åpnet).
let lastH = 0;
async function placeBox(force) {
  const hd = document.querySelector(".hd");
  const h = Math.ceil(hd.offsetHeight + 8 + document.querySelector(".cols").offsetHeight + 20 + 2 + 10);
  if (!force) {
    // Bare endre størrelse mens panelet er åpent (place viser vinduet).
    if (Math.abs(h - lastH) < 2) return;
    const vis = await window.__TAURI__.window.getCurrentWindow().isVisible().catch(() => false);
    if (!vis) return;
  }
  lastH = h;
  invoke("boost_flyout_place", { w: 560, h }).catch(() => {});
}

function save() {
  clearTimeout(saveT);
  saveT = setTimeout(() => invoke("boost_set", { values: vals }).catch((e) => ($("st").textContent = String(e))), 120);
}

async function refreshMute() {
  const v = await invoke("dock_volume", { set: null, mute: null }).catch(() => null);
  if (v) $("mute").classList.toggle("on", v.muted);
  $("mute").textContent = v && v.muted ? "Muted" : "Mute";
}

async function load() {
  const s = await invoke("boost_get").catch(() => ({ installed: false }));
  $("setup").hidden = s.installed;
  $("grant").hidden = !s.installed || s.writable;
  $("main").hidden = !s.installed || !s.writable;
  $("peaceOpen").hidden = !s.peace;
  $("peaceGet").hidden = !!s.peace;
  if (s.values) vals = s.values;
  if (!s.installed) $("st").textContent = "not installed";
  else paint();
  refreshMute();
  await loadMixer();
  requestAnimationFrame(() => placeBox(true));
}

for (const k of KEYS) {
  $(k).addEventListener("input", (e) => {
    vals[k] = Number(e.target.value);
    paint();
    save();
  });
}
document.querySelectorAll("#presets .chip").forEach((b) =>
  b.addEventListener("click", () => {
    vals.boost = Number(b.dataset.b);
    paint();
    save();
  })
);
document.querySelectorAll("[data-open]").forEach((b) => b.addEventListener("click", () => invoke("boost_open", { what: b.dataset.open })));
$("grantBtn").addEventListener("click", async () => {
  $("grantBtn").textContent = "Waiting for Windows …";
  await invoke("boost_grant").catch((e) => ($("st").textContent = String(e)));
  $("grantBtn").textContent = "Grant access";
  load();
});
$("mute").addEventListener("click", async () => {
  const v = await invoke("dock_volume", { set: null, mute: null }).catch(() => null);
  if (v) await invoke("dock_volume", { set: null, mute: !v.muted });
  refreshMute();
});
document.addEventListener("keydown", (e) => e.key === "Escape" && window.__TAURI__.window.getCurrentWindow().hide());

// ---- Lydmikser: eget volum per åpent program (som Windows sin volummikser) ----
const icons = new Map();
async function exeIcon(exe) {
  if (!exe) return null;
  if (icons.has(exe)) return icons.get(exe);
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
  icons.set(exe, url);
  return url;
}
let dragging = false;
async function loadMixer() {
  if (dragging) return;
  const apps = await invoke("dock_mixer_get").catch(() => []);
  const box = $("mixer");
  const key = apps.map((a) => a.exe).join("|");
  if (key === box.dataset.key) {
    // Samme programmer: bare oppdater tallene (ingen blinking).
    apps.forEach((a, i) => {
      const row = box.children[i];
      row.classList.toggle("muted", a.muted);
      row.querySelector("input").value = a.volume;
      row.querySelector("i").textContent = a.volume;
    });
    return;
  }
  box.dataset.key = key;
  box.textContent = "";
  $("mixEmpty").hidden = apps.length > 0;
  for (const a of apps) {
    const row = document.createElement("div");
    row.className = "app" + (a.muted ? " muted" : "");
    row.innerHTML = `<button class="ic" title="Mute / unmute">${(a.name[0] || "?").toUpperCase()}</button><span class="nm"></span><input type="range" min="0" max="100" /><i></i>`;
    row.querySelector(".nm").textContent = a.name;
    const r = row.querySelector("input");
    const v = row.querySelector("i");
    r.value = a.volume;
    v.textContent = a.volume;
    r.addEventListener("pointerdown", () => (dragging = true));
    r.addEventListener("pointerup", () => (dragging = false));
    r.addEventListener("input", () => {
      v.textContent = r.value;
      invoke("dock_mixer_set", { exe: a.exe, volume: Number(r.value), mute: null });
    });
    row.querySelector(".ic").addEventListener("click", () => {
      a.muted = !row.classList.contains("muted");
      row.classList.toggle("muted", a.muted);
      invoke("dock_mixer_set", { exe: a.exe, volume: null, mute: a.muted });
    });
    exeIcon(a.exe).then((u) => u && (row.querySelector(".ic").innerHTML = `<img src="${u}" alt="" />`));
    box.appendChild(row);
  }
  requestAnimationFrame(() => placeBox(false));
}
setInterval(() => !document.hidden && loadMixer(), 3000);

listen("boost-open", load);
load();
