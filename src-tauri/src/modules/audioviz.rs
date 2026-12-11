//! Lyden fra PC-en (det høyttalerne/headsettet spiller) → stolper og bølgelinje
//! i Jarvis-bakgrunnen. Bruker Windows sin "loopback" (WASAPI): vi hører bare på
//! utgangen, tar aldri opp mikrofonen og lagrer ingenting.
//! Sendes ~30 ganger i sekundet til bakgrunnsvinduene som hendelsen "audio-viz".

use serde::Serialize;
use tauri::AppHandle;

pub const BANDS: usize = 18;
pub const WAVE: usize = 128;
const N: usize = 1024;

#[derive(Serialize, Clone)]
pub struct Frame {
    bars: Vec<f32>,
    wave: Vec<f32>,
    level: f32,
}

pub fn start(app: &AppHandle) {
    #[cfg(windows)]
    {
        let h = app.clone();
        std::thread::spawn(move || imp::run(h));
    }
    #[cfg(not(windows))]
    let _ = app;
}

/// Enkel FFT (radix-2), på stedet.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (i + k, i + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
        }
        len <<= 1;
    }
}

/// Lager stolper (logaritmisk fordelt 40 Hz–14 kHz) og bølgeform av de siste N prøvene.
pub struct Analyzer {
    gain: f32,
    smooth: Vec<f32>,
}

impl Analyzer {
    pub fn new() -> Self {
        Self { gain: 1e-3, smooth: vec![0.0; BANDS] }
    }

    pub fn frame(&mut self, s: &[f32], rate: f32) -> Frame {
        let mut re: Vec<f32> = s
            .iter()
            .enumerate()
            .map(|(i, x)| x * (0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (N - 1) as f32).cos()))
            .collect();
        let mut im = vec![0.0f32; N];
        fft(&mut re, &mut im);
        let mag: Vec<f32> = (0..N / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()).collect();
        let (lo, hi) = (40.0f32, 14000.0f32);
        let mut raw = vec![0.0f32; BANDS];
        for b in 0..BANDS {
            let f0 = lo * (hi / lo).powf(b as f32 / BANDS as f32);
            let f1 = lo * (hi / lo).powf((b + 1) as f32 / BANDS as f32);
            let i0 = ((f0 / rate * N as f32) as usize).max(1);
            let i1 = ((f1 / rate * N as f32) as usize).max(i0 + 1).min(N / 2);
            let m = mag[i0..i1].iter().cloned().fold(0.0, f32::max);
            // Litt løft i diskanten, ellers ser høyre side død ut.
            raw[b] = m * (1.0 + b as f32 / BANDS as f32 * 2.0);
        }
        // Automatisk forsterkning: følger det høyeste nivået, slipper sakte.
        let peak = raw.iter().cloned().fold(0.0, f32::max);
        self.gain = if peak > self.gain { peak } else { self.gain * 0.99 + peak * 0.01 };
        let g = self.gain.max(1e-3);
        for b in 0..BANDS {
            // Litt "gulv" trekkes fra, så stolpene spretter mer opp og ned i takt.
            let v = (((raw[b] / g).clamp(0.0, 1.0) - 0.12) / 0.88).max(0.0).powf(1.15);
            // Rask opp, ganske rask ned.
            let old = self.smooth[b];
            self.smooth[b] = if v > old { old + (v - old) * 0.85 } else { old * 0.6 + v * 0.4 };
        }
        let amp = s.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-4);
        let norm = 1.0 / amp.max(0.05);
        let step = N / WAVE;
        let wave = (0..WAVE).map(|i| (s[i * step] * norm).clamp(-1.0, 1.0)).collect();
        let level = (s.iter().map(|x| x * x).sum::<f32>() / N as f32).sqrt();
        Frame { bars: self.smooth.clone(), wave, level: (level * 4.0).min(1.0) }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::VecDeque;
    use std::time::{Duration, Instant};
    use tauri::Emitter;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;

    fn emit(app: &AppHandle, f: &Frame) {
        // Tauri sender bare til vinduer som lytter (bakgrunnsvinduene).
        // Ingen vits i å sende 30 ganger i sekundet når bakgrunnen står stille.
        if crate::modules::wallpaper::all_paused(app) && f.level > 0.0 {
            return;
        }
        let _ = app.emit("audio-viz", f);
    }

    pub fn run(app: AppHandle) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        loop {
            if let Err(e) = capture(&app) {
                crate::logfile::write(&format!("Lyd til bakgrunn: {e}"));
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    }

    fn default_id(en: &IMMDeviceEnumerator) -> String {
        unsafe {
            en.GetDefaultAudioEndpoint(eRender, eConsole)
                .and_then(|d| d.GetId())
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const _));
                    s
                })
                .unwrap_or_default()
        }
    }

    fn capture(app: &AppHandle) -> windows::core::Result<()> {
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let id = default_id(&en);
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            let fmt = client.GetMixFormat()?;
            let ch = (*fmt).nChannels.max(1) as usize;
            let bits = (*fmt).wBitsPerSample;
            let rate = (*fmt).nSamplesPerSec as f32;
            let res = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, fmt, None);
            CoTaskMemFree(Some(fmt as *const _));
            res?;
            let cap: IAudioCaptureClient = client.GetService()?;
            client.Start()?;

            let mut ring: VecDeque<f32> = VecDeque::from(vec![0.0; N]);
            let mut an = Analyzer::new();
            let mut last_sound = Instant::now() - Duration::from_secs(10);
            let mut last_check = Instant::now();
            let mut sent_silence = false;
            loop {
                std::thread::sleep(Duration::from_millis(33));
                let mut got = false;
                loop {
                    let n = cap.GetNextPacketSize()?;
                    if n == 0 {
                        break;
                    }
                    let mut data = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                    for f in 0..frames as usize {
                        let mut v = 0.0f32;
                        if !silent {
                            for c in 0..ch {
                                let i = f * ch + c;
                                v += match bits {
                                    32 => *(data as *const f32).add(i),
                                    16 => *(data as *const i16).add(i) as f32 / 32768.0,
                                    _ => 0.0,
                                };
                            }
                            v /= ch as f32;
                        }
                        ring.push_back(v);
                    }
                    cap.ReleaseBuffer(frames)?;
                    got = true;
                }
                while ring.len() > N {
                    ring.pop_front();
                }
                let s: Vec<f32> = ring.iter().cloned().collect();
                let loud = s.iter().any(|x| x.abs() > 0.002);
                if got && loud {
                    last_sound = Instant::now();
                    sent_silence = false;
                    // Bakgrunnen står stille (f.eks. spill): ikke regn ut FFT for ingenting.
                    if !crate::modules::wallpaper::all_paused(app) {
                        emit(app, &an.frame(&s, rate));
                    }
                } else if last_sound.elapsed() > Duration::from_millis(400) {
                    // Stille: send én tom ramme så bakgrunnen går tilbake til rolig.
                    if !sent_silence {
                        emit(app, &Frame { bars: vec![0.0; BANDS], wave: vec![0.0; WAVE], level: 0.0 });
                        sent_silence = true;
                        ring.iter_mut().for_each(|x| *x = 0.0);
                    }
                }
                // Byttet du til headset/høyttaler? Start på nytt med den nye.
                if last_check.elapsed() > Duration::from_secs(3) {
                    last_check = Instant::now();
                    if default_id(&en) != id {
                        let _ = client.Stop();
                        return Ok(());
                    }
                }
            }
        }
    }
}
