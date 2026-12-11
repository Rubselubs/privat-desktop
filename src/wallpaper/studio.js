// Fanen «✦ Lag ny»: lag en bakgrunn med Gemini, steg for steg.
//   1 Bilde   – beskriv, se resultatet, be om endringer så mange ganger du vil
//   2 4K      – skaler opp lokalt på skjermkortet (Real-ESRGAN)
//   3 Animer  – mal hvilke deler som skal bevege seg, og hvordan (live.js spiller av)
//   4 Lagre   – inn i biblioteket, eventuelt som bakgrunn med en gang
// Ingenting lagres i biblioteket før du trykker Lagre.

(function () {
  const { invoke, convertFileSrc } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const $ = (id) => document.getElementById(id);
  const FX = window.LiveScene.EFFECTS; // water, fall, drift, sway, glow, energy
  const FX_COLOR = { water: "#38bdf8", fall: "#a78bfa", drift: "#e5e7eb", sway: "#4ade80", glow: "#fbbf24", energy: "#60a5fa" };
  const MASK_W = 1024;

  const st = {
    versions: [], // { path, width, height, interaction, label }
    cur: -1,
    step: 1,
    reached: 1,
    busy: false,
    aspect: "16:9",
    firstPrompt: "",
    fx: "water",
    masks: {}, // effekt → { canvas, used }
    live: null,
    liveFor: "",
  };

  const cur = () => st.versions[st.cur] || null;

  function esc(s) {
    return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  }

  // ---------- Opptatt / beskjeder ----------

  function busy(on, text = "") {
    st.busy = on;
    $("stBusy").classList.toggle("hidden", !on);
    $("stBusyText").textContent = text;
    for (const b of document.querySelectorAll(".studio .btn")) b.disabled = on || b.dataset.off === "1";
    if (!on) updateButtons();
  }
  listen("studio-progress", (e) => {
    if (st.busy && e.payload) $("stBusyText").textContent = e.payload;
  });

  function note(text, err = false) {
    const n = $("stNote");
    n.textContent = text || "";
    n.classList.toggle("hidden", !text);
    n.classList.toggle("err", !!err);
  }

  // ---------- Steg ----------

  function goStep(n) {
    if (n > st.reached || (n > 1 && !cur())) return;
    st.step = n;
    for (const el of document.querySelectorAll(".st-step")) el.classList.toggle("hidden", Number(el.dataset.step) !== n);
    for (const b of $("stSteps").querySelectorAll("button")) {
      const s = Number(b.dataset.step);
      b.classList.toggle("on", s === n);
      b.classList.toggle("done", s < n || s <= st.reached);
    }
    // Steg 3 og 4 viser animasjonen; malelaget bare i steg 3.
    if (n >= 3) enterAnimate();
    else leaveAnimate();
    if (n === 4) prepareSave();
    layout();
  }
  function reach(n) {
    st.reached = Math.max(st.reached, n);
    goStep(n);
  }
  $("stSteps").addEventListener("click", (e) => {
    const b = e.target.closest("button");
    if (b && !st.busy) goStep(Number(b.dataset.step));
  });
  for (const b of document.querySelectorAll(".studio [data-goto]")) b.addEventListener("click", () => goStep(Number(b.dataset.goto)));

  function updateButtons() {
    const has = !!cur();
    $("stGo").textContent = has ? "✦ Edit image" : "✦ Create image";
    $("stPrompt").placeholder = has
      ? "What do you want to change? E.g. “make the sky more purple”, “remove the person”, “more fog over the water”"
      : "E.g. “Japanese mountain village at night, lanterns, snow, waterfall in the background, cinematic lighting”";
    $("stTo2").disabled = st.busy || !has;
    $("stTo2").dataset.off = has ? "" : "1";
    const v = cur();
    $("stRes").textContent = v ? `${v.width} × ${v.height}${v.width >= 3840 ? " (4K ✓)" : ""}` : "–";
    $("stUp").textContent = v && v.width >= 3840 ? "✓ Already 4K" : "⇱ Upscale to 4K";
  }

  // ---------- Versjoner ----------

  function addVersion(v, label) {
    // Ny versjon etter en eldre: behold historikken, legg den nye sist.
    st.versions.push({ ...v, label });
    st.cur = st.versions.length - 1;
    showCurrent();
  }

  function showCurrent() {
    const v = cur();
    const img = $("stImg");
    $("stEmpty").classList.toggle("hidden", !!v);
    img.classList.toggle("hidden", !v);
    if (v) {
      img.onload = layout;
      img.src = convertFileSrc(v.path);
    } else img.removeAttribute("src");
    renderVersions();
    updateButtons();
    if (st.step >= 3) enterAnimate();
  }

  function renderVersions() {
    const box = $("stVersions");
    box.classList.toggle("hidden", st.versions.length < 2);
    box.innerHTML = st.versions
      .map(
        (v, i) => `<button class="${i === st.cur ? "on" : ""}" data-i="${i}" title="${esc(v.label)}">
          <img src="${convertFileSrc(v.path)}" alt="" /><span>${esc(v.label)}</span></button>`
      )
      .join("");
    for (const b of box.querySelectorAll("button")) {
      b.addEventListener("click", () => {
        if (st.busy) return;
        st.cur = Number(b.dataset.i);
        showCurrent();
      });
    }
    box.querySelector(".on")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  // ---------- Steg 1: Gemini ----------

  async function generate() {
    const prompt = $("stPrompt").value.trim();
    if (!prompt || st.busy) return;
    const base = cur();
    note("");
    busy(true, base ? "Gemini is editing the image …" : "Gemini is creating the image …");
    try {
      const res = await invoke("studio_generate", {
        prompt,
        base: base ? base.path : null,
        interaction: base ? base.interaction || null : null,
        aspect: st.aspect,
      });
      if (!st.firstPrompt) st.firstPrompt = prompt;
      addVersion(res, base ? prompt : "First image");
      $("stPrompt").value = "";
      if (res.note) note("Gemini: " + res.note);
    } catch (e) {
      note(String(e), true);
    } finally {
      busy(false);
      $("stPrompt").focus();
    }
  }
  $("stGo").addEventListener("click", generate);
  $("stPrompt").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      generate();
    }
  });

  async function openImage(path) {
    if (st.busy) return;
    try {
      const res = await invoke("studio_open", { path: path ?? null });
      if (!res) return;
      reset(false);
      addVersion(res, "Your image");
    } catch (e) {
      note(String(e), true);
    }
  }
  $("stOpenFile").addEventListener("click", () => openImage(null));

  function reset(clearPrompt = true) {
    st.versions = [];
    st.cur = -1;
    st.reached = 1;
    st.firstPrompt = "";
    for (const e of FX) clearMask(e);
    $("stParticles").value = "none";
    $("stCam").checked = false;
    $("stStr").value = 1;
    $("stName").value = "";
    if (clearPrompt) $("stPrompt").value = "";
    note("");
    showCurrent();
    goStep(1);
  }
  $("stNew").addEventListener("click", () => !st.busy && reset());
  $("stTo2").addEventListener("click", () => reach(2));

  // ---------- Steg 2: 4K ----------

  $("stUp").addEventListener("click", async () => {
    const v = cur();
    if (!v || st.busy || v.width >= 3840) return;
    busy(true, "Upscaling to 4K …");
    try {
      const res = await invoke("studio_upscale", { path: v.path });
      addVersion(res, "4K");
      if (res.note) alertNote(res.note);
    } catch (e) {
      alertNote(String(e));
    } finally {
      busy(false);
    }
  });
  function alertNote(text) {
    const p = document.querySelector('.st-step[data-step="2"] .hint');
    p.textContent = text;
    p.classList.add("st-warn");
  }
  $("stTo3").addEventListener("click", () => reach(3));

  // ---------- Steg 3: mal hva som beveger seg ----------

  function maskFor(effect) {
    if (!st.masks[effect]) {
      const c = document.createElement("canvas");
      st.masks[effect] = { canvas: c, used: false };
      sizeMask(c);
    }
    return st.masks[effect];
  }
  function sizeMask(c) {
    const v = cur();
    const ratio = v && v.width ? v.height / v.width : 9 / 16;
    const h = Math.round(MASK_W * ratio);
    if (c.width === MASK_W && c.height === h) return;
    // Behold det som er malt (strekkes om bildet fikk annen form).
    const old = c.width > 1 ? c : null;
    let copy = null;
    if (old) {
      copy = document.createElement("canvas");
      copy.width = old.width;
      copy.height = old.height;
      copy.getContext("2d").drawImage(old, 0, 0);
    }
    c.width = MASK_W;
    c.height = h;
    const g = c.getContext("2d");
    g.clearRect(0, 0, c.width, c.height);
    if (copy) g.drawImage(copy, 0, 0, c.width, c.height);
  }
  function clearMask(effect) {
    const m = st.masks[effect];
    if (!m) return;
    m.canvas.getContext("2d").clearRect(0, 0, m.canvas.width, m.canvas.height);
    m.used = false;
    st.live?.setMask(effect, m.used ? m.canvas : null);
  }

  function sceneOptions() {
    return {
      strength: Number($("stStr").value),
      camera: $("stCam").checked,
      particles: $("stParticles").value,
    };
  }

  function enterAnimate() {
    const v = cur();
    if (!v) return;
    for (const e of FX) sizeMask(maskFor(e).canvas);
    const live = $("stLive");
    const paint = $("stPaint");
    live.classList.remove("hidden");
    paint.classList.toggle("hidden", st.step !== 3);
    if (st.step !== 3) cursorEl.classList.add("hidden");
    $("stImg").classList.add("hidden");
    layout();
    if (!st.live || st.liveFor !== v.path) {
      st.live?.destroy();
      st.liveFor = v.path;
      st.live = window.LiveScene.create(live, { url: convertFileSrc(v.path), scene: sceneOptions(), fit: "fill", maxW: 1920 });
      st.live.ready
        .then(() => {
          for (const e of FX) if (st.masks[e]?.used) st.live.setMask(e, st.masks[e].canvas);
          st.live.start(1);
        })
        .catch((e) => note("The preview doesn't work: " + e, true));
    } else {
      st.live.start(1);
    }
    const p = live.nextElementSibling;
    if (p?.classList.contains("live-particles")) p.style.display = "";
    layout();
    drawOverlay();
  }
  function leaveAnimate() {
    st.live?.stop();
    $("stLive").classList.add("hidden");
    $("stPaint").classList.add("hidden");
    if (cur()) $("stImg").classList.remove("hidden");
    // Partikkel-laget ligger rett etter stLive.
    const p = $("stLive").nextElementSibling;
    if (p?.classList.contains("live-particles")) p.style.display = st.step === 3 ? "" : "none";
  }

  for (const b of $("stFx").querySelectorAll("button")) {
    b.addEventListener("click", () => {
      st.fx = b.dataset.fx;
      for (const x of $("stFx").querySelectorAll("button")) x.classList.toggle("on", x === b);
    });
  }
  $("stFx").querySelector('[data-fx="water"]').classList.add("on");
  $("stClearFx").addEventListener("click", () => {
    if (st.fx === "erase") for (const e of FX) clearMask(e);
    else clearMask(st.fx);
    drawOverlay();
  });
  for (const id of ["stStr", "stCam", "stParticles"]) {
    $(id).addEventListener(id === "stStr" ? "input" : "change", () => st.live?.setOptions(sceneOptions()));
  }
  $("stShowPaint").addEventListener("change", drawOverlay);

  // Viser det du har malt som fargede felt oppå bildet.
  const tint = document.createElement("canvas");
  function drawOverlay() {
    const c = $("stPaint");
    const g = c.getContext("2d");
    g.clearRect(0, 0, c.width, c.height);
    if (!$("stShowPaint").checked) return;
    tint.width = c.width;
    tint.height = c.height;
    const tg = tint.getContext("2d");
    for (const e of FX) {
      const m = st.masks[e];
      if (!m || !m.used) continue;
      tg.globalCompositeOperation = "source-over";
      tg.clearRect(0, 0, tint.width, tint.height);
      tg.drawImage(m.canvas, 0, 0, tint.width, tint.height);
      tg.globalCompositeOperation = "source-in";
      tg.fillStyle = FX_COLOR[e];
      tg.fillRect(0, 0, tint.width, tint.height);
      g.globalAlpha = 0.55;
      g.drawImage(tint, 0, 0);
    }
    g.globalAlpha = 1;
  }

  let painting = false;
  let lastPt = null;
  let pushPending = false;
  function brushAt(x, y) {
    // x, y: 0..1 i bildet
    const radius = (Number($("stBrush").value) / 100) * MASK_W;
    const targets = st.fx === "erase" ? FX.map((e) => maskFor(e)) : [maskFor(st.fx)];
    for (const m of targets) {
      const g = m.canvas.getContext("2d");
      g.globalCompositeOperation = st.fx === "erase" ? "destination-out" : "source-over";
      const px = x * m.canvas.width, py = y * m.canvas.height;
      const grad = g.createRadialGradient(px, py, 0, px, py, radius);
      if (st.fx === "erase") {
        grad.addColorStop(0, "rgba(0,0,0,0.9)");
        grad.addColorStop(1, "rgba(0,0,0,0)");
      } else {
        grad.addColorStop(0, "rgba(255,255,255,0.55)");
        grad.addColorStop(0.6, "rgba(255,255,255,0.3)");
        grad.addColorStop(1, "rgba(255,255,255,0)");
        m.used = true;
      }
      g.fillStyle = grad;
      g.beginPath();
      g.arc(px, py, radius, 0, Math.PI * 2);
      g.fill();
      g.globalCompositeOperation = "source-over";
    }
    if (!pushPending) {
      pushPending = true;
      requestAnimationFrame(() => {
        pushPending = false;
        for (const e of FX) if (st.masks[e]) st.live?.setMask(e, st.masks[e].used ? st.masks[e].canvas : null);
        drawOverlay();
      });
    }
  }
  function ptFromEvent(e) {
    const r = $("stPaint").getBoundingClientRect();
    return { x: (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height };
  }
  const paintEl = $("stPaint");
  paintEl.addEventListener("pointerdown", (e) => {
    if (st.busy) return;
    painting = true;
    paintEl.setPointerCapture(e.pointerId);
    lastPt = ptFromEvent(e);
    brushAt(lastPt.x, lastPt.y);
  });
  paintEl.addEventListener("pointermove", (e) => {
    moveCursor(e);
    if (!painting) return;
    const p = ptFromEvent(e);
    // Fyll inn mellom punktene så streken blir jevn.
    const r = Number($("stBrush").value) / 100;
    const d = Math.hypot(p.x - lastPt.x, p.y - lastPt.y);
    const steps = Math.max(1, Math.ceil(d / (r * 0.35)));
    for (let i = 1; i <= steps; i++) brushAt(lastPt.x + ((p.x - lastPt.x) * i) / steps, lastPt.y + ((p.y - lastPt.y) * i) / steps);
    lastPt = p;
  });
  const endPaint = () => (painting = false);
  paintEl.addEventListener("pointerup", endPaint);
  paintEl.addEventListener("pointercancel", endPaint);
  paintEl.addEventListener("pointerleave", () => cursorEl.classList.add("hidden"));

  // Rund pensel-markør.
  const cursorEl = document.createElement("div");
  cursorEl.id = "stCursor";
  cursorEl.className = "st-cursor hidden";
  $("stStage").appendChild(cursorEl);
  function moveCursor(e) {
    const r = paintEl.getBoundingClientRect();
    const s = $("stStage").getBoundingClientRect();
    const d = (Number($("stBrush").value) / 100) * r.width * 2;
    cursorEl.style.width = cursorEl.style.height = d + "px";
    cursorEl.style.left = e.clientX - s.left - d / 2 + "px";
    cursorEl.style.top = e.clientY - s.top - d / 2 + "px";
    cursorEl.style.borderColor = st.fx === "erase" ? "#f87171" : FX_COLOR[st.fx];
    cursorEl.classList.remove("hidden");
  }

  // Legger bilde, forhåndsvisning og malelag nøyaktig oppå hverandre.
  function layout() {
    const v = cur();
    const stage = $("stStage");
    if (!v || !stage.clientWidth) return;
    const W = stage.clientWidth, H = stage.clientHeight;
    const ia = v.width && v.height ? v.width / v.height : 16 / 9;
    let w = W, h = W / ia;
    if (h > H) { h = H; w = H * ia; }
    const left = (W - w) / 2, top = (H - h) / 2;
    for (const el of [$("stImg"), $("stLive"), $("stPaint")]) {
      Object.assign(el.style, { left: left + "px", top: top + "px", width: w + "px", height: h + "px" });
    }
    const part = $("stLive").nextElementSibling;
    if (part?.classList.contains("live-particles")) {
      Object.assign(part.style, { inset: "auto", left: left + "px", top: top + "px", width: w + "px", height: h + "px" });
    }
    const pc = $("stPaint");
    const pw = Math.round(w), ph = Math.round(h);
    if (pc.width !== pw || pc.height !== ph) {
      pc.width = pw;
      pc.height = ph;
      drawOverlay();
    }
  }
  new ResizeObserver(layout).observe($("stStage"));

  // ---------- Steg 4: lagre ----------

  function defaultName() {
    const words = (st.firstPrompt || "Gemini wallpaper").replace(/[«»"']/g, "").split(/\s+/).slice(0, 5).join(" ");
    return words.replace(/[,.;:!?]+$/, "");
  }

  async function prepareSave() {
    if (!$("stName").value) $("stName").value = defaultName();
    try {
      const cats = await invoke("studio_categories");
      $("stCats").innerHTML = cats.map((c) => `<option value="${esc(c)}"></option>`).join("");
    } catch {}
    const v = cur();
    const anim = FX.some((e) => st.masks[e]?.used) || $("stCam").checked || $("stParticles").value !== "none";
    $("stSaveInfo").textContent = v
      ? `${v.width} × ${v.height}${v.width < 3840 ? " (not 4K, go to step 2 to upscale)" : ""} · ${anim ? "with animation" : "still image without animation"}`
      : "";
  }

  $("stTo4").addEventListener("click", () => reach(4));

  $("stSave").addEventListener("click", async () => {
    const v = cur();
    if (!v || st.busy) return;
    const masks = {};
    for (const e of FX) if (st.masks[e]?.used) masks[e] = st.masks[e].canvas.toDataURL("image/png");
    const opts = sceneOptions();
    const anim = Object.keys(masks).length || opts.camera || opts.particles !== "none";
    busy(true, "Saving …");
    try {
      const path = await invoke("studio_save", {
        path: v.path,
        category: $("stCat").value.trim(),
        name: $("stName").value.trim() || defaultName(),
        scene: anim ? { v: 1, ...opts, masks } : null,
      });
      if ($("stUse").checked) await invoke("wallpaper_set", { path, monitor: null });
      $("stSaveInfo").textContent = `Saved: ${path}`;
    } catch (e) {
      $("stSaveInfo").textContent = "Couldn't save: " + e;
    } finally {
      busy(false);
    }
  });

  // ---------- Fra biblioteket (✦ på et bilde) ----------

  async function openFromLibrary(it) {
    showTab("studio");
    await openImage(it.path);
    if (it.kind !== "live") return;
    // Last inn animasjonen som allerede er malt, så du kan justere den.
    try {
      const sc = await (await fetch(convertFileSrc(it.path + ".live.json"))).json();
      $("stStr").value = sc.strength ?? 1;
      $("stCam").checked = !!sc.camera;
      $("stParticles").value = sc.particles || "none";
      $("stName").value = it.name;
      $("stCat").value = it.category;
      for (const [e, url] of Object.entries(sc.masks || {})) {
        if (!FX.includes(e)) continue;
        const img = new Image();
        img.src = url;
        await img.decode();
        const m = maskFor(e);
        sizeMask(m.canvas);
        m.canvas.getContext("2d").drawImage(img, 0, 0, m.canvas.width, m.canvas.height);
        m.used = true;
      }
      st.reached = 3;
      goStep(3);
    } catch {}
  }

  // ---------- Start ----------

  async function pickAspect() {
    try {
      const s = await invoke("wallpaper_status");
      const m = s.monitors.find((x) => x.primary) || s.monitors[0];
      if (m && m.width / m.height > 2) st.aspect = "21:9";
    } catch {}
  }
  pickAspect();
  window.addEventListener("tab-shown", (e) => {
    if (e.detail === "studio") {
      layout();
      if (st.step >= 3) enterAnimate();
      if (!cur()) $("stPrompt").focus();
    } else st.live?.stop();
  });
  updateButtons();
  renderVersions();

  window.Studio = { openFromLibrary };
})();
