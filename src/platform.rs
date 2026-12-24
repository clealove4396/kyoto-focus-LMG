//! Thin Win32 bindings: foreground window detection, idle time, single
//! instance mutex, message boxes and shell helpers.

use crate::engine::FocusPlatform;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;

type Hwnd = isize;
type Handle = isize;
type Bool = i32;

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const ERROR_ALREADY_EXISTS: u32 = 183;

pub const MB_OK: u32 = 0x0000_0000;
pub const MB_ICONINFORMATION: u32 = 0x0000_0040;

#[repr(C)]
struct LastInputInfo {
    cb_size: u32,
    dw_time: u32,
}

#[repr(C)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: Point,
}

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: isize,
    icon: isize,
    cursor: isize,
    background: isize,
    menu_name: *const u16,
    class_name: *const u16,
}

const SPI_GETWORKAREA: u32 = 0x0030;
const SM_XVIRTUALSCREEN: i32 = 76;
const SM_YVIRTUALSCREEN: i32 = 77;
const SM_CXVIRTUALSCREEN: i32 = 78;
const SM_CYVIRTUALSCREEN: i32 = 79;
const WM_POWERBROADCAST: u32 = 0x0218;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
const PBT_APMRESUMESUSPEND: usize = 0x0007;
const PBT_APMRESUMECRITICAL: usize = 0x0006;

/// Number of power-resume broadcasts observed by the watcher thread.
static POWER_RESUME_EVENTS: AtomicU64 = AtomicU64::new(0);

#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> Hwnd;
    fn GetWindowThreadProcessId(hwnd: Hwnd, process_id: *mut u32) -> u32;
    fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max_count: i32) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> Bool;
    fn EnumWindows(
        callback: Option<unsafe extern "system" fn(Hwnd, isize) -> Bool>,
        lparam: isize,
    ) -> Bool;
    fn GetLastInputInfo(info: *mut LastInputInfo) -> Bool;
    fn GetTickCount() -> u32;
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, flags: u32) -> i32;
    fn SystemParametersInfoW(
        action: u32,
        param: u32,
        data: *mut std::ffi::c_void,
        win_ini: u32,
    ) -> Bool;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetDpiForSystem() -> u32;
    fn GetDpiForWindow(hwnd: Hwnd) -> u32;
    fn GetWindowRect(hwnd: Hwnd, rect: *mut WinRect) -> Bool;
    fn SetWindowRgn(hwnd: Hwnd, region: isize, redraw: Bool) -> i32;
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *mut std::ffi::c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> Bool;
    fn DispatchMessageW(msg: *const Msg) -> isize;
}

/// Bounding box of the entire virtual desktop (all monitors), in physical
/// pixels: `(left, top, width, height)`.
pub fn virtual_screen() -> Option<(f64, f64, f64, f64)> {
    unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if width <= 0 || height <= 0 {
            None
        } else {
            Some((left as f64, top as f64, width as f64, height as f64))
        }
    }
}

/// Logical scale factor of the primary monitor (96 DPI = 1.0).
pub fn system_dpi_scale() -> f64 {
    unsafe {
        let dpi = GetDpiForSystem();
        if dpi == 0 {
            1.0
        } else {
            dpi as f64 / 96.0
        }
    }
}

/// Returns true once if the machine resumed from sleep since the previous
/// call. Backed by the hidden message window installed by
/// [`start_power_watcher`].
pub fn take_power_resume() -> bool {
    POWER_RESUME_EVENTS.swap(0, Ordering::SeqCst) > 0
}

/// Install a hidden top-level window on a dedicated thread so the process
/// receives `WM_POWERBROADCAST` suspend/resume notifications (the same events
/// `SystemEvents.PowerModeChanged` used in the original WPF app).
pub fn start_power_watcher() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("kyoto-power-watcher".to_string())
            .spawn(|| unsafe {
                power_watcher_thread();
            });
    });
}

unsafe extern "system" fn power_wnd_proc(
    hwnd: Hwnd,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    if msg == WM_POWERBROADCAST {
        match w_param {
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL => {
                POWER_RESUME_EVENTS.fetch_add(1, Ordering::SeqCst);
            }
            _ => {}
        }
        return 1;
    }
    DefWindowProcW(hwnd, msg, w_param, l_param)
}

unsafe fn power_watcher_thread() {
    let instance = GetModuleHandleW(std::ptr::null());
    let class_name = wide("KyotoFocusLMGPowerWatcher");
    let window_name = wide("KyotoFocusLMGPowerWatcher");
    let class = WndClassW {
        style: 0,
        wnd_proc: Some(power_wnd_proc),
        cls_extra: 0,
        wnd_extra: 0,
        instance,
        icon: 0,
        cursor: 0,
        background: 0,
        menu_name: std::ptr::null(),
        class_name: class_name.as_ptr(),
    };
    // Fails harmlessly if the class is already registered.
    let _ = RegisterClassW(&class);
    let hwnd = CreateWindowExW(
        0,
        class_name.as_ptr(),
        window_name.as_ptr(),
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        instance,
        std::ptr::null_mut(),
    );
    if hwnd == 0 {
        return;
    }
    let mut msg: Msg = std::mem::zeroed();
    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

/// Primary monitor work area (excluding the taskbar), in physical pixels.
pub fn work_area() -> Option<(f64, f64, f64, f64)> {
    let mut rect = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut rect as *mut WinRect as *mut std::ffi::c_void,
            0,
        ) == 0
        {
            return None;
        }
    }
    Some((
        rect.left as f64,
        rect.top as f64,
        rect.right as f64,
        rect.bottom as f64,
    ))
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: Bool, process_id: u32) -> Handle;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        exe_name: *mut u16,
        size: *mut u32,
    ) -> Bool;
    fn CloseHandle(handle: Handle) -> Bool;
    fn GetLastError() -> u32;
    fn CreateMutexW(attributes: *const std::ffi::c_void, initial_owner: Bool, name: *const u16) -> Handle;
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GetCurrentProcessId() -> u32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateRoundRectRgn(
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        ellipse_width: i32,
        ellipse_height: i32,
    ) -> isize;
    fn DeleteObject(object: isize) -> Bool;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Normalize a process name the same way the C# app did: trim and make sure
/// it ends with `.exe` (case-insensitively).
pub fn normalize_process_name(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.to_lowercase().ends_with(".exe") {
        trimmed.to_string()
    } else {
        format!("{trimmed}.exe")
    }
}

/// Whether two normalized process names refer to the same application.
pub fn process_name_eq(a: &str, b: &str) -> bool {
    normalize_process_name(a).to_lowercase() == normalize_process_name(b).to_lowercase()
}

fn process_name_from_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle == 0 {
            return None;
        }
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 || len == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buffer[..len as usize]);
        let file_name = Path::new(&full_path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())?;
        let normalized = normalize_process_name(&file_name);
        if normalized.is_empty() {
            None
        } else {
            Some(normalized)
        }
    }
}

/// Process name (with `.exe`) of the current foreground window, if any.
pub fn foreground_process() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        process_name_from_pid(pid)
    }
}

pub struct RunningApp {
    pub process_name: String,
    pub window_title: String,
}

struct EnumContext {
    apps: Vec<RunningApp>,
    seen: Vec<String>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: Hwnd, lparam: isize) -> Bool {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let ctx = &mut *(lparam as *mut EnumContext);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    let Some(name) = process_name_from_pid(pid) else {
        return 1;
    };
    let key = name.to_lowercase();
    if ctx.seen.iter().any(|s| *s == key) {
        return 1;
    }
    let mut buffer = [0u16; 512];
    let count = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32).max(0) as usize;
    let title = String::from_utf16_lossy(&buffer[..count]).trim().to_string();
    ctx.seen.push(key);
    ctx.apps.push(RunningApp {
        process_name: name,
        window_title: title,
    });
    1
}

/// Visible top-level windowed applications, deduplicated by process name and
/// sorted alphabetically (matching `ForegroundGuard.GetWindowedApps`).
pub fn windowed_apps() -> Vec<RunningApp> {
    let mut ctx = EnumContext {
        apps: Vec::new(),
        seen: Vec::new(),
    };
    unsafe {
        EnumWindows(
            Some(enum_windows_proc),
            &mut ctx as *mut EnumContext as isize,
        );
    }
    ctx.apps.sort_by(|a, b| {
        a.process_name
            .to_lowercase()
            .cmp(&b.process_name.to_lowercase())
    });
    ctx.apps
}

/// Milliseconds since the last user input, using `GetLastInputInfo`.
pub fn idle_milliseconds() -> u64 {
    unsafe {
        let mut info = LastInputInfo {
            cb_size: std::mem::size_of::<LastInputInfo>() as u32,
            dw_time: 0,
        };
        if GetLastInputInfo(&mut info) == 0 {
            return 0;
        }
        let now = GetTickCount();
        now.wrapping_sub(info.dw_time) as u64
    }
}

struct RoundTarget {
    pid: u32,
    title: Vec<u16>,
    found: Hwnd,
}

unsafe extern "system" fn find_own_window_proc(hwnd: Hwnd, lparam: isize) -> Bool {
    let ctx = &mut *(lparam as *mut RoundTarget);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid != ctx.pid {
        return 1;
    }
    let mut buffer = [0u16; 128];
    let count = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32).max(0) as usize;
    if count == ctx.title.len() && buffer[..count] == ctx.title[..] {
        ctx.found = hwnd;
        return 0;
    }
    1
}

/// Clip one of this process's own borderless windows to a rounded rectangle.
///
/// The desktop-tree card is rendered by an opaque GL surface that fills the
/// whole window, so transparency cannot round its outer corners. A Win32
/// window region (`SetWindowRgn`) physically removes the corner pixels instead,
/// which works identically on every graphics driver and Windows version.
///
/// `applied` caches the last shaped `(width, height, radius)` signature so a
/// running animation does not recreate the region each frame; reset it to
/// `None` whenever the window is closed or recreated. Returns `true` once the
/// region is in effect (the viewport may need a frame or two to exist).
pub fn shape_own_window_rounded(
    title: &str,
    radius_logical: f64,
    applied: &mut Option<(i32, i32, i32)>,
) -> bool {
    unsafe {
        let mut target = RoundTarget {
            pid: GetCurrentProcessId(),
            title: title.encode_utf16().collect(),
            found: 0,
        };
        EnumWindows(
            Some(find_own_window_proc),
            &mut target as *mut RoundTarget as isize,
        );
        if target.found == 0 {
            return false;
        }
        let mut rect = WinRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(target.found, &mut rect) == 0 {
            return false;
        }
        let width = (rect.right - rect.left).max(1);
        let height = (rect.bottom - rect.top).max(1);
        let dpi = GetDpiForWindow(target.found);
        let scale = if dpi == 0 { 1.0 } else { dpi as f64 / 96.0 };
        let radius = ((radius_logical * scale).round() as i32).max(1);
        let signature = (width, height, radius);
        if *applied == Some(signature) {
            return true;
        }
        // CreateRoundRectRgn's right/bottom bounds are exclusive, hence +1.
        let region = CreateRoundRectRgn(
            0,
            0,
            width + 1,
            height + 1,
            radius * 2,
            radius * 2,
        );
        if region == 0 {
            return false;
        }
        if SetWindowRgn(target.found, region, 1) == 0 {
            // On failure Windows does not take ownership of the region.
            DeleteObject(region);
            return false;
        }
        *applied = Some(signature);
        true
    }
}

pub fn message_box(title: &str, text: &str, flags: u32) {
    let title = wide(title);
    let text = wide(text);
    unsafe {
        MessageBoxW(0, text.as_ptr(), title.as_ptr(), flags);
    }
}

pub fn open_path(path: &Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

pub fn current_process_name() -> String {
    let exe = std::env::current_exe().ok();
    let name = exe
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "kyoto-focus-LMG.exe".to_string());
    normalize_process_name(&name)
}

/// Keeps a named mutex alive for the lifetime of the process.
pub struct SingleInstance {
    handle: Handle,
}

impl SingleInstance {
    /// Returns `None` when another instance already owns the mutex.
    pub fn acquire(name: &str) -> Option<Self> {
        let wide_name = wide(name);
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, wide_name.as_ptr());
            if handle == 0 {
                // Could not create a mutex; do not block startup.
                return Some(Self { handle: 0 });
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                None
            } else {
                Some(Self { handle })
            }
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

pub struct WindowsPlatform;

impl FocusPlatform for WindowsPlatform {
    fn foreground_process(&mut self) -> Option<String> {
        foreground_process()
    }

    fn idle_milliseconds(&self) -> u64 {
        idle_milliseconds()
    }

    fn take_power_resume(&mut self) -> bool {
        take_power_resume()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_process_names() {
        assert_eq!(normalize_process_name("  steam  "), "steam.exe");
        assert_eq!(normalize_process_name("steam.exe"), "steam.exe");
        assert_eq!(normalize_process_name("STEAM.EXE"), "STEAM.EXE");
        assert_eq!(normalize_process_name("   "), "");
        assert_eq!(normalize_process_name(""), "");
    }

    #[test]
    fn compares_process_names_case_insensitively() {
        assert!(process_name_eq("Steam", "steam.exe"));
        assert!(process_name_eq("chrome.exe", "CHROME"));
        assert!(!process_name_eq("chrome", "chrome-beta"));
    }
}
