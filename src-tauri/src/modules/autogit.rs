//! Automatisk git for Codex (ChatGPT Free i skrivebordsappen).
//!
//! Codex Free spør om lov hver gang det vil committe/pushe, og åpner ikke PR selv.
//! Derfor gjør appen den biten: Codex redigerer bare filer i den lokale kopien av repoet.
//! Hvert 2. minutt ser appen etter:
//!   1. Ucommittede endringer som har stått stille i 8 minutter → ny gren codex/task-N + commit.
//!   2. codex/-grener som ikke er på GitHub → push (med GitHub-tokenet, ingen innlogging).
//!   3. Pushede codex/-grener uten PR → åpner PR ("Closes #N").
//!   4. Når mappen er ren: main oppdateres fra GitHub, så neste oppgave starter fra nyeste kode.
//! Resten skjer på GitHub: CI → auto-merge.yml merger → Publish update publiserer.
//!
//! Git kjøres uten konsollvindu og uten innloggingsvinduer (credential.helper er slått av).

use crate::modules::chat::keys;
use crate::modules::dispatch::{gh, open_pr};
use crate::settings::SettingsState;
use base64::Engine;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

/// Så lenge må filene ha stått urørt før appen committer (Codex kan fortsatt jobbe).
const QUIET_SECS: u64 = 8 * 60;
const MAX_AGE_SECS: u64 = 14 * 24 * 3600;

static STATUS: Mutex<String> = Mutex::new(String::new());
static RUNNING: AtomicBool = AtomicBool::new(false);
static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);
static LAST_SCAN: Mutex<u64> = Mutex::new(0);
/// Siste Codex-oppgave fra Tasks-panelet: (issue-nummer, tittel).
static TASK: Mutex<Option<(u64, String)>> = Mutex::new(None);
/// Codex kjører i bakgrunnen (codex exec): ikke commit midt i arbeidet.
static CODEX_BUSY: AtomicBool = AtomicBool::new(false);
/// Når bakgrunnsjobben startet (epoke-sekunder, 0 = ingen). Varer lenger enn CODEX_BUSY:
/// helt til commit, push og PR er gjort. Oppdateringer venter på den.
static JOB_SINCE: AtomicU64 = AtomicU64::new(0);
/// En jobb som er eldre enn dette har hengt seg (Codex selv stoppes etter 45 minutter).
const JOB_MAX_SECS: u64 = 75 * 60;
/// Codex er ferdig: commit med en gang, uten å vente på stille-tiden.
static FORCE: AtomicBool = AtomicBool::new(false);
/// Hva som skjedde med hver oppgave (issue-nummer): "running" eller "failed:<grunn>".
/// Vises i Tasks-panelet, så en feil aldri bare havner i loggen.
static TASK_STATE: Mutex<Vec<(u64, String)>> = Mutex::new(Vec::new());

/// Jobber Codex i bakgrunnen, eller er arbeidet ikke sendt til GitHub ennå?
pub fn job_active() -> bool {
    job_running(JOB_SINCE.load(Ordering::SeqCst), now())
}

fn job_running(since: u64, now: u64) -> bool {
    since != 0 && now.saturating_sub(since) < JOB_MAX_SECS
}

/// Nullstiller JOB_SINCE når jobben er over, også hvis tråden krasjer.
struct JobGuard;

impl Drop for JobGuard {
    fn drop(&mut self) {
        JOB_SINCE.store(0, Ordering::SeqCst);
    }
}

fn set_state(task: Option<u64>, state: &str) {
    let Some(n) = task else { return };
    let mut v = TASK_STATE.lock().unwrap();
    v.retain(|(k, _)| *k != n);
    if !state.is_empty() {
        v.push((n, state.to_string()));
    }
}

/// "running", "failed:<grunn>" eller tom streng.
pub(crate) fn task_state(n: u64) -> String {
    TASK_STATE.lock().unwrap().iter().find(|(k, _)| *k == n).map(|(_, s)| s.clone()).unwrap_or_default()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn log(m: &str) {
    crate::logfile::write(&format!("autogit: {m}"));
}

/// Starter vakten (egen tråd, git-kall er blokkerende og billige).
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            tick(&app);
            std::thread::sleep(Duration::from_secs(120));
        }
    });
}

fn tick(app: &AppHandle) -> String {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return status();
    }
    let msg = run(app).unwrap_or_else(|e| e);
    *STATUS.lock().unwrap() = msg.clone();
    RUNNING.store(false, Ordering::SeqCst);
    msg
}

fn status() -> String {
    STATUS.lock().unwrap().clone()
}

/// Tasks-panelet: kjør en runde nå og vis status.
#[tauri::command]
pub async fn dispatch_auto(run: bool, app: AppHandle) -> Result<String, String> {
    if !run {
        let s = status();
        return Ok(if s.is_empty() { "Auto-push starts a minute after the app starts.".into() } else { s });
    }
    tauri::async_runtime::spawn_blocking(move || tick(&app)).await.map_err(|e| e.to_string())
}

/// Ny Codex-oppgave: husk den, og gjør mappen klar (main, nyeste kode).
pub async fn new_task(number: u64, title: &str) {
    *TASK.lock().unwrap() = Some((number, title.to_string()));
    let _ = tauri::async_runtime::spawn_blocking(|| {
        if let Some((g, dir)) = setup() {
            sync_main(&g, &dir);
        }
    })
    .await;
}

/// «Ask for fix» på en Codex-PR: sjekk ut PR-grenen, så Codex jobber videre på den.
#[tauri::command]
pub async fn dispatch_auto_checkout(number: u64, app: AppHandle) -> Result<String, String> {
    let r = repo_of(&app);
    let pr = gh(reqwest::Method::GET, &format!("/repos/{r}/pulls/{number}"), None).await?;
    let branch = pr["head"]["ref"].as_str().unwrap_or("").to_string();
    if !branch.starts_with("codex/") {
        return Ok(String::new());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (g, dir) = setup().ok_or_else(|| "Couldn't find your privat-desktop folder.".to_string())?;
        let _ = g.net(&dir, &["fetch", "--quiet", "origin"]);
        if !g.ok(&dir, &["status", "--porcelain", "--untracked-files=no"]).unwrap_or_default().trim().is_empty() {
            return Err("The privat-desktop folder has unsaved changes, so I didn't switch branch.".to_string());
        }
        let local = g.ok(&dir, &["rev-parse", "--verify", "-q", &format!("refs/heads/{branch}")]).is_ok();
        if local {
            g.ok(&dir, &["checkout", "--quiet", &branch])?;
            let _ = g.ok(&dir, &["merge", "--ff-only", "--quiet", &format!("origin/{branch}")]);
        } else {
            g.ok(&dir, &["checkout", "--quiet", "-b", &branch, &format!("origin/{branch}")])?;
        }
        Ok(format!("Switched the folder to {branch}."))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn repo_of(app: &AppHandle) -> String {
    let r = app.state::<SettingsState>().get().chat.repo;
    if r.trim().is_empty() { "Rubselubs/privat-desktop".into() } else { r.trim().to_string() }
}

// ---------------- Codex i bakgrunnen ----------------

/// Codex CLI (`npm i -g @openai/codex`, logget inn med ChatGPT). Samme konto som appen.
fn codex_bin() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["codex.cmd", "codex.exe"] } else { &["codex"] };
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            for n in names {
                let p = d.join(n);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let a = std::env::var_os("APPDATA")?;
    names.iter().map(|n| PathBuf::from(&a).join("npm").join(n)).find(|p| p.is_file())
}

/// Tasks-panelet: kjør oppgaven med `codex exec` uten vindu og uten spørsmål.
/// Gir false hvis Codex CLI ikke finnes (da kopierer panelet og åpner Codex-appen som før).
#[tauri::command]
pub async fn dispatch_codex_run(prompt: String, task: Option<u64>, app: AppHandle) -> Result<bool, String> {
    let Some(bin) = codex_bin() else { return Ok(false) };
    if CODEX_BUSY.load(Ordering::SeqCst) {
        return Err("Codex is still working on the last task. Try again when it's done.".into());
    }
    let setup = tauri::async_runtime::spawn_blocking(move || {
        let r = setup_with(Some(&app)).map(|(g, dir)| (g, dir));
        (app, r)
    })
    .await
    .map_err(|e| e.to_string())?;
    let (app, r) = setup;
    // Feil her (ingen token, ingen Git, mappen finnes ikke) skal synes, ikke gi en stille kopi-reserve.
    let (_g, dir) = match r {
        Ok(x) => x,
        Err(e) => {
            set_state(task, &format!("failed:{e}"));
            return Err(e);
        }
    };
    set_state(task, "running");
    CODEX_BUSY.store(true, Ordering::SeqCst);
    JOB_SINCE.store(now(), Ordering::SeqCst);
    *STATUS.lock().unwrap() = "Codex is working on the task in the background …".into();
    std::thread::spawn(move || {
        let _job = JobGuard;
        let ok = run_codex(&bin, &dir, &prompt);
        log(&format!("codex exec ferdig: {ok:?}"));
        CODEX_BUSY.store(false, Ordering::SeqCst);
        FORCE.store(true, Ordering::SeqCst);
        // Vent til en eventuell runde er ferdig, og kjør så commit/push/PR med en gang.
        for _ in 0..30 {
            if !RUNNING.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        let m = tick(&app);
        match ok {
            Err(e) => {
                set_state(task, &format!("failed:Codex stopped: {e}"));
                *STATUS.lock().unwrap() = format!("Codex stopped: {e}. {m}");
            }
            Ok(()) if m.starts_with("Just now") => set_state(task, ""),
            Ok(()) if m.starts_with("Problem") => set_state(task, &format!("failed:{m}")),
            Ok(()) => set_state(task, "failed:Codex finished but changed no files, so nothing was pushed. Send it again with more detail."),
        }
    });
    Ok(true)
}

/// Asks the installed CLI which flags `codex exec` knows, so a renamed/removed flag never breaks tasks.
fn codex_help(bin: &Path) -> String {
    let mut c = Command::new(bin);
    c.args(["exec", "--help"]).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.output().map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))).unwrap_or_default()
}

fn run_codex(bin: &Path, dir: &Path, prompt: &str) -> Result<(), String> {
    let help = codex_help(bin);
    // Only pass flags the CLI lists (empty help = unknown, try everything). Order: most automatic first.
    let known = |f: &str| help.is_empty() || help.contains(f);
    let mut modes: Vec<Vec<&str>> = vec![];
    if known("--full-auto") {
        modes.push(vec!["--full-auto"]);
    }
    if known("--sandbox") {
        modes.push(vec!["--sandbox", "workspace-write"]);
    }
    modes.push(vec![]);
    let extra = known("--skip-git-repo-check");
    let mut last = Err("Codex didn't start".to_string());
    for m in modes {
        last = run_codex_with(bin, dir, prompt, &m, extra);
        match &last {
            // Flag rejected anyway: next spelling. Real errors (login, network) stop here and are shown.
            Err(e) if e.contains(CLI_USAGE_ERR) => continue,
            _ => break,
        }
    }
    last
}

const CLI_USAGE_ERR: &str = "unexpected argument";

fn run_codex_with(bin: &Path, dir: &Path, prompt: &str, mode: &[&str], skip_git: bool) -> Result<(), String> {
    use std::io::Write;
    let mut c = Command::new(bin);
    c.arg("exec").args(mode);
    if skip_git {
        c.arg("--skip-git-repo-check");
    }
    // The working directory is already `dir`, so no -C flag is needed.
    c.arg("-")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = c.spawn().map_err(|e| format!("couldn't start Codex: {e}"))?;
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(prompt.as_bytes());
    }
    // Les stderr i egen tråd så røret ikke fylles opp.
    let err = child.stderr.take();
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut s = String::new();
        if let Some(mut e) = err {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    // Høyst 45 minutter.
    let start = now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if now().saturating_sub(start) > 45 * 60 => {
                let _ = child.kill();
                return Err("it took more than 45 minutes".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_secs(5)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let errtxt = reader.join().unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        // Keep the error line itself ("unexpected argument ...") instead of only the trailing usage/help lines.
        let lines: Vec<&str> = errtxt.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let first = lines.iter().find(|l| l.contains(CLI_USAGE_ERR) || l.to_lowercase().starts_with("error"));
        let last: String = match first {
            Some(f) => f.to_string(),
            None => lines.iter().rev().take(3).rev().cloned().collect::<Vec<_>>().join(" | "),
        }
        .chars()
        .take(300)
        .collect();
        Err(if last.contains("login") || last.contains("auth") { format!("Codex isn't signed in ({last})") } else { last })
    }
}

// ---------------- git ----------------

struct Git {
    bin: PathBuf,
    auth: String,
}

impl Git {
    fn cmd(&self, dir: &Path, args: &[&str], net: bool) -> Result<String, String> {
        let mut c = Command::new(&self.bin);
        c.arg("-C").arg(dir);
        // Ingen innloggingsvinduer: tokenet sendes som header, credential-hjelperne er av.
        c.args(["-c", "credential.helper=", "-c", "core.quotepath=off"]);
        if net {
            c.arg("-c").arg(format!("http.https://github.com/.extraheader=AUTHORIZATION: basic {}", self.auth));
            c.args(["-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=30"]);
        }
        c.args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let out = c.output().map_err(|e| format!("git: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).to_string())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>();
            Err(format!("git {}: {err}", args.first().unwrap_or(&"")))
        }
    }
    fn ok(&self, dir: &Path, args: &[&str]) -> Result<String, String> {
        self.cmd(dir, args, false)
    }
    fn net(&self, dir: &Path, args: &[&str]) -> Result<String, String> {
        self.cmd(dir, args, true)
    }
}

fn git_bin() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "git.exe" } else { "git" };
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            let p = d.join(exe);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let mut c = vec![
        PathBuf::from(r"C:\Program Files\Git\cmd\git.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Git\cmd\git.exe"),
    ];
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        c.push(PathBuf::from(l).join(r"Programs\Git\cmd\git.exe"));
    }
    c.into_iter().find(|p| p.is_file())
}

fn is_our_repo(dir: &Path, repo: &str) -> bool {
    std::fs::read_to_string(dir.join(".git").join("config"))
        .map(|s| s.to_lowercase().contains(&repo.to_lowercase()))
        .unwrap_or(false)
}

/// Leter etter den lokale kopien: brukermappen (3 nivåer) og roten av diskene (2 nivåer).
fn find_repo(repo: &str) -> Option<PathBuf> {
    const SKIP: [&str; 10] = [
        "appdata", "windows", "program files", "program files (x86)", "programdata",
        "node_modules", "target", "recovery", "system volume information", "onedrivetemp",
    ];
    let mut bases: Vec<(PathBuf, u8)> = Vec::new();
    if let Some(h) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        bases.push((PathBuf::from(h), 3));
    }
    for d in ['C', 'D', 'E', 'F', 'G'] {
        bases.push((PathBuf::from(format!("{d}:\\")), 2));
    }
    let mut visited = 0u32;
    for (base, depth) in bases {
        let mut stack = vec![(base, 0u8)];
        while let Some((dir, lvl)) = stack.pop() {
            visited += 1;
            if visited > 6000 {
                return None;
            }
            if dir.join(".git").is_dir() {
                if is_our_repo(&dir, repo) {
                    return Some(dir);
                }
                continue;
            }
            if lvl >= depth {
                continue;
            }
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if name.starts_with('.') || name.starts_with('$') || SKIP.contains(&name.as_str()) {
                    continue;
                }
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    stack.push((e.path(), lvl + 1));
                }
            }
        }
    }
    None
}

fn folder(setting: &str, repo: &str) -> Option<PathBuf> {
    if !setting.trim().is_empty() {
        let p = PathBuf::from(setting.trim());
        let ok = p.join(".git").is_dir().then_some(p);
        *FOLDER.lock().unwrap() = ok.clone();
        return ok;
    }
    if let Some(p) = FOLDER.lock().unwrap().clone() {
        if p.join(".git").is_dir() {
            return Some(p);
        }
    }
    // Ikke funnet: let på nytt høyst hvert 30. minutt.
    {
        let mut last = LAST_SCAN.lock().unwrap();
        if now().saturating_sub(*last) < 30 * 60 {
            return None;
        }
        *last = now();
    }
    let found = find_repo(repo);
    if let Some(p) = &found {
        log(&format!("fant mappen {}", p.display()));
    }
    *FOLDER.lock().unwrap() = found.clone();
    found
}

fn setup_with(app: Option<&AppHandle>) -> Result<(Git, PathBuf), String> {
    let (repo, dir_setting) = match app {
        Some(a) => {
            let c = a.state::<SettingsState>().get().chat;
            (if c.repo.trim().is_empty() { "Rubselubs/privat-desktop".to_string() } else { c.repo.trim().to_string() }, c.repo_dir)
        }
        None => (String::new(), String::new()),
    };
    let tok = keys::get("github").ok_or("Waiting for a GitHub token (⚙).")?;
    let bin = git_bin().ok_or("Git isn't installed, so I can't push Codex's work. Install Git for Windows.")?;
    let dir = if repo.is_empty() {
        FOLDER.lock().unwrap().clone().ok_or("No folder yet.")?
    } else {
        folder(&dir_setting, &repo).ok_or("Couldn't find your privat-desktop folder. Set it under ⚙ → Codex folder.")?
    };
    let auth = base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{tok}"));
    Ok((Git { bin, auth }, dir))
}

/// Uten AppHandle: bruker mappen som allerede er funnet.
fn setup() -> Option<(Git, PathBuf)> {
    setup_with(None).ok()
}

// ---------------- én runde ----------------

fn run(app: &AppHandle) -> Result<String, String> {
    let repo = repo_of(app);
    let (g, dir) = setup_with(Some(app))?;
    g.net(&dir, &["fetch", "--prune", "--quiet", "origin"])?;
    let mut done: Vec<String> = Vec::new();
    let mut fresh: Vec<String> = Vec::new();
    let mut errs: Vec<String> = Vec::new();

    // 1. Ucommittet Codex-arbeid (hovedmappen og evt. Codex-worktrees).
    for wt in worktrees(&g, &dir) {
        match commit_dirty(&g, &wt, &repo) {
            Ok(Some(b)) => {
                done.push(format!("saved Codex's changes as {b}"));
                fresh.push(b);
            }
            Ok(None) => {}
            Err(e) => {
                log(&e);
                errs.push(e);
            }
        }
    }

    // 2. Push codex/-grener som mangler på GitHub, og 3. åpne PR.
    let mut waiting = false;
    for (b, sha) in push_branches(&g, &dir, &fresh, &mut waiting, &mut errs) {
        match tauri::async_runtime::block_on(ensure_pr(&repo, &b, &sha)) {
            Ok(Some(n)) => done.push(format!("opened PR #{n} for {b}")),
            Ok(None) => {}
            Err(e) => {
                log(&e);
                errs.push(e);
            }
        }
    }

    // 4. Hold main oppdatert når ingen jobber i mappen.
    sync_main(&g, &dir);

    FORCE.store(false, Ordering::SeqCst);
    if !errs.is_empty() {
        return Err(format!("Problem: {}", errs.join("; ")));
    }
    if CODEX_BUSY.load(Ordering::SeqCst) {
        return Ok("Codex is working on the task in the background …".into());
    }
    if !done.is_empty() {
        let m = done.join(", ");
        log(&m);
        return Ok(format!("Just now: {m}."));
    }
    if waiting {
        return Ok("Codex is working. I'll save and push its changes when it has been quiet for 8 minutes.".into());
    }
    Ok(format!("Watching {} for Codex's work.", dir.display()))
}

fn worktrees(g: &Git, dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![dir.to_path_buf()];
    if let Ok(s) = g.ok(dir, &["worktree", "list", "--porcelain"]) {
        for l in s.lines() {
            if let Some(p) = l.strip_prefix("worktree ") {
                let p = PathBuf::from(p.trim());
                if p.is_dir() && !out.iter().any(|o| same(o, &p)) {
                    out.push(p);
                }
            }
        }
    }
    out
}

fn same(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    n(a) == n(b)
}

fn current_task(repo: &str) -> Option<(u64, String)> {
    if let Some(t) = TASK.lock().unwrap().clone() {
        return Some(t);
    }
    // Appen ble startet på nytt: ta den nyeste åpne Codex-oppgaven.
    let v = tauri::async_runtime::block_on(gh(
        reqwest::Method::GET,
        &format!("/repos/{repo}/issues?state=open&labels=codex&sort=created&direction=desc&per_page=5"),
        None,
    ))
    .ok()?;
    v.as_array()?
        .iter()
        .find(|i| i.get("pull_request").is_none())
        .map(|i| (i["number"].as_u64().unwrap_or(0), i["title"].as_str().unwrap_or("").to_string()))
        .filter(|t| t.0 > 0)
}

/// Committer endringer som har stått stille i QUIET_SECS. Gir grenen tilbake.
fn commit_dirty(g: &Git, wt: &Path, repo: &str) -> Result<Option<String>, String> {
    let st = g.ok(wt, &["status", "--porcelain", "-z", "--untracked-files=all"])?;
    if st.trim().is_empty() {
        return Ok(None);
    }
    // Nyeste endrede fil: fortsatt i arbeid?
    let mut newest = 0u64;
    for e in st.split('\0') {
        let Some(rel) = e.get(3..).filter(|r| !r.is_empty()) else { continue };
        let path = wt.join(rel);
        let t = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        newest = newest.max(t);
    }
    if CODEX_BUSY.load(Ordering::SeqCst) {
        return Ok(None);
    }
    if !FORCE.load(Ordering::SeqCst) && now().saturating_sub(newest) < QUIET_SECS {
        return Ok(None);
    }
    let head = g.ok(wt, &["rev-parse", "--abbrev-ref", "HEAD"])?.trim().to_string();
    let (branch, msg) = if head.starts_with("codex/") {
        (head.clone(), "Codex changes".to_string())
    } else {
        // Endringer på main (eller løs HEAD): bare hvis vi vet hvilken oppgave det gjelder.
        let Some((n, title)) = current_task(repo) else { return Ok(None) };
        let mut b = format!("codex/task-{n}");
        if g.ok(wt, &["rev-parse", "--verify", "-q", &format!("refs/heads/{b}")]).is_ok() {
            b = format!("codex/task-{n}-{}", now() % 100_000);
        }
        g.ok(wt, &["checkout", "--quiet", "-b", &b])?;
        (b, format!("{title} (#{n})"))
    };
    g.ok(wt, &["add", "-A"])?;
    g.ok(
        wt,
        &[
            "-c", "user.name=Codex via Artex",
            "-c", "user.email=Rubselubs@users.noreply.github.com",
            "commit", "--quiet", "--no-verify", "-m", &msg,
        ],
    )?;
    Ok(Some(branch))
}

/// Pusher codex/-grener med nye commits. Gir (gren, sha) for grener som er på GitHub.
fn push_branches(g: &Git, dir: &Path, fresh: &[String], waiting: &mut bool, errs: &mut Vec<String>) -> Vec<(String, String)> {
    let mut ready = Vec::new();
    let Ok(list) = g.ok(dir, &["for-each-ref", "--format=%(refname:short)%09%(objectname)%09%(committerdate:unix)", "refs/heads/codex/"]) else {
        return ready;
    };
    for l in list.lines() {
        let mut p = l.split('\t');
        let (Some(b), Some(sha), Some(t)) = (p.next(), p.next(), p.next()) else { continue };
        let age = now().saturating_sub(t.trim().parse().unwrap_or(0));
        if age > MAX_AGE_SECS {
            continue;
        }
        let ahead = g.ok(dir, &["rev-list", "--count", &format!("refs/remotes/origin/main..{sha}")]).unwrap_or_default();
        if ahead.trim() == "0" || ahead.trim().is_empty() {
            continue; // allerede i main (eller ingenting nytt)
        }
        let remote = g.ok(dir, &["rev-parse", "--verify", "-q", &format!("refs/remotes/origin/{b}")]).map(|s| s.trim().to_string());
        match remote {
            Ok(r) if r == sha => {
                ready.push((b.to_string(), sha.to_string()));
                continue;
            }
            Ok(r) => {
                if g.ok(dir, &["merge-base", "--is-ancestor", &r, sha]).is_err() {
                    log(&format!("{b} har gått i hver sin retning lokalt og på GitHub; rører den ikke"));
                    continue;
                }
            }
            Err(_) => {}
        }
        // Codex committer selv? Vent til den har vært stille en stund.
        if !fresh.iter().any(|f| f == b) && age < QUIET_SECS {
            *waiting = true;
            continue;
        }
        match g.net(dir, &["push", "--quiet", "origin", &format!("refs/heads/{b}:refs/heads/{b}")]) {
            Ok(_) => {
                log(&format!("pushet {b}"));
                ready.push((b.to_string(), sha.to_string()));
            }
            Err(e) => {
                log(&e);
                errs.push(e);
            }
        }
    }
    ready
}

/// Åpner PR hvis grenen ikke har en (og ikke ble lukket med akkurat denne koden).
async fn ensure_pr(repo: &str, branch: &str, sha: &str) -> Result<Option<u64>, String> {
    let owner = repo.split('/').next().unwrap_or("");
    let v = gh(reqwest::Method::GET, &format!("/repos/{repo}/pulls?state=all&head={owner}:{branch}&per_page=20"), None).await?;
    let prs = v.as_array().cloned().unwrap_or_default();
    if prs.iter().any(|p| p["state"].as_str() == Some("open") || p["head"]["sha"].as_str() == Some(sha)) {
        return Ok(None);
    }
    open_pr(repo, branch).await.map(Some)
}

/// Ren mappe: gå tilbake til main når Codex-grenen er merget, og hent nyeste main.
fn sync_main(g: &Git, dir: &Path) {
    let clean = g
        .ok(dir, &["status", "--porcelain", "--untracked-files=no"])
        .map(|s| s.trim().is_empty())
        .unwrap_or(false);
    if !clean {
        return;
    }
    let head = g.ok(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default().trim().to_string();
    if head.starts_with("codex/") {
        let ahead = g.ok(dir, &["rev-list", "--count", "refs/remotes/origin/main..HEAD"]).unwrap_or_default();
        if ahead.trim() != "0" {
            return; // ikke merget ennå
        }
        if g.ok(dir, &["checkout", "--quiet", "main"]).is_err() {
            return;
        }
    } else if head != "main" {
        return;
    }
    let _ = g.ok(dir, &["merge", "--ff-only", "--quiet", "refs/remotes/origin/main"]);
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobb_holder_oppdateringer_men_ikke_for_alltid() {
        assert!(!job_running(0, 1_000_000));
        assert!(job_running(1_000_000, 1_000_000));
        assert!(job_running(1_000_000, 1_000_000 + 46 * 60)); // Codex på maks tid, push gjenstår
        assert!(!job_running(1_000_000, 1_000_000 + JOB_MAX_SECS)); // hengt
    }

    #[test]
    fn jobben_slippes_selv_om_traaden_krasjer() {
        JOB_SINCE.store(now(), Ordering::SeqCst);
        assert!(job_active());
        let _ = std::thread::spawn(|| {
            let _job = JobGuard;
            panic!("test");
        })
        .join();
        assert!(!job_active());
    }
}
