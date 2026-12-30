//! Browser core.
//!
//! Architecture:
//!   * the `main` webview renders the chrome (tabs, navbar, menus, start page);
//!   * every awake tab owns its own child webview, so switching tabs keeps the
//!     page exactly as it was (scroll position, forms, playing video, logins);
//!   * all tab webviews share one WebView2 environment (one browser process);
//!   * memory is kept low the way modern browsers do it: hidden tabs get a low
//!     memory target, are suspended after a while and are finally unloaded
//!     ("sleeping tabs"). An unloaded tab keeps its URL and title and loads
//!     again when it is selected. At most `MAX_LIVE_TABS` pages stay loaded.

use crate::history;
use crate::model::{pretty_host, resolve_input, InitPayload, NavView, TabView, TabsPayload};
use crate::state::{AppState, Tab, Ui, BLANK_TITLE, SETTINGS_TITLE, SETTINGS_URL};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl};
#[cfg(windows)]
use webview2_com::Microsoft::Web::WebView2::Win32::*;
#[cfg(windows)]
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler,
    FaviconChangedEventHandler,
    HistoryChangedEventHandler, IsDocumentPlayingAudioChangedEventHandler,
    SourceChangedEventHandler, TrySuspendCompletedHandler, WebMessageReceivedEventHandler, ZoomFactorChangedEventHandler,
    CallDevToolsProtocolMethodCompletedHandler,
};
#[cfg(windows)]
use windows_core::{Interface, BOOL, PCWSTR, PWSTR};

/// Must match `app.windows[0].additionalBrowserArgs` in tauri.conf.json.
/// WebView2 requires identical environment options for webviews that share a
/// user data directory, otherwise creating a page fails with
/// `ERROR_INVALID_STATE` (0x8007139F).
pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,OptimizationHints,MediaRouter,Translate,AutofillServerCommunication,SpareRendererForSitePerProcess,BackForwardCache --disable-background-networking --disable-domain-reliability --disable-sync --no-pings --disk-cache-size=268435456";

pub const HOME_URL: &str = "about:home";

const MAX_TABS: usize = 200;
const MAX_CLOSED: usize = 25;
/// Pages that stay loaded at the same time (the active one included).
const MAX_LIVE_TABS: usize = 2;
/// A hidden tab is suspended (scripts and timers frozen) after this time.
const SUSPEND_AFTER: Duration = Duration::from_secs(30);
/// A hidden tab is unloaded after this time.
const UNLOAD_AFTER: Duration = Duration::from_secs(10 * 60);

/// Whether the main window is minimized right now.
static MINIMIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// While the window is minimized, every page (and the side panel) is asked to
/// use as little memory as it can; restoring puts the visible ones back.
pub fn window_minimized_changed(app: &AppHandle, minimized: bool) {
    if MINIMIZED.swap(minimized, Ordering::Relaxed) == minimized {
        return;
    }
    let state = app.state::<AppState>();
    let Ok(ui) = state.ui.lock() else { return };
    let mut views: Vec<Webview> = ui
        .tabs
        .iter()
        .filter(|t| t.visible)
        .filter_map(|t| t.webview.clone())
        .collect();
    if !ui.dock_hidden {
        views.extend(ui.dock.clone());
    }
    drop(ui);
    for w in &views {
        set_low_memory(w, minimized);
    }
}
const DOCK_LABEL: &str = "dock";

/// Serialises everything that creates, shows, hides or destroys page webviews.
/// Never taken on the main thread.
static VIEWS: Mutex<()> = Mutex::new(());
static LABELS: AtomicU64 = AtomicU64::new(1);

fn new_id() -> String {
    uuid::Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .take(10)
        .collect()
}

fn err_state<T>(_: T) -> String {
    "Ошибка состояния браузера".to_string()
}

fn is_web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://") || url.starts_with("chrome-extension://") || url.starts_with("file:///")
}

// ---------------------------------------------------------------------------
// Payload helpers
// ---------------------------------------------------------------------------

fn tab_view(t: &Tab) -> TabView {
    let (title, url) = match t.internal.as_deref() {
        Some(SETTINGS_URL) => (SETTINGS_TITLE.to_string(), Some(SETTINGS_URL.to_string())),
        Some(_) => (BLANK_TITLE.to_string(), None),
        None => (t.title.clone(), t.url.clone()),
    };
    TabView {
        id: t.id.clone(),
        title,
        url,
        loading: t.loading && t.shows_web(),
        audible: t.audible,
        muted: t.muted,
        favicon: if t.internal.is_none() { t.favicon.clone() } else { None },
        pinned: t.pinned,
    }
}

fn nav_view(ui: &Ui) -> NavView {
    match ui.active_tab() {
        Some(tab) => {
            let view = tab_view(tab);
            let (can_back, can_forward) = if tab.internal.is_some() {
                (tab.url.is_some(), false)
            } else {
                (tab.can_back, tab.can_forward)
            };
            NavView {
                tab_id: tab.id.clone(),
                secure: view.url.as_deref().is_some_and(|u| u.starts_with("https://")),
                url: view.url.unwrap_or_default(),
                title: view.title,
                loading: view.loading,
                can_back,
                can_forward,
            }
        }
        None => NavView {
            tab_id: String::new(),
            url: String::new(),
            title: String::new(),
            loading: false,
            can_back: false,
            can_forward: false,
            secure: false,
        },
    }
}

fn snapshot(ui: &Ui) -> (TabsPayload, NavView) {
    (
        TabsPayload {
            tabs: ui.tabs.iter().map(tab_view).collect(),
            active_id: ui.active.clone(),
        },
        nav_view(ui),
    )
}

fn emit_snapshot(app: &AppHandle, snap: &(TabsPayload, NavView)) {
    let _ = app.emit_to("main", "tabs", snap.0.clone());
    let _ = app.emit_to("main", "nav", snap.1.clone());
}

fn emit_state(app: &AppHandle) {
    let snap = {
        let state = app.state::<AppState>();
        let Ok(ui) = state.ui.lock() else { return };
        snapshot(&ui)
    };
    emit_snapshot(app, &snap);
}

/// Runs `f` on the tab with `id` (if it still exists) and emits the new state.
fn update_tab(app: &AppHandle, id: &str, f: impl FnOnce(&mut Tab) -> bool) {
    let snap = {
        let state = app.state::<AppState>();
        let Ok(mut ui) = state.ui.lock() else { return };
        let Some(tab) = ui.tab_mut(id) else { return };
        if !f(tab) {
            return;
        }
        snapshot(&ui)
    };
    emit_snapshot(app, &snap);
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

pub(crate) fn window_size(app: &AppHandle) -> Option<(f64, f64)> {
    let window = app.get_window("main")?;
    let size = window.inner_size().ok()?;
    let scale = window.scale_factor().unwrap_or(1.0);
    Some((size.width as f64 / scale, size.height as f64 / scale))
}

/// x, y, w, h of the page area in logical pixels.
fn content_rect(app: &AppHandle, top: f64, left: f64, fullscreen: bool) -> (f64, f64, f64, f64) {
    let (w, h) = window_size(app).unwrap_or((1280.0, 840.0));
    if fullscreen {
        (0.0, 0.0, w.max(1.0), h.max(1.0))
    } else {
        let bottom = app.state::<AppState>().ui.lock().map(|u| u.bottom_inset).unwrap_or(0.0);
        (left, top, (w - left).max(1.0), (h - top - bottom).max(1.0))
    }
}

fn layout(app: &AppHandle) -> (f64, f64, bool) {
    let state = app.state::<AppState>();
    let ui = state.ui.lock();
    match ui {
        Ok(ui) => (ui.chrome_height, ui.sidebar_width, ui.fullscreen),
        Err(_) => (96.0, 0.0, false),
    }
}

fn place(app: &AppHandle, webview: &Webview) {
    let (top, left, fullscreen) = layout(app);
    let (x, y, w, h) = content_rect(app, top, left, fullscreen);
    let _ = webview.set_position(LogicalPosition::new(x, y));
    let _ = webview.set_size(LogicalSize::new(w, h));
}

fn focus_chrome(app: &AppHandle) {
    if let Some(webview) = app.get_webview("main") {
        let _ = webview.set_focus();
    }
}

// ---------------------------------------------------------------------------
// Native WebView2 helpers
// ---------------------------------------------------------------------------

/// Runs `f` with the raw ICoreWebView2 on the main thread.
#[cfg(windows)]
fn with_core(webview: &Webview, f: impl FnOnce(ICoreWebView2) + Send + 'static) {
    let _ = webview.with_webview(move |pw| unsafe {
        if let Ok(core) = pw.controller().CoreWebView2() {
            f(core);
        }
    });
}

/// Sends one Chrome DevTools Protocol command to a page (used by hotkeys to
/// press keys inside a page that does not have the focus).
#[cfg(windows)]
pub(crate) fn send_cdp(webview: &Webview, method: &'static str, params: String) {
    with_core(webview, move |core| unsafe {
        let m: Vec<u16> = method.encode_utf16().chain(std::iter::once(0)).collect();
        let p: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = core.CallDevToolsProtocolMethod(
            PCWSTR(m.as_ptr()),
            PCWSTR(p.as_ptr()),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))),
        );
    });
}

/// `discord.com` for `https://www.discord.com/app`.
pub(crate) fn site_host(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    Some(u.host_str()?.trim_start_matches("www.").to_ascii_lowercase())
}

/// Every loaded page of a site: the side panel (shown or kept) and tabs.
pub(crate) fn webviews_for_site(app: &AppHandle, host: &str) -> Vec<Webview> {
    let state = app.state::<AppState>();
    let Ok(ui) = state.ui.lock() else { return Vec::new() };
    let matches = |url: &str| site_host(url).is_some_and(|h| h == host || h.ends_with(&format!(".{host}")));
    let mut out = Vec::new();
    if let (Some(w), Some(u)) = (&ui.dock, &ui.dock_url) {
        if matches(u) {
            out.push(w.clone());
        }
    }
    for (u, w) in ui.dock_kept.iter().chain(ui.player.iter()) {
        if matches(u) {
            out.push(w.clone());
        }
    }
    for t in &ui.tabs {
        if let (Some(w), Some(u)) = (&t.webview, &t.url) {
            if matches(u) {
                out.push(w.clone());
            }
        }
    }
    out
}

/// Unloads kept panel sites that no longer have hotkeys.
pub(crate) fn prune_kept_dock(app: &AppHandle) {
    let gone: Vec<Webview> = {
        let state = app.state::<AppState>();
        let Ok(mut ui) = state.ui.lock() else { return };
        let (keep, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut ui.dock_kept)
            .into_iter()
            .partition(|(u, _)| crate::hotkeys::url_has_binds(u));
        ui.dock_kept = keep;
        gone.into_iter().map(|(_, w)| w).collect()
    };
    for w in gone {
        let _ = w.close();
    }
}

#[cfg(windows)]
fn set_low_memory(webview: &Webview, low: bool) {
    with_core(webview, move |core| unsafe {
        if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
            let level = if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            };
            let _ = core19.SetMemoryUsageTargetLevel(level);
        }
        if !low {
            if let Ok(core3) = core.cast::<ICoreWebView2_3>() {
                let _ = core3.Resume();
            }
        }
    });
}

#[cfg(windows)]
fn try_suspend(webview: &Webview) {
    with_core(webview, |core| unsafe {
        if let Ok(core3) = core.cast::<ICoreWebView2_3>() {
            let _ = core3.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
        }
    });
}

#[cfg(windows)]
fn set_muted(webview: &Webview, muted: bool) {
    with_core(webview, move |core| unsafe {
        if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
            let _ = core8.SetIsMuted(muted);
        }
    });
}

#[cfg(windows)]
fn source_of(core: &ICoreWebView2) -> Option<String> {
    let mut uri = PWSTR::null();
    unsafe { core.Source(&mut uri).ok()? };
    Some(take_pwstr(uri))
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetKeyState(vkey: i32) -> i16;
}

#[cfg(windows)]
fn key_down(vk: i32) -> bool {
    unsafe { GetKeyState(vk) < 0 }
}

/// Browser shortcuts pressed while a page has keyboard focus. The page webview
/// would swallow them otherwise, so they are forwarded to the chrome.
#[cfg(windows)]
fn shortcut_for(vk: u32) -> Option<String> {
    let ctrl = key_down(0x11);
    let shift = key_down(0x10);
    let alt = key_down(0x12);
    let s = match (ctrl, shift, alt, vk) {
        (true, false, false, 0x54) => "new-tab",          // Ctrl+T
        (true, true, false, 0x54) => "reopen-tab",        // Ctrl+Shift+T
        (true, false, false, 0x57) => "close-tab",        // Ctrl+W
        (true, false, false, 0x73) => "close-tab",        // Ctrl+F4
        (true, false, false, 0x4C) => "focus-omnibox",    // Ctrl+L
        (false, false, true, 0x44) => "focus-omnibox",    // Alt+D
        (false, false, false, 0x75) => "focus-omnibox",   // F6
        (true, false, false, 0x09) => "next-tab",         // Ctrl+Tab
        (true, false, false, 0x22) => "next-tab",         // Ctrl+PgDn
        (true, true, false, 0x09) => "prev-tab",          // Ctrl+Shift+Tab
        (true, false, false, 0x21) => "prev-tab",         // Ctrl+PgUp
        (true, false, false, 0x46) => "find",             // Ctrl+F
        (false, false, false, 0x72) => "find-next",       // F3
        (false, true, false, 0x72) => "find-prev",        // Shift+F3
        (true, false, false, 0x48) => "history",          // Ctrl+H
        (true, false, false, 0x4B) => "palette",          // Ctrl+K
        (true, false, false, 0x4A) => "downloads",        // Ctrl+J
        (true, false, false, 0x42) => "bookmarks",        // Ctrl+B
        (true, false, false, 0x44) => "bookmark",         // Ctrl+D
        (true, false, false, 0xBC) => "settings",         // Ctrl+,
        (false, false, true, 0x24) => "home",             // Alt+Home
        (true, false, false, 0x31..=0x39) => {
            return Some(format!("tab-{}", vk - 0x30));     // Ctrl+1..9
        }
        _ => return None,
    };
    Some(s.to_string())
}

/// Wires the WebView2 events Tauri does not expose: real history state, SPA
/// URL changes, audio, HTML fullscreen and keyboard shortcuts.
/// Password manager: `otpw:` messages from the page script of a tab (or of
/// the side panel, id `dock`).
#[cfg(windows)]
fn attach_password_messages(app: &AppHandle, webview: &Webview, id: &str) {
    let app = app.clone();
    let id = id.to_string();
    let label = webview.label().to_string();
    let _ = webview.with_webview(move |pw| unsafe {
        let Ok(core) = pw.controller().CoreWebView2() else { return };
        let mut token = 0i64;
        let (a, i) = (app, id);
        let _ = core.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |sender, args| {
                let (Some(core), Some(args)) = (sender, args) else { return Ok(()) };
                let mut raw = PWSTR::null();
                if args.TryGetWebMessageAsString(&mut raw).is_err() {
                    return Ok(());
                }
                let msg = take_pwstr(raw);
                if msg == "otbg:" {
                    if let Ok(mut bg) = BG_CLICK.lock() {
                        *bg = Some((i.clone(), Instant::now()));
                    }
                    return Ok(());
                }
                if let Some(state) = msg.strip_prefix("otmedia:") {
                    if let Ok(state) = serde_json::from_str::<serde_json::Value>(state) {
                        let payload = serde_json::json!({ "id": i, "label": label, "state": state });
                        crate::mini::remember(&label, &payload);
                        let _ = a.emit_to("main", "media-state", payload.clone());
                        let _ = a.emit_to(crate::mini::MINI_LABEL, "media-state", payload);
                    }
                    return Ok(());
                }
                let Some(body) = msg.strip_prefix("otpw:") else { return Ok(()) };
                let mut src = PWSTR::null();
                if args.Source(&mut src).is_err() {
                    return Ok(());
                }
                let source = take_pwstr(src);
                if let Some(reply) = crate::passwords::on_page_message(&a, &i, &source, body) {
                    let wide: Vec<u16> = reply.encode_utf16().chain(std::iter::once(0)).collect();
                    let _ = core.PostWebMessageAsString(PCWSTR(wide.as_ptr()));
                }
                Ok(())
            })),
            &mut token,
        );
    });
}

#[cfg(windows)]
fn attach_native_events(app: &AppHandle, webview: &Webview, id: &str) {
    attach_password_messages(app, webview, id);
    let app = app.clone();
    let id = id.to_string();
    let label = webview.label().to_string();
    let _ = webview.with_webview(move |pw| unsafe {
        let controller = pw.controller();
        let Ok(core) = controller.CoreWebView2() else { return };
        let mut token = 0i64;
        crate::downloads::attach(&app, &core);
        crate::page_menu::attach(&app, &core, label.clone());

        // Page zoom (Ctrl + mouse wheel, Ctrl + plus/minus/0).
        let (a, i) = (app.clone(), id.clone());
        let _ = controller.add_ZoomFactorChanged(
            &ZoomFactorChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(c) = sender {
                    let mut z = 1.0f64;
                    if c.ZoomFactor(&mut z).is_ok() {
                        let _ = a.emit_to("main", "page-zoom", serde_json::json!({ "id": i, "zoom": z }));
                    }
                }
                Ok(())
            })),
            &mut token,
        );

        let (a, i) = (app.clone(), id.clone());
        let _ = core.add_HistoryChanged(
            &HistoryChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(core) = sender {
                    let (mut back, mut fwd) = (BOOL(0), BOOL(0));
                    let _ = core.CanGoBack(&mut back);
                    let _ = core.CanGoForward(&mut fwd);
                    let src = source_of(&core);
                    update_tab(&a, &i, |t| {
                        t.can_back = back.as_bool();
                        t.can_forward = fwd.as_bool();
                        if let Some(src) = src.filter(|s| is_web(s)) {
                            t.url = Some(src);
                        }
                        true
                    });
                }
                Ok(())
            })),
            &mut token,
        );

        let (a, i) = (app.clone(), id.clone());
        let _ = core.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(src) = sender.and_then(|c| source_of(&c)).filter(|s| is_web(s)) {
                    update_tab(&a, &i, |t| {
                        if t.url.as_deref() == Some(src.as_str()) {
                            return false;
                        }
                        t.url = Some(src);
                        true
                    });
                }
                Ok(())
            })),
            &mut token,
        );

        if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
            let (a, i) = (app.clone(), id.clone());
            let _ = core8.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
                    let playing = sender
                        .and_then(|c| c.cast::<ICoreWebView2_8>().ok())
                        .map(|c8| {
                            let mut v = BOOL(0);
                            let _ = c8.IsDocumentPlayingAudio(&mut v);
                            v.as_bool()
                        })
                        .unwrap_or(false);
                    update_tab(&a, &i, |t| {
                        if t.audible == playing {
                            return false;
                        }
                        t.audible = playing;
                        true
                    });
                    Ok(())
                })),
                &mut token,
            );
        }

        if let Ok(core15) = core.cast::<ICoreWebView2_15>() {
            let (a, i) = (app.clone(), id.clone());
            let _ = core15.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |sender, _| {
                    let icon = sender
                        .and_then(|c| c.cast::<ICoreWebView2_15>().ok())
                        .and_then(|c15| {
                            let mut uri = PWSTR::null();
                            c15.FaviconUri(&mut uri).ok()?;
                            Some(take_pwstr(uri))
                        })
                        .filter(|u| u.starts_with("https://") || u.starts_with("http://") || u.starts_with("data:image/"));
                    update_tab(&a, &i, |t| {
                        if t.favicon == icon {
                            return false;
                        }
                        t.favicon = icon;
                        true
                    });
                    Ok(())
                })),
                &mut token,
            );
        }

        let (a, i) = (app.clone(), id.clone());
        let _ = core.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(core) = sender {
                    let mut v = BOOL(0);
                    let _ = core.ContainsFullScreenElement(&mut v);
                    handle_fullscreen(&a, &i, v.as_bool());
                }
                Ok(())
            })),
            &mut token,
        );


        let a = app.clone();
        let _ = controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }
                let mut vk = 0u32;
                args.VirtualKey(&mut vk)?;
                if let Some(action) = shortcut_for(vk) {
                    args.SetHandled(true)?;
                    if matches!(action.as_str(), "new-tab" | "focus-omnibox" | "find" | "settings" | "home" | "palette") {
                        focus_chrome(&a);
                    }
                    let _ = a.emit_to("main", "shortcut", action);
                }
                Ok(())
            })),
            &mut token,
        );
    });
}

// ---------------------------------------------------------------------------
// Page events
// ---------------------------------------------------------------------------

fn handle_page_event(app: &AppHandle, id: &str, event: PageLoadEvent, url: &str) {
    if !is_web(url) {
        return;
    }
    let mut record: Option<(String, String)> = None;
    update_tab(app, id, |t| {
        t.url = Some(url.to_string());
        match event {
            PageLoadEvent::Started => {
                t.loading = true;
                if t.title.is_empty() || t.title == BLANK_TITLE {
                    t.title = pretty_host(url);
                }
            }
            PageLoadEvent::Finished => {
                t.loading = false;
                record = Some((url.to_string(), t.title.clone()));
            }
        }
        true
    });
    if record.is_some() {
        let view = app.state::<AppState>().ui.lock().ok().and_then(|u| u.tab(id).and_then(|t| t.webview.clone()));
        if let Some(w) = view {
            restore_volume(&w, id);
        }
    }
    if let Some((url, title)) = record {
        if !url.starts_with("chrome-extension://") {
            history::record(&app.state::<AppState>().history, &url, &title);
        }
    }
}

fn handle_title(app: &AppHandle, id: &str, title: &str) {
    let title = title.trim().to_string();
    if title.is_empty() {
        return;
    }
    let mut url = None;
    update_tab(app, id, |t| {
        if t.title == title {
            return false;
        }
        t.title = title.clone();
        url = t.url.clone();
        true
    });
    if let Some(url) = url {
        history::retitle(&app.state::<AppState>().history, &url, &title);
    }
}

fn handle_fullscreen(app: &AppHandle, id: &str, on: bool) {
    let state = app.state::<AppState>();
    let webview = {
        let Ok(mut ui) = state.ui.lock() else { return };
        if !ui.is_active(id) && on {
            return;
        }
        if ui.fullscreen == on {
            return;
        }
        ui.fullscreen = on;
        ui.active_tab().and_then(|t| t.webview.clone())
    };
    if let Some(window) = app.get_window("main") {
        let _ = window.set_fullscreen(on);
    }
    let _ = app.emit_to("main", "fullscreen-changed", on);
    if let Some(webview) = webview {
        place(app, &webview);
    }
    if let Some(dock) = state.ui.lock().ok().and_then(|ui| ui.dock.clone()) {
        if on {
            let _ = dock.hide();
        } else {
            let _ = dock.show();
        }
    }
}

fn exit_fullscreen(app: &AppHandle) {
    let id = {
        let state = app.state::<AppState>();
        let ui = state.ui.lock().ok();
        match ui {
            Some(ui) if ui.fullscreen => ui.active.clone(),
            _ => None,
        }
    };
    if let Some(id) = id {
        handle_fullscreen(app, &id, false);
    }
}

// ---------------------------------------------------------------------------
// Tab webviews
// ---------------------------------------------------------------------------

fn create_tab_webview(app: &AppHandle, id: &str, url: &str) -> Result<Webview, String> {
    let _ = APP.set(app.clone());
    let parsed = url::Url::parse(url).map_err(|_| "Некорректный адрес".to_string())?;
    let window = app
        .get_window("main")
        .ok_or_else(|| "Главное окно не найдено".to_string())?;

    let label = format!("tab-{}", LABELS.fetch_add(1, Ordering::Relaxed));
    let (load_app, title_app, popup_app) = (app.clone(), app.clone(), app.clone());
    let (load_id, title_id) = (id.to_string(), id.to_string());
    let opener_id = id.to_string();

    let builder = WebviewBuilder::<tauri::Wry>::new(label, WebviewUrl::External(parsed))
        .zoom_hotkeys_enabled(true)
        .ot_args()
        .enable_clipboard_access()
        .initialization_script(crate::passwords::PAGE_SCRIPT)
        .initialization_script(MEDIA_SCRIPT)
        .on_new_window(move |url, features| {
            if !matches!(url.scheme(), "http" | "https") {
                open_app_link(&url);
                return NewWindowResponse::Deny;
            }
            // Sized popups (OAuth sign-in, payment windows) need `window.opener`,
            // so they open as real popup windows. Everything else is a tab.
            if features.size().is_some() {
                return NewWindowResponse::Allow;
            }
            let app = popup_app.clone();
            let target = url.to_string();
            let background = BG_CLICK
                .lock()
                .ok()
                .and_then(|mut bg| bg.take())
                .is_some_and(|(tab, at)| tab == opener_id && at.elapsed() < Duration::from_millis(1500));
            let opener = opener_id.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let _ = if background { open_background_tab(&app, target, &opener) } else { open_tab(&app, Some(target), true) };
            });
            NewWindowResponse::Deny
        })
        .on_navigation(move |url| match url.scheme() {
            "http" | "https" | "about" | "blob" | "data" | "chrome-extension" | "file" => true,
            _ => {
                open_app_link(url);
                false
            }
        })
        .on_page_load(move |_webview, payload| {
            handle_page_event(&load_app, &load_id, payload.event(), payload.url().as_str());
        })
        .on_document_title_changed(move |_webview, title| {
            handle_title(&title_app, &title_id, &title);
        });
    #[cfg(not(windows))]
    let builder = with_downloads(builder, app);

    let (top, left, fullscreen) = layout(app);
    let (x, y, w, h) = content_rect(app, top, left, fullscreen);
    let webview = window
        .add_child(builder, LogicalPosition::new(x, y), LogicalSize::new(w, h))
        .map_err(|e| format!("Не удалось открыть страницу: {e}"))?;
    attach_native_events(app, &webview, id);
    Ok(webview)
}

/// Makes the native views match the state: shows the active tab's page (and
/// creates it when the tab is asleep), hides every other page.
fn sync_views(app: &AppHandle, focus_page: bool) -> Result<(), String> {
    let _guard = VIEWS.lock().map_err(err_state)?;
    let state = app.state::<AppState>();

    let (to_hide, show, create) = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        let overlay = ui.overlay;
        let active = ui.active.clone();
        let mut to_hide = Vec::new();
        let mut show = None;
        let mut create = None;
        for tab in ui.tabs.iter_mut() {
            let is_active = active.as_deref() == Some(tab.id.as_str());
            if is_active {
                tab.last_active = Instant::now();
            }
            let wanted = is_active && tab.shows_web() && !overlay;
            match (&tab.webview, wanted) {
                (Some(w), true) => {
                    tab.suspended = false;
                    show = Some((w.clone(), tab.visible));
                    tab.visible = true;
                }
                (None, true) => create = Some((tab.id.clone(), tab.url.clone().unwrap_or_default())),
                (Some(w), false) => {
                    if tab.visible {
                        to_hide.push(w.clone());
                    }
                    tab.visible = false;
                }
                (None, false) => {}
            }
        }
        (to_hide, show, create)
    };

    for w in &to_hide {
        let _ = w.hide();
        set_low_memory(w, true);
    }

    if let Some((id, url)) = create {
        let webview = create_tab_webview(app, &id, &url)?;
        let mut ui = state.ui.lock().map_err(err_state)?;
        let still_wanted = ui.is_active(&id) && !ui.overlay;
        match ui.tab_mut(&id) {
            Some(tab) if tab.webview.is_none() => {
                if tab.muted {
                    set_muted(&webview, true);
                }
                tab.webview = Some(webview.clone());
                tab.suspended = false;
                tab.visible = still_wanted;
                drop(ui);
                if still_wanted {
                    if focus_page {
                        let _ = webview.set_focus();
                    }
                } else {
                    let _ = webview.hide();
                }
            }
            _ => {
                drop(ui);
                let _ = webview.close();
            }
        }
    } else if let Some((webview, was_visible)) = show {
        place(app, &webview);
        if !was_visible {
            set_low_memory(&webview, false);
            let _ = webview.show();
        }
        if focus_page {
            let _ = webview.set_focus();
        }
    }

    enforce_live_limit(app);
    Ok(())
}

/// Unloads the least recently used hidden pages above `MAX_LIVE_TABS`.
/// Caller holds `VIEWS`.
fn enforce_live_limit(app: &AppHandle) {
    let state = app.state::<AppState>();
    let victims: Vec<Webview> = {
        let Ok(mut ui) = state.ui.lock() else { return };
        let active = ui.active.clone();
        let live = ui.tabs.iter().filter(|t| t.webview.is_some()).count();
        if live <= MAX_LIVE_TABS {
            return;
        }
        let mut candidates: Vec<(Instant, String)> = ui
            .tabs
            .iter()
            .filter(|t| t.webview.is_some() && Some(&t.id) != active.as_ref() && !t.audible)
            .map(|t| (t.last_active, t.id.clone()))
            .collect();
        candidates.sort();
        let excess = live - MAX_LIVE_TABS;
        candidates
            .into_iter()
            .take(excess)
            .filter_map(|(_, id)| ui.tab_mut(&id).and_then(unload_tab))
            .collect()
    };
    for w in victims {
        let _ = w.close();
    }
}

fn unload_tab(tab: &mut Tab) -> Option<Webview> {
    let w = tab.webview.take()?;
    tab.suspended = false;
    tab.visible = false;
    tab.loading = false;
    tab.can_back = false;
    tab.can_forward = false;
    tab.audible = false;
    Some(w)
}

/// Background housekeeping: suspends and unloads long hidden tabs and saves
/// the session.
pub fn start_housekeeping(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(20));
        let Ok(_guard) = VIEWS.lock() else { continue };
        let state = app.state::<AppState>();
        let (suspend, unload) = {
            let Ok(mut ui) = state.ui.lock() else { continue };
            let active = ui.active.clone();
            let mut suspend = Vec::new();
            let mut unload = Vec::new();
            for tab in ui.tabs.iter_mut() {
                // Sites with hotkeys (Discord push-to-talk, music) never sleep.
                let has_binds = tab.url.as_deref().is_some_and(crate::hotkeys::url_has_binds);
                if Some(&tab.id) == active.as_ref() || tab.audible || tab.webview.is_none() || has_binds {
                    continue;
                }
                let idle = tab.last_active.elapsed();
                if idle >= UNLOAD_AFTER {
                    unload.extend(unload_tab(tab));
                } else if idle >= SUSPEND_AFTER && !tab.suspended {
                    tab.suspended = true;
                    suspend.extend(tab.webview.clone());
                }
            }
            (suspend, unload)
        };
        for w in &suspend {
            try_suspend(w);
        }
        for w in unload {
            let _ = w.close();
        }
        if !suspend.is_empty() {
            emit_state(&app);
        }
        drop(_guard);
        persist_session(&app);
    });
}

fn active_webview(app: &AppHandle) -> Option<Webview> {
    let state = app.state::<AppState>();
    let ui = state.ui.lock().ok()?;
    ui.active_tab().filter(|t| t.shows_web()).and_then(|t| t.webview.clone())
}

// ---------------------------------------------------------------------------
// Session persistence
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct SessionFile {
    version: u32,
    active: usize,
    tabs: Vec<SessionTab>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct SessionTab {
    url: Option<String>,
    title: String,
    favicon: Option<String>,
    pinned: bool,
}

pub fn persist_session(app: &AppHandle) {
    let state = app.state::<AppState>();
    let restore = state.config.lock().map(|c| c.restore_session).unwrap_or(false);
    if !restore {
        return;
    }
    let session = {
        let Ok(ui) = state.ui.lock() else { return };
        if ui.tabs.is_empty() {
            return;
        }
        let active = ui
            .active
            .as_ref()
            .and_then(|id| ui.tabs.iter().position(|t| &t.id == id))
            .unwrap_or(0);
        SessionFile {
            version: 2,
            active,
            tabs: ui
                .tabs
                .iter()
                .map(|t| SessionTab {
                    url: t.url.clone(),
                    title: if t.url.is_some() { t.title.clone() } else { String::new() },
                    favicon: t.favicon.clone().filter(|f| f.len() < 2048),
                    pinned: t.pinned,
                })
                .collect(),
        }
    };
    if let Ok(raw) = serde_json::to_vec_pretty(&session) {
        let tmp = state.dir.join("session.json.tmp");
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(&tmp, state.dir.join("session.json"));
        }
    }
}

fn load_session(dir: &std::path::Path) -> Option<SessionFile> {
    let raw = std::fs::read_to_string(dir.join("session.json")).ok()?;
    let session: SessionFile = serde_json::from_str(&raw).ok()?;
    if session.tabs.is_empty() {
        return None;
    }
    Some(session)
}

fn restore_into(ui: &mut Ui, session: SessionFile) {
    for item in session.tabs.into_iter().take(MAX_TABS) {
        let valid = item
            .url
            .as_deref()
            .and_then(|u| url::Url::parse(u).ok())
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .map(|u| u.to_string());
        // Tabs are restored asleep: only the selected one loads.
        let mut tab = match valid {
            Some(url) => Tab::open(new_id(), url),
            None => Tab::blank(new_id()),
        };
        tab.loading = false;
        if tab.url.is_some() && !item.title.trim().is_empty() {
            tab.title = item.title;
        }
        if tab.url.is_some() {
            tab.favicon = item.favicon.filter(|f| f.starts_with("https://") || f.starts_with("http://"));
            tab.pinned = item.pinned;
        }
        ui.tabs.push(tab);
    }
    if ui.tabs.is_empty() {
        let tab = Tab::blank(new_id());
        ui.active = Some(tab.id.clone());
        ui.tabs.push(tab);
        return;
    }
    let index = session.active.min(ui.tabs.len() - 1);
    ui.active = Some(ui.tabs[index].id.clone());
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command(async)]
pub fn init(app: AppHandle) -> Result<InitPayload, String> {
    let state = app.state::<AppState>();
    {
        let launch = crate::default_browser::take_launch_urls();
        let mut ui = state.ui.lock().map_err(err_state)?;
        if ui.tabs.is_empty() {
            let restore = state.config.lock().map(|c| c.restore_session).unwrap_or(false);
            match restore.then(|| load_session(&state.dir)).flatten() {
                Some(session) => restore_into(&mut ui, session),
                None if !launch.is_empty() => {}
                None => {
                    let tab = Tab::blank(new_id());
                    ui.active = Some(tab.id.clone());
                    ui.tabs.push(tab);
                }
            }
        }
        // Links Windows handed us ("open with Otterium", default browser).
        for url in launch {
            if ui.tabs.len() >= MAX_TABS {
                break;
            }
            let tab = Tab::open(new_id(), url);
            ui.active = Some(tab.id.clone());
            ui.tabs.push(tab);
        }
        if ui.tabs.is_empty() {
            let tab = Tab::blank(new_id());
            ui.active = Some(tab.id.clone());
            ui.tabs.push(tab);
        }
    }
    let _ = sync_views(&app, false);

    let (snap, config) = {
        let ui = state.ui.lock().map_err(err_state)?;
        let config = state.config.lock().map_err(err_state)?.clone();
        (snapshot(&ui), config)
    };
    Ok(InitPayload {
        config,
        tabs: snap.0.tabs,
        active_id: snap.0.active_id,
        nav: snap.1,
        version: app.package_info().version.to_string(),
    })
}

/// Opens a tab. `next_to_active` places it right of the current tab (links
/// opened from a page), otherwise it goes to the end (Ctrl+T, "+").
pub(crate) fn open_tab(app: &AppHandle, url: Option<String>, next_to_active: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let target = match url {
        Some(raw) if !raw.trim().is_empty() => match crate::default_browser::local_file_url(&raw).filter(|_| raw.starts_with("file:///")) {
            // A page, PDF or picture opened from Explorer.
            Some(file) => Some(file),
            None => {
                let config = state.config.lock().map_err(err_state)?.clone();
                Some(resolve_input(&raw, &config)?)
            }
        },
        _ => None,
    };
    let leaving_fullscreen = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        if ui.tabs.len() >= MAX_TABS {
            return Err("Достигнут лимит вкладок".into());
        }
        let mut tab = Tab::blank(new_id());
        match target.as_deref() {
            Some(SETTINGS_URL) => tab.internal = Some(SETTINGS_URL.into()),
            Some(url) => tab = Tab::open(tab.id, url.to_string()),
            None => {}
        }
        let index = if next_to_active {
            ui.active
                .as_ref()
                .and_then(|id| ui.tabs.iter().position(|t| &t.id == id))
                .map(|i| i + 1)
                .unwrap_or(ui.tabs.len())
        } else {
            ui.tabs.len()
        };
        // New tabs never go in between the pinned ones.
        let index = index.max(pinned_count(&ui));
        if let Some(prev) = ui.active_tab_mut() {
            prev.last_active = Instant::now();
        }
        ui.active = Some(tab.id.clone());
        ui.tabs.insert(index, tab);
        ui.overlay = false;
        ui.fullscreen
    };
    if leaving_fullscreen {
        exit_fullscreen(app);
    }
    emit_state(app);
    let web = target.as_deref().is_some_and(is_web);
    if !web {
        focus_chrome(app);
    }
    sync_views(app, web)?;
    persist_session(app);
    if target.is_none() {
        focus_chrome(app);
        let _ = app.emit_to("main", "focus-omnibox", ());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn new_tab(app: AppHandle, url: Option<String>) -> Result<(), String> {
    open_tab(&app, url, false)
}

#[tauri::command(async)]
pub fn select_tab(app: AppHandle, id: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (blank, fullscreen) = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        if ui.is_active(&id) {
            return Ok(());
        }
        let blank = ui.tab(&id).ok_or_else(|| "Вкладка не найдена".to_string())?.url.is_none();
        if let Some(prev) = ui.active_tab_mut() {
            prev.last_active = Instant::now();
        }
        // Switching tabs ends the row of links opened from one page.
        for t in ui.tabs.iter_mut() {
            t.opener = None;
        }
        ui.active = Some(id);
        ui.overlay = false;
        (blank, ui.fullscreen)
    };
    if fullscreen {
        exit_fullscreen(&app);
    }
    emit_state(&app);
    sync_views(&app, false)?;
    persist_session(&app);
    if blank {
        focus_chrome(&app);
        let _ = app.emit_to("main", "focus-omnibox", ());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn close_tab(app: AppHandle, id: String, force: Option<bool>) -> Result<(), String> {
    let state = app.state::<AppState>();
    // A pinned tab is closed only on purpose (its menu), not by Ctrl+W or
    // a middle click.
    if !force.unwrap_or(false) && state.ui.lock().map_err(err_state)?.tab(&id).is_some_and(|t| t.pinned) {
        return Ok(());
    }
    let (removed_view, fullscreen, now_blank) = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        let index = ui
            .tabs
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| "Вкладка не найдена".to_string())?;
        let was_active = ui.is_active(&id);
        let mut removed = ui.tabs.remove(index);
        if let Some(url) = removed.url.clone() {
            ui.closed.retain(|c| c.url != url);
            ui.closed.push(crate::state::ClosedTab { url, title: removed.title.clone(), favicon: removed.favicon.clone() });
            if ui.closed.len() > MAX_CLOSED {
                ui.closed.remove(0);
            }
        }
        if ui.tabs.is_empty() {
            let tab = Tab::blank(new_id());
            ui.active = Some(tab.id.clone());
            ui.tabs.push(tab);
        } else if was_active {
            // Like Firefox: select the tab to the right, or the last one.
            let next = index.min(ui.tabs.len() - 1);
            ui.active = Some(ui.tabs[next].id.clone());
        }
        let now_blank = was_active && ui.active_tab().is_some_and(|t| t.url.is_none());
        (removed.webview.take(), was_active && ui.fullscreen, now_blank)
    };
    if let Some(w) = removed_view {
        let _ = w.hide();
        let _ = w.close();
    }
    if fullscreen {
        exit_fullscreen(&app);
    }
    emit_state(&app);
    sync_views(&app, false)?;
    persist_session(&app);
    if now_blank {
        focus_chrome(&app);
        let _ = app.emit_to("main", "focus-omnibox", ());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn navigate(app: AppHandle, input: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let config = state.config.lock().map_err(err_state)?.clone();
    let target = resolve_input(&input, &config)?;

    let existing = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        ui.overlay = false;
        let tab = ui.active_tab_mut().ok_or_else(|| "Нет активной вкладки".to_string())?;
        if target == SETTINGS_URL {
            tab.internal = Some(SETTINGS_URL.into());
            None
        } else {
            tab.internal = None;
            tab.url = Some(target.clone());
            tab.title = pretty_host(&target);
            tab.loading = true;
            tab.webview.clone()
        }
    };
    emit_state(&app);
    if let Some(webview) = existing {
        let parsed = url::Url::parse(&target).map_err(|_| "Некорректный адрес".to_string())?;
        webview.navigate(parsed).map_err(|e| e.to_string())?;
    }
    if target == SETTINGS_URL {
        focus_chrome(&app);
    }
    let r = sync_views(&app, target != SETTINGS_URL);
    persist_session(&app);
    r
}

fn step_history(app: &AppHandle, forward: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (leave_internal, webview) = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        let tab = ui.active_tab_mut().ok_or_else(|| "Нет активной вкладки".to_string())?;
        if tab.internal.is_some() {
            if forward || tab.url.is_none() {
                return Ok(());
            }
            tab.internal = None;
            (true, None)
        } else {
            (false, tab.webview.clone())
        }
    };
    if leave_internal {
        emit_state(app);
        return sync_views(app, true);
    }
    if let Some(webview) = webview {
        #[cfg(windows)]
        with_core(&webview, move |core| unsafe {
            let _ = if forward { core.GoForward() } else { core.GoBack() };
        });
        #[cfg(not(windows))]
        let _ = webview.eval(if forward { "history.forward()" } else { "history.back()" });
    }
    Ok(())
}

#[tauri::command(async)]
pub fn go_back(app: AppHandle) -> Result<(), String> {
    step_history(&app, false)
}

#[tauri::command(async)]
pub fn go_forward(app: AppHandle) -> Result<(), String> {
    step_history(&app, true)
}

#[tauri::command(async)]
pub fn reload(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let webview = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        let Some(tab) = ui.active_tab_mut() else { return Ok(()) };
        if !tab.shows_web() {
            return Ok(());
        }
        tab.loading = true;
        tab.webview.clone()
    };
    emit_state(&app);
    match webview {
        Some(webview) => webview.reload().map_err(|e| e.to_string()),
        None => sync_views(&app, true),
    }
}

#[tauri::command(async)]
pub fn stop_loading(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let webview = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        let Some(tab) = ui.active_tab_mut() else { return Ok(()) };
        tab.loading = false;
        tab.webview.clone()
    };
    if let Some(webview) = webview {
        #[cfg(windows)]
        with_core(&webview, |core| unsafe {
            let _ = core.Stop();
        });
        #[cfg(not(windows))]
        let _ = webview.eval("window.stop()");
    }
    emit_state(&app);
    Ok(())
}

/// Home shows the start page in the current tab; Back returns to the page.
#[tauri::command(async)]
pub fn go_home(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    {
        let mut ui = state.ui.lock().map_err(err_state)?;
        ui.overlay = false;
        let tab = ui.active_tab_mut().ok_or_else(|| "Нет активной вкладки".to_string())?;
        if tab.url.is_some() {
            tab.internal = Some(HOME_URL.into());
        } else {
            tab.internal = None;
        }
    }
    exit_fullscreen(&app);
    emit_state(&app);
    focus_chrome(&app);
    sync_views(&app, false)?;
    let _ = app.emit_to("main", "focus-omnibox", ());
    Ok(())
}

#[tauri::command(async)]
pub fn reopen_tab(app: AppHandle) -> Result<(), String> {
    let closed = {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        ui.closed.pop()
    };
    match closed {
        Some(c) => open_tab(&app, Some(c.url), false),
        None => Ok(()),
    }
}

/// The last wheel/Ctrl+click on a link: (tab id, when).
static BG_CLICK: std::sync::Mutex<Option<(String, Instant)>> = std::sync::Mutex::new(None);

/// A link opened in the background (wheel click, Ctrl+click): the tab goes
/// after the opener and after the tabs already opened from it, and stays
/// asleep until it is selected, so a row of opened links costs no memory.
pub(crate) fn open_background_tab(app: &AppHandle, url: String, opener: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let target = {
        let config = state.config.lock().map_err(err_state)?.clone();
        resolve_input(&url, &config)?
    };
    if !is_web(&target) {
        return open_tab(app, Some(target), true);
    }
    {
        let mut ui = state.ui.lock().map_err(err_state)?;
        if ui.tabs.len() >= MAX_TABS {
            return Err("Достигнут лимит вкладок".into());
        }
        let Some(mut at) = ui.tabs.iter().position(|t| t.id == opener) else {
            drop(ui);
            return open_tab(app, Some(target), true);
        };
        at += 1;
        while at < ui.tabs.len() && ui.tabs[at].opener.as_deref() == Some(opener) {
            at += 1;
        }
        let at = at.max(pinned_count(&ui));
        let mut tab = Tab::open(new_id(), target);
        tab.loading = false;
        tab.opener = Some(opener.to_string());
        ui.tabs.insert(at, tab);
    }
    emit_state(app);
    persist_session(app);
    Ok(())
}

fn pinned_count(ui: &Ui) -> usize {
    ui.tabs.iter().take_while(|t| t.pinned).count()
}

/// Recently closed tabs, newest first.
#[tauri::command(async)]
pub fn closed_tabs(app: AppHandle) -> Vec<crate::state::ClosedTab> {
    let state = app.state::<AppState>();
    state.ui.lock().map(|ui| ui.closed.iter().rev().cloned().collect()).unwrap_or_default()
}

/// Reopens one tab from the list (`index` in `closed_tabs` order).
#[tauri::command(async)]
pub fn reopen_closed(app: AppHandle, index: usize) -> Result<(), String> {
    let c = {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        let n = ui.closed.len();
        if index >= n {
            return Ok(());
        }
        ui.closed.remove(n - 1 - index)
    };
    open_tab(&app, Some(c.url), false)
}

/// A new empty tab right after tab `id`.
#[tauri::command(async)]
pub fn new_tab_after(app: AppHandle, id: String) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        if ui.tab(&id).is_some() {
            ui.active = Some(id);
        }
    }
    open_tab(&app, None, true)
}

/// Reloads one tab (its menu, the auto-reload timer), selected or not.
#[tauri::command(async)]
pub fn reload_tab(app: AppHandle, id: String) -> Result<(), String> {
    let view = app.state::<AppState>().ui.lock().map_err(err_state)?.tab(&id).and_then(|t| t.webview.clone());
    if let Some(w) = view {
        w.reload().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A copy of the tab right next to it.
#[tauri::command(async)]
pub fn duplicate_tab(app: AppHandle, id: String) -> Result<(), String> {
    let url = {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        let url = ui.tab(&id).and_then(|t| t.url.clone()).ok_or("Нечего дублировать")?;
        ui.active = Some(id);
        url
    };
    open_tab(&app, Some(url), true)
}

/// Closes several tabs at once (close others, to the right, duplicates).
/// Pinned tabs are left alone.
#[tauri::command(async)]
pub fn close_tabs(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    for id in ids {
        let _ = close_tab(app.clone(), id, None);
    }
    Ok(())
}

/// Pins or unpins a tab: pinned tabs stand first.
#[tauri::command(async)]
pub fn pin_tab(app: AppHandle, id: String, on: bool) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        let i = ui.tabs.iter().position(|t| t.id == id).ok_or("Вкладка не найдена")?;
        if ui.tabs[i].pinned == on || ui.tabs[i].url.is_none() && on {
            return Ok(());
        }
        let mut tab = ui.tabs.remove(i);
        tab.pinned = on;
        let at = pinned_count(&ui);
        ui.tabs.insert(at, tab);
    }
    emit_state(&app);
    persist_session(&app);
    Ok(())
}

/// Moves a tab to `index` (dragging in the tab strip). Pinned tabs stay
/// among the pinned ones, others after them.
#[tauri::command(async)]
pub fn move_tab(app: AppHandle, id: String, index: usize) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        let i = ui.tabs.iter().position(|t| t.id == id).ok_or("Вкладка не найдена")?;
        let tab = ui.tabs.remove(i);
        let pinned = pinned_count(&ui);
        let index = if tab.pinned { index.min(pinned) } else { index.clamp(pinned, ui.tabs.len()) };
        ui.tabs.insert(index, tab);
    }
    emit_state(&app);
    persist_session(&app);
    Ok(())
}

/// Reader mode of the active page: only the text, in a calm layout.
#[tauri::command(async)]
pub fn reader_mode(app: AppHandle) -> Result<(), String> {
    let webview = active_webview(&app).ok_or("Откройте страницу со статьёй")?;
    webview.eval(include_str!("reader_page.js")).map_err(|e| e.to_string())
}

/// Opens `url` in a new tab right after the current one.
#[tauri::command(async)]
pub fn open_next(app: AppHandle, url: String, background: Option<bool>) -> Result<(), String> {
    if background.unwrap_or(false) {
        let active = app.state::<AppState>().ui.lock().map_err(err_state)?.active.clone();
        if let Some(id) = active {
            return open_background_tab(&app, url, &id);
        }
    }
    open_tab(&app, Some(url), true)
}

#[tauri::command(async)]
pub fn eval_js(app: AppHandle, js: String) -> Result<(), String> {
    if let Some(webview) = active_webview(&app) {
        let _ = webview.eval(&js);
    }
    Ok(())
}

#[tauri::command(async)]
pub fn toggle_tab_mute(app: AppHandle, id: String) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let (muted, webview) = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        let tab = ui.tab_mut(&id).ok_or("Вкладка не найдена")?;
        tab.muted = !tab.muted;
        (tab.muted, tab.webview.clone())
    };
    if let Some(webview) = webview {
        set_muted(&webview, muted);
    }
    emit_state(&app);
    Ok(muted)
}

#[tauri::command(async)]
pub fn open_external(_app: AppHandle, url: String) -> Result<(), String> {
    let parsed = url::Url::parse(&url).map_err(|_| "Некорректный адрес".to_string())?;
    if matches!(parsed.scheme(), "http" | "https" | "mailto") {
        let _ = open::that(parsed.as_str());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn print_page(app: AppHandle) -> Result<(), String> {
    if let Some(webview) = active_webview(&app) {
        let _ = webview.print();
    }
    Ok(())
}

#[tauri::command(async)]
pub fn find_in_page(app: AppHandle, query: String, backwards: bool) -> Result<(), String> {
    if let Some(webview) = active_webview(&app) {
        let js = format!(
            "(function(){{try{{return window.find({},false,{},true,false,false,false)}}catch(e){{return false}}}})()",
            serde_json::to_string(&query).unwrap_or_default(),
            backwards
        );
        let _ = webview.eval(&js);
    }
    Ok(())
}

/// Size of the browser's own interface (1.0 = 100%). Sizes from the
/// interface pages come in CSS pixels, which are this many window pixels.
static UI_ZOOM: AtomicU64 = AtomicU64::new(0x3FF0_0000_0000_0000);

pub(crate) fn ui_zoom() -> f64 {
    f64::from_bits(UI_ZOOM.load(Ordering::Relaxed))
}

#[tauri::command(async)]
pub fn set_ui_zoom(app: AppHandle, zoom: f64) -> Result<f64, String> {
    let zoom = (zoom * 100.0).round().clamp(50.0, 500.0) / 100.0;
    UI_ZOOM.store(zoom.to_bits(), Ordering::Relaxed);
    for label in ["main", MENU_LABEL] {
        if let Some(w) = app.get_webview(label) {
            let _ = w.set_zoom(zoom);
        }
    }
    Ok(zoom)
}

fn reposition(app: &AppHandle) {
    if let Some(webview) = active_webview(app) {
        place(app, &webview);
    }
    reposition_dock(app);
}

#[tauri::command(async)]
pub fn set_chrome_height(app: AppHandle, height: f64) -> Result<(), String> {
    let height = (height * ui_zoom()).clamp(0.0, 3000.0);
    {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        if (ui.chrome_height - height).abs() < 0.4 {
            return Ok(());
        }
        ui.chrome_height = height;
    }
    reposition(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn set_sidebar_width(app: AppHandle, width: f64) -> Result<(), String> {
    let width = (width * ui_zoom()).clamp(0.0, 6000.0);
    {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        if (ui.sidebar_width - width).abs() < 0.4 {
            return Ok(());
        }
        ui.sidebar_width = width;
    }
    reposition(&app);
    Ok(())
}

/// A chrome modal is shown above the page area: native pages are hidden
/// while it is open, because they are always drawn above the chrome.
#[tauri::command(async)]
pub fn set_overlay(app: AppHandle, open: bool) -> Result<(), String> {
    let dock = {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        ui.overlay = open;
        ui.dock.clone().filter(|_| !ui.dock_hidden)
    };
    if let Some(dock) = dock {
        let _ = if open { dock.hide() } else { dock.show() };
    }
    if open {
        focus_chrome(&app);
    }
    sync_views(&app, false)
}

#[tauri::command(async)]
pub fn set_content_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    set_overlay(app, !visible)
}

pub fn resize_content(app: &AppHandle) {
    reposition(app);
}

/// Clears cookies, cache and site data of the whole profile and waits until
/// WebView2 reports it is done.
#[tauri::command(async)]
pub fn clear_browsing_data(app: AppHandle) -> Result<(), String> {
    let main = app.get_webview("main").ok_or("Главное окно не найдено")?;
    #[cfg(not(windows))]
    {
        return main.clear_all_browsing_data().map_err(|e| e.to_string());
    }
    #[cfg(windows)]
    {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let _ = main.with_webview(move |pw| unsafe {
        let done = tx.clone();
        let started = pw
            .controller()
            .CoreWebView2()
            .and_then(|c| c.cast::<ICoreWebView2_13>())
            .and_then(|c| c.Profile())
            .and_then(|p| p.cast::<ICoreWebView2Profile2>())
            .and_then(|p| {
                p.ClearBrowsingDataAll(&webview2_com::ClearBrowsingDataCompletedHandler::create(
                    Box::new(move |_| {
                        let _ = done.send(());
                        Ok(())
                    }),
                ))
            });
        if started.is_err() {
            let _ = tx.send(());
        }
    });
    let _ = rx.recv_timeout(Duration::from_secs(20));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Sound of pages: volume of each tab and panel site, the bottom player
// ---------------------------------------------------------------------------

const MEDIA_SCRIPT: &str = include_str!("media_page.js");

/// Volume of a tab (by tab id) or of a panel view (by view label), 0..1.
static VOLUMES: Mutex<Option<std::collections::HashMap<String, f64>>> = Mutex::new(None);

fn volume_of(key: &str) -> f64 {
    VOLUMES.lock().ok().and_then(|v| v.as_ref().and_then(|m| m.get(key).copied())).unwrap_or(1.0)
}

fn set_volume_js(webview: &Webview, volume: f64) {
    let _ = webview.eval(format!("window.__otMedia && window.__otMedia.setVolume({volume})"));
}

fn restore_volume(webview: &Webview, key: &str) {
    let v = volume_of(key);
    if (v - 1.0).abs() > 0.001 {
        set_volume_js(webview, v);
    }
}

/// `tab:<id>`, `dock` (the panel) or `player` (the bottom player): its view
/// and the key its volume is kept under.
fn media_target(app: &AppHandle, target: &str) -> Option<(Webview, String)> {
    let state = app.state::<AppState>();
    let ui = state.ui.lock().ok()?;
    if let Some(id) = target.strip_prefix("tab:") {
        let w = ui.tab(id)?.webview.clone()?;
        return Some((w, id.to_string()));
    }
    if let Some(label) = target.strip_prefix("label:") {
        drop(ui);
        let w = app.get_webview(label)?;
        return Some((w, label.to_string()));
    }
    let w = match target {
        "dock" => ui.dock.clone()?,
        "player" => ui.player.as_ref()?.1.clone(),
        _ => return None,
    };
    let label = w.label().to_string();
    Some((w, label))
}

#[tauri::command(async)]
pub fn set_media_volume(app: AppHandle, target: String, volume: f64) -> Result<f64, String> {
    let volume = volume.clamp(0.0, 1.0);
    let key = match media_target(&app, &target) {
        Some((w, key)) => {
            set_volume_js(&w, volume);
            key
        }
        None => target.strip_prefix("tab:").ok_or("Нет страницы")?.to_string(),
    };
    if let Ok(mut v) = VOLUMES.lock() {
        v.get_or_insert_with(Default::default).insert(key, volume);
    }
    Ok(volume)
}

#[tauri::command(async)]
pub fn get_media_volume(app: AppHandle, target: String) -> f64 {
    match media_target(&app, &target) {
        Some((_, key)) => volume_of(&key),
        None => target.strip_prefix("tab:").map(volume_of).unwrap_or(1.0),
    }
}

/// Play, pause, toggle, nexttrack, previoustrack or seek (to `time` seconds).
#[tauri::command(async)]
pub fn media_action(app: AppHandle, target: String, action: String, time: Option<f64>) -> Result<(), String> {
    if !matches!(action.as_str(), "play" | "pause" | "toggle" | "nexttrack" | "previoustrack" | "seek") {
        return Err("Неизвестное действие".into());
    }
    let (w, _) = media_target(&app, &target).ok_or("Нет страницы")?;
    let t = time.unwrap_or(0.0).max(0.0);
    w.eval(format!("window.__otMedia && window.__otMedia.act('{action}', {t})")).map_err(|e| e.to_string())
}

/// The panel closes but its site keeps playing in the bottom player.
#[tauri::command(async)]
pub fn park_dock_player(app: AppHandle) -> Result<Option<String>, String> {
    let _guard = VIEWS.lock().map_err(err_state)?;
    let (old, label) = {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        let (Some(view), Some(url)) = (ui.dock.take(), ui.dock_url.take()) else { return Ok(None) };
        ui.dock_bounds = None;
        ui.dock_hidden = false;
        let label = view.label().to_string();
        let _ = view.hide();
        (ui.player.replace((url, view)), label)
    };
    if let Some((_, w)) = old {
        let _ = w.close();
    }
    let _ = app.emit_to("main", "player-changed", ());
    Ok(Some(label))
}

/// Stops the bottom player (its page is unloaded).
#[tauri::command(async)]
pub fn close_player(app: AppHandle) -> Result<(), String> {
    let old = app.state::<AppState>().ui.lock().map_err(err_state)?.player.take();
    if let Some((_, w)) = old {
        let _ = w.hide();
        let _ = w.close();
    }
    let _ = app.emit_to("main", "player-changed", ());
    Ok(())
}

/// The panel view (`dock`) or bottom player view (`player`): label and site.
pub(crate) fn media_source(app: &AppHandle, target: &str) -> Option<(String, String)> {
    let state = app.state::<AppState>();
    let ui = state.ui.lock().ok()?;
    match target {
        "dock" => Some((ui.dock.as_ref()?.label().to_string(), ui.dock_url.clone()?)),
        "player" => ui.player.as_ref().map(|(u, w)| (w.label().to_string(), u.clone())),
        _ => None,
    }
}

#[derive(Serialize)]
pub struct PlayerInfo {
    url: String,
    label: String,
}

#[tauri::command(async)]
pub fn player_info(app: AppHandle) -> Option<PlayerInfo> {
    let state = app.state::<AppState>();
    let ui = state.ui.lock().ok()?;
    ui.player.as_ref().map(|(url, w)| PlayerInfo { url: url.clone(), label: w.label().to_string() })
}

/// Room for the bottom player bar under the pages.
#[tauri::command(async)]
pub fn set_bottom_inset(app: AppHandle, height: f64) -> Result<(), String> {
    let height = (height * ui_zoom()).clamp(0.0, 2000.0);
    {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        if (ui.bottom_inset - height).abs() < 0.4 {
            return Ok(());
        }
        ui.bottom_inset = height;
    }
    reposition(&app);
    Ok(())
}

/// Zoom of a tab's page (0.3 = 30% .. 5 = 500%).
#[tauri::command(async)]
pub fn set_page_zoom(app: AppHandle, id: String, zoom: f64) -> Result<(), String> {
    let zoom = zoom.clamp(0.3, 5.0);
    let w = app.state::<AppState>().ui.lock().map_err(err_state)?.tab(&id).and_then(|t| t.webview.clone()).ok_or("Нет страницы")?;
    w.set_zoom(zoom).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Phone mode of the panel: sites get a phone browser's identity
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn engine_version() -> String {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| unsafe {
        let mut raw = PWSTR::null();
        if GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut raw).is_ok() && !raw.is_null() {
            let v = take_pwstr(raw);
            let v = v.split_whitespace().next().unwrap_or("").to_string();
            if v.split('.').next().is_some_and(|m| m.parse::<u32>().is_ok()) {
                return v;
            }
        }
        "131.0.0.0".to_string()
    })
    .clone()
}

fn mobile_ua() -> String {
    let major = engine_version().split('.').next().unwrap_or("131").to_string();
    format!("Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Mobile Safari/537.36")
}

/// Switches a panel view between the phone and the computer identity.
fn set_mobile(webview: &Webview, on: bool) {
    let params = if on {
        let full = engine_version();
        let major = full.split('.').next().unwrap_or("131").to_string();
        serde_json::json!({
            "userAgent": mobile_ua(),
            "platform": "Linux armv8l",
            "userAgentMetadata": {
                "brands": [{ "brand": "Chromium", "version": major }, { "brand": "Google Chrome", "version": major }, { "brand": "Not_A Brand", "version": "24" }],
                "fullVersion": full,
                "platform": "Android",
                "platformVersion": "14.0.0",
                "architecture": "",
                "model": "Pixel 8",
                "mobile": true
            }
        })
        .to_string()
    } else {
        // An empty string goes back to the normal identity.
        r#"{"userAgent":""}"#.to_string()
    };
    send_cdp(webview, "Emulation.setUserAgentOverride", params);
}

/// Turns phone mode of the panel on or off and reloads the site.
#[tauri::command(async)]
pub fn set_dock_mobile(app: AppHandle, on: bool) -> Result<(), String> {
    let view = {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        if ui.dock_mobile == on {
            return Ok(());
        }
        ui.dock_mobile = on;
        ui.dock.clone()
    };
    if let Some(w) = view {
        set_mobile(&w, on);
        std::thread::sleep(Duration::from_millis(80));
        let _ = w.reload();
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Dock (web panel next to the rail: Telegram, WhatsApp, ...)
// ---------------------------------------------------------------------------

fn dock_rect(app: &AppHandle, x: f64, y: f64, w: f64, h: f64) -> Option<(f64, f64, f64, f64)> {
    let (win_w, win_h) = window_size(app)?;
    let x = x.clamp(0.0, (win_w - 100.0).max(0.0));
    let y = y.clamp(0.0, (win_h - 100.0).max(0.0));
    let w = w.clamp(100.0, (win_w - x).max(100.0));
    let h = h.clamp(100.0, (win_h - y).max(100.0));
    Some((x, y, w, h))
}

fn reposition_dock(app: &AppHandle) {
    let (dock, bounds) = {
        let state = app.state::<AppState>();
        let Ok(ui) = state.ui.lock() else { return };
        (ui.dock.clone(), ui.dock_bounds)
    };
    if let (Some(dock), Some((x, y, w, h))) = (dock, bounds) {
        if let Some((x, y, w, h)) = dock_rect(app, x, y, w, h) {
            let _ = dock.set_position(LogicalPosition::new(x, y));
            let _ = dock.set_size(LogicalSize::new(w, h));
        }
    }
}

#[tauri::command(async)]
/// Returns the label of the view that shows the site.
pub fn open_dock(app: AppHandle, url: String, x: f64, y: f64, w: f64, h: f64, mobile: Option<bool>) -> Result<String, String> {
    let _ = APP.set(app.clone());
    let mobile = mobile.unwrap_or(false);
    let z = ui_zoom();
    let (x, y, w, h) = (x * z, y * z, w * z, h * z);
    let parsed = url::Url::parse(&url).map_err(|_| "Некорректный адрес".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Только http/https".into());
    }
    let (bx, by, bw, bh) = dock_rect(&app, x, y, w, h).ok_or("Окно не найдено")?;
    let state = app.state::<AppState>();
    let _guard = VIEWS.lock().map_err(err_state)?;

    // Which view shows the new site: the current one (same site, or navigated
    // to the new one), a kept one (a site with hotkeys), or a new view.
    // A current view whose site has hotkeys is kept loaded instead of being
    // navigated away, so its hotkeys keep working.
    let (reuse, overlay, park, close, mode_changed) = {
        let mut ui = state.ui.lock().map_err(err_state)?;
        let same = ui.dock_url.as_deref() == Some(url.as_str());
        let old_url = ui.dock_url.replace(url.clone());
        ui.dock_bounds = Some((x, y, w, h));
        ui.dock_hidden = false;
        let overlay = ui.overlay;
        let (mut park, mut close) = (None, None);
        let reuse = if same {
            ui.dock.clone().map(|w| (w, false))
        } else {
            let mut current = ui.dock.take();
            if let (Some(cur), Some(old)) = (&current, &old_url) {
                if crate::hotkeys::url_has_binds(old) {
                    ui.dock_kept.push((old.clone(), cur.clone()));
                    park = current.take();
                }
            }
            if ui.player.as_ref().is_some_and(|(u, _)| u == &url) {
                // The site playing in the bottom player goes back to the panel.
                let (_, view) = ui.player.take().unwrap();
                close = current;
                ui.dock = Some(view.clone());
                Some((view, false))
            } else if let Some(i) = ui.dock_kept.iter().position(|(u, _)| u == &url) {
                let (_, kept) = ui.dock_kept.remove(i);
                close = current;
                ui.dock = Some(kept.clone());
                Some((kept, false))
            } else if let Some(cur) = current {
                ui.dock = Some(cur.clone());
                Some((cur, true))
            } else {
                None
            }
        };
        let mode_changed = ui.dock_mobile != mobile;
        ui.dock_mobile = mobile;
        (reuse, overlay, park, close, mode_changed)
    };
    let _ = app.emit_to("main", "player-changed", ());
    if let Some(p) = park {
        let _ = p.hide();
    }
    if let Some(c) = close {
        let _ = c.hide();
        let _ = c.close();
    }
    if let Some((webview, navigate)) = reuse {
        if navigate || mode_changed {
            set_mobile(&webview, mobile);
        }
        if navigate {
            webview.navigate(parsed).map_err(|e| e.to_string())?;
        } else if mode_changed {
            let _ = webview.reload();
        }
        let _ = webview.set_position(LogicalPosition::new(bx, by));
        let _ = webview.set_size(LogicalSize::new(bw, bh));
        if !overlay {
            set_low_memory(&webview, false);
            let _ = webview.show();
        }
        return Ok(webview.label().to_string());
    }

    let window = app.get_window("main").ok_or_else(|| "Главное окно не найдено".to_string())?;
    let popup_app = app.clone();
    let mut builder = WebviewBuilder::<tauri::Wry>::new(
        format!("{DOCK_LABEL}-{}", LABELS.fetch_add(1, Ordering::Relaxed)),
        WebviewUrl::External(parsed),
    );
    // Phone mode from the very first request: reloading a view that has not
    // loaded yet could leave it empty (black).
    if mobile {
        builder = builder.user_agent(&mobile_ua());
    }
    let builder = builder
    .ot_args()
    .enable_clipboard_access()
    .initialization_script(crate::passwords::PAGE_SCRIPT)
    .initialization_script(MEDIA_SCRIPT)
    .on_page_load(|webview, payload| {
        if matches!(payload.event(), PageLoadEvent::Finished) {
            let label = webview.label().to_string();
            restore_volume(&webview, &label);
        }
    })
    .on_new_window(move |url, features| {
        if !matches!(url.scheme(), "http" | "https") {
            return NewWindowResponse::Deny;
        }
        if features.size().is_some() {
            return NewWindowResponse::Allow;
        }
        let app = popup_app.clone();
        let target = url.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            let _ = open_tab(&app, Some(target), true);
        });
        NewWindowResponse::Deny
    })
    .on_navigation(move |url| match url.scheme() {
        "http" | "https" | "about" | "blob" | "data" | "chrome-extension" | "file" => true,
        _ => {
            open_app_link(url);
            false
        }
    });
    let webview = window
        .add_child(builder, LogicalPosition::new(bx, by), LogicalSize::new(bw, bh))
        .map_err(|e| format!("Не удалось открыть боковую панель: {e}"))?;
    attach_password_messages(&app, &webview, "dock");
    let label = webview.label().to_string();
    if mobile {
        // The rest of the phone identity (navigator.userAgentData), for the
        // pages that follow; the first page already has the phone address.
        set_mobile(&webview, true);
    }
    let mut ui = state.ui.lock().map_err(err_state)?;
    if ui.dock.is_some() || ui.dock_url.is_none() {
        drop(ui);
        let _ = webview.close();
    } else {
        ui.dock = Some(webview.clone());
        let hide = ui.overlay;
        drop(ui);
        if hide {
            let _ = webview.hide();
        }
    }
    Ok(label)
}

/// Hides the web panel but keeps it loaded (messengers keep their session
/// and notifications); `close_dock` unloads it.
#[tauri::command(async)]
pub fn set_dock_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    let webview = {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        ui.dock_hidden = !visible;
        ui.dock.clone()
    };
    if let Some(wv) = webview {
        if visible {
            set_low_memory(&wv, false);
            let _ = wv.show();
        } else {
            let _ = wv.hide();
            set_low_memory(&wv, true);
        }
    }
    Ok(())
}

#[tauri::command(async)]
pub fn close_dock(app: AppHandle) -> Result<(), String> {
    let _guard = VIEWS.lock().map_err(err_state)?;
    let webview = {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        ui.dock_url = None;
        ui.dock_bounds = None;
        ui.dock_hidden = false;
        ui.dock.take()
    };
    if let Some(webview) = webview {
        let _ = webview.hide();
        let _ = webview.close();
    }
    Ok(())
}

#[tauri::command(async)]
pub fn resize_dock(app: AppHandle, x: f64, y: f64, w: f64, h: f64) -> Result<(), String> {
    let z = ui_zoom();
    let (x, y, w, h) = (x * z, y * z, w * z, h * z);
    {
        let state = app.state::<AppState>();
        let mut ui = state.ui.lock().map_err(err_state)?;
        ui.dock_bounds = Some((x, y, w, h));
    }
    reposition_dock(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn reload_dock(app: AppHandle) -> Result<(), String> {
    let webview = app.state::<AppState>().ui.lock().map_err(err_state)?.dock.clone();
    if let Some(webview) = webview {
        webview.reload().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn open_dock_in_tab(app: AppHandle) -> Result<(), String> {
    let url = app.state::<AppState>().ui.lock().map_err(err_state)?.dock_url.clone();
    if let Some(url) = url {
        open_tab(&app, Some(url), false)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Main menu ("..." button)
// ---------------------------------------------------------------------------
//
// The native Windows popup menu cannot be themed, so the menu is a small
// local page (`menu.html`) in its own view, drawn above the web page and
// styled like the rest of the browser.

const MENU_LABEL: &str = "menu";
/// (right edge x, top y, width, height) in logical pixels.
static MENU_GEOMETRY: Mutex<(f64, f64, f64, f64)> = Mutex::new((0.0, 0.0, 290.0, 400.0));

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
}

pub(crate) fn raise_view(webview: &Webview) {
    raise(webview);
}

/// Puts a child view above the page views (they are separate child windows).
#[cfg(windows)]
fn raise(webview: &Webview) {
    let _ = webview.with_webview(|pw| unsafe {
        let mut hwnd = windows::Win32::Foundation::HWND::default();
        if pw.controller().ParentWindow(&mut hwnd).is_ok() {
            // HWND_TOP, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
            SetWindowPos(hwnd.0 as isize, 0, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
        }
    });
}

fn place_menu(app: &AppHandle, webview: &Webview) {
    let (right, top, w, h) = MENU_GEOMETRY.lock().map(|g| *g).unwrap_or((0.0, 0.0, 290.0, 400.0));
    let (win_w, win_h) = window_size(app).unwrap_or((1280.0, 840.0));
    let x = (right - w).clamp(0.0, (win_w - w).max(0.0));
    let y = top.clamp(0.0, (win_h - h).max(0.0));
    let _ = webview.set_position(LogicalPosition::new(x, y));
    let _ = webview.set_size(LogicalSize::new(w, h.min(win_h)));
    let scale = app.get_window("main").and_then(|w| w.scale_factor().ok()).unwrap_or(1.0);
    round_corners(webview, (w * scale).round() as i32, (h.min(win_h) * scale).round() as i32, (MENU_RADIUS * ui_zoom() * scale).round() as i32);
}

/// Corner radius of the main menu, in logical pixels (matches menu.html).
const MENU_RADIUS: f64 = 12.0;

/// Clips a child webview to a rounded rectangle. Child windows get no
/// rounded corners from Windows, so the webview's host window gets a
/// window region instead (`width`/`height`/`radius` in physical pixels).
#[cfg(windows)]
pub(crate) fn round_corners(webview: &Webview, width: i32, height: i32, radius: i32) {
    let _ = webview.with_webview(move |pw| unsafe {
        use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
        let mut host = windows::Win32::Foundation::HWND::default();
        if pw.controller().ParentWindow(&mut host).is_err() || host.is_invalid() {
            return;
        }
        // The window owns the region after SetWindowRgn; it must not be freed here.
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2);
        let _ = SetWindowRgn(host, Some(region), true);
    });
}

#[tauri::command(async)]
pub fn show_menu(app: AppHandle, right: f64, top: f64) -> Result<(), String> {
    let (right, top) = (right * ui_zoom(), top * ui_zoom());
    if let Ok(mut g) = MENU_GEOMETRY.lock() {
        g.0 = right;
        g.1 = top;
    }
    let webview = match app.get_webview(MENU_LABEL) {
        Some(w) => w,
        None => {
            let window = app.get_window("main").ok_or("Главное окно не найдено")?;
            let builder = WebviewBuilder::<tauri::Wry>::new(MENU_LABEL, WebviewUrl::App("menu.html".into()))
                .ot_args()
                .background_color(tauri::webview::Color(24, 16, 38, 255));
            let (_, _, w, h) = MENU_GEOMETRY.lock().map(|g| *g).unwrap_or((290.0, 400.0, 290.0, 400.0));
            let menu = window
                .add_child(builder, LogicalPosition::new(right - w, top), LogicalSize::new(w, h))
                .map_err(|e| format!("Не удалось открыть меню: {e}"))?;
            if (ui_zoom() - 1.0).abs() > 0.001 {
                let _ = menu.set_zoom(ui_zoom());
            }
            menu
        }
    };
    place_menu(&app, &webview);
    let _ = webview.show();
    raise(&webview);
    let _ = webview.set_focus();
    let _ = webview.emit_to(MENU_LABEL, "menu-open", ());
    Ok(())
}

#[tauri::command(async)]
pub fn hide_menu(app: AppHandle) -> Result<(), String> {
    if let Some(webview) = app.get_webview(MENU_LABEL) {
        let _ = webview.hide();
    }
    let _ = app.emit_to("main", "menu-closed", ());
    Ok(())
}

/// The menu page reports its real height once it has rendered.
#[tauri::command(async)]
pub fn set_menu_size(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    if let Ok(mut g) = MENU_GEOMETRY.lock() {
        g.2 = (width * ui_zoom()).clamp(80.0, 3000.0);
        g.3 = (height * ui_zoom()).clamp(40.0, 4500.0);
    }
    if let Some(webview) = app.get_webview(MENU_LABEL) {
        place_menu(&app, &webview);
    }
    Ok(())
}

#[tauri::command(async)]
pub fn menu_action(app: AppHandle, id: String) -> Result<(), String> {
    hide_menu(app.clone())?;
    focus_chrome(&app);
    let _ = app.emit_to("main", "menu-action", id);
    Ok(())
}
/// WebView2 options every view must share (Windows); other engines have none.
pub(crate) trait OtArgs {
    fn ot_args(self) -> Self;
}

impl<'a, R: tauri::Runtime, M: tauri::Manager<R>> OtArgs for tauri::WebviewWindowBuilder<'a, R, M> {
    fn ot_args(self) -> Self {
        #[cfg(windows)]
        {
            self.additional_browser_args(BROWSER_ARGS).browser_extensions_enabled(true)
        }
        #[cfg(not(windows))]
        {
            self
        }
    }
}

impl<R: tauri::Runtime> OtArgs for WebviewBuilder<R> {
    fn ot_args(self) -> Self {
        #[cfg(windows)]
        {
            self.additional_browser_args(BROWSER_ARGS).browser_extensions_enabled(true)
        }
        // Linux: the VPN's local proxy is given to each view.
        #[cfg(not(windows))]
        {
            let port = crate::vpn::PROXY_PORT.load(Ordering::Relaxed);
            match url::Url::parse(&format!("socks5://127.0.0.1:{port}")) {
                Ok(proxy) if port > 0 => self.proxy_url(proxy),
                _ => self,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Other systems (Linux, WebKitGTK): the WebView2-only parts become simple
// script calls or do nothing.
// ---------------------------------------------------------------------------

#[cfg(not(windows))]
pub(crate) fn send_cdp(_webview: &Webview, _method: &'static str, _params: String) {}

#[cfg(not(windows))]
fn set_low_memory(_webview: &Webview, _low: bool) {}

#[cfg(not(windows))]
fn try_suspend(_webview: &Webview) {}

#[cfg(not(windows))]
fn set_muted(webview: &Webview, muted: bool) {
    let _ = webview.eval(&format!(
        "document.querySelectorAll('video,audio').forEach(m=>m.muted={muted})"
    ));
}

#[cfg(not(windows))]
fn attach_password_messages(_app: &AppHandle, _webview: &Webview, _id: &str) {}

#[cfg(not(windows))]
fn attach_native_events(_app: &AppHandle, _webview: &Webview, _id: &str) {}

#[cfg(not(windows))]
fn engine_version() -> String {
    "131.0.0.0".to_string()
}

#[cfg(not(windows))]
fn raise(_webview: &Webview) {}

#[cfg(not(windows))]
pub(crate) fn round_corners(_webview: &Webview, _width: i32, _height: i32, _radius: i32) {}

/// Linux: downloads go to our engine (resume, the fastest route) instead of
/// the engine's own downloader.
#[cfg(not(windows))]
fn with_downloads(builder: WebviewBuilder<tauri::Wry>, app: &AppHandle) -> WebviewBuilder<tauri::Wry> {
    let app = app.clone();
    builder.on_download(move |webview, event| match event {
        tauri::webview::DownloadEvent::Requested { url, destination } => {
            let referer = webview.url().map(|u| u.to_string()).unwrap_or_default();
            let url = url.to_string();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return true;
            }
            crate::downloads::take_over(&app, &url, &referer, destination);
            false
        }
        _ => true,
    })
}

/// Link schemes of apps a page may start (Telegram's "Start bot", Discord,
/// Steam, Zoom and the like). Others (system tools, scripts) stay blocked.
const APP_SCHEMES: [&str; 22] = [
    "mailto", "tel", "tg", "discord", "steam", "spotify", "zoommtg", "zoomus", "slack", "skype", "msteams",
    "whatsapp", "viber", "magnet", "roblox", "roblox-player", "com.epicgames.launcher", "battlenet",
    "obsidian", "notion", "figma", "vk",
];

/// Whether some app on this computer opens `scheme:` links.
#[cfg(windows)]
fn has_handler(scheme: &str) -> bool {
    use winreg::enums::HKEY_CLASSES_ROOT;
    winreg::RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey(format!(r"{scheme}\shell\open\command"))
        .is_ok()
}

#[cfg(not(windows))]
fn has_handler(_scheme: &str) -> bool {
    true
}

/// Telegram links without the app go to Telegram Web instead.
fn telegram_web(url: &url::Url) -> Option<String> {
    let q: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
    let target = match url.host_str().unwrap_or(url.path().trim_start_matches('/')) {
        "resolve" => q.get("domain").map(|d| format!("@{d}")),
        "join" => q.get("invite").map(|i| format!("+{i}")),
        _ => None,
    };
    Some(match target {
        Some(t) => format!("https://web.telegram.org/k/#{t}"),
        None => "https://web.telegram.org/k/".to_string(),
    })
}

/// The app, for link handlers that only get a URL.
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

/// Opens an app link from a page in its app; Telegram falls back to the web.
fn open_app_link(url: &url::Url) {
    let scheme = url.scheme().to_ascii_lowercase();
    if !APP_SCHEMES.contains(&scheme.as_str()) {
        return;
    }
    if has_handler(&scheme) {
        let _ = open::that_detached(url.as_str());
        return;
    }
    if scheme == "tg" {
        if let (Some(web), Some(app)) = (telegram_web(url), APP.get()) {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let _ = open_tab(&app, Some(web), true);
            });
        }
    }
}
