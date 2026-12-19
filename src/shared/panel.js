// Felles logikk for alle paneler: topplinje, gjennomsiktighet, alltid øverst,
// størrelse, auto-skjul og lagring av innstillinger.
//
// Bruk i et panel:
//   const panel = await Panel.init("music", { title: "Musikk", onSettingsOpen, extraSettings });

const { invoke } = window.__TAURI__.core;
const { getCurrentWindow } = window.__TAURI__.window;
const { LogicalSize } = window.__TAURI__.dpi;

const svg = (d) => `<svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const ICONS = {
  music: svg('<path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>'),
  chat: svg('<path d="M21 12a8 8 0 0 1-11.6 7.1L4 20l1.1-4.6A8 8 0 1 1 21 12z"/><path d="M9 11h.01M12 11h.01M15 11h.01" stroke-width="2.6"/>'),
  sysmon: svg('<path d="M3 12h4l2-6 4 12 2-6h6"/>'),
  wallpapers: svg('<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 16l5-5 4 4 3-3 6 6"/>'),
  default: svg('<circle cx="12" cy="12" r="4"/>'),
};

const Panel = {
  async init(label, opts = {}) {
    const win = getCurrentWindow();
    const root = document.querySelector(".panel");
    const mainView = document.querySelector("[data-view=main]");
    const settingsView = document.querySelector("[data-view=settings]");
    let s = await invoke("get_panel_settings", { label });
    let sizeBeforeSettings = null;

    // ---- Topplinje ----
    const header = document.querySelector(".panel-header");
    header.setAttribute("data-tauri-drag-region", "");
    const titleEl = header.querySelector(".panel-title");
    titleEl.textContent = opts.title || label;

    header.querySelector("[data-action=close]").addEventListener("click", () => {
      invoke("panel_hide", { label });
    });

    const gear = header.querySelector("[data-action=settings]");
    gear.addEventListener("click", async () => {
      const opening = settingsView.classList.contains("hidden");
      settingsView.classList.toggle("hidden", !opening);
      mainView.classList.toggle("hidden", opening);
      gear.classList.toggle("active", opening);
      // Gjør vinduet større mens innstillingene er åpne, hvis det er lite.
      if (opening) {
        renderSettings();
        // Panelets egne seksjoner (Music source, GitHub, …) blir også sammenleggbare. Bare én gang.
        if (!settingsView.dataset.tabsWrapped) {
          settingsView.dataset.tabsWrapped = "1";
          wrapSettingsTabs(settingsView);
        }
        opts.onSettingsOpen?.();
        const size = await win.innerSize();
        const factor = await win.scaleFactor();
        const cur = size.toLogical(factor);
        if (cur.height < 440 || cur.width < 340) {
          sizeBeforeSettings = { width: cur.width, height: cur.height };
          await win.setSize(new LogicalSize(Math.max(cur.width, 340), Math.max(cur.height, 440)));
        }
      } else if (sizeBeforeSettings) {
        await win.setSize(new LogicalSize(sizeBeforeSettings.width, sizeBeforeSettings.height));
        sizeBeforeSettings = null;
        s = await invoke("get_panel_settings", { label });
      }
    });

    // ---- Gjennomsiktighet og auto-skjul ----
    let hovering = true;
    let hideTimer = null;
    function applyOpacity() {
      const faded = s.auto_hide && !hovering && settingsView.classList.contains("hidden");
      root.style.opacity = (faded ? s.auto_hide_opacity : s.opacity) / 100;
    }
    document.addEventListener("mouseenter", () => {
      hovering = true;
      clearTimeout(hideTimer);
      applyOpacity();
    });
    document.addEventListener("mouseleave", () => {
      clearTimeout(hideTimer);
      hideTimer = setTimeout(() => {
        hovering = false;
        applyOpacity();
      }, (s.auto_hide_delay || 3) * 1000);
    });

    // ---- Sirkel-modus: krymper til en sirkel etter en stund uten mus, åpnes ved hover ----
    const BUBBLE = 60;
    let bubblesOn = await invoke("panel_bubbles_get").catch(() => false);
    let collapsed = false;
    let busy = false;
    let mouseIn = false;
    let awaySince = Date.now();
    const bub = document.createElement("div");
    bub.className = "pbubble";
    bub.innerHTML = `<i class="rim"></i><i class="shine"></i>${ICONS[label] || ICONS.default}`;
    document.body.append(bub);
    bub.addEventListener("mousedown", (e) => {
      if (!collapsed || e.button !== 0 || !e.altKey || window.WLock?.locked) return;
      e.preventDefault();
      e.stopPropagation();
      win.startDragging().catch(() => {});
    });
    async function setCollapsed(on) {
      if (busy || on === collapsed) return;
      busy = true;
      try {
        if (on) {
          document.documentElement.classList.add("collapsed");
          await invoke("panel_collapse", { label, collapse: true, size: BUBBLE });
        } else {
          await invoke("panel_collapse", { label, collapse: false, size: BUBBLE });
          document.documentElement.classList.remove("collapsed");
          awaySince = Date.now();
        }
        collapsed = on;
      } catch (e) {
        document.documentElement.classList.toggle("collapsed", collapsed);
      }
      busy = false;
    }
    const B = opts.bubble || {};
    const modes = B.modes || [["hover", "Hover over it"], ["click", "Click it"]];
    const openMode = () => (modes.some(([k]) => k === s.bubble_open) ? s.bubble_open : B.defaultMode || "hover");
    const hoverOpen = () => collapsed && openMode() === "hover" && setCollapsed(false);
    document.addEventListener("mouseenter", () => { mouseIn = true; hoverOpen(); });
    document.addEventListener("mousemove", () => { if (!mouseIn) { mouseIn = true; hoverOpen(); } });
    bub.addEventListener("click", (e) => {
      if (!collapsed) return;
      if (e.altKey) return;
      const m = openMode();
      if (m === "click" || (m === "ctrl" && e.ctrlKey)) setCollapsed(false);
      else if (m === "ctrl") B.onClick?.(e);
    });
    const bubIcon = bub.innerHTML;
    // Panelet kan vise noe eget i sirkelen (f.eks. temperatur), eller null = ikonet.
    function setBubble(html) {
      const v = html == null ? bubIcon : `<i class="rim"></i><i class="shine"></i><span class="pb-val">${html}</span>`;
      if (bub.dataset.v !== v) { bub.innerHTML = v; bub.dataset.v = v; }
    }
    document.addEventListener("mouseleave", () => { mouseIn = false; awaySince = Date.now(); });
    window.addEventListener("blur", () => { if (!mouseIn) awaySince = Date.now(); });
    setInterval(() => {
      if (!bubblesOn || collapsed || mouseIn || document.hasFocus()) return;
      if (!settingsView.classList.contains("hidden")) return;
      if (Date.now() - awaySince >= Math.max(3, s.bubble_delay || 20) * 1000) setCollapsed(true);
    }, 1000);
    window.__TAURI__.event.listen("panel-bubbles", (e) => {
      bubblesOn = !!e.payload;
      awaySince = Date.now();
      if (!bubblesOn) setCollapsed(false);
      const cb = settingsView.querySelector("[data-bubbles]");
      if (cb) cb.checked = bubblesOn;
    });

    const bubbleShow = () => (B.show?.options.some(([k]) => k === s.bubble_show) ? s.bubble_show : B.show?.default);

    async function save() {
      await invoke("save_panel_settings", { label, panel: s });
    }

    const tabStateKey = `panel-settings-tabs-v1:${label}`;
    function readTabState() {
      try {
        const value = JSON.parse(localStorage.getItem(tabStateKey) || "{}");
        return value && typeof value === "object" && !Array.isArray(value) ? value : {};
      } catch {
        return {};
      }
    }

    function wrapSettingsTabs(box) {
      const saved = readTabState();
      const headings = [...box.querySelectorAll(":scope > h3")];
      for (const heading of headings) {
        const key = heading.textContent.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
        const expanded = typeof saved[key] === "boolean" ? saved[key] : true;
        const section = document.createElement("section");
        section.className = "settings-tab";
        section.dataset.settingsTab = key;
        const toggle = document.createElement("button");
        toggle.type = "button";
        toggle.className = "settings-tab-toggle";
        toggle.setAttribute("aria-expanded", String(expanded));
        toggle.innerHTML = `<span>${heading.textContent}</span><span class="settings-tab-chevron" aria-hidden="true"></span>`;
        const content = document.createElement("div");
        content.className = "settings-tab-content";
        content.hidden = !expanded;
        toggle.setAttribute("aria-controls", `settings-${label}-${key}`);
        content.id = `settings-${label}-${key}`;
        section.append(toggle, content);
        heading.before(section);
        // Start etter overskriften (seksjonen ligger foran den, så section.nextSibling er selve h3-en).
        let next = heading.nextSibling;
        while (next && !(next.nodeType === Node.ELEMENT_NODE && next.matches("h3, section.settings-tab, [data-common-settings]"))) {
          const current = next;
          next = next.nextSibling;
          content.append(current);
        }
        heading.remove();
        toggle.addEventListener("click", () => {
          const open = toggle.getAttribute("aria-expanded") !== "true";
          toggle.setAttribute("aria-expanded", String(open));
          content.hidden = !open;
          try {
            const state = readTabState();
            state[key] = open;
            localStorage.setItem(tabStateKey, JSON.stringify(state));
          } catch {}
        });
      }
    }

    // ---- Felles innstillinger ----
    function renderSettings() {
      const box = settingsView.querySelector("[data-common-settings]");
      box.innerHTML = `
        <div class="row"><label>Lock all widgets and panels (no dragging or resizing)</label><input type="checkbox" data-lock></div>
        <div class="row"><label>Lock automatically while a game is active</label><input type="checkbox" data-autolock></div>
        <h3>Window</h3>
        <div class="row"><label>Opacity</label>
          <input type="range" min="10" max="100" step="5" data-k="opacity"><span class="val" data-v="opacity"></span></div>
        <div class="row"><label>Always on top</label><input type="checkbox" data-k="always_on_top"></div>
        <div class="row"><label>Width</label><input type="number" min="200" max="2000" step="10" data-k="width"></div>
        <div class="row"><label>Height</label><input type="number" min="100" max="2000" step="10" data-k="height"></div>
        <p class="hint">You can also drag the window edge to resize it, and the title bar to move it.</p>
        <h3>Auto-hide</h3>
        <div class="row"><label>Fade out when the mouse is away</label><input type="checkbox" data-k="auto_hide"></div>
        <div class="row"><label>Open toward the screen center (no clipping at edges)</label><input type="checkbox" data-inward></div>
        <div class="row"><label>After (seconds)</label><input type="number" min="1" max="60" data-k="auto_hide_delay"></div>
        <div class="row"><label>Opacity when hidden</label>
          <input type="range" min="0" max="100" step="5" data-k="auto_hide_opacity"><span class="val" data-v="auto_hide_opacity"></span></div>
        <h3>Shrink to circle</h3>
        <div class="row"><label>Shrink panels to a circle when the mouse is away</label><input type="checkbox" data-bubbles></div>
        <div class="row"><label>After (seconds)</label><input type="number" min="3" max="600" data-k="bubble_delay"></div>
        <div class="row"><label>Open this panel by</label><select data-bsel="bubble_open"></select></div>
        ${B.show ? `<div class="row"><label>Show in the circle</label><select data-bsel="bubble_show"></select></div>` : ""}
        <p class="hint">Hover the circle to open the panel again. Shift+Alt+W turns this on or off for all panels.</p>
        <h3>Artex color</h3>
        <div class="accent-row" data-accent></div>
        <div class="row"><label>Follow the wallpaper (shifts color smoothly)</label><input type="checkbox" data-accent-auto></div>
        <p class="hint">Applies to the whole app: the dock, the panels, the wallpaper and the window borders.</p>
        <h3>Startup</h3>
        <div class="row"><label>Start when Windows starts</label><input type="checkbox" data-autostart></div>
      `;
      wrapSettingsTabs(box);
      const sizeNote = sizeBeforeSettings;
      for (const el of box.querySelectorAll("[data-k]")) {
        const k = el.dataset.k;
        if (el.type === "checkbox") el.checked = !!s[k];
        else if ((k === "width" || k === "height") && sizeNote) el.value = Math.round(sizeNote[k]);
        else el.value = Math.round(s[k]);
        const showVal = () => {
          const v = box.querySelector(`[data-v=${k}]`);
          if (v) v.textContent = el.value + " %";
        };
        showVal();
        el.addEventListener(el.type === "range" ? "input" : "change", async () => {
          s[k] = el.type === "checkbox" ? el.checked : Number(el.value);
          showVal();
          if (k === "always_on_top") await win.setAlwaysOnTop(s.always_on_top);
          if (k === "width" || k === "height") {
            // Størrelsen tas i bruk når innstillingene lukkes.
            if (sizeBeforeSettings) sizeBeforeSettings[k] = s[k];
            else await win.setSize(new LogicalSize(s.width, s.height));
          }
          applyOpacity();
          await save();
        });
      }
      for (const sel of box.querySelectorAll("[data-bsel]")) {
        const k = sel.dataset.bsel;
        const list = k === "bubble_open" ? modes : B.show.options;
        sel.innerHTML = list.map(([v, t]) => `<option value="${v}">${t}</option>`).join("");
        sel.value = k === "bubble_open" ? openMode() : bubbleShow();
        sel.addEventListener("change", async () => { s[k] = sel.value; B.onShowChange?.(); await save(); });
      }
      const bcb = box.querySelector("[data-bubbles]");
      bcb.checked = bubblesOn;
      bcb.addEventListener("change", () => invoke("panel_bubbles_set", { on: bcb.checked }));
      const lcb = box.querySelector("[data-lock]");
      const alcb = box.querySelector("[data-autolock]");
      invoke("widgets_lock_get").then((v) => { lcb.checked = !!v.manual; alcb.checked = !!v.auto; }).catch(() => {});
      lcb.addEventListener("change", () => invoke("widgets_lock_set", { manual: lcb.checked }));
      alcb.addEventListener("change", () => invoke("widgets_lock_set", { auto: alcb.checked }));
      const applyLock = (locked) => {
        lcb.checked = !!window.WLock?.manual;
        alcb.checked = !!window.WLock?.auto;
        for (const control of box.querySelectorAll("input, select, button, textarea")) {
          if (control !== lcb && control !== alcb) control.disabled = locked;
        }
      };
      const icb = box.querySelector("[data-inward]");
      invoke("panel_inward_get").then((v) => { icb.checked = !!v; }).catch(() => {});
      icb.addEventListener("change", () => invoke("panel_inward_set", { on: icb.checked }));
      const acc = box.querySelector("[data-accent]");
      if (acc && window.Accent) {
        const autoBox = box.querySelector("[data-accent-auto]");
        const mark = () => {
          for (const b of acc.querySelectorAll("button")) b.classList.toggle("on", !Accent.auto && b.dataset.c === Accent.hex);
          pick.value = Accent.hex;
          autoBox.checked = !!Accent.auto;
        };
        autoBox.addEventListener("change", async () => { await Accent.setAuto(autoBox.checked); mark(); });
        for (const [name, c] of Accent.PRESETS) {
          const b = document.createElement("button");
          b.className = "swatch";
          b.title = name;
          b.dataset.c = c;
          b.style.background = c;
          b.addEventListener("click", async () => { await Accent.set(c); mark(); });
          acc.append(b);
        }
        const pick = document.createElement("input");
        pick.type = "color";
        pick.title = "Pick a custom color";
        pick.addEventListener("input", () => { Accent.set(pick.value); mark(); });
        acc.append(pick);
        mark();
      }
      const auto = box.querySelector("[data-autostart]");
      invoke("plugin:autostart|is_enabled").then((on) => (auto.checked = on)).catch(() => {});
      auto.addEventListener("change", async () => {
        await invoke(auto.checked ? "plugin:autostart|enable" : "plugin:autostart|disable");
      });
      window.WLock?.onChange(applyLock);
    }

    applyOpacity();
    return {
      label,
      win,
      setTitle: (t) => (titleEl.textContent = t),
      isSettingsOpen: () => !settingsView.classList.contains("hidden"),
      isCollapsed: () => collapsed,
      setBubble,
      setBubbleClass: (c, on) => bub.classList.toggle(c, on),
      bubbleShow,
    };
  },
};

window.Panel = Panel;

// Hold inne Ctrl = klikk gjennom panelet (dempes så du ser det).
window.__TAURI__?.event?.listen("ctrl-through", (e) => {
  document.documentElement.classList.toggle("ctrl-through", !!e.payload);
});
