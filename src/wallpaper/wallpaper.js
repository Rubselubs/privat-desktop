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
      `Kan ikke spille av «${L.item.name}». Bruk MP4 (H.264) eller WebM. ` +
        `Andre formater (f.eks. MKV eller HEVC) støttes ikke.`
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
  img.decoding = "async";
  img.addEventListener("load", () => L.markReady());
  img.addEventListener("error", () => {
    L.markReady();
    showMsg(`Kan ikke vise «${L.item.name}».`);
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
      showMsg(`Fant ikke den innebygde bakgrunnen «${L.item.name}».`);
      L.markReady();
      return;
    }
    L.scene.drawOnce();
    L.markReady();
  }
  if (anim) L.scene.start(view.speed || 1);
  else L.scene.stop();
}

// ---------- Jarvis-ramme rundt din egen bakgrunn ----------
// Velger du en video/et bilde og har "Jarvis-ramme" på, vises den i en boks i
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
      showMsg("Ingen bakgrunner funnet. Åpne Bakgrunner fra ikonet ved klokka og legg filer i bibliotek-mappa.");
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
// Lyden fra PC-en (stolper + bølge) til Jarvis-scenen.
listen("audio-viz", (e) => {
  window.AudioViz = e.payload;
  window.AudioViz.at = performance.now();
});
// Vent på Jarvis-fargen før første bilde; tegn alt på nytt når fargen byttes.
(window.Accent?.ready || Promise.resolve()).then(refresh);
window.addEventListener("accent", () => location.reload());
