// Innebygd bakgrunn: "Jarvis rød" – et rødt, animert HUD tegnet med <canvas>.
// Laget fra bunnen av (ingen bilder eller filer fra noen film/merkevare).
//
// Lett for grafikkortet:
//   * maks 30 bilder i sekundet,
//   * rutenett, vignett og linjaler tegnes én gang til et skjult lerret,
//   * ingen dyr "shadowBlur" per bilde (glød lages med brede, svake streker),
//   * stopp() lar siste bilde stå igjen som stillbilde (brukes ved pause/spill).
//
// Bruk:  const s = BuiltinScenes.create("jarvis-red", canvas);
//        s.start(fart); s.stop(); s.drawOnce(); s.destroy();

(function () {
  const TAU = Math.PI * 2;
  const RED = "255, 42, 62";
  const HOT = "255, 120, 120";
  // Jarvis-farge (se shared/accent.js): de røde fargene vris til valgt farge.
  const cache = new Map();
  const S = (c) => {
    const A = window.Accent;
    if (!A) return c;
    const k = Math.round(A.h) + "/" + A.s.toFixed(2) + c;
    if (cache.size > 4000) cache.clear();
    if (!cache.has(k)) cache.set(k, A.shift(...c.split(",").map(Number)));
    return cache.get(k);
  };
  const col = (a, c = RED) => `rgba(${S(c)}, ${a})`;

  // Liten, fast "tilfeldig" generator så mønsteret er likt hver gang.
  function rng(seed) {
    let s = seed >>> 0 || 1;
    return () => {
      s ^= s << 13; s >>>= 0;
      s ^= s >>> 17;
      s ^= s << 5; s >>>= 0;
      return s / 4294967296;
    };
  }

  function jarvis(canvas, opts = {}) {
    const ctx = canvas.getContext("2d");
    // Venstre kant er dekket av app-dokken, så midten flyttes litt mot høyre.
    const centerX = opts.centerX ?? 0.56;
    let W = 0, H = 0, u = 1, cx = 0, cy = 0, R = 0;
    // Rammemodus: din egen bakgrunn vises i en boks i midten, HUD-en rundt.
    // frac = hvor stor del av skjermen rammen tar på hver side (0–0.4).
    let frac = opts.frame ?? 0;
    let box = null; // {x, y, w, h} i piksler
    let staticLayer = null;
    let raf = 0, running = false, speed = 1;
    let t = 0, last = 0, lastDraw = 0;
    const FRAME_MS = 1000 / 30;
    const rand = rng(7);
    const bars = Array.from({ length: 18 }, () => ({ v: rand() * 0.2, target: rand() * 0.2 }));
    let waveLevel = 0.12;
    const waveBands = [0.5, 0.5, 0.5];
    let waveSmooth = [];
    let waveLast = performance.now();
    const waveDt = () => {
      const n = performance.now(), d = Math.min(0.1, (n - waveLast) / 1000);
      waveLast = n;
      return d;
    };
    // Siste lyd fra PC-en (se wallpaper.js / audioviz.rs), eller null når det er stille.
    const audio = () => {
      const a = window.AudioViz;
      return a && performance.now() - a.at < 500 && a.level > 0.003 ? a : null;
    };
    const blips = Array.from({ length: 7 }, () => ({ a: rand() * TAU, r: 0.25 + rand() * 0.6, life: rand() }));
    const hexes = Array.from({ length: 14 }, (_, i) => ({ i, on: rand() > 0.5, next: rand() * 4 }));

    function resize() {
      // Lerret som ikke er på siden (miniatyrbilder) beholder sin egen størrelse.
      const live = canvas.isConnected && canvas.clientWidth > 0;
      const dpr = live ? Math.min(window.devicePixelRatio || 1, 2) : 1;
      let w = Math.max(2, Math.round((live ? canvas.clientWidth : canvas.width) * dpr));
      let h = Math.max(2, Math.round((live ? canvas.clientHeight : canvas.height) * dpr));
      // Store skjermer (4K-TV): tegn maks 2560 bredt og la nettleseren skalere opp.
      if (live && w > 2560) { h = Math.round((h * 2560) / w); w = 2560; }
      if (w === W && h === H && staticLayer) return;
      layout(w, h);
    }

    function layout(w, h) {
      W = canvas.width = w;
      H = canvas.height = h;
      u = Math.min(W, H) / 1080;
      cx = W * centerX;
      cy = H * 0.5;
      R = Math.min(W * 0.36, H * 0.36);
      box = frac > 0.001
        ? { x: Math.round(W * frac), y: Math.round(H * frac), w: Math.round(W * (1 - 2 * frac)), h: Math.round(H * (1 - 2 * frac)) }
        : null;
      buildStatic();
    }

    // ---------- Ting som ikke beveger seg (tegnes én gang) ----------
    function buildStatic() {
      const c = document.createElement("canvas");
      c.width = W; c.height = H;
      const g = c.getContext("2d");

      // Bunn: nesten svart med en svak rød glød rundt kjernen.
      g.fillStyle = "#030001";
      g.fillRect(0, 0, W, H);
      let rg = g.createRadialGradient(cx, cy, 0, cx, cy, Math.max(W, H) * 0.75);
      rg.addColorStop(0, col(0.55, "120, 6, 20"));
      rg.addColorStop(0.35, col(0.35, "60, 2, 10"));
      rg.addColorStop(1, "rgba(0, 0, 0, 0)");
      g.fillStyle = rg;
      g.fillRect(0, 0, W, H);

      // Sekskant-rutenett, svakt, mest synlig nær midten.
      const s = 34 * u, hh = s * Math.sqrt(3) / 2;
      g.lineWidth = Math.max(1, u);
      for (let row = -1, y = 0; y < H + s; row++, y = row * hh * 2) {
        for (let col2 = -1, x = 0; x < W + s * 3; col2++, x = col2 * s * 3) {
          for (const [ox, oy] of [[0, 0], [s * 1.5, hh]]) {
            const px = x + ox, py = y + oy;
            const d = Math.hypot(px - cx, py - cy) / Math.max(W, H);
            const a = Math.max(0, 0.11 - d * 0.16);
            if (a < 0.01) continue;
            g.strokeStyle = col(a);
            g.beginPath();
            for (let k = 0; k < 6; k++) {
              const ang = k * TAU / 6;
              const X = px + Math.cos(ang) * s * 0.5, Y = py + Math.sin(ang) * s * 0.5;
              k ? g.lineTo(X, Y) : g.moveTo(X, Y);
            }
            g.closePath();
            g.stroke();
          }
        }
      }

      // Lange hjelpelinjer gjennom midten.
      g.strokeStyle = col(0.10);
      g.lineWidth = Math.max(1, u);
      g.beginPath();
      g.moveTo(0, cy); g.lineTo(W, cy);
      g.moveTo(cx, 0); g.lineTo(cx, H);
      g.stroke();

      // Linjaler langs topp- og høyrekant.
      g.strokeStyle = col(0.35);
      g.beginPath();
      for (let x = W * 0.12; x < W - 40 * u; x += 12 * u) {
        const big = Math.round(x / (12 * u)) % 10 === 0;
        g.moveTo(x, 18 * u); g.lineTo(x, (big ? 32 : 24) * u);
      }
      for (let y = 60 * u; y < H - 60 * u; y += 12 * u) {
        const big = Math.round(y / (12 * u)) % 10 === 0;
        g.moveTo(W - 18 * u, y); g.lineTo(W - (big ? 34 : 25) * u, y);
      }
      g.stroke();

      // Hjørneklammer (samme stil som panelene).
      const m = 26 * u, L = 70 * u;
      g.strokeStyle = col(0.75);
      g.lineWidth = 2.5 * u;
      g.beginPath();
      const yb = H - 70 * u;
      g.moveTo(W - m - L, yb); g.lineTo(W - m, yb); g.lineTo(W - m, yb - L);
      g.moveTo(W * 0.12, m + L * 0.4); g.lineTo(W * 0.12, m); g.lineTo(W * 0.12 + L, m);
      g.stroke();

      if (box) buildFrameStatic(g);
      // Faste, tynne ringer rundt kjernen.
      for (const [r, a] of box ? [] : [[1.18, 0.14], [1.32, 0.08], [0.18, 0.25]]) {
        g.strokeStyle = col(a);
        g.lineWidth = Math.max(1, u);
        g.beginPath(); g.arc(cx, cy, R * r, 0, TAU); g.stroke();
      }

      // Vignett.
      rg = g.createRadialGradient(W / 2, H / 2, Math.min(W, H) * 0.35, W / 2, H / 2, Math.max(W, H) * 0.75);
      rg.addColorStop(0, "rgba(0,0,0,0)");
      rg.addColorStop(1, "rgba(0,0,0,0.75)");
      g.fillStyle = rg;
      g.fillRect(0, 0, W, H);
      staticLayer = c;
    }

    // Rød glød som stråler ut fra boksen, linjaler og hjørneklammer.
    function buildFrameStatic(g) {
      const { x, y, w, h } = box;
      const band = Math.max(x, y);
      const reach = Math.max(40 * u, band * 0.9);
      // Myk glød rundt hele boksen (uskarp, tykk strek, tegnes bare én gang).
      g.save();
      g.filter = `blur(${Math.round(reach * 0.3)}px)`;
      g.strokeStyle = col(0.5, "220, 15, 40");
      g.lineWidth = reach * 0.45;
      g.strokeRect(x - reach * 0.2, y - reach * 0.2, w + reach * 0.4, h + reach * 0.4);
      g.filter = `blur(${Math.round(reach * 0.12)}px)`;
      g.strokeStyle = col(0.45, "255, 40, 60");
      g.lineWidth = reach * 0.12;
      g.strokeRect(x - reach * 0.05, y - reach * 0.05, w + reach * 0.1, h + reach * 0.1);
      g.restore();
      // Ytre, tynn ramme litt utenfor boksen.
      const o = 10 * u;
      g.strokeStyle = col(0.22);
      g.lineWidth = Math.max(1, u);
      g.strokeRect(x - o, y - o, w + 2 * o, h + 2 * o);
      // Skalastreker langs over- og underkant.
      g.strokeStyle = col(0.4);
      g.beginPath();
      for (let i = 0, X = x; X <= x + w; i++, X += 14 * u) {
        const L = (i % 10 === 0 ? 12 : 6) * u;
        g.moveTo(X, y - o); g.lineTo(X, y - o - L);
        g.moveTo(X, y + h + o); g.lineTo(X, y + h + o + L);
      }
      for (let i = 0, Y = y; Y <= y + h; i++, Y += 14 * u) {
        const L = (i % 10 === 0 ? 12 : 6) * u;
        g.moveTo(x + w + o, Y); g.lineTo(x + w + o + L, Y);
      }
      g.stroke();
      // Kraftige hjørneklammer.
      const k = Math.min(90 * u, w * 0.12);
      g.strokeStyle = col(0.9, HOT);
      g.lineWidth = 3 * u;
      g.beginPath();
      for (const [cx2, cy2, sx, sy] of [[x, y, 1, 1], [x + w, y, -1, 1], [x, y + h, 1, -1], [x + w, y + h, -1, -1]]) {
        const X = cx2 - sx * 4 * u, Y = cy2 - sy * 4 * u;
        g.moveTo(X, Y + sy * k); g.lineTo(X, Y); g.lineTo(X + sx * k, Y);
      }
      g.stroke();
    }

    // ---------- Hjelpere ----------
    // Strek med glød: én bred, svak + én smal, sterk.
    function glowStroke(width, alpha, c = RED) {
      ctx.strokeStyle = col(alpha * 0.18, c);
      ctx.lineWidth = width * 4;
      ctx.stroke();
      ctx.strokeStyle = col(alpha, c);
      ctx.lineWidth = width;
      ctx.stroke();
    }

    function arc(r, a0, a1) {
      ctx.beginPath();
      ctx.arc(cx, cy, r, a0, a1);
    }

    function text(str, x, y, size, alpha, align = "left", weight = 600) {
      ctx.font = `${weight} ${size * u}px Bahnschrift, "Segoe UI", system-ui, sans-serif`;
      ctx.textAlign = align;
      ctx.fillStyle = col(alpha, alpha > 0.8 ? HOT : RED);
      ctx.fillText(str, x, y);
    }

    // ---------- Kjernen ----------
    function drawCore(t) {
      // Ytre segmentring (tykk), roterer sakte med klokka.
      ctx.save();
      const segs = 36;
      for (let i = 0; i < segs; i++) {
        const a0 = t * 0.06 + (i / segs) * TAU;
        const on = (i % 9) !== 0;
        arc(R, a0, a0 + (TAU / segs) * 0.72);
        glowStroke(on ? 7 * u : 2 * u, on ? 0.55 : 0.25);
      }
      // Gradskala som roterer mot klokka.
      ctx.beginPath();
      const ticks = 180;
      for (let i = 0; i < ticks; i++) {
        const a = -t * 0.035 + (i / ticks) * TAU;
        const len = i % 15 === 0 ? 22 : i % 5 === 0 ? 13 : 7;
        const r0 = R * 0.9, r1 = r0 - len * u;
        ctx.moveTo(cx + Math.cos(a) * r0, cy + Math.sin(a) * r0);
        ctx.lineTo(cx + Math.cos(a) * r1, cy + Math.sin(a) * r1);
      }
      ctx.strokeStyle = col(0.5);
      ctx.lineWidth = 1.4 * u;
      ctx.stroke();

      // Tre buer som jager hverandre i ulik fart.
      const r2 = R * 0.74;
      arc(r2, 0, TAU);
      ctx.strokeStyle = col(0.12); ctx.lineWidth = u; ctx.stroke();
      [[0.5, 1.1, 0.9], [-0.33, 0.6, 0.7], [0.21, 0.35, 1]].forEach(([sp, len, a], k) => {
        const a0 = t * sp + k * 2.1;
        arc(r2 - k * 9 * u, a0, a0 + len);
        glowStroke(3 * u, a);
      });

      // Radar: roterende kile med hale.
      const rr = R * 0.6;
      const sweep = (t * 0.9) % TAU;
      const steps = 22;
      for (let i = 0; i < steps; i++) {
        const a1 = sweep - i * 0.03;
        ctx.beginPath();
        ctx.moveTo(cx, cy);
        ctx.arc(cx, cy, rr, a1 - 0.032, a1);
        ctx.closePath();
        ctx.fillStyle = col(0.16 * (1 - i / steps));
        ctx.fill();
      }
      ctx.beginPath();
      ctx.moveTo(cx, cy);
      ctx.lineTo(cx + Math.cos(sweep) * rr, cy + Math.sin(sweep) * rr);
      ctx.strokeStyle = col(0.8, HOT);
      ctx.lineWidth = 1.5 * u;
      ctx.stroke();
      // Ringer i radaren.
      for (const f of [0.33, 0.66, 1]) {
        arc(rr * f, 0, TAU);
        ctx.strokeStyle = col(f === 1 ? 0.35 : 0.14);
        ctx.lineWidth = u;
        ctx.stroke();
      }
      // Blinkende punkter som lyser opp når radaren passerer.
      for (const b of blips) {
        let d = (sweep - b.a) % TAU;
        if (d < 0) d += TAU;
        const glow = Math.max(0, 1 - d / 2.4);
        if (glow <= 0.02) continue;
        const x = cx + Math.cos(b.a) * rr * b.r, y = cy + Math.sin(b.a) * rr * b.r;
        ctx.beginPath();
        ctx.arc(x, y, 3.2 * u, 0, TAU);
        ctx.fillStyle = col(glow, HOT);
        ctx.fill();
        ctx.beginPath();
        ctx.arc(x, y, (4 + (1 - glow) * 12) * u, 0, TAU);
        ctx.strokeStyle = col(glow * 0.5);
        ctx.lineWidth = u;
        ctx.stroke();
      }

      // Tekst i sirkel, roterer sakte.
      const D = "\u25C6";
      const label = `PRIVAT DESKTOP  ${D}  SYSTEM ONLINE  ${D}  ALL SYSTEMS NOMINAL  ${D}  `;
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(-t * 0.02);
      ctx.font = `600 ${13 * u}px Bahnschrift, "Segoe UI", sans-serif`;
      ctx.fillStyle = col(0.55);
      ctx.textAlign = "center";
      const rt = R * 1.08;
      const step = TAU / (label.length * 1.6);
      for (let i = 0; i < label.length; i++) {
        ctx.save();
        ctx.rotate(i * step);
        ctx.fillText(label[i], 0, -rt);
        ctx.restore();
      }
      ctx.restore();

      // Selve kjernen: pulserende lys med en trekant inni.
      const p = 0.75 + 0.25 * Math.sin(t * 2.2);
      const cr = R * 0.17;
      const grd = ctx.createRadialGradient(cx, cy, 0, cx, cy, cr * 2.6);
      grd.addColorStop(0, col(0.95 * p, "255, 210, 210"));
      grd.addColorStop(0.18, col(0.85 * p, "255, 60, 75"));
      grd.addColorStop(0.45, col(0.35 * p, "200, 10, 35"));
      grd.addColorStop(1, col(0, "120, 0, 20"));
      ctx.fillStyle = grd;
      ctx.beginPath(); ctx.arc(cx, cy, cr * 2.6, 0, TAU); ctx.fill();

      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(t * 0.25);
      ctx.beginPath();
      for (let k = 0; k < 3; k++) {
        const a = k * TAU / 3 - Math.PI / 2;
        const X = Math.cos(a) * cr * 0.95, Y = Math.sin(a) * cr * 0.95;
        k ? ctx.lineTo(X, Y) : ctx.moveTo(X, Y);
      }
      ctx.closePath();
      ctx.strokeStyle = col(0.9, HOT);
      ctx.lineWidth = 2.5 * u;
      ctx.stroke();
      ctx.restore();
      arc(cr * 1.25, 0, TAU);
      glowStroke(2 * u, 0.8);
      ctx.restore();
    }

    // ---------- Klokke og tekst (oppe til høyre) ----------
    function drawClock(now, x = W - 70 * u, y = 120 * u, size = 96) {
      const f = size / 96;
      const hh = String(now.getHours()).padStart(2, "0");
      const mm = String(now.getMinutes()).padStart(2, "0");
      const ss = String(now.getSeconds()).padStart(2, "0");
      ctx.font = `300 ${size * u}px Bahnschrift, "Segoe UI", sans-serif`;
      ctx.textAlign = "right";
      ctx.fillStyle = col(0.15);
      ctx.fillText(`${hh}:${mm}`, x + 2 * u, y + 2 * u);
      ctx.fillStyle = col(0.92, HOT);
      ctx.fillText(`${hh}:${mm}`, x, y);
      text(ss, x + 4 * u, y - 62 * u * f, 20 * f, 0.7, "left");
      const days = ["S\u00D8NDAG", "MANDAG", "TIRSDAG", "ONSDAG", "TORSDAG", "FREDAG", "L\u00D8RDAG"];
      const months = ["JAN", "FEB", "MAR", "APR", "MAI", "JUN", "JUL", "AUG", "SEP", "OKT", "NOV", "DES"];
      const date = `${days[now.getDay()]}  ${now.getDate()}. ${months[now.getMonth()]} ${now.getFullYear()}`;
      if (f < 0.75) {
        // Liten plass (rammemodus): dato til venstre for klokka.
        ctx.font = `300 ${size * u}px Bahnschrift, "Segoe UI", sans-serif`;
        const cw = ctx.measureText(`${hh}:${mm}`).width;
        text(date, x - cw - 18 * u, y, 15, 0.7, "right");
        return;
      }
      text(date, x, y + 32 * u, 16, 0.7, "right");
      // Strek under, med en liten lysprikk som glir.
      ctx.beginPath();
      ctx.moveTo(x - 330 * u, y + 46 * u);
      ctx.lineTo(x, y + 46 * u);
      ctx.strokeStyle = col(0.4);
      ctx.lineWidth = u;
      ctx.stroke();
      const sx = x - 330 * u + ((now.getMilliseconds() + now.getSeconds() * 1000) % 4000) / 4000 * 330 * u;
      ctx.fillStyle = col(0.9, HOT);
      ctx.fillRect(sx - 12 * u, y + 45 * u, 24 * u, 2 * u);
    }

    // ---------- Søylediagram (nede til høyre) ----------
    function drawBars(dt, xRight = W - 80 * u, y0 = H - 120 * u, bh = 110 * u) {
      const n = bars.length;
      const bw = 10 * u, gap = 6 * u;
      const x0 = xRight - n * (bw + gap);
      if (bh > 50 * u) text("AUDIO.EQ", x0, y0 - bh - 16 * u, 12, 0.6);
      for (let i = 0; i < n; i++) {
        const b = bars[i];
        const a = audio();
        if (a) {
          // Musikk spiller: følg lyden (raskt opp, litt roligere ned).
          const tgt = 0.03 + Math.min(1, a.bars[i] * 1.08) * 0.97;
          b.v += (tgt - b.v) * Math.min(1, dt * (tgt > b.v ? 35 : 16));
        } else {
          // Stille: rolige, lave stolper.
          b.v += (b.target - b.v) * Math.min(1, dt * 1.5);
          if (Math.abs(b.target - b.v) < 0.02) b.target = 0.05 + rand() * 0.2;
        }
        const h = b.v * bh;
        const x = x0 + i * (bw + gap);
        const gr = ctx.createLinearGradient(0, y0 - h, 0, y0);
        gr.addColorStop(0, col(0.85, HOT));
        gr.addColorStop(1, col(0.15));
        ctx.fillStyle = gr;
        ctx.fillRect(x, y0 - h, bw, h);
      }
      ctx.fillStyle = col(0.5);
      ctx.fillRect(x0, y0 + 4 * u, n * (bw + gap) - gap, 1.5 * u);
    }

    // ---------- Bølgelinje langs bunnen ----------
    function drawWave(t, x0 = W * 0.14, x1 = W * 0.6, y0 = H - 100 * u, amp = 16, label = true) {
      const a = audio();
      // Mykt nivå: bølgen blir høyere når musikken er høy, nesten flat når det er stille.
      const wdt = waveDt();
      // Mellomting mellom 0.9.3 (for urolig) og 0.9.4 (for rolig): raskere nivå, mer utslag.
      waveLevel += ((a ? 0.3 + a.level * 1.3 : 0.12) - waveLevel) * Math.min(1, wdt * 12);
      // Bass, mellomtone og diskant (glattet), styrer tre rolige bølger i stedet for den rå lyden.
      if (a) {
        const avg = (i0, i1) => a.bars.slice(i0, i1).reduce((x, y) => x + y, 0) / (i1 - i0);
        const k = Math.min(1, wdt * 14);
        waveBands[0] += (avg(0, 4) - waveBands[0]) * k;
        waveBands[1] += (avg(4, 11) - waveBands[1]) * k;
        waveBands[2] += (avg(11, 18) - waveBands[2]) * k;
      } else {
        for (let i = 0; i < 3; i++) waveBands[i] += (0.5 - waveBands[i]) * Math.min(1, wdt * 2);
      }
      const [wb, wm, wh] = waveBands;
      // Ekte lydbølge, men glattet over tid (hvert punkt glir mot ny verdi), så den lever uten å skjelve.
      if (a && a.wave.length) {
        if (waveSmooth.length !== a.wave.length) waveSmooth = new Array(a.wave.length).fill(0);
        const kk = Math.min(1, wdt * 10);
        for (let i = 0; i < a.wave.length; i++) {
          // Nabo-snitt fjerner de skarpeste toppene.
          const w = (a.wave[Math.max(0, i - 1)] + 2 * a.wave[i] + a.wave[Math.min(a.wave.length - 1, i + 1)]) / 4;
          waveSmooth[i] += (w - waveSmooth[i]) * kk;
        }
      } else {
        for (let i = 0; i < waveSmooth.length; i++) waveSmooth[i] *= 1 - Math.min(1, wdt * 4);
      }
      ctx.beginPath();
      for (let x = x0; x <= x1; x += 4 * u) {
        const k = (x - x0) / (x1 - x0);
        const env = Math.sin(k * Math.PI);
        let real = 0;
        if (waveSmooth.length) {
          const p = k * (waveSmooth.length - 1), i = Math.floor(p), f = p - i;
          real = waveSmooth[i] + ((waveSmooth[Math.min(i + 1, waveSmooth.length - 1)] ?? 0) - waveSmooth[i]) * f;
        }
        const v =
          Math.sin(k * 14 + t * 2.6) * (0.15 + wb * 0.85) * 0.55 +
          Math.sin(k * 38 - t * 4) * (0.1 + wm * 0.9) * 0.3 +
          Math.sin(k * 91 + t * 6) * (0.1 + wh * 0.9) * 0.15 +
          real * 0.45;
        const y = y0 + env * amp * 2.2 * u * waveLevel * v;
        x === x0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y);
      }
      glowStroke(1.5 * u, 0.6);
      if (label) text("AUDIO.SPECTRUM", x0, y0 - 28 * u, 12, 0.5);
    }

    // ---------- Sekskant-klynge og koordinater (oppe til venstre, ved dokken) ----------
    function drawHexCluster(t, dt, x0 = W * 0.16, y0 = H * 0.2, s = 18 * u, info = true) {
      for (const h of hexes) {
        h.next -= dt;
        if (h.next <= 0) { h.on = !h.on; h.next = 0.8 + rand() * 3.5; }
        const colI = h.i % 5, row = Math.floor(h.i / 5);
        const x = x0 + colI * s * 1.8 + (row % 2) * s * 0.9, y = y0 + row * s * 1.56;
        ctx.beginPath();
        for (let k = 0; k < 6; k++) {
          const a = k * TAU / 6 + Math.PI / 6;
          const X = x + Math.cos(a) * s * 0.85, Y = y + Math.sin(a) * s * 0.85;
          k ? ctx.lineTo(X, Y) : ctx.moveTo(X, Y);
        }
        ctx.closePath();
        if (h.on) { ctx.fillStyle = col(0.22); ctx.fill(); }
        ctx.strokeStyle = col(h.on ? 0.7 : 0.25);
        ctx.lineWidth = 1.2 * u;
        ctx.stroke();
      }
      if (!info) return;
      const lat = (59.91 + Math.sin(t * 0.05) * 0.004).toFixed(4);
      const lon = (10.75 + Math.cos(t * 0.04) * 0.004).toFixed(4);
      text("LOC", x0 - s, y0 + 4 * s + 18 * u, 11, 0.45);
      text(`${lat}N  ${lon}E`, x0 - s, y0 + 4 * s + 36 * u, 15, 0.75);
      text("UPLINK", x0 - s, y0 + 4 * s + 62 * u, 11, 0.45);
      text(`${(97 + Math.sin(t * 0.7) * 2.4).toFixed(1)} %`, x0 - s, y0 + 4 * s + 80 * u, 15, 0.75);
    }

    // Et lyspunkt som løper rundt kanten av boksen.
    function perimeterRun(pos, len) {
      const { x, y, w, h } = box;
      const P = 2 * (w + h);
      const pt = (d) => {
        d = ((d % P) + P) % P;
        if (d < w) return [x + d, y];
        if (d < w + h) return [x + w, y + d - w];
        if (d < 2 * w + h) return [x + w - (d - w - h), y + h];
        return [x, y + h - (d - 2 * w - h)];
      };
      ctx.beginPath();
      const steps = 12;
      for (let i = 0; i <= steps; i++) {
        const [X, Y] = pt(pos * P + (i / steps) * len);
        i ? ctx.lineTo(X, Y) : ctx.moveTo(X, Y);
      }
      glowStroke(2.5 * u, 0.9, HOT);
    }

    function miniRing(x, y, r, t, dir) {
      if (r < 16 * u) return;
      ctx.save();
      for (let i = 0; i < 12; i++) {
        const a0 = dir * t * 0.3 + (i / 12) * TAU;
        ctx.beginPath();
        ctx.arc(x, y, r, a0, a0 + TAU / 12 * 0.65);
        ctx.strokeStyle = col(i % 4 ? 0.5 : 0.15);
        ctx.lineWidth = 4 * u;
        ctx.stroke();
      }
      const a = -dir * t * 0.8;
      ctx.beginPath();
      ctx.arc(x, y, r * 0.72, a, a + 1.4);
      glowStroke(2 * u, 0.8);
      ctx.beginPath();
      ctx.arc(x, y, r * 0.25 * (0.85 + 0.15 * Math.sin(t * 2)), 0, TAU);
      ctx.fillStyle = col(0.6, HOT);
      ctx.fill();
      ctx.restore();
    }

    function frameMode(now, t, dt) {
      const { x, y, w, h } = box;
      const top = y, bottom = H - y - h, side = x;
      // Selve boksen: tynn, lysende kant.
      ctx.beginPath();
      ctx.rect(x, y, w, h);
      glowStroke(1.5 * u, 0.55);
      perimeterRun(t * 0.035, 160 * u);
      perimeterRun(t * 0.035 + 0.5, 160 * u);
      // Hjørneringer (der det er plass).
      const cr = Math.min(side, top) * 0.3;
      miniRing(x + w + side / 2, top / 2, Math.min(cr, 70 * u), t, 1);
      // Nederst ligger oppgavelinja (ca. 48 px), så hold ting over den.
      const usable = bottom - 48 * u;
      miniRing(x + w + side / 2, y + h + Math.max(usable, 0) / 2 + 4 * u, Math.min(cr, usable * 0.4, 70 * u), t, -1);
      // Tekst og grafer i båndene over og under boksen.
      if (top > 56 * u) {
        const size = Math.min(70, (top / u) * 0.5);
        drawClock(now, x + w, top - Math.max(16 * u, top * 0.22), size);
        drawHexCluster(t, dt, x + 30 * u, top * 0.5 - 12 * u, Math.min(14 * u, top * 0.13), false);
      }
      if (usable > 40 * u) {
        const mid = y + h + usable / 2 + 6 * u;
        drawWave(t, x, x + w * 0.5, mid, Math.min(14, (usable / u) * 0.25), false);
        const bh = Math.min(80 * u, usable * 0.6);
        drawBars(dt, x + w, y + h + 16 * u + bh, bh);
      }
    }

    let colorVer = -1, colorAt = 0;
    function frame(now, dt) {
      // Jarvis-fargen endret seg (f.eks. myk overgang): tegn det faste laget på nytt av og til.
      const A = window.Accent;
      if (A && A.ver !== colorVer && (performance.now() - colorAt > 120 || !dt)) {
        colorVer = A.ver;
        colorAt = performance.now();
        if (W && H) buildStatic();
      }
      ctx.drawImage(staticLayer, 0, 0);
      if (box) {
        frameMode(now, t, dt);
        return;
      }
      drawCore(t);
      drawClock(now);
      drawBars(dt);
      drawWave(t);
      drawHexCluster(t, dt);
    }

    function loop(ts) {
      if (!running) return;
      raf = requestAnimationFrame(loop);
      if (ts - lastDraw < FRAME_MS - 2) return;
      const dt = Math.min(0.1, (ts - (last || ts)) / 1000) * speed;
      last = ts;
      lastDraw = ts;
      t += dt;
      resize();
      frame(new Date(), dt);
    }

    // Når vinduet er pauset vises siste bilde. Klokka oppdateres likevel én gang i minuttet.
    let stillTimer = 0;
    function drawOnce() {
      resize();
      frame(new Date(), 0);
    }

    resize();
    return {
      start(sp = 1) {
        speed = sp || 1;
        clearInterval(stillTimer);
        if (running) return;
        running = true;
        last = 0;
        raf = requestAnimationFrame(loop);
      },
      stop() {
        running = false;
        cancelAnimationFrame(raf);
        drawOnce();
        clearInterval(stillTimer);
        if (opts.stillClock !== false) stillTimer = setInterval(drawOnce, 60000);
      },
      drawOnce,
      setTime(sec) { t = sec; },
      // Endre rammestørrelsen (0 = ingen boks, fullt HUD).
      setFrame(f) {
        f = Math.max(0, Math.min(0.4, Number(f) || 0));
        if (Math.abs(f - frac) < 0.0005) return;
        frac = f;
        if (W && H) layout(W, H);
        if (!running) drawOnce();
      },
      destroy() {
        running = false;
        cancelAnimationFrame(raf);
        clearInterval(stillTimer);
      },
    };
  }

  const SCENES = { "jarvis-red": jarvis };
  window.BuiltinScenes = {
    has: (id) => id in SCENES,
    create: (id, canvas, opts) => (SCENES[id] ? SCENES[id](canvas, opts) : null),
  };
})();
