//! Bro til YouTube Music via Artex-utvidelsen i Brave (brave-theme/stil/spiller*.js).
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

/// Hva YouTube Music-fanen spiller, slik utvidelsen sist meldte det.
#[derive(Clone, Default)]
pub struct Now {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: String,
    pub playing: bool,
    pub duration: f64,
    pub volume: Option<u8>,
    pub can_next: bool,
    pub can_prev: bool,
    /// Posisjon (s) da meldingen kom, og når.
    pos: f64,
    at: Option<Instant>,
}

impl Now {
    /// Posisjonen nå: regnet fram fra siste melding hvis sangen spiller.
    pub fn position(&self) -> f64 {
        let mut p = self.pos;
        if self.playing {
            p += self.at.map_or(0.0, |t| t.elapsed().as_secs_f64());
        }
        if self.duration > 0.0 {
            p = p.min(self.duration);
        }
        p
    }

    fn from_json(v: &Value) -> Option<Now> {
        let title = v["title"].as_str()?.trim().to_string();
        if title.is_empty() {
            return None;
        }
        let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
        Some(Now {
            title,
            artist: s("artist"),
            album: s("album"),
            art: s("art"),
            playing: v["playing"].as_bool().unwrap_or(false),
            duration: v["dur"].as_f64().filter(|d| d.is_finite() && *d > 0.0).unwrap_or(0.0),
            volume: v["vol"].as_f64().map(|x| x.round().clamp(0.0, 100.0) as u8),
            can_next: v["next"].as_bool().unwrap_or(true),
            can_prev: v["prev"].as_bool().unwrap_or(true),
            pos: v["pos"].as_f64().filter(|p| p.is_finite()).unwrap_or(0.0).max(0.0),
            at: Some(Instant::now()),
        })
    }
}

struct Bridge {
    now: Option<Now>,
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
    now: None,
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

/// Hva YouTube Music spiller (eller har pauset), hvis fanen er koblet til nå.
pub fn now() -> Option<Now> {
    if !alive() {
        return None;
    }
    B.lock().unwrap().now.clone()
}

/// Når YouTube Music sist spilte (ifølge utvidelsen).
pub fn playing_seen() -> Option<Instant> {
    B.lock().unwrap().playing_seen
}

pub fn repeat() -> Option<String> {
    B.lock().unwrap().repeat.clone()
}

pub fn playlists() -> Vec<Playlist> {
    B.lock().unwrap().playlists.clone()
}

pub fn send(cmd: Value) {
    let mut b = B.lock().unwrap();
    // Volum og hopp i sangen: bare den nyeste verdien betyr noe (slideren sender mange).
    if matches!(cmd["cmd"].as_str(), Some("volume" | "seek")) {
        b.queue.retain(|c| c["cmd"] != cmd["cmd"]);
    }
    b.queue.push(cmd);
    let n = b.queue.len();
    if n > 8 {
        b.queue.drain(..n - 8);
    }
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
        if b.seen.is_none() {
            crate::logfile::write(&format!("musikk: YouTube Music-broen er koblet til (utvidelse {})", body["version"].as_str().unwrap_or("?")));
        }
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
            // Eldre utgaver av utvidelsen (før 1.3.0) sender ikke "now".
            if !body["now"].is_null() {
                b.now = Now::from_json(&body["now"]);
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
