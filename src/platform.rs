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

/// The tracker's icon (a white card on the accent blue, as in the window's title bar),
/// `size` pixels square, as RGBA.
pub fn app_icon(size: u32) -> Vec<u8> {
    let n = size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    // 4x4 samples per pixel for smooth edges.
    let cover = |px: u32, py: u32, inside: &dyn Fn(f32, f32) -> bool| {
        let mut hits = 0;
        for sy in 0..4 {
            for sx in 0..4 {
                let (x, y) = ((px as f32 + (sx as f32 + 0.5) / 4.0) / n, (py as f32 + (sy as f32 + 0.5) / 4.0) / n);
                if inside(x, y) {
                    hits += 1;
                }
            }
        }
        hits as f32 / 16.0
    };
    let circle = |x: f32, y: f32| (x - 0.5).powi(2) + (y - 0.5).powi(2) <= 0.25;
    // The card: a 0.40 x 0.54 outline 0.07 thick, with two lines across.
    let card = |x: f32, y: f32| {
        let (l, r, t, b, w) = (0.30, 0.70, 0.23, 0.77, 0.07);
        let in_box = x >= l && x <= r && y >= t && y <= b;
        let inner = x >= l + w && x <= r - w && y >= t + w && y <= b - w;
        let line = x >= l + w + 0.03 && x <= r - w - 0.03 && ((y - 0.44).abs() <= 0.03 || (y - 0.56).abs() <= 0.03);
        (in_box && !inner) || line
    };
    for py in 0..size {
        for px in 0..size {
            let a = cover(px, py, &circle);
            let white = cover(px, py, &|x, y| circle(x, y) && card(x, y));
            let t = if a > 0.0 { white / a } else { 0.0 };
            let mix = |blue: f32| (blue * (1.0 - t) + 255.0 * t).round() as u8;
            out.extend([mix(65.0), mix(177.0), mix(225.0), (a * 255.0).round() as u8]);
        }
    }
    out
}

/// What the tray icon's menu (or a click on it) asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Show,
    StartHearthstone,
    Exit,
}

#[cfg(windows)]
mod extra {
    use super::TrayEvent;
    use std::ptr::{null, null_mut};
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW,
        GetCursorPos, GetMessageW, IsIconic, MF_SEPARATOR, MF_STRING, MSG, PostThreadMessageW, RegisterClassW, SW_RESTORE, SetForegroundWindow,
        ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
        WM_QUIT, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    type Handler = Box<dyn Fn(TrayEvent) + Send>;
    static HANDLER: Mutex<Option<Handler>> = Mutex::new(None);
    static LABELS: Mutex<Vec<Vec<u16>>> = Mutex::new(Vec::new());
    const CALLBACK: u32 = WM_APP + 1;

    unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == CALLBACK {
            let event = match (lparam as u32) & 0xFFFF {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => Some(TrayEvent::Show),
                // SAFETY: called on the tray thread with its own window.
                WM_RBUTTONUP => unsafe { tray_menu(hwnd) },
                _ => None,
            };
            if let (Some(e), Ok(h)) = (event, HANDLER.lock()) {
                if let Some(h) = h.as_ref() {
                    h(e);
                }
            }
            return 0;
        }
        // SAFETY: the default handling for every other message.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// The right-click menu: show the window, start Hearthstone, exit.
    unsafe fn tray_menu(hwnd: HWND) -> Option<TrayEvent> {
        let labels = LABELS.lock().ok()?.clone();
        if labels.len() < 3 {
            return None;
        }
        // SAFETY: a menu made, shown and destroyed here; the strings outlive it.
        unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, labels[0].as_ptr());
            AppendMenuW(menu, MF_STRING, 2, labels[1].as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 3, labels[2].as_ptr());
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            // Without this the menu doesn't close when clicking elsewhere.
            SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
            DestroyMenu(menu);
            match cmd {
                1 => Some(TrayEvent::Show),
                2 => Some(TrayEvent::StartHearthstone),
                3 => Some(TrayEvent::Exit),
                _ => None,
            }
        }
    }

    /// An icon from RGBA pixels.
    unsafe fn make_icon(rgba: &[u8], size: u32) -> *mut core::ffi::c_void {
        let bgra: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
        let mask = vec![0u8; (size * size / 8) as usize];
        // SAFETY: both buffers hold `size` x `size` pixels in the formats asked for.
        unsafe { CreateIcon(null_mut(), size as i32, size as i32, 1, 32, mask.as_ptr(), bgra.as_ptr()) }
    }

    /// The tray icon, on a thread of its own whose hidden window gets its clicks.
    /// `labels`: the menu's Show, Start Hearthstone and Exit. Returns the thread's id.
    pub fn spawn_tray(tooltip: &str, labels: [&str; 3], on_event: impl Fn(TrayEvent) + Send + 'static) -> u32 {
        if let Ok(mut h) = HANDLER.lock() {
            *h = Some(Box::new(on_event));
        }
        if let Ok(mut l) = LABELS.lock() {
            *l = labels.iter().map(|s| wide(s)).collect();
        }
        let tip = wide(tooltip);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: the window, icon and tray entry are made, used and removed on this
            // thread; every struct passed is fully initialised and outlives its call.
            unsafe {
                let instance = GetModuleHandleW(null());
                let class = wide("hs-tracker-tray");
                let mut wc: WNDCLASSW = std::mem::zeroed();
                wc.lpfnWndProc = Some(tray_proc);
                wc.hInstance = instance;
                wc.lpszClassName = class.as_ptr();
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
                let icon = make_icon(&super::app_icon(32), 32);
                let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
                nid.hWnd = hwnd;
                nid.uID = 1;
                nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                nid.uCallbackMessage = CALLBACK;
                nid.hIcon = icon;
                for (i, c) in tip.iter().take(127).enumerate() {
                    nid.szTip[i] = *c;
                }
                Shell_NotifyIconW(NIM_ADD, &nid);
                let _ = tx.send(GetCurrentThreadId());
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                Shell_NotifyIconW(NIM_DELETE, &nid);
                DestroyWindow(hwnd);
                DestroyIcon(icon);
            }
        });
        rx.recv().unwrap_or(0)
    }

    /// Removes the tray icon.
    pub fn stop_tray(thread_id: u32) {
        if thread_id != 0 {
            // SAFETY: posting a message to a thread id is harmless if it's gone.
            unsafe { PostThreadMessageW(thread_id, WM_QUIT, 0, 0) };
        }
    }

    /// HDT's "Popup": Hearthstone to the front (restored if minimized).
    pub fn bring_to_front(handle: isize) {
        let hwnd = handle as HWND;
        // SAFETY: the calls tolerate a stale handle.
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }

    /// The screen inside a rectangle (physical pixels), as RGBA: a game screenshot.
    pub fn capture_screen(x: i32, y: i32, width: i32, height: i32) -> Option<Vec<u8>> {
        if width <= 0 || height <= 0 {
            return None;
        }
        // SAFETY: a memory bitmap made, filled and freed here; the buffer holds
        // width x height 32-bit pixels, as the header asks for.
        unsafe {
            let screen = GetDC(null_mut());
            let mem = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let old = SelectObject(mem, bitmap);
            let copied = BitBlt(mem, 0, 0, width, height, screen, x, y, SRCCOPY) != 0;
            SelectObject(mem, old);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut buf = vec![0u8; (width * height * 4) as usize];
            let lines = GetDIBits(mem, bitmap, 0, height as u32, buf.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
            DeleteObject(bitmap);
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            if !copied || lines == 0 {
                return None;
            }
            for p in buf.chunks_mut(4) {
                p.swap(0, 2);
                p[3] = 255;
            }
            Some(buf)
        }
    }

    /// The text on the clipboard, if any.
    pub fn clipboard_text() -> Option<String> {
        // SAFETY: the clipboard is opened and closed here; the locked memory is read
        // up to its terminating zero and unlocked.
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return None;
            }
            let handle = GetClipboardData(13); // CF_UNICODETEXT
            let text = if handle.is_null() {
                None
            } else {
                let p = GlobalLock(handle) as *const u16;
                if p.is_null() {
                    None
                } else {
                    let mut len = 0;
                    while *p.add(len) != 0 {
                        len += 1;
                    }
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                    GlobalUnlock(handle);
                    Some(s)
                }
            };
            CloseClipboard();
            text
        }
    }
}

#[cfg(not(windows))]
mod extra {
    use super::TrayEvent;
    pub fn spawn_tray(_tooltip: &str, _labels: [&str; 3], _on_event: impl Fn(TrayEvent) + Send + 'static) -> u32 { 0 }
    pub fn stop_tray(_thread_id: u32) {}
    pub fn bring_to_front(_handle: isize) {}
    pub fn capture_screen(_x: i32, _y: i32, _width: i32, _height: i32) -> Option<Vec<u8>> { None }
    pub fn clipboard_text() -> Option<String> { None }
}

pub use extra::*;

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
