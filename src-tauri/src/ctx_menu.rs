//! Context menus of the browser's own interface (a tab, the tab strip):
//! a small view above the page, like the main menu, so a menu is never
//! cut off by the page underneath. The main window sends the items; the
//! menu sends back the one that was chosen.

use crate::browser::OtArgs;
use std::sync::Mutex;

use tauri::webview::WebviewBuilder;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl};

use crate::browser::{raise_view, round_corners, ui_zoom, window_size};

pub const CTX_LABEL: &str = "ctx";
/// x, y (where it was asked for), width, height, in logical pixels.
static GEOMETRY: Mutex<(f64, f64, f64, f64)> = Mutex::new((0.0, 0.0, 240.0, 200.0));
static PAYLOAD: Mutex<Option<serde_json::Value>> = Mutex::new(None);
/// The menu hangs to the left of `x` (dropdowns of toolbar buttons on the right).
static ALIGN_RIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn place(app: &AppHandle) {
    let Some(view) = app.get_webview(CTX_LABEL) else { return };
    let (x, y, w, h) = GEOMETRY.lock().map(|g| *g).unwrap_or((0.0, 0.0, 240.0, 200.0));
    let (ww, wh) = window_size(app).unwrap_or((1280.0, 840.0));
    let h = h.min(wh - 8.0).max(20.0);
    // Opens to the right and down; flips when there is no room.
    let x = if ALIGN_RIGHT.load(std::sync::atomic::Ordering::Relaxed) {
        (x - w).max(4.0)
    } else if x + w > ww - 4.0 {
        (x - w).max(4.0)
    } else {
        x
    };
    let y = if y + h > wh - 4.0 { (wh - h - 4.0).max(4.0) } else { y };
    let _ = view.set_position(LogicalPosition::new(x, y));
    let _ = view.set_size(LogicalSize::new(w, h));
    let scale = app.get_window("main").and_then(|w| w.scale_factor().ok()).unwrap_or(1.0);
    round_corners(&view, (w * scale).round() as i32, (h * scale).round() as i32, (10.0 * ui_zoom() * scale).round() as i32);
}

/// Shows a menu at `x`, `y` (CSS pixels of the main window). `items`:
/// `[{ id, label, icon?, hint?, disabled?, sep? }]`; `search` adds a filter
/// field on top (for long lists like recently closed tabs).
#[tauri::command(async)]
pub fn show_ctx(app: AppHandle, items: serde_json::Value, x: f64, y: f64, search: Option<bool>, title: Option<String>, placeholder: Option<String>, passive: Option<bool>, width: Option<f64>, right: Option<bool>) -> Result<(), String> {
    let passive = passive.unwrap_or(false);
    ALIGN_RIGHT.store(right.unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
    let z = ui_zoom();
    if let Ok(mut g) = GEOMETRY.lock() {
        g.0 = x * z;
        g.1 = y * z;
    }
    let payload = serde_json::json!({ "items": items, "search": search.unwrap_or(false), "title": title, "searchPlaceholder": placeholder, "passive": passive, "width": width });
    if let Ok(mut p) = PAYLOAD.lock() {
        *p = Some(payload.clone());
    }
    let view = match app.get_webview(CTX_LABEL) {
        Some(v) => v,
        None => {
            let window = app.get_window("main").ok_or("Главное окно не найдено")?;
            let builder = WebviewBuilder::<tauri::Wry>::new(CTX_LABEL, WebviewUrl::App("ctx.html".into()))
                .ot_args()
                .background_color(tauri::webview::Color(24, 16, 38, 255));
            let v = window
                .add_child(builder, LogicalPosition::new(x * z, y * z), LogicalSize::new(240.0, 40.0))
                .map_err(|e| format!("Не удалось открыть меню: {e}"))?;
            if (z - 1.0).abs() > 0.001 {
                let _ = v.set_zoom(z);
            }
            v
        }
    };
    let _ = app.emit_to(CTX_LABEL, "ctx-open", payload);
    place(&app);
    let _ = view.show();
    raise_view(&view);
    // A passive list (address bar suggestions) leaves the keyboard where
    // it is: the main window keeps typing and moves the selection.
    if !passive {
        let _ = view.set_focus();
    }
    Ok(())
}

/// New rows for the open menu (download progress) without moving it.
#[tauri::command(async)]
pub fn update_ctx(app: AppHandle, items: serde_json::Value) {
    if let Ok(mut p) = PAYLOAD.lock() {
        if let Some(v) = p.as_mut() {
            v["items"] = items.clone();
        }
    }
    let _ = app.emit_to(CTX_LABEL, "ctx-update", items);
}

/// A button inside a row that keeps the menu open (pause a download).
#[tauri::command(async)]
pub fn ctx_act(app: AppHandle, id: String) {
    let _ = app.emit_to("main", "ctx-action", id);
}

/// Moves the highlighted row of a passive list.
#[tauri::command(async)]
pub fn ctx_highlight(app: AppHandle, index: i64) {
    let _ = app.emit_to(CTX_LABEL, "ctx-select", index);
}

/// Text on the clipboard (for "Paste and go").
#[cfg(not(windows))]
#[tauri::command]
pub fn clipboard_text() -> Result<String, String> {
    // Wayland first, then X11.
    let tries: [(&str, &[&str]); 3] = [
        ("wl-paste", &["--no-newline"]),
        ("xclip", &["-selection", "clipboard", "-o"]),
        ("xsel", &["--clipboard", "--output"]),
    ];
    for (bin, args) in tries {
        if let Ok(out) = std::process::Command::new(bin).args(args).output() {
            if out.status.success() {
                return Ok(String::from_utf8_lossy(&out.stdout).to_string());
            }
        }
    }
    Ok(String::new())
}

#[cfg(windows)]
#[tauri::command]
pub fn clipboard_text() -> Result<String, String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        OpenClipboard(None).map_err(|e| e.to_string())?;
        let text = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let mem = HGLOBAL(handle.0);
            let ptr = GlobalLock(mem) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 1 << 20 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(mem);
            Some(s)
        })();
        let _ = CloseClipboard();
        Ok(text.unwrap_or_default())
    }
}

/// A QR code of `text` (the page address) as SVG.
#[tauri::command]
pub fn qr_svg(text: String) -> Result<String, String> {
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M).map_err(|e| e.to_string())?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(220, 220)
        .quiet_zone(true)
        .dark_color(qrcode::render::svg::Color("#14091f"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

/// The menu page asks for what to show when it has just loaded.
#[tauri::command]
pub fn ctx_payload() -> Option<serde_json::Value> {
    PAYLOAD.lock().ok()?.clone()
}

#[tauri::command(async)]
pub fn set_ctx_size(app: AppHandle, width: f64, height: f64) {
    let z = ui_zoom();
    if let Ok(mut g) = GEOMETRY.lock() {
        g.2 = (width * z).clamp(80.0, 1200.0);
        g.3 = (height * z).clamp(20.0, 3000.0);
    }
    place(&app);
}

#[tauri::command(async)]
pub fn hide_ctx(app: AppHandle) {
    if let Some(v) = app.get_webview(CTX_LABEL) {
        let _ = v.hide();
    }
    let _ = app.emit_to("main", "ctx-closed", ());
}

#[tauri::command(async)]
pub fn ctx_choose(app: AppHandle, id: String) {
    hide_ctx(app.clone());
    if let Some(main) = app.get_webview("main") {
        let _ = main.set_focus();
    }
    let _ = app.emit_to("main", "ctx-action", id);
}
