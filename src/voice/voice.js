// «Jarvis»-feltet øverst på skjermen: viser lytting, tenking og resultat.
const { invoke } = window.__TAURI__.core;
const hud = document.getElementById("hud");
const main = document.getElementById("main");
const heard = document.getElementById("heard");

function show(s) {
  if (!s) return;
  hud.dataset.state = s.state || "idle";
  if (s.state !== "idle") {
    main.textContent = s.text || "";
    heard.textContent = s.heard ? "«" + s.heard + "»" : "";
  }
}

window.__TAURI__.event.listen("jarvis-state", (e) => show(e.payload));
invoke("jarvis_status").then(show).catch(() => {});
