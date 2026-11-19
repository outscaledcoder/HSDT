//! Windows-specific pieces: the Hearthstone window, the cursor, taskbar flashing,
//! battery, local time, opening URLs, start-with-Windows and global hotkeys.
//! Other platforms get inert stand-ins so the rest of the app still builds.

/// Where Hearthstone's game area is on screen, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HsWindow {
    pub handle: isize,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub minimized: bool,
    /// Hearthstone, or one of our own windows, has the focus.
    pub foreground: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// Seconds since local midnight.
    pub seconds: f64,
}

/// A hotkey like `Ctrl+Shift+O`: (modifier flags, virtual key code).
pub fn parse_hotkey(text: &str) -> Option<(u32, u32)> {
    const ALT: u32 = 1;
    const CTRL: u32 = 2;
    const SHIFT: u32 = 4;
    let mut mods = 0;
    let mut key = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= CTRL,
            "shift" => mods |= SHIFT,
            "alt" => mods |= ALT,
            other => {
                let upper = other.to_ascii_uppercase();
                key = match upper.as_bytes() {
                    [c] if c.is_ascii_alphanumeric() => Some(u32::from(*c)),
                    [b'F', rest @ ..] => std::str::from_utf8(rest)
                        .ok()
                        .and_then(|n| n.parse::<u32>().ok())
                        .filter(|n| (1..=24).contains(n))
                        .map(|n| 0x6F + n),
                    _ => return None,
                };
            }
        }
    }
    // A bare letter would swallow normal typing everywhere.
    (mods != 0).then_some(())?;
    Some((mods, key?))
}

#[cfg(windows)]
mod imp {
    use super::{HsWindow, LocalTime};
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SYSTEMTIME};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FLASHW_ALL, FLASHW_TIMERNOFG, FLASHWINFO, FindWindowW, FlashWindowEx, GWL_EXSTYLE,
        GetClientRect, GetCursorPos, GetForegroundWindow, GetLayeredWindowAttributes, GetMessageW,
        GetWindowLongW, GetWindowThreadProcessId, IsIconic, MSG, PostThreadMessageW,
        SW_SHOWNORMAL, SetLayeredWindowAttributes, WM_HOTKEY, WM_QUIT, WS_EX_LAYERED,
    };

    /// Keeps our click-through window showing what we draw. To let clicks through,
    /// winit gives the window the "layered" style but never sets it up, and Windows
    /// then stops putting new OpenGL frames on screen: the overlay froze until it
    /// was resized (no card on hover, a stuck turn timer). Setting it up the way
    /// GLFW does fixes that. Cheap enough to call every frame, which also catches
    /// the style being re-applied when edit mode toggles click-through.
    pub fn keep_layered_window_live(title: &str) {
        let title = wide(title);
        // SAFETY: plain Win32 calls on a window handle we just looked up and checked
        // is ours; every out-parameter is a valid local.
        unsafe {
            let hwnd = FindWindowW(null(), title.as_ptr());
            if hwnd.is_null() || !is_own_window(hwnd) {
                return;
            }
            if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYERED == 0 {
                return;
            }
            let (mut key, mut alpha, mut flags) = (0, 0, 0);
            if GetLayeredWindowAttributes(hwnd, &mut key, &mut alpha, &mut flags) == 0 {
                SetLayeredWindowAttributes(hwnd, 0, 0, 0);
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn find_hearthstone() -> Option<HsWindow> {
        let class = wide("UnityWndClass");
        let title = wide("Hearthstone");
        // SAFETY: plain Win32 queries on a window handle we just looked up; every
        // out-parameter is a valid local.
        unsafe {
            let hwnd = FindWindowW(class.as_ptr(), title.as_ptr());
            if hwnd.is_null() {
                return None;
            }
            let mut rect: RECT = std::mem::zeroed();
            if GetClientRect(hwnd, &mut rect) == 0 {
                return None;
            }
            let mut origin = POINT { x: 0, y: 0 };
            ClientToScreen(hwnd, &mut origin);
            let front = GetForegroundWindow();
            Some(HsWindow {
                handle: hwnd as isize,
                x: origin.x,
                y: origin.y,
                width: rect.right - rect.left,
                height: rect.bottom - rect.top,
                minimized: IsIconic(hwnd) != 0,
                foreground: front == hwnd || is_own_window(front),
            })
        }
    }

    fn is_own_window(hwnd: HWND) -> bool {
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0u32;
        // SAFETY: valid out-parameter; the handle may be stale, which the call tolerates.
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        pid == std::process::id()
    }

    pub fn cursor_pos() -> Option<(i32, i32)> {
        let mut p = POINT { x: 0, y: 0 };
        // SAFETY: valid out-parameter.
        (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x, p.y))
    }

    pub fn flash(handle: isize) {
        let info = FLASHWINFO {
            cbSize: size_of::<FLASHWINFO>() as u32,
            hwnd: handle as HWND,
            dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
            uCount: 3,
            dwTimeout: 0,
        };
        // SAFETY: the struct is fully initialised and outlives the call.
        unsafe { FlashWindowEx(&info) };
    }

    /// (percent, running on battery), or `None` on machines without a battery.
    pub fn battery() -> Option<(u8, bool)> {
        // SAFETY: zeroed POD struct used as an out-parameter.
        let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return None;
        }
        let no_battery = status.BatteryFlag & 128 != 0 || status.BatteryLifePercent > 100;
        (!no_battery).then_some((status.BatteryLifePercent, status.ACLineStatus == 0))
    }

    pub fn local_time() -> LocalTime {
        // SAFETY: zeroed POD struct used as an out-parameter.
        let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut t) };
        LocalTime {
            year: i32::from(t.wYear),
            month: u32::from(t.wMonth),
            day: u32::from(t.wDay),
            seconds: f64::from(t.wHour) * 3600.0
                + f64::from(t.wMinute) * 60.0
                + f64::from(t.wSecond)
                + f64::from(t.wMilliseconds) / 1000.0,
        }
    }

    /// Opens a URL, file or folder with whatever Windows associates with it.
    pub fn open(target: &str) {
        let op = wide("open");
        let file = wide(target);
        // SAFETY: null-terminated UTF-16 strings that outlive the call.
        unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), file.as_ptr(), null(), null(), SW_SHOWNORMAL) };
    }

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE: &str = "hs-tracker";

    fn open_run_key(access: u32) -> Option<HKEY> {
        let path = wide(RUN_KEY);
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: valid strings and out-parameter.
        let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut key) };
        (err == 0).then_some(key)
    }

    pub fn starts_with_windows() -> bool {
        let Some(key) = open_run_key(KEY_QUERY_VALUE) else { return false };
        let name = wide(RUN_VALUE);
        // SAFETY: a size-only query; the key is closed right after.
        let found = unsafe {
            RegQueryValueExW(key, name.as_ptr(), null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
        } == 0;
        unsafe { RegCloseKey(key) };
        found
    }

    pub fn set_start_with_windows(enable: bool) -> Result<(), String> {
        let key = open_run_key(KEY_SET_VALUE).ok_or("couldn't open the Windows Run key")?;
        let name = wide(RUN_VALUE);
        let err = if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let value = wide(&format!("\"{}\"", exe.display()));
            // SAFETY: the data pointer and byte length describe `value`.
            unsafe {
                RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32)
            }
        } else {
            match unsafe { RegDeleteValueW(key, name.as_ptr()) } {
                2 => 0, // ERROR_FILE_NOT_FOUND: already off
                e => e,
            }
        };
        unsafe { RegCloseKey(key) };
        if err == 0 { Ok(()) } else { Err(format!("Windows error {err}")) }
    }

    /// Registers global hotkeys on a thread of their own. `on_press` gets the index
    /// into `keys`. Returns the thread id (to stop it) and the keys that failed,
    /// usually because another program owns them.
    pub fn spawn_hotkeys(
        keys: Vec<(u32, u32)>,
        on_press: impl Fn(usize) + Send + 'static,
    ) -> (u32, Vec<usize>) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: hotkeys are registered for this thread (null window) and
            // delivered to its message queue, which this loop drains.
            unsafe {
                let mut failed = Vec::new();
                for (i, &(mods, vk)) in keys.iter().enumerate() {
                    if RegisterHotKey(std::ptr::null_mut(), i as i32, mods | MOD_NOREPEAT, vk) == 0 {
                        failed.push(i);
                    }
                }
                let _ = tx.send((GetCurrentThreadId(), failed));
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    if msg.message == WM_HOTKEY {
                        on_press(msg.wParam);
                    }
                }
            }
        });
        rx.recv().unwrap_or((0, Vec::new()))
    }

    /// Ends a hotkey thread; Windows releases its hotkeys with it.
    pub fn stop_hotkeys(thread_id: u32) {
        if thread_id != 0 {
            // SAFETY: posting a message to a thread id is harmless if it's gone.
            unsafe { PostThreadMessageW(thread_id, WM_QUIT, 0, 0) };
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{HsWindow, LocalTime};
    pub fn find_hearthstone() -> Option<HsWindow> { None }
    pub fn cursor_pos() -> Option<(i32, i32)> { None }
    pub fn keep_layered_window_live(_title: &str) {}
    pub fn flash(_handle: isize) {}
    pub fn battery() -> Option<(u8, bool)> { None }
    pub fn local_time() -> LocalTime { LocalTime { year: 1970, month: 1, day: 1, seconds: 0.0 } }
    pub fn open(_target: &str) {}
    pub fn starts_with_windows() -> bool { false }
    pub fn set_start_with_windows(_enable: bool) -> Result<(), String> { Err("Windows only".into()) }
    pub fn spawn_hotkeys(_keys: Vec<(u32, u32)>, _on_press: impl Fn(usize) + Send + 'static) -> (u32, Vec<usize>) { (0, Vec::new()) }
    pub fn stop_hotkeys(_thread_id: u32) {}
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::parse_hotkey;

    #[test]
    fn parses_hotkeys() {
        assert_eq!(parse_hotkey("Ctrl+Shift+O"), Some((6, 'O' as u32)));
        assert_eq!(parse_hotkey("alt + f5"), Some((1, 0x74)));
        assert_eq!(parse_hotkey("O"), None, "needs a modifier");
        assert_eq!(parse_hotkey("Ctrl+Space"), None);
    }
}
