//! Black Desert: verdensboss-tidtaker (EU) og kupongkoder.
//!
//! Rører ALDRI spillet. Bosstidene er en fast tabell (EU-serveren følger
//! sentraleuropeisk tid, med sommertid), og kodene hentes fra en offentlig
//! nettside noen få ganger om dagen. Garmoth sine vilkår forbyr å hente data
//! fra siden deres, så vi bruker dem ikke som kilde.
//!
//! Varsler vises i et lite vindu øverst på skjermen ("bdoalert") som aldri tar
//! fokus fra spillet, og leses opp med Windows sin talestemme.

use crate::settings::SettingsState;
use chrono::{Datelike, Duration as CDur, NaiveDate, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// Nettsiden kodene leses fra (tabell med dato | kode | innhold, EU-versjonen).
pub const CODES_URL: &str = "https://orbit-games.com/en/black-desert-en/black-desert-guides/all-bdo-coupons/";
/// Hvor ofte kodene sjekkes.
const CODE_EVERY_S: i64 = 3 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Code {
    pub code: String,
    /// Hva koden gir, f.eks. "Value Pack (7 Days)".
    pub reward: String,
    /// Utløpstekst slik siden skriver den, f.eks. "23:59 Dec 31, 2026".
    pub until: String,
    /// Første gang vi så koden (ms siden 1970).
    pub seen: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BdoSettings {
    /// Minutter før spawn det kommer varsel, f.eks. [10, 5, 2] (tom = ingen bossvarsler).
    pub leads: Vec<u32>,
    /// Les varslene høyt.
    pub voice: bool,
    /// Volum for stemmen, 0–100.
    pub volume: u8,
    /// Bosser du ikke vil ha varsel for (vises fortsatt i lista).
    pub bosses_off: Vec<String>,
    /// Varsel når en ny kode dukker opp.
    pub code_alerts: bool,
    /// Kodene sist vi så på siden.
    pub codes: Vec<Code>,
    /// Koder du har krysset av som brukt.
    pub used: Vec<String>,
    /// Sist kodene ble hentet (ms), 0 = aldri.
    pub last_check: i64,
    /// Feilmelding fra siste henting (tom = ok).
    pub last_error: String,
}

impl Default for BdoSettings {
    fn default() -> Self {
        Self {
            leads: vec![10, 5, 2],
            voice: true,
            volume: 60,
            bosses_off: Vec::new(),
            code_alerts: true,
            codes: Vec::new(),
            used: Vec::new(),
            last_check: 0,
            last_error: String::new(),
        }
    }
}

// ---------- Bosstabell ----------

/// EU-tabellen i sentraleuropeisk VINTERTID (CET), dag 0 = mandag.
/// Kilde: den offentlige EU-tabellen (desember 2026). Endres sjelden (ved store patcher).
// "Gift box" 08:30, 17:30 og 22:30 CET daglig: julehendelse (desember 2026), fjernes etter nyttår.
const SCHEDULE: &[(u32, &str, &[&str])] = &[
    // Mandag
    (0, "00:15", &["Uturi", "Kutum"]),
    (0, "02:00", &["Sangoon", "Karanda"]),
    (0, "12:00", &["Sangoon", "Nouver"]),
    (0, "14:00", &["Garmoth"]),
    (0, "16:00", &["Uturi", "Kutum"]),
    (0, "08:30", &["Gift box"]),
    (0, "17:30", &["Gift box"]),
    (0, "22:30", &["Gift box"]),
    (0, "18:00", &["Rawr-Rawr"]),
    (0, "19:00", &["Golden Pig King", "Nouver"]),
    (0, "22:15", &["Bulgasal", "Kzarka"]),
    (0, "23:15", &["Garmoth"]),
    // Tirsdag
    (1, "00:15", &["Sangoon", "Karanda"]),
    (1, "12:00", &["Bulgasal", "Kutum"]),
    (1, "14:00", &["Garmoth"]),
    (1, "16:00", &["Golden Pig King", "Nouver"]),
    (1, "08:30", &["Gift box"]),
    (1, "17:30", &["Gift box"]),
    (1, "22:30", &["Gift box"]),
    (1, "18:00", &["Rawr-Rawr"]),
    (1, "19:00", &["Uturi", "Kzarka"]),
    (1, "22:15", &["Quint", "Muraka"]),
    (1, "23:15", &["Garmoth"]),
    // Onsdag
    (2, "00:15", &["Golden Pig King", "Kzarka"]),
    (2, "12:00", &["Sangoon", "Karanda"]),
    (2, "14:00", &["Garmoth"]),
    (2, "16:00", &["Bulgasal", "Offin"]),
    (2, "08:30", &["Gift box"]),
    (2, "17:30", &["Gift box"]),
    (2, "22:30", &["Gift box"]),
    (2, "18:00", &["Rawr-Rawr"]),
    (2, "19:00", &["Vell"]),
    (2, "22:15", &["Uturi", "Nouver"]),
    (2, "23:15", &["Garmoth"]),
    // Torsdag
    (3, "00:15", &["Uturi", "Nouver"]),
    (3, "02:00", &["Golden Pig King", "Kzarka"]),
    (3, "14:00", &["Garmoth"]),
    (3, "16:00", &["Sangoon", "Karanda"]),
    (3, "08:30", &["Gift box"]),
    (3, "17:30", &["Gift box"]),
    (3, "22:30", &["Gift box"]),
    (3, "18:00", &["Rawr-Rawr"]),
    (3, "19:00", &["Bulgasal", "Kutum"]),
    (3, "22:15", &["Quint", "Muraka"]),
    (3, "23:15", &["Garmoth"]),
    // Fredag
    (4, "00:15", &["Golden Pig King", "Karanda"]),
    (4, "02:00", &["Bulgasal", "Nouver"]),
    (4, "12:00", &["Uturi", "Kutum"]),
    (4, "14:00", &["Garmoth"]),
    (4, "16:00", &["Bulgasal", "Kzarka"]),
    (4, "08:30", &["Gift box"]),
    (4, "17:30", &["Gift box"]),
    (4, "22:30", &["Gift box"]),
    (4, "18:00", &["Rawr-Rawr"]),
    (4, "19:00", &["Sangoon", "Offin"]),
    (4, "22:15", &["Golden Pig King", "Kutum"]),
    (4, "23:15", &["Garmoth"]),
    // Lørdag
    (5, "00:15", &["Bulgasal", "Kzarka"]),
    (5, "02:00", &["Uturi", "Offin"]),
    (5, "12:00", &["Golden Pig King", "Nouver"]),
    (5, "14:00", &["Garmoth"]),
    (5, "08:30", &["Gift box"]),
    (5, "17:30", &["Gift box"]),
    (5, "22:30", &["Gift box"]),
    (5, "18:00", &["Rawr-Rawr"]),
    (5, "19:00", &["Sangoon", "Karanda"]),
    // Søndag
    (6, "00:15", &["Bulgasal", "Nouver"]),
    (6, "02:00", &["Golden Pig King", "Kutum"]),
    (6, "12:00", &["Uturi", "Kzarka"]),
    (6, "14:00", &["Garmoth"]),
    (6, "16:00", &["Vell"]),
    (6, "08:30", &["Gift box"]),
    (6, "17:30", &["Gift box"]),
    (6, "22:30", &["Gift box"]),
    (6, "18:00", &["Rawr-Rawr"]),
    (6, "19:15", &["Garmoth"]),
    (6, "22:15", &["Sangoon", "Karanda"]),
    (6, "23:15", &["Garmoth"]),
];

pub const ALL_BOSSES: &[&str] = &[
    "Bulgasal", "Garmoth", "Golden Pig King", "Karanda", "Kutum", "Kzarka", "Muraka", "Nouver", "Offin",
    "Quint", "Rawr-Rawr", "Sangoon", "Uturi", "Vell", "Gift box",
];

#[derive(Debug, Clone, Serialize)]
pub struct Spawn {
    pub names: Vec<String>,
    /// Tidspunkt i ms siden 1970 (UTC).
    pub at: i64,
}

/// Siste søndag i en måned, kl. 01:00 UTC (EU bytter sommertid da).
fn last_sunday_1utc(year: i32, month: u32) -> i64 {
    let first_next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .unwrap();
    let mut d = first_next - CDur::days(1);
    while d.weekday().num_days_from_monday() != 6 {
        d -= CDur::days(1);
    }
    Utc.from_utc_datetime(&d.and_hms_opt(1, 0, 0).unwrap()).timestamp_millis()
}

/// Minutter sentraleuropeisk tid ligger foran UTC på dette tidspunktet.
fn cet_offset_min(ms: i64) -> i64 {
    let y = Utc.timestamp_millis_opt(ms).unwrap().year();
    if ms >= last_sunday_1utc(y, 3) && ms < last_sunday_1utc(y, 10) {
        120
    } else {
        60
    }
}

/// De neste `n` spawnene fra nå (eller fra `now_ms`).
pub fn next_spawns(now_ms: i64, n: usize) -> Vec<Spawn> {
    const WEEK: i64 = 7 * 1440;
    // Tabellen er i CET (vinter). I sommertid er klokka der én time foran.
    let wall = Utc.timestamp_millis_opt(now_ms + cet_offset_min(now_ms) * 60_000).unwrap();
    let now_wm = wall.weekday().num_days_from_monday() as i64 * 1440 + wall.hour() as i64 * 60 + wall.minute() as i64;
    let sec_in_min = wall.second() as i64 * 1000 + (now_ms.rem_euclid(1000));
    let mut out: Vec<Spawn> = SCHEDULE
        .iter()
        .map(|(day, hm, names)| {
            let (h, m) = hm.split_once(':').unwrap();
            let wm = *day as i64 * 1440 + h.parse::<i64>().unwrap() * 60 + m.parse::<i64>().unwrap();
            let mut delta = (wm - now_wm).rem_euclid(WEEK);
            if delta == 0 && sec_in_min > 0 {
                // Akkurat nå (inne i minuttet): regnes som allerede gått.
                delta = WEEK;
            }
            Spawn { names: names.iter().map(|s| s.to_string()).collect(), at: now_ms - sec_in_min + delta * 60_000 }
        })
        .collect();
    out.sort_by_key(|s| s.at);
    out.truncate(n);
    out
}

/// Siste spawn som har vært (for "forrige boss").
fn previous_spawn(now_ms: i64) -> Option<Spawn> {
    // Finn den som kommer nærmest en uke fram = den som nettopp var.
    let all = next_spawns(now_ms, SCHEDULE.len());
    all.last().map(|s| Spawn { names: s.names.clone(), at: s.at - 7 * 86_400_000 })
}

// ---------- Koder ----------

fn strip_tags(s: &str) -> String {
    let s = s.replace("<br>", " ").replace("<br/>", " ").replace("<br />", " ");
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&amp;", "&")
        .replace("&#8217;", "’")
        .replace("&#8216;", "‘")
        .replace("&#039;", "'")
        .replace("&quot;", "\"")
        .replace("&nbsp;", " ")
        .replace("&#215;", "×")
        .replace("&#8211;", "–");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// "until 23:59 Dec 31, 2026" → ms for utløp (EU-tid, ca.). None hvis ukjent.
fn parse_until(date_cell: &str) -> Option<(i64, String)> {
    let lower = date_cell.to_lowercase();
    let i = lower.find("until")?;
    let rest = date_cell[i + 5..].trim().to_string();
    let mut words: Vec<&str> = rest.split_whitespace().collect();
    let mut hm = (23u32, 59u32);
    if let Some(w) = words.first() {
        if let Some((h, m)) = w.split_once(':') {
            if let (Ok(h), Ok(m)) = (h.parse(), m.parse()) {
                hm = (h, m);
                words.remove(0);
            }
        }
    }
    if words.len() < 3 {
        return None;
    }
    let mon = MONTHS.iter().position(|m| words[0].to_lowercase().starts_with(m))? as u32 + 1;
    let day: u32 = words[1].trim_end_matches(',').parse().ok()?;
    let year: i32 = words[2].trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()?;
    let d = NaiveDate::from_ymd_opt(year, mon, day)?.and_hms_opt(hm.0.min(23), hm.1.min(59), 0)?;
    let ms = Utc.from_utc_datetime(&d).timestamp_millis() - 60 * 60_000;
    Some((ms, rest))
}

/// "from Dec 11" → ms (antatt i år, eller i fjor hvis det ville vært i framtiden).
fn parse_from(date_cell: &str, now_ms: i64) -> Option<i64> {
    let lower = date_cell.to_lowercase();
    let i = lower.find("from")?;
    let words: Vec<&str> = date_cell[i + 4..].split_whitespace().collect();
    if words.len() < 2 {
        return None;
    }
    let mon = MONTHS.iter().position(|m| words[0].to_lowercase().starts_with(m))? as u32 + 1;
    let day: u32 = words[1].trim_end_matches(',').parse().ok()?;
    let y = Utc.timestamp_millis_opt(now_ms).unwrap().year();
    let ms = |y| NaiveDate::from_ymd_opt(y, mon, day).map(|d| Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).timestamp_millis());
    let v = ms(y)?;
    if v > now_ms + 2 * 86_400_000 { ms(y - 1) } else { Some(v) }
}

/// Leser kodetabellen. Utgåtte koder tas bort (hvis datoen ser fornuftig ut).
pub fn parse_codes(html: &str, now_ms: i64) -> Vec<Code> {
    // Første tabell etter overskriften om aktive koder (ellers første tabell).
    let start = html.find("Active BDO coupons").or_else(|| html.find("Active_BDO")).unwrap_or(0);
    let Some(t0) = html[start..].find("<table").map(|i| i + start) else { return Vec::new() };
    let t1 = html[t0..].find("</table>").map(|i| i + t0).unwrap_or(html.len());
    let table = &html[t0..t1];
    let mut out: Vec<Code> = Vec::new();
    for row in table.split("<tr").skip(1) {
        let cells: Vec<String> = row.split("<td").skip(1).map(|c| strip_tags(&format!("<td{c}"))).collect();
        if cells.len() < 2 {
            continue;
        }
        // Kodekolonnen: den første cellen som ser ut som en kode.
        let Some(ci) = cells.iter().position(|c| {
            (5..=30).contains(&c.len()) && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-') && c.chars().any(|ch| ch.is_ascii_alphabetic())
        }) else {
            continue;
        };
        let date = if ci > 0 { cells[0].clone() } else { String::new() };
        let reward = cells.get(ci + 1).cloned().unwrap_or_default();
        let until = parse_until(&date);
        if let Some((exp, _)) = &until {
            let from = parse_from(&date, now_ms);
            // Utløpsdato før startdato = skrivefeil på siden: vis koden likevel.
            let sane = from.map(|f| *exp >= f).unwrap_or(true);
            if sane && *exp < now_ms {
                continue;
            }
        }
        let code = cells[ci].clone();
        if out.iter().any(|c| c.code.eq_ignore_ascii_case(&code)) {
            continue;
        }
        out.push(Code { code, reward, until: until.map(|u| u.1).unwrap_or_default(), seen: now_ms });
    }
    out
}

async fn fetch_codes() -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) PrivatDesktop")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let r = client.get(CODES_URL).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("HTTP {}", r.status()));
    }
    r.text().await.map_err(|e| e.to_string())
}

/// Henter kodene og varsler om nye. Returnerer antall aktive (ubrukte) koder.
fn check_codes(app: &AppHandle) {
    let now = Utc::now().timestamp_millis();
    let res = tauri::async_runtime::block_on(fetch_codes());
    let state = app.state::<SettingsState>();
    let before = state.get().bdo;
    let mut fresh: Vec<Code> = Vec::new();
    match res {
        Ok(html) => {
            let mut codes = parse_codes(&html, now);
            if codes.is_empty() {
                state.update(|s| {
                    s.bdo.last_check = now;
                    s.bdo.last_error = "Couldn't read the code list (the page may have changed).".into();
                });
                crate::logfile::write("bdo: fant ingen koder på siden");
                emit_changed(app);
                return;
            }
            for c in codes.iter_mut() {
                if let Some(old) = before.codes.iter().find(|o| o.code.eq_ignore_ascii_case(&c.code)) {
                    c.seen = old.seen;
                } else if before.last_check != 0 && !before.used.iter().any(|u| u.eq_ignore_ascii_case(&c.code)) {
                    fresh.push(c.clone());
                }
            }
            let first = before.last_check == 0;
            let active = codes.iter().filter(|c| !before.used.iter().any(|u| u.eq_ignore_ascii_case(&c.code))).count();
            state.update(|s| {
                s.bdo.codes = codes;
                s.bdo.last_check = now;
                s.bdo.last_error.clear();
            });
            if before.code_alerts {
                if first && active > 0 {
                    push_alert(app, Alert::summary(active));
                } else {
                    for c in fresh {
                        push_alert(app, Alert::code(&c));
                    }
                }
            }
        }
        Err(e) => {
            crate::logfile::write(&format!("bdo: kunne ikke hente koder: {e}"));
            // Prøv igjen om 20 min i stedet for 3 timer.
            state.update(|s| {
                s.bdo.last_check = now - (CODE_EVERY_S - 20 * 60) * 1000;
                s.bdo.last_error = "Couldn't reach the code page. Trying again soon.".into();
            });
        }
    }
    emit_changed(app);
}

fn emit_changed(app: &AppHandle) {
    let _ = app.emit_to("bdo", "bdo-changed", ());
}

// ---------- Varsler ----------

#[derive(Debug, Clone, Serialize)]
pub struct Alert {
    /// "boss", "code" eller "summary".
    pub kind: String,
    pub title: String,
    pub text: String,
    /// Kode som kan kopieres (code).
    pub code: String,
    /// Tekst som leses høyt (tom = ingen tale).
    pub say: String,
    /// Spawn-tid for nedtelling (boss).
    pub at: i64,
    /// Stemmevolum 0–100.
    pub volume: u8,
}

impl Alert {
    fn code(c: &Code) -> Self {
        Self {
            kind: "code".into(),
            title: "New BDO code".into(),
            text: c.reward.clone(),
            code: c.code.clone(),
            say: "New Black Desert code.".into(),
            at: 0,
            volume: 60,
        }
    }
    fn summary(n: usize) -> Self {
        Self {
            kind: "summary".into(),
            title: "BDO codes".into(),
            text: format!("{n} active code{} ready. Open the BDO timer to copy them.", if n == 1 { "" } else { "s" }),
            code: String::new(),
            say: String::new(),
            at: 0,
            volume: 60,
        }
    }
}

static ALERTS: Mutex<Vec<Alert>> = Mutex::new(Vec::new());
/// Bare én tråd lager varselvinduet om gangen.
static OPENING: Mutex<()> = Mutex::new(());
const ALERT_LABEL: &str = "bdoalert";
const ALERT_W: f64 = 340.0;

fn push_alert(app: &AppHandle, mut a: Alert) {
    let s = app.state::<SettingsState>().get().bdo;
    if !s.voice {
        a.say.clear();
    }
    a.volume = s.volume;
    // Bossvarsel = bare stemme (Ruben vil ikke ha popup); uten stemme er det ingenting å gjøre.
    if a.kind == "boss" && a.say.is_empty() {
        return;
    }
    ALERTS.lock().unwrap().push(a);
    // Lag vinduet fra en egen tråd (som skjermspareren). Bygges det på hovedtråden
    // (run_on_main_thread / synkron kommando), henger WebView2 på Windows.
    let app2 = app.clone();
    std::thread::spawn(move || open_alert_window(&app2));
}

fn open_alert_window(app: &AppHandle) {
    let _g = OPENING.lock().unwrap();
    if let Some(w) = app.get_webview_window(ALERT_LABEL) {
        let _ = w.emit("bdo-alert", ());
        return;
    }
    // Øverst på midten av hovedskjermen.
    let (x, y) = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let s = m.scale_factor();
            let p = m.position().to_logical::<f64>(s);
            let z = m.size().to_logical::<f64>(s);
            (p.x + (z.width - ALERT_W) / 2.0, p.y + 70.0)
        })
        .unwrap_or((600.0, 70.0));
    let built = WebviewWindowBuilder::new(app, ALERT_LABEL, WebviewUrl::App("bdo/alert.html".into()))
        .title("BDO alert")
        .data_directory(crate::shared_webview::dir(app))
        .additional_browser_args(crate::shared_webview::ARGS)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .position(x, y)
        .inner_size(ALERT_W, 90.0)
        .build();
    match built {
        Ok(w) => {
            // Usynlig til et kort skal vises (bossvarsler er bare stemme).
            #[cfg(windows)]
            no_activate(&w);
            let _ = w;
        }
        Err(e) => crate::logfile::write(&format!("bdo: varselvindu feilet: {e}")),
    }
    crate::logfile::write("bdo: varsel");
}

/// Vinduet skal aldri ta fokus fra spillet, heller ikke når du klikker i det.
#[cfg(windows)]
fn no_activate(w: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW};
    if let Ok(h) = w.hwnd() {
        unsafe {
            let hwnd = HWND(h.0);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize);
        }
    }
}

// ---------- Bakgrunnstråd ----------

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut alerted: HashSet<(i64, u32)> = HashSet::new();
        let mut ticks = 0u32;
        loop {
            std::thread::sleep(Duration::from_secs(10));
            ticks += 1;
            let s = app.state::<SettingsState>().get().bdo;
            let now = Utc::now().timestamp_millis();
            for &lead_min in &s.leads {
                let lead = lead_min as i64 * 60_000;
                for sp in next_spawns(now, 3) {
                    let left = sp.at - now;
                    // Varsle i vinduet [lead - 1 min, lead]; slik mister vi ikke et
                    // varsel om PC-en var opptatt noen sekunder.
                    let key = (sp.at, lead_min);
                    if left <= lead && left > lead - 60_000 && !alerted.contains(&key) {
                        alerted.insert(key);
                        let names: Vec<String> = sp.names.iter().filter(|n| !s.bosses_off.contains(n)).cloned().collect();
                        if names.is_empty() {
                            continue;
                        }
                        let who = names.join(" & ");
                        let mins = (left as f64 / 60_000.0).round() as i64;
                        push_alert(
                            &app,
                            Alert {
                                kind: "boss".into(),
                                title: who.clone(),
                                text: "World boss".into(),
                                code: String::new(),
                                say: format!("{who} spawns in {mins} minute{}.", if mins == 1 { "" } else { "s" }),
                                at: sp.at,
                                volume: 0,
                            },
                        );
                    }
                }
            }
            alerted.retain(|t| t.0 > now - 3_600_000);
            // Koder: første sjekk ca. 1 minutt etter oppstart, så hver 3. time.
            if ticks >= 6 && now - s.last_check > CODE_EVERY_S * 1000 {
                check_codes(&app);
            }
        }
    });
}

// ---------- Kommandoer ----------

#[derive(Serialize)]
pub struct BdoView {
    pub now: i64,
    pub next: Vec<Spawn>,
    pub prev: Option<Spawn>,
    pub codes: Vec<Code>,
    pub settings: BdoSettings,
    pub bosses: Vec<String>,
    pub source: String,
}

#[tauri::command]
pub fn bdo_get(app: AppHandle) -> BdoView {
    let now = Utc::now().timestamp_millis();
    let s = app.state::<SettingsState>().get().bdo;
    let codes = s.codes.iter().filter(|c| !s.used.iter().any(|u| u.eq_ignore_ascii_case(&c.code))).cloned().collect();
    BdoView {
        now,
        next: next_spawns(now, 8),
        prev: previous_spawn(now),
        codes,
        settings: BdoSettings { codes: Vec::new(), ..s },
        bosses: ALL_BOSSES.iter().map(|s| s.to_string()).collect(),
        source: CODES_URL.into(),
    }
}

#[derive(Deserialize)]
pub struct BdoPrefs {
    pub leads: Vec<u32>,
    pub voice: bool,
    #[serde(default = "default_volume")]
    pub volume: u8,
    pub bosses_off: Vec<String>,
    pub code_alerts: bool,
}

fn default_volume() -> u8 {
    60
}

#[tauri::command]
pub fn bdo_set(app: AppHandle, prefs: BdoPrefs) {
    app.state::<SettingsState>().update(|s| {
        let mut l: Vec<u32> = prefs.leads.into_iter().filter(|m| (1..=60).contains(m)).collect();
        l.sort_unstable_by(|a, b| b.cmp(a));
        l.dedup();
        s.bdo.leads = l;
        s.bdo.voice = prefs.voice;
        s.bdo.volume = prefs.volume.min(100);
        s.bdo.bosses_off = prefs.bosses_off;
        s.bdo.code_alerts = prefs.code_alerts;
    });
}

#[tauri::command]
pub fn bdo_used(app: AppHandle, code: String, used: bool) {
    app.state::<SettingsState>().update(|s| {
        s.bdo.used.retain(|u| !u.eq_ignore_ascii_case(&code));
        if used {
            s.bdo.used.push(code.clone());
        }
        // Gamle "brukt"-merker for koder som ikke finnes lenger trengs ikke.
        if s.bdo.used.len() > 200 {
            let keep: Vec<String> = s.bdo.codes.iter().map(|c| c.code.to_lowercase()).collect();
            s.bdo.used.retain(|u| keep.contains(&u.to_lowercase()));
        }
    });
    emit_changed(&app);
}

#[tauri::command]
pub async fn bdo_refresh(app: AppHandle) {
    let a = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || check_codes(&a)).await;
}

/// Kopierer tekst til utklippstavla (uten å ta fokus fra spillet).
#[tauri::command]
pub fn bdo_copy(text: String) -> Result<(), String> {
    copy_text(&text)
}

#[tauri::command]
pub fn bdo_alert_take() -> Vec<Alert> {
    std::mem::take(&mut *ALERTS.lock().unwrap())
}

#[tauri::command]
pub async fn bdo_alert_size(app: AppHandle, height: f64) {
    if let Some(w) = app.get_webview_window(ALERT_LABEL) {
        let _ = w.set_size(tauri::LogicalSize::new(ALERT_W, height.clamp(10.0, 700.0)));
    }
}

/// Tidtakerlinja: fast bredde, høyden følger det som er åpent (linje, liste, innstillinger).
#[tauri::command]
pub async fn bdo_fit(app: AppHandle, height: f64) {
    if let Some(w) = app.get_webview_window("bdo") {
        let scale = w.scale_factor().unwrap_or(1.0);
        let width = w.inner_size().map(|s| s.to_logical::<f64>(scale).width).unwrap_or(340.0);
        let _ = w.set_resizable(false);
        let _ = w.set_size(tauri::LogicalSize::new(width.max(300.0), height.clamp(46.0, 700.0)));
    }
}

/// Viser varselvinduet (når det har et kort, f.eks. en ny kode).
#[tauri::command]
pub async fn bdo_alert_show(app: AppHandle) {
    if let Some(w) = app.get_webview_window(ALERT_LABEL) {
        let _ = w.show();
    }
}

#[tauri::command]
pub async fn bdo_alert_close(app: AppHandle) {
    // Ødelegg vinduet litt etterpå (ikke midt i kallet fra det), så det ikke bruker minne.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        if ALERTS.lock().unwrap().is_empty() {
            if let Some(w) = app.get_webview_window(ALERT_LABEL) {
                let _ = w.destroy();
            }
        }
    });
}

/// Test: vis et bossvarsel med en gang.
/// MÅ være async: en synkron kommando kjører på hovedtråden, og å lage
/// varselvinduet derfra låser hele appen på Windows (0.14.39/0.14.40-frys).
#[tauri::command]
pub async fn bdo_test_alert(app: AppHandle) {
    let now = Utc::now().timestamp_millis();
    let s = app.state::<SettingsState>().get().bdo;
    let sp = next_spawns(now, 1).remove(0);
    let who = sp.names.join(" & ");
    let lead = s.leads.first().copied().unwrap_or(10);
    push_alert(
        &app,
        Alert {
            kind: "boss".into(),
            title: who.clone(),
            text: "World boss (test)".into(),
            code: String::new(),
            say: format!("{who} spawns in {lead} minutes."),
            at: now + lead as i64 * 60_000,
            volume: 0,
        },
    );
}

#[cfg(windows)]
fn copy_text(text: &str) -> Result<(), String> {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        if !opened {
            return Err("clipboard busy".into());
        }
        let res = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| e.to_string())?;
            let h: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(|e| e.to_string())?;
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() {
                return Err("GlobalLock".into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
            let _ = GlobalUnlock(h);
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(h.0))).map_err(|e| e.to_string())?;
            Ok(())
        })();
        let _ = CloseClipboard();
        res
    }
}

#[cfg(not(windows))]
fn copy_text(_text: &str) -> Result<(), String> {
    Err("bare Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_matches_public_table() {
        // Søndag 13. des 2026 11:11 UTC: neste er Garmoth 13:00 UTC (14:00 CET), så Vell 15:00 UTC.
        let now = Utc.with_ymd_and_hms(2026, 12, 13, 11, 11, 0).unwrap().timestamp_millis();
        let n = next_spawns(now, 2);
        assert_eq!(n[0].names, vec!["Garmoth"]);
        assert_eq!(n[0].at, Utc.with_ymd_and_hms(2026, 12, 13, 13, 0, 0).unwrap().timestamp_millis());
        assert_eq!(n[1].names, vec!["Vell"]);
        let p = previous_spawn(now).unwrap();
        assert_eq!(p.names, vec!["Uturi", "Kzarka"]);
        // Sommer: 14:00 CEST = 12:00 UTC.
        let summer = Utc.with_ymd_and_hms(2026, 7, 5, 11, 0, 0).unwrap().timestamp_millis();
        let n = next_spawns(summer, 1);
        assert_eq!(n[0].names, vec!["Garmoth"]);
        assert_eq!(n[0].at, Utc.with_ymd_and_hms(2026, 7, 5, 12, 0, 0).unwrap().timestamp_millis());
    }

    #[test]
    fn parses_code_table() {
        let html = r#"<h2>Active BDO coupons December 2026</h2><table><thead><tr><th>Date</th><th>Coupon</th><th>Content</th></tr></thead><tbody>
<tr><td>from Dec 12<br>until<br>July 22, 2026</td><td><strong>RADIANTADVENTURE</strong></td><td>Weapon Exchange Coupon Box<br>Cron Stone х50000</td></tr>
<tr><td>from Dec 11<br>until 23:59<br>Dec 31, 2026</td><td><strong>FINALCOUNTDOWN</strong></td><td>Inventory +8 Expansion Coupon</td></tr>
<tr><td>from Nov 12<br>until 09:00<br>Dec 10, 2026</td><td><strong>SHAREYOURREWARDS</strong></td><td>[Event] Thankful Premium Outfit Box</td></tr>
</tbody></table>"#;
        let now = Utc.with_ymd_and_hms(2026, 12, 13, 11, 0, 0).unwrap().timestamp_millis();
        let c = parse_codes(html, now);
        let names: Vec<&str> = c.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(names, vec!["RADIANTADVENTURE", "FINALCOUNTDOWN"]);
        assert_eq!(c[1].reward, "Inventory +8 Expansion Coupon");
        assert_eq!(c[1].until, "23:59 Dec 31, 2026");
    }
}
