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
  $("st").textContent = vals.boost > 0 ? "aktiv " + fmt(vals.boost) : "av";
}

function save() {
  clearTimeout(saveT);
  saveT = setTimeout(() => invoke("boost_set", { values: vals }).catch((e) => ($("st").textContent = String(e))), 120);
}

async function refreshMute() {
  const v = await invoke("dock_volume", { set: null, mute: null }).catch(() => null);
  if (v) $("mute").classList.toggle("on", v.muted);
  $("mute").textContent = v && v.muted ? "Dempet" : "Demp";
}

async function load() {
  const s = await invoke("boost_get").catch(() => ({ installed: false }));
  $("setup").hidden = s.installed;
  $("grant").hidden = !s.installed || s.writable;
  $("main").hidden = !s.installed || !s.writable;
  $("peaceOpen").hidden = !s.peace;
  $("peaceGet").hidden = !!s.peace;
  if (s.values) vals = s.values;
  if (!s.installed) $("st").textContent = "ikke installert";
  else paint();
  refreshMute();
  requestAnimationFrame(() => {
    const b = $("box");
    invoke("boost_flyout_place", { w: 280, h: b.scrollHeight + 12 }).catch(() => {});
  });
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
  $("grantBtn").textContent = "Venter på Windows …";
  await invoke("boost_grant").catch((e) => ($("st").textContent = String(e)));
  $("grantBtn").textContent = "Gi tilgang";
  load();
});
$("mute").addEventListener("click", async () => {
  const v = await invoke("dock_volume", { set: null, mute: null }).catch(() => null);
  if (v) await invoke("dock_volume", { set: null, mute: !v.muted });
  refreshMute();
});
document.addEventListener("keydown", (e) => e.key === "Escape" && window.__TAURI__.window.getCurrentWindow().hide());

listen("boost-open", load);
load();
