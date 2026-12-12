//! Jarvis-tema i Steam (Millennium): skriver accent.css i temaet når Jarvis-fargen
//! endres, så Steam følger fargen med en gang (temaets jarvis.js leser fila hvert 3. s).
//! Gjør ingenting hvis temaet ikke er installert.
//! Samme for Discord-temaet (Vencord/BetterDiscord), som laster fila på nytt selv.

pub(super) fn hsl_rgb(h: f64, s: f64, l: f64) -> String {
    let h = ((h % 360.0) + 360.0) % 360.0 / 360.0;
    if s <= 0.0 {
        let v = (l * 255.0).round();
        return format!("{v}, {v}, {v}");
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |t: f64| {
        let t = (t + 1.0) % 1.0;
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let c = |x: f64| (x * 255.0).round() as i32;
    format!("{}, {}, {}", c(f(h + 1.0 / 3.0)), c(f(h)), c(f(h - 1.0 / 3.0)))
}

/// Jarvis-fargen som fargetone (grader) og metningsfaktor (js), som i appens CSS.
pub(super) fn hue_js(hex: &str) -> (String, f64, f64) {
    let hex = if hex.len() == 7 && hex.starts_with('#') && u32::from_str_radix(&hex[1..], 16).is_ok() { hex.to_lowercase() } else { "#ff3347".into() };
    let ch = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
    let (r, g, b) = (ch(1), ch(3), ch(5));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let (mut h, mut s) = (0.0, 0.0);
    if max != min {
        let d = max - min;
        s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
        h = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h *= 60.0;
    }
    let js = if s < 0.25 { s } else { 1.0 };
    (hex, h, js)
}

/// Samme innhold som Lag-AccentCss i steam-theme/Installer-Steam-Jarvis.ps1.
pub fn accent_css(hex: &str) -> String {
    let (hex, h, js) = hue_js(hex);
    let table: [(&str, f64, f64); 13] = [
        ("--st-accent-1", 1.00, 0.60),
        ("--st-accent-2", 1.00, 0.70),
        ("--st-background", 0.45, 0.035),
        ("--st-color-1", 0.40, 0.055),
        ("--st-color-2", 0.35, 0.09),
        ("--st-color-3", 0.40, 0.065),
        ("--st-color-4", 0.38, 0.075),
        ("--st-color-5", 0.30, 0.13),
        ("--st-color-6", 0.30, 0.12),
        ("--st-green", 1.00, 0.50),
        ("--st-green-hover", 1.00, 0.58),
        ("--st-blue", 0.70, 0.38),
        ("--st-blue-hover", 0.70, 0.45),
    ];
    let lines: Vec<String> = table.iter().map(|(n, sm, ll)| format!("  {n}: {} !important;", hsl_rgb(h, sm * js, *ll))).collect();
    format!(
        "/* Skrevet av Privat Desktop. Jarvis-farge: {hex} */\n:root {{\n  --jh: {h:.1}deg !important;\n  --js: {js:.2} !important;\n{}\n}}\n",
        lines.join("\n")
    )
}

/// Skriver fila hvis Jarvis-temaet finnes i Steam. Feil ignoreres.
pub fn write(hex: &str) {
    let Some(root) = crate::modules::jarvis::actions::steam_path() else { return };
    let dir = std::path::Path::new(&root.replace('/', "\\")).join("millennium").join("themes").join("Jarvis").join("jarvis");
    if !dir.is_dir() {
        return;
    }
    let css = accent_css(hex);
    let file = dir.join("accent.css");
    if std::fs::read_to_string(&file).ok().as_deref() == Some(css.as_str()) {
        return;
    }
    if let Err(e) = std::fs::write(&file, css) {
        log::warn!("Steam-tema: kunne ikke skrive accent.css: {e}");
    }
}

/// Discord (Vencord/BetterDiscord): bytt første --jh og --js i Jarvis.theme.css.
pub fn discord_css(text: &str, hex: &str) -> String {
    let (_, h, js) = hue_js(hex);
    let mut t = text.to_string();
    for (key, val) in [("--jh:", format!("--jh: {h:.1}deg;")), ("--js:", format!("--js: {js:.2};"))] {
        if let Some(a) = t.find(key) {
            if let Some(e) = t[a..].find(';') {
                t.replace_range(a..a + e + 1, &val);
            }
        }
    }
    t
}

pub fn write_discord(hex: &str) {
    let Ok(ad) = std::env::var("APPDATA") else { return };
    for app in ["Vencord", "BetterDiscord"] {
        let f = std::path::Path::new(&ad).join(app).join("themes").join("Jarvis.theme.css");
        let Ok(old) = std::fs::read_to_string(&f) else { continue };
        let old = old.trim_start_matches('\u{feff}').to_string();
        let new = discord_css(&old, hex);
        // Hver lagring laster temaet på nytt i Discord: bare når noe faktisk endres.
        if new != old {
            if let Err(e) = std::fs::write(&f, new) {
                log::warn!("Discord-tema: kunne ikke skrive {}: {e}", f.display());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn red() {
        let c = super::accent_css("#ff3347");
        assert!(c.contains("--st-accent-1: 255, 51, 71 !important;"), "{c}");
        assert!(c.contains("--js: 1.00"));
    }
    #[test]
    fn discord() {
        let t = ":root{--jh:354deg;--js:1;--x:2}\n.a{--jh:0deg;}";
        let n = super::discord_css(t, "#3366ff");
        assert_eq!(n, ":root{--jh: 225.0deg;--js: 1.00;--x:2}\n.a{--jh:0deg;}");
    }
}
