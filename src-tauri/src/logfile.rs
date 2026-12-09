//! Loggfil for feilsøking: `%APPDATA%\com.privatdesktop.app\privat-desktop.log`
//!
//! Skriver:
//!   * hva appen gjør når den starter (så vi ser hvor den eventuelt stopper),
//!   * advarsler/feil fra resten av appen (`log::warn!`, `log::error!`),
//!   * krasj (Rust-panikk og Windows-krasj),
//!   * om hovedtråden henger (da virker ikke hurtigtaster og vinduer).
//!
//! Fila blir aldri større enn ca. 1 MB (den startes på nytt da).

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn dir() -> PathBuf {
    std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("com.privatdesktop.app")
}

fn now() -> String {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // Dato og klokkeslett i UTC (enkelt, uten ekstra biblioteker).
    let days = s / 86400;
    let (h, m, sec) = ((s / 3600) % 24, (s / 60) % 60, s % 60);
    // Kort algoritme for dato fra antall dager (Howard Hinnant).
    let z = days as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if mo <= 2 { 1 } else { 0 };
    format!("{y}-{mo:02}-{d:02} {h:02}:{m:02}:{sec:02} UTC")
}

pub fn write(line: &str) {
    let Some(p) = PATH.lock().ok().and_then(|g| g.clone()) else { return };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "[{}] {line}", now());
    }
}

struct FileLogger;

impl log::Log for FileLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record) {
        // Bare våre egne meldinger (ikke støy fra biblioteker).
        if self.enabled(r.metadata()) && r.target().starts_with("privat_desktop") {
            write(&format!("{} {}", r.level(), r.args()));
        }
    }
    fn flush(&self) {}
}

pub fn init() {
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    let p = d.join("privat-desktop.log");
    if std::fs::metadata(&p).map(|m| m.len() > 1_000_000).unwrap_or(false) {
        let _ = std::fs::remove_file(&p);
    }
    *PATH.lock().unwrap() = Some(p);
    let _ = log::set_logger(&FileLogger);
    log::set_max_level(log::LevelFilter::Info);

    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        write(&format!("KRASJ (panic): {info}\n{bt}"));
    }));

    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
        unsafe extern "system" fn on_crash(p: *const EXCEPTION_POINTERS) -> i32 {
            let (code, addr) = if !p.is_null() && !(*p).ExceptionRecord.is_null() {
                let r = &*(*p).ExceptionRecord;
                (r.ExceptionCode.0 as u32, r.ExceptionAddress as usize)
            } else {
                (0, 0)
            };
            let base = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .map(|h| h.0 as usize)
                .unwrap_or(0);
            write(&format!(
                "KRASJ (Windows): kode 0x{code:08X} på adresse 0x{addr:X} (exe starter på 0x{base:X})"
            ));
            0 // EXCEPTION_CONTINUE_SEARCH: la Windows avslutte som vanlig
        }
        SetUnhandledExceptionFilter(Some(on_crash));
    }

    write(&format!("===== Privat Desktop {} starter =====", env!("CARGO_PKG_VERSION")));
}

static PONG: AtomicU64 = AtomicU64::new(0);

fn secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Sjekker hvert 3. sekund at hovedtråden svarer. Henger den, skrives det i loggen.
pub fn watchdog(app: &tauri::AppHandle) {
    PONG.store(secs(), Ordering::Relaxed);
    let h = app.clone();
    std::thread::spawn(move || {
        let mut reported = false;
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let _ = h.run_on_main_thread(|| PONG.store(secs(), Ordering::Relaxed));
            let lag = secs().saturating_sub(PONG.load(Ordering::Relaxed));
            if lag >= 10 && !reported {
                write(&format!("HENGER: hovedtråden har ikke svart på {lag} sekunder"));
                reported = true;
            } else if lag < 10 && reported {
                write("Hovedtråden svarer igjen");
                reported = false;
            }
        }
    });
}
