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

  function apply(hex) {
    if (!/^#[0-9a-fA-F]{6}$/.test(hex || "")) hex = "#ff3347";
    const c = hexToHsl(hex);
    A.hex = hex.toLowerCase();
    A.h = c.h;
    // Grå/hvit valgt: lite metning. Ellers full metning (lysheten beholdes per element).
    A.s = Math.min(1, c.s < 0.25 ? c.s : 1);
    const st = document.documentElement.style;
    st.setProperty("--jh", A.h.toFixed(1) + "deg");
    st.setProperty("--js", A.s.toFixed(2));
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
    apply(hex);
    return T?.core.invoke("accent_set", { color: hex });
  };
  T?.event?.listen("accent-changed", (e) => {
    const changed = e.payload !== A.hex;
    apply(e.payload);
    if (changed) window.dispatchEvent(new CustomEvent("accent", { detail: A.hex }));
  });

  A.PRESETS = [
    ["Rød", "#ff3347"], ["Oransje", "#ff8a1f"], ["Gull", "#ffc61a"], ["Grønn", "#2bff88"],
    ["Cyan", "#18d9ff"], ["Blå", "#2f7dff"], ["Lilla", "#a64dff"], ["Rosa", "#ff4fb8"], ["Sølv", "#d8dde6"],
  ];
  window.Accent = A;
})();
