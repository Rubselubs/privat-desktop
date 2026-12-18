//! YouTube Music-broen via "native messaging" i Brave.
//!
//! Brave sine skjold (Shields) og lokalvert-sperre stopper at utvidelsen snakker med
//! http://127.0.0.1:47811 direkte (Ruben sin logg: "bro: aldri sett"). Native messaging går
//! utenom nettverket: Brave starter Artex.exe selv med `chrome-extension://<id>/` som argument,
//! og utvidelsen sender meldinger på stdin/stdout. Denne lille prosessen sender dem videre til
//! appen som kjører (samme lokale port, men fra et vanlig program, som Brave ikke blander seg i).
//!
//! Melding inn:  {"id": n, "body": {...samme som før...}}
//! Melding ut:   {"id": n, "r": {"cmds": [...]}}  eller  {"id": n, "r": null} hvis appen ikke svarer.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const HOST: &str = "com.artex.ytm";

/// Startet Brave oss som native messaging-vert?
pub fn requested() -> bool {
    std::env::args().skip(1).any(|a| a.starts_with("chrome-extension://"))
}

/// Kjør som vert til Brave lukker forbindelsen. Kalles før resten av appen starter.
pub fn run_host() {
    crate::logfile::write("musikk: Brave koblet til YouTube Music-broen (native messaging)");
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let mut inp = std::io::stdin().lock();
    loop {
        let mut len = [0u8; 4];
        if inp.read_exact(&mut len).is_err() {
            return; // Brave lukket forbindelsen
        }
        let n = u32::from_le_bytes(len) as usize;
        if n > 4 * 1024 * 1024 {
            return;
        }
        let mut buf = vec![0u8; n];
        if inp.read_exact(&mut buf).is_err() {
            return;
        }
        let Ok(msg) = serde_json::from_slice::<Value>(&buf) else { continue };
        let out = out.clone();
        // Hver melding på egen tråd: en long-poll (opptil 20 s) skal ikke holde igjen de andre.
        std::thread::spawn(move || {
            let body = &msg["body"];
            let r = post(body);
            if r.is_none() && body["wait"].as_bool().unwrap_or(false) {
                std::thread::sleep(Duration::from_secs(3)); // appen kjører ikke: ikke mas
            }
            let reply = json!({ "id": msg["id"], "r": r }).to_string();
            let mut o = out.lock().unwrap();
            let _ = o.write_all(&(reply.len() as u32).to_le_bytes());
            let _ = o.write_all(reply.as_bytes());
            let _ = o.flush();
        });
    }
}

/// Send til appens bro på 127.0.0.1 (samme som utvidelsen gjorde før).
fn post(body: &Value) -> Option<Value> {
    use std::net::TcpStream;
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], super::bridge::PORT));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(30))).ok()?;
    let b = body.to_string();
    let req = format!(
        "POST /ytm HTTP/1.1\r\nHost: 127.0.0.1\r\nX-PD: 1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
        b.len()
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).ok()?;
    let i = resp.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    if !resp.starts_with(b"HTTP/1.1 200") {
        return None;
    }
    serde_json::from_slice(&resp[i..]).ok()
}

/// ID-en Chrome/Brave gir en upakket utvidelse: SHA-256 av mappestien (UTF-16 på Windows,
/// stor stasjonsbokstav), de første 32 hex-tegnene med 0-f byttet til a-p.
pub fn unpacked_id(dir: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let mut p = dir.to_string_lossy().trim_end_matches('\\').to_string();
    if p.as_bytes().get(1) == Some(&b':') {
        p = p[..1].to_uppercase() + &p[1..];
    }
    let bytes: Vec<u8> = if cfg!(windows) {
        p.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    } else {
        p.into_bytes()
    };
    let h = Sha256::digest(&bytes);
    h.iter()
        .take(16)
        .flat_map(|b| [b >> 4, b & 0xf])
        .map(|x| (b'a' + x) as char)
        .collect()
}

/// Registrer verten for Brave: manifest-fil + registernøkkel. Trygt å kjøre ved hver oppstart.
#[cfg(windows)]
pub fn register(ids: &[String]) {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::*;
    if ids.is_empty() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let mut origins: Vec<String> = ids.iter().map(|i| format!("chrome-extension://{i}/")).collect();
    origins.sort();
    origins.dedup();
    let manifest = json!({
        "name": HOST,
        "description": "Artex: YouTube Music bridge for the music panel",
        "path": exe.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": origins,
    });
    let file = crate::logfile::dir().join("artex-ytm-host.json");
    let text = serde_json::to_string_pretty(&manifest).unwrap_or_default();
    let changed = std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str());
    if changed && std::fs::write(&file, &text).is_err() {
        return;
    }
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let path = wide(&format!("Software\\BraveSoftware\\Brave-Browser\\NativeMessagingHosts\\{HOST}"));
    let val = wide(&file.to_string_lossy());
    unsafe {
        let mut k = HKEY::default();
        if RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()), &mut k).is_ok() {
            let data = std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
            let _ = RegSetValueExW(k, PCWSTR::null(), None, REG_SZ, Some(data));
            let _ = RegCloseKey(k);
        }
    }
    if changed {
        crate::logfile::write(&format!("musikk: registrerte YouTube Music-broen for Brave ({} utvidelse(r))", origins.len()));
    }
}

#[cfg(not(windows))]
pub fn register(_ids: &[String]) {}

#[cfg(test)]
mod tests {
    #[test]
    fn id_shape() {
        let id = super::unpacked_id(std::path::Path::new("c:\\x\\Stil"));
        assert_eq!(id.len(), 32);
        assert!(id.chars().all(|c| ('a'..='p').contains(&c)));
        assert_eq!(id, super::unpacked_id(std::path::Path::new("C:\\x\\Stil\\")));
    }
}
