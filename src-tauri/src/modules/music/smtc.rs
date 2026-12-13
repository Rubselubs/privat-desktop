//! Windows sine medie-kontroller (System Media Transport Controls).
//!
//! Dette er det samme systemet som medietastene på tastaturet bruker.
//! Alt som viser seg i Windows sitt volum-/mediepanel kan styres herfra:
//! YouTube i Chrome/Edge/Firefox, YouTube Music Desktop, Spotify osv.

use super::{MediaState, SourceInfo};

/// Gjør app-ID-er om til lesbare navn.
pub fn friendly_name(app_id: &str) -> String {
    let l = app_id.to_lowercase();
    let known = [
        ("chrome", "Google Chrome"),
        ("msedge", "Microsoft Edge"),
        ("firefox", "Firefox"),
        ("308046b0af4a39cb", "Firefox"),
        ("opera", "Opera"),
        ("brave", "Brave"),
        ("vivaldi", "Vivaldi"),
        ("spotify", "Spotify"),
        ("ytmd", "YouTube Music Desktop"),
        ("youtube-music", "YouTube Music Desktop"),
        ("youtube music", "YouTube Music Desktop"),
        ("youtubemusic", "YouTube Music Desktop"),
    ];
    for (needle, name) in known {
        if l.contains(needle) {
            return name.into();
        }
    }
    // F.eks. "C:\...\vlc.exe" -> "vlc"
    let base = app_id.rsplit(['\\', '/']).next().unwrap_or(app_id);
    base.trim_end_matches(".exe").to_string()
}

/// Er denne medieøkta YouTube Music Desktop?
pub fn is_ytmd(app_id: &str) -> bool {
    friendly_name(app_id) == "YouTube Music Desktop"
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::HSTRING;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::DataReader;

    fn manager() -> windows::core::Result<Manager> {
        Manager::RequestAsync()?.get()
    }

    fn all_sessions(m: &Manager) -> windows::core::Result<Vec<Session>> {
        let list = m.GetSessions()?;
        let mut out = Vec::new();
        for i in 0..list.Size()? {
            out.push(list.GetAt(i)?);
        }
        Ok(out)
    }

    fn is_playing(s: &Session) -> bool {
        s.GetPlaybackInfo()
            .and_then(|i| i.PlaybackStatus())
            .map(|st| st == Status::Playing)
            .unwrap_or(false)
    }

    /// Den siste økta som faktisk spilte (app-ID + tittel). Automatisk modus
    /// holder seg til denne mens den er pauset, så panelet ikke hopper over
    /// til et annet vindu (f.eks. en annen fane med YouTube) når du pauser.
    static STICKY: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);

    fn app_id(s: &Session) -> Option<String> {
        s.SourceAppUserModelId().ok().map(|x| x.to_string())
    }

    fn title(s: &Session) -> String {
        s.TryGetMediaPropertiesAsync()
            .and_then(|op| op.get())
            .and_then(|p| p.Title())
            .map(|h| h.to_string())
            .unwrap_or_default()
    }

    fn same(a: &Session, b: &Session) -> bool {
        app_id(a) == app_id(b) && title(a) == title(b)
    }

    /// Velg blant øktene med denne app-ID-en. Har én nettleser flere økter,
    /// foretrekk den som spiller, så den med samme sang som sist.
    fn pick_by_id(sessions: &[Session], id: &str) -> Option<Session> {
        let matching: Vec<&Session> = sessions
            .iter()
            .filter(|s| app_id(s).as_deref() == Some(id))
            .collect();
        if matching.len() <= 1 {
            return matching.first().map(|s| (*s).clone());
        }
        if let Some(s) = matching.iter().find(|s| is_playing(s)) {
            return Some((*s).clone());
        }
        let sticky = STICKY.lock().unwrap().clone();
        if let Some((sid, stitle)) = sticky {
            if sid == id {
                if let Some(s) = matching.iter().find(|s| title(s) == stitle) {
                    return Some((*s).clone());
                }
            }
        }
        matching.first().map(|s| (*s).clone())
    }

    /// Finn økta: en bestemt app-ID, eller "den aktive" i automatisk modus.
    fn find(m: &Manager, app_id_wanted: Option<&str>) -> Option<Session> {
        let sessions = all_sessions(m).ok()?;
        if let Some(id) = app_id_wanted {
            if let Some(s) = pick_by_id(&sessions, id) {
                return Some(s);
            }
        }
        let current = m.GetCurrentSession().ok();

        // 1) Noe spiller: ta Windows sin nåværende økt hvis den spiller,
        //    ellers den første som spiller. Husk den.
        let playing = current
            .as_ref()
            .filter(|c| is_playing(c))
            .cloned()
            .or_else(|| sessions.iter().find(|s| is_playing(s)).cloned());
        if let Some(p) = playing {
            if let Some(id) = app_id(&p) {
                *STICKY.lock().unwrap() = Some((id, title(&p)));
            }
            return Some(p);
        }

        // 2) Ingenting spiller: hold deg til den som spilte sist, hvis den finnes ennå.
        let sticky = STICKY.lock().unwrap().clone();
        if let Some((sid, stitle)) = sticky {
            let with_id: Vec<&Session> = sessions
                .iter()
                .filter(|s| app_id(s).as_deref() == Some(sid.as_str()))
                .collect();
            if let Some(s) = with_id.iter().find(|s| title(s) == stitle).or(with_id.first()) {
                // Hvis Windows sin nåværende økt er nøyaktig den samme, bruk den.
                if let Some(c) = current.as_ref().filter(|c| same(c, s)) {
                    return Some(c.clone());
                }
                return Some((*s).clone());
            }
        }

        // 3) Ingen historikk: som medietastene.
        current.or_else(|| sessions.first().cloned())
    }

    pub fn list() -> Vec<SourceInfo> {
        let Ok(m) = manager() else { return vec![] };
        let Ok(sessions) = all_sessions(&m) else { return vec![] };
        let mut out: Vec<SourceInfo> = Vec::new();
        for s in sessions {
            let Ok(id) = s.SourceAppUserModelId().map(|x| x.to_string()) else { continue };
            if out.iter().any(|o| o.id == format!("smtc:{id}")) {
                continue;
            }
            out.push(SourceInfo {
                id: format!("smtc:{id}"),
                name: friendly_name(&id),
                playing: is_playing(&s),
            });
        }
        out
    }

    /// App-ID til økta som ville blitt valgt.
    pub fn resolve_id(app_id: Option<&str>) -> Option<String> {
        let m = manager().ok()?;
        let s = find(&m, app_id)?;
        s.SourceAppUserModelId().ok().map(|x| x.to_string())
    }

    /// Les tittel, artist osv. `want_thumb` får en nøkkel (app+tittel+artist)
    /// og svarer om albumbildet må leses på nytt (det er tregt å lese hver gang).
    pub fn state(
        app_id: Option<&str>,
        want_thumb: &dyn Fn(&str) -> bool,
    ) -> Option<(MediaState, Option<String>)> {
        let m = manager().ok()?;
        let s = find(&m, app_id)?;
        let id = s.SourceAppUserModelId().ok()?.to_string();
        let props = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let info = s.GetPlaybackInfo().ok();
        let controls = info.as_ref().and_then(|i| i.Controls().ok());
        let tl = s.GetTimelineProperties().ok();
        // TimeSpan er i 100-nanosekunder.
        let ticks = |d: windows::Foundation::TimeSpan| d.Duration as f64 / 10_000_000.0;
        let position = tl.as_ref().and_then(|t| t.Position().ok()).map(ticks).unwrap_or(0.0);
        let duration = tl.as_ref().and_then(|t| t.EndTime().ok()).map(ticks).unwrap_or(0.0);

        let key = format!(
            "{id}|{}|{}",
            props.Title().map(|h| h.to_string()).unwrap_or_default(),
            props.Artist().map(|h| h.to_string()).unwrap_or_default()
        );
        let thumb = if want_thumb(&key) {
            props.Thumbnail().ok().and_then(|r| read_thumbnail(&r).ok())
        } else {
            None
        };

        let st = MediaState {
            source: format!("smtc:{id}"),
            source_name: friendly_name(&id),
            title: props.Title().map(|h| h.to_string()).unwrap_or_default(),
            artist: props.Artist().map(|h| h.to_string()).unwrap_or_default(),
            album: props.AlbumTitle().map(|h| h.to_string()).unwrap_or_default(),
            playing: is_playing(&s),
            position,
            duration,
            can_prev: controls
                .as_ref()
                .and_then(|c| c.IsPreviousEnabled().ok())
                .unwrap_or(true),
            can_next: controls
                .as_ref()
                .and_then(|c| c.IsNextEnabled().ok())
                .unwrap_or(true),
            has_media: true,
            // Bare hvis spilleren faktisk lar oss styre det (nettlesere gjør ikke det).
            shuffle: info
                .as_ref()
                .filter(|_| controls.as_ref().and_then(|c| c.IsShuffleEnabled().ok()).unwrap_or(false))
                .and_then(|i| i.IsShuffleActive().ok())
                .and_then(|r| r.Value().ok()),
            repeat: info
                .as_ref()
                .filter(|_| controls.as_ref().and_then(|c| c.IsRepeatEnabled().ok()).unwrap_or(false))
                .and_then(|i| i.AutoRepeatMode().ok())
                .and_then(|r| r.Value().ok())
                .map(|m| repeat_name(m).into()),
            ..Default::default()
        };
        Some((st, thumb))
    }

    fn read_thumbnail(
        r: &windows::Storage::Streams::IRandomAccessStreamReference,
    ) -> windows::core::Result<String> {
        use base64::Engine;
        let stream = r.OpenReadAsync()?.get()?;
        let size = stream.Size()? as u32;
        if size == 0 || size > 8 * 1024 * 1024 {
            return Err(windows::core::Error::empty());
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.get()?;
        let mut buf = vec![0u8; size as usize];
        reader.ReadBytes(&mut buf)?;
        let mime = stream
            .ContentType()
            .map(|h: HSTRING| h.to_string())
            .ok()
            .filter(|m| m.starts_with("image/"))
            .unwrap_or_else(|| "image/png".into());
        Ok(format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(buf)
        ))
    }

    /// Hopp til et sted i sangen (sekunder).
    pub fn seek(app_id: Option<&str>, secs: f64) -> Result<(), String> {
        let m = manager().map_err(|e| e.to_string())?;
        let s = find(&m, app_id).ok_or("No media is playing")?;
        let ticks = (secs.max(0.0) * 10_000_000.0) as i64;
        let ok = s
            .TryChangePlaybackPositionAsync(ticks)
            .and_then(|o| o.get())
            .map_err(|e| e.to_string())?;
        if ok { Ok(()) } else { Err("This player doesn't let you seek in the song".into()) }
    }

    fn repeat_name(m: windows::Media::MediaPlaybackAutoRepeatMode) -> &'static str {
        use windows::Media::MediaPlaybackAutoRepeatMode as R;
        match m {
            R::List => "all",
            R::Track => "one",
            _ => "off",
        }
    }

    /// Tilfeldig rekkefølge / gjenta via Windows-medier. `Ok(false)` = spilleren
    /// støtter det ikke (gjelder nettlesere), så må vi prøve noe annet.
    pub fn toggle_mode(app_id: Option<&str>, kind: &str) -> Result<bool, String> {
        use windows::Media::MediaPlaybackAutoRepeatMode as R;
        let m = manager().map_err(|e| e.to_string())?;
        let s = find(&m, app_id).ok_or("No media is playing")?;
        let info = s.GetPlaybackInfo().map_err(|e| e.to_string())?;
        let c = info.Controls().map_err(|e| e.to_string())?;
        let op = if kind == "shuffle" {
            if !c.IsShuffleEnabled().unwrap_or(false) {
                return Ok(false);
            }
            let cur = info.IsShuffleActive().ok().and_then(|r| r.Value().ok()).unwrap_or(false);
            s.TryChangeShuffleActiveAsync(!cur)
        } else {
            if !c.IsRepeatEnabled().unwrap_or(false) {
                return Ok(false);
            }
            let cur = info.AutoRepeatMode().ok().and_then(|r| r.Value().ok()).unwrap_or(R::None);
            let next = match cur {
                R::None => R::List,
                R::List => R::Track,
                _ => R::None,
            };
            s.TryChangeAutoRepeatModeAsync(next)
        };
        op.and_then(|o| o.get()).map_err(|e| e.to_string())
    }

    pub fn command(app_id: Option<&str>, cmd: &str) -> Result<(), String> {
        let m = manager().map_err(|e| e.to_string())?;
        let s = find(&m, app_id).ok_or("No media is playing")?;
        let op = match cmd {
            "playPause" => s.TryTogglePlayPauseAsync(),
            "play" => s.TryPlayAsync(),
            "pause" => s.TryPauseAsync(),
            "next" => s.TrySkipNextAsync(),
            "previous" => s.TrySkipPreviousAsync(),
            _ => return Err(format!("Ukjent kommando: {cmd}")),
        };
        op.and_then(|o| o.get()).map_err(|e| e.to_string())?;
        Ok(())
    }
}

// På andre systemer enn Windows (f.eks. når koden testes på Linux)
// finnes ikke dette, så vi later som det ikke spilles noe.
#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn list() -> Vec<SourceInfo> {
        vec![]
    }
    pub fn resolve_id(_app_id: Option<&str>) -> Option<String> {
        None
    }
    pub fn state(
        _app_id: Option<&str>,
        _want_thumb: &dyn Fn(&str) -> bool,
    ) -> Option<(MediaState, Option<String>)> {
        None
    }
    pub fn seek(_app_id: Option<&str>, _secs: f64) -> Result<(), String> {
        Err("Windows media is only available on Windows".into())
    }
    pub fn command(_app_id: Option<&str>, _cmd: &str) -> Result<(), String> {
        Err("Windows media is only available on Windows".into())
    }
    pub fn toggle_mode(_app_id: Option<&str>, _kind: &str) -> Result<bool, String> {
        Ok(false)
    }
}

pub use imp::*;
