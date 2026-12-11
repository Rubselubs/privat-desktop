// Jarvis-farge: hele appen er tegnet i rødt, og fargen byttes ved å vri på fargetonen.
// CSS bruker --jh (fargetone) og --js (metning, 1 = full). Lerret (bakgrunnen)
// bruker Accent.shift(r, g, b) for å gjøre om de røde fargene.
(function () {
  const BASE_H = 354; // fargetonen til den opprinnelige røde (#ff3347)
  const A = { hex: "#ff3347", h: BASE_H, s: 1 };

  function hexToHsl(hex) {
    const v = hex.replace("#", "");
    const r = parseInt(v.slice(0, 2), 16) / 255, g = parseInt(v.slice(2, 4), 16) / 255, b = parseInt(v.slice(4, 6), 16) / 255;
    const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2;
    let h = 0, s = 0;
    if (max !== min) {
      const d = max - min;
      s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
      h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
      h *= 60;
    }
    return { h, s, l };
  }
  function hslToRgb(h, s, l) {
    h = ((h % 360) + 360) % 360 / 360;
    if (!s) return [l, l, l].map((x) => Math.round(x * 255));
    const q = l < 0.5 ? l * (1 + s) : l + s - l * s, p = 2 * l - q;
    const f = (t) => {
      t = (t + 1) % 1;
      return t < 1 / 6 ? p + (q - p) * 6 * t : t < 1 / 2 ? q : t < 2 / 3 ? p + (q - p) * (2 / 3 - t) * 6 : p;
    };
    return [f(h + 1 / 3), f(h), f(h - 1 / 3)].map((x) => Math.round(x * 255));
  }

  A.ver = 0;
  function setVars() {
    const st = document.documentElement.style;
    st.setProperty("--jh", A.h.toFixed(1) + "deg");
    st.setProperty("--js", A.s.toFixed(2));
    A.ver++;
  }
  function target(hex) {
    if (!/^#[0-9a-fA-F]{6}$/.test(hex || "")) hex = "#ff3347";
    const c = hexToHsl(hex);
    // Grå/hvit valgt: lite metning. Ellers full metning (lysheten beholdes per element).
    return { hex: hex.toLowerCase(), h: c.h, s: Math.min(1, c.s < 0.25 ? c.s : 1) };
  }
  function apply(hex) {
    const t = target(hex);
    A.hex = t.hex;
    A.h = t.h;
    A.s = t.s;
    setVars();
  }
  // Myk overgang til ny farge (korteste vei rundt fargehjulet).
  let anim = 0;
  function animateTo(hex, ms = 1800) {
    const t = target(hex);
    const h0 = A.h, s0 = A.s;
    const dh = ((t.h - h0 + 540) % 360) - 180;
    const t0 = performance.now();
    A.hex = t.hex;
    cancelAnimationFrame(anim);
    const step = (now) => {
      const k = Math.min(1, (now - t0) / ms);
      const e = k < 0.5 ? 2 * k * k : 1 - (-2 * k + 2) ** 2 / 2;
      A.h = (h0 + dh * e + 360) % 360;
      A.s = s0 + (t.s - s0) * e;
      setVars();
      if (k < 1) anim = requestAnimationFrame(step);
      else window.dispatchEvent(new CustomEvent("accent-done", { detail: A.hex }));
    };
    anim = requestAnimationFrame(step);
  }

  /** Gjør om en rød farge (r, g, b) til samme farge i valgt Jarvis-farge. Gir "r, g, b". */
  A.shift = (r, g, b) => {
    const c = hexToHsl("#" + [r, g, b].map((x) => x.toString(16).padStart(2, "0")).join(""));
    if (c.s < 0.15) return `${r}, ${g}, ${b}`;
    return hslToRgb(A.h + (c.h - BASE_H), c.s * A.s, c.l).join(", ");
  };

  const T = window.__TAURI__;
  A.ready = T
    ? T.core.invoke("accent_get").then(apply).catch(() => {})
    : Promise.resolve();
  A.set = (hex) => {
    A.auto = false;
    animateTo(hex, 600);
    return T?.core.invoke("accent_set", { color: hex });
  };
  A.auto = false;
  T?.core.invoke("accent_auto_get").then((v) => (A.auto = !!v)).catch(() => {});
  A.setAuto = (on) => {
    A.auto = on;
    return T?.core.invoke("accent_auto_set", { on });
  };
  T?.event?.listen("accent-changed", (e) => {
    if (e.payload !== A.hex) {
      // Følger bakgrunnen: like rask som bildeovergangen (0,8 s), så de går i takt.
      animateTo(e.payload, A.auto ? 900 : 1800);
      window.dispatchEvent(new CustomEvent("accent", { detail: e.payload }));
    }
  });
  T?.event?.listen("accent-auto", (e) => (A.auto = !!e.payload));

  A.PRESETS = [
    ["Red", "#ff3347"], ["Orange", "#ff8a1f"], ["Gold", "#ffc61a"], ["Green", "#2bff88"],
    ["Cyan", "#18d9ff"], ["Blue", "#2f7dff"], ["Purple", "#a64dff"], ["Pink", "#ff4fb8"], ["Silver", "#d8dde6"],
  ];
  window.Accent = A;
})();
