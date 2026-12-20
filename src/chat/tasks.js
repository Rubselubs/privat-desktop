// Oppgave-panelet (erstatter AI-chatten fra 0.15).
// Skriv/si en endring → hjernen (Gemini gratis som standard) lager en issue → Copilot/Codex
// lager en PR → du ser CI og review her → Merge → Publish update (GitHub Actions bygger).
// Ingenting her bruker Claude-abonnementet.

// invoke kommer fra shared/panel.js.
const $ = (id) => document.getElementById(id);
const esc = (s) => window.Markdown.escape(String(s ?? ""));

let panel;
let cfg = {};
let mode = "task";
let busy = false;

// ---------------- Hjelpere ----------------

function note(text, kind = "") {
  const n = $("note");
  n.textContent = text || "";
  n.className = "note " + kind + (text ? "" : " hidden");
}

async function run(label, fn) {
  if (busy) return;
  busy = true;
  note(label, "work");
  try {
    const msg = await fn();
    note(msg || "");
  } catch (e) {
    note(String(e), "err");
  } finally {
    busy = false;
  }
}

function openUrl(url) {
  if (url) invoke("chat_open_url", { url }).catch(() => {});
}

function ago(iso) {
  const s = (Date.now() - new Date(iso).getTime()) / 1000;
  if (!isFinite(s)) return "";
  if (s < 90) return "now";
  if (s < 3600) return Math.round(s / 60) + " min";
  if (s < 86400) return Math.round(s / 3600) + " h";
  return Math.round(s / 86400) + " d";
}

async function saveCfg() {
  await invoke("save_chat_settings", { chat: cfg }).catch(() => {});
}

// ---------------- Skrive oppgave / spørre ----------------

function autoGrow() {
  const i = $("input");
  i.style.height = "auto";
  i.style.height = Math.min(i.scrollHeight, 140) + "px";
}

function setMode(m) {
  mode = m;
  for (const b of document.querySelectorAll("#mode button")) b.classList.toggle("on", b.dataset.m === m);
  $("agent").classList.toggle("hidden", m !== "task");
  $("input").placeholder = m === "task" ? "Describe a change to the app …" : "Ask anything …";
}

async function send() {
  const text = $("input").value.trim();
  if (!text || busy) return;
  if (mode === "ask") return ask(text);
  await run("Writing the task …", async () => {
    const d = await invoke("dispatch_plan", { text });
    $("draftTitle").value = d.title;
    $("draftBody").value = d.body;
    $("draftBrain").textContent = "· check it, then send";
    $("draft").classList.remove("hidden");
    $("input").value = "";
    autoGrow();
    return "";
  });
}

async function ask(text) {
  const box = $("answer");
  await run("Thinking …", async () => {
    const a = await invoke("dispatch_ask", { text });
    box.innerHTML = `<div class="card-h">${esc(text)}<button class="x" title="Close">×</button></div><div class="md">${window.Markdown.render(a)}</div>`;
    box.classList.remove("hidden");
    box.querySelector(".x").onclick = () => box.classList.add("hidden");
    $("input").value = "";
    autoGrow();
    return "";
  });
}

async function sendDraft() {
  const title = $("draftTitle").value.trim();
  const body = $("draftBody").value.trim();
  if (!title) return note("The task needs a title.", "err");
  const agent = $("agent").value;
  await run("Creating the task …", async () => {
    const r = await invoke("dispatch_create", { title, body, agent });
    $("draft").classList.add("hidden");
    if (agent === "codex") {
      // Codex (ChatGPT Free) jobber i skrivebordsappen på en kopi av repoet: kopier oppgaven og åpne appen.
      const prompt = codexPrompt(r.number, title, body);
      // Codex CLI installert og logget inn? Da jobber den i bakgrunnen uten at du gjør noe.
      if (await invoke("dispatch_codex_run", { prompt, task: r.number })) {
        return `Task #${r.number} created. Codex is working on it in the background; it gets merged and published by itself when the checks pass.`;
      }
      await copy(prompt);
      setTimeout(refresh, 1500);
      return `Task #${r.number} created and the prompt is copied. Codex CLI wasn't found, so nothing was started. Run Codex-oppsett once, or paste the prompt into Codex yourself.`;
    }
    setTimeout(refresh, 4000);
    return r.note || `Issue #${r.number} created.`;
  });
}

// Kopier via Rust (nettleser-API-et feilet stille i panelet), med nettleser som reserve.
async function copy(text) {
  try {
    await invoke("dispatch_copy", { text });
  } catch {
    await navigator.clipboard.writeText(text).catch(() => {});
  }
}

function codexPrompt(n, title, body) {
  return `${title}

${body}

How to deliver:
- Follow AGENTS.md in the repo. Work in this folder on the current branch.
- Only edit files. Do NOT run git commands that change anything (no branch, commit, push or pull) and don't ask for permission to: Artex saves your changes as branch codex/task-${n}, pushes them and opens the pull request by itself a few minutes after you stop.
- If you can, run node --check on JavaScript files you changed. Skip cargo check if it needs permission; GitHub runs it.
- Don't bump the version and don't publish.
- When you finish, say in one line what you changed.`;
}

// ---------------- Listen ----------------

const CHECK = {
  success: ["ok", "CI passed"],
  failure: ["bad", "CI failed"],
  pending: ["wait", "CI running"],
  none: ["", "no CI yet"],
};

// Status per oppgave, lett å lese: Working / PR open / Failed / Merged / Publishing / Published.
const STAGE = {
  working: ["wait", "Working"],
  pr_open: ["wait", "PR open"],
  failed: ["bad", "Failed"],
  stalled: ["", "Stalled"],
  merged: ["wait", "Merged, publish pending"],
  publishing: ["wait", "Publishing …"],
  published: ["ok", "Published"],
  publish_failed: ["bad", "Publish failed"],
};

function stageBadge(it) {
  const [cls, label] = STAGE[it.stage] || ["", ""];
  if (!label) return "";
  const ver = it.stage === "published" && it.version ? ` · live in v${esc(it.version)}` : "";
  const why = it.reason ? ` · ${esc(it.reason)}` : "";
  return `<span class="badge ${cls}">${label}${ver}</span>${why ? `<span class="muted">${why}</span>` : ""}`;
}

// Pling + banner når en oppgave går fra merget/publiseres til publisert.
let prevStage = null;
function chime() {
  try {
    const ctx = new (window.AudioContext || window.webkitAudioContext)();
    [880, 1318].forEach((f, i) => {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.frequency.value = f;
      g.gain.setValueAtTime(0.0001, ctx.currentTime + i * 0.18);
      g.gain.exponentialRampToValueAtTime(0.15, ctx.currentTime + i * 0.18 + 0.03);
      g.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + i * 0.18 + 0.4);
      o.connect(g).connect(ctx.destination);
      o.start(ctx.currentTime + i * 0.18);
      o.stop(ctx.currentTime + i * 0.18 + 0.45);
    });
    setTimeout(() => ctx.close().catch(() => {}), 1200);
  } catch {}
}

function watchStages(items) {
  const cur = {};
  for (const it of items) if (it.kind !== "branch") cur[it.number] = it.stage;
  if (prevStage) {
    const done = items.filter((it) => it.kind === "done" && it.stage === "published" && prevStage[it.number] && prevStage[it.number] !== "published");
    const bad = items.filter((it) => (it.stage === "publish_failed" || (it.kind === "issue" && it.stage === "failed")) && prevStage[it.number] && prevStage[it.number] !== "publish_failed");
    if (done.length) {
      chime();
      note(`✓ Live now: ${done.map((d) => d.title).join(", ")}${done[0].version ? " (v" + done[0].version + ")" : ""}. Restart the app if it hasn't updated yet.`);
    } else if (bad.length) {
      note(`Failed: ${bad.map((d) => d.title + (d.reason ? " (" + d.reason + ")" : "")).join(", ")}`, "err");
    }
  }
  prevStage = cur;
}

async function refresh() {
  const list = $("list");
  let items;
  try {
    items = await invoke("dispatch_list");
  } catch (e) {
    list.innerHTML = `<div class="empty-s">${esc(e)}</div>`;
    schedule([]);
    return;
  }
  if (!items.length) {
    list.innerHTML = `<div class="empty-s">Nothing open. Type a change below to start.</div>`;
  } else {
    window.__items = items;
    list.innerHTML = items.map(row).join("");
    watchStages(items);
  }
  schedule(items);
  pubStatus();
  invoke("dispatch_auto", { run: false }).then((m) => ($("autoState").textContent = m || "")).catch(() => {});
}

// Raskere oppdatering (30 s) mens noe pågår, ellers hvert 90. sekund.
let timer = null;
function schedule(items) {
  clearTimeout(timer);
  const active = (items || []).some((i) => ["working", "pr_open", "merged", "publishing"].includes(i.stage));
  timer = setTimeout(() => {
    if (!document.hidden && !busy) refresh();
    else schedule(items);
  }, active ? 30_000 : 90_000);
}

function row(it) {
  if (it.kind === "done") {
    return `<div class="item done" data-n="${it.number}" data-kind="done">
      <div class="it-top"><span class="tag pr">PR #${it.number}</span><a class="ttl" data-url="${esc(it.url)}">${esc(it.title)}</a><span class="muted">${ago(it.updated)}</span></div>
      <div class="small">${stageBadge(it)}</div>
    </div>`;
  }
  if (it.kind === "branch") {
    return `<div class="item" data-n="0" data-kind="branch" data-branch="${esc(it.state)}">
      <div class="it-top"><span class="tag pr">Codex</span><a class="ttl" data-url="${esc(it.url)}">${esc(it.title)}</a><span class="muted">${ago(it.updated)}</span></div>
      <div class="small"><span class="badge wait">Working</span> <span class="muted">Pushed ${esc(it.state)}, no PR yet</span></div>
      <div class="acts"><button data-a="open_pr" class="hot">Open PR</button></div>
    </div>`;
  }
  if (it.kind === "issue") {
    const who = it.reverted ? "undone, needs a new try" : it.author ? `assigned: ${esc(it.author)}` : "not assigned";
    return `<div class="item" data-n="${it.number}" data-kind="issue">
      <div class="it-top"><span class="tag">Task #${it.number}</span><a class="ttl" data-url="${esc(it.url)}">${esc(it.title)}</a><span class="muted">${ago(it.updated)}</span></div>
      <div class="small">${it.reason ? stageBadge(it) : `<span class="badge wait">${it.reverted ? "Undone" : "Working"}</span> <span class="muted">${who} · waiting for a PR</span>`}</div>
      <div class="acts"><button data-a="retry" class="${it.reverted ? "hot" : ""}" title="Give this task to Codex (again)">Send to Codex</button><button data-a="close_issue" class="sec">Close</button></div>
    </div>`;
  }
  const [cls, label] = CHECK[it.checks] || CHECK.none;
  const draft = it.state === "draft";
  return `<div class="item" data-n="${it.number}" data-kind="pr" data-author="${esc(it.author)}">
    <div class="it-top"><span class="tag pr">PR #${it.number}</span><a class="ttl" data-url="${esc(it.url)}">${esc(it.title)}</a><span class="muted">${ago(it.updated)}</span></div>
    <div class="small">${stageBadge(it)} <span class="dot ${cls}"></span>${label} · ${it.reviews} review${it.reviews === 1 ? "" : "s"} · ${draft ? "draft (agent working)" : "ready"} · ${esc(it.author)}</div>
    <div class="acts">
      <button data-a="ai_review" title="Free review with the brain">AI review</button>
      <button data-a="fix" title="Tell the agent what to change">Ask for fix</button>
      ${draft ? `<button data-a="ready">Ready</button>` : `<button data-a="merge" class="hot">Merge</button>`}
      <button data-a="claude" class="sec" title="Only for hard problems: copies a prompt and opens Claude">Claude…</button>
      <button data-a="close" class="sec">Close</button>
    </div>
    <div class="fixbox hidden"><textarea rows="2" placeholder="What should be changed?"></textarea><button data-a="fix_send" class="btn">Send</button></div>
    <div class="review hidden"></div>
  </div>`;
}

$("list").addEventListener("click", async (e) => {
  const link = e.target.closest("[data-url]");
  if (link) return openUrl(link.dataset.url);
  const b = e.target.closest("button[data-a]");
  if (!b) return;
  const item = b.closest(".item");
  const n = Number(item.dataset.n);
  const a = b.dataset.a;
  if (a === "retry") {
    const it = (window.__items || []).find((x) => x.kind === "issue" && x.number === n);
    if (!it) return;
    const extra = it.reverted ? "\n\nThe previous attempt was undone because it broke something (see the task's comments). Do it differently this time." : "";
    const prompt = codexPrompt(n, it.title, it.body + extra);
    return run("Sending to Codex …", async () => {
      if (await invoke("dispatch_codex_run", { prompt, task: n })) return `Codex is working on task #${n} in the background.`;
      await copy(prompt);
      const m = await invoke("dispatch_open_codex").catch((e) => String(e));
      return `Task #${n} copied. ${m} Paste it into Codex.`;
    });
  }
  if (a === "open_pr") {
    return run("Opening the PR …", async () => {
      const m = await invoke("dispatch_open_pr", { branch: item.dataset.branch });
      setTimeout(refresh, 1500);
      return m;
    });
  }
  if (a === "fix") {
    item.querySelector(".fixbox").classList.toggle("hidden");
    item.querySelector(".fixbox textarea").focus();
    return;
  }
  if (a === "fix_send") {
    const ta = item.querySelector(".fixbox textarea");
    if (!/copilot/i.test(item.dataset.author || "")) {
      // Codex: kopier beskjeden og åpne appen (Codex Free har ingen GitHub-kommentarer).
      const url = item.querySelector("[data-url]").dataset.url;
      const sw = await invoke("dispatch_auto_checkout", { number: n }).catch((e) => String(e));
      const text = `Fix this in pull request #${n} (${url}). The folder is already on its branch. Only edit files; don't run git commands that change anything. Artex commits and pushes your changes by itself:\n\n${ta.value.trim()}`;
      ta.value = "";
      item.querySelector(".fixbox").classList.add("hidden");
      let started;
      try {
        started = await invoke("dispatch_codex_run", { prompt: text });
      } catch (e) {
        return note(`Codex could not start: ${e}`, "err");
      }
      if (started) return note(`${sw ? sw + " " : ""}Codex is fixing it in the background.`);
      await copy(text);
      item.querySelector(".fixbox").classList.add("hidden");
      return note(`${sw ? sw + " " : ""}Fix request copied. Codex CLI wasn't found, so I didn't open anything. Paste it into Codex yourself.`);
    }
    return run("Sending …", async () => {
      const m = await invoke("dispatch_pr", { number: n, action: "fix", text: ta.value });
      ta.value = "";
      item.querySelector(".fixbox").classList.add("hidden");
      return m;
    });
  }
  if (a === "ai_review") {
    const box = item.querySelector(".review");
    return run("Reviewing the PR …", async () => {
      const r = await invoke("dispatch_ai_review", { number: n });
      box.innerHTML = window.Markdown.render(r);
      box.classList.remove("hidden");
      // «Ask the agent: …» kan sendes rett til Copilot.
      const m = r.match(/Ask the agent:\s*(.+)/i);
      if (m) {
        item.querySelector(".fixbox").classList.remove("hidden");
        item.querySelector(".fixbox textarea").value = m[1].trim();
      }
      return "";
    });
  }
  if (a === "claude") {
    const url = item.querySelector("[data-url]").dataset.url;
    const title = item.querySelector("[data-url]").textContent;
    const prompt = `Take over this task: ${url} (${title}). I'm not happy with the result. Check it out, fix it on the same branch, follow AGENTS.md, and tell me when it's ready to merge. Don't publish without asking me.`;
    await copy(prompt);
    return note("Copied. Paste it in your Claude project chat and Claude takes over this PR. Uses your Claude plan, so keep it for hard problems.");
  }
  run("Working …", async () => {
    const m = await invoke("dispatch_pr", { number: n, action: a, text: "" });
    setTimeout(refresh, 1500);
    return m;
  });
});

// ---------------- Publisering ----------------

async function pubStatus() {
  try {
    const r = await invoke("dispatch_publish_status");
    const s = $("pubState");
    if (!r) return (s.textContent = "");
    const st =
      r.status !== "completed" ? "publishing …" : r.conclusion === "success" ? "last publish OK" : "last publish failed";
    s.textContent = `· ${st} (${ago(r.created)})`;
    s.dataset.url = r.url;
  } catch {}
}

$("pubState").addEventListener("click", (e) => openUrl(e.currentTarget.dataset.url));

$("publish").addEventListener("click", () => {
  run("Starting publish …", async () => {
    const m = await invoke("dispatch_publish", { notes: $("pubNotes").value });
    $("pubNotes").value = "";
    setTimeout(pubStatus, 4000);
    return m;
  });
});

// «Undo last update»: angre den nyeste endringen og publiser uten den. Teksten i feltet = hva som var galt.
$("undo").addEventListener("click", () => {
  run("Undoing the last change …", async () => {
    const m = await invoke("dispatch_undo", { reason: $("pubNotes").value });
    $("pubNotes").value = "";
    setTimeout(refresh, 20000);
    return m;
  });
});

// ---------------- Diktering (knappen ved feltet) ----------------

const mic = { rec: null, chunks: [], busy: false };

async function micToggle() {
  if (mic.busy) return;
  if (mic.rec) return mic.rec.stop();
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    const rec = new MediaRecorder(stream, { mimeType: "audio/webm" });
    mic.chunks = [];
    rec.ondataavailable = (e) => e.data.size && mic.chunks.push(e.data);
    rec.onstop = async () => {
      stream.getTracks().forEach((t) => t.stop());
      mic.rec = null;
      $("mic").classList.remove("recording");
      mic.busy = true;
      $("mic").classList.add("working");
      try {
        const buf = new Uint8Array(await new Blob(mic.chunks, { type: "audio/webm" }).arrayBuffer());
        let bin = "";
        for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
        const text = await invoke("chat_transcribe", { audio: btoa(bin), mime: "audio/webm" });
        if (text) {
          const cur = $("input").value.trim();
          $("input").value = cur ? cur + " " + text : text;
          autoGrow();
          $("input").focus();
        }
      } catch (e) {
        note(String(e), "err");
      } finally {
        mic.busy = false;
        $("mic").classList.remove("working");
      }
    };
    rec.start();
    mic.rec = rec;
    $("mic").classList.add("recording");
  } catch (e) {
    note("Microphone: " + e, "err");
  }
}

// ---------------- Innstillinger ----------------

const PLACE = { github: "github_pat_…", gemini: "AIza…", openai: "sk-…", claude: "sk-ant-…", groq: "gsk_…" };

async function refreshKeys() {
  let st = {};
  try {
    st = await invoke("chat_key_status");
  } catch {}
  for (const r of document.querySelectorAll(".key-row")) {
    const p = r.dataset.provider;
    const s = r.querySelector("[data-status]");
    s.textContent = st[p] ? "Saved ✓" : "Not added";
    s.className = "key-status " + (st[p] ? "status-ok" : "");
    r.querySelector("[data-remove]").classList.toggle("hidden", !st[p]);
    r.querySelector("[data-key]").placeholder = st[p] ? "•••••••• (paste a new one to replace)" : PLACE[p] || "";
  }
  return st;
}

function setupSettings() {
  for (const r of document.querySelectorAll(".key-row")) {
    const p = r.dataset.provider;
    const input = r.querySelector("[data-key]");
    const status = r.querySelector("[data-status]");
    r.querySelector("[data-save]").addEventListener("click", async () => {
      try {
        await invoke("chat_set_key", { provider: p, key: input.value });
        input.value = "";
        await refreshKeys();
        if (p === "github") refresh();
      } catch (e) {
        status.textContent = String(e);
        status.className = "key-status status-err";
      }
    });
    input.addEventListener("keydown", (e) => e.key === "Enter" && r.querySelector("[data-save]").click());
    r.querySelector("[data-remove]").addEventListener("click", async () => {
      await invoke("chat_delete_key", { provider: p }).catch(() => {});
      refreshKeys();
    });
  }
  const bind = (id, key) =>
    $(id).addEventListener("change", () => {
      cfg[key] = $(id).value.trim();
      saveCfg();
    });
  bind("repo", "repo");
  bind("repoDir", "repo_dir");
  bind("brain", "brain");
  bind("brainModel", "brain_model");
  bind("stt", "stt");
  $("agent").addEventListener("change", () => {
    cfg.agent = $("agent").value;
    saveCfg();
  });
  invoke("jarvis_get").then((j) => ($("jarvisOn").checked = j.enabled)).catch(() => {});
  $("jarvisOn").addEventListener("change", () => invoke("jarvis_set_enabled", { on: $("jarvisOn").checked }).catch(() => {}));
}

function onSettingsOpen() {
  $("repo").value = cfg.repo || "Rubselubs/privat-desktop";
  $("repoDir").value = cfg.repo_dir || "";
  $("brain").value = cfg.brain || "gemini";
  $("brainModel").value = cfg.brain_model || "";
  $("stt").value = cfg.stt || "auto";
  refreshKeys();
}

// ---------------- Start ----------------

async function main() {
  cfg = await invoke("get_chat_settings").catch(() => ({}));
  document.documentElement.dataset.theme = "jarvis";
  panel = await Panel.init("chat", { title: "Tasks", onSettingsOpen });
  setupSettings();
  $("agent").value = cfg.agent || "codex";

  for (const b of document.querySelectorAll("#mode button")) b.addEventListener("click", () => setMode(b.dataset.m));
  $("send").addEventListener("click", send);
  $("mic").addEventListener("click", micToggle);
  $("input").addEventListener("input", autoGrow);
  $("input").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      send();
    }
  });
  $("draftSend").addEventListener("click", sendDraft);
  $("draftCancel").addEventListener("click", () => $("draft").classList.add("hidden"));
  $("refresh").addEventListener("click", refresh);
  $("clearStale").addEventListener("click", () =>
    run("Clearing stale tasks …", async () => {
      const m = await invoke("dispatch_clear_stale");
      setTimeout(refresh, 1000);
      return m;
    }),
  );
  // Refresh-knappen: kjør auto-git (commit/push/PR av Codex-arbeid) med en gang.
  $("refresh").addEventListener("click", () =>
    invoke("dispatch_auto", { run: true }).then((m) => ($("autoState").textContent = m || "")).catch(() => {}),
  );

  const st = await refreshKeys();
  if (!st.github) {
    $("list").innerHTML = `<div class="empty-s">Add a GitHub token under ⚙ to start.</div>`;
  } else {
    refresh();
  }
  // Oppdater av og til mens panelet er synlig (billig: noen få GitHub-kall).
  // (refresh planlegges i schedule(): raskere mens noe pågår)
}

// «Artex, <spørsmål>» → svar i Ask-modus.
window.__TAURI__.event.listen("chat-ask", (e) => {
  if (!e.payload) return;
  setMode("ask");
  ask(String(e.payload));
});

// «Artex, make a task …» → utkast (du sender selv).
window.__TAURI__.event.listen("dispatch-draft", (e) => {
  if (!e.payload) return;
  setMode("task");
  $("input").value = String(e.payload);
  send();
});

document.addEventListener("click", (e) => {
  const a = e.target.closest(".md a[href], .link[title^='http']");
  if (a) {
    e.preventDefault();
    openUrl(a.getAttribute("href") || a.title);
  }
});

main();
