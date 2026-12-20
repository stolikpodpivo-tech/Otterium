//! Global hotkeys for side-panel sites (Discord push-to-talk, music control).
//!
//! * The user picks any key, key combination or mouse button (middle, side
//!   buttons 4 and 5). Hotkeys work everywhere: in games, with the browser
//!   minimized.
//! * Windows low-level keyboard and mouse hooks see every press. They run on
//!   their own thread and only while at least one hotkey exists (or a key is
//!   being recorded), so with no hotkeys nothing runs at all.
//! * Presses are passed on to other programs as usual (like Discord does);
//!   only the press being recorded is swallowed.
//! * The hook callback only matches the press and hands it to a worker
//!   thread, which acts on the site's loaded page: it presses keys inside the
//!   page with the DevTools protocol (Discord) or runs a small script (music).

use crate::browser::{send_cdp, site_host, webviews_for_site};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock, RwLock};
use tauri::{AppHandle, Emitter, Manager};

const FILE: &str = "hotkeys.json";

/// Discord's push-to-talk key, pressed inside the Discord page. F24 exists on
/// no keyboard, so it never clashes with anything the user types.
const PTT_KEY: (&str, u32) = ("F24", 0x87);

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Bind {
    /// Site host, e.g. `discord.com` or `music.yandex.ru`.
    pub site: String,
    /// `toggle`, `ptt`, `mute`, `deafen`, `play`, `next`, `prev`, `volUp`, `volDown`.
    pub action: String,
    /// Windows virtual-key code; 4 = middle, 5/6 = side mouse buttons.
    pub vk: u32,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub win: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Captured {
    vk: u32,
    ctrl: bool,
    shift: bool,
    alt: bool,
    win: bool,
}

enum Event {
    Press(Bind),
    Release(Bind),
    Captured(Captured),
    Cancelled,
}

static BINDS: RwLock<Vec<Bind>> = RwLock::new(Vec::new());
static RECORDING: AtomicBool = AtomicBool::new(false);
/// A non-modifier key went down while recording (so a released modifier is
/// part of a combination, not the hotkey itself).
static REC_OTHER: AtomicBool = AtomicBool::new(false);
/// Key whose release must be swallowed after it was recorded.
static SWALLOW_UP: AtomicU32 = AtomicU32::new(0);
static MODS: AtomicU32 = AtomicU32::new(0);
static HELD: Mutex<Option<HashSet<usize>>> = Mutex::new(None);
static TX: OnceLock<Mutex<Sender<Event>>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();
/// Thread id of the running hook thread (0 = not running).
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);

const M_CTRL: u32 = 1;
const M_SHIFT: u32 = 2;
const M_ALT: u32 = 4;
const M_WIN: u32 = 8;

/// Generic modifier key and its flag, for left/right/generic codes.
fn modifier(vk: u32) -> Option<(u32, u32)> {
    match vk {
        0x11 | 0xA2 | 0xA3 => Some((0x11, M_CTRL)),
        0x10 | 0xA0 | 0xA1 => Some((0x10, M_SHIFT)),
        0x12 | 0xA4 | 0xA5 => Some((0x12, M_ALT)),
        0x5B | 0x5C => Some((0x5B, M_WIN)),
        _ => None,
    }
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(vk: i32) -> i16;
}

/// Modifiers held right now. `own` is the modifier this very event presses
/// or releases (Windows reports it only after the hook returns).
#[cfg(windows)]
fn held_mods(own: u32, down: bool) -> u32 {
    let held = |vk: i32| unsafe { GetAsyncKeyState(vk) < 0 };
    let mut m = 0;
    if held(0x11) {
        m |= M_CTRL;
    }
    if held(0x10) {
        m |= M_SHIFT;
    }
    if held(0x12) {
        m |= M_ALT;
    }
    if held(0x5B) || held(0x5C) {
        m |= M_WIN;
    }
    if down {
        m | own
    } else {
        m & !own
    }
}

#[cfg(not(windows))]
fn held_mods(_own: u32, _down: bool) -> u32 {
    MODS.load(Ordering::Relaxed)
}

fn bind_mods(b: &Bind) -> u32 {
    (b.ctrl as u32) * M_CTRL | (b.shift as u32) * M_SHIFT | (b.alt as u32) * M_ALT | (b.win as u32) * M_WIN
}

fn send(e: Event) {
    if let Some(tx) = TX.get() {
        if let Ok(tx) = tx.lock() {
            let _ = tx.send(e);
        }
    }
}

/// Called by the hooks for every press (`down`) and release. Returns true
/// when the event must not reach other programs.
fn on_input(vk: u32, down: bool) -> bool {
    let generic = modifier(vk);
    let vk = generic.map(|g| g.0).unwrap_or(vk);
    if let Some((_, flag)) = generic {
        if down {
            MODS.fetch_or(flag, Ordering::Relaxed);
        } else {
            MODS.fetch_and(!flag, Ordering::Relaxed);
        }
    }
    // Which modifiers are really held, asked from Windows: a release missed
    // during Win+L, Alt+Tab or Ctrl+Alt+Del must not leave one "stuck" (then
    // every key would be recorded with it and plain hotkeys stop working).
    let mods = held_mods(generic.map(|g| g.1).unwrap_or(0), down);
    MODS.store(mods, Ordering::Relaxed);

    if RECORDING.load(Ordering::Relaxed) {
        if down && generic.is_none() {
            REC_OTHER.store(true, Ordering::Relaxed);
            RECORDING.store(false, Ordering::Relaxed);
            SWALLOW_UP.store(vk, Ordering::Relaxed);
            if vk == 0x1B && mods == 0 {
                send(Event::Cancelled);
            } else {
                send(Event::Captured(Captured {
                    vk,
                    ctrl: mods & M_CTRL != 0,
                    shift: mods & M_SHIFT != 0,
                    alt: mods & M_ALT != 0,
                    win: mods & M_WIN != 0,
                }));
            }
            return true;
        }
        if !down && generic.is_some() && !REC_OTHER.load(Ordering::Relaxed) {
            // A modifier released with no other key is the hotkey itself,
            // together with the modifiers still held (Ctrl + Shift).
            RECORDING.store(false, Ordering::Relaxed);
            send(Event::Captured(Captured {
                vk,
                ctrl: mods & M_CTRL != 0,
                shift: mods & M_SHIFT != 0,
                alt: mods & M_ALT != 0,
                win: mods & M_WIN != 0,
            }));
        }
        return false;
    }
    if !down && SWALLOW_UP.load(Ordering::Relaxed) == vk {
        SWALLOW_UP.store(0, Ordering::Relaxed);
        return true;
    }

    let Ok(binds) = BINDS.read() else { return false };
    let Ok(mut held) = HELD.lock() else { return false };
    let held = held.get_or_insert_with(HashSet::new);
    for (i, b) in binds.iter().enumerate() {
        if b.vk != vk {
            continue;
        }
        if down {
            // A lone modifier as the hotkey ignores the other modifiers; a
            // combination of modifiers needs exactly those.
            let ok = match generic {
                Some((_, own)) => bind_mods(b) == 0 || bind_mods(b) == mods & !own,
                None => bind_mods(b) == mods,
            };
            if ok && held.insert(i) {
                send(Event::Press(b.clone()));
            }
        } else if held.remove(&i) {
            send(Event::Release(b.clone()));
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Windows hooks
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod hook {
    use super::*;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::*;

    unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            // Keys we press ourselves (and other programs' fake keys) are ignored.
            if info.flags.0 & LLKHF_INJECTED.0 == 0 {
                let msg = wparam.0 as u32;
                let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                if (down || up) && on_input(info.vkCode, down) {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    unsafe extern "system" fn mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            if info.flags & LLMHF_INJECTED == 0 {
                let msg = wparam.0 as u32;
                let button = match msg {
                    WM_MBUTTONDOWN | WM_MBUTTONUP => Some(0x04),
                    WM_XBUTTONDOWN | WM_XBUTTONUP => match (info.mouseData >> 16) as u16 {
                        1 => Some(0x05),
                        2 => Some(0x06),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(vk) = button {
                    let down = msg == WM_MBUTTONDOWN || msg == WM_XBUTTONDOWN;
                    if on_input(vk, down) {
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    pub fn start() {
        if HOOK_THREAD.load(Ordering::SeqCst) != 0 {
            return;
        }
        let (ready_tx, ready_rx) = channel::<u32>();
        std::thread::spawn(move || unsafe {
            let module = GetModuleHandleW(None).ok().map(|m| m.into());
            let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0);
            let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0);
            let _ = ready_tx.send(GetCurrentThreadId());
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if let Ok(h) = kb {
                let _ = UnhookWindowsHookEx(h);
            }
            if let Ok(h) = ms {
                let _ = UnhookWindowsHookEx(h);
            }
        });
        if let Ok(id) = ready_rx.recv() {
            HOOK_THREAD.store(id, Ordering::SeqCst);
        }
    }

    pub fn stop() {
        let id = HOOK_THREAD.swap(0, Ordering::SeqCst);
        if id != 0 {
            unsafe {
                let _ = PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        MODS.store(0, Ordering::Relaxed);
        if let Ok(mut h) = HELD.lock() {
            *h = None;
        }
    }
}

#[cfg(not(windows))]
mod hook {
    pub fn start() {}
    pub fn stop() {}
}

/// Runs the hooks only while they are needed.
fn update_hook() {
    let needed = RECORDING.load(Ordering::Relaxed) || BINDS.read().map(|b| !b.is_empty()).unwrap_or(false);
    if needed {
        hook::start();
    } else {
        hook::stop();
    }
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

/// Music control inside the page. `__A__` is replaced by the action name.
/// Site buttons first (they keep the site's own player in sync), then any
/// button labelled like one, then the page's audio/video elements.
const MUSIC_JS: &str = r#"(() => {
  const a = '__A__';
  const q = (s) => document.querySelector(s);
  const click = (sels) => { for (const s of sels) { const e = q(s); if (e) { e.click(); return true; } } return false; };
  const byLabel = (re) => {
    const b = [...document.querySelectorAll('button, [role="button"]')]
      .find((e) => re.test(e.getAttribute('aria-label') || e.title || e.getAttribute('data-testid') || ''));
    if (b) { b.click(); return true; }
    return false;
  };
  const media = [...document.querySelectorAll('video, audio')].filter((m) => m.currentSrc || m.srcObject);
  if (a === 'next') {
    click(['.next-button', '[data-testid="control-button-skip-forward"]', '.skipControl__next', '[data-testid="audio-player-controls-forward-button"]'])
      || byLabel(/next|следующ|вперёд|вперед|skip.?forward/i);
  } else if (a === 'prev') {
    click(['.previous-button', '[data-testid="control-button-skip-back"]', '.skipControl__previous', '[data-testid="audio-player-controls-backward-button"]'])
      || byLabel(/previous|prev|предыдущ|назад|skip.?back/i);
  } else if (a === 'play') {
    if (!click(['#play-pause-button', '[data-testid="control-button-playpause"]', '.playControl', '[data-testid="audio-player-controls-play-button"]'])
        && !byLabel(/^(play|pause|воспроизвести|воспроизведение|пауза|играть|слушать)/i)) {
      for (const m of media) { if (m.paused) m.play(); else m.pause(); }
    }
  } else if (a === 'volUp' || a === 'volDown') {
    const d = a === 'volUp' ? 0.1 : -0.1;
    for (const m of media) { m.muted = false; m.volume = Math.min(1, Math.max(0, Math.round((m.volume + d) * 10) / 10)); }
  }
})();"#;

fn key_event(kind: &str, key: &str, code: &str, vk: u32, modifiers: u32) -> String {
    serde_json::json!({
        "type": kind, "key": key, "code": code, "modifiers": modifiers,
        "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk,
    })
    .to_string()
}

/// Presses a key combination (Ctrl+Shift+letter) inside the page.
fn press_combo(views: &[tauri::Webview], letter: char) {
    let (key, code, vk) = (letter.to_string(), format!("Key{letter}"), letter as u32);
    for w in views {
        // Ctrl (2) + Shift (8).
        send_cdp(w, "Input.dispatchKeyEvent", key_event("rawKeyDown", &key, &code, vk, 10));
        send_cdp(w, "Input.dispatchKeyEvent", key_event("keyUp", &key, &code, vk, 10));
    }
}

fn ptt(views: &[tauri::Webview], down: bool) {
    let kind = if down { "rawKeyDown" } else { "keyUp" };
    for w in views {
        send_cdp(w, "Input.dispatchKeyEvent", key_event(kind, PTT_KEY.0, PTT_KEY.0, PTT_KEY.1, 0));
    }
}

fn run(app: &AppHandle, b: &Bind, pressed: bool) {
    // Show or hide the site in the side panel; works for any site and also
    // brings a minimized or background browser to the front.
    if b.action == "toggle" {
        if pressed {
            let front = app
                .get_window("main")
                .map(|w| !w.is_minimized().unwrap_or(false) && w.is_focused().unwrap_or(false))
                .unwrap_or(false);
            if !front {
                crate::tray::show_main(app);
            }
            let _ = app.emit_to("main", "hotkey-toggle-site", serde_json::json!({ "site": b.site, "open": !front }));
        }
        return;
    }
    let views = webviews_for_site(app, &b.site);
    if views.is_empty() {
        if pressed {
            let _ = app.emit_to("main", "hotkey-no-site", b.site.clone());
        }
        return;
    }
    match b.action.as_str() {
        "ptt" => ptt(&views, pressed),
        // Discord's own shortcuts: Ctrl+Shift+M (microphone), Ctrl+Shift+D (sound).
        "mute" if pressed => press_combo(&views, 'M'),
        "deafen" if pressed => press_combo(&views, 'D'),
        "play" | "next" | "prev" | "volUp" | "volDown" if pressed => {
            let js = MUSIC_JS.replace("__A__", &b.action);
            for w in &views {
                let _ = w.eval(&js);
            }
        }
        _ => {}
    }
}

fn worker(app: AppHandle, rx: std::sync::mpsc::Receiver<Event>) {
    for e in rx {
        match e {
            Event::Press(b) => run(&app, &b, true),
            Event::Release(b) => run(&app, &b, false),
            Event::Captured(c) => {
                update_hook();
                let _ = app.emit_to("main", "hotkey-captured", c);
            }
            Event::Cancelled => {
                update_hook();
                let _ = app.emit_to("main", "hotkey-captured", Option::<Captured>::None);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Storage and commands
// ---------------------------------------------------------------------------

fn path(app: &AppHandle) -> std::path::PathBuf {
    app.state::<AppState>().dir.join(FILE)
}

fn valid(b: &Bind) -> bool {
    matches!(b.action.as_str(), "toggle" | "ptt" | "mute" | "deafen" | "play" | "next" | "prev" | "volUp" | "volDown")
        && !b.site.is_empty()
        && b.site.len() < 256
        && b.vk > 3
        && b.vk < 0xFF
}

/// Loads the saved hotkeys and starts the hooks if there are any.
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let (tx, rx) = channel();
    let _ = TX.set(Mutex::new(tx));
    let worker_app = app.clone();
    std::thread::spawn(move || worker(worker_app, rx));
    let list: Vec<Bind> = std::fs::read(path(app))
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default();
    if let Ok(mut b) = BINDS.write() {
        *b = list.into_iter().filter(valid).collect();
    }
    update_hook();
}

/// Whether a site (any address on it) has hotkeys: such pages stay loaded.
pub fn url_has_binds(url: &str) -> bool {
    let Some(host) = site_host(url) else { return false };
    BINDS
        .read()
        // "Show/hide in panel" needs no loaded page.
        .map(|b| b.iter().any(|x| x.action != "toggle" && (host == x.site || host.ends_with(&format!(".{}", x.site)))))
        .unwrap_or(false)
}

#[tauri::command]
pub fn hotkeys_list() -> Vec<Bind> {
    BINDS.read().map(|b| b.clone()).unwrap_or_default()
}

/// Replaces all hotkeys.
#[tauri::command]
pub fn hotkeys_set(app: AppHandle, binds: Vec<Bind>) -> Result<Vec<Bind>, String> {
    let list: Vec<Bind> = binds.into_iter().filter(valid).take(200).collect();
    let raw = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
    std::fs::write(path(&app), raw).map_err(|e| e.to_string())?;
    if let Ok(mut b) = BINDS.write() {
        *b = list.clone();
    }
    if let Ok(mut h) = HELD.lock() {
        *h = None;
    }
    update_hook();
    crate::browser::prune_kept_dock(&app);
    Ok(list)
}

/// Waits for the next key or mouse button anywhere; the result arrives as
/// the `hotkey-captured` event (null when cancelled with Esc).
#[tauri::command]
pub fn hotkeys_record(start: bool) {
    REC_OTHER.store(false, Ordering::Relaxed);
    RECORDING.store(start, Ordering::Relaxed);
    update_hook();
}

/// Presses Discord's push-to-talk key once inside the Discord page after
/// `delay` seconds (time for the user to click "Record keybind" in Discord),
/// so Discord can record it as its push-to-talk shortcut.
#[tauri::command(async)]
pub fn hotkeys_teach_discord(app: AppHandle, site: String, delay: u64) -> Result<(), String> {
    if webviews_for_site(&app, &site).is_empty() {
        return Err("Сначала откройте Discord на боковой панели".into());
    }
    std::thread::sleep(std::time::Duration::from_secs(delay.min(10)));
    let views = webviews_for_site(&app, &site);
    ptt(&views, true);
    std::thread::sleep(std::time::Duration::from_millis(120));
    ptt(&views, false);
    Ok(())
}
