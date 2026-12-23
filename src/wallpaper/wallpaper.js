// Bakgrunnsvinduet (ett per skjerm). Viser video, GIF eller bilde.
//
// Strøm/GPU-sparing: når bakgrunnen er pauset (spill i fullskjerm, batteri, osv.)
// eller animasjon er slått av, tegnes ett stillbilde på en <canvas> og videoen
// lastes helt ut. Da bruker den nesten ingen GPU eller minne.

const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;

const stage = document.getElementById("stage");
const frameCanvas = document.getElementById("frame");
const boxfx = document.getElementById("boxfx");
let frameScene = null;
const msg = document.getElementById("msg");
const isFirstMonitor = getCurrentWindow().label === "wallpaper-0";

let view = null;
let cur = null; // laget som vises nå

function showMsg(text) {
  msg.textContent = text || "";
  msg.classList.toggle("hidden", !text);
}

// Største bredde vi trenger å holde et bilde i: skjermen (med skalering), maks 4K.
// Et 8K-bilde dekodet i full størrelse tar 130 MB; i skjermstørrelse en brøkdel.
function maxPixels() {
  const dpr = window.devicePixelRatio || 1;
  return {
    w: Math.min(3840, Math.round((screen.width || 1920) * dpr)),
    h: Math.min(2160, Math.round((screen.height || 1080) * dpr)),
  };
}
function capSize(w, h) {
  const m = maxPixels();
  const k = Math.min(1, Math.max(m.w / w, m.h / h)); // dekk skjermen (cover), aldri større
  return [Math.max(1, Math.round(w * k)), Math.max(1, Math.round(h * k))];
}

function fitValue(fit) {
  return { cover: "cover", contain: "contain", fill: "fill", center: "none" }[fit] || "cover";
}

function wantsAnimation() {
  return view && view.animate && !view.paused;
}

// ---------- Ett "lag" = én bakgrunn ----------

function makeLayer(item) {
  const el = document.createElement("div");
  el.className = "layer";
  stage.appendChild(el);
  let readyResolve;
  const ready = new Promise((r) => (readyResolve = r));
  // Ikke vent evig på en fil som ikke vil laste.
  setTimeout(() => readyResolve(), 5000);
  return {
    item,
    url: item.kind === "builtin" ? "" : convertFileSrc(item.path),
    el,
    video: null,
    img: null,
    canvas: null,
    time: 0,
    ready,
    markReady: () => readyResolve(),
    dead: false,
    scene: null,
  };
}

function destroyLayer(L) {
  L.dead = true;
  if (L.scene) L.scene.destroy();
  releaseVideo(L);
  L.el.remove();
}

function releaseVideo(L) {
  if (!L.video) return;
  const v = L.video;
  L.video = null;
  v.pause();
  v.removeAttribute("src");
  v.load(); // frigjør dekoderen
  v.remove();
}

function drawToCanvas(L, source, w, h) {
  if (!w || !h) return false;
  [w, h] = capSize(w, h);
  const c = L.canvas || document.createElement("canvas");
  c.width = w;
  c.height = h;
  try {
    c.getContext("2d").drawImage(source, 0, 0, w, h);
  } catch {
    return false;
  }
  if (!L.canvas) {
    L.canvas = c;
    L.el.appendChild(c);
  }
  return true;
}

function removeCanvas(L) {
  if (L.canvas) {
    L.canvas.remove();
    L.canvas = null;
  }
}

function videoError(L) {
  L.markReady();
  if (L === cur || !cur) {
    showMsg(
      `Can't play “${L.item.name}”. Use MP4 (H.264) or WebM. ` +
        `Other formats (e.g. MKV or HEVC) aren't supported.`
    );
  }
}

function applyMediaProps(L) {
  const v = L.video;
  if (!v || !view) return;
  v.playbackRate = view.speed || 1;
  // Bare hovedskjermen spiller lyd, ellers blir det ekko med flere skjermer.
  v.muted = view.muted || !isFirstMonitor;
  v.volume = Math.min(1, Math.max(0, (view.volume ?? 30) / 100));
}

// ---------- Video ----------

function startVideo(L) {
  if (L.video || L.dead) return;
  const v = document.createElement("video");
  v.crossOrigin = "anonymous";
  v.muted = true;
  v.loop = true;
  v.playsInline = true;
  v.preload = "auto";
  v.src = L.url;
  L.video = v;
  applyMediaProps(L);
  v.addEventListener("loadedmetadata", () => {
    if (L.time && L.time < v.duration) v.currentTime = L.time;
  });
  v.addEventListener("playing", () => {
    // Bytt fra stillbildet til videoen først når den faktisk spiller (ingen svart blink).
    v.style.visibility = "visible";
    removeCanvas(L);
    L.markReady();
  });
  v.addEventListener("error", () => videoError(L));
  // Skjul til første bilde er klart hvis vi har et stillbilde å vise imens.
  if (L.canvas) v.style.visibility = "hidden";
  L.el.appendChild(v);
  v.play().catch(() => {});
}

function freezeVideo(L) {
  if (L.video && L.video.readyState >= 2) {
    // Lagre posisjonen og ta et stillbilde av det som vises akkurat nå.
    L.time = L.video.currentTime;
    drawToCanvas(L, L.video, L.video.videoWidth, L.video.videoHeight);
    releaseVideo(L);
    L.markReady();
    return;
  }
  releaseVideo(L);
  if (L.canvas) return;
  // Ingen stillbilde ennå (animasjon av fra start): hent første bilde.
  const v = document.createElement("video");
  v.crossOrigin = "anonymous";
  v.muted = true;
  v.preload = "auto";
  v.src = L.url;
  v.addEventListener("loadeddata", () => {
    v.currentTime = L.time || 0.05;
  });
  v.addEventListener("seeked", () => {
    if (!L.dead) drawToCanvas(L, v, v.videoWidth, v.videoHeight);
    v.removeAttribute("src");
    v.load();
    L.markReady();
  });
  v.addEventListener("error", () => videoError(L));
}

// ---------- GIF og bilder ----------

function showImg(L) {
  if (L.img) return;
  removeCanvas(L);
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.decoding = "async";
  img.addEventListener("load", () => {
    // Stillbilder større enn skjermen: hold bare en kopi i skjermstørrelse.
    if (L.item.kind === "image" && !L.dead) {
      const [w, h] = capSize(img.naturalWidth, img.naturalHeight);
      if (w < img.naturalWidth && drawToCanvas(L, img, img.naturalWidth, img.naturalHeight)) {
        L.canvas.naturalWidth = w; // så «Følg bakgrunnen» og låseskjermen kan bruke den
        L.canvas.naturalHeight = h;
        L.canvas.complete = true;
        img.remove();
        img.src = "";
        L.img = L.canvas;
      }
    }
    L.markReady();
  });
  img.addEventListener("error", () => {
    L.markReady();
    showMsg(`Can't show “${L.item.name}”.`);
  });
  img.src = L.url;
  L.img = img;
  L.el.appendChild(img);
}

function freezeGif(L) {
  if (L.canvas) {
    if (L.img) { L.img.remove(); L.img = null; }
    return;
  }
  const finish = (img) => {
    if (!L.dead) drawToCanvas(L, img, img.naturalWidth, img.naturalHeight);
    if (L.img) { L.img.remove(); L.img = null; }
    L.markReady();
  };
  if (L.img && L.img.complete && L.img.naturalWidth) {
    finish(L.img);
  } else {
    const img = new Image();
    img.addEventListener("load", () => finish(img));
    img.addEventListener("error", () => L.markReady());
    img.src = L.url;
  }
}

// ---------- Innebygde bakgrunner (tegnes med canvas, se builtin/) ----------

function showBuiltin(L, anim) {
  if (!L.scene) {
    const c = document.createElement("canvas");
    L.el.appendChild(c);
    L.scene = window.BuiltinScenes?.create(L.item.path.replace(/^builtin:/, ""), c);
    if (!L.scene) {
      showMsg(`Couldn't find the built-in wallpaper “${L.item.name}”.`);
      L.markReady();
      return;
    }
    L.scene.drawOnce();
    L.markReady();
  }
  if (anim) L.scene.start(view.speed || 1);
  else L.scene.stop();
}

// ---------- Levende bilder fra bakgrunnsstudioet (se live.js) ----------

function showLive(L, anim) {
  if (!L.scene) {
    const c = document.createElement("canvas");
    c.className = "live";
    L.el.appendChild(c);
    L.scene = { start() {}, stop() {}, drawOnce() {}, destroy() {} }; // til den er lastet
    fetch(convertFileSrc(L.item.path + ".live.json"))
      .then((r) => r.json())
      .catch(() => ({}))
      .then((sc) => {
        if (L.dead) return;
        L.accentHint = sc && sc.accent;
        const s = window.LiveScene.create(c, { url: L.url, scene: sc, fit: view?.fit || "cover" });
        L.scene = s;
        return s.ready.then(() => {
          L.img = s.img; // brukes av «Følg bakgrunnen»
          L.markReady();
          applyPlayState(L);
        });
      })
      .catch((e) => {
        console.error(e);
        showMsg(`Can't show “${L.item.name}”.`);
        L.markReady();
      });
    return;
  }
  L.scene.setFit?.(view?.fit || "cover");
  if (anim) L.scene.start(view.speed || 1);
  else L.scene.stop();
}

// ---------- Artex-ramme rundt din egen bakgrunn ----------
// Velger du en video/et bilde og har "Artex-ramme" på, vises den i en boks i
// midten (tilpasset automatisk), med rød HUD og glød rundt.

function applyFrame() {
  const f = view && view.item && view.item.kind !== "builtin" && view.frame ? (view.frame_size || 0) / 100 : 0;
  if (f <= 0) {
    if (frameScene) { frameScene.destroy(); frameScene = null; }
    frameCanvas.classList.add("hidden");
    boxfx.classList.add("hidden");
    stage.style.inset = "0";
    return;
  }
  const inset = `${(f * 100).toFixed(2)}%`;
  stage.style.inset = inset;
  boxfx.style.inset = inset;
  frameCanvas.classList.remove("hidden");
  boxfx.classList.remove("hidden");
  if (!frameScene) {
    frameScene = window.BuiltinScenes?.create("jarvis-red", frameCanvas, { frame: f });
    frameScene?.drawOnce();
  }
  if (!frameScene) return;
  frameScene.setFrame(f);
  if (wantsAnimation()) frameScene.start(view.speed || 1);
  else frameScene.stop();
}

// ---------- Styring ----------

function applyPlayState(L) {
  if (!L) return;
  const anim = wantsAnimation();
  if (L.item.kind === "builtin") {
    showBuiltin(L, anim);
    return;
  }
  if (L.item.kind === "live") {
    showLive(L, anim);
    return;
  }
  if (L.item.kind === "video") {
    if (anim) startVideo(L);
    else freezeVideo(L);
  } else if (L.item.kind === "gif") {
    if (anim) showImg(L);
    else freezeGif(L);
  } else {
    showImg(L);
  }
  applyMediaProps(L);
}

async function swap(item) {
  showMsg("");
  const old = cur;
  const L = makeLayer(item);
  cur = L;
  applyPlayState(L);
  await L.ready;
  if (L.dead) return;
  const fade = view.transition && old;
  // «Følg bakgrunnen»: finn fargen i det nye bildet NÅ, rett før det tones inn,
  // så Artex-fargen skifter samtidig med bakgrunnen (ikke opptil 4 s etter).
  reportColor(L);
  scheduleLock();
  L.el.classList.toggle("instant", !fade);
  L.el.classList.add("show");
  if (old) {
    setTimeout(() => destroyLayer(old), fade ? 900 : 0);
  }
}

let busy = false;
let again = false;
async function refresh() {
  if (busy) {
    again = true;
    return;
  }
  busy = true;
  try {
    view = await invoke("wallpaper_view");
    document.documentElement.style.setProperty("--fit", fitValue(view.fit));
    applyFrame();
    if (!view.item) {
      if (cur) destroyLayer(cur);
      cur = null;
      showMsg("No wallpapers found. Open Wallpapers from the icon by the clock and put files in the library folder.");
    } else if (!cur || cur.item.path !== view.item.path) {
      await swap(view.item);
    } else {
      applyPlayState(cur);
    }
  } catch (e) {
    console.error(e);
  } finally {
    busy = false;
    if (again) {
      again = false;
      refresh();
    }
  }
}

listen("wallpaper-changed", refresh);
// Vakt: skulle en "wallpaper-changed" gå tapt (f.eks. når fokusmodus slutter etter
// et spill), sjekk hvert 5. sekund at det som vises stemmer med det appen vil.
setInterval(async () => {
  if (busy) return;
  try {
    const v = await invoke("wallpaper_view");
    const want = v.item ? v.item.path : null;
    const have = cur ? cur.item.path : null;
    const anim = !!(v.animate && !v.paused);
    if (want !== have || anim !== !!wantsAnimation() || !!v.focus !== !!view?.focus) refresh();
  } catch {}
}, 5000);
// Lyden fra PC-en (stolper + bølge) til Artex-scenen.
listen("audio-viz", (e) => {
  window.AudioViz = e.payload;
  window.AudioViz.at = performance.now();
});
// Vent på Artex-fargen før første bilde; tegn alt på nytt når fargen byttes.
(window.Accent?.ready || Promise.resolve()).then(refresh);
// Ny Artex-farge: scenene farger seg selv om; tegn stoppede scener på nytt etterpå.
window.addEventListener("accent-done", () => {
  try { cur?.scene?.drawOnce(); } catch {}
  try { frameScene?.drawOnce(); } catch {}
});

// ---------- «Følg bakgrunnen»: finn hovedfargen i bakgrunnen ----------
// Bare skjerm 1 gjør dette. Tegner bakgrunnen i liten størrelse og finner den
// fargetonen som dekker mest (grå/svart/hvit telles ikke). Er bakgrunnen svart-hvit, gir den sølv.
const GREY_ACCENT = "#d8dde6"; // samme som «Silver» i fargevalget
const sampleCanvas = document.createElement("canvas");
sampleCanvas.width = 64;
sampleCanvas.height = 36;
function dominantColor(L = cur) {
  if (!L || L.item.kind === "builtin") return null;
  // Et levende bilde kan ha valgt Artex-farge selv («accent» i .live.json).
  if (/^#[0-9a-fA-F]{6}$/.test(L.accentHint || "")) return L.accentHint.toLowerCase();
  const src = L.video && L.video.readyState >= 2 ? L.video : L.img && L.img.complete && L.img.naturalWidth ? L.img : L.canvas;
  if (!src) return null;
  const g = sampleCanvas.getContext("2d", { willReadFrequently: true });
  let d;
  try {
    g.drawImage(src, 0, 0, 64, 36);
    d = g.getImageData(0, 0, 64, 36).data;
  } catch {
    return null;
  }
  const B = 36, w = new Float32Array(B), sx = new Float32Array(B), sy = new Float32Array(B);
  let total = 0, light = 0;
  for (let i = 0; i < d.length; i += 4) {
    const r = d[i] / 255, gg = d[i + 1] / 255, b = d[i + 2] / 255;
    const max = Math.max(r, gg, b), min = Math.min(r, gg, b), c = max - min;
    light += max;
    if (max < 0.18 || c < 0.12) continue;
    const sat = c / max;
    let h = max === r ? ((gg - b) / c) % 6 : max === gg ? (b - r) / c + 2 : (r - gg) / c + 4;
    h = (h * 60 + 360) % 360;
    const wt = sat * sat * max;
    const k = Math.floor(h / 10) % B;
    w[k] += wt;
    sx[k] += Math.cos((h * Math.PI) / 180) * wt;
    sy[k] += Math.sin((h * Math.PI) / 180) * wt;
    total += wt;
  }
  // Nesten bare grått: sølv. Et (nesten) helt svart bilde, f.eks. starten av en video, sier ingenting.
  if (total < 1.5) return light / (64 * 36) < 0.04 ? null : GREY_ACCENT;
  let best = 0, bestW = -1;
  for (let k = 0; k < B; k++) {
    const s3 = w[(k + B - 1) % B] + w[k] + w[(k + 1) % B];
    if (s3 > bestW) { bestW = s3; best = k; }
  }
  let x = 0, y = 0;
  for (const k of [(best + B - 1) % B, best, (best + 1) % B]) { x += sx[k]; y += sy[k]; }
  const hue = ((Math.atan2(y, x) * 180) / Math.PI + 360) % 360;
  // Full metning, samme lyshet som standard-rødt.
  const f = (n) => {
    const k = (n + hue / 30) % 12, a = 1 * Math.min(0.6, 0.4);
    return Math.round(255 * (0.6 - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return "#" + [f(0), f(8), f(4)].map((v) => v.toString(16).padStart(2, "0")).join("");
}
let lastSent = "";
let greyRuns = 0;
function reportColor(L = cur) {
  if (!isFirstMonitor || !window.Accent?.auto || view?.focus) return;
  const hex = dominantColor(L);
  // En video kan ha en kort grå scene: bytt til sølv først etter tre grå målinger på rad (ca. 8 s).
  greyRuns = hex === GREY_ACCENT ? greyRuns + 1 : 0;
  if (hex === GREY_ACCENT && L?.video && !L.accentHint && wantsAnimation() && greyRuns < 3) return;
  if (hex && hex !== lastSent) {
    lastSent = hex;
    invoke("accent_auto_report", { color: hex }).catch(() => {});
  }
}
// «Følg bakgrunnen» ble slått på: finn fargen med en gang, også for et stillbilde som alt vises.
listen("accent-auto", (e) => {
  if (!e.payload || !window.Accent) return;
  window.Accent.auto = true;
  lastSent = "";
  greyRuns = 3;
  reportColor();
});
// Videoer endrer farge underveis: sjekk jevnlig også.
if (isFirstMonitor) {
  setInterval(() => {
    // Bare video endrer seg underveis; bilder sjekkes allerede når de byttes.
    if (!document.hidden && cur?.video && wantsAnimation()) reportColor();
  }, 4000);
}

// ---------- Låseskjermen i Artex-stil ----------
// Skjerm 1 tegner det som vises nå (bilde, video eller Artex-scenen) med en
// Artex-ramme i din farge, og appen setter det som låseskjermbilde. Windows viser
// det samme bildet (uskarpt) bak PIN-feltet når du logger inn.
let lockT = 0;
let lastLock = ""; // samme bilde + farge som sist: ikke lag nytt låseskjermbilde
function scheduleLock(ms = 5000, force = false) {
  if (!isFirstMonitor) return;
  clearTimeout(lockT);
  lockT = setTimeout(() => makeLock(force), ms);
}
async function makeLock(force = false) {
  try {
    // Fokusmodus (spill): låseskjermen beholder det vanlige bildet.
    if (view?.focus) return;
    if (!(await invoke("lockscreen_enabled"))) return;
    const L = cur;
    if (!L) return;
    const key = L.item.path + "|" + (window.Accent?.hex || "");
    if (!force && key === lastLock) return;
    const dpr = window.devicePixelRatio || 1;
    const W = Math.round(window.innerWidth * dpr), H = Math.round(window.innerHeight * dpr);
    const c = document.createElement("canvas");
    c.width = W;
    c.height = H;
    const g = c.getContext("2d");
    g.fillStyle = "#050203";
    g.fillRect(0, 0, W, H);
    const builtin = L.item.kind === "builtin";
    const src = builtin
      ? L.el.querySelector("canvas")
      : L.video && L.video.readyState >= 2 ? L.video : L.img && L.img.complete && L.img.naturalWidth ? L.img : L.canvas;
    if (!src) return;
    const sw = src.videoWidth || src.naturalWidth || src.width, sh = src.videoHeight || src.naturalHeight || src.height;
    if (!sw || !sh) return;
    const k = Math.max(W / sw, H / sh);
    g.drawImage(src, (W - sw * k) / 2, (H - sh * k) / 2, sw * k, sh * k);
    if (!builtin) {
      const hex = window.Accent?.hex || "#ff3347";
      const rgb = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(",");
      const u = Math.min(W, H) / 1000;
      // Mørkere kanter, litt Artex-glød nederst.
      const v = g.createRadialGradient(W / 2, H / 2, Math.min(W, H) * 0.35, W / 2, H / 2, Math.hypot(W, H) / 2);
      v.addColorStop(0, "rgba(0,0,0,0)");
      v.addColorStop(1, "rgba(0,0,0,0.6)");
      g.fillStyle = v;
      g.fillRect(0, 0, W, H);
      const b = g.createLinearGradient(0, H * 0.7, 0, H);
      b.addColorStop(0, `rgba(${rgb},0)`);
      b.addColorStop(1, `rgba(${rgb},0.22)`);
      g.fillStyle = b;
      g.fillRect(0, H * 0.7, W, H * 0.3);
      // HUD-hjørner og tynne linjer.
      g.strokeStyle = `rgba(${rgb},0.85)`;
      g.shadowColor = `rgba(${rgb},0.9)`;
      g.shadowBlur = 12 * u;
      g.lineWidth = Math.max(2, 3 * u);
      const m = 34 * u, a = 90 * u;
      for (const [x, y, dx, dy] of [[m, m, 1, 1], [W - m, m, -1, 1], [m, H - m, 1, -1], [W - m, H - m, -1, -1]]) {
        g.beginPath();
        g.moveTo(x, y + dy * a);
        g.lineTo(x, y);
        g.lineTo(x + dx * a, y);
        g.stroke();
      }
      g.lineWidth = Math.max(1, 1.2 * u);
      g.strokeStyle = `rgba(${rgb},0.45)`;
      g.beginPath();
      g.moveTo(m + a + 20 * u, m);
      g.lineTo(W - m - a - 20 * u, m);
      g.moveTo(m + a + 20 * u, H - m);
      g.lineTo(W - m - a - 20 * u, H - m);
      g.stroke();
      // Reaktor-ringer nede til høyre.
      const cx = W - m - 110 * u, cy = H - m - 110 * u;
      for (const [r, s, e, w] of [[70, 0.2, 1.7, 2.2], [56, 2.0, 3.6, 1.4], [84, 3.9, 5.6, 1.2]]) {
        g.lineWidth = w * u;
        g.strokeStyle = `rgba(${rgb},0.7)`;
        g.beginPath();
        g.arc(cx, cy, r * u, s * Math.PI / 2, e * Math.PI / 2);
        g.stroke();
      }
      g.shadowBlur = 0;
      g.fillStyle = `rgba(${rgb},0.9)`;
      g.font = `${Math.round(16 * u)}px Bahnschrift, Segoe UI, sans-serif`;
      g.fillText("J.A.R.V.I.S.", m + 8 * u, H - m - 14 * u);
    }
    await invoke("lockscreen_set", { image: c.toDataURL("image/jpeg", 0.92) });
    lastLock = key;
  } catch (e) {
    console.warn("Låseskjerm", e);
  }
}
if (isFirstMonitor) {
  window.addEventListener("accent-done", () => scheduleLock());
  listen("lockscreen-enabled", (e) => e.payload && scheduleLock(500, true));
}
