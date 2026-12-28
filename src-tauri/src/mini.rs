//! Mini player: a small window above every program (like the media box of
//! Windows 10) for what a panel site plays. It can be dragged anywhere,
//! survives Win+D, and hides while a program runs fullscreen.

use crate::browser::OtArgs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

pub const MINI_LABEL: &str = "mini";
const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 124.0;

/// (view label, site address) of what the mini player shows.
static SOURCE: Mutex<Option<(String, String)>> = Mutex::new(None);
/// Last state reported by each page view (by label).
static STATES: Mutex<Option<std::collections::HashMap<String, serde_json::Value>>> = Mutex::new(None);
static WATCHING: AtomicBool = AtomicBool::new(false);

pub fn remember(label: &str, payload: &serde_json::Value) {
    if let Ok(mut m) = STATES.lock() {
        m.get_or_insert_with(Default::default).insert(label.to_string(), payload.clone());
    }
}

fn pos_file(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("mini.json"))
}

#[derive(Serialize)]
pub struct MiniSource {
    label: String,
    url: String,
    state: Option<serde_json::Value>,
}

#[tauri::command]
pub fn mini_source() -> Option<MiniSource> {
    let (label, url) = SOURCE.lock().ok()?.clone()?;
    let state = STATES.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.get(&label).cloned()));
    Some(MiniSource { label, url, state })
}

/// Shows the mini player for the panel site (`dock`) or the bottom player.
#[tauri::command(async)]
pub fn mini_open(app: AppHandle, target: String) -> Result<(), String> {
    let (label, url) = crate::browser::media_source(&app, &target).ok_or("Нет играющего сайта")?;
    if let Ok(mut s) = SOURCE.lock() {
        *s = Some((label, url));
    }
    if let Some(w) = app.get_webview_window(MINI_LABEL) {
        let _ = w.show();
        let _ = app.emit_to(MINI_LABEL, "mini-source", ());
        return Ok(());
    }
    let saved: Option<(i32, i32)> = pos_file(&app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok());
    let window = WebviewWindowBuilder::new(&app, MINI_LABEL, WebviewUrl::App("mini.html".into()))
        .title("Otterium")
        // Same engine settings as every other view, or WebView2 refuses
        // to make a second engine for the same profile (0x8007139F).
        .ot_args()
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(true)
        .focused(false)
        .visible(false)
        .background_color(tauri::webview::Color(22, 14, 36, 255))
        .build()
        .map_err(|e| format!("Не удалось открыть мини-плеер: {e}"))?;
    // Top right corner of the screen, unless it was moved before.
    let placed = saved.and_then(|(x, y)| {
        let ok = window.available_monitors().ok()?.iter().any(|m| {
            let (p, s) = (m.position(), m.size());
            x >= p.x - 40 && y >= p.y - 10 && x < p.x + s.width as i32 - 60 && y < p.y + s.height as i32 - 40
        });
        ok.then_some((x, y))
    });
    match placed {
        Some((x, y)) => {
            let _ = window.set_position(PhysicalPosition::new(x, y));
        }
        None => {
            if let Ok(Some(m)) = window.primary_monitor() {
                let scale = m.scale_factor();
                let area = m.work_area();
                let x = area.position.x + area.size.width as i32 - ((WIDTH + 16.0) * scale) as i32;
                let y = area.position.y + (16.0 * scale) as i32;
                let _ = window.set_position(PhysicalPosition::new(x, y));
            }
        }
    }
    style_window(&window);
    let _ = window.show();
    watch(app.clone());
    Ok(())
}

#[tauri::command(async)]
pub fn mini_close(app: AppHandle) {
    if let Ok(mut s) = SOURCE.lock() {
        *s = None;
    }
    if let Some(w) = app.get_webview_window(MINI_LABEL) {
        save_position(&app, &w);
        let _ = w.close();
    }
}

fn save_position(app: &AppHandle, w: &tauri::WebviewWindow) {
    if let (Ok(p), Some(file)) = (w.outer_position(), pos_file(app)) {
        let _ = std::fs::write(file, format!("[{},{}]", p.x, p.y));
    }
}

#[cfg(windows)]
mod native {
    #[link(name = "user32")]
    extern "system" {
        pub fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        pub fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        pub fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        pub fn IsIconic(hwnd: isize) -> i32;
        pub fn IsWindowVisible(hwnd: isize) -> i32;
        pub fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct Rect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }
    #[repr(C)]
    pub struct MonitorInfo {
        pub size: u32,
        pub monitor: Rect,
        pub work: Rect,
        pub flags: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        pub fn GetForegroundWindow() -> isize;
        pub fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        pub fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
        pub fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
        pub fn GetClassNameW(hwnd: isize, name: *mut u16, len: i32) -> i32;
        pub fn IsZoomed(hwnd: isize) -> i32;
        pub fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }
    #[link(name = "shell32")]
    extern "system" {
        pub fn SHQueryUserNotificationState(state: *mut i32) -> i32;
    }
    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const u32, size: u32) -> i32;
    }
    pub const GWL_STYLE: i32 = -16;
    pub const GWL_EXSTYLE: i32 = -20;
    pub const WS_MINIMIZEBOX: isize = 0x0002_0000;
    pub const WS_MAXIMIZEBOX: isize = 0x0001_0000;
    pub const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    pub const WS_EX_APPWINDOW: isize = 0x0004_0000;
    pub const HWND_TOPMOST: isize = -1;
    // SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
    pub const KEEP: u32 = 0x0001 | 0x0002 | 0x0010;
    pub const SWP_FRAMECHANGED: u32 = 0x0020;
    pub const SW_SHOWNOACTIVATE: i32 = 4;
    pub const SW_RESTORE: i32 = 9;
}

#[cfg(windows)]
fn hwnd_of(w: &tauri::WebviewWindow) -> Option<isize> {
    w.hwnd().ok().map(|h| h.0 as isize)
}

#[cfg(not(windows))]
fn hwnd_of(_w: &tauri::WebviewWindow) -> Option<isize> {
    None
}

/// No minimize box and a tool window: Win+D and Alt+Tab leave it alone.
fn style_window(w: &tauri::WebviewWindow) {
    #[cfg(windows)]
    if let Some(h) = hwnd_of(w) {
        use native::*;
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_STYLE);
            SetWindowLongPtrW(h, GWL_STYLE, style & !WS_MINIMIZEBOX & !WS_MAXIMIZEBOX);
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW);
            // Rounded corners on Windows 11.
            let round: u32 = 2;
            DwmSetWindowAttribute(h, 33, &round, 4);
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, KEEP | SWP_FRAMECHANGED);
        }
    }
}

/// A real fullscreen program is in front on the mini player's screen: a game
/// in exclusive fullscreen, a presentation, or Otterium's own fullscreen
/// (F11, a video). A borderless window that merely covers the screen, and
/// a fullscreen game in the background (Alt+Tab), do not count.
#[cfg(windows)]
fn fullscreen_app(mini: isize) -> bool {
    use native::*;
    unsafe {
        let fg = GetForegroundWindow();
        // A maximized window (with the taskbar hidden) is not fullscreen.
        if fg == 0 || fg == mini || IsZoomed(fg) != 0 {
            return false;
        }
        // The desktop and the taskbar cover the screen too.
        let mut name = [0u16; 64];
        let n = GetClassNameW(fg, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return false;
        }
        // MONITOR_DEFAULTTONEAREST
        let monitor = MonitorFromWindow(fg, 2);
        if monitor == 0 || monitor != MonitorFromWindow(mini, 2) {
            return false;
        }
        let mut info = MonitorInfo { size: std::mem::size_of::<MonitorInfo>() as u32, monitor: Rect::default(), work: Rect::default(), flags: 0 };
        let mut r = Rect::default();
        if GetMonitorInfoW(monitor, &mut info) == 0 || GetWindowRect(fg, &mut r) == 0 {
            return false;
        }
        let m = info.monitor;
        if !(r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom) {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == std::process::id() {
            return true;
        }
        // QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE
        let mut state = 0i32;
        SHQueryUserNotificationState(&mut state) >= 0 && matches!(state, 3 | 4)
    }
}

/// Keeps the mini player on top: brings it back after Win+D, hides it for
/// fullscreen programs, closes it when its site is gone.
fn watch(app: AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut last_pos: Option<(i32, i32)> = None;
        loop {
            std::thread::sleep(Duration::from_millis(700));
            let Some(w) = app.get_webview_window(MINI_LABEL) else { break };
            let source = SOURCE.lock().ok().and_then(|s| s.clone());
            let Some((label, _)) = source else {
                let _ = w.close();
                break;
            };
            if app.get_webview(&label).is_none() {
                if let Ok(mut s) = SOURCE.lock() {
                    *s = None;
                }
                save_position(&app, &w);
                let _ = w.close();
                break;
            }
            if let Ok(p) = w.outer_position() {
                let now = Some((p.x, p.y));
                if last_pos.is_some() && now != last_pos {
                    save_position(&app, &w);
                }
                last_pos = now;
            }
            #[cfg(windows)]
            if let Some(h) = hwnd_of(&w) {
                use native::*;
                unsafe {
                    if fullscreen_app(h) {
                        if IsWindowVisible(h) != 0 {
                            ShowWindow(h, 0);
                        }
                    } else {
                        if IsIconic(h) != 0 {
                            ShowWindow(h, SW_RESTORE);
                        } else if IsWindowVisible(h) == 0 {
                            ShowWindow(h, SW_SHOWNOACTIVATE);
                        }
                        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, KEEP);
                    }
                }
            }
        }
        WATCHING.store(false, Ordering::SeqCst);
    });
}
