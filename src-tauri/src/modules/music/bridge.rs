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
use tauri::{AppHandle, Emitter};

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
            // Meldingen kan ha ligget litt i fanen før den ble sendt.
            at: Instant::now().checked_sub(Duration::from_millis(v["age"].as_u64().unwrap_or(0).min(120_000))),
        })
    }
}

struct Bridge {
    now: Option<Now>,
    seen: Option<Instant>,
    playing_seen: Option<Instant>,
    repeat: Option<String>,
    playlists: Vec<Playlist>,
    queue: Vec<(Instant, Value)>,
    /// Fanen som eier spilleren (får kommandoene og bestemmer hva panelet viser), når den sist
    /// meldte seg, og tidspunktet på siste statusmelding fra den.
    owner: Option<i64>,
    owner_seen: Option<Instant>,
    last_t: f64,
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
    owner: None,
    owner_seen: None,
    last_t: 0.0,
    waiting: 0,
    version: String::new(),
});
static WAKE: Condvar = Condvar::new();
const HOLD: Duration = Duration::from_secs(20);
/// Et trykk som ikke er levert innen dette, forkastes: bedre enn at det utføres lenge etterpå.
const STALE_CMD: Duration = Duration::from_secs(5);

impl Bridge {
    fn owner_gone(&self) -> bool {
        self.owner_seen.map_or(true, |t| t.elapsed() > Duration::from_secs(25))
    }

    /// Eier denne fanen spilleren? En pauset fane beholder den: før avgjorde "spiller nå", og
    /// da ble trykk rett etter en pause liggende i opptil 20 s.
    fn owns(&self, tab: i64) -> bool {
        self.owner == Some(tab) || self.owner_gone()
    }

    /// Ta imot status fra en fane. Svarer om panelene bør hente ny status med en gang.
    fn report(&mut self, tab: i64, body: &Value, hold: bool) -> bool {
        let playing = body["playing"].as_bool().unwrap_or(false);
        let owner_playing = self.now.as_ref().is_some_and(|n| n.playing);
        // En annen fane tar over når den begynner å spille (egen melding, ikke en vanlig runde).
        if self.owner != Some(tab) && (self.owner_gone() || (playing && (!hold || !owner_playing))) {
            self.owner = Some(tab);
            self.last_t = 0.0;
        }
        if self.owner != Some(tab) {
            return false;
        }
        self.owner_seen = Some(Instant::now());
        // Meldingene kan komme i feil rekkefølge, og long-poll gjentar en gammel status.
        // (Mye eldre = klokka på PC-en er stilt tilbake, da godtar vi den.)
        if let Some(t) = body["t"].as_f64() {
            if t <= self.last_t && self.last_t - t < 120_000.0 {
                return false;
            }
            self.last_t = t;
        }
        if playing {
            self.playing_seen = Some(Instant::now());
        }
        let mut changed = false;
        if let Some(r) = body["repeat"].as_str() {
            changed |= self.repeat.as_deref() != Some(r);
            self.repeat = Some(r.to_string());
        }
        // Eldre utgaver av utvidelsen (før 1.3.0) sender ikke "now".
        if !body["now"].is_null() {
            let new = Now::from_json(&body["now"]);
            changed |= match (&self.now, &new) {
                (Some(a), Some(b)) => {
                    a.title != b.title
                        || a.artist != b.artist
                        || a.art != b.art
                        || a.playing != b.playing
                        || (a.position() - b.position()).abs() > 1.5
                }
                (a, b) => a.is_some() != b.is_some(),
            };
            self.now = new;
        }
        changed
    }
}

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
        b.queue.retain(|(_, c)| c["cmd"] != cmd["cmd"]);
    }
    b.queue.push((Instant::now(), cmd));
    let n = b.queue.len();
    if n > 8 {
        b.queue.drain(..n - 8);
    }
    WAKE.notify_all();
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let Ok(l) = TcpListener::bind(("127.0.0.1", PORT)) else {
            crate::logfile::write(&format!("musikk: port {PORT} er opptatt, YouTube Music-broen er av"));
            return;
        };
        for s in l.incoming().flatten() {
            // Hver forespørsel kan vente i 20 s, så de får hver sin tråd.
            let app = app.clone();
            std::thread::spawn(move || {
                let _ = handle(s, &app);
            });
        }
    });
}

fn handle(mut s: TcpStream, app: &AppHandle) -> std::io::Result<()> {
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
    let hold = body["wait"].as_bool().unwrap_or(false);
    // Utvidelser før 1.5.0 sier ikke hvilken fane det er; da regnes alle som samme fane.
    let tab = body["tab"].as_i64().unwrap_or(0);
    let mut b = B.lock().unwrap();
    let changed = {
        if b.seen.is_none() {
            crate::logfile::write(&format!("musikk: YouTube Music-broen er koblet til (utvidelse {})", body["version"].as_str().unwrap_or("?")));
        }
        b.seen = Some(Instant::now());
        if let Some(v) = body["version"].as_str() {
            b.version = v.to_string();
        }
        if let Some(arr) = body["playlists"].as_array() {
            let l: Vec<Playlist> = arr.iter().filter_map(|p| serde_json::from_value(p.clone()).ok()).collect();
            if !l.is_empty() {
                b.playlists = l;
            }
        }
        b.report(tab, &body, hold)
    };
    if changed {
        // Panelene henter ny status med en gang, i stedet for ved neste sekund.
        drop(b);
        let _ = app.emit("music-changed", ());
        b = B.lock().unwrap();
    }
    let start = Instant::now();
    b.waiting += 1;
    while hold && (b.queue.is_empty() || !b.owns(tab)) && start.elapsed() < HOLD {
        b = WAKE.wait_timeout(b, HOLD.saturating_sub(start.elapsed())).unwrap().0;
    }
    b.waiting -= 1;
    b.seen = Some(Instant::now());
    let cmds: Vec<Value> = if b.owns(tab) {
        if b.owner != Some(tab) {
            b.owner = Some(tab);
            b.last_t = 0.0;
        }
        b.owner_seen = b.seen;
        std::mem::take(&mut b.queue)
            .into_iter()
            .filter(|(t, c)| c["cmd"] == "open" || t.elapsed() < STALE_CMD)
            .map(|(_, c)| c)
            .collect()
    } else {
        Vec::new()
    };
    drop(b);
    let out = json!({ "cmds": cmds }).to_string();
    s.write_all(
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len())
            .as_bytes(),
    )
}
