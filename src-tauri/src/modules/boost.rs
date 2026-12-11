//! Lydboost: Jarvis-panel som styrer Equalizer APO (gratis lyd-driver for Windows).
//! Appen skriver sin egen fil `privat-desktop.txt` i Equalizer APO sin config-mappe
//! og legger `Include: privat-desktop.txt` nederst i config.txt. Peace og Editor
//! kan fortsatt brukes ved siden av; vi rører bare vår egen linje og fil.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const FILE: &str = "privat-desktop.txt";
const INCLUDE: &str = "Include: privat-desktop.txt";
/// Maks boost. Mer enn dette skurrer på de fleste hodesett.
const MAX_BOOST: f32 = 10.0;
const MAX_EQ: f32 = 8.0;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Boost {
    /// Forsterkning i dB (0 = av).
    pub boost: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
}

#[derive(Serialize)]
pub struct BoostState {
    pub installed: bool,
    /// Peace (avansert EQ for Equalizer APO) ligger i config-mappa.
    pub peace: bool,
    pub writable: bool,
    pub values: Boost,
}

fn install_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::*;
        let mut buf = vec![0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        let r = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\EqualizerAPO"),
            w!("InstallPath"),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        );
        if r == ERROR_SUCCESS {
            let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
            let p = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
            if p.join("config").is_dir() {
                return Some(p);
            }
        }
    }
    let p = PathBuf::from(r"C:\Program Files\EqualizerAPO");
    p.join("config").is_dir().then_some(p)
}

fn config_dir() -> Option<PathBuf> {
    install_dir().map(|p| p.join("config"))
}

fn num_after(line: &str, key: &str) -> Option<f32> {
    let i = line.find(key)? + key.len();
    line[i..].split_whitespace().next()?.parse().ok()
}

fn read(dir: &PathBuf) -> Boost {
    let mut b = Boost::default();
    let Ok(txt) = std::fs::read_to_string(dir.join(FILE)) else { return b };
    for l in txt.lines() {
        if l.starts_with("Preamp:") {
            b.boost = num_after(l, "Preamp:").unwrap_or(0.0);
        } else if l.contains(" LS ") {
            b.bass = num_after(l, "Gain").unwrap_or(0.0);
        } else if l.contains(" PK ") {
            b.mid = num_after(l, "Gain").unwrap_or(0.0);
        } else if l.contains(" HS ") {
            b.treble = num_after(l, "Gain").unwrap_or(0.0);
        }
    }
    b
}

fn render(b: &Boost) -> String {
    format!(
        "# Skrevet av Privat Desktop (lydboost i dokken). Endres fra appen.\r\n\
         Preamp: {:.1} dB\r\n\
         Filter: ON LS Fc 105 Hz Gain {:.1} dB\r\n\
         Filter: ON PK Fc 1000 Hz Gain {:.1} dB Q 0.7\r\n\
         Filter: ON HS Fc 8000 Hz Gain {:.1} dB\r\n",
        b.boost, b.bass, b.mid, b.treble
    )
}

/// Skriver vår fil og sørger for Include-linja i config.txt.
fn write(dir: &PathBuf, b: &Boost) -> std::io::Result<()> {
    std::fs::write(dir.join(FILE), render(b))?;
    let cfg = dir.join("config.txt");
    let cur = std::fs::read_to_string(&cfg).unwrap_or_default();
    if !cur.lines().any(|l| l.trim().eq_ignore_ascii_case(INCLUDE)) {
        let mut s = cur;
        if !s.is_empty() && !s.ends_with('\n') {
            s.push_str("\r\n");
        }
        s.push_str(INCLUDE);
        s.push_str("\r\n");
        std::fs::write(&cfg, s)?;
    }
    Ok(())
}

fn writable(dir: &PathBuf) -> bool {
    let t = dir.join(".privat-desktop-test");
    let ok = std::fs::write(&t, b"x").is_ok();
    let _ = std::fs::remove_file(&t);
    ok
}

#[tauri::command]
pub async fn boost_get() -> BoostState {
    tauri::async_runtime::spawn_blocking(|| match config_dir() {
        None => BoostState { installed: false, peace: false, writable: false, values: Boost::default() },
        Some(d) => BoostState { installed: true, peace: d.join("Peace.exe").is_file(), writable: writable(&d), values: read(&d) },
    })
    .await
    .unwrap_or(BoostState { installed: false, peace: false, writable: false, values: Boost::default() })
}

#[tauri::command]
pub async fn boost_set(values: Boost) -> Result<(), String> {
    let mut b = values;
    b.boost = b.boost.clamp(0.0, MAX_BOOST);
    for v in [&mut b.bass, &mut b.mid, &mut b.treble] {
        *v = v.clamp(-MAX_EQ, MAX_EQ);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let d = config_dir().ok_or("Equalizer APO er ikke installert")?;
        write(&d, &b).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Gir vanlige brukere skrivetilgang til config-mappa (én UAC-boks), så appen kan styre boosten.
#[tauri::command]
pub async fn boost_grant() -> Result<(), String> {
    let d = config_dir().ok_or("Equalizer APO er ikke installert")?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // *S-1-5-32-545 = gruppen «Brukere» (virker på alle språk).
        let inner = format!("icacls '{}' /grant '*S-1-5-32-545:(OI)(CI)M' /T", d.display());
        let cmd = format!(
            "Start-Process powershell -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList '-NoProfile','-Command',\"{}\"",
            inner.replace('"', "`\"")
        );
        let st = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &cmd])
            .creation_flags(0x0800_0000)
            .status()
            .map_err(|e| e.to_string())?;
        if !st.success() || !writable(&d) {
            return Err("Fikk ikke tilgang (avbrøt du UAC-boksen?)".into());
        }
    }
    let _ = d;
    Ok(())
}

/// Åpner nedlasting av Equalizer APO ("apo") eller Peace ("peace"), eller starter Peace ("open-peace").
#[tauri::command]
pub async fn boost_open(what: String) {
    let target = match what.as_str() {
        "apo" => "https://sourceforge.net/projects/equalizerapo/files/latest/download".to_string(),
        "peace" => "https://sourceforge.net/projects/peace-equalizer-apo-extension/files/latest/download".to_string(),
        "open-peace" => match config_dir() {
            Some(d) => d.join("Peace.exe").display().to_string(),
            None => return,
        },
        _ => return,
    };
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer.exe").arg(target).spawn();
    let _ = target;
}
