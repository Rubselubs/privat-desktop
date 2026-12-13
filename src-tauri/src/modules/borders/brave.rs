//! Jarvis-tema i Brave (brave-theme/ i repoet, lagt inn av Installer-Brave-Jarvis.ps1 i
//! %LOCALAPPDATA%\PrivatDesktop\Brave-Jarvis). Når Jarvis-fargen endres:
//!   * Stil\accent.json: YT Music/Docs-utvidelsen leser den hvert 3. s og bytter farge med en gang.
//!   * Tema (fanefargene) er fast Jarvis-rød og røres ikke.
//! Gjør ingenting hvis temaet ikke er installert.

use super::steam::{hsl_rgb, hue_js};

/// Samme tabell som $temaFarger i brave-theme/Installer-Brave-Jarvis.ps1: navn, metning (x js), lyshet.
const THEME: [(&str, f64, f64); 18] = [
    ("frame", 0.45, 0.06),
    ("frame_inactive", 0.30, 0.045),
    ("frame_incognito", 0.20, 0.05),
    ("frame_incognito_inactive", 0.15, 0.04),
    ("background_tab", 0.40, 0.075),
    ("background_tab_inactive", 0.30, 0.06),
    ("toolbar", 0.42, 0.10),
    ("toolbar_text", 1.00, 0.92),
    ("toolbar_button_icon", 1.00, 0.66),
    ("tab_text", 1.00, 0.95),
    ("tab_background_text", 0.35, 0.70),
    ("tab_background_text_inactive", 0.25, 0.55),
    ("bookmark_text", 0.50, 0.86),
    ("omnibox_background", 0.45, 0.05),
    ("omnibox_text", 1.00, 0.94),
    ("ntp_background", 0.45, 0.05),
    ("ntp_text", 1.00, 0.94),
    ("ntp_link", 1.00, 0.65),
];

fn hj(hex: &str) -> (String, f64, f64) {
    let (hex, h, js) = hue_js(hex);
    (hex, (h * 10.0).round() / 10.0, (js * 100.0).round() / 100.0)
}

pub fn accent_json(hex: &str) -> String {
    let (hex, h, js) = hj(hex);
    format!("{{\"hex\": \"{hex}\", \"jh\": {h:.1}, \"js\": {js:.2}}}")
}

#[allow(dead_code)]
pub fn theme_manifest(hex: &str) -> String {
    let (hex, h, js) = hj(hex);
    let lines: Vec<String> = THEME.iter().map(|(n, sm, l)| format!("      \"{n}\": [{}]", hsl_rgb(h, sm * js, *l))).collect();
    format!(
        "{{\n  \"manifest_version\": 3,\n  \"name\": \"Jarvis (Privat Desktop)\",\n  \"version\": \"1.0.0\",\n  \"description\": \"Jarvis-farger fra Privat Desktop. Farge: {hex}\",\n  \"theme\": {{\n    \"images\": {{ \"theme_ntp_background\": \"images/ntp.jpg\" }},\n    \"properties\": {{ \"ntp_background_alignment\": \"center\", \"ntp_background_repeat\": \"no-repeat\" }},\n    \"colors\": {{\n{}\n    }}\n  }}\n}}",
        lines.join(",\n")
    )
}

const EXTENSION: [(&str, &str); 4] = [
    ("manifest.json", include_str!("../../../../brave-theme/stil/manifest.json")),
    ("bakgrunn.js", include_str!("../../../../brave-theme/stil/bakgrunn.js")),
    ("spiller.js", include_str!("../../../../brave-theme/stil/spiller.js")),
    ("spiller-side.js", include_str!("../../../../brave-theme/stil/spiller-side.js")),
];

fn write_if_changed(file: &std::path::Path, text: &str) -> bool {
    if std::fs::read_to_string(file).ok().as_deref().map(|t| t.trim_start_matches('\u{feff}')) == Some(text) {
        return false;
    }
    match std::fs::write(file, text) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("Brave-tema: kunne ikke skrive {}: {e}", file.display());
            false
        }
    }
}

pub fn write(hex: &str) {
    let Ok(la) = std::env::var("LOCALAPPDATA") else { return };
    let root = std::path::Path::new(&la).join("PrivatDesktop").join("Brave-Jarvis");
    let stil = root.join("Stil");
    if stil.join("manifest.json").is_file() {
        write_if_changed(&stil.join("accent.json"), &accent_json(hex));
        // Hold utvidelsen oppdatert (musikkpanelets bro til YouTube Music). Brave leser
        // en upakket utvidelse på nytt ved omstart.
        for (name, text) in EXTENSION {
            write_if_changed(&stil.join(name), text);
        }
    }
    // Fanefargene (Tema) står fast i Jarvis-rødt (Ruben valgte det): bare sidene følger fargen.
}

#[cfg(test)]
mod tests {
    #[test]
    fn red() {
        let m = super::theme_manifest("#ff3347");
        assert!(m.contains("\"toolbar_button_icon\": [255, 82, 99]"), "{m}");
        assert!(serde_json::from_str::<serde_json::Value>(&m).is_ok());
        assert_eq!(super::accent_json("#FF3347"), "{\"hex\": \"#ff3347\", \"jh\": 354.1, \"js\": 1.00}");
    }
}
