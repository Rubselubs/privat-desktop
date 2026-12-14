//! Fra talt kommando til handling: Groq gjør teksten om til
//! {"action": ..., "target": ..., "reply": ...}, og vi utfører den.

use tauri::{AppHandle, Emitter, Manager};

const SYSTEM: &str = r#"You turn a spoken voice command for a Windows gaming PC assistant called Jarvis into JSON. The command is usually Norwegian, sometimes English, and may have speech-to-text errors: guess what the user meant.
Return ONLY a JSON object: {"action": "...", "target": "...", "reply": "..."}
Actions:
- "launch": open/start/play a program or game on the PC. target = its official name with correct spelling (e.g. "Arena Breakout Infinite", "Black Desert", "Discord", "Steam", "Spotify", "File Explorer").
- "youtube_channel": wants to watch / see / check out a YouTuber or streamer (not a specific video). target = the creator's name (e.g. "CaseOh").
- "youtube_search": a specific video, song, trailer or topic on YouTube. target = search query.
- "open_url": open a specific website. target = full URL starting with https://
- "web_search": search the web / Google for something. target = search query.
- "media": control the music. target = "play_pause", "next" or "previous".
- "ask": a question or request that needs an answer from an AI (facts, help, advice). target = the question, as said.
- "task": the user wants a change, fix or new feature made to the Privat Desktop app itself ("make a task", "lag en oppgave", "fix the dock so ...", "add a button that ..."). target = the request, as said.
- "none": not a command or makes no sense. target = "".
reply = a very short Norwegian confirmation, e.g. "Starter Arena Breakout Infinite", "Åpner CaseOh på YouTube", "Spør AI-chatten", "Lager oppgave".
Examples:
"åpne Arena Breakout" -> {"action":"launch","target":"Arena Breakout Infinite","reply":"Starter Arena Breakout Infinite"}
"jeg vil se på CaseOh" -> {"action":"youtube_channel","target":"CaseOh","reply":"Åpner CaseOh på YouTube"}
"spill neste sang" -> {"action":"media","target":"next","reply":"Neste sang"}
"hvor mye er klokka i Tokyo" -> {"action":"ask","target":"hvor mye er klokka i Tokyo","reply":"Spør AI-chatten"}
"lag en oppgave: musikkpanelet skal vise albumcover større" -> {"action":"task","target":"musikkpanelet skal vise albumcover større","reply":"Lager oppgave"}"#;

pub fn run(app: &AppHandle, cmd: &str) -> Result<String, String> {
    let v = tauri::async_runtime::block_on(crate::modules::chat::providers::jarvis_intent(SYSTEM, cmd))?;
    let action = v["action"].as_str().unwrap_or("none").to_string();
    let target = v["target"].as_str().unwrap_or("").trim().to_string();
    let reply = v["reply"].as_str().unwrap_or("").trim().to_string();
    log::info!("Jarvis: «{cmd}» → {action} «{target}»");
    let or = |d: String| if reply.is_empty() { d } else { reply.clone() };
    match action.as_str() {
        "launch" => {
            let (name, how) = find_app(app, &target).ok_or_else(|| format!("Couldn't find “{target}” on the PC"))?;
            start(&how)?;
            Ok(format!("Starter {name}"))
        }
        "youtube_channel" => {
            let url = youtube_channel(&target);
            open_url(&url)?;
            Ok(or(format!("Opening {target} on YouTube")))
        }
        "youtube_search" => {
            open_url(&format!("https://www.youtube.com/results?search_query={}", enc(&target)))?;
            Ok(or(format!("Searching for “{target}” on YouTube")))
        }
        "open_url" => {
            let url = if target.starts_with("https://") || target.starts_with("http://") {
                target.clone()
            } else {
                format!("https://{}", target.trim_start_matches('/'))
            };
            open_url(&url)?;
            Ok(or(format!("Opening {url}")))
        }
        "web_search" => {
            open_url(&format!("https://www.google.com/search?q={}", enc(&target)))?;
            Ok(or(format!("Searching for “{target}”")))
        }
        "media" => {
            media_key(&target);
            Ok(or("OK".into()))
        }
        "ask" => {
            let q = if target.is_empty() { cmd.to_string() } else { target.clone() };
            let existed = app.get_webview_window("chat").is_some();
            let _ = crate::panels::show_panel(app, "chat");
            // Gi chatten tid til å laste hvis den nettopp ble åpnet.
            std::thread::sleep(std::time::Duration::from_millis(if existed { 300 } else { 2500 }));
            let _ = app.emit_to("chat", "chat-ask", q);
            Ok(or("Asking the AI".into()))
        }
        "task" => {
            let q = if target.is_empty() { cmd.to_string() } else { target.clone() };
            let existed = app.get_webview_window("chat").is_some();
            let _ = crate::panels::show_panel(app, "chat");
            std::thread::sleep(std::time::Duration::from_millis(if existed { 300 } else { 2500 }));
            // Bare et utkast: du ser det og trykker Send selv.
            let _ = app.emit_to("chat", "dispatch-draft", q);
            Ok("Task drafted in the Tasks panel".into())
        }
        _ => Err(format!("Didn't understand “{cmd}”")),
    }
}

fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

pub(crate) fn open_url(url: &str) -> Result<(), String> {
    if url.contains('"') || !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("steam://")) {
        return Err("Ugyldig lenke".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe").arg(url).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Prøver å finne kanalen direkte (første kanal i YouTube-søket). Ellers: kanalsøk.
fn youtube_channel(name: &str) -> String {
    let search = format!("https://www.youtube.com/results?search_query={}&sp=EgIQAg%3D%3D", enc(name));
    let fetch = async {
        let resp = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(6))
            .build()
            .ok()?
            .get(&search)
            // Hopp over samtykke-siden (bare nødvendige informasjonskapsler).
            .header("Cookie", "SOCS=CAI")
            .header("Accept-Language", "en-US,en;q=0.8")
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
            .send()
            .await
            .ok()?;
        let html = resp.text().await.ok()?;
        channel_from_html(&html)
    };
    match tauri::async_runtime::block_on(fetch) {
        Some(path) => format!("https://www.youtube.com{path}"),
        None => search,
    }
}

fn channel_from_html(html: &str) -> Option<String> {
    let at = html.find("\"channelRenderer\"")?;
    let rest = &html[at..html.len().min(at + 6000)];
    let key = "\"canonicalBaseUrl\":\"";
    let i = rest.find(key)? + key.len();
    let path = &rest[i..i + rest[i..].find('"')?];
    (path.starts_with("/@") || path.starts_with("/channel/") || path.starts_with("/c/")).then(|| path.to_string())
}

#[cfg(windows)]
fn media_key(what: &str) {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let vk = match what {
        "next" => VK_MEDIA_NEXT_TRACK,
        "previous" => VK_MEDIA_PREV_TRACK,
        _ => VK_MEDIA_PLAY_PAUSE,
    };
    let k = |up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() },
        },
    };
    unsafe {
        SendInput(&[k(false), k(true)], std::mem::size_of::<INPUT>() as i32);
    }
}
#[cfg(not(windows))]
fn media_key(_what: &str) {}

// ---------------- Finne programmer og spill ----------------

pub(crate) enum How {
    Steam(String),
    Path(String),
}

pub(crate) fn start(how: &How) -> Result<(), String> {
    match how {
        How::Steam(id) => open_url(&format!("steam://rungameid/{id}")),
        How::Path(p) => crate::modules::dock::launch_path(p),
    }
}

pub(crate) fn find_app(app: &AppHandle, target: &str) -> Option<(String, How)> {
    if target.trim().is_empty() {
        return None;
    }
    let mut list: Vec<(String, How, i32)> = Vec::new();
    for (name, id) in steam_games() {
        list.push((name, How::Steam(id), 6));
    }
    for a in app.state::<crate::settings::SettingsState>().get().dock.apps {
        list.push((a.name, How::Path(a.path), 4));
    }
    for (name, path) in start_menu() {
        list.push((name, How::Path(path), 0));
    }
    let mut best: Option<(i32, usize)> = None;
    for (i, (name, _, bonus)) in list.iter().enumerate() {
        let s = score(target, name);
        if s >= 50 && best.map_or(true, |(b, _)| s + bonus > b) {
            best = Some((s + bonus, i));
        }
    }
    let (_, i) = best?;
    let (name, how, _) = list.swap_remove(i);
    Some((name, how))
}

fn norm(s: &str) -> String {
    let t: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 0–100: hvor godt navnet passer det du sa.
pub fn score(q: &str, name: &str) -> i32 {
    let (q, n) = (norm(q), norm(name));
    if q.is_empty() || n.is_empty() {
        return 0;
    }
    if ["uninstall", "avinstaller", "readme", "manual", "documentation", "website", "help", "release notes"]
        .iter()
        .any(|w| n.contains(w))
    {
        return 0;
    }
    if q == n {
        return 100;
    }
    let (cq, cn) = (q.replace(' ', ""), n.replace(' ', ""));
    if cq == cn {
        return 95;
    }
    if cn.len() >= 4 && cq.len() >= 4 && (cn.starts_with(&cq) || cq.starts_with(&cn)) {
        return 85;
    }
    if cq.len() >= 4 && cn.contains(&cq) {
        return 75;
    }
    let qt: Vec<&str> = q.split(' ').collect();
    let nt: Vec<&str> = n.split(' ').collect();
    // Forkortelser: «bdo» = Black Desert Online.
    let initials: String = nt.iter().filter_map(|t| t.chars().next()).collect();
    if cq.len() >= 2 && initials == cq {
        return 70;
    }
    let hit = |t: &&str, other: &[&str]| other.iter().any(|x| x == t || (t.len() >= 3 && x.starts_with(*t)) || (x.len() >= 3 && t.starts_with(*x)));
    let mq = qt.iter().filter(|t| hit(t, &nt)).count() as f32;
    let mn = nt.iter().filter(|t| hit(t, &qt)).count() as f32;
    (60.0 * mq / qt.len() as f32 + 30.0 * mn / nt.len() as f32) as i32
}

/// Installerte Steam-spill: (navn, appid).
fn steam_games() -> Vec<(String, String)> {
    let Some(root) = steam_path() else { return Vec::new() };
    let mut libs = vec![root.clone()];
    if let Ok(vdf) = std::fs::read_to_string(format!("{root}/steamapps/libraryfolders.vdf")) {
        for line in vdf.lines() {
            if let Some(p) = vdf_value(line, "path") {
                libs.push(p.replace("\\\\", "\\"));
            }
        }
    }
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for lib in libs {
        let Ok(dir) = std::fs::read_dir(std::path::Path::new(&lib).join("steamapps")) else { continue };
        for e in dir.flatten() {
            let f = e.file_name().to_string_lossy().to_string();
            if !(f.starts_with("appmanifest_") && f.ends_with(".acf")) {
                continue;
            }
            let Ok(t) = std::fs::read_to_string(e.path()) else { continue };
            let id = t.lines().find_map(|l| vdf_value(l, "appid"));
            let name = t.lines().find_map(|l| vdf_value(l, "name"));
            if let (Some(id), Some(name)) = (id, name) {
                let low = name.to_lowercase();
                if ["redistributable", "steamworks", "proton", "steam linux runtime", "steamvr"].iter().any(|w| low.contains(w)) {
                    continue;
                }
                if seen.insert(id.clone()) {
                    out.push((name, id));
                }
            }
        }
    }
    out
}

/// Linje som `"name"		"Arena Breakout: Infinite"` → verdien.
fn vdf_value(line: &str, key: &str) -> Option<String> {
    let l = line.trim();
    let k = format!("\"{key}\"");
    if !l.to_lowercase().starts_with(&k) {
        return None;
    }
    let rest = l[k.len()..].trim();
    let v = rest.strip_prefix('"')?.strip_suffix('"')?;
    Some(v.to_string())
}

#[cfg(windows)]
pub(crate) fn steam_path() -> Option<String> {
    use windows::core::w;
    use windows::Win32::System::Registry::*;
    let mut buf = [0u16; 520];
    let mut size = (buf.len() * 2) as u32;
    unsafe {
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            w!("SteamPath"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        );
        if r.is_err() {
            return None;
        }
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..n]))
}
#[cfg(not(windows))]
pub(crate) fn steam_path() -> Option<String> {
    None
}

/// Snarveier i Start-menyen (for alle brukere og for deg): (navn, sti).
pub(crate) fn start_menu() -> Vec<(String, String)> {
    let mut roots = Vec::new();
    if let Ok(p) = std::env::var("ProgramData") {
        roots.push(format!("{p}\\Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Ok(p) = std::env::var("APPDATA") {
        roots.push(format!("{p}\\Microsoft\\Windows\\Start Menu\\Programs"));
    }
    let mut out = Vec::new();
    for r in roots {
        walk(std::path::Path::new(&r), 0, &mut out);
    }
    out
}

fn walk(dir: &std::path::Path, depth: u32, out: &mut Vec<(String, String)>) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, depth + 1, out);
        } else if let Some(ext) = p.extension().and_then(|x| x.to_str()) {
            if ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("url") {
                if let Some(stem) = p.file_stem().and_then(|x| x.to_str()) {
                    out.push((stem.to_string(), p.to_string_lossy().to_string()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scores() {
        assert!(score("Arena Breakout Infinite", "Arena Breakout: Infinite") >= 95);
        assert!(score("Arena Breakout", "Arena Breakout: Infinite") >= 85);
        assert!(score("bdo", "Black Desert Online") >= 70);
        assert!(score("Discord", "Discord") == 100);
        assert!(score("Steam", "Uninstall Steam") == 0);
        assert!(score("Black Desert", "Black Desert") > score("Black Desert", "Desert Strike"));
        assert!(score("CaseOh", "Calculator") < 50);
    }
    #[test]
    fn vdf() {
        assert_eq!(vdf_value("\t\t\"name\"\t\t\"Arena Breakout: Infinite\"", "name").as_deref(), Some("Arena Breakout: Infinite"));
        assert_eq!(vdf_value("\t\"path\"\t\t\"D:\\\\SteamLibrary\"", "path").as_deref(), Some("D:\\\\SteamLibrary"));
    }
    #[test]
    fn channel() {
        let h = r#"..."channelRenderer":{"channelId":"UC1","title":{"simpleText":"caseoh"},"navigationEndpoint":{"browseEndpoint":{"browseId":"UC1","canonicalBaseUrl":"/@caseoh_"}}}"#;
        assert_eq!(channel_from_html(h).as_deref(), Some("/@caseoh_"));
    }
}
