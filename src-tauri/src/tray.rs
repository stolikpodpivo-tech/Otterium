//! Tray icon (notification area). Left click shows the browser; the right
//! click menu lists the quick-access sites with their icons, then new tab,
//! settings, passwords, and exit.
//!
//! The chrome UI sends the sites and the translated labels (`tray_update`).
//! Site icons come from the same icon service the UI already uses; they are
//! fetched once per site in a background thread and kept in memory.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, IconMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

const TRAY_ID: &str = "main";
const MAX_SITES: usize = 10;

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TrayLabels {
    open: String,
    new_tab: String,
    settings: String,
    passwords: String,
    #[serde(default = "vpn_label")]
    vpn: String,
    exit: String,
}

fn vpn_label() -> String {
    "Otterium VPN".into()
}

#[derive(Deserialize, Clone)]
pub struct TraySite {
    title: String,
    url: String,
}

impl Default for TrayLabels {
    fn default() -> Self {
        Self {
            open: "Открыть Otterium".into(),
            new_tab: "Новая вкладка".into(),
            settings: "Настройки".into(),
            passwords: "Менеджер паролей".into(),
            vpn: vpn_label(),
            exit: "Выйти из Otterium".into(),
        }
    }
}

static SITES: Mutex<Vec<TraySite>> = Mutex::new(Vec::new());
/// Site host -> menu-sized RGBA icon (None: no icon available).
static ICONS: Mutex<Option<HashMap<String, Option<(Vec<u8>, u32)>>>> = Mutex::new(None);

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn host(url: &str) -> Option<String> {
    Some(url::Url::parse(url).ok()?.host_str()?.to_ascii_lowercase())
}

/// Shrinks an RGBA image to `size`×`size` by averaging (keeps it sharp
/// enough for a menu and avoids huge bitmaps).
fn shrink(rgba: &[u8], w: u32, h: u32, size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let (x0, x1) = (x * w / size, ((x + 1) * w / size).max(x * w / size + 1));
            let (y0, y1) = (y * h / size, ((y + 1) * h / size).max(y * h / size + 1));
            let mut acc = [0u64; 4];
            let mut n = 0u64;
            for sy in y0..y1.min(h) {
                for sx in x0..x1.min(w) {
                    let i = ((sy * w + sx) * 4) as usize;
                    let a = rgba[i + 3] as u64;
                    // Premultiplied average, so transparent edges do not darken.
                    acc[0] += rgba[i] as u64 * a;
                    acc[1] += rgba[i + 1] as u64 * a;
                    acc[2] += rgba[i + 2] as u64 * a;
                    acc[3] += a;
                    n += 1;
                }
            }
            let o = ((y * size + x) * 4) as usize;
            if acc[3] > 0 {
                out[o] = (acc[0] / acc[3]) as u8;
                out[o + 1] = (acc[1] / acc[3]) as u8;
                out[o + 2] = (acc[2] / acc[3]) as u8;
                out[o + 3] = (acc[3] / n.max(1)) as u8;
            }
        }
    }
    out
}

fn fetch_icon(host: &str, size: u32) -> Option<(Vec<u8>, u32)> {
    let mut cmd = std::process::Command::new("curl.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let url = format!("https://www.google.com/s2/favicons?domain={host}&sz=64");
    let out = cmd.args(["-s", "-f", "-L", "--max-time", "8"]).arg(url).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let img = Image::from_bytes(&out.stdout).ok()?;
    // The service answers unknown sites with a tiny generic globe.
    if img.width() <= 16 {
        return None;
    }
    Some((shrink(img.rgba(), img.width(), img.height(), size), size))
}

fn icon_size(app: &AppHandle) -> u32 {
    let scale = app.get_window("main").and_then(|w| w.scale_factor().ok()).unwrap_or(1.0);
    ((16.0 * scale).round() as u32).clamp(16, 48)
}

fn build_menu(app: &AppHandle, labels: &TrayLabels) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    let sites = SITES.lock().map(|s| s.clone()).unwrap_or_default();
    let icons = ICONS.lock().ok().and_then(|i| i.clone()).unwrap_or_default();
    for (i, site) in sites.iter().enumerate() {
        let icon = host(&site.url)
            .and_then(|h| icons.get(&h).cloned().flatten())
            .map(|(rgba, s)| Image::new_owned(rgba, s, s));
        let title = site.title.replace('&', "&&");
        menu.append(&IconMenuItem::with_id(app, format!("site:{i}"), title, true, icon, None::<&str>)?)?;
    }
    if !sites.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    menu.append(&MenuItem::with_id(app, "open", &labels.open, true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "new-tab", &labels.new_tab, true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "settings", &labels.settings, true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "passwords", &labels.passwords, true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&CheckMenuItem::with_id(app, "vpn", &labels.vpn, true, crate::vpn::is_on(), None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "exit", &labels.exit, true, None::<&str>)?)?;
    Ok(menu)
}

static LABELS: Mutex<Option<TrayLabels>> = Mutex::new(None);

pub(crate) fn refresh(app: &AppHandle) {
    let labels = LABELS.lock().ok().and_then(|l| l.clone()).unwrap_or_default();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let (Some(tray), Ok(menu)) = (handle.tray_by_id(TRAY_ID), build_menu(&handle, &labels)) {
            let _ = tray.set_menu(Some(menu));
        }
    });
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "exit" => {
            crate::browser::persist_session(app);
            app.exit(0);
        }
        "open" => show_main(app),
        "vpn" => crate::vpn::toggle_from_tray(app),
        "new-tab" | "settings" | "passwords" => {
            show_main(app);
            let _ = app.emit_to("main", "menu-action", id);
        }
        _ => {
            let Some(i) = id.strip_prefix("site:").and_then(|n| n.parse::<usize>().ok()) else { return };
            let Some(site) = SITES.lock().ok().and_then(|s| s.get(i).cloned()) else { return };
            show_main(app);
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let _ = crate::browser::open_tab(&app, Some(site.url), false);
            });
        }
    }
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app, &TrayLabels::default())?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Otterium")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// The UI's quick-access sites and labels in its language.
#[tauri::command]
pub fn tray_update(app: AppHandle, labels: TrayLabels, sites: Vec<TraySite>) {
    let sites: Vec<TraySite> = sites
        .into_iter()
        .filter(|s| s.url.starts_with("http://") || s.url.starts_with("https://"))
        .take(MAX_SITES)
        .map(|s| TraySite { title: s.title.chars().take(60).collect(), url: s.url })
        .collect();
    if let Ok(mut l) = LABELS.lock() {
        *l = Some(labels);
    }
    if let Ok(mut s) = SITES.lock() {
        *s = sites.clone();
    }
    refresh(&app);
    // Fetch the icons that are not known yet, then show them.
    let missing: Vec<String> = {
        let mut icons = ICONS.lock().unwrap_or_else(|e| e.into_inner());
        let map = icons.get_or_insert_with(HashMap::new);
        sites.iter().filter_map(|s| host(&s.url)).filter(|h| !map.contains_key(h)).collect()
    };
    if missing.is_empty() {
        return;
    }
    let size = icon_size(&app);
    std::thread::spawn(move || {
        for h in missing {
            let icon = fetch_icon(&h, size);
            if let Ok(mut icons) = ICONS.lock() {
                icons.get_or_insert_with(HashMap::new).insert(h, icon);
            }
        }
        refresh(&app);
    });
}
