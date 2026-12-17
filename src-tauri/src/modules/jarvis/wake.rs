//! Hører etter «Jarvis» lokalt med Windows sin innebygde talegjenkjenning
//! (Windows.Media.SpeechRecognition). Bruker et lite grammatikk-oppsett: «Jarvis»
//! først, og hva som helst etter (GARBAGE), så både «Jarvis» alene og
//! «Jarvis, åpne Steam» i ett pust blir hørt. Alt annet du sier (f.eks. i Discord)
//! blir forkastet på maskinen og sendes ingen steder.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use windows::core::{Interface, HSTRING};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Globalization::Language;
use windows::Media::SpeechRecognition::*;
use windows::Storage::StorageFile;
use windows::Win32::System::Com::*;

pub fn run(app: AppHandle, g: u32) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut fails = 0;
    while super::alive(&app, g) {
        match session(&app, g) {
            Ok(()) => fails = 0,
            Err(e) => {
                fails += 1;
                if fails == 1 || fails % 20 == 0 {
                    super::report_problem(&app, &e);
                }
                std::thread::sleep(Duration::from_secs(15));
            }
        }
    }
}

fn hint(e: &windows::core::Error) -> String {
    let code = e.code().0 as u32;
    match code {
        0x8004_5509 => "Windows' speech privacy setting is blocking speech recognition. Go to Settings → Privacy & security → Speech, and turn on “Online speech recognition”.".into(),
        0x8007_0005 => "The app isn't allowed to use the microphone. Go to Settings → Privacy & security → Microphone, and turn on “Let desktop apps access your microphone”.".into(),
        _ => format!("{} (0x{code:08X})", e.message()),
    }
}

/// Engelsk talegjenkjenning passer best til «Jarvis». Ellers den første som finnes.
fn pick_language() -> Result<Language, String> {
    let langs = SpeechRecognizer::SupportedGrammarLanguages().map_err(|e| hint(&e))?;
    let n = langs.Size().unwrap_or(0);
    let mut first = None;
    let mut en = None;
    for i in 0..n {
        let Ok(l) = langs.GetAt(i) else { continue };
        let tag = l.LanguageTag().map(|t| t.to_string()).unwrap_or_default();
        if tag.eq_ignore_ascii_case("en-US") {
            return Ok(l);
        }
        if en.is_none() && tag.to_lowercase().starts_with("en") {
            en = Some(l.clone());
        }
        if first.is_none() {
            first = Some(l);
        }
    }
    en.or(first).ok_or_else(|| {
        "Windows is missing speech recognition. Go to Settings → Time & language → Language & region, add “English (United States)” and tick “Speech recognition”. Then restart the app.".into()
    })
}

fn grammar_file(app: &AppHandle, tag: &str) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let _ = std::fs::create_dir_all(&dir);
    let p = dir.join("jarvis.grxml");
    let xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<grammar version="1.0" xml:lang="{tag}" root="wake" tag-format="semantics/1.0" xmlns="http://www.w3.org/2001/06/grammar">
  <rule id="wake" scope="public">
    <item repeat="0-1"><one-of><item>hey</item><item>okay</item></one-of></item>
    <item><one-of><item>Artex</item><item>Jarvis</item></one-of></item>
    <item repeat="0-1"><ruleref special="GARBAGE"/></item>
  </rule>
</grammar>"#
    );
    std::fs::write(&p, xml).map_err(|e| e.to_string())?;
    Ok(p)
}

fn session(app: &AppHandle, g: u32) -> Result<(), String> {
    let lang = pick_language()?;
    let tag = lang.LanguageTag().map(|t| t.to_string()).unwrap_or_else(|_| "en-US".into());
    let rec = SpeechRecognizer::Create(&lang).map_err(|e| hint(&e))?;

    // 1) Grammatikk med «Jarvis» + hva som helst etter. 2) Ellers bare ordet «Jarvis».
    let mut ok = false;
    if let Ok(path) = grammar_file(app, &tag) {
        let r = (|| -> windows::core::Result<bool> {
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.to_string_lossy().as_ref()))?.get()?;
            let c = SpeechRecognitionGrammarFileConstraint::Create(&file)?;
            rec.Constraints()?.Append(&c.cast::<ISpeechRecognitionConstraint>()?)?;
            let res = rec.CompileConstraintsAsync()?.get()?;
            Ok(res.Status()? == SpeechRecognitionResultStatus::Success)
        })();
        ok = matches!(r, Ok(true));
        if !ok {
            crate::logfile::write(&format!("Jarvis: grammatikk virket ikke ({r:?}), bruker bare ordet"));
        }
    }
    if !ok {
        let v = rec.Constraints().map_err(|e| hint(&e))?;
        let _ = v.Clear();
        let words: Vec<HSTRING> = vec!["Artex".into(), "hey Artex".into(), "Jarvis".into(), "hey Jarvis".into()];
        let list = windows_collections::IIterable::<HSTRING>::from(words);
        let c = SpeechRecognitionListConstraint::Create(&list).map_err(|e| hint(&e))?;
        v.Append(&c.cast::<ISpeechRecognitionConstraint>().map_err(|e| hint(&e))?).map_err(|e| hint(&e))?;
        let res = rec.CompileConstraintsAsync().and_then(|o| o.get()).map_err(|e| hint(&e))?;
        if res.Status().ok() != Some(SpeechRecognitionResultStatus::Success) {
            return Err("Speech recognition couldn't be set up.".into());
        }
    }

    // Kort pause etter setningen før svaret kommer (raskere reaksjon).
    if let Ok(t) = rec.Timeouts() {
        let _ = t.SetEndSilenceTimeout(TimeSpan { Duration: 4_500_000 });
    }
    let sess = rec.ContinuousRecognitionSession().map_err(|e| hint(&e))?;
    // Aldri stopp av seg selv ved stillhet (standard er bare noen sekunder).
    let _ = sess.SetAutoStopSilenceTimeout(TimeSpan { Duration: 864_000_000_000 });

    let a = app.clone();
    sess.ResultGenerated(&TypedEventHandler::new(
        move |_s, args: windows::core::Ref<SpeechContinuousRecognitionResultGeneratedEventArgs>| {
            let r = args.ok()?.Result()?;
            if r.Status()? != SpeechRecognitionResultStatus::Success {
                return Ok(());
            }
            let conf = r.Confidence()?;
            let text = r.Text().map(|t| t.to_string()).unwrap_or_default();
            if conf != SpeechRecognitionConfidence::High && conf != SpeechRecognitionConfidence::Medium {
                log::debug!("Jarvis: for usikker ({text})");
                return Ok(());
            }
            let low_text = text.to_lowercase();
            if !low_text.contains("artex") && !low_text.contains("jarvis") {
                return Ok(());
            }
            let secs = r.PhraseDuration().map(|d| d.Duration as f32 / 1e7).unwrap_or(1.0);
            log::info!("Jarvis: vekkeord hørt ({secs:.1}s)");
            super::on_wake(&a, g, secs);
            Ok(())
        },
    ))
    .map_err(|e| hint(&e))?;

    let ended = Arc::new(AtomicBool::new(false));
    let e2 = ended.clone();
    sess.Completed(&TypedEventHandler::new(move |_s, _a| {
        e2.store(true, Ordering::SeqCst);
        Ok(())
    }))
    .map_err(|e| hint(&e))?;

    sess.StartAsync().and_then(|o| o.get()).map_err(|e| hint(&e))?;
    crate::logfile::write(&format!("Jarvis: lytter etter vekkeordet ({tag})"));
    *app.state::<super::JarvisState>().problem.lock().unwrap() = String::new();

    let mut restarts = 0;
    while super::alive(app, g) {
        std::thread::sleep(Duration::from_millis(300));
        if ended.swap(false, Ordering::SeqCst) {
            // Økta stoppet (f.eks. mikrofonen ble borte): start igjen.
            std::thread::sleep(Duration::from_secs(1));
            restarts += 1;
            if let Err(e) = sess.StartAsync().and_then(|o| o.get()) {
                let _ = rec.Close();
                return Err(hint(&e));
            }
            if restarts > 50 {
                break;
            }
        }
    }
    let _ = sess.CancelAsync().and_then(|o| o.get());
    let _ = rec.Close();
    Ok(())
}
