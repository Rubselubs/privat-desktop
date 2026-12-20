//! Oppgave-sentralen (erstatter AI-chatten fra 0.15).
//!
//! Du skriver (eller sier) en oppgave. En billig «hjerne» (Gemini gratis, OpenAI eller
//! Claude API – aldri Claude-abonnementet) gjør den om til en tydelig GitHub-issue,
//! som tildeles GitHub Copilot sin kodeagent (eller Codex / manuelt). Panelet viser
//! issues og PR-er med CI-status, og har knapper for Copilot-review, @codex review,
//! AI-review med hjernen, merge og «Publish update» (GitHub Actions bygger og publiserer).
//!
//! GitHub-tokenet ligger i Windows Credential Manager ("github"), som de andre nøklene.

use crate::modules::chat::keys;
use crate::settings::SettingsState;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;
use tauri::State;

const GH: &str = "https://api.github.com";
const LABEL: &str = "task";
const COPILOT: &str = "copilot-swe-agent[bot]";

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .user_agent("privat-desktop")
        .build()
        .unwrap_or_default()
}

/// The brain can think for a while (Gemini "thinking" models), so allow longer than GitHub calls.
fn brain_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(180))
        .user_agent("privat-desktop")
        .build()
        .unwrap_or_default()
}

pub(crate) fn token() -> Result<String, String> {
    keys::get("github").ok_or_else(|| "Add a GitHub token under ⚙ first.".to_string())
}

fn repo(st: &State<'_, SettingsState>) -> String {
    let r = st.get().chat.repo;
    if r.trim().is_empty() { "Rubselubs/privat-desktop".into() } else { r.trim().to_string() }
}

pub(crate) async fn gh(method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, String> {
    let mut req = client()
        .request(method, format!("{GH}{path}"))
        .bearer_auth(token()?)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req.send().await.map_err(|e| format!("GitHub: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["message"].as_str().map(String::from))
            .unwrap_or_else(|| text.chars().take(200).collect());
        let hint = match status.as_u16() {
            401 => " (the token is wrong or expired)",
            403 | 404 => " (the token may lack access to this repo, or a permission)",
            _ => "",
        };
        return Err(format!("GitHub {}: {msg}{hint}", status.as_u16()));
    }
    Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
}

// ---------------- Hjernen (billig modell, aldri Claude-abonnementet) ----------------

async fn brain(st: &State<'_, SettingsState>, system: &str, user: &str, want_json: bool) -> Result<String, String> {
    let c = st.get().chat;
    let provider = if c.brain.is_empty() { "gemini".to_string() } else { c.brain.clone() };
    let model = c.brain_model.trim().to_string();
    let key = keys::get(&provider).ok_or_else(|| format!("Add a {provider} API key under ⚙ (the dispatcher's brain)."))?;
    let key = key.trim().to_string();
    let http = brain_client();
    match provider.as_str() {
        "gemini" => {
            let model = if model.is_empty() { crate::settings::GEMINI_DEFAULT.to_string() } else { model };
            let mut cfg = json!({ "temperature": 0.3 });
            if want_json {
                cfg["responseMimeType"] = json!("application/json");
            }
            let body = json!({
                "systemInstruction": { "parts": [{ "text": system }] },
                "contents": [{ "role": "user", "parts": [{ "text": user }] }],
                "generationConfig": cfg,
            });
            let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent", model.trim_start_matches("models/"));
            let mut res = http.post(&url).header("x-goog-api-key", &key).json(&body).send().await;
            if matches!(&res, Err(e) if !e.is_builder()) {
                tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_secs(2))).await.ok();
                res = http.post(&url).header("x-goog-api-key", &key).json(&body).send().await;
            }
            let v: Value = ok(res, "Gemini").await?;
            let mut out = String::new();
            for p in v["candidates"][0]["content"]["parts"].as_array().into_iter().flatten() {
                if p["thought"].as_bool() != Some(true) {
                    out.push_str(p["text"].as_str().unwrap_or(""));
                }
            }
            Ok(out.trim().to_string())
        }
        "openai" => {
            let model = if model.is_empty() { c.openai_model.clone() } else { model };
            let mut body = json!({
                "model": model,
                "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user }],
            });
            if want_json {
                body["response_format"] = json!({ "type": "json_object" });
            }
            let v: Value = ok(http
                .post("https://api.openai.com/v1/chat/completions")
                .bearer_auth(key)
                .json(&body)
                .send()
                .await, "OpenAI")
            .await?;
            Ok(v["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string())
        }
        "claude" => {
            // Claude API (betales per bruk, helt adskilt fra Claude-abonnementet ditt).
            let model = if model.is_empty() { "claude-sonnet-5-5".to_string() } else { model };
            let body = json!({
                "model": model,
                "max_tokens": 4000,
                "system": system,
                "messages": [{ "role": "user", "content": user }],
            });
            let v: Value = ok(http
                .post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&body)
                .send()
                .await, "Claude API")
            .await?;
            let mut out = String::new();
            for b in v["content"].as_array().into_iter().flatten() {
                out.push_str(b["text"].as_str().unwrap_or(""));
            }
            Ok(out.trim().to_string())
        }
        other => Err(format!("Unknown brain: {other}")),
    }
}

/// reqwest hides the real cause behind "error sending request for url"; walk the source chain
/// and turn it into something the user can act on.
fn net_msg(e: &reqwest::Error, name: &str) -> String {
    let mut chain = String::new();
    let mut src = std::error::Error::source(e);
    while let Some(s) = src {
        chain.push_str(&format!(" → {s}"));
        src = s.source();
    }
    let what = if e.is_timeout() {
        "timed out (the model took too long to answer; try again or pick a faster model)"
    } else if e.is_connect() {
        "can't connect (check the internet, VPN/firewall, or that Windows allows Artex online)"
    } else if e.is_builder() {
        "the API key has invalid characters (re-paste it under ⚙ without spaces or line breaks)"
    } else {
        "the request failed"
    };
    format!("{name}: {what}.{chain}")
}

async fn ok(r: Result<reqwest::Response, reqwest::Error>, name: &str) -> Result<Value, String> {
    let r = r.map_err(|e| net_msg(&e, name))?;
    let s = r.status();
    let t = r.text().await.unwrap_or_default();
    if !s.is_success() {
        return Err(format!("{name} {}: {}", s.as_u16(), t.chars().take(300).collect::<String>()));
    }
    serde_json::from_str(&t).map_err(|e| format!("{name}: {e}"))
}

fn json_in(text: &str) -> Option<Value> {
    let (a, b) = (text.find('{')?, text.rfind('}')?);
    serde_json::from_str(&text[a..=b]).ok()
}

const PLAN: &str = r#"You turn a short request from the owner of "Artex" (a Tauri 2 Windows overlay app: Rust in src-tauri/, plain HTML/CSS/JS in src/) into a GitHub issue that an AI coding agent (GitHub Copilot or Codex) will implement.
The request may be Norwegian or English and may come from speech-to-text. Write the issue in English.
Return ONLY JSON: {"title": "...", "body": "..."}
title: short, imperative, under 70 characters.
body (Markdown):
## Goal
What the owner wants, in plain words.
## What to do
Concrete steps or the likely files/areas, if you can guess them. Don't invent details you don't know; say "find where X is handled" instead.
## Done when
A short checklist the owner can test on Windows.
## Rules
"Follow AGENTS.md. Don't bump the version or publish. Window-creating Tauri commands must be async. UI text in English."
Keep the body under 250 words."#;

const REVIEW: &str = r#"You review a pull request for "Artex" (Tauri 2 Windows app; Rust in src-tauri/, plain JS in src/). The owner is a beginner and will decide whether to merge.
Check: does it do what the PR says; obvious bugs; sync #[tauri::command] functions that create/show windows (these deadlock the app; must be async); version bumps or updater changes (not allowed); secrets; new autostart; Norwegian user-facing text (UI must be English); risky tight loops.
Reply in short plain English:
Verdict: MERGE, FIX FIRST, or DON'T MERGE
Then up to 6 bullets with the reasons, most important first. If you ask for fixes, end with one line starting "Ask the agent:" that can be sent to the coding agent as-is."#;

// ---------------- Kommandoer ----------------

#[derive(Serialize)]
pub struct Draft {
    title: String,
    body: String,
}

/// Gjør en løs forespørsel om til en ferdig issue-tekst (vises før den sendes).
#[tauri::command]
pub async fn dispatch_plan(text: String, st: State<'_, SettingsState>) -> Result<Draft, String> {
    let out = brain(&st, PLAN, &text, true).await?;
    let v = json_in(&out).ok_or("The brain gave an answer I couldn't read. Try again.")?;
    Ok(Draft {
        title: v["title"].as_str().unwrap_or(&text).chars().take(120).collect(),
        body: v["body"].as_str().unwrap_or("").to_string(),
    })
}

/// Vanlig spørsmål (fra «Artex, …» eller Ask-modus). Ett svar, ingen historikk.
#[tauri::command]
pub async fn dispatch_ask(text: String, st: State<'_, SettingsState>) -> Result<String, String> {
    let sys = "You are Artex, a helpful assistant on a Windows gaming PC. Answer briefly and clearly, in the language the question is in.";
    brain(&st, sys, &text, false).await
}

#[derive(Serialize)]
pub struct Created {
    number: u64,
    url: String,
    note: String,
}

/// Lager issuen og tildeler den til agenten ("copilot", "codex" eller "manual").
#[tauri::command]
pub async fn dispatch_create(
    title: String,
    body: String,
    agent: String,
    st: State<'_, SettingsState>,
) -> Result<Created, String> {
    let r = repo(&st);
    let mut issue = json!({ "title": title, "body": body, "labels": [LABEL] });
    if agent == "copilot" {
        issue["assignees"] = json!([COPILOT]);
        issue["agent_assignment"] = json!({ "target_repo": r, "base_branch": "main" });
    }
    if agent == "codex" {
        issue["labels"] = json!([LABEL, "codex"]);
    }
    let v = gh(reqwest::Method::POST, &format!("/repos/{r}/issues"), Some(issue)).await?;
    let number = v["number"].as_u64().unwrap_or(0);
    let url = v["html_url"].as_str().unwrap_or("").to_string();
    let mut note = String::new();
    if agent == "codex" {
        crate::modules::autogit::new_task(number, &title).await;
    }
    if agent == "copilot" {
        let assigned = v["assignees"].as_array().map(|a| !a.is_empty()).unwrap_or(false);
        note = if assigned {
            "Copilot is on it. A draft PR usually shows up within a minute or two.".into()
        } else {
            "The issue was created, but Copilot didn't take it. Check that Copilot's cloud agent is on for this repo (see setup steps).".into()
        };
    }
    Ok(Created { number, url, note })
}

/// Versjonen som ligger i latest.json på updates-grenen (det brukerne får).
async fn live_version(r: &str) -> String {
    let url = format!("https://raw.githubusercontent.com/{r}/updates/latest.json");
    let Ok(resp) = client().get(url).send().await else { return String::new() };
    resp.json::<Value>().await.ok().and_then(|v| v["version"].as_str().map(String::from)).unwrap_or_default()
}

/// Timer siden et ISO-tidspunkt (grov; brukes bare for å skjule gamle oppgaver).
fn age_hours(iso: &str) -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    // ÅÅÅÅ-MM-DDTHH:MM:SSZ → dager siden 1970 (sivil-algoritme).
    let n: Vec<i64> = iso.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect();
    if n.len() < 6 {
        return 0.0;
    }
    let (y, m, d) = (if n[1] <= 2 { n[0] - 1 } else { n[0] }, n[1], n[2]);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let t = days * 86400 + n[3] * 3600 + n[4] * 60 + n[5];
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    (now - t) as f64 / 3600.0
}

#[derive(Serialize)]
pub struct Item {
    number: u64,
    title: String,
    url: String,
    kind: String,
    /// PR: draft | open; issue: open
    state: String,
    /// PR: success | failure | pending | none
    checks: String,
    /// PR: antall reviews (kommentarer fra Copilot/Codex teller med)
    reviews: u64,
    author: String,
    updated: String,
    /// Issue: teksten (for «Send to Codex» igjen) og om den ble angret.
    body: String,
    reverted: bool,
    /// Samlet status for oppgaven: working | pr_open | failed | merged | publishing | published | publish_failed
    stage: String,
    /// Hvorfor en oppgave feilet (vises i panelet)
    reason: String,
    /// Versjon som er live (kun for nyeste publiserte)
    version: String,
}

/// Åpne oppgaver (issues med etiketten "task") og åpne PR-er, nyeste først.
#[tauri::command]
pub async fn dispatch_list(st: State<'_, SettingsState>) -> Result<Vec<Item>, String> {
    let r = repo(&st);
    let pulls = gh(reqwest::Method::GET, &format!("/repos/{r}/pulls?state=open&per_page=15&sort=updated&direction=desc"), None).await?;
    let mut out = Vec::new();
    for p in pulls.as_array().into_iter().flatten() {
        let n = p["number"].as_u64().unwrap_or(0);
        let sha = p["head"]["sha"].as_str().unwrap_or("");
        let checks = match gh(reqwest::Method::GET, &format!("/repos/{r}/commits/{sha}/check-runs?per_page=50"), None).await {
            Ok(c) => {
                let runs = c["check_runs"].as_array().cloned().unwrap_or_default();
                if runs.is_empty() {
                    "none".to_string()
                } else if runs.iter().any(|x| x["status"].as_str() != Some("completed")) {
                    "pending".into()
                } else if runs.iter().all(|x| matches!(x["conclusion"].as_str(), Some("success" | "skipped" | "neutral"))) {
                    "success".into()
                } else {
                    "failure".into()
                }
            }
            Err(_) => "none".into(),
        };
        let reviews = gh(reqwest::Method::GET, &format!("/repos/{r}/pulls/{n}/reviews?per_page=50"), None)
            .await
            .ok()
            .and_then(|v| v.as_array().map(|a| a.len() as u64))
            .unwrap_or(0);
        out.push(Item {
            number: n,
            title: p["title"].as_str().unwrap_or("").into(),
            url: p["html_url"].as_str().unwrap_or("").into(),
            kind: "pr".into(),
            state: if p["draft"].as_bool() == Some(true) { "draft".into() } else { "open".into() },
            checks: checks.clone(),
            reviews,
            author: p["user"]["login"].as_str().unwrap_or("").into(),
            updated: p["updated_at"].as_str().unwrap_or("").into(),
            body: String::new(),
            reverted: false,
            stage: match (checks.as_str(), p["draft"].as_bool() == Some(true)) {
                ("failure", _) => "failed",
                (_, true) => "working",
                _ => "pr_open",
            }
            .into(),
            version: String::new(),
            reason: String::new(),
        });
    }
    // Lukkede PR-er hentes én gang: brukes til å fjerne ferdige oppgaver/grener og til "Nylig ferdige".
    let closed_prs = gh(reqwest::Method::GET, &format!("/repos/{r}/pulls?state=closed&per_page=30&sort=updated&direction=desc"), None)
        .await
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    // Oppgave #N er ferdig hvis en merget PR lå på codex/task-N eller sier "closes/fixes/resolves #N".
    let task_done = |n: u64| -> bool {
        let tag = format!("#{n}");
        closed_prs.iter().any(|p| {
            if p["merged_at"].is_null() {
                return false;
            }
            if p["head"]["ref"].as_str() == Some(format!("codex/task-{n}").as_str()) {
                return true;
            }
            let body = p["body"].as_str().unwrap_or("").to_lowercase();
            ["closes", "fixes", "resolves"].iter().any(|k| {
                let needle = format!("{k} {tag}");
                body.match_indices(&needle).any(|(i, _)| !body[i + needle.len()..].starts_with(|c: char| c.is_ascii_digit()))
            })
        })
    };
    let issues = gh(reqwest::Method::GET, &format!("/repos/{r}/issues?state=open&labels={LABEL}&per_page=15&sort=updated"), None).await?;
    for i in issues.as_array().into_iter().flatten() {
        if i.get("pull_request").is_some() {
            continue;
        }
        if task_done(i["number"].as_u64().unwrap_or(0)) {
            continue; // PR-en er merget, oppgaven er ferdig (issue ble ikke lukket automatisk)
        }
        // Auto-utløp: ingen aktivitet på 7 døgn = forlatt, skjules (issue forblir åpen på GitHub; «Clear stale» lukker den).
        if age_hours(i["updated_at"].as_str().unwrap_or("")) > 168.0 {
            continue;
        }
        let who: Vec<&str> = i["assignees"].as_array().into_iter().flatten().filter_map(|a| a["login"].as_str()).collect();
        let st = crate::modules::autogit::task_state(i["number"].as_u64().unwrap_or(0));
        out.push(Item {
            number: i["number"].as_u64().unwrap_or(0),
            title: i["title"].as_str().unwrap_or("").into(),
            url: i["html_url"].as_str().unwrap_or("").into(),
            kind: "issue".into(),
            state: "open".into(),
            checks: String::new(),
            reviews: 0,
            author: who.join(", "),
            updated: i["updated_at"].as_str().unwrap_or("").into(),
            body: i["body"].as_str().unwrap_or("").chars().take(4000).collect(),
            reverted: i["labels"].as_array().into_iter().flatten().any(|l| l["name"].as_str() == Some("reverted")),
            stage: if st.starts_with("failed:") {
                "failed".into()
            } else if age_hours(i["updated_at"].as_str().unwrap_or("")) > 48.0 {
                "stalled".into() // ingen aktivitet på 2 døgn: ikke vis "Working" for alltid
            } else {
                "working".into()
            },
            version: String::new(),
            reason: st.strip_prefix("failed:").unwrap_or("").to_string(),
        });
    }
    // Grener fra Codex som er pushet men ennå ikke har en PR (Codex Free åpner ikke PR selv).
    let open_heads: Vec<String> = pulls
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["head"]["ref"].as_str().map(String::from))
        .collect();
    if let Ok(br) = gh(reqwest::Method::GET, &format!("/repos/{r}/branches?per_page=100"), None).await {
        for b in br.as_array().into_iter().flatten() {
            let name = b["name"].as_str().unwrap_or("");
            if !name.starts_with("codex/") || open_heads.iter().any(|h| h == name) {
                continue;
            }
            let sha = b["commit"]["sha"].as_str().unwrap_or("");
            // Grenen hører til en lukket/merget PR (f.eks. avvist): ikke "Working, no PR yet".
            if closed_prs.iter().any(|p| p["head"]["ref"].as_str() == Some(name) && p["head"]["sha"].as_str() == Some(sha)) {
                continue;
            }
            let Ok(cmp) = gh(reqwest::Method::GET, &format!("/repos/{r}/compare/main...{name}"), None).await else { continue };
            if cmp["ahead_by"].as_u64().unwrap_or(0) == 0 {
                continue;
            }
            let last = cmp["commits"].as_array().and_then(|c| c.last()).cloned().unwrap_or(Value::Null);
            out.push(Item {
                number: 0,
                title: last["commit"]["message"].as_str().unwrap_or(name).lines().next().unwrap_or(name).into(),
                url: format!("https://github.com/{r}/tree/{name}"),
                kind: "branch".into(),
                state: name.into(),
                checks: String::new(),
                reviews: 0,
                author: "Codex".into(),
                updated: last["commit"]["committer"]["date"].as_str().unwrap_or("").into(),
                body: String::new(),
                reverted: false,
                stage: "working".into(),
                version: String::new(),
                reason: String::new(),
            });
        }
    }
    // Nylig ferdige oppgaver: merget → publiseres → live.
    let runs = gh(reqwest::Method::GET, &format!("/repos/{r}/actions/workflows/publish.yml/runs?per_page=30"), None)
        .await
        .ok()
        .and_then(|v| v["workflow_runs"].as_array().cloned())
        .unwrap_or_default();
    let live = live_version(&r).await;
    let newest_ok = runs.iter().find(|x| x["conclusion"].as_str() == Some("success")).map(|x| x["id"].as_u64());
    {
        let mut shown = 0;
        for p in closed_prs.iter() {
            let Some(merged) = p["merged_at"].as_str() else { continue };
            let title = p["title"].as_str().unwrap_or("");
            if title.starts_with("Revert") || title.chars().next().map_or(false, |c| c.is_ascii_digit()) {
                continue; // versjonsløft og tilbakerullinger
            }
            if shown >= 5 || age_hours(merged) > 72.0 {
                break;
            }
            shown += 1;
            // Første publisering som startet etter at PR-en ble merget (ISO-tider sammenlignes som tekst).
            let run = runs.iter().rev().find(|x| x["created_at"].as_str().unwrap_or("") >= merged);
            let (stage, version) = match run {
                None => ("merged", String::new()),
                Some(x) if x["status"].as_str() != Some("completed") => ("publishing", String::new()),
                Some(x) if x["conclusion"].as_str() == Some("success") => {
                    let latest = Some(x["id"].as_u64()) == newest_ok;
                    ("published", if latest { live.clone() } else { String::new() })
                }
                Some(x) if x["conclusion"].as_str() == Some("cancelled") => ("merged", String::new()),
                Some(_) => ("publish_failed", String::new()),
            };
            out.push(Item {
                number: p["number"].as_u64().unwrap_or(0),
                title: title.into(),
                url: p["html_url"].as_str().unwrap_or("").into(),
                kind: "done".into(),
                state: "merged".into(),
                checks: String::new(),
                reviews: 0,
                author: p["user"]["login"].as_str().unwrap_or("").into(),
                updated: merged.into(),
                body: String::new(),
                reverted: false,
                stage: stage.into(),
                version,
                reason: String::new(),
            });
        }
    }
    Ok(out)
}

/// Lukker oppgaver som står fast: åpne task-issues uten aktivitet på over 48 timer eller som har feilet.
/// Oppgaver som faktisk pågår (nylig aktivitet, ikke feilet) røres ikke.
#[tauri::command]
pub async fn dispatch_clear_stale(st: State<'_, SettingsState>) -> Result<String, String> {
    let r = repo(&st);
    let issues = gh(reqwest::Method::GET, &format!("/repos/{r}/issues?state=open&labels={LABEL}&per_page=100"), None).await?;
    let mut n = 0;
    for i in issues.as_array().into_iter().flatten() {
        if i.get("pull_request").is_some() {
            continue;
        }
        let num = i["number"].as_u64().unwrap_or(0);
        let failed = crate::modules::autogit::task_state(num).starts_with("failed:");
        if failed || age_hours(i["updated_at"].as_str().unwrap_or("")) > 48.0 {
            gh(reqwest::Method::PATCH, &format!("/repos/{r}/issues/{num}"), Some(json!({ "state": "closed", "state_reason": "not_planned" }))).await?;
            n += 1;
        }
    }
    Ok(if n == 0 { "Nothing stale to clear.".into() } else { format!("Cleared {n} stale task{}.", if n == 1 { "" } else { "s" }) })
}

/// Lager en PR av en pushet codex/-gren.
#[tauri::command]
pub async fn dispatch_open_pr(branch: String, st: State<'_, SettingsState>) -> Result<String, String> {
    let n = open_pr(&repo(&st), &branch).await?;
    Ok(format!("PR #{n} opened. It merges by itself when the checks pass."))
}

/// Brukes også av autogit (Codex-arbeid pushes og blir PR automatisk).
pub(crate) async fn open_pr(r: &str, branch: &str) -> Result<u64, String> {
    if !branch.starts_with("codex/") {
        return Err("Only codex/ branches".into());
    }
    let cmp = gh(reqwest::Method::GET, &format!("/repos/{r}/compare/main...{branch}"), None).await?;
    let last = cmp["commits"].as_array().and_then(|c| c.last()).cloned().unwrap_or(Value::Null);
    let title = last["commit"]["message"].as_str().unwrap_or(branch).lines().next().unwrap_or(branch).to_string();
    let mut body = String::from("Written by Codex (ChatGPT). PR opened automatically by Artex; it merges by itself when CI passes.\n\nUntested on Windows.");
    if let Some(n) = branch.strip_prefix("codex/task-").and_then(|x| x.split(|c: char| !c.is_ascii_digit()).next()).filter(|x| !x.is_empty()) {
        body = format!("Closes #{n}\n\n{body}");
    }
    let v = gh(
        reqwest::Method::POST,
        &format!("/repos/{r}/pulls"),
        Some(json!({ "title": title, "head": branch, "base": "main", "body": body })),
    )
    .await?;
    Ok(v["number"].as_u64().unwrap_or(0))
}

/// Kopierer tekst til utklippstavlen fra Rust (nettleser-API-et feilet stille i panelet).
#[tauri::command]
pub async fn dispatch_copy(text: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        let mut child = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[Console]::InputEncoding=[Text.Encoding]::UTF8; $t=[Console]::In.ReadToEnd(); Set-Clipboard -Value $t",
            ])
            .creation_flags(0x0800_0000)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut si) = child.stdin.take() {
            let _ = si.write_all(text.as_bytes());
        }
        tauri::async_runtime::spawn_blocking(move || child.wait()).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    let _ = text;
    Ok(())
}

/// Knappene på en PR. `text` brukes av "fix" (beskjed til agenten).
#[tauri::command]
pub async fn dispatch_pr(number: u64, action: String, text: String, st: State<'_, SettingsState>) -> Result<String, String> {
    let r = repo(&st);
    let comment = |b: String| json!({ "body": b });
    match action.as_str() {
        "copilot_review" => {
            gh(reqwest::Method::POST, &format!("/repos/{r}/pulls/{number}/copilot-code-review"), Some(json!({}))).await?;
            Ok("Copilot review requested. It shows up on the PR in a few minutes.".into())
        }
        "codex_review" => {
            gh(reqwest::Method::POST, &format!("/repos/{r}/issues/{number}/comments"), Some(comment("@codex review".into()))).await?;
            Ok("Asked Codex to review (needs Codex connected to GitHub).".into())
        }
        "fix" => {
            let t = text.trim();
            if t.is_empty() {
                return Err("Write what should be fixed first.".into());
            }
            gh(reqwest::Method::POST, &format!("/repos/{r}/issues/{number}/comments"), Some(comment(format!("@copilot {t}")))).await?;
            Ok("Sent to Copilot. It pushes a fix to the same PR.".into())
        }
        "ready" => {
            let pr = gh(reqwest::Method::GET, &format!("/repos/{r}/pulls/{number}"), None).await?;
            let id = pr["node_id"].as_str().unwrap_or("").to_string();
            let q = json!({ "query": "mutation($id:ID!){markPullRequestReadyForReview(input:{pullRequestId:$id}){pullRequest{isDraft}}}", "variables": { "id": id } });
            let v = gh(reqwest::Method::POST, "/graphql", Some(q)).await?;
            if let Some(e) = v["errors"][0]["message"].as_str() {
                return Err(format!("GitHub: {e}"));
            }
            Ok("Marked ready.".into())
        }
        "merge" => {
            let pr = gh(reqwest::Method::GET, &format!("/repos/{r}/pulls/{number}"), None).await?;
            if pr["draft"].as_bool() == Some(true) {
                return Err("This PR is still a draft (the agent may still be working). Press Ready first.".into());
            }
            gh(reqwest::Method::PUT, &format!("/repos/{r}/pulls/{number}/merge"), Some(json!({ "merge_method": "merge" }))).await?;
            Ok("Merged. It's being published now; the app updates itself in about 15 minutes.".into())
        }
        "close" => {
            gh(reqwest::Method::PATCH, &format!("/repos/{r}/pulls/{number}"), Some(json!({ "state": "closed" }))).await?;
            Ok("Closed.".into())
        }
        "close_issue" => {
            gh(reqwest::Method::PATCH, &format!("/repos/{r}/issues/{number}"), Some(json!({ "state": "closed" }))).await?;
            Ok("Closed.".into())
        }
        other => Err(format!("Unknown action {other}")),
    }
}

/// Review med hjernen (gratis med Gemini). Leser diffen fra GitHub.
#[tauri::command]
pub async fn dispatch_ai_review(number: u64, st: State<'_, SettingsState>) -> Result<String, String> {
    let r = repo(&st);
    let pr = gh(reqwest::Method::GET, &format!("/repos/{r}/pulls/{number}"), None).await?;
    let resp = client()
        .get(format!("{GH}/repos/{r}/pulls/{number}"))
        .bearer_auth(token()?)
        .header("Accept", "application/vnd.github.diff")
        .send()
        .await
        .map_err(|e| format!("GitHub: {e}"))?;
    let mut diff = resp.text().await.unwrap_or_default();
    let cut = diff.len() > 120_000;
    if cut {
        let mut i = 120_000;
        while !diff.is_char_boundary(i) {
            i -= 1;
        }
        diff.truncate(i);
    }
    let user = format!(
        "PR #{number}: {}\n\n{}\n\n--- DIFF{} ---\n{diff}",
        pr["title"].as_str().unwrap_or(""),
        pr["body"].as_str().unwrap_or(""),
        if cut { " (cut, too long)" } else { "" }
    );
    brain(&st, REVIEW, &user, false).await
}

/// Starter «Publish update»-workflowen (bygger, signerer og publiserer i GitHub Actions).
#[tauri::command]
pub async fn dispatch_publish(notes: String, st: State<'_, SettingsState>) -> Result<String, String> {
    let r = repo(&st);
    let notes = if notes.trim().is_empty() { "New version".to_string() } else { notes.trim().to_string() };
    gh(
        reqwest::Method::POST,
        &format!("/repos/{r}/actions/workflows/publish.yml/dispatches"),
        Some(json!({ "ref": "main", "inputs": { "notes": notes } })),
    )
    .await?;
    Ok("Publishing started. It takes about 10–15 minutes; the app updates itself after that.".into())
}

/// «Undo last update»: angrer den nyeste endringen på main og publiserer uten den.
#[tauri::command]
pub async fn dispatch_undo(reason: String, st: State<'_, SettingsState>) -> Result<String, String> {
    let r = repo(&st);
    gh(
        reqwest::Method::POST,
        &format!("/repos/{r}/actions/workflows/rollback.yml/dispatches"),
        Some(json!({ "ref": "main", "inputs": { "reason": reason.trim() } })),
    )
    .await?;
    Ok("Undoing the last change. The fixed version is published in about 15 minutes, and the task is reopened so you can send it again.".into())
}

#[derive(Serialize)]
pub struct Run {
    status: String,
    conclusion: String,
    url: String,
    created: String,
}

/// Siste kjøring av «Publish update».
#[tauri::command]
pub async fn dispatch_publish_status(st: State<'_, SettingsState>) -> Result<Option<Run>, String> {
    let r = repo(&st);
    let v = gh(reqwest::Method::GET, &format!("/repos/{r}/actions/workflows/publish.yml/runs?per_page=1"), None).await?;
    Ok(v["workflow_runs"].as_array().and_then(|a| a.first()).map(|x| Run {
        status: x["status"].as_str().unwrap_or("").into(),
        conclusion: x["conclusion"].as_str().unwrap_or("").into(),
        url: x["html_url"].as_str().unwrap_or("").into(),
        created: x["created_at"].as_str().unwrap_or("").into(),
    }))
}

/// Finner Codex/ChatGPT-appen (også Store-apper, som ikke ligger som .lnk i Start-menyen)
/// via Get-StartApps og starter den med shell:AppsFolder.
#[cfg(windows)]
fn open_store_app() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let ps = "Get-StartApps | Where-Object { $_.Name -match 'Codex|ChatGPT' } | Sort-Object { if ($_.Name -match 'Codex') { 0 } else { 1 } } | Select-Object -First 1 | ForEach-Object { $_.Name + '|' + $_.AppID }";
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let (name, id) = line.split_once('|')?;
    let id = id.trim();
    if id.is_empty() || id.contains('"') {
        return None;
    }
    std::process::Command::new("explorer.exe")
        .arg(format!("shell:AppsFolder\\{id}"))
        .spawn()
        .ok()?;
    Some(name.trim().to_string())
}

/// Åpner Codex-appen (ChatGPT Free har Codex i skrivebordsappen). Faller tilbake til nettsiden.
#[tauri::command]
pub async fn dispatch_open_codex(app: tauri::AppHandle) -> Result<String, String> {
    use crate::modules::jarvis::actions;
    let found = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        if let Some(n) = open_store_app() {
            return Some(n);
        }
        for name in ["Codex", "ChatGPT"] {
            if let Some((n, how)) = actions::find_app(&app, name) {
                if actions::start(&how).is_ok() {
                    return Some(n);
                }
            }
        }
        None
    })
    .await
    .map_err(|e| e.to_string())?;
    match found {
        Some(n) => Ok(format!("Opened {n}.")),
        None => {
            actions::open_url("https://chatgpt.com/codex")?;
            Ok("Couldn't find the Codex app, so I opened Codex in the browser.".into())
        }
    }
}
