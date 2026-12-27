//! Systemmåler: CPU, RAM og skjermkort (NVIDIA).
//!
//! Leser bare tall Windows og skjermkort-driveren selv viser (som Oppgavebehandling),
//! aldri noe fra spill.
//!  * CPU:  GetSystemTimes (hvor mye tid prosessoren var i bruk siden sist)
//!  * RAM:  GlobalMemoryStatusEx
//!  * GPU:  NVIDIA sin nvml.dll som følger med driveren (bruk, temperatur, VRAM, watt)
//!  * CPU-temp: fra HWiNFO hvis det kjører (delt minne, ellers HWiNFO Gadget i registeret).
//!    Windows har ingen trygg måte å lese CPU-temp uten driver; HWiNFO sin driver er
//!    godkjent av anti-cheat, så vi leser bare tallene den allerede viser. Ellers "n/a".

use serde::Serialize;

#[derive(Serialize, Default, Clone)]
pub struct Stats {
    /// Prosent 0–100.
    cpu: Option<f32>,
    cpu_cores: u32,
    ram_used: u64,
    ram_total: u64,
    cpu_temp: Option<f32>,
    gpu_name: Option<String>,
    gpu: Option<u32>,
    gpu_temp: Option<u32>,
    vram_used: Option<u64>,
    vram_total: Option<u64>,
    gpu_watt: Option<f32>,
}

#[tauri::command]
pub async fn sysmon_read() -> Stats {
    tauri::async_runtime::spawn_blocking(imp::read).await.unwrap_or_default()
}

#[cfg(not(windows))]
mod imp {
    pub fn read() -> super::Stats {
        super::Stats::default()
    }
}

#[cfg(windows)]
mod imp {
    use super::Stats;
    use std::ffi::c_void;
    use std::sync::{Mutex, OnceLock};
    use windows::core::{s, w};
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::System::SystemInformation::{GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO};
    use windows::Win32::System::Threading::GetSystemTimes;

    // ---- HWiNFO (CPU-temp) ----
    // Delt minne "Global\HWiNFO_SENS_SM2" (gratisversjonen slår det av etter 12 t),
    // deretter HWiNFO Gadget-verdier i HKCU\Software\HWiNFO64\VSB (ingen tidsgrense).
    mod hwinfo {
        use std::sync::atomic::{AtomicU64, Ordering};
        use windows::core::w;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Memory::{MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ};

        fn rank(label: &str) -> Option<u8> {
            let l = label.to_ascii_lowercase();
            if l.contains("tctl/tdie") || l == "cpu package" {
                Some(0)
            } else if l.contains("cpu die") || l.contains("core max") {
                Some(1)
            } else if l.starts_with("cpu") && !l.contains("vr") && !l.contains("soc") && !l.contains("gpu") {
                Some(2)
            } else {
                None
            }
        }

        fn cstr(b: &[u8]) -> String {
            let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            String::from_utf8_lossy(&b[..end]).into_owned()
        }

        fn shared() -> Option<f32> {
            unsafe {
                let h = OpenFileMappingW(FILE_MAP_READ.0, false, w!("Global\\HWiNFO_SENS_SM2")).ok()?;
                let v = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
                let out = (|| {
                    let base = v.Value as *const u8;
                    if base.is_null() {
                        return None;
                    }
                    let u32at = |o: usize| (base.add(o) as *const u32).read_unaligned();
                    if u32at(0) != 0x5369_5748 {
                        return None; // 'SiWH'; 'DEAD' = slått av
                    }
                    // sig, ver, rev, poll_time(i64), sens off/size/num, read off/size/num
                    let (off, size, num) = (u32at(32) as usize, u32at(36) as usize, u32at(40) as usize);
                    if size < 316 || num > 4096 {
                        return None;
                    }
                    let mut best: Option<(u8, f32)> = None;
                    for i in 0..num {
                        let e = base.add(off + i * size);
                        if (e as *const u32).read_unaligned() != 1 {
                            continue; // 1 = temperatur
                        }
                        let label = cstr(std::slice::from_raw_parts(e.add(12), 128));
                        let unit = cstr(std::slice::from_raw_parts(e.add(268), 16));
                        let val = (e.add(284) as *const f64).read_unaligned() as f32;
                        if let Some(r) = rank(&label) {
                            let c = if unit.contains('F') { (val - 32.0) / 1.8 } else { val };
                            if (1.0..130.0).contains(&c) && best.map_or(true, |(b, _)| r < b) {
                                best = Some((r, c));
                            }
                        }
                    }
                    best.map(|b| b.1)
                })();
                if !v.Value.is_null() {
                    let _ = UnmapViewOfFile(v);
                }
                let _ = CloseHandle(h);
                out
            }
        }

        fn gadget() -> Option<f32> {
            let key = winreg_open()?;
            let mut best: Option<(u8, f32)> = None;
            for i in 0..64 {
                let Some(label) = reg_str(&key, &format!("Label{i}")) else { break };
                let Some(r) = rank(&label) else { continue };
                let raw = reg_str(&key, &format!("ValueRaw{i}")).unwrap_or_default();
                let unit = reg_str(&key, &format!("Value{i}")).unwrap_or_default();
                if !unit.contains('°') && !unit.contains('C') {
                    continue;
                }
                if let Ok(mut c) = raw.trim().replace(',', ".").parse::<f32>() {
                    if unit.contains('F') {
                        c = (c - 32.0) / 1.8;
                    }
                    if (1.0..130.0).contains(&c) && best.map_or(true, |(b, _)| r < b) {
                        best = Some((r, c));
                    }
                }
            }
            best.map(|b| b.1)
        }

        use windows::Win32::System::Registry::{RegCloseKey, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ};
        struct Key(HKEY);
        impl Drop for Key {
            fn drop(&mut self) {
                unsafe {
                    let _ = RegCloseKey(self.0);
                }
            }
        }
        fn winreg_open() -> Option<Key> {
            let mut k = HKEY::default();
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\HWiNFO64\\VSB"), Some(0), KEY_READ, &mut k).ok().ok()? };
            Some(Key(k))
        }
        fn reg_str(k: &Key, name: &str) -> Option<String> {
            let n: Vec<u16> = name.encode_utf16().chain([0]).collect();
            let mut buf = [0u16; 128];
            let mut len = (buf.len() * 2) as u32;
            unsafe {
                RegGetValueW(k.0, None, windows::core::PCWSTR(n.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut len))
                    .ok()
                    .ok()?
            };
            Some(String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
        }

        static LAST_TRY: AtomicU64 = AtomicU64::new(0);

        /// Delt minne finnes, men HWiNFO har slått det av ('DEAD', gratisversjonens 12 t-grense).
        fn shared_dead() -> bool {
            unsafe {
                let Ok(h) = OpenFileMappingW(FILE_MAP_READ.0, false, w!("Global\\HWiNFO_SENS_SM2")) else { return false };
                let v = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
                let dead = !v.Value.is_null() && (v.Value as *const u32).read_unaligned() == 0x4441_4544;
                if !v.Value.is_null() {
                    let _ = UnmapViewOfFile(v);
                }
                let _ = CloseHandle(h);
                dead
            }
        }

        fn task(verb: &str) -> bool {
            use std::os::windows::process::CommandExt;
            std::process::Command::new("schtasks")
                .args([verb, "/tn", "PrivatDesktop\\HWiNFO"])
                .creation_flags(0x0800_0000)
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        }

        /// Starter HWiNFO via oppgaven installer-skriptet lager (kjører som admin uten UAC,
        /// ingen oppstartsoppføring). Er delt minne slått av etter 12 t, stoppes HWiNFO først
        /// så den starter på nytt med ny 12 t-periode. Maks ett forsøk per 5 min, og bare når
        /// måleren er åpen.
        fn ensure_running() {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            if now.saturating_sub(LAST_TRY.load(Ordering::Relaxed)) < 300 {
                return;
            }
            LAST_TRY.store(now, Ordering::Relaxed);
            let dead = shared_dead();
            if dead {
                task("/end");
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
            let ok = task("/run");
            crate::logfile::write(&format!(
                "Systemmåler: {} HWiNFO-oppgave: {}",
                if dead { "restart" } else { "start" },
                if ok { "ok" } else { "finnes ikke" }
            ));
        }

        pub fn cpu_temp() -> Option<f32> {
            let t = shared().or_else(gadget);
            if t.is_none() {
                ensure_running();
            }
            t
        }
    }

    static LAST_CPU: Mutex<Option<(u64, u64)>> = Mutex::new(None);

    fn ft(f: FILETIME) -> u64 {
        ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
    }

    fn cpu() -> Option<f32> {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
        // Kernel-tiden inkluderer idle.
        let total = ft(kernel) + ft(user);
        let idle = ft(idle);
        let mut last = LAST_CPU.lock().unwrap();
        let out = last.and_then(|(t0, i0)| {
            let dt = total.saturating_sub(t0);
            let di = idle.saturating_sub(i0);
            (dt > 0).then(|| (100.0 * (dt - di.min(dt)) as f32 / dt as f32).clamp(0.0, 100.0))
        });
        *last = Some((total, idle));
        out
    }

    // ---- NVML ----
    #[repr(C)]
    #[derive(Default)]
    struct Util {
        gpu: u32,
        memory: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Mem {
        total: u64,
        free: u64,
        used: u64,
    }
    type FnInit = unsafe extern "C" fn() -> i32;
    type FnHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
    type FnUtil = unsafe extern "C" fn(*mut c_void, *mut Util) -> i32;
    type FnTemp = unsafe extern "C" fn(*mut c_void, i32, *mut u32) -> i32;
    type FnMem = unsafe extern "C" fn(*mut c_void, *mut Mem) -> i32;
    type FnPower = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
    type FnName = unsafe extern "C" fn(*mut c_void, *mut u8, u32) -> i32;

    struct Nvml {
        dev: usize,
        util: FnUtil,
        temp: FnTemp,
        mem: FnMem,
        power: Option<FnPower>,
        name: String,
    }

    static NVML: OnceLock<Option<Nvml>> = OnceLock::new();

    fn nvml() -> Option<&'static Nvml> {
        NVML.get_or_init(|| unsafe {
            let lib = LoadLibraryW(w!("nvml.dll"))
                .or_else(|_| LoadLibraryW(w!("C:\\Program Files\\NVIDIA Corporation\\NVSMI\\nvml.dll")))
                .ok()?;
            let init: FnInit = std::mem::transmute(GetProcAddress(lib, s!("nvmlInit_v2"))?);
            let handle: FnHandle = std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetHandleByIndex_v2"))?);
            let util: FnUtil = std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetUtilizationRates"))?);
            let temp: FnTemp = std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetTemperature"))?);
            let mem: FnMem = std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetMemoryInfo"))?);
            let power: Option<FnPower> =
                GetProcAddress(lib, s!("nvmlDeviceGetPowerUsage")).map(|p| std::mem::transmute(p));
            let get_name: Option<FnName> = GetProcAddress(lib, s!("nvmlDeviceGetName")).map(|p| std::mem::transmute(p));
            if init() != 0 {
                return None;
            }
            let mut dev: *mut c_void = std::ptr::null_mut();
            if handle(0, &mut dev) != 0 || dev.is_null() {
                return None;
            }
            let mut name = String::new();
            if let Some(f) = get_name {
                let mut buf = [0u8; 96];
                if f(dev, buf.as_mut_ptr(), buf.len() as u32) == 0 {
                    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    name = String::from_utf8_lossy(&buf[..end]).replace("NVIDIA GeForce ", "");
                }
            }
            crate::logfile::write(&format!("Systemmåler: fant skjermkort {name}"));
            Some(Nvml { dev: dev as usize, util, temp, mem, power, name })
        })
        .as_ref()
    }

    pub fn read() -> Stats {
        let mut st = Stats { cpu: cpu(), cpu_temp: hwinfo::cpu_temp(), ..Default::default() };
        unsafe {
            let mut si = SYSTEM_INFO::default();
            GetSystemInfo(&mut si);
            st.cpu_cores = si.dwNumberOfProcessors;
            let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                st.ram_total = m.ullTotalPhys;
                st.ram_used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
            }
            if let Some(n) = nvml() {
                let dev = n.dev as *mut c_void;
                let mut u = Util::default();
                if (n.util)(dev, &mut u) == 0 {
                    st.gpu = Some(u.gpu);
                }
                let mut t = 0u32;
                if (n.temp)(dev, 0, &mut t) == 0 {
                    st.gpu_temp = Some(t);
                }
                let mut mem = Mem::default();
                if (n.mem)(dev, &mut mem) == 0 {
                    st.vram_used = Some(mem.used);
                    st.vram_total = Some(mem.total);
                }
                if let Some(p) = n.power {
                    let mut mw = 0u32;
                    if p(dev, &mut mw) == 0 {
                        st.gpu_watt = Some(mw as f32 / 1000.0);
                    }
                }
                st.gpu_name = Some(n.name.clone()).filter(|s| !s.is_empty());
            }
        }
        st
    }
}
