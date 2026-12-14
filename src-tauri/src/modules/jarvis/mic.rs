//! Mikrofonen for «Jarvis»: et kort minne (ca. 12 s, bare i RAM) med lyd i 16 kHz,
//! så kommandoen du sier rett etter «Jarvis» ikke går tapt. Ingenting lagres på disk
//! og ingenting sendes før vekkeordet er hørt.
//! WASAPI i delt modus: Discord og andre kan bruke den samme mikrofonen samtidig.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

pub const RATE: u32 = 16_000;
const CAP: usize = RATE as usize * 12;
const FRAME: u32 = RATE / 50; // 20 ms

struct Buf {
    ring: VecDeque<f32>,
    total: u64,
    floor: f32,
    fsum: f32,
    fn_: u32,
}

impl Buf {
    fn push(&mut self, v: f32) {
        self.ring.push_back(v);
        if self.ring.len() > CAP {
            self.ring.pop_front();
        }
        self.total += 1;
        self.fsum += v * v;
        self.fn_ += 1;
        if self.fn_ == FRAME {
            let rms = (self.fsum / FRAME as f32).sqrt();
            // Bakgrunnsstøy: faller raskt, stiger sakte (tale skal ikke telle som støy).
            self.floor = if rms < self.floor { self.floor * 0.7 + rms * 0.3 } else { self.floor * 0.999 + rms * 0.001 };
            self.fsum = 0.0;
            self.fn_ = 0;
        }
    }

    fn rms_last(&self, n: usize) -> f32 {
        let n = n.min(self.ring.len()).max(1);
        let s: f32 = self.ring.iter().rev().take(n).map(|x| x * x).sum();
        (s / n as f32).sqrt()
    }

    fn threshold(&self) -> f32 {
        (self.floor * 3.0).max(0.006)
    }

    fn since(&self, start: u64) -> Vec<f32> {
        let first = self.total - self.ring.len() as u64;
        let skip = start.saturating_sub(first) as usize;
        self.ring.iter().skip(skip).cloned().collect()
    }
}

pub struct Mic {
    buf: Mutex<Buf>,
}

impl Mic {
    pub fn new() -> Self {
        Self { buf: Mutex::new(Buf { ring: VecDeque::with_capacity(CAP), total: 0, floor: 0.01, fsum: 0.0, fn_: 0 }) }
    }

    /// Tar opp i bakgrunnen til `alive()` blir false.
    pub fn run(&self, alive: impl Fn() -> bool) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        while alive() {
            if let Err(e) = self.capture(&alive) {
                crate::logfile::write(&format!("Jarvis-mikrofon: {e}"));
                std::thread::sleep(Duration::from_secs(3));
            }
        }
    }

    fn capture(&self, alive: &impl Fn() -> bool) -> windows::core::Result<()> {
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDefaultAudioEndpoint(eCapture, eConsole)?;
            let id = default_id(&en);
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            let fmt = client.GetMixFormat()?;
            let ch = (*fmt).nChannels.max(1) as usize;
            let bits = (*fmt).wBitsPerSample;
            let rate = (*fmt).nSamplesPerSec as f64;
            let res = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, fmt, None);
            CoTaskMemFree(Some(fmt as *const _));
            res?;
            let cap: IAudioCaptureClient = client.GetService()?;
            client.Start()?;

            // Omregning til 16 kHz: snitt av prøvene i hver bit.
            let step = rate / RATE as f64;
            let (mut acc, mut accn, mut pos) = (0.0f32, 0u32, 0.0f64);
            let mut last_check = Instant::now();
            while alive() {
                std::thread::sleep(Duration::from_millis(30));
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
                    let mut b = self.buf.lock().unwrap();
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
                        acc += v;
                        accn += 1;
                        pos += 1.0;
                        if pos >= step {
                            b.push(acc / accn as f32);
                            acc = 0.0;
                            accn = 0;
                            pos -= step;
                        }
                    }
                    drop(b);
                    cap.ReleaseBuffer(frames)?;
                }
                // Byttet du mikrofon/headset? Start på nytt med den nye.
                if last_check.elapsed() > Duration::from_secs(3) {
                    last_check = Instant::now();
                    if default_id(&en) != id {
                        break;
                    }
                }
            }
            let _ = client.Stop();
            Ok(())
        }
    }

    /// Trykk-og-snakk: hvor langt opptaket er kommet nå (pluss litt før, så første ord er med).
    pub fn mark(&self) -> u64 {
        self.buf.lock().unwrap().total.saturating_sub(RATE as u64 / 4)
    }

    /// Trykk-og-snakk: alt som er tatt opp siden `mark()` (maks ca. 12 s).
    pub fn take_since(&self, start: u64) -> Option<Vec<f32>> {
        let s = self.buf.lock().unwrap().since(start);
        (s.len() >= RATE as usize / 2).then_some(s)
    }

    /// Etter «Jarvis»: ta med setningen som nettopp ble sagt, og fortsett til du er stille.
    /// None = du sa bare «Jarvis» og så ingenting.
    pub fn record_command(&self, phrase_secs: f32) -> Option<Vec<f32>> {
        let start = {
            let b = self.buf.lock().unwrap();
            b.total.saturating_sub(((phrase_secs.clamp(0.3, 8.0) + 1.2) * RATE as f32) as u64)
        };
        // Var setningen lang, var kommandoen trolig med («Jarvis, åpne Steam»).
        let long = phrase_secs > 1.3;
        let t0 = Instant::now();
        let mut heard = false;
        let mut last_voice = t0;
        loop {
            std::thread::sleep(Duration::from_millis(50));
            let (lvl, th) = {
                let b = self.buf.lock().unwrap();
                (b.rms_last(RATE as usize / 8), b.threshold())
            };
            if lvl > th {
                heard = true;
                last_voice = Instant::now();
            }
            let el = t0.elapsed();
            if !heard {
                if long && el > Duration::from_millis(800) {
                    break;
                }
                if !long && el > Duration::from_secs(5) {
                    return None;
                }
            } else if last_voice.elapsed() > Duration::from_millis(900) {
                break;
            }
            if el > Duration::from_secs(10) {
                break;
            }
        }
        let s = self.buf.lock().unwrap().since(start);
        if s.len() < RATE as usize / 2 {
            return None;
        }
        Some(s)
    }
}

fn default_id(en: &IMMDeviceEnumerator) -> String {
    unsafe {
        en.GetDefaultAudioEndpoint(eCapture, eConsole)
            .and_then(|d| d.GetId())
            .map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            })
            .unwrap_or_default()
    }
}

/// 16-bit mono WAV, litt forsterket hvis det var lavt.
pub fn wav(s: &[f32]) -> Vec<u8> {
    let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-4);
    let gain = (0.9 / peak).clamp(1.0, 8.0);
    let n = s.len() as u32;
    let mut v = Vec::with_capacity(44 + n as usize * 2);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + n * 2).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(n * 2).to_le_bytes());
    for x in s {
        let i = ((x * gain).clamp(-1.0, 1.0) * 32767.0) as i16;
        v.extend_from_slice(&i.to_le_bytes());
    }
    v
}
