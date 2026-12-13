//! Bro til YouTube Music via Jarvis-utvidelsen i Brave (brave-theme/stil/spiller*.js).
//!
//! Utvidelsen spør http://127.0.0.1:47811/ytm med status (gjenta-modus, om noe spiller,
//! spillelistene i biblioteket). Vi holder svaret i opptil 20 s til panelet har en kommando
//! (long-poll), så det virker også når YouTube Music ligger i bakgrunnen (der Brave
//! bremser tidtakere til én gang i minuttet).
//! Krever headeren X-PD, så vanlige nettsider ikke kan sende kommandoer (de får ikke
//! lov til å sende egne headere uten at vi svarer på forhåndssjekken, og det gjør vi ikke).

use super::playlists::Playlist;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

pub const PORT: u16 = 47811;

struct Bridge {
    seen: Option<Instant>,
    playing_seen: Option<Instant>,
    repeat: Option<String>,
    playlists: Vec<Playlist>,
    queue: Vec<Value>,
    /// Ventende forespørsler fra utvidelsen akkurat nå.
    waiting: u32,
    version: String,
}

static B: Mutex<Bridge> = Mutex::new(Bridge {
    seen: None,
    playing_seen: None,
    repeat: None,
    playlists: Vec::new(),
    queue: Vec::new(),
    waiting: 0,
    version: String::new(),
});
static WAKE: Condvar = Condvar::new();
const HOLD: Duration = Duration::from_secs(20);

/// Er utvidelsen koblet til (venter på oss nå, eller meldte seg nylig)?
pub fn alive() -> bool {
    let b = B.lock().unwrap();
    b.waiting > 0 || b.seen.is_some_and(|t| t.elapsed() < Duration::from_secs(25))
}

/// Har utvidelsen meldt seg siden appen startet? Og hvilken versjon.
pub fn ever_seen() -> Option<String> {
    let b = B.lock().unwrap();
    b.seen.map(|_| b.version.clone())
}

pub fn repeat() -> Option<String> {
    B.lock().unwrap().repeat.clone()
}

pub fn playlists() -> Vec<Playlist> {
    B.lock().unwrap().playlists.clone()
}

pub fn send(cmd: Value) {
    let mut b = B.lock().unwrap();
    b.queue.push(cmd);
    b.queue.truncate(8);
    WAKE.notify_all();
}

pub fn start() {
    std::thread::spawn(|| {
        let Ok(l) = TcpListener::bind(("127.0.0.1", PORT)) else {
            crate::logfile::write(&format!("musikk: port {PORT} er opptatt, YouTube Music-broen er av"));
            return;
        };
        for s in l.incoming().flatten() {
            // Hver forespørsel kan vente i 20 s, så de får hver sin tråd.
            std::thread::spawn(move || {
                let _ = handle(s);
            });
        }
    });
}

fn handle(mut s: TcpStream) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > 64 * 1024 {
            return Ok(());
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_lowercase();
    let len: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
        .min(2 * 1024 * 1024);
    while buf.len() < head_end + len {
        let n = s.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let ok = head.starts_with("post /ytm ") && head.lines().any(|l| l.starts_with("x-pd:"));
    if !ok {
        return s.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    }
    let body: Value = serde_json::from_slice(&buf[head_end..(head_end + len).min(buf.len())]).unwrap_or(Value::Null);
    let playing = body["playing"].as_bool().unwrap_or(false);
    let hold = body["wait"].as_bool().unwrap_or(false);
    let mut b = B.lock().unwrap();
    {
        let now = Instant::now();
        b.seen = Some(now);
        if playing {
            b.playing_seen = Some(now);
        }
        if let Some(v) = body["version"].as_str() {
            b.version = v.to_string();
        }
        let in_charge = playing || b.playing_seen.map_or(true, |t| t.elapsed() > Duration::from_secs(2));
        if in_charge {
            if let Some(r) = body["repeat"].as_str() {
                b.repeat = Some(r.to_string());
            }
        }
        if let Some(arr) = body["playlists"].as_array() {
            let l: Vec<Playlist> = arr.iter().filter_map(|p| serde_json::from_value(p.clone()).ok()).collect();
            if !l.is_empty() {
                b.playlists = l;
            }
        }
    }
    // Flere YouTube Music-faner: den som spiller (eller sist spilte) får kommandoene.
    let in_charge = |b: &Bridge| playing || b.playing_seen.map_or(true, |t| t.elapsed() > Duration::from_secs(25));
    let start = Instant::now();
    b.waiting += 1;
    while hold && (b.queue.is_empty() || !in_charge(&b)) && start.elapsed() < HOLD {
        b = WAKE.wait_timeout(b, HOLD.saturating_sub(start.elapsed())).unwrap().0;
    }
    b.waiting -= 1;
    b.seen = Some(Instant::now());
    let cmds = if in_charge(&b) { std::mem::take(&mut b.queue) } else { Vec::new() };
    drop(b);
    let out = json!({ "cmds": cmds }).to_string();
    s.write_all(
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len())
            .as_bytes(),
    )
}
