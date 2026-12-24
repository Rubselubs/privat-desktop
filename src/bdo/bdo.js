// BDO-tidtaker: NEXT | IN | AT-linje over spillet, pluss koder du kan kopiere.
// Alt kommer fra Rust (fast EU-tabell + kodesiden); spillet røres ikke.

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;
const { LogicalSize } = window.__TAURI__.dpi;
const win = getCurrentWindow();
const $ = (id) => document.getElementById(id);
const BAR_H = 46;

let v = null; // siste bdo_get
let skew = 0; // Rust-klokka minus JS-klokka
let view = ""; // "", "list", "codes", "settings"
let panel = null;

const pad = (n) => String(n).padStart(2, "0");
const hhmm = (ms) => { const d = new Date(ms); return `${pad(d.getHours())}:${pad(d.getMinutes())}`; };
const now = () => Date.now() + skew;
function left(ms) {
  const s = Math.max(0, Math.round((ms - now()) / 1000));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = s % 60;
  return h ? `${h}:${pad(m)}:${pad(x)}` : `${m}:${pad(x)}`;
}
const initials = (names) => names.length > 1 ? names.map((n) => n[0]).join("") : names[0].replace(/[^A-Za-z]/g, "").slice(0, 2).toUpperCase();
function dayLabel(ms) {
  const d = new Date(ms), t = new Date(now());
  const diff = Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()) - new Date(t.getFullYear(), t.getMonth(), t.getDate())) / 86400000);
  return diff === 0 ? "" : diff === 1 ? "Tmrw " : ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][d.getDay()] + " ";
}

async function load() {
  v = await invoke("bdo_get");
  skew = v.now - Date.now();
  renderCodesBadge();
  if (view) renderView();
  tick();
}

function tick() {
  if (!v) return;
  // Gått forbi neste spawn: hent ny liste.
  if (v.next.length && v.next[0].at <= now() - 1000) { load(); return; }
  const n = v.next[0];
  if (!n) return;
  $("name").textContent = n.names.join(" & ");
  const key = n.names.join("|");
  if ($("sig").dataset.k !== key) { $("sig").dataset.k = key; bossSigil($("sig"), n.names); }
  $("in").textContent = left(n.at);
  $("at").textContent = dayLabel(n.at) + hhmm(n.at);
  const lead = Math.max(5, ...(v.settings.leads || [])) * 60000;
  $("bar").classList.toggle("soon", n.at - now() <= lead);
  if (view === "list") for (const el of document.querySelectorAll("[data-at]")) el.textContent = left(+el.dataset.at);
}

function renderCodesBadge() {
  const n = v.codes.length;
  $("codeCount").textContent = n || "";
  $("btnCodes").classList.toggle("has", n > 0);
  $("btnCodes").title = n ? `${n} unused BDO code${n > 1 ? "s" : ""}: click to copy` : "BDO codes (none new)";
}

function renderView() {
  for (const el of document.querySelectorAll("[data-v]")) el.classList.toggle("hidden", el.dataset.v !== view);
  $("drop").classList.toggle("hidden", !view);
  $("btnCodes").classList.toggle("on", view === "codes");
  $("btnList").classList.toggle("on", view === "list");
  $("btnSet").classList.toggle("on", view === "settings");
  document.querySelector(".tools").classList.toggle("keep", !!view);
  if (view === "list") renderList();
  if (view === "codes") renderCodes();
  if (view === "settings") renderSettings();
  fit();
}

function renderList() {
  const off = v.settings.bosses_off;
  $("upcoming").innerHTML = "";
  for (const s of v.next) {
    const row = document.createElement("div");
    row.className = "up" + (s.names.every((n) => off.includes(n)) ? " muted" : "");
    row.innerHTML = `<span class="t"></span><span class="sig mini"></span><span class="n"></span><span class="r" data-at="${s.at}"></span>`;
    row.querySelector(".t").textContent = dayLabel(s.at) + hhmm(s.at);
    row.querySelector(".n").textContent = s.names.join(" & ");
    bossSigil(row.querySelector(".sig"), s.names);
    row.querySelector(".r").textContent = left(s.at);
    $("upcoming").append(row);
  }
}

function renderCodes() {
  const box = $("codeList");
  box.innerHTML = "";
  for (const c of v.codes) {
    const row = document.createElement("div");
    row.className = "crow";
    const b = document.createElement("button");
    b.className = "ccode";
    b.textContent = c.code;
    b.title = "Click to copy";
    b.addEventListener("click", async () => {
      try { await invoke("bdo_copy", { text: c.code }); } catch { await navigator.clipboard?.writeText(c.code).catch(() => {}); }
      b.classList.add("copied");
      b.textContent = "Copied";
      setTimeout(() => { b.classList.remove("copied"); b.textContent = c.code; }, 1100);
    });
    const info = document.createElement("div");
    info.className = "cinfo";
    info.textContent = c.reward + (c.until ? ` · until ${c.until}` : "");
    info.title = info.textContent;
    const u = document.createElement("button");
    u.className = "cused";
    u.textContent = "✓";
    u.title = "Mark as used (hides it)";
    u.addEventListener("click", async () => {
      await invoke("bdo_used", { code: c.code, used: true });
    });
    row.append(b, info, u);
    box.append(row);
  }
  const s = v.settings;
  const when = s.last_check ? `Checked ${hhmm(s.last_check)}.` : "Checking soon.";
  $("codeNote").innerHTML = "";
  $("codeNote").append(
    v.codes.length ? "" : "No unused codes right now. ",
    s.last_error ? s.last_error + " " : "",
    when + " ",
  );
  const r = document.createElement("a");
  r.href = "#";
  r.textContent = "Check now";
  r.style.color = "var(--accent)";
  r.addEventListener("click", async (e) => { e.preventDefault(); r.textContent = "Checking…"; await invoke("bdo_refresh"); load(); });
  $("codeNote").append(r);
  if (s.used.length) {
    const u = document.createElement("a");
    u.href = "#";
    u.textContent = " · Restore used ones";
    u.style.color = "var(--muted)";
    u.addEventListener("click", async (e) => {
      e.preventDefault();
      for (const code of s.used) await invoke("bdo_used", { code, used: false });
    });
    $("codeNote").append(u);
  }
}

function prefs() {
  return { leads: v.settings.leads, voice: $("voice").checked, volume: +$("volume").value, code_alerts: $("codeAlerts").checked, bosses_off: v.settings.bosses_off };
}
async function savePrefs() {
  const p = prefs();
  Object.assign(v.settings, p);
  await invoke("bdo_set", { prefs: p });
}

function renderSettings() {
  const s = v.settings;
  const lb = $("leads");
  lb.innerHTML = "";
  for (const m of [1, 2, 3, 5, 10, 15, 30]) {
    const c = document.createElement("button");
    c.className = "chip" + (s.leads.includes(m) ? "" : " off");
    c.textContent = m + " min";
    c.addEventListener("click", () => {
      const i = s.leads.indexOf(m);
      if (i >= 0) s.leads.splice(i, 1); else s.leads.push(m);
      s.leads.sort((a, b) => b - a);
      c.classList.toggle("off", i < 0);
      savePrefs();
    });
    lb.append(c);
  }
  $("voice").checked = s.voice;
  $("volume").value = s.volume ?? 60;
  $("codeAlerts").checked = s.code_alerts;
  $("opacity").value = panel?.opacity ?? 100;
  showLock();
  const chips = $("chips");
  chips.innerHTML = "";
  for (const b of v.bosses) {
    const c = document.createElement("button");
    c.className = "chip" + (s.bosses_off.includes(b) ? " off" : "");
    c.textContent = b;
    c.addEventListener("click", () => {
      const off = s.bosses_off;
      const i = off.indexOf(b);
      if (i >= 0) off.splice(i, 1); else off.push(b);
      c.classList.toggle("off", i < 0);
      savePrefs();
    });
    chips.append(c);
  }
}

for (const id of ["voice", "codeAlerts", "volume"]) $(id).addEventListener("change", savePrefs);
$("opacity").addEventListener("input", async () => {
  if (!panel) return;
  panel.opacity = +$("opacity").value;
  $("wrap").style.opacity = panel.opacity / 100;
  await invoke("save_panel_settings", { label: "bdo", panel });
});
$("onTop").addEventListener("change", async () => {
  if (!panel) return;
  panel.always_on_top = $("onTop").checked;
  await win.setAlwaysOnTop(panel.always_on_top).catch(() => {});
  await invoke("save_panel_settings", { label: "bdo", panel });
});
// Widgetlåsen er felles for alle widgets. Uten bryterne her så tidtakeren bare ut til å sitte fast.
async function showLock() {
  const l = await invoke("widgets_lock_get").catch(() => null);
  if (!l) return;
  $("lock").checked = !!l.manual;
  $("autolock").checked = !!l.auto;
  $("bar").title = !l.locked ? "" : l.manual ? "Locked. Unlock it in ⚙" : "Locked while a game is active. Change it in ⚙";
}
$("lock").addEventListener("change", () => invoke("widgets_lock_set", { manual: $("lock").checked }).then(showLock));
$("autolock").addEventListener("change", () => invoke("widgets_lock_set", { auto: $("autolock").checked }).then(showLock));
window.WLock?.onChange(showLock);
$("btnTest").addEventListener("click", () => invoke("bdo_test_alert"));

// Vinduet vokser nedover når en liste er åpen, og krymper til bare linja igjen.
async function fit() {
  const drop = $("drop");
  const h = view ? BAR_H + Math.min(drop.scrollHeight + 2, 460) : BAR_H;
  await invoke("bdo_fit", { height: h }).catch(() => {});
}
// Innholdet kan endre høyde (koder krysset av, flere linjer): tilpass igjen.
new ResizeObserver(() => fit()).observe(document.querySelector(".drop"));

function toggle(name) {
  view = view === name ? "" : name;
  renderView();
}
$("btnCodes").addEventListener("click", () => toggle("codes"));
$("btnList").addEventListener("click", () => toggle("list"));
$("btnSet").addEventListener("click", () => toggle("settings"));

listen("bdo-changed", load);

(async () => {
  panel = await invoke("get_panel_settings", { label: "bdo" }).catch(() => null);
  if (panel) {
    $("wrap").style.opacity = (panel.opacity || 100) / 100;
    $("onTop").checked = !!panel.always_on_top;
  }
  await load();
  fit();
  setInterval(tick, 1000);
  // Ny liste hvert 10. minutt (fanger også opp koder hentet i bakgrunnen).
  setInterval(load, 600000);
})();
