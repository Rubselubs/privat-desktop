//! Skanner bibliotek-mappene etter bakgrunner.
//!
//! Mappestruktur (eksempel):
//!   D:\WallpaperLibrary\
//!     Natur\foss.mp4        → kategori "Natur"
//!     Anime\regn.webm       → kategori "Anime"
//!     Spill\BDO\by.gif      → kategori "Spill" (dypere mapper hører til øverste undermappe)
//!     bilde.jpg             → kategori "Uten kategori"
//!
//! Ekstra mapper du legger til fungerer på samme måte. Filer som ligger rett i en
//! ekstra mappe får mappenavnet som kategori.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const VIDEO_EXT: &[&str] = &["mp4", "m4v", "webm"];
pub const IMAGE_EXT: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "avif"];
pub const GIF_EXT: &[&str] = &["gif"];

/// Hvor dypt vi leter i undermapper (så en feilvalgt mappe som C:\ ikke tar evigheter).
const MAX_DEPTH: usize = 6;
const MAX_FILES: usize = 5000;

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    /// Full sti til fila. Brukes som ID.
    pub path: String,
    /// Filnavn uten filtype.
    pub name: String,
    pub category: String,
    /// "video", "gif", "image", "live" (bilde + animasjon fra studioet) eller "builtin".
    pub kind: String,
    pub size: u64,
    /// Sist endret (sekunder siden 1970).
    pub mtime: u64,
    /// Nøkkel for miniatyrbildet (endres hvis fila endres).
    pub thumb_key: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FolderStatus {
    pub path: String,
    pub exists: bool,
    pub count: usize,
}

/// Innebygde bakgrunner (tegnes av appen selv, se `src/wallpaper/builtin/`).
/// Sti-format: "builtin:<id>". (id, navn)
pub const BUILTINS: &[(&str, &str)] = &[("jarvis-red", "Jarvis rød (innebygd)")];
pub const BUILTIN_CATEGORY: &str = "Innebygd";

pub fn builtin_items() -> Vec<Item> {
    BUILTINS
        .iter()
        .map(|(id, name)| Item {
            path: format!("builtin:{id}"),
            name: (*name).into(),
            category: BUILTIN_CATEGORY.into(),
            kind: "builtin".into(),
            size: 0,
            mtime: 0,
            // Bytt "v1" hvis utseendet endres mye, så lages et nytt miniatyrbilde.
            thumb_key: format!("{:016x}", fnv(&format!("builtin:{id}|v1"))),
        })
        .collect()
}

pub fn kind_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if VIDEO_EXT.contains(&ext.as_str()) {
        Some("video")
    } else if GIF_EXT.contains(&ext.as_str()) {
        Some("gif")
    } else if IMAGE_EXT.contains(&ext.as_str()) {
        Some("image")
    } else {
        None
    }
}

/// Enkel og stabil hash (FNV-1a), brukes til navn på miniatyrbilder.
pub fn fnv(text: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn scan(folders: &[String]) -> (Vec<Item>, Vec<FolderStatus>) {
    let mut items = Vec::new();
    let mut status = Vec::new();
    for (i, folder) in folders.iter().enumerate() {
        let root = PathBuf::from(folder);
        let exists = root.is_dir();
        let before = items.len();
        if exists {
            // Første mappe i lista er "hovedbiblioteket"; filer rett i den er "Uten kategori".
            let root_cat = if i == 0 {
                "Uten kategori".to_string()
            } else {
                root.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| folder.clone())
            };
            walk(&root, &root, &root_cat, 0, &mut items);
        }
        status.push(FolderStatus {
            path: folder.clone(),
            exists,
            count: items.len() - before,
        });
    }
    items.sort_by(|a, b| {
        a.category
            .to_lowercase()
            .cmp(&b.category.to_lowercase())
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    items.dedup_by(|a, b| a.path == b.path);
    // Innebygde bakgrunner først, så finnes det alltid minst én.
    let mut all = builtin_items();
    all.extend(items);
    (all, status)
}

fn walk(root: &Path, dir: &Path, root_cat: &str, depth: usize, out: &mut Vec<Item>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let Ok(meta) = e.metadata() else { continue };
        let fname = e.file_name().to_string_lossy().to_string();
        // Hopp over skjulte mapper/filer (f.eks. ".thumbs").
        if fname.starts_with('.') {
            continue;
        }
        if meta.is_dir() {
            walk(root, &path, root_cat, depth + 1, out);
            continue;
        }
        let Some(mut kind) = kind_of(&path) else { continue };
        // Bilde med animasjon fra bakgrunnsstudioet ved siden av: «levende bilde».
        let mut live_mtime = 0;
        if kind == "image" {
            let side = PathBuf::from(format!("{}.live.json", path.to_string_lossy()));
            if let Ok(m) = std::fs::metadata(&side) {
                kind = "live";
                live_mtime = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
            }
        }
        let category = path
            .strip_prefix(root)
            .ok()
            .and_then(|rel| {
                let mut comps = rel.components();
                let first = comps.next()?;
                // Har den minst én komponent til, er "first" en mappe.
                comps.next().map(|_| first.as_os_str().to_string_lossy().to_string())
            })
            .unwrap_or_else(|| root_cat.to_string());
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let p = path.to_string_lossy().to_string();
        let thumb_key = format!("{:016x}", fnv(&format!("{p}|{mtime}|{}|{live_mtime}", meta.len())));
        out.push(Item {
            name: path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            path: p,
            category,
            kind: kind.to_string(),
            size: meta.len(),
            mtime,
            thumb_key,
        });
        if out.len() >= MAX_FILES {
            return;
        }
    }
}

/// Et "fingeravtrykk" av biblioteket, så vi ser om noe er lagt til/fjernet.
pub fn signature(items: &[Item]) -> u64 {
    let mut s = String::new();
    for i in items {
        s.push_str(&i.thumb_key);
    }
    fnv(&s)
}
