// «Levende bilde»: et stillbilde der bare de områdene du har malt i studioet beveger seg.
// Tegnes med WebGL (lett for skjermkortet), går i en jevn løkke uten hopp.
//
// Scene-format (lagres som <bilde>.live.json ved siden av bildet):
//   { v: 1, strength: 0..2, camera: bool,
//     particles: "none"|"dust"|"snow"|"embers"|"rain"|"petals", eller flere med + (f.eks. "petals+rain"),
//     petals: bool (legger til blader), density: 0.05..2 (antall partikler, standard 1),
//     masks: { water, fall, drift, sway, glow, energy }  (energy = lysstriper som flyter og gnistrer)   // PNG data-URL-er (gjennomsiktig = står stille)
//   }

(function () {
  const EFFECTS = ["water", "fall", "drift", "sway", "glow", "energy"];

  const VS = `
attribute vec2 p;
varying vec2 vUv;
void main() { vUv = vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5); gl_Position = vec4(p, 0.0, 1.0); }`;

  const FS = `
precision highp float;
varying vec2 vUv;
uniform sampler2D uImg, uWater, uFall, uDrift, uSway, uGlow, uEnergy;
uniform float uT, uStr, uCam;
uniform vec2 uScale;     // tilpasning (cover/contain)
uniform float uOutside;  // 1 = utenfor bildet (contain) blir svart

float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), u.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), u.x), u.y);
}

// Flyt som aldri hopper: to faser som tones mot hverandre.
vec3 flow(vec2 uv, vec2 dir, float speed, float len) {
  float n = noise(uv * 6.0) * 0.6;
  float ph1 = fract(uT * speed + n);
  float ph2 = fract(uT * speed + n + 0.5);
  float w1 = 1.0 - abs(1.0 - 2.0 * ph1);
  vec3 c1 = texture2D(uImg, uv - dir * ph1 * len).rgb;
  vec3 c2 = texture2D(uImg, uv - dir * ph2 * len).rgb;
  return mix(c2, c1, w1);
}

void main() {
  vec2 uv = (vUv - 0.5) * uScale + 0.5;
  // Rolig «kamera»: zoomer og glir litt fram og tilbake.
  if (uCam > 0.5) {
    float z = 1.0 / (1.045 + 0.02 * sin(uT * 0.11));
    uv = (uv - 0.5) * z + 0.5 + vec2(0.012 * sin(uT * 0.07), 0.008 * cos(uT * 0.09));
  }
  if (uOutside > 0.5 && (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0)) {
    gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
    return;
  }
  float s = uStr;
  float mw = texture2D(uWater, uv).a;
  float mf = texture2D(uFall, uv).a;
  float md = texture2D(uDrift, uv).a;
  float ms = texture2D(uSway, uv).a;
  float mg = texture2D(uGlow, uv).a;
  float me = texture2D(uEnergy, uv).a;

  vec2 off = vec2(0.0);
  // Vann: små bølger og krusninger.
  off += mw * s * 0.0022 * vec2(
    sin(uv.y * 95.0 + uT * 2.2) + 0.6 * sin(uv.x * 37.0 + uv.y * 29.0 - uT * 1.7),
    0.6 * sin(uv.x * 71.0 - uT * 1.9));
  // Vind: gress, trær, hår og tøy svaier.
  float gust = 0.65 + 0.35 * sin(uT * 0.37 + uv.x * 2.0);
  off += ms * s * gust * vec2(0.0045 * sin(uT * 1.4 + uv.x * 4.0 + uv.y * 3.0), 0.0016 * sin(uT * 1.1 + uv.x * 5.0));

  // Energi: striper som skjelver litt.
  off += me * s * 0.0011 * vec2(sin(uv.y * 70.0 + uT * 4.3), cos(uv.x * 63.0 + uT * 3.7));

  vec2 duv = clamp(uv + off, 0.0, 1.0);
  vec3 col = texture2D(uImg, duv).rgb;
  // Vann glitrer litt.
  col += mw * s * 0.035 * vec3(sin(uv.x * 160.0 + uv.y * 90.0 + uT * 3.1) * 0.5 + 0.5);

  // Foss / elv: flyter nedover. Skyer / røyk / tåke: glir sidelengs.
  if (mf > 0.003) col = mix(col, flow(duv, vec2(0.0, 1.0), 0.55 * max(s, 0.2), 0.035), clamp(mf, 0.0, 1.0));
  if (md > 0.003) col = mix(col, flow(duv, vec2(1.0, 0.0), 0.06 * max(s, 0.2), 0.03), clamp(md, 0.0, 1.0));

  // Lys: puls og litt flimring (lamper, neon, ild, stjerner).
  float pulse = 0.16 + 0.16 * sin(uT * 1.8 + uv.x * 3.0 + uv.y * 2.0) + 0.06 * sin(uT * 11.0 + uv.y * 23.0) * noise(uv * 30.0 + uT);
  col *= 1.0 + mg * s * pulse;
  col += mg * s * pulse * 0.08;

  // Energi: lyse bølger som kryper langs stripene + gnister.
  if (me > 0.003) {
    float f1 = noise(uv * vec2(38.0, 52.0) + vec2(-uT * 1.6, uT * 0.5));
    float f2 = noise(uv * 120.0 + vec2(uT * 2.4, -uT * 1.9));
    float e = pow(f1, 3.0) * 1.6 + pow(f2, 4.0) * 0.9 + 0.12 * sin(uT * 2.6 + uv.x * 9.0);
    vec3 tint = vec3(0.55, 0.8, 1.0);
    col += me * s * e * tint * 0.55;
  }

  gl_FragColor = vec4(col, 1.0);
}`;

  function loadImage(url) {
    return new Promise((resolve, reject) => {
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.decoding = "async";
      img.onload = () => resolve(img);
      img.onerror = () => reject(new Error("Image not found"));
      img.src = url;
    });
  }

  // Bilder større enn skjermen skaleres ned før de lastes opp til GPU-en,
  // så verken det dekodede bildet eller teksturen blir større enn nødvendig.
  function shrink(img) {
    const dpr = window.devicePixelRatio || 1;
    const mw = Math.min(3840, Math.round((screen.width || 1920) * dpr));
    const mh = Math.min(2160, Math.round((screen.height || 1080) * dpr));
    const k = Math.min(1, Math.max(mw / img.naturalWidth, mh / img.naturalHeight));
    if (k >= 0.999) return img;
    const c = document.createElement("canvas");
    c.width = Math.round(img.naturalWidth * k);
    c.height = Math.round(img.naturalHeight * k);
    c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
    c.naturalWidth = c.width;
    c.naturalHeight = c.height;
    c.complete = true;
    img.src = "";
    return c;
  }

  // ---------- Partikler (egen 2D-canvas oppå) ----------
  function makeParticles(kind, n) {
    const P = [];
    for (let i = 0; i < n; i++) P.push(newParticle(kind, true));
    return P;
  }
  function newParticle(kind, anywhere) {
    const r = Math.random;
    const p = { x: r(), y: anywhere ? r() : kind === "embers" ? 1.05 : -0.05, z: 0.4 + r() * 0.6, ph: r() * 6.28 };
    if (kind === "snow") { p.vx = (r() - 0.5) * 0.01; p.vy = 0.02 + r() * 0.03; p.s = 1 + r() * 2.5; }
    else if (kind === "rain") { p.vx = -0.05; p.vy = 0.9 + r() * 0.5; p.s = 1; }
    else if (kind === "petals") { p.vx = 0.012 + r() * 0.025; p.vy = 0.035 + r() * 0.04; p.s = 2.2 + r() * 2.6; p.rot = r() * 6.28; p.vr = (r() - 0.5) * 3; p.hue = 330 + r() * 22; p.lt = 72 + r() * 14; }
    else if (kind === "embers") { p.vx = (r() - 0.5) * 0.02; p.vy = -(0.03 + r() * 0.05); p.s = 1 + r() * 2; }
    else { p.vx = (r() - 0.5) * 0.008; p.vy = (r() - 0.5) * 0.006; p.s = 0.8 + r() * 1.8; }
    return p;
  }
  function drawParticles(ctx, w, h, P, kind, dt, t) {
    if (!P.length) return;
    for (let i = 0; i < P.length; i++) {
      const p = P[i];
      const sway = kind === "rain" ? 0 : kind === "petals" ? 0.03 : 0.004;
      p.x += (p.vx + Math.sin(t * (kind === "petals" ? 1.3 : 0.7) + p.ph) * sway) * dt * p.z;
      p.y += p.vy * dt * p.z;
      if (p.y > 1.08 || p.y < -0.08 || p.x < -0.08 || p.x > 1.08) {
        P[i] = newParticle(kind, false);
        if (kind === "dust") { P[i].y = Math.random(); P[i].x = Math.random() < 0.5 ? -0.05 : 1.05; }
        continue;
      }
      const x = p.x * w, y = p.y * h;
      const tw = 0.55 + 0.45 * Math.sin(t * 2 + p.ph * 3);
      const k = h / 1080;
      if (kind === "rain") {
        ctx.strokeStyle = `rgba(200,215,255,${0.2 * p.z})`;
        ctx.lineWidth = Math.max(1, k);
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(x - 3 * p.z * k, y + 18 * p.z * k);
        ctx.stroke();
      } else if (kind === "petals") {
        // Kirsebærblad: liten oval som snurrer og vipper mens den daler.
        p.rot += p.vr * dt;
        const flip = Math.abs(Math.sin(t * 2.2 + p.ph * 2));
        const r = p.s * p.z * k;
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate(p.rot);
        ctx.scale(1, 0.35 + 0.65 * flip);
        ctx.fillStyle = `hsla(${p.hue},85%,${p.lt}%,${0.85 * p.z})`;
        ctx.beginPath();
        ctx.ellipse(0, 0, r * 1.5, r, 0, 0, 6.283);
        ctx.fill();
        ctx.restore();
      } else {
        const col = kind === "embers" ? `rgba(255,${140 + 60 * tw | 0},60,${0.75 * tw * p.z})`
          : kind === "snow" ? `rgba(255,255,255,${0.7 * p.z})`
          : `rgba(255,240,215,${0.45 * tw * p.z})`;
        ctx.fillStyle = col;
        ctx.shadowColor = kind === "embers" ? "rgba(255,120,40,0.9)" : "rgba(255,255,255,0.5)";
        ctx.shadowBlur = kind === "snow" ? 0 : 6;
        ctx.beginPath();
        ctx.arc(x, y, p.s * p.z * k, 0, 6.283);
        ctx.fill();
      }
    }
    ctx.shadowBlur = 0;
  }

  /**
   * canvas: der bildet tegnes. opts: { url, scene, fit ("cover"/"contain"), maxW }
   * Returnerer { ready, img, start(speed), stop(), drawOnce(), destroy(), setScene(scene),
   *              setMask(effect, canvas), setFit(fit) }
   */
  function create(canvas, opts) {
    const gl = canvas.getContext("webgl", { antialias: false, alpha: false, preserveDrawingBuffer: true });
    const part = document.createElement("canvas");
    part.className = "live-particles";
    part.style.cssText = "position:absolute;inset:0;width:100%;height:100%;pointer-events:none;";
    canvas.insertAdjacentElement("afterend", part);
    const pctx = part.getContext("2d");

    let scene = opts.scene || {};
    let fit = opts.fit || "cover";
    let img = null;
    let raf = 0, running = false, speed = 1, t = (opts.t0 ?? 8), last = 0, dead = false;
    let groups = []; // [{ kind, P }]
    let partKind = "none";
    const S = { prog: null, tex: {}, uni: {} };

    function compile(type, src) {
      const sh = gl.createShader(type);
      gl.shaderSource(sh, src);
      gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) console.error(gl.getShaderInfoLog(sh));
      return sh;
    }
    function makeTex(src) {
      const tx = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, tx);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      if (src) gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src);
      else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 0]));
      return tx;
    }
    function setup() {
      const pr = gl.createProgram();
      gl.attachShader(pr, compile(gl.VERTEX_SHADER, VS));
      gl.attachShader(pr, compile(gl.FRAGMENT_SHADER, FS));
      gl.linkProgram(pr);
      gl.useProgram(pr);
      S.prog = pr;
      const b = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, b);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
      const loc = gl.getAttribLocation(pr, "p");
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
      for (const u of ["uT", "uStr", "uCam", "uScale", "uOutside", "uImg", "uWater", "uFall", "uDrift", "uSway", "uGlow", "uEnergy"])
        S.uni[u] = gl.getUniformLocation(pr, u);
      ["uImg", "uWater", "uFall", "uDrift", "uSway", "uGlow", "uEnergy"].forEach((u, i) => gl.uniform1i(S.uni[u], i));
      for (const e of EFFECTS) S.tex[e] = makeTex(null);
    }

    function setMaskSource(effect, src) {
      if (!gl || dead) return;
      gl.bindTexture(gl.TEXTURE_2D, S.tex[effect]);
      if (src) gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src);
      else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 0]));
    }

    async function loadScene(sc) {
      scene = sc || {};
      const masks = scene.masks || {};
      await Promise.all(
        EFFECTS.map(async (e) => {
          if (!masks[e]) return setMaskSource(e, null);
          try { setMaskSource(e, await loadImage(masks[e])); } catch { setMaskSource(e, null); }
        })
      );
      setParticles(withPetals(scene));
    }
    // «petals: true» legger kirsebærblader til (eldre versjoner ignorerer feltet og viser bare regnet).
    function withPetals(sc) {
      const k = sc.particles || "none";
      if (!sc.petals || k.includes("petals")) return k;
      return k === "none" ? "petals" : k + "+petals";
    }

    // «density» (0.05–2, standard 1) gir færre eller flere partikler.
    function setParticles(kind) {
      const dens = Math.min(2, Math.max(0.05, Number(scene.density) || 1));
      const key = kind + "@" + dens;
      if (key === partKind) return;
      partKind = key;
      const N = { none: 0, dust: 70, snow: 160, embers: 70, rain: 220, petals: 90 };
      groups = String(kind || "none").split("+").filter((k) => N[k])
        .map((k) => ({ kind: k, P: makeParticles(k, Math.max(1, Math.round(N[k] * dens))) }));
      pctx.clearRect(0, 0, part.width, part.height);
    }

    function resize() {
      const dpr = window.devicePixelRatio || 1;
      const maxW = opts.maxW || 3840;
      let w = Math.max(2, Math.round(canvas.clientWidth * dpr));
      let h = Math.max(2, Math.round(canvas.clientHeight * dpr));
      if (w > maxW) { h = Math.round((h * maxW) / w); w = maxW; }
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
        part.width = w;
        part.height = h;
      }
    }

    function draw() {
      if (!gl || !img || dead) return;
      resize();
      gl.viewport(0, 0, canvas.width, canvas.height);
      const ca = canvas.width / canvas.height, ia = img.naturalWidth / img.naturalHeight;
      let sx = 1, sy = 1;
      if (fit === "contain") { if (ca > ia) sx = ca / ia; else sy = ia / ca; }
      else if (fit !== "fill") { if (ca > ia) sy = ia / ca; else sx = ca / ia; }
      gl.uniform2f(S.uni.uScale, sx, sy);
      gl.uniform1f(S.uni.uOutside, fit === "contain" ? 1 : 0);
      gl.uniform1f(S.uni.uT, t);
      gl.uniform1f(S.uni.uStr, scene.strength ?? 1);
      gl.uniform1f(S.uni.uCam, scene.camera ? 1 : 0);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, S.tex.img);
      EFFECTS.forEach((e, i) => {
        gl.activeTexture(gl.TEXTURE1 + i);
        gl.bindTexture(gl.TEXTURE_2D, S.tex[e]);
      });
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }

    function loop(now) {
      if (!running || dead) return;
      raf = requestAnimationFrame(loop);
      // Maks ca. 30 bilder i sekundet: holder skjermkortet rolig.
      if (now - last < 32) return;
      const dt = Math.min(0.1, (now - (last || now)) / 1000) * speed;
      last = now;
      t += dt;
      draw();
      if (groups.length) {
        pctx.clearRect(0, 0, part.width, part.height);
        for (const g of groups) drawParticles(pctx, part.width, part.height, g.P, g.kind, dt, t);
      }
    }

    const api = {
      img: null,
      ready: null,
      start(sp = 1) {
        speed = sp;
        if (running) return;
        running = true;
        last = 0;
        raf = requestAnimationFrame(loop);
      },
      stop() {
        running = false;
        cancelAnimationFrame(raf);
        draw();
      },
      drawOnce() { draw(); },
      setTime(x) { t = x; },
      destroy() {
        dead = true;
        running = false;
        cancelAnimationFrame(raf);
        part.remove();
        try { gl?.getExtension("WEBGL_lose_context")?.loseContext(); } catch {}
      },
      async setScene(sc) {
        await loadScene(sc);
        draw();
      },
      // Studioet: bruk maleriet direkte (canvas) som maske mens du maler.
      setMask(effect, src) {
        setMaskSource(effect, src);
        if (!running) draw();
      },
      setOptions(o) {
        Object.assign(scene, o);
        if (o.particles !== undefined || o.petals !== undefined || o.density !== undefined) setParticles(withPetals(scene));
        if (!running) draw();
      },
      setFit(f) { fit = f; draw(); },
    };

    api.ready = (async () => {
      if (!gl) throw new Error("WebGL doesn't work here");
      setup();
      img = shrink(await loadImage(opts.url));
      api.img = img;
      S.tex.img = makeTex(img);
      await loadScene(scene);
      draw();
    })();
    return api;
  }

  window.LiveScene = { create, EFFECTS };
})();
