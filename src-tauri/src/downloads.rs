//! Downloads: Otterium's own list instead of the Edge download bubble.
//! Every page view reports its downloads here; the main window shows them
//! in the side panel and in the toolbar button with a progress ring.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, BytesReceivedChangedEventHandler, DownloadStartingEventHandler, StateChangedEventHandler};
use windows_core::{Interface, PWSTR};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: u64,
    pub url: String,
    pub path: String,
    pub name: String,
    pub total: i64,
    pub received: i64,
    /// progress, paused, done, failed, canceled
    pub state: &'static str,
    pub started: i64,
}

static LIST: Mutex<Vec<Download>> = Mutex::new(Vec::new());
static NEXT: Mutex<u64> = Mutex::new(1);
const MAX_KEPT: usize = 60;

thread_local! {
    // Operations live on the UI thread, like everything COM of WebView2.
    static OPS: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>> = RefCell::new(HashMap::new());
    static LAST_EMIT: RefCell<HashMap<u64, Instant>> = RefCell::new(HashMap::new());
}

fn emit(app: &AppHandle) {
    let list = LIST.lock().map(|l| l.clone()).unwrap_or_default();
    let _ = app.emit_to("main", "downloads", list);
}

fn update(id: u64, f: impl FnOnce(&mut Download)) {
    if let Ok(mut l) = LIST.lock() {
        if let Some(d) = l.iter_mut().find(|d| d.id == id) {
            f(d);
        }
    }
}

unsafe fn read_state(op: &ICoreWebView2DownloadOperation) -> (&'static str, i64, i64, String) {
    let mut st = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
    let _ = op.State(&mut st);
    let mut total = 0i64;
    let _ = op.TotalBytesToReceive(&mut total);
    let mut got = 0i64;
    let _ = op.BytesReceived(&mut got);
    let mut p = PWSTR::null();
    let path = if op.ResultFilePath(&mut p).is_ok() { take_pwstr(p) } else { String::new() };
    let state = if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
        "done"
    } else if st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
        let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
        let _ = op.InterruptReason(&mut why);
        let mut can = windows_core::BOOL(0);
        let _ = op.CanResume(&mut can);
        if why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
            "canceled"
        } else if why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED || can.as_bool() {
            "paused"
        } else {
            "failed"
        }
    } else {
        "progress"
    };
    (state, total, got, path)
}

/// Hooks the downloads of one page view (called on the UI thread).
pub fn attach(app: &AppHandle, core: &ICoreWebView2) {
    let Ok(core4) = core.cast::<ICoreWebView2_4>() else { return };
    let app = app.clone();
    let mut token = 0i64;
    unsafe {
        let _ = core4.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                // Our list replaces the Edge download bubble.
                let _ = args.SetHandled(true);
                let Ok(op) = args.DownloadOperation() else { return Ok(()) };
                let mut u = PWSTR::null();
                let url = if op.Uri(&mut u).is_ok() { take_pwstr(u) } else { String::new() };
                let mut p = PWSTR::null();
                let path = if args.ResultFilePath(&mut p).is_ok() { take_pwstr(p) } else { String::new() };
                let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone());
                let mut total = 0i64;
                let _ = op.TotalBytesToReceive(&mut total);
                let id = NEXT.lock().map(|mut n| { let v = *n; *n += 1; v }).unwrap_or(0);
                if let Ok(mut l) = LIST.lock() {
                    l.insert(0, Download { id, url, path, name, total, received: 0, state: "progress", started: chrono::Utc::now().timestamp_millis() });
                    l.truncate(MAX_KEPT);
                }
                OPS.with(|o| o.borrow_mut().insert(id, op.clone()));
                let a = app.clone();
                let mut t = 0i64;
                let _ = op.add_BytesReceivedChanged(
                    &BytesReceivedChangedEventHandler::create(Box::new(move |sender, _| {
                        let Some(op) = sender else { return Ok(()) };
                        let (state, total, got, _) = read_state(&op);
                        update(id, |d| { d.received = got; d.total = total; d.state = state; });
                        // At most a few updates a second.
                        let due = LAST_EMIT.with(|m| {
                            let mut m = m.borrow_mut();
                            let ok = m.get(&id).is_none_or(|t| t.elapsed().as_millis() > 250);
                            if ok { m.insert(id, Instant::now()); }
                            ok
                        });
                        if due {
                            emit(&a);
                        }
                        Ok(())
                    })),
                    &mut t,
                );
                let a = app.clone();
                let _ = op.add_StateChanged(
                    &StateChangedEventHandler::create(Box::new(move |sender, _| {
                        let Some(op) = sender else { return Ok(()) };
                        let (state, total, got, path) = read_state(&op);
                        update(id, |d| {
                            d.state = state;
                            d.total = total;
                            d.received = got;
                            if !path.is_empty() {
                                d.name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                d.path = path;
                            }
                        });
                        if matches!(state, "done" | "failed" | "canceled") {
                            OPS.with(|o| o.borrow_mut().remove(&id));
                            LAST_EMIT.with(|m| m.borrow_mut().remove(&id));
                        }
                        emit(&a);
                        Ok(())
                    })),
                    &mut t,
                );
                emit(&app);
                let _ = app.emit_to("main", "download-started", id);
                Ok(())
            })),
            &mut token,
        );
    }
}

#[tauri::command]
pub fn downloads_list() -> Vec<Download> {
    LIST.lock().map(|l| l.clone()).unwrap_or_default()
}

/// pause, resume, cancel, open, folder, remove, clear (finished ones).
#[tauri::command]
pub fn download_action(app: AppHandle, id: u64, action: String) -> Result<(), String> {
    let path = LIST.lock().ok().and_then(|l| l.iter().find(|d| d.id == id).map(|d| d.path.clone())).unwrap_or_default();
    match action.as_str() {
        "pause" | "resume" | "cancel" => {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                OPS.with(|o| {
                    if let Some(op) = o.borrow().get(&id) {
                        unsafe {
                            let _ = match action.as_str() {
                                "pause" => op.Pause(),
                                "resume" => op.Resume(),
                                _ => op.Cancel(),
                            };
                            let (state, total, got, _) = read_state(op);
                            update(id, |d| { d.state = state; d.total = total; d.received = got; });
                        }
                    }
                });
                emit(&a);
            });
        }
        "open" => {
            if !std::path::Path::new(&path).exists() {
                return Err("Файл не найден: возможно, его переместили или удалили".into());
            }
            open::that(&path).map_err(|e| e.to_string())?;
        }
        "folder" => {
            let _ = std::process::Command::new("explorer").arg(format!("/select,{path}")).spawn();
        }
        "remove" => {
            if let Ok(mut l) = LIST.lock() {
                l.retain(|d| d.id != id || d.state == "progress" || d.state == "paused");
            }
            emit(&app);
        }
        "clear" => {
            if let Ok(mut l) = LIST.lock() {
                l.retain(|d| d.state == "progress" || d.state == "paused");
            }
            emit(&app);
        }
        _ => {}
    }
    Ok(())
}
