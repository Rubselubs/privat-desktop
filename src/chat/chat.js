// AI-chatten: faner, historikk, valg av leverandør/modell og streaming av svar.
//
// Selve kallene til Groq/Gemini skjer i Rust (src-tauri/src/modules/chat),
// så API-nøklene aldri finnes i dette vinduet.

const { Channel } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const PROVIDER_NAME = { groq: "Groq", gemini: "Gemini", claude: "Claude", openai: "ChatGPT", ollama: "Ollama" };
// Bare disse vises (gratis og raske). Gamle faner med andre leverandører flyttes til Groq.
const ACTIVE = ["groq", "gemini"];
// Brukes hvis modell-lista ikke kan hentes (f.eks. før nøkkelen er lagt inn).
const FALLBACK_MODELS = {
  claude: ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"],
  openai: ["gpt-6.2-sol", "gpt-6.2-astra", "gpt-6-luna"],
  ollama: [],
  // Bare gpt-oss kan søke på nettet hos Groq.
  groq: ["openai/gpt-oss-120b", "openai/gpt-oss-20b"],
  gemini: ["gemini-3.5-flash-lite", "gemini-3.8-flash", "gemini-3.6-flash"],
};
const MODEL_KEY = {
  claude: "claude_model", openai: "openai_model", ollama: "ollama_model",
  groq: "groq_model", gemini: "gemini_model",
};

const el = {
  tabList: $("tabList"), newTab: $("newTab"), provider: $("provider"), model: $("model"),
  refreshModels: $("refreshModels"), messages: $("messages"), input: $("input"),
  send: $("send"), stop: $("stop"),
};

let panel;
let cfg;                       // ChatSettings fra Rust
let data = { version: 1, activeTab: null, tabs: [] };
const modelCache = {};         // provider -> [modell-id]
const running = new Map();     // tabId -> { requestId, reply }
const bodyOf = new WeakMap();  // melding -> HTML-elementet den vises i (lagres ikke)

// ---------------- Lagring ----------------

let saveTimer = null;
function saveSoon() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(saveNow, 700);
}
async function saveNow() {
  clearTimeout(saveTimer);
  try {
    await invoke("chat_history_save", { data });
  } catch (e) {
    console.error("Kunne ikke lagre historikk", e);
  }
}
async function saveCfg() {
  await invoke("save_chat_settings", { chat: cfg });
}

// ---------------- Faner ----------------

const uid = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 7);
const activeTab = () => data.tabs.find((t) => t.id === data.activeTab) || data.tabs[0];

function newTab() {
  const provider = ACTIVE.includes(cfg.provider) ? cfg.provider : "groq";
  const tab = {
    id: uid(),
    title: "Ny samtale",
    provider,
    model: cfg[MODEL_KEY[provider]] || "",
    messages: [],
    created: Date.now(),
  };
  data.tabs.push(tab);
  data.activeTab = tab.id;
  renderAll();
  saveSoon();
  el.input.focus();
}

function closeTab(id) {
  const r = running.get(id);
  if (r) invoke("chat_cancel", { requestId: r.requestId });
  running.delete(id);
  const idx = data.tabs.findIndex((t) => t.id === id);
  if (idx < 0) return;
  data.tabs.splice(idx, 1);
  if (!data.tabs.length) return newTab();
  if (data.activeTab === id) data.activeTab = data.tabs[Math.max(0, idx - 1)].id;
  renderAll();
  saveSoon();
}

function switchTab(id) {
  data.activeTab = id;
  renderAll();
  saveSoon();
  el.input.focus();
}

function renderTabs() {
  el.tabList.innerHTML = "";
  for (const t of data.tabs) {
    const b = document.createElement("div");
    b.className = "tab" + (t.id === data.activeTab ? " active" : "") + (running.has(t.id) ? " busy" : "");
    b.title = `${t.title}\n${PROVIDER_NAME[t.provider] || t.provider} · ${t.model}\nDobbeltklikk for å gi nytt navn`;
    const name = document.createElement("span");
    name.className = "tab-name";
    name.textContent = t.title;
    const x = document.createElement("button");
    x.className = "tab-close";
    x.textContent = "×";
    x.title = "Lukk fanen (samtalen slettes)";
    b.append(name, x);

    b.addEventListener("click", (e) => {
      if (e.target === x) return;
      if (t.id !== data.activeTab) switchTab(t.id);
    });
    b.addEventListener("auxclick", (e) => e.button === 1 && closeTab(t.id));
    b.addEventListener("dblclick", () => renameTab(t, name));
    // Første klikk på × spør, andre klikk sletter (hvis fanen har meldinger).
    x.addEventListener("click", (e) => {
      e.stopPropagation();
      if (!t.messages.length || x.classList.contains("confirm")) return closeTab(t.id);
      x.classList.add("confirm");
      x.textContent = "Slett?";
      setTimeout(() => {
        x.classList.remove("confirm");
        x.textContent = "×";
      }, 3000);
    });
    el.tabList.append(b);
  }
  el.tabList.querySelector(".tab.active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
}

function renameTab(t, nameEl) {
  const inp = document.createElement("input");
  inp.className = "tab-rename";
  inp.value = t.title;
  nameEl.replaceWith(inp);
  inp.focus();
  inp.select();
  const done = (keep) => {
    if (keep && inp.value.trim()) t.title = inp.value.trim().slice(0, 60);
    renderTabs();
    saveSoon();
  };
  inp.addEventListener("keydown", (e) => {
    if (e.key === "Enter") done(true);
    if (e.key === "Escape") done(false);
  });
  inp.addEventListener("blur", () => done(true));
}

// ---------------- Leverandør og modell ----------------

function fillModels(tab) {
  const list = [...(modelCache[tab.provider] || FALLBACK_MODELS[tab.provider] || [])];
  if (tab.model && !list.includes(tab.model)) list.unshift(tab.model);
  el.model.innerHTML = "";
  if (!list.length) {
    const o = new Option("Ingen modeller (legg inn nøkkel under ⚙)", "");
    el.model.append(o);
  }
  for (const id of list) el.model.append(new Option(id, id));
  el.model.value = tab.model || "";
}

async function loadModels(provider, { force = false, quiet = true } = {}) {
  if (modelCache[provider] && !force) return;
  try {
    const list = await invoke("chat_list_models", { provider });
    if (list.length) modelCache[provider] = list;
  } catch (e) {
    if (!quiet) systemNote(String(e));
  }
  const tab = activeTab();
  if (tab && tab.provider === provider) {
    if (!tab.model && modelCache[provider]?.length) {
      tab.model = modelCache[provider][0];
      saveSoon();
    }
    fillModels(tab);
  }
}

el.provider.addEventListener("change", () => {
  const tab = activeTab();
  tab.provider = el.provider.value;
  tab.model = cfg[MODEL_KEY[tab.provider]] || "";
  fillModels(tab);
  loadModels(tab.provider);
  updateTitle();
  renderTabs();
  saveSoon();
});

el.model.addEventListener("change", () => {
  const tab = activeTab();
  tab.model = el.model.value;
  // Husk siste valgte modell som standard for nye faner.
  cfg[MODEL_KEY[tab.provider]] = tab.model;
  saveCfg();
  updateTitle();
  saveSoon();
});

el.refreshModels.addEventListener("click", () => loadModels(activeTab().provider, { force: true, quiet: false }));

// ---------------- Meldinger ----------------

function updateTitle() {
  const t = activeTab();
  panel?.setTitle(t ? `AI-chat · ${PROVIDER_NAME[t.provider] || t.provider}` : "AI-chat");
}

function renderAll() {
  const tab = activeTab();
  if (!tab) return;
  renderTabs();
  el.provider.value = tab.provider;
  fillModels(tab);
  loadModels(tab.provider);
  updateTitle();
  renderMessages();
  updateButtons();
}

function renderMessages() {
  const tab = activeTab();
  el.messages.innerHTML = "";
  if (!tab.messages.length) {
    el.messages.innerHTML = `<div class="empty">
      <div class="empty-icon">✦</div>
      <div>Still et spørsmål til ${Markdown.escape(PROVIDER_NAME[tab.provider] || "AI-en")}.</div>
      <div class="hint">Shift+Enter gir ny linje. Samtalen lagres automatisk.</div></div>`;
    return;
  }
  for (const m of tab.messages) el.messages.append(messageEl(m));
  scrollToBottom(true);
}

function messageEl(m) {
  const wrap = document.createElement("div");
  wrap.className = `msg ${m.role}` + (m.error ? " error" : "");
  const body = document.createElement("div");
  body.className = "msg-body";
  fillBody(body, m);
  wrap.append(body);
  if (m.role === "assistant" && !m.error) {
    const tools = document.createElement("div");
    tools.className = "msg-tools";
    const copy = document.createElement("button");
    copy.textContent = "Kopier";
    copy.addEventListener("click", () => copyText(m.content, copy));
    tools.append(copy);
    for (const t of [m.webNote, m.note]) {
      if (!t) continue;
      const n = document.createElement("span");
      n.className = "msg-note";
      n.textContent = t;
      tools.append(n);
    }
    wrap.append(tools);
    if (m.sources?.length) {
      const src = document.createElement("div");
      src.className = "msg-sources";
      src.append("Kilder: ");
      m.sources.forEach((x, i) => {
        const a = document.createElement("span");
        a.className = "link";
        a.title = x.url;
        let host = x.title;
        try { if (!host || host === x.url) host = new URL(x.url).hostname.replace(/^www\./, ""); } catch {}
        a.textContent = `${i + 1}. ${host}`;
        src.append(a);
      });
      wrap.append(src);
    }
  }
  bodyOf.set(m, body);
  return wrap;
}

function fillBody(body, m) {
  // Tankene (f.eks. gpt-oss på Groq): dempet og sammenslått, åpen mens den tenker.
  const think = m.thinking
    ? `<details class="think"${m.pending && !m.content ? " open" : ""}><summary>${m.pending && !m.content ? "Tenker …" : "Tanker"}</summary><div>${Markdown.escape(m.thinking)}</div></details>`
    : "";
  if (m.role === "user" || m.error) {
    body.textContent = m.content;
  } else if (!m.content && m.pending) {
    body.innerHTML = think + '<span class="typing"><i></i><i></i><i></i></span>';
  } else {
    // Groq sitt nettsøk setter inn merker som 【1†L5-L9】; de fjernes.
    body.innerHTML = think + Markdown.render(m.content.replace(/【[^】]*】/g, "")) + (m.pending ? '<span class="cursor"></span>' : "");
  }
}

function systemNote(text) {
  const n = document.createElement("div");
  n.className = "msg system";
  n.textContent = text;
  el.messages.append(n);
  scrollToBottom(true);
}

function scrollToBottom(force) {
  const m = el.messages;
  const nearBottom = m.scrollHeight - m.scrollTop - m.clientHeight < 80;
  if (force || nearBottom) m.scrollTop = m.scrollHeight;
}

async function copyText(text, btn) {
  try {
    await navigator.clipboard.writeText(text);
    if (btn) {
      const old = btn.textContent;
      btn.textContent = "Kopiert ✓";
      setTimeout(() => (btn.textContent = old), 1200);
    }
  } catch {}
}

el.messages.addEventListener("click", (e) => {
  const b = e.target.closest(".copy-code");
  if (b) copyText(b.closest(".codeblock").querySelector("code").innerText, b);
});

// ---------------- Sende og motta ----------------

function updateButtons() {
  const busy = running.has(data.activeTab);
  el.send.classList.toggle("hidden", busy);
  el.stop.classList.toggle("hidden", !busy);
}

async function send() {
  const tab = activeTab();
  const text = el.input.value.trim();
  if (!text || running.has(tab.id)) return;
  if (!tab.model) {
    systemNote("Velg en modell i lista øverst først.");
    return;
  }

  el.input.value = "";
  autoGrow();
  if (!tab.messages.length) {
    tab.title = text.replace(/\s+/g, " ").slice(0, 32) + (text.length > 32 ? "…" : "");
    el.messages.innerHTML = "";
  }
  const userMsg = { role: "user", content: text, time: Date.now() };
  tab.messages.push(userMsg);
  el.messages.append(messageEl(userMsg));

  // Historikken som sendes: bare vellykkede meldinger, og annenhver bruker/AI.
  const history = [];
  for (const m of tab.messages) {
    if (m.error || !m.content) continue;
    const last = history[history.length - 1];
    if (last && last.role === m.role) last.content += "\n\n" + m.content;
    else history.push({ role: m.role, content: m.content });
  }

  const reply = { role: "assistant", content: "", pending: true, provider: tab.provider, model: tab.model, time: Date.now() };
  tab.messages.push(reply);
  const replyWrap = messageEl(reply);
  el.messages.append(replyWrap);
  scrollToBottom(true);

  const requestId = uid();
  running.set(tab.id, { requestId, reply });
  renderTabs();
  updateButtons();
  saveSoon();

  // Tegn teksten på nytt maks én gang per skjermoppdatering.
  let drawQueued = false;
  const draw = () => {
    if (drawQueued) return;
    drawQueued = true;
    requestAnimationFrame(() => {
      drawQueued = false;
      const body = bodyOf.get(reply);
      if (body?.isConnected) {
        fillBody(body, reply);
        scrollToBottom(false);
      }
    });
  };

  const finish = (ev) => {
    reply.pending = false;
    if (ev.type === "error") {
      if (reply.content) {
        reply.note = "Avbrutt: " + ev.message.split("\n")[0];
      } else {
        reply.error = true;
        reply.content = ev.message;
      }
    } else if (ev.stopReason === "max_tokens") {
      reply.note = "Svaret ble kuttet (for langt).";
    } else if (ev.stopReason === "refusal") {
      reply.note = "AI-en valgte å ikke svare på dette.";
    } else if (ev.stopped) {
      reply.note = "Stoppet.";
    }
    if (!reply.content && !reply.error) {
      reply.content = ev.stopped ? "(stoppet)" : "(tomt svar)";
    }
    running.delete(tab.id);
    if (data.activeTab === tab.id) {
      // Bytt ut meldingen så kopier-knapp og merknad vises.
      const fresh = messageEl(reply);
      if (replyWrap.isConnected) replyWrap.replaceWith(fresh);
      scrollToBottom(false);
      updateButtons();
    }
    renderTabs();
    saveNow();
  };

  const channel = new Channel();
  channel.onmessage = (ev) => {
    if (!running.has(tab.id) || running.get(tab.id).requestId !== requestId) return;
    if (ev.type === "delta") {
      reply.content += ev.text;
      draw();
    } else if (ev.type === "thinking") {
      reply.thinking = (reply.thinking || "") + ev.text;
      draw();
    } else if (ev.type === "sources") {
      reply.sources = ev.items;
    } else if (ev.type === "note") {
      reply.webNote = ev.text;
    } else {
      finish(ev);
    }
  };

  try {
    await invoke("chat_send", {
      requestId,
      provider: tab.provider,
      model: tab.model,
      messages: history,
      onEvent: channel,
    });
  } catch (e) {
    finish({ type: "error", message: String(e) });
  }
}

function stop() {
  const tabId = data.activeTab;
  const r = running.get(tabId);
  if (!r) return;
  invoke("chat_cancel", { requestId: r.requestId });
  const reply = r.reply;
  reply.pending = false;
  reply.note = "Stoppet.";
  if (!reply.content) reply.content = "(stoppet)";
  running.delete(tabId);
  renderMessages();
  renderTabs();
  updateButtons();
  saveNow();
}

el.send.addEventListener("click", send);
el.stop.addEventListener("click", stop);

function autoGrow() {
  el.input.style.height = "auto";
  el.input.style.height = Math.min(el.input.scrollHeight, 160) + "px";
}
el.input.addEventListener("input", autoGrow);
el.input.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && !e.isComposing) {
    const sendIt = cfg.enter_sends ? !e.shiftKey : e.ctrlKey;
    if (sendIt) {
      e.preventDefault();
      send();
    }
  }
});

document.addEventListener("keydown", (e) => {
  if (panel?.isSettingsOpen()) return;
  if (e.key === "Escape" && running.has(data.activeTab)) stop();
  if (e.ctrlKey && e.key.toLowerCase() === "t") {
    e.preventDefault();
    newTab();
  }
  if (e.ctrlKey && e.key.toLowerCase() === "w") {
    e.preventDefault();
    closeTab(data.activeTab);
  }
  if (e.ctrlKey && e.key === "Tab") {
    e.preventDefault();
    const i = data.tabs.findIndex((t) => t.id === data.activeTab);
    const n = data.tabs.length;
    switchTab(data.tabs[(i + (e.shiftKey ? n - 1 : 1)) % n].id);
  }
});

// ---------------- Utseende ----------------

function applyLook() {
  document.documentElement.dataset.theme = cfg.theme || "jarvis";
  document.documentElement.style.setProperty("--chat-font", (cfg.font_size || 14) + "px");
}

// ---------------- Innstillinger ----------------

async function refreshKeyStatus() {
  let st = { groq: false, gemini: false };
  try {
    st = await invoke("chat_key_status");
  } catch {}
  for (const row of document.querySelectorAll(".key-row")) {
    const p = row.dataset.provider;
    const s = row.querySelector("[data-status]");
    s.textContent = st[p] ? "Lagret ✓" : "Ikke lagt inn";
    s.className = "key-status " + (st[p] ? "status-ok" : "");
    row.querySelector("[data-remove]").classList.toggle("hidden", !st[p]);
    row.querySelector("[data-key]").placeholder = st[p] ? "•••••••• (lim inn ny for å bytte)" : p === "groq" ? "gsk_…" : "AIza…";
  }
}

function setupSettings() {
  for (const row of document.querySelectorAll(".key-row")) {
    const p = row.dataset.provider;
    const input = row.querySelector("[data-key]");
    const status = row.querySelector("[data-status]");
    row.querySelector("[data-save]").addEventListener("click", async () => {
      try {
        await invoke("chat_set_key", { provider: p, key: input.value });
        input.value = "";
        await refreshKeyStatus();
        delete modelCache[p];
        loadModels(p);
      } catch (e) {
        status.textContent = String(e);
        status.className = "key-status status-err";
      }
    });
    input.addEventListener("keydown", (e) => e.key === "Enter" && row.querySelector("[data-save]").click());
    row.querySelector("[data-remove]").addEventListener("click", async () => {
      await invoke("chat_delete_key", { provider: p }).catch(() => {});
      refreshKeyStatus();
    });
  }

  const bind = (id, key, { type = "value", after } = {}) => {
    const input = $(id);
    const ev = input.type === "range" || input.tagName === "TEXTAREA" ? "input" : "change";
    input.addEventListener(ev, () => {
      cfg[key] = type === "number" ? Number(input.value) : type === "bool" ? input.checked : input.value;
      after?.();
      clearTimeout(input._t);
      input._t = setTimeout(saveCfg, 300);
    });
  };
  bind("defaultProvider", "provider");
  bind("enterSends", "enter_sends", { type: "bool" });
  bind("voiceAutosend", "voice_autosend", { type: "bool" });
  invoke("jarvis_get").then((j) => ($("jarvisOn").checked = j.enabled)).catch(() => {});
  $("jarvisOn").addEventListener("change", () => invoke("jarvis_set_enabled", { on: $("jarvisOn").checked }).catch(() => {}));
  bind("systemPrompt", "system_prompt");
  bind("theme", "theme", { after: applyLook });
  bind("fontSize", "font_size", {
    type: "number",
    after: () => {
      $("fontSizeVal").textContent = cfg.font_size + " px";
      applyLook();
    },
  });

  // "Slett alle" krever to klikk.
  const clear = $("clearAll");
  clear.addEventListener("click", () => {
    if (!clear.classList.contains("confirm")) {
      clear.classList.add("confirm");
      clear.textContent = "Sikker? Klikk igjen";
      setTimeout(() => {
        clear.classList.remove("confirm");
        clear.textContent = "Slett alle";
      }, 3000);
      return;
    }
    for (const r of running.values()) invoke("chat_cancel", { requestId: r.requestId });
    running.clear();
    data.tabs = [];
    clear.classList.remove("confirm");
    clear.textContent = "Slettet ✓";
    newTab();
    saveNow();
  });
}

function onSettingsOpen() {
  $("defaultProvider").value = cfg.provider;
  $("enterSends").checked = !!cfg.enter_sends;
  $("voiceAutosend").checked = cfg.voice_autosend !== false;
  $("systemPrompt").value = cfg.system_prompt;
  $("theme").value = cfg.theme || "jarvis";
  $("fontSize").value = cfg.font_size;
  $("fontSizeVal").textContent = cfg.font_size + " px";
  refreshKeyStatus();
}

// ---------------- Oppstart ----------------

(async () => {
  cfg = await invoke("get_chat_settings");
  if (!ACTIVE.includes(cfg.provider)) {
    cfg.provider = "groq";
    saveCfg();
  }
  applyLook();
  panel = await Panel.init("chat", { title: "AI-chat", onSettingsOpen });
  setupSettings();

  const saved = await invoke("chat_history_load").catch(() => null);
  if (saved && Array.isArray(saved.tabs) && saved.tabs.length) {
    data = saved;
    // Svar som var i gang da appen ble lukket.
    for (const t of data.tabs) {
      for (const m of t.messages) {
        if (m.pending) {
          m.pending = false;
          if (!m.content) m.content = "(avbrutt)";
        }
      }
    }
  }
  for (const t of data.tabs) {
    if (!ACTIVE.includes(t.provider)) {
      t.provider = "groq";
      t.model = cfg.groq_model || FALLBACK_MODELS.groq[0];
    }
  }
  if (!data.tabs.length) newTab();
  else renderAll();

  // Lagre før vinduet lastes på nytt / lukkes.
  window.addEventListener("beforeunload", () => invoke("chat_history_save", { data }));
  el.input.focus();
})();

// ---------------- Tale-input (Groq Whisper) ----------------
// Klikk 🎤 = start/stopp. Ctrl+Alt+V (hold inne) = snakk, slipp = ferdig.
// Lyden tas opp her i vinduet og sendes til Rust, som spør Groq.

const mic = { rec: null, stream: null, chunks: [], busy: false, cancel: false, started: 0 };
const micBtn = $("mic");

function micState(state) {
  micBtn.classList.toggle("recording", state === "rec");
  micBtn.classList.toggle("working", state === "work");
  micBtn.title =
    state === "rec" ? "Lytter … klikk for å stoppe (Esc avbryter)"
    : state === "work" ? "Gjør tale om til tekst …"
    : "Snakk (klikk for å starte og stoppe, eller hold Ctrl+Alt+V)";
}

async function micStart() {
  if (mic.rec || mic.busy) return;
  try {
    mic.stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true } });
  } catch (e) {
    systemNote("Fikk ikke tilgang til mikrofonen. Sjekk Windows-innstillinger → Personvern → Mikrofon.");
    return;
  }
  const type = ["audio/webm;codecs=opus", "audio/webm", "audio/ogg;codecs=opus"].find((t) => MediaRecorder.isTypeSupported(t)) || "";
  mic.chunks = [];
  mic.cancel = false;
  mic.started = Date.now();
  mic.rec = new MediaRecorder(mic.stream, type ? { mimeType: type } : undefined);
  mic.rec.ondataavailable = (e) => e.data.size && mic.chunks.push(e.data);
  mic.rec.onstop = micDone;
  mic.rec.start(250);
  micState("rec");
}

function micStop(cancel = false) {
  if (!mic.rec) return;
  mic.cancel = cancel;
  mic.rec.stop();
}

async function micDone() {
  const mime = mic.rec?.mimeType || "audio/webm";
  mic.rec = null;
  mic.stream?.getTracks().forEach((t) => t.stop());
  mic.stream = null;
  const short = Date.now() - mic.started < 400;
  if (mic.cancel || short || !mic.chunks.length) return micState("idle");
  mic.busy = true;
  micState("work");
  try {
    const buf = new Uint8Array(await new Blob(mic.chunks, { type: mime }).arrayBuffer());
    let bin = "";
    for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
    const text = await invoke("chat_transcribe", { audio: btoa(bin), mime });
    if (text) {
      const cur = el.input.value.trim();
      el.input.value = cur ? cur + " " + text : text;
      autoGrow();
      if (cfg.voice_autosend !== false) send();
      else el.input.focus();
    }
  } catch (e) {
    systemNote(String(e));
  } finally {
    mic.busy = false;
    micState("idle");
  }
}

micBtn.addEventListener("click", () => (mic.rec ? micStop() : micStart()));
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && mic.rec) micStop(true);
});
window.__TAURI__.event.listen("voice", (e) => {
  if (e.payload === "start") micStart();
  else if (e.payload === "stop") {
    // Hvis knappen slippes før mikrofonen er klar, stopp så snart den er det.
    if (mic.rec) micStop();
    else setTimeout(() => mic.rec && micStop(), 600);
  }
});

// «Jarvis, …»-spørsmål: legg det i feltet og send.
window.__TAURI__.event.listen("chat-ask", (e) => {
  if (!e.payload) return;
  el.input.value = String(e.payload);
  autoGrow();
  send();
});

// Lenker (i svar og under «Kilder») åpnes i nettleseren din.
document.addEventListener("click", (e) => {
  const a = e.target.closest(".link[title^='http']");
  if (a) invoke("chat_open_url", { url: a.title }).catch(() => {});
});
