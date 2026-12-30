// Window previews above the dock. Rust (modules/dock/preview.rs) works out the layout and lets
// Windows draw the live pictures; this page draws everything around them.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

function place(el, [x, y, w, h]) {
  el.style.cssText = `left:${x}px;top:${y}px;width:${w}px;height:${h}px`;
}

function draw(v) {
  // Where Windows draws a picture the page must be see-through. A minimized window can give an
  // empty picture, so there the background and the icon stay behind it.
  const live = v.cards.filter((c) => c.pic && !c.minimized);
  const hole = ([x, y, w, h]) => `M${x} ${y}h${w}v${h}h${-w}z`;
  $("fill").style.clipPath = `path(evenodd, "${hole([0, 0, v.w, v.h])}${live.map((c) => hole(c.pic)).join("")}")`;
  $("cards").replaceChildren(
    ...v.cards.map((c) => {
      const el = document.createElement("button");
      el.className = "card";
      place(el, c.rect);
      const t = document.createElement("span");
      t.className = "t";
      t.textContent = c.title;
      el.append(t);
      if (!live.includes(c)) {
        const none = document.createElement("span");
        none.className = "none";
        if (v.icon) none.append(Object.assign(new Image(), { src: v.icon, alt: "" }));
        if (c.minimized) none.append("Minimized");
        el.append(none);
      }
      el.addEventListener("click", () => invoke("dock_preview_pick", { hwnd: c.hwnd }));
      return el;
    })
  );
  $("box").classList.remove("off");
}

async function open() {
  const v = await invoke("dock_preview_view");
  if (!v) return;
  draw(v);
  invoke("dock_preview_ready", { gen: v.gen });
}

listen("preview-close", () => {
  $("box").classList.add("off");
  $("cards").replaceChildren();
});
// Listen first, then ask: the first preview is ready before this page has loaded.
listen("preview-open", open).then(open);
