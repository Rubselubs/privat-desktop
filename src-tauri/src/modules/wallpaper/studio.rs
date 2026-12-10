//! Bakgrunnsstudio: lag bakgrunner med Gemini, steg for steg.
//!
//!   1. `studio_generate` – lag et bilde fra en beskrivelse, eller endre bildet du har
//!      (Gemini «Nano Banana», betalt API: ca. 5 cent per bilde i 2K).
//!   2. `studio_upscale`  – skaler til 4K lokalt på skjermkortet med Real-ESRGAN (gratis).
//!      Programmet lastes ned første gang (ca. 45 MB) til appens datamappe.
//!   3. Animasjonen males i biblioteket (src/wallpaper/studio.js) og lagres som en liten
//!      `.live.json` ved siden av bildet. `src/wallpaper/live.js` spiller den av.
//!   4. `studio_save`     – legger bildet (+ animasjonen) i bibliotek-mappa.
//!
//! Alle mellomversjoner ligger i appens cache-mappe (`studio/`), ikke i biblioteket.

use super::{cfg, rescan, EVT_LIBRARY};
use crate::modules::chat::keys;
use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// Gemini-modellen som lager og endrer bildene.
const IMAGE_MODEL: &str = "gemini-nano-banana-2.1";
const GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
/// Størrelsen Gemini lager. 2K + lokal 4×-oppskalering gir skarpe 4K-bilder billig.
const IMAGE_SIZE: &str = "2K";
const ESRGAN_URL: &str =
    "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip";
const EVT_PROGRESS: &str = "studio-progress";
/// 4K-bredde (UHD). Høyden følger bildets form.
const TARGET_W: u32 = 3840;

#[derive(Serialize)]
pub struct StudioImage {
    pub path: String,
    pub width: u32,
    pub height: u32,
    /// Gemini-samtalen bildet hører til, så neste endring husker hva som er gjort før.
    pub interaction: Option<String>,
    /// Tekst fra Gemini (f.eks. hvorfor den ikke ville lage bildet).
    pub note: Option<String>,
}

fn studio_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_cache_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("studio")
}

fn tools_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("tools")
        .join("realesrgan")
}

fn progress(app: &AppHandle, text: &str) {
    let _ = app.emit(EVT_PROGRESS, text.to_string());
}

fn stamp() -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{t}")
}

fn ensure_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let d = studio_dir(app);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let _ = app.asset_protocol_scope().allow_directory(&d, false);
    Ok(d)
}

fn dims(path: &Path) -> (u32, u32) {
    image::image_dimensions(path).unwrap_or((0, 0))
}

fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(240))
        .build()
        .unwrap_or_default()
}

// ---------- Gemini-svar ----------

/// Leter gjennom hele svaret etter bildedata, uansett om det kommer fra
/// Interactions-API-et (`data` + `mime_type`) eller generateContent (`inlineData`).
fn find_image(v: &Value, out: &mut Option<(String, String)>, texts: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            let data = m.get("data").and_then(|d| d.as_str());
            let mime = m
                .get("mime_type")
                .or_else(|| m.get("mimeType"))
                .and_then(|d| d.as_str());
            if let (Some(d), Some(mt)) = (data, mime) {
                if mt.starts_with("image/") && d.len() > 1000 {
                    *out = Some((mt.to_string(), d.to_string()));
                }
            }
            if let Some(t) = m.get("text").and_then(|t| t.as_str()) {
                if !t.trim().is_empty() {
                    texts.push(t.trim().to_string());
                }
            }
            for (k, x) in m {
                // Ikke ta med det vi sendte inn (noen svar gjentar input).
                if k == "input" {
                    continue;
                }
                find_image(x, out, texts);
            }
        }
        Value::Array(a) => {
            for x in a {
                find_image(x, out, texts);
            }
        }
        _ => {}
    }
}

fn friendly(status: u16, body: &str) -> String {
    let low = body.to_lowercase();
    if status == 429 || low.contains("billing") || low.contains("free tier") || low.contains("limit: 0") {
        return "Gemini vil ikke lage bilder med denne nøkkelen. Bildemodellene er ikke med i gratisnivået: \
                slå på fakturering (Billing) for prosjektet til nøkkelen på aistudio.google.com, så virker det. \
                Det koster ca. 50 øre per bilde."
            .into();
    }
    if status == 401 || status == 403 || low.contains("api key not valid") {
        return "Gemini godtok ikke API-nøkkelen. Sjekk den under AI-chat → ⚙ → API-nøkler.".into();
    }
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| body.chars().take(300).collect());
    format!("Gemini svarte {status}: {msg}")
}

async fn post(url: &str, key: &str, body: &Value) -> Result<Value, (u16, String)> {
    let resp = client()
        .post(url)
        .header("x-goog-api-key", key)
        .json(body)
        .send()
        .await
        .map_err(|e| (0u16, format!("Fikk ikke kontakt med Gemini: {e}")))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err((status, text));
    }
    serde_json::from_str(&text).map_err(|e| (status, format!("Rart svar fra Gemini: {e}")))
}

/// Interactions-API-et (det Google anbefaler for bildemodellene nå).
async fn via_interactions(
    key: &str,
    prompt: &str,
    image: Option<&(String, String)>,
    previous: Option<&str>,
    aspect: &str,
) -> Result<Value, (u16, String)> {
    let mut input = Vec::new();
    if let Some((mime, data)) = image {
        input.push(json!({ "type": "image", "mime_type": mime, "data": data }));
    }
    input.push(json!({ "type": "text", "text": prompt }));
    let mut body = json!({
        "model": IMAGE_MODEL,
        "input": input,
        "response_format": {
            "type": "image",
            "mime_type": "image/png",
            "aspect_ratio": aspect,
            "image_size": IMAGE_SIZE,
        },
    });
    if let Some(p) = previous {
        body["previous_interaction_id"] = json!(p);
    }
    post(&format!("{GEMINI_URL}/interactions"), key, &body).await
}

/// Reserve: det gamle generateContent-API-et.
async fn via_generate_content(
    key: &str,
    prompt: &str,
    image: Option<&(String, String)>,
    aspect: &str,
) -> Result<Value, (u16, String)> {
    let mut parts = Vec::new();
    if let Some((mime, data)) = image {
        parts.push(json!({ "inline_data": { "mime_type": mime, "data": data } }));
    }
    parts.push(json!({ "text": prompt }));
    let body = json!({
        "contents": [{ "role": "user", "parts": parts }],
        "generationConfig": {
            "responseModalities": ["IMAGE", "TEXT"],
            "imageConfig": { "aspectRatio": aspect, "imageSize": IMAGE_SIZE },
        },
    });
    post(&format!("{GEMINI_URL}/models/{IMAGE_MODEL}:generateContent"), key, &body).await
}

/// Lager et nytt bilde (uten `base`) eller endrer `base` etter beskrivelsen.
#[tauri::command]
pub async fn studio_generate(
    app: AppHandle,
    prompt: String,
    base: Option<String>,
    interaction: Option<String>,
    aspect: Option<String>,
) -> Result<StudioImage, String> {
    let prompt = prompt.trim().to_string();
    if prompt.is_empty() {
        return Err("Skriv hva du vil ha først.".into());
    }
    let key = keys::get("gemini")
        .ok_or("Mangler Gemini-nøkkel. Legg den inn i AI-chat → ⚙ → API-nøkler.")?;
    let aspect = aspect.unwrap_or_else(|| "16:9".into());
    let dir = ensure_dir(&app)?;

    // Bildet som skal endres, sendes med (base64).
    let image = match &base {
        Some(p) => {
            let path = PathBuf::from(p);
            let bytes = std::fs::read(&path).map_err(|e| format!("Fant ikke bildet: {e}"))?;
            Some((
                mime_of(&path).to_string(),
                base64::engine::general_purpose::STANDARD.encode(bytes),
            ))
        }
        None => None,
    };
    // Et helt nytt bilde: be om en bakgrunn uten tekst og vannmerker.
    let full_prompt = if base.is_none() {
        format!(
            "{prompt}\n\nThis is a desktop wallpaper: wide {aspect} composition, high detail, \
             no text, no watermark, no UI elements, no borders."
        )
    } else {
        prompt.clone()
    };

    progress(&app, if base.is_some() { "Gemini endrer bildet …" } else { "Gemini lager bildet …" });

    // Endring i samme samtale: send bare teksten (Gemini husker bildet). Feiler det,
    // sendes bildet med på nytt.
    let mut res = match (&interaction, &image) {
        (Some(id), Some(_)) => match via_interactions(&key, &full_prompt, None, Some(id), &aspect).await {
            Ok(v) => Ok(v),
            Err(_) => via_interactions(&key, &full_prompt, image.as_ref(), None, &aspect).await,
        },
        _ => via_interactions(&key, &full_prompt, image.as_ref(), None, &aspect).await,
    };
    // Finnes ikke Interactions-API-et (404/400 om feltene), prøv generateContent.
    if let Err((s, _)) = &res {
        if *s == 404 || *s == 400 {
            if let Ok(v) = via_generate_content(&key, &full_prompt, image.as_ref(), &aspect).await {
                res = Ok(v);
            }
        }
    }
    let v = res.map_err(|(s, b)| if s == 0 { b } else { friendly(s, &b) })?;

    let mut found = None;
    let mut texts = Vec::new();
    find_image(&v, &mut found, &mut texts);
    let note = texts.last().cloned();
    let Some((mime, data)) = found else {
        return Err(match note {
            Some(t) => format!("Gemini laget ikke noe bilde. Den svarte: {t}"),
            None => "Gemini laget ikke noe bilde. Prøv å beskrive det litt annerledes.".into(),
        });
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .map_err(|e| format!("Klarte ikke å lese bildet fra Gemini: {e}"))?;
    let ext = match mime.as_str() {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        _ => "png",
    };
    let path = dir.join(format!("gemini-{}.{ext}", stamp()));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let (width, height) = dims(&path);
    progress(&app, "");
    Ok(StudioImage {
        path: path.to_string_lossy().to_string(),
        width,
        height,
        interaction: v["id"].as_str().map(|s| s.to_string()),
        note,
    })
}

/// Gir studioet lov til å vise et bilde du har valgt selv (fra disk eller biblioteket).
#[tauri::command]
pub async fn studio_open(app: AppHandle, path: Option<String>) -> Result<Option<StudioImage>, String> {
    let path = match path {
        Some(p) => PathBuf::from(p),
        None => {
            use tauri_plugin_dialog::DialogExt;
            let Some(p) = app
                .dialog()
                .file()
                .set_title("Velg et bilde")
                .add_filter("Bilder", &["png", "jpg", "jpeg", "webp"])
                .blocking_pick_file()
                .and_then(|p| p.into_path().ok())
            else {
                return Ok(None);
            };
            p
        }
    };
    if !path.is_file() {
        return Err("Fant ikke bildet.".into());
    }
    // Kopier inn i studio-mappa, så originalen aldri røres.
    let dir = ensure_dir(&app)?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase();
    let copy = dir.join(format!("import-{}.{ext}", stamp()));
    std::fs::copy(&path, &copy).map_err(|e| e.to_string())?;
    let (width, height) = dims(&copy);
    Ok(Some(StudioImage {
        path: copy.to_string_lossy().to_string(),
        width,
        height,
        interaction: None,
        note: None,
    }))
}

// ---------- 4K ----------

#[cfg(windows)]
fn no_window(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn no_window(_: &mut std::process::Command) {}

/// Laster ned Real-ESRGAN første gang. Returnerer stien til programmet.
async fn ensure_esrgan(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = tools_dir(app);
    let exe = dir.join("realesrgan-ncnn-vulkan.exe");
    if exe.is_file() && dir.join("models").join("realesrgan-x4plus.bin").is_file() {
        return Ok(exe);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    progress(app, "Laster ned 4K-verktøyet (Real-ESRGAN, 45 MB, bare første gang) …");
    let mut resp = client()
        .get(ESRGAN_URL)
        .timeout(Duration::from_secs(900))
        .send()
        .await
        .map_err(|e| format!("Fikk ikke lastet ned 4K-verktøyet: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Fikk ikke lastet ned 4K-verktøyet ({}).", resp.status()));
    }
    let total = resp.content_length().unwrap_or(45_474_481);
    let zip = dir.join("download.zip");
    let mut buf = Vec::with_capacity(total as usize);
    let mut last = 0;
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        buf.extend_from_slice(&chunk);
        let pct = (buf.len() as u64 * 100 / total.max(1)).min(100);
        if pct >= last + 5 {
            last = pct;
            progress(app, &format!("Laster ned 4K-verktøyet … {pct} %"));
        }
    }
    std::fs::write(&zip, &buf).map_err(|e| e.to_string())?;
    // Windows 10/11 har tar.exe innebygd, og den pakker ut zip.
    let mut cmd = std::process::Command::new("tar");
    cmd.arg("-xf").arg(&zip).arg("-C").arg(&dir);
    no_window(&mut cmd);
    let st = cmd.status().map_err(|e| format!("Klarte ikke å pakke ut 4K-verktøyet: {e}"))?;
    let _ = std::fs::remove_file(&zip);
    if !st.success() || !exe.is_file() {
        return Err("Klarte ikke å pakke ut 4K-verktøyet.".into());
    }
    // Eksempelfilene trengs ikke.
    for f in ["input.jpg", "input2.jpg", "onepiece_demo.mp4"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    Ok(exe)
}

fn save_jpeg(img: &image::DynamicImage, path: &Path) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut w = std::io::BufWriter::new(f);
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut w, 93);
    img.to_rgb8().write_with_encoder(enc).map_err(|e| e.to_string())
}

/// Skalerer bildet til 4K-bredde (3840 px) med Real-ESRGAN på skjermkortet.
#[tauri::command]
pub async fn studio_upscale(app: AppHandle, path: String) -> Result<StudioImage, String> {
    let src = PathBuf::from(&path);
    if !src.is_file() {
        return Err("Fant ikke bildet.".into());
    }
    let dir = ensure_dir(&app)?;
    let out = dir.join(format!("4k-{}.jpg", stamp()));
    let (w, _) = dims(&src);

    let mut note = None;
    if w >= TARGET_W {
        // Allerede 4K eller større: bare skaler ned/lagre.
        progress(&app, "Bildet er allerede stort nok, lagrer i 4K …");
    } else {
        let tmp = dir.join(format!("esrgan-{}.png", stamp()));
        let ok = match ensure_esrgan(&app).await {
            Ok(exe) => {
                progress(&app, "Skalerer til 4K på skjermkortet … (10–60 sekunder)");
                let tdir = tools_dir(&app);
                let mut cmd = std::process::Command::new(&exe);
                cmd.current_dir(&tdir)
                    .arg("-i").arg(&src)
                    .arg("-o").arg(&tmp)
                    .arg("-n").arg("realesrgan-x4plus")
                    .arg("-s").arg("4")
                    .arg("-m").arg(tdir.join("models"))
                    .arg("-f").arg("png");
                no_window(&mut cmd);
                let res = tauri::async_runtime::spawn_blocking(move || cmd.output())
                    .await
                    .map_err(|e| e.to_string())?;
                match res {
                    Ok(o) if o.status.success() && tmp.is_file() => true,
                    Ok(o) => {
                        crate::logfile::write(&format!(
                            "studio: realesrgan feilet: {}",
                            String::from_utf8_lossy(&o.stderr).chars().take(500).collect::<String>()
                        ));
                        false
                    }
                    Err(e) => {
                        crate::logfile::write(&format!("studio: realesrgan startet ikke: {e}"));
                        false
                    }
                }
            }
            Err(e) => {
                crate::logfile::write(&format!("studio: {e}"));
                false
            }
        };
        if ok {
            let tmp2 = tmp.clone();
            let out2 = out.clone();
            progress(&app, "Gjør ferdig 4K-bildet …");
            tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
                let img = image::open(&tmp2).map_err(|e| e.to_string())?;
                let h = (img.height() as f64 * TARGET_W as f64 / img.width() as f64).round() as u32;
                let img = img.resize_exact(TARGET_W, h, image::imageops::FilterType::CatmullRom);
                let _ = std::fs::remove_file(&tmp2);
                save_jpeg(&img, &out2)
            })
            .await
            .map_err(|e| e.to_string())??;
            progress(&app, "");
            let (width, height) = dims(&out);
            return Ok(StudioImage {
                path: out.to_string_lossy().to_string(),
                width,
                height,
                interaction: None,
                note: None,
            });
        }
        let _ = std::fs::remove_file(&tmp);
        note = Some(
            "Skjermkort-oppskaleringen virket ikke, så bildet ble bare forstørret vanlig (litt mykere). \
             Se privat-desktop.log for detaljer."
                .to_string(),
        );
    }
    let out2 = out.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let img = image::open(&src).map_err(|e| e.to_string())?;
        let h = (img.height() as f64 * TARGET_W as f64 / img.width() as f64).round() as u32;
        let img = img.resize_exact(TARGET_W, h, image::imageops::FilterType::Lanczos3);
        save_jpeg(&img, &out2)
    })
    .await
    .map_err(|e| e.to_string())??;
    progress(&app, "");
    let (width, height) = dims(&out);
    Ok(StudioImage {
        path: out.to_string_lossy().to_string(),
        width,
        height,
        interaction: None,
        note,
    })
}

// ---------- Lagre i biblioteket ----------

/// Kategoriene (undermappene) i hovedbiblioteket.
#[tauri::command]
pub fn studio_categories(app: AppHandle) -> Vec<String> {
    let c = cfg(&app);
    let Some(root) = c.folders.first() else { return vec![] };
    let mut v: Vec<String> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|s| s.to_lowercase());
    v
}

fn clean_name(s: &str) -> String {
    let bad = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let n: String = s
        .chars()
        .map(|c| if bad.contains(&c) || c.is_control() { ' ' } else { c })
        .collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let n: String = n.chars().take(60).collect();
    let n = n.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    if n.is_empty() { "Gemini-bakgrunn".into() } else { n }
}

/// Kopierer bildet inn i biblioteket. `scene` = animasjonen (lagres som
/// `<bilde>.live.json` ved siden av). Returnerer stien til bildet i biblioteket.
#[tauri::command]
pub async fn studio_save(
    app: AppHandle,
    path: String,
    category: String,
    name: String,
    scene: Option<Value>,
) -> Result<String, String> {
    let c = cfg(&app);
    let root = c
        .folders
        .first()
        .ok_or("Du har ingen bibliotek-mappe. Legg til en under Innstillinger.")?;
    let cat = clean_name(&category);
    let folder = if category.trim().is_empty() { PathBuf::from(root) } else { PathBuf::from(root).join(cat) };
    std::fs::create_dir_all(&folder).map_err(|e| format!("Kunne ikke lage mappa: {e}"))?;
    let src = PathBuf::from(&path);
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_ascii_lowercase();
    let base = clean_name(&name);
    let mut dest = folder.join(format!("{base}.{ext}"));
    let mut n = 2;
    while dest.exists() {
        dest = folder.join(format!("{base} ({n}).{ext}"));
        n += 1;
    }
    std::fs::copy(&src, &dest).map_err(|e| format!("Kunne ikke lagre: {e}"))?;
    if let Some(s) = scene {
        let side = PathBuf::from(format!("{}.live.json", dest.to_string_lossy()));
        std::fs::write(&side, serde_json::to_vec(&s).map_err(|e| e.to_string())?)
            .map_err(|e| format!("Kunne ikke lagre animasjonen: {e}"))?;
    }
    rescan(&app);
    let _ = app.emit(EVT_LIBRARY, ());
    Ok(dest.to_string_lossy().to_string())
}

/// Leser animasjonen til et levende bilde.
#[tauri::command]
pub fn studio_scene(path: String) -> Result<Value, String> {
    let side = format!("{path}.live.json");
    let text = std::fs::read_to_string(&side).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}
