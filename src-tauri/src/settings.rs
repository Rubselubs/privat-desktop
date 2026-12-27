//! Innstillinger som lagres i en JSON-fil.
//!
//! Filen ligger i `%APPDATA%\com.privatdesktop.app\settings.json`.
//! Hvert panel (musikk nå, AI-chat og bakgrunn senere) har sin egen
//! `PanelSettings`-oppføring, så nye moduler får lagring "gratis".

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelSettings {
    /// Om panelet skal vises når appen starter.
    pub visible: bool,
    /// Gjennomsiktighet i prosent, 10–100.
    pub opacity: u8,
    pub width: f64,
    pub height: f64,
    /// Posisjon på skjermen. `None` = midt på skjermen.
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub always_on_top: bool,
    /// Ton ned panelet når musen ikke er over det.
    pub auto_hide: bool,
    /// Sekunder før auto-skjul slår inn.
    pub auto_hide_delay: u32,
    /// Hvor synlig panelet er når det er auto-skjult (prosent).
    pub auto_hide_opacity: u8,
    /// Sekunder uten mus over før panelet krymper til en sirkel (når det er slått på).
    pub bubble_delay: u32,
    /// Hvordan sirkelen åpnes: "hover", "click" eller "ctrl" (klikk = panelets egen handling).
    /// Tom = panelets standard.
    pub bubble_open: String,
    /// Hva sirkelen viser (systemmåleren: "cpu_temp", "gpu_temp", ...). Tom = standard.
    pub bubble_show: String,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            visible: true,
            opacity: 90,
            width: 380.0,
            height: 150.0,
            x: None,
            y: None,
            always_on_top: false,
            auto_hide: false,
            auto_hide_delay: 3,
            auto_hide_opacity: 15,
            bubble_delay: 20,
            bubble_open: String::new(),
            bubble_show: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicSettings {
    /// "auto" (det som spiller, YouTube Music i Brave foretrukket), "ytm" (YouTube Music via
    /// Artex-utvidelsen) eller "smtc:<app-id>". Gamle "ytmd" (YouTube Music Desktop, fjernet)
    /// leses som "auto".
    pub source: String,
    /// Spillelister du har limt inn selv.
    pub playlists: Vec<crate::modules::music::playlists::Playlist>,
    /// Spillelister fra loggen du har fjernet fra lista.
    pub hidden_playlists: Vec<String>,
}

impl Default for MusicSettings {
    fn default() -> Self {
        Self {
            source: "auto".into(),
            playlists: Vec::new(),
            hidden_playlists: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatSettings {
    /// Standard for nye faner: "groq" eller "gemini" (claude/openai/ollama er skjult fra 0.7.3).
    pub provider: String,
    pub groq_model: String,
    pub gemini_model: String,
    pub claude_model: String,
    pub openai_model: String,
    pub ollama_model: String,
    pub ollama_url: String,
    /// La Ollama-modeller (f.eks. qwen3) tenke før de svarer. Av = mye raskere.
    pub ollama_think: bool,
    /// Hvor mye Claude tenker før svaret: "low", "medium" eller "high".
    pub claude_effort: String,
    /// Fast instruks som sendes med hver samtale (tom = ingen).
    pub system_prompt: String,
    /// Skriftstørrelse i chatten (px).
    pub font_size: u8,
    /// "jarvis" (standard, rød HUD), "dark", "light" eller "black".
    pub theme: String,
    /// Enter sender meldingen (Shift+Enter gir ny linje).
    pub enter_sends: bool,
    /// Send meldingen med en gang etter tale-input.
    pub voice_autosend: bool,
    /// Oppgave-sentralen: hjernen som skriver issues og reviews ("gemini", "openai", "claude").
    /// "claude" = Claude API (betales per bruk), aldri Claude-abonnementet.
    pub brain: String,
    /// Tom = standardmodellen for hjernen.
    pub brain_model: String,
    /// Hvem som får oppgavene: "copilot", "codex" eller "manual".
    pub agent: String,
    /// GitHub-repoet oppgavene havner i.
    pub repo: String,
    /// Mappen med den lokale kopien av repoet (der Codex jobber). Tom = finn den selv.
    pub repo_dir: String,
    /// Talegjenkjenning: "auto" (OpenAI → Groq → Gemini), "openai", "groq" eller "gemini".
    pub stt: String,
}

/// Raske, gratis standardmodeller (sjekket desember 2026).
pub const GROQ_DEFAULT: &str = "openai/gpt-oss-120b";
pub const GEMINI_DEFAULT: &str = "gemini-3.5-flash-lite";

impl Default for ChatSettings {
    fn default() -> Self {
        Self {
            provider: "groq".into(),
            groq_model: GROQ_DEFAULT.into(),
            gemini_model: GEMINI_DEFAULT.into(),
            claude_model: "claude-opus-5-5".into(),
            openai_model: "gpt-6.2-sol".into(),
            ollama_model: String::new(),
            ollama_url: "http://localhost:11434".into(),
            ollama_think: false,
            claude_effort: "low".into(),
            system_prompt: "You are a helpful assistant. Answer briefly and clearly, in the same language I write in.".into(),
            font_size: 14,
            theme: "jarvis".into(),
            enter_sends: true,
            voice_autosend: true,
            brain: "gemini".into(),
            brain_model: String::new(),
            agent: "codex".into(),
            repo: "Rubselubs/privat-desktop".into(),
            repo_dir: String::new(),
            stt: "auto".into(),
        }
    }
}

/// Animert bakgrunn (bak skrivebordsikonene).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperSettings {
    /// Slår hele bakgrunnsfunksjonen av/på.
    pub enabled: bool,
    /// Bibliotek-mapper. Undermapper blir kategorier.
    pub folders: Vec<String>,
    /// Valgt bakgrunn per skjerm (indeks 0 = hovedskjermen).
    /// I modus "same" brukes bare indeks 0.
    pub current: Vec<String>,
    pub favorites: Vec<String>,
    /// false = vis bare et stillbilde (første bilde i videoen/GIF-en).
    pub animate: bool,
    pub muted: bool,
    /// Lyd for videoer, 0–100 (brukes bare når `muted` er false).
    pub volume: u8,
    /// "cover" (fyll), "contain" (tilpass), "fill" (strekk) eller "center" (midtstill).
    pub fit: String,
    /// Avspillingsfart for video, 0.25–2.0.
    pub speed: f64,
    /// Myk overgang når bakgrunnen byttes.
    pub transition: bool,
    /// "never", "fullscreen", "maximized" (standard) eller "focused".
    pub pause_when: String,
    /// "all" = pause alle skjermer, "monitor" = bare skjermen programmet er på.
    pub pause_scope: String,
    pub pause_on_battery: bool,
    /// Bytt bakgrunn automatisk.
    pub rotate: bool,
    pub rotate_minutes: u32,
    /// "random" eller "order".
    pub rotate_order: String,
    /// "all", "favorites" eller "category".
    pub rotate_source: String,
    pub rotate_category: String,
    /// "same" (samme på alle skjermer), "each" (hver skjerm sin) eller "primary".
    pub monitor_mode: String,
    /// Artex-ramme: egen bakgrunn vises i en boks i midten med rød HUD rundt.
    pub frame: bool,
    /// Hvor mye av skjermen rammen tar på hver side, i prosent (0–40).
    pub frame_size: u8,
    /// Brukes til å oppdatere gamle innstillinger én gang (mangler = 0 = gammel fil).
    #[serde(default)]
    pub settings_version: u32,
}

/// Standard bibliotek-mappe: Dokumenter\Egen desktop app\WallpaperLibrary
/// (finnes på hver PC, uansett brukernavn).
pub fn default_library() -> String {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\Public".into());
    format!("{home}\\Documents\\Egen desktop app\\WallpaperLibrary")
}

impl Default for WallpaperSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            folders: vec![default_library()],
            current: Vec::new(),
            favorites: Vec::new(),
            animate: true,
            muted: true,
            volume: 30,
            fit: "cover".into(),
            speed: 1.0,
            transition: true,
            pause_when: "fullscreen".into(),
            pause_scope: "monitor".into(),
            pause_on_battery: true,
            rotate: false,
            rotate_minutes: 30,
            rotate_order: "random".into(),
            rotate_source: "all".into(),
            rotate_category: String::new(),
            monitor_mode: "same".into(),
            frame: true,
            frame_size: 12,
            settings_version: 5,
        }
    }
}

/// Én app i dokken på venstre side.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockApp {
    /// Snarvei (.lnk/.url) eller program (.exe).
    pub path: String,
    pub name: String,
}

/// Artex-skjermsparer (bildene i bakgrunnsbiblioteket).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreensaverSettings {
    /// Slått av (standard: på).
    pub off: bool,
    /// Minutter uten mus/tastatur/håndkontroll før den starter.
    pub delay_min: u32,
    /// Har sjekket Windows sin «slå av skjermen etter» én gang.
    pub display_checked: bool,
    /// Windows sin egen skjermsparer var på før vi slo den av (settes tilbake hvis vår slås av).
    pub win_saver_was_on: bool,
}

impl Default for ScreensaverSettings {
    fn default() -> Self {
        Self { off: false, delay_min: 2, display_checked: false, win_saver_was_on: false }
    }
}

/// Såpeboblen til venstre på skrivebordet med festede apper.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BubbleSettings {
    /// Slått av (standard: på).
    pub off: bool,
    pub apps: Vec<DockApp>,
    /// Har hentet nettleser-apper (YouTube Music, Google Dokumenter …) første gang.
    pub imported: bool,
}

/// App-dokken nederst på skjermen.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DockSettings {
    pub enabled: bool,
    /// Skjul Windows sine vanlige ikoner på skrivebordet mens dokken er på.
    pub hide_desktop_icons: bool,
    /// Skjul oppgavelinja (auto-skjul) mens dokken er på.
    pub hide_taskbar: bool,
    pub apps: Vec<DockApp>,
    /// Settes når snarveiene på skrivebordet er hentet inn første gang.
    pub imported: bool,
    /// 2 = appene hentes fra oppgavelinja (0.7). Mangler = gammel fil.
    #[serde(default)]
    pub source_version: u32,
    /// Flip dock popups away from monitor edges when the preferred side does not fit.
    pub smart_popup_positioning: bool,
    /// Preferred side for dock popups: "up", "down", "left", or "right".
    pub popup_direction: String,
    /// Win-tasten åpner Artex Start i stedet for Windows sin Start.
    pub start_win_key: bool,
    /// Dock size in percent (85-100). Whole dock incl. hover range scales; window is never resized.
    pub scale_pct: u32,
}

impl Default for DockSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            hide_desktop_icons: false,
            hide_taskbar: false,
            apps: Vec::new(),
            imported: false,
            source_version: 0,
            smart_popup_positioning: true,
            popup_direction: "up".into(),
            start_win_key: true,
            scale_pct: 95,
        }
    }
}

/// Røde vinduskanter på andre programmer (Windows 11).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BorderSettings {
    pub enabled: bool,
    /// Programmer som aldri skal få rød kant (exe-navn), f.eks. spill.
    pub exclude: Vec<String>,
}

impl Default for BorderSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            exclude: vec![
                "BlackDesert64.exe".into(),
                "BlackDesert32.exe".into(),
                "BlackDesertLauncher.exe".into(),
                "BlackDesertPatcher32.pae".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeySettings {
    /// Vis/skjul musikkpanelet. Format: "CommandOrControl+Alt+M".
    pub toggle_music: String,
    /// Vis/skjul AI-chatten.
    pub toggle_chat: String,
    /// Åpne/lukke bakgrunnsbiblioteket.
    pub toggle_wallpapers: String,
    /// Vis/skjul Claude.ai-vinduet.
    pub toggle_claude: String,
    /// Vis/skjul systemmåleren (CPU, GPU, RAM).
    pub toggle_sysmon: String,
    /// Hold inne for å snakke til Artex uten vekkeord (slipp = utfør).
    pub voice: String,
    /// Slå av/på at paneler krymper til en sirkel når de ikke brukes.
    pub toggle_panel_bubbles: String,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            toggle_music: "CommandOrControl+Alt+M".into(),
            toggle_chat: "CommandOrControl+Alt+C".into(),
            toggle_wallpapers: "CommandOrControl+Alt+B".into(),
            toggle_claude: "CommandOrControl+Alt+A".into(),
            voice: "CommandOrControl+Alt+V".into(),
            toggle_sysmon: "CommandOrControl+Alt+S".into(),
            toggle_panel_bubbles: "Shift+Alt+W".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub panels: HashMap<String, PanelSettings>,
    pub music: MusicSettings,
    pub chat: ChatSettings,
    pub wallpaper: WallpaperSettings,
    pub dock: DockSettings,
    pub bubble: BubbleSettings,
    pub screensaver: ScreensaverSettings,
    pub borders: BorderSettings,
    pub hotkeys: HotkeySettings,
    /// Settes til true første gang appen har slått på autostart.
    pub autostart_initialized: bool,
    /// Panelene var tidligere tvunget øverst; ett engangsskifte til «ikke øverst».
    pub panels_on_top_migrated: bool,
    /// Versjonen som sist slo på autostart (ny versjon = slå på igjen).
    pub autostart_version: String,
    /// Artex-fargen, f.eks. "#ff3347" (tom = standard rød).
    pub accent: String,
    /// Artex-fargen følger hovedfargen i bakgrunnen.
    pub accent_auto: bool,
    /// «Artex»-stemmekommandoer slått av (standard: på).
    pub jarvis_off: bool,
    /// Paneler krymper til en sirkel etter en stund uten mus over (Shift+Alt+W).
    pub panel_bubbles: bool,
    /// Sirkelen åpner seg ikke innover mot skjermens midte slått av (standard: på).
    pub panel_inward_off: bool,
    /// Låseskjerm/innlogging følger bakgrunnen i Artex-stil slått av (standard: på).
    pub lockscreen_off: bool,
    /// Widgets og paneler kan ikke flyttes/endres (manuell lås).
    pub widgets_locked: bool,
    /// Automatisk lås mens et spill har fokus slått av (standard: på).
    pub widgets_autolock_off: bool,
    /// Fokusmodus i spill (stillbilde + Artex-rødt) slått av (standard: på).
    pub focus_off: bool,
    /// Windows-aksentfargen følger Artex-fargen slått av (standard: på).
    pub win_accent_off: bool,
    /// Windows sine egne farger fra før appen tok over (JSON), settes tilbake når det skrus av.
    pub win_accent_backup: String,
    /// Black Desert: bosstidtaker og kupongkoder.
    pub bdo: crate::modules::bdo::BdoSettings,
}

impl Settings {
    pub fn panel(&self, label: &str) -> PanelSettings {
        self.panels.get(label).cloned().unwrap_or_default()
    }
}

/// Delt tilstand som Tauri holder på for oss.
pub struct SettingsState {
    pub inner: Mutex<Settings>,
    path: PathBuf,
    dirty: AtomicBool,
}

/// Skriver til en midlertidig fil først, så fila aldri blir halvskrevet.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Leser settings.json. Er den i orden, tas en kopi til settings.backup.json. Kan den ikke
/// leses, brukes kopien, og den ødelagte fila tas vare på som settings.broken.json
/// (før ble alt satt til standard og den gamle fila skrevet over).
fn read_or_restore(path: &Path) -> Settings {
    let backup = path.with_file_name("settings.backup.json");
    let parse = |p: &Path| -> Result<(String, Settings), String> {
        let t = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
        let s = serde_json::from_str(&t).map_err(|e| e.to_string())?;
        Ok((t, s))
    };
    let err = match parse(path) {
        Ok((text, s)) => {
            if std::fs::read_to_string(&backup).ok().as_deref() != Some(text.as_str()) {
                if let Err(e) = write_atomic(&backup, &text) {
                    crate::logfile::write(&format!("innstillinger: fikk ikke lagret kopien: {e}"));
                }
            }
            return s;
        }
        Err(e) => e,
    };
    // Aller første start: ingen filer ennå.
    if !path.exists() && !backup.exists() {
        return Settings::default();
    }
    crate::logfile::write(&format!("innstillinger: kan ikke lese settings.json ({err})"));
    if path.exists() {
        let _ = std::fs::copy(path, path.with_file_name("settings.broken.json"));
    }
    match parse(&backup) {
        Ok((_, s)) => {
            crate::logfile::write("innstillinger: hentet tilbake fra settings.backup.json");
            s
        }
        Err(e) => {
            crate::logfile::write(&format!("innstillinger: ingen brukbar kopi ({e}), starter med standard"));
            Settings::default()
        }
    }
}

impl SettingsState {
    pub fn load(app: &AppHandle) -> Self {
        let dir = app
            .path()
            .app_config_dir()
            .unwrap_or_else(|_| PathBuf::from("."));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("settings.json");
        let mut settings = read_or_restore(&path);
        if !settings.panels_on_top_migrated {
            for p in settings.panels.values_mut() {
                p.always_on_top = false;
            }
            settings.panels_on_top_migrated = true;
        }
        Self {
            inner: Mutex::new(settings),
            path,
            dirty: AtomicBool::new(false),
        }
    }

    pub fn get(&self) -> Settings {
        self.inner.lock().unwrap().clone()
    }

    /// Endre innstillingene og lagre med en gang.
    pub fn update<F: FnOnce(&mut Settings)>(&self, f: F) {
        {
            let mut s = self.inner.lock().unwrap();
            f(&mut s);
        }
        self.save_now();
    }

    /// Endre innstillingene, men lagre litt senere (brukes når vinduet
    /// flyttes/endrer størrelse, for å ikke skrive til disk hundre ganger).
    pub fn update_later<F: FnOnce(&mut Settings)>(&self, f: F) {
        let mut s = self.inner.lock().unwrap();
        f(&mut s);
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn save_if_dirty(&self) {
        if self.dirty.swap(false, Ordering::Relaxed) {
            self.save_now();
        }
    }

    pub fn save_now(&self) {
        let json = {
            let s = self.inner.lock().unwrap();
            serde_json::to_string_pretty(&*s).unwrap_or_default()
        };
        let _ = write_atomic(&self.path, &json);
    }
}

// ---------- Kommandoer som frontend (JavaScript) kan kalle ----------

#[tauri::command]
pub fn get_settings(state: tauri::State<SettingsState>) -> Settings {
    state.get()
}

#[tauri::command]
pub fn get_panel_settings(label: String, state: tauri::State<SettingsState>) -> PanelSettings {
    crate::startup_ok();
    state.get().panel(&label)
}

#[tauri::command]
pub fn save_panel_settings(
    label: String,
    mut panel: PanelSettings,
    state: tauri::State<SettingsState>,
) {
    panel.opacity = panel.opacity.clamp(10, 100);
    panel.auto_hide_opacity = panel.auto_hide_opacity.clamp(0, 100);
    state.update(|s| {
        // Posisjon og størrelse lagres av Rust når vinduet flyttes/endres
        // (se panels.rs), så vi beholder de verdiene her.
        if let Some(old) = s.panels.get(&label) {
            panel.x = old.x;
            panel.y = old.y;
            panel.width = old.width;
            panel.height = old.height;
        }
        s.panels.insert(label, panel);
    });
}

#[tauri::command]
pub fn get_chat_settings(state: tauri::State<SettingsState>) -> ChatSettings {
    state.get().chat
}

#[tauri::command]
pub fn save_chat_settings(mut chat: ChatSettings, state: tauri::State<SettingsState>) {
    chat.font_size = chat.font_size.clamp(10, 28);
    crate::modules::chat::providers::set_stt(&chat.stt);
    state.update(|s| s.chat = chat);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("artex-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn forste_start_gir_standard_uten_filer() {
        let d = dir("ny");
        assert!(!read_or_restore(&d.join("settings.json")).widgets_locked);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
    }

    #[test]
    fn odelagt_fil_hentes_fra_kopien_og_tas_vare_paa() {
        let d = dir("odelagt");
        let p = d.join("settings.json");
        std::fs::write(&p, r#"{"widgets_locked":true}"#).unwrap();
        assert!(read_or_restore(&p).widgets_locked); // lager kopien
        for bad in ["", "{\"widgets_locked\":tr", "\0\0\0"] {
            std::fs::write(&p, bad).unwrap();
            assert!(read_or_restore(&p).widgets_locked);
            assert_eq!(std::fs::read_to_string(d.join("settings.broken.json")).unwrap(), bad);
            // Kopien skal ikke skrives over av den ødelagte fila.
            assert!(std::fs::read_to_string(d.join("settings.backup.json")).unwrap().contains("true"));
        }
        std::fs::remove_file(&p).unwrap();
        assert!(read_or_restore(&p).widgets_locked);
    }

    #[test]
    fn begge_odelagt_gir_standard_men_beholder_fila() {
        let d = dir("begge");
        let p = d.join("settings.json");
        std::fs::write(&p, "x").unwrap();
        std::fs::write(d.join("settings.backup.json"), "y").unwrap();
        assert!(!read_or_restore(&p).widgets_locked);
        assert_eq!(std::fs::read_to_string(d.join("settings.broken.json")).unwrap(), "x");
    }
}
