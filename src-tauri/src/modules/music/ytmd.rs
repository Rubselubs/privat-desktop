//! YouTube Music Desktop App (YTMD) – "Companion Server"-API.
//!
//! I YTMD: Innstillinger → Integrasjoner → slå på "Companion server" og
//! "Enable companion authorization". Serveren kjører på 127.0.0.1:9863.

use super::MediaState;
use serde_json::{json, Value};
use std::time::Duration;

const APP_ID: &str = "privatdesktop";
const APP_NAME: &str = "Privat Desktop";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Ytmd {
    client: reqwest::Client,
    base: String,
    token: Option<String>,
}

impl Ytmd {
    pub fn new(host: &str, port: u16, token: Option<String>) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .expect("http-klient"),
            base: format!("http://{host}:{port}/api/v1"),
            token,
        }
    }

    /// Steg 1 av tilkobling: få en kode som vises i YTMD.
    pub async fn request_code(&self) -> Result<String, String> {
        let res = self
            .client
            .post(format!("{}/auth/requestcode", self.base))
            .json(&json!({ "appId": APP_ID, "appName": APP_NAME, "appVersion": APP_VERSION }))
            .send()
            .await
            .map_err(|_| "Couldn't find YouTube Music Desktop. Is the app running, and is Companion server turned on?".to_string())?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(api_error(status.as_u16(), &body));
        }
        body["code"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| "Uventet svar fra YTMD (mangler kode)".into())
    }

    /// Steg 2: vent til brukeren trykker "Allow" i YTMD (maks ca. 30 sek).
    pub async fn request_token(&self, code: &str) -> Result<String, String> {
        let res = self
            .client
            .post(format!("{}/auth/request", self.base))
            .timeout(Duration::from_secs(35))
            .json(&json!({ "appId": APP_ID, "code": code }))
            .send()
            .await
            .map_err(|e| format!("No response from YTMD: {e}"))?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(api_error(status.as_u16(), &body));
        }
        body["token"]
            .as_str()
            .map(String::from)
            .ok_or_else(|| "Uventet svar fra YTMD (mangler token)".into())
    }

    pub async fn state(&self) -> Result<MediaState, String> {
        let token = self.token.as_deref().ok_or("Not connected to YTMD")?;
        let res = self
            .client
            .get(format!("{}/state", self.base))
            .header("Authorization", token)
            .send()
            .await
            .map_err(|_| "YouTube Music Desktop isn't responding".to_string())?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(api_error(status.as_u16(), &body));
        }
        Ok(parse_state(&body))
    }

    pub async fn command(&self, command: &str, data: Option<Value>) -> Result<(), String> {
        let token = self.token.as_deref().ok_or("Not connected to YTMD")?;
        let mut payload = json!({ "command": command });
        if let Some(d) = data {
            payload["data"] = d;
        }
        let res = self
            .client
            .post(format!("{}/command", self.base))
            .header("Authorization", token)
            .json(&payload)
            .send()
            .await
            .map_err(|_| "YouTube Music Desktop isn't responding".to_string())?;
        let status = res.status();
        if !status.is_success() {
            let body: Value = res.json().await.unwrap_or(Value::Null);
            return Err(api_error(status.as_u16(), &body));
        }
        Ok(())
    }
}

fn api_error(status: u16, body: &Value) -> String {
    let msg = body["message"].as_str().unwrap_or("");
    match status {
        401 => "YTMD rejected the connection. Reconnect in the settings.".into(),
        403 => "YTMD doesn't allow new connections. Turn on \"Enable companion authorization\" in YTMD.".into(),
        429 => "Too many requests to YTMD, retrying shortly.".into(),
        504 => "Tiden gikk ut. Trykk \"Allow\" i YTMD-vinduet innen 30 sekunder.".into(),
        _ => format!("YTMD-feil {status} {msg}"),
    }
}

fn parse_state(v: &Value) -> MediaState {
    let player = &v["player"];
    let video = &v["video"];
    // trackState: -1 ukjent, 0 pause, 1 spiller, 2 laster
    let track_state = player["trackState"].as_i64().unwrap_or(-1);
    let thumbnail = video["thumbnails"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .max_by_key(|t| t["width"].as_u64().unwrap_or(0))
                .and_then(|t| t["url"].as_str())
        })
        .map(String::from);
    MediaState {
        source: "ytmd".into(),
        source_name: "YouTube Music Desktop".into(),
        title: video["title"].as_str().unwrap_or("").into(),
        artist: video["author"].as_str().unwrap_or("").into(),
        album: video["album"].as_str().unwrap_or("").into(),
        playing: track_state == 1 || track_state == 2,
        thumbnail,
        position: player["videoProgress"].as_f64().unwrap_or(0.0),
        duration: video["durationSeconds"].as_f64().unwrap_or(0.0),
        volume: player["volume"].as_f64().map(|v| v.round().clamp(0.0, 100.0) as u8),
        volume_target: "ytmd".into(),
        can_prev: true,
        can_next: true,
        has_media: !video.is_null(),
        repeat: match player["queue"]["repeatMode"].as_i64() {
            Some(0) => Some("off".into()),
            Some(1) => Some("all".into()),
            Some(2) => Some("one".into()),
            _ => None,
        },
        ..Default::default()
    }
}
