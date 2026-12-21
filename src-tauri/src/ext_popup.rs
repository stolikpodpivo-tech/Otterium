//! The popup of a browser extension, opened from its button in the toolbar,
//! like in other browsers: a small view right under the button, sized to
//! its page, that closes when you click elsewhere.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::webview::{NewWindowResponse, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl};
use webview2_com::{ExecuteScriptCompletedHandler, FocusChangedEventHandler, WindowCloseRequestedEventHandler};

use crate::browser::{ui_zoom, BROWSER_ARGS};

/// The open popup: (view label, extension id, right edge and top in
/// logical pixels).
static OPEN: Mutex<Option<(String, String, f64, f64)>> = Mutex::new(None);
static SEQ: AtomicU64 = AtomicU64::new(1);

const MIN: f64 = 25.0;
const MAX_W: f64 = 800.0;
const MAX_H: f64 = 600.0;

/// Size of the page's own content: its natural width (`max-content`) and
/// the height at that width.
const MEASURE: &str = r#"(() => {
  const h = document.documentElement, b = document.body;
  if (!b) return [0, 0];
  const old = h.style.width;
  h.style.width = 'max-content';
  const w = Math.ceil(Math.max(h.getBoundingClientRect().width, b.scrollWidth));
  h.style.width = old;
  const ht = Math.ceil(Math.max(h.scrollHeight, b.scrollHeight, b.getBoundingClientRect().height));
  return [w, ht];
})()"#;

fn window_width(app: &AppHandle) -> f64 {
    app.get_window("main")
        .and_then(|w| Some(w.inner_size().ok()?.width as f64 / w.scale_factor().ok()?))
        .unwrap_or(1280.0)
}

fn place(app: &AppHandle, view: &Webview, w: f64, h: f64) {
    let Some((_, _, right, top)) = OPEN.lock().ok().and_then(|o| o.clone()) else { return };
    let w = w.clamp(MIN, MAX_W);
    let h = h.clamp(MIN, MAX_H);
    let x = (right - w).clamp(0.0, (window_width(app) - w).max(0.0));
    let _ = view.set_position(LogicalPosition::new(x, top));
    let _ = view.set_size(LogicalSize::new(w, h));
}

/// Opens (or closes, when it is already open) the popup of extension `id`.
/// `right`/`top`: the bottom right corner of its button, in CSS pixels.
#[tauri::command(async)]
pub fn ext_popup_open(app: AppHandle, id: String, page: String, right: f64, top: f64) -> Result<(), String> {
    if !id.chars().all(|c| c.is_ascii_alphanumeric()) || page.contains("..") {
        return Err("Неверное расширение".into());
    }
    let was = OPEN.lock().ok().and_then(|o| o.as_ref().map(|x| x.1.clone()));
    ext_popup_close(app.clone());
    if was.as_deref() == Some(id.as_str()) {
        return Ok(());
    }
    let url = format!("chrome-extension://{id}/{}", page.trim_start_matches('/'));
    let parsed = url::Url::parse(&url).map_err(|_| "Неверный адрес".to_string())?;
    let z = ui_zoom();
    let (right, top) = (right * z, top * z + 4.0);
    let label = format!("extpopup-{}", SEQ.fetch_add(1, Ordering::Relaxed));
    if let Ok(mut o) = OPEN.lock() {
        *o = Some((label.clone(), id, right, top));
    }
    let window = app.get_window("main").ok_or("Главное окно не найдено")?;
    let popup_app = app.clone();
    let builder = WebviewBuilder::<tauri::Wry>::new(&label, WebviewUrl::External(parsed))
        .additional_browser_args(BROWSER_ARGS)
        .browser_extensions_enabled(true)
        .background_color(tauri::webview::Color(255, 255, 255, 255))
        .on_new_window(move |url, _| {
            if matches!(url.scheme(), "http" | "https" | "chrome-extension") {
                let app = popup_app.clone();
                let target = url.to_string();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = crate::browser::open_tab(&app, Some(target), true);
                    ext_popup_close(app);
                });
            }
            NewWindowResponse::Deny
        });
    // Starts small and grows to its page, like in other browsers.
    let view = window
        .add_child(builder, LogicalPosition::new((right - 320.0).max(0.0), top), LogicalSize::new(320.0, 120.0))
        .map_err(|e| format!("Не удалось открыть расширение: {e}"))?;
    crate::browser::raise_view(&view);
    let _ = view.set_focus();
    watch(app.clone(), view.clone(), label.clone());

    // Click elsewhere or window.close() in the page: the popup goes away.
    let (a1, a2, l1, l2) = (app.clone(), app.clone(), label.clone(), label.clone());
    let _ = view.with_webview(move |pw| unsafe {
        let controller = pw.controller();
        let mut token = 0i64;
        let _ = controller.add_LostFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                let (app, label) = (a1.clone(), l1.clone());
                // Focus moving into one of the page's own frames is not a
                // click elsewhere: check again a moment later.
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(120));
                    if is_open(&label) {
                        if let Some(v) = app.get_webview(&label) {
                            let app2 = app.clone();
                            let _ = v.with_webview(move |pw| {
                                // A popup that still has the focus stays open.
                                let mut parent = windows::Win32::Foundation::HWND::default();
                                let hwnd = GetFocus();
                                let focused = pw.controller().ParentWindow(&mut parent).is_ok()
                                    && hwnd != 0
                                    && (hwnd == parent.0 as isize || IsChild(parent.0 as isize, hwnd) != 0);
                                if !focused {
                                    std::thread::spawn(move || ext_popup_close(app2));
                                }
                            });
                        }
                    }
                });
                Ok(())
            })),
            &mut token,
        );
        if let Ok(core) = controller.CoreWebView2() {
            let _ = core.add_WindowCloseRequested(
                &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                    let app = a2.clone();
                    let _ = &l2;
                    std::thread::spawn(move || ext_popup_close(app));
                    Ok(())
                })),
                &mut token,
            );
        }
    });
    Ok(())
}

#[link(name = "user32")]
extern "system" {
    fn GetFocus() -> isize;
    fn IsChild(parent: isize, child: isize) -> i32;
}

fn is_open(label: &str) -> bool {
    OPEN.lock().ok().and_then(|o| o.as_ref().map(|x| x.0 == label)).unwrap_or(false)
}

#[tauri::command(async)]
pub fn ext_popup_close(app: AppHandle) {
    let old = OPEN.lock().ok().and_then(|mut o| o.take());
    if let Some((label, id, _, _)) = old {
        if let Some(v) = app.get_webview(&label) {
            let _ = v.hide();
            let _ = v.close();
        }
        let _ = app.emit_to("main", "ext-popup-closed", id);
    }
}

/// Keeps the popup sized to its page while it is open.
fn watch(app: AppHandle, view: Webview, label: String) {
    std::thread::spawn(move || {
        let mut n = 0u32;
        let last: std::sync::Arc<Mutex<(f64, f64)>> = Default::default();
        while is_open(&label) {
            std::thread::sleep(Duration::from_millis(if n < 15 { 120 } else { 400 }));
            n += 1;
            let (app2, view2, last2) = (app.clone(), view.clone(), last.clone());
            let _ = view.with_webview(move |pw| unsafe {
                let Ok(core) = pw.controller().CoreWebView2() else { return };
                let script: Vec<u16> = MEASURE.encode_utf16().chain(std::iter::once(0)).collect();
                let _ = core.ExecuteScript(
                    windows_core::PCWSTR(script.as_ptr()),
                    &ExecuteScriptCompletedHandler::create(Box::new(move |res, json| {
                        if res.is_err() {
                            return Ok(());
                        }
                        let size: Option<(f64, f64)> = serde_json::from_str::<Vec<f64>>(&json).ok().and_then(|v| Some((*v.first()?, *v.get(1)?)));
                        if let Some((w, h)) = size.filter(|(w, h)| *w > 0.0 && *h > 0.0) {
                            let mut l = last2.lock().unwrap_or_else(|e| e.into_inner());
                            if (l.0 - w).abs() >= 1.0 || (l.1 - h).abs() >= 1.0 {
                                *l = (w, h);
                                place(&app2, &view2, w, h);
                            }
                        }
                        Ok(())
                    })),
                );
            });
        }
    });
}
