//! Spillelister for musikkpanelet.
//!
//! Lista lages av seg selv fra nettleserloggen (sider på
//! music.youtube.com/playlist?list=… du har besøkt, nyeste først), pluss lenker
//! du har limt inn selv. Et klikk starter YouTube Music-appen på den lista.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Playlist {
    /// list=-ID-en, f.eks. "PL…" eller "LM" (likte sanger)
    pub id: String,
    pub name: String,
}

/// Henter list=-ID-en fra en lenke (eller godtar en ren ID).
pub fn parse_id(s: &str) -> Option<String> {
    let s = s.trim();
    let id = match s.find("list=") {
        Some(i) => s[i + 5..].split(['&', '#', ' ']).next().unwrap_or(""),
        None if !s.contains('/') && !s.contains('?') => s,
        None => "",
    };
    (id.len() >= 2 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).then(|| id.to_string())
}

fn history_files() -> Vec<PathBuf> {
    let Ok(la) = std::env::var("LOCALAPPDATA") else { return Vec::new() };
    let la = PathBuf::from(la);
    let mut out = Vec::new();
    for ud in ["BraveSoftware\\Brave-Browser\\User Data", "Google\\Chrome\\User Data", "Microsoft\\Edge\\User Data"] {
        let Ok(rd) = std::fs::read_dir(la.join(ud)) else { continue };
        for e in rd.flatten() {
            let h = e.path().join("History");
            if h.is_file() {
                out.push(h);
            }
        }
    }
    out
}

/// Spillelister fra nettleserloggen, nyeste først.
pub fn from_history() -> Vec<Playlist> {
    let mut found: Vec<(i64, Playlist)> = Vec::new();
    let tmp = std::env::temp_dir().join("privat-desktop-history.db");
    for f in history_files() {
        // Nettleseren holder fila åpen, så vi leser en kopi.
        if std::fs::copy(&f, &tmp).is_err() {
            continue;
        }
        let Ok(db) = rusqlite::Connection::open_with_flags(&tmp, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else {
            continue;
        };
        let Ok(mut q) = db.prepare(
            "SELECT url, title, last_visit_time FROM urls \
             WHERE url LIKE 'https://music.youtube.com/playlist?list=%' \
             ORDER BY last_visit_time DESC LIMIT 80",
        ) else {
            continue;
        };
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)));
        if let Ok(rows) = rows {
            for (url, title, t) in rows.flatten() {
                let Some(id) = parse_id(&url) else { continue };
                let name = title.trim().trim_end_matches("- YouTube Music").trim().to_string();
                let name = match (name.as_str(), id.as_str()) {
                    (_, "LM") => "Liked music".to_string(),
                    ("" | "YouTube Music", _) => continue,
                    _ => name,
                };
                found.push((t, Playlist { id, name }));
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<Playlist> = Vec::new();
    for (_, p) in found {
        if !out.iter().any(|x| x.id == p.id) {
            out.push(p);
        }
    }
    out.truncate(30);
    out
}

/// Starter YouTube Music-appen på spillelista (lukker appen først, ellers åpner
/// nettleseren et vindu til). Uten app: åpner lenken i standardnettleseren.
pub fn play(id: &str) -> Result<(), String> {
    let url = format!("https://music.youtube.com/watch?list={id}");
    #[cfg(windows)]
    {
        if let Some((exe, args)) = app_shortcut() {
            super::ytm::close_app_windows();
            let mut a: Vec<String> = args.split_whitespace().map(|s| s.trim_matches('"').to_string()).collect();
            a.push(format!("--app-launch-url-for-shortcuts-menu-item={url}"));
            return std::process::Command::new(exe).args(a).spawn().map(|_| ()).map_err(|e| e.to_string());
        }
        std::process::Command::new("explorer.exe").arg(&url).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("Only available on Windows".into())
    }
}

/// Finnes YouTube Music-appen (Brave-snarveien i Start-menyen)?
pub fn has_app() -> bool {
    #[cfg(windows)]
    return app_shortcut().is_some();
    #[cfg(not(windows))]
    false
}

/// Start YouTube Music-appen (ingenting spiller, og du trykker play i panelet).
pub fn open_app() -> Result<(), String> {
    #[cfg(windows)]
    {
        let (exe, args) = app_shortcut().ok_or("Couldn't find the YouTube Music app. Open it in Brave once.")?;
        let a: Vec<String> = args.split_whitespace().map(|s| s.trim_matches('"').to_string()).collect();
        return std::process::Command::new(exe).args(a).spawn().map(|_| ()).map_err(|e| e.to_string());
    }
    #[cfg(not(windows))]
    Err("Only available on Windows".into())
}

/// Snarveien til YouTube Music-appen i Start-menyen: (program, argumenter).
#[cfg(windows)]
fn app_shortcut() -> Option<(String, String)> {
    let mut roots = Vec::new();
    for (var, sub) in [("APPDATA", ""), ("ProgramData", "")] {
        if let Ok(v) = std::env::var(var) {
            roots.push(PathBuf::from(v).join("Microsoft\\Windows\\Start Menu\\Programs").join(sub));
        }
    }
    fn walk(dir: &std::path::Path, depth: u32) -> Option<(String, String)> {
        for e in std::fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 2 {
                    if let Some(r) = walk(&p, depth + 1) {
                        return Some(r);
                    }
                }
                continue;
            }
            let name = p.file_name()?.to_string_lossy().to_lowercase();
            if name.ends_with(".lnk") && name.contains("youtube music") {
                if let Some((t, a)) = crate::modules::dock::win::link_target_args(&p.to_string_lossy()) {
                    if a.contains("--app-id=") && !t.is_empty() {
                        return Some((t, a));
                    }
                }
            }
        }
        None
    }
    roots.iter().find_map(|r| walk(r, 0))
}
