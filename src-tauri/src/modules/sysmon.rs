//! Systemmåler: CPU, RAM og skjermkort (NVIDIA).
//!
//! Leser bare tall Windows og skjermkort-driveren selv viser (som Oppgavebehandling),
//! aldri noe fra spill.
//!  * CPU:  GetSystemTimes (hvor mye tid prosessoren var i bruk siden sist)
//!  * RAM:  GlobalMemoryStatusEx
//!  * GPU:  NVIDIA sin nvml.dll som følger med driveren (bruk, temperatur, VRAM, watt)
//! CPU-temperatur krever administrator eller egne drivere i Windows, så den er ikke med.

use serde::Serialize;

#[derive(Serialize, Default, Clone)]
pub struct Stats {
    /// Prosent 0–100.
    cpu: Option<f32>,
    cpu_cores: u32,
    ram_used: u64,
    ram_total: u64,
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
        let mut st = Stats { cpu: cpu(), ..Default::default() };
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
