//! Context menus of the browser's own interface (a tab, the tab strip):
//! a small view above the page, like the main menu, so a menu is never
//! cut off by the page underneath. The main window sends the items; the
//! menu sends back the one that was chosen.

use std::sync::Mutex;

use tauri::webview::WebviewBuilder;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl};

use crate::browser::{raise_view, round_corners, ui_zoom, window_size, BROWSER_ARGS};

pub const CTX_LABEL: &str = "ctx";
/// x, y (where it was asked for), width, height, in logical pixels.
static GEOMETRY: Mutex<(f64, f64, f64, f64)> = Mutex::new((0.0, 0.0, 240.0, 200.0));
static PAYLOAD: Mutex<Option<serde_json::Value>> = Mutex::new(None);

fn place(app: &AppHandle) {
    let Some(view) = app.get_webview(CTX_LABEL) else { return };
    let (x, y, w, h) = GEOMETRY.lock().map(|g| *g).unwrap_or((0.0, 0.0, 240.0, 200.0));
    let (ww, wh) = window_size(app).unwrap_or((1280.0, 840.0));
    let h = h.min(wh - 8.0).max(20.0);
    // Opens to the right and down; flips when there is no room.
    let x = if x + w > ww - 4.0 { (x - w).max(4.0) } else { x };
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
pub fn show_ctx(app: AppHandle, items: serde_json::Value, x: f64, y: f64, search: Option<bool>, title: Option<String>, placeholder: Option<String>) -> Result<(), String> {
    let z = ui_zoom();
    if let Ok(mut g) = GEOMETRY.lock() {
        g.0 = x * z;
        g.1 = y * z;
    }
    let payload = serde_json::json!({ "items": items, "search": search.unwrap_or(false), "title": title, "searchPlaceholder": placeholder });
    if let Ok(mut p) = PAYLOAD.lock() {
        *p = Some(payload.clone());
    }
    let view = match app.get_webview(CTX_LABEL) {
        Some(v) => v,
        None => {
            let window = app.get_window("main").ok_or("Главное окно не найдено")?;
            let builder = WebviewBuilder::<tauri::Wry>::new(CTX_LABEL, WebviewUrl::App("ctx.html".into()))
                .additional_browser_args(BROWSER_ARGS)
                .browser_extensions_enabled(true)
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
    let _ = view.set_focus();
    Ok(())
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
