// Jarvis-skjermsparer (ett vindu per skjerm). Blar gjennom bildene, de levende
// bildene og videoene i bakgrunnsbiblioteket. All bevegelse/tast lukker den.

const T = window.__TAURI__;
const invoke = T ? T.core.invoke : async () => ({ items: [], monitor: 0 });
const src = (p) => (T ? T.core.convertFileSrc(p) : p);
const $ = (id) => document.getElementById(id);

const IMG_SEC = 14, LIVE_SEC = 22, GIF_SEC = 16, VIDEO_MAX_SEC = 30;
const stage = $("stage");
let list = [], pos = 0, cur = null, timer = 0, slideStart = 0, slideDur = 1;

// ---------- Lukk ved bevegelse ----------
let stopped = false;
function stop() {
  if (stopped) return;
  stopped = true;
  invoke("screensaver_stop").catch(() => {});
}
let base = null;
window.addEventListener("mousemove", (e) => {
  // Første hendelse kommer bare fordi vinduet dukket opp under musa.
  if (!base) { base = [e.screenX, e.screenY]; return; }
  if (Math.abs(e.screenX - base[0]) + Math.abs(e.screenY - base[1]) > 8) stop();
});
for (const ev of ["keydown", "mousedown", "wheel", "touchstart"]) window.addEventListener(ev, stop, { passive: true });
window.addEventListener("contextmenu", (e) => e.preventDefault());

// ---------- Klokke og ring ----------
const days = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const months = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
function tick() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, "0");
  $("time").textContent = `${p(d.getHours())}:${p(d.getMinutes())}`;
  $("date").textContent = `${days[d.getDay()]} ${months[d.getMonth()]} ${d.getDate()}`;
  $("ringtxt").textContent = p(d.getSeconds());
  $("sec").style.strokeDasharray = `${d.getSeconds() || 0.01} 60`;
}
setInterval(tick, 1000);
tick();
function progress() {
  const k = Math.min(1, (performance.now() - slideStart) / (slideDur * 1000));
  $("prog").style.width = (k * 100).toFixed(1) + "%";
  requestAnimationFrame(progress);
}
requestAnimationFrame(progress);

// ---------- Musikk som spilles ----------
async function music() {
  try {
    const m = await invoke("music_get_state");
    const on = m && m.playing && m.title;
    $("music").classList.toggle("hidden", !on);
    if (on) $("track").textContent = m.artist ? `${m.title} – ${m.artist}` : m.title;
  } catch {}
}

// ---------- Lysbilder ----------
function shuffle(a) {
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

function makeLayer(item) {
  const el = document.createElement("div");
  el.className = "layer";
  stage.appendChild(el);
  let done;
  const ready = new Promise((r) => (done = r));
  setTimeout(() => done(false), 6000);
  const L = { item, el, ready, scene: null, video: null };
  const url = src(item.path);
  if (item.kind === "video") {
    const v = document.createElement("video");
    v.muted = true; v.loop = true; v.playsInline = true; v.preload = "auto";
    v.addEventListener("playing", () => done(true), { once: true });
    v.addEventListener("error", () => done(false));
    v.src = url;
    el.appendChild(v);
    v.play().catch(() => {});
    L.video = v;
  } else if (item.kind === "live" && window.LiveScene) {
    const c = document.createElement("canvas");
    el.appendChild(c);
    fetch(src(item.path + ".live.json"))
      .then((r) => r.json())
      .catch(() => ({}))
      .then((sc) => {
        L.scene = window.LiveScene.create(c, { url, scene: sc, fit: "cover" });
        return L.scene.ready.then(() => { L.scene.start(1); done(true); });
      })
      .catch(() => done(false));
  } else {
    const img = new Image();
    img.decoding = "async";
    img.addEventListener("load", () => done(true));
    img.addEventListener("error", () => done(false));
    img.src = url;
    el.appendChild(img);
    if (item.kind !== "gif") {
      el.classList.add("kb");
      el.style.setProperty("--ox", 25 + Math.random() * 50 + "%");
      el.style.setProperty("--oy", 25 + Math.random() * 50 + "%");
    }
  }
  return L;
}

function destroy(L) {
  if (!L) return;
  try { L.scene?.destroy(); } catch {}
  if (L.video) { L.video.pause(); L.video.removeAttribute("src"); L.video.load(); }
  L.el.remove();
}

async function next(tries = 0) {
  clearTimeout(timer);
  if (stopped || !list.length) return;
  if (tries >= Math.min(list.length, 8)) { fallback(); return; }
  const item = list[pos % list.length];
  pos++;
  const L = makeLayer(item);
  const ok = await L.ready;
  if (!ok) { destroy(L); return next(tries + 1); }
  let dur = item.kind === "live" ? LIVE_SEC : item.kind === "gif" ? GIF_SEC : IMG_SEC;
  if (item.kind === "video") {
    const d = L.video.duration;
    dur = isFinite(d) && d > 4 ? Math.min(VIDEO_MAX_SEC, d) : VIDEO_MAX_SEC;
  }
  L.el.style.setProperty("--dur", dur + 2 + "s");
  L.el.classList.add("show");
  document.body.classList.add("on");
  $("name").textContent = [item.category, item.name].filter(Boolean).join("  ·  ");
  const old = cur;
  cur = L;
  setTimeout(() => destroy(old), 1800);
  slideStart = performance.now();
  slideDur = dur;
  timer = setTimeout(() => next(), dur * 1000);
}

// Tomt bibliotek: vis den innebygde Jarvis-scenen.
function fallback() {
  stage.innerHTML = "";
  const el = document.createElement("div");
  el.className = "layer show";
  const c = document.createElement("canvas");
  el.appendChild(c);
  stage.appendChild(el);
  const s = window.BuiltinScenes?.create("jarvis-red", c);
  s?.drawOnce();
  s?.start(1);
  $("name").textContent = "No images in the library";
  slideDur = 1e9;
  document.body.classList.add("on");
}

(async () => {
  await (window.Accent?.ready || Promise.resolve());
  const pl = await invoke("screensaver_playlist").catch(() => ({ items: [], monitor: 0 }));
  list = shuffle(pl.items || []);
  // Skjermene starter på hvert sitt sted i lista.
  pos = list.length ? (pl.monitor * Math.ceil(list.length / 3)) % list.length : 0;
  if (pl.monitor === 0) { music(); setInterval(music, 5000); }
  if (list.length) next(); else fallback();
})();
