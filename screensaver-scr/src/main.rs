//! Jarvis-skjermsparer for Windows (.scr).
//!
//! Windows starter den etter at PC-en har stått stille en stund.
//! * Kjører Privat Desktop, har appen sin egen animerte skjermsparer: da
//!   viser denne ingenting, den venter bare til du rører mus/tastatur.
//! * Kjører ikke appen, vises et stillbilde (mørkt Jarvis-bilde med HUD-ramme)
//!   i Jarvis-fargen fra appens innstillinger, med klokke nederst.
//!
//! Argumenter fra Windows: /s = start, /p <hwnd> = forhåndsvisning, /c = innstillinger.
#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::Sleep;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MAP: &[u8] = include_bytes!("verdi.jpg");
const MW: i32 = 3840;
const MH: i32 = 2160;
const DEFAULT_ACCENT: [u8; 3] = [0xff, 0x33, 0x47];

struct Pic {
    bgra: Vec<u8>,
    lut: [[u8; 3]; 256],
}
static PIC: OnceLock<Pic> = OnceLock::new();

struct Win {
    hwnd: HWND,
    w: i32,
    h: i32,
    cache: HBITMAP,
    buf: HBITMAP,
    scale: f32,
    ox: i32,
    oy: i32,
}

thread_local! {
    static WINS: RefCell<Vec<Win>> = const { RefCell::new(Vec::new()) };
}
static mut PREVIEW: bool = false;
static mut START: POINT = POINT { x: 0, y: 0 };

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------- farger ----------

fn read_accent() -> [u8; 3] {
    let Ok(appdata) = std::env::var("APPDATA") else { return DEFAULT_ACCENT };
    let path = format!("{appdata}\\com.privatdesktop.app\\settings.json");
    let Ok(s) = std::fs::read_to_string(path) else { return DEFAULT_ACCENT };
    parse_accent(&s).unwrap_or(DEFAULT_ACCENT)
}

fn parse_accent(s: &str) -> Option<[u8; 3]> {
    let i = s.find("\"accent\"")?;
    let r = s[i + 8..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let hex = r.get(..7)?.strip_prefix('#')?;
    let p = |k: usize| u8::from_str_radix(hex.get(k..k + 2)?, 16).ok();
    Some([p(0)?, p(2)?, p(4)?])
}

/// Samme fargekurve som bildet ble laget med: svart → mørk aksent → aksent → nesten hvit.
fn make_lut(c: [u8; 3]) -> [[u8; 3]; 256] {
    let c = [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0];
    let mut out = [[0u8; 3]; 256];
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / 255.0;
        for k in 0..3 {
            let v = if t < 0.55 {
                c[k] * 0.40 * (t / 0.55).powf(1.5)
            } else if t < 0.9 {
                c[k] * 0.40 + c[k] * 0.60 * ((t - 0.55) / 0.35)
            } else {
                c[k] + (1.0 - c[k]) * 0.55 * ((t - 0.9) / 0.1)
            } + c[k] * 0.012;
            o[k] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    }
    out
}

fn pic() -> &'static Pic {
    PIC.get_or_init(|| {
        let lut = make_lut(read_accent());
        let gray = image::load_from_memory_with_format(MAP, image::ImageFormat::Jpeg)
            .map(|i| i.to_luma8().into_raw())
            .unwrap_or_else(|_| vec![0u8; (MW * MH) as usize]);
        let mut bgra = vec![0u8; (MW * MH * 4) as usize];
        for (px, g) in bgra.chunks_exact_mut(4).zip(gray.iter()) {
            let c = lut[*g as usize];
            px[0] = c[2];
            px[1] = c[1];
            px[2] = c[0];
        }
        Pic { bgra, lut }
    })
}

fn rgb(c: [u8; 3]) -> COLORREF {
    c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16
}

// ---------- Privat Desktop ----------

fn app_running() -> bool {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                let name = String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase();
                if name == "privat-desktop.exe" || name == "privat desktop.exe" {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

fn last_input() -> u32 {
    unsafe {
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        GetLastInputInfo(&mut li);
        li.dwTime
    }
}

/// Appen viser sin egen skjermsparer: vent stille til noen rører PC-en.
fn wait_for_input() {
    let start = last_input();
    loop {
        unsafe { Sleep(200) };
        if last_input() != start {
            return;
        }
    }
}

// ---------- tegning ----------

fn build(hwnd: HWND, w: i32, h: i32) -> Win {
    let p = pic();
    let scale = (w as f32 / MW as f32).min(h as f32 / MH as f32);
    let dw = (MW as f32 * scale).round() as i32;
    let dh = (MH as f32 * scale).round() as i32;
    let (ox, oy) = ((w - dw) / 2, (h - dh) / 2);
    unsafe {
        let wdc = GetDC(hwnd);
        let cache = CreateCompatibleBitmap(wdc, w, h);
        let buf = CreateCompatibleBitmap(wdc, w, h);
        let mdc = CreateCompatibleDC(wdc);
        let old = SelectObject(mdc, cache);
        // kantene utenfor bildet (andre skjermformater) får rammens farge
        let br = CreateSolidBrush(rgb(p.lut[14]));
        let r = RECT { left: 0, top: 0, right: w, bottom: h };
        FillRect(mdc, &r, br);
        DeleteObject(br);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = MW;
        bmi.bmiHeader.biHeight = -MH;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        SetStretchBltMode(mdc, HALFTONE);
        SetBrushOrgEx(mdc, 0, 0, std::ptr::null_mut());
        StretchDIBits(mdc, ox, oy, dw, dh, 0, 0, MW, MH, p.bgra.as_ptr() as *const _, &bmi, DIB_RGB_COLORS, SRCCOPY);
        SelectObject(mdc, old);
        DeleteDC(mdc);
        ReleaseDC(hwnd, wdc);
        Win { hwnd, w, h, cache, buf, scale, ox, oy }
    }
}

const DAYS: [&str; 7] = ["SØNDAG", "MANDAG", "TIRSDAG", "ONSDAG", "TORSDAG", "FREDAG", "LØRDAG"];
const MONTHS: [&str; 12] = [
    "JANUAR", "FEBRUAR", "MARS", "APRIL", "MAI", "JUNI", "JULI", "AUGUST", "SEPTEMBER", "OKTOBER", "NOVEMBER", "DESEMBER",
];

fn paint(win: &Win) {
    let p = pic();
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(win.hwnd, &mut ps);
        let src = CreateCompatibleDC(hdc);
        let dst = CreateCompatibleDC(hdc);
        let o1 = SelectObject(src, win.cache);
        let o2 = SelectObject(dst, win.buf);
        BitBlt(dst, 0, 0, win.w, win.h, src, 0, 0, SRCCOPY);

        // klokke i nedre kant av rammen
        let s = win.scale;
        if !PREVIEW && s > 0.2 {
            let mut t: SYSTEMTIME = std::mem::zeroed();
            GetLocalTime(&mut t);
            let txt = format!(
                "{:02}:{:02}    ·    {} {}. {}",
                t.wHour,
                t.wMinute,
                DAYS[(t.wDayOfWeek % 7) as usize],
                t.wDay,
                MONTHS[((t.wMonth.max(1) - 1) % 12) as usize]
            );
            let face = wide("Segoe UI Semibold");
            let font = CreateFontW(
                -((30.0 * s) as i32).max(10), 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_SWISS) as u32, face.as_ptr(),
            );
            let of = SelectObject(dst, font);
            SetBkMode(dst, TRANSPARENT as i32);
            SetTextColor(dst, rgb(p.lut[235]));
            SetTextCharacterExtra(dst, (6.0 * s) as i32);
            let cx = win.ox + (1920.0 * s) as i32;
            let cy = win.oy + (2112.0 * s) as i32;
            let half = (40.0 * s) as i32;
            let mut r = RECT { left: cx - (700.0 * s) as i32, top: cy - half, right: cx + (700.0 * s) as i32, bottom: cy + half };
            let mut w: Vec<u16> = txt.encode_utf16().collect();
            DrawTextW(dst, w.as_mut_ptr(), w.len() as i32, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(dst, of);
            DeleteObject(font);
        }

        BitBlt(hdc, 0, 0, win.w, win.h, dst, 0, 0, SRCCOPY);
        SelectObject(src, o1);
        SelectObject(dst, o2);
        DeleteDC(src);
        DeleteDC(dst);
        EndPaint(win.hwnd, &ps);
    }
}

// ---------- vinduer ----------

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let quit = || PostQuitMessage(0);
    match msg {
        WM_PAINT => {
            WINS.with(|v| {
                if let Some(w) = v.borrow().iter().find(|w| w.hwnd == hwnd) {
                    paint(w);
                } else {
                    let mut ps: PAINTSTRUCT = std::mem::zeroed();
                    BeginPaint(hwnd, &mut ps);
                    EndPaint(hwnd, &ps);
                }
            });
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER => {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_DESTROY => {
            quit();
            0
        }
        _ if PREVIEW => DefWindowProcW(hwnd, msg, wp, lp),
        WM_SETCURSOR => {
            SetCursor(std::ptr::null_mut());
            1
        }
        WM_MOUSEMOVE => {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            if (pt.x - START.x).abs() + (pt.y - START.y).abs() > 12 {
                quit();
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        | WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            quit();
            0
        }
        WM_SYSCOMMAND if (wp & 0xFFF0) as u32 == SC_SCREENSAVE || (wp & 0xFFF0) as u32 == SC_MONITORPOWER => 0,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn monitor_cb(_: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> BOOL {
    let v = &mut *(data as *mut Vec<RECT>);
    v.push(*r);
    1
}

fn register() -> *const u16 {
    static NAME: OnceLock<Vec<u16>> = OnceLock::new();
    let name = NAME.get_or_init(|| wide("JarvisSkjermsparer"));
    unsafe {
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(std::ptr::null()),
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: name.as_ptr(),
        };
        RegisterClassW(&wc);
    }
    name.as_ptr()
}

fn message_loop() {
    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

fn run_saver(force: bool) {
    if !force && app_running() {
        wait_for_input();
        return;
    }
    let class = register();
    unsafe {
        GetCursorPos(&raw mut START);
        let mut rects: Vec<RECT> = Vec::new();
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(monitor_cb), &mut rects as *mut _ as LPARAM);
        if rects.is_empty() {
            rects.push(RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) });
        }
        let title = wide("Jarvis skjermsparer");
        let mut first: HWND = std::ptr::null_mut();
        for r in &rects {
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class,
                title.as_ptr(),
                WS_POPUP,
                r.left, r.top, w, h,
                std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null(),
            );
            if hwnd.is_null() {
                continue;
            }
            let win = build(hwnd, w, h);
            WINS.with(|v| v.borrow_mut().push(win));
            ShowWindow(hwnd, SW_SHOW);
            SetTimer(hwnd, 1, 1000, None);
            if first.is_null() || (r.left == 0 && r.top == 0) {
                first = hwnd;
            }
        }
        if !first.is_null() {
            SetForegroundWindow(first);
        }
        ShowCursor(0);
        message_loop();
        ShowCursor(1);
    }
}

fn run_preview(parent: HWND) {
    unsafe {
        PREVIEW = true;
        let class = register();
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(parent, &mut r);
        let (w, h) = (r.right.max(1), r.bottom.max(1));
        let hwnd = CreateWindowExW(
            0, class, std::ptr::null(), WS_CHILD | WS_VISIBLE, 0, 0, w, h,
            parent, std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        let win = build(hwnd, w, h);
        WINS.with(|v| v.borrow_mut().push(win));
        InvalidateRect(hwnd, std::ptr::null(), 0);
        message_loop();
    }
}

fn config() {
    let text = wide(
        "Jarvis-skjermsparer\n\n\
         Når Privat Desktop kjører, viser appen sin egen skjermsparer.\n\
         Er appen lukket, viser denne et mørkt Jarvis-bilde med klokke,\n\
         i Jarvis-fargen du har valgt i appen.\n\n\
         Ventetid endrer du i Windows: Innstillinger > Personalisering >\n\
         Låseskjerm > Skjermsparer.",
    );
    let cap = wide("Jarvis-skjermsparer");
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONINFORMATION) };
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a0 = args.first().map(|s| s.to_lowercase()).unwrap_or_default();
    let a0 = a0.trim_start_matches(['/', '-']);
    match a0.chars().next() {
        // "/s /vis" = vis bildet selv om appen kjører (brukes av installasjonsskriptet for å teste)
        Some('s') => run_saver(args.iter().any(|a| a.eq_ignore_ascii_case("/vis"))),
        Some('p') => {
            // "/p 1234" eller "/p:1234"
            let num = a0.split(':').nth(1).map(str::to_string).or_else(|| args.get(1).cloned()).unwrap_or_default();
            if let Ok(h) = num.trim().parse::<usize>() {
                run_preview(h as HWND);
            }
        }
        _ => config(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accent_parses() {
        assert_eq!(parse_accent("{\"accent_auto\": true, \"accent\": \"#18d9ff\"}"), Some([0x18, 0xd9, 0xff]));
        assert_eq!(parse_accent("{\"accent\":\"\"}"), None);
    }
}
