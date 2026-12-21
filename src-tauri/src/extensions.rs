//! Browser extensions from the Chrome Web Store.
//!
//! WebView2 can run unpacked Chromium extensions in a profile
//! (`AddBrowserExtension`). Otterium downloads the extension package (CRX)
//! from Google's update service, unpacks it into the local app data folder
//! and adds it to the browser profile, where it stays installed.
//!
//! WebView2 has no toolbar for extensions, so Otterium draws its own:
//! pinned extensions get a button next to the address bar, and their popup
//! opens right under it (`ext_popup`). Content scripts (ad blockers, dark
//! mode, translators and the like) work on pages as usual.

use serde::Serialize;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr, BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
};
use windows_core::{Interface, BOOL, HSTRING, PWSTR};

const IDENTIFIER: &str = "com.otterium.browser";
/// The Chromium version Otterium reports to the update service.
const PROD_VERSION: &str = "131.0.0.0";

fn ext_root() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(IDENTIFIER).join("extensions"))
}

fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000)
}

/// The 32-letter extension id from a Web Store link or the id itself.
pub(crate) fn store_id(input: &str) -> Option<String> {
    let is_id = |s: &str| s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b));
    let input = input.trim();
    if is_id(input) {
        return Some(input.to_string());
    }
    let u = url::Url::parse(input).ok()?;
    let host = u.host_str()?;
    if host != "chromewebstore.google.com" && host != "chrome.google.com" {
        return None;
    }
    u.path_segments()?.find(|s| is_id(s)).map(String::from)
}

/// Runs `f` with the browser profile on the UI thread and waits for its answer.
fn with_profile<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(ICoreWebView2Profile7, mpsc::Sender<Result<T, String>>) + Send + 'static,
) -> Result<T, String> {
    let webview = app.get_webview("main").ok_or("Главное окно не найдено")?;
    let (tx, rx) = mpsc::channel::<Result<T, String>>();
    let fail = tx.clone();
    webview
        .with_webview(move |pw| unsafe {
            let profile = pw
                .controller()
                .CoreWebView2()
                .and_then(|c| c.cast::<ICoreWebView2_13>())
                .and_then(|c| c.Profile())
                .and_then(|p| p.cast::<ICoreWebView2Profile7>());
            match profile {
                Ok(p) => f(p, tx),
                Err(_) => {
                    let _ = fail.send(Err("Эта версия WebView2 не поддерживает расширения. Обновите Microsoft Edge WebView2".into()));
                }
            }
        })
        .map_err(|e| e.to_string())?;
    rx.recv_timeout(Duration::from_secs(30)).map_err(|_| "Расширения не ответили".to_string())?
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExtInfo {
    /// The id WebView2 gave the extension (used in chrome-extension:// links).
    id: String,
    name: String,
    enabled: bool,
    version: String,
    /// The extension's own icon as a data: URL.
    icon: Option<String>,
    /// Page to open from the browser: its popup or its settings.
    page: Option<String>,
    /// Its popup (the window under its toolbar button), if it has one.
    popup: Option<String>,
}

unsafe fn ext_info(ext: &ICoreWebView2BrowserExtension) -> (String, String, bool) {
    let mut id = PWSTR::null();
    let mut name = PWSTR::null();
    let mut on = BOOL(0);
    let _ = ext.Id(&mut id);
    let _ = ext.Name(&mut name);
    let _ = ext.IsEnabled(&mut on);
    (take_pwstr(id), take_pwstr(name), on.as_bool())
}

/// The manifest of the unpacked extension whose name matches (WebView2 ids
/// differ from Web Store ids, so folders are matched by manifest name).
fn manifests() -> Vec<(PathBuf, serde_json::Value)> {
    let Some(root) = ext_root() else { return vec![] };
    let Ok(rd) = std::fs::read_dir(root) else { return vec![] };
    rd.flatten()
        .filter_map(|e| {
            let dir = e.path();
            let raw = std::fs::read(dir.join("manifest.json")).ok()?;
            let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw).to_vec();
            Some((dir, serde_json::from_slice(&raw).ok()?))
        })
        .collect()
}

/// Resolves `__MSG_name__` names from the extension's locale files.
fn real_name(dir: &std::path::Path, m: &serde_json::Value) -> String {
    let name = m["name"].as_str().unwrap_or("").to_string();
    let Some(key) = name.strip_prefix("__MSG_").and_then(|n| n.strip_suffix("__")) else { return name };
    let default = m["default_locale"].as_str().unwrap_or("en");
    for loc in ["ru", default, "en"] {
        if let Ok(raw) = std::fs::read(dir.join("_locales").join(loc).join("messages.json")) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&raw) {
                if let Some(obj) = v.as_object() {
                    if let Some((_, val)) = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
                        if let Some(s) = val["message"].as_str() {
                            return s.to_string();
                        }
                    }
                }
            }
        }
    }
    name
}

fn icon_data(dir: &std::path::Path, m: &serde_json::Value) -> Option<String> {
    let icons = m["icons"].as_object()?;
    let mut best: Vec<(u32, &str)> = icons.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?))).collect();
    // Closest to 48 px, bigger first.
    best.sort_by_key(|(s, _)| if *s >= 48 { *s - 48 } else { 1000 + 48 - *s });
    let (_, file) = best.first()?;
    let path = dir.join(file.trim_start_matches('/'));
    let bytes = std::fs::read(&path).ok()?;
    if bytes.len() > 300_000 {
        return None;
    }
    let mime = if file.ends_with(".svg") { "image/svg+xml" } else if file.ends_with(".jpg") || file.ends_with(".jpeg") { "image/jpeg" } else { "image/png" };
    Some(format!("data:{mime};base64,{}", base64(&bytes)))
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn popup_of(m: &serde_json::Value) -> Option<String> {
    [&m["action"]["default_popup"], &m["browser_action"]["default_popup"], &m["page_action"]["default_popup"]]
        .into_iter()
        .find_map(|v| v.as_str().filter(|s| !s.is_empty()).map(|s| s.trim_start_matches('/').to_string()))
}

fn page_of(m: &serde_json::Value) -> Option<String> {
    [
        &m["action"]["default_popup"],
        &m["browser_action"]["default_popup"],
        &m["options_ui"]["page"],
        &m["options_page"],
    ]
    .into_iter()
    .find_map(|v| v.as_str().filter(|s| !s.is_empty()).map(|s| s.trim_start_matches('/').to_string()))
}

#[tauri::command(async)]
pub fn ext_list(app: AppHandle) -> Result<Vec<ExtInfo>, String> {
    let list = with_profile(&app, |profile, tx| unsafe {
        let done = tx.clone();
        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |res, list| {
            let mut out = Vec::new();
            if let (true, Some(list)) = (res.is_ok(), list) {
                let mut n = 0u32;
                let _ = list.Count(&mut n);
                for i in 0..n {
                    if let Ok(ext) = list.GetValueAtIndex(i) {
                        out.push(ext_info(&ext));
                    }
                }
            }
            let _ = done.send(Ok(out));
            Ok(())
        }));
        if profile.GetBrowserExtensions(&handler).is_err() {
            let _ = tx.send(Ok(Vec::new()));
        }
    })?;
    let mans = manifests();
    Ok(list
        .into_iter()
        .map(|(id, name, enabled)| {
            let found = mans.iter().find(|(d, m)| real_name(d, m) == name || m["name"].as_str() == Some(name.as_str()));
            ExtInfo {
                id,
                name,
                enabled,
                version: found.and_then(|(_, m)| m["version"].as_str().map(String::from)).unwrap_or_default(),
                icon: found.and_then(|(d, m)| icon_data(d, m)),
                page: found.and_then(|(_, m)| page_of(m)),
                popup: found.and_then(|(_, m)| popup_of(m)),
            }
        })
        .collect())
}

/// Unpacks a CRX (version 2 or 3) into `dir`.
fn unpack_crx(crx: &[u8], dir: &std::path::Path) -> Result<(), String> {
    if crx.len() < 16 || &crx[..4] != b"Cr24" {
        return Err("Скачанный файл не похож на расширение".into());
    }
    let u32_at = |i: usize| u32::from_le_bytes([crx[i], crx[i + 1], crx[i + 2], crx[i + 3]]) as usize;
    let start = match u32_at(4) {
        3 => 12 + u32_at(8),
        2 => 16 + u32_at(8) + u32_at(12),
        _ => return Err("Неизвестный формат расширения".into()),
    };
    let zip = crx.get(start..).ok_or("Расширение повреждено")?;
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let zpath = dir.with_extension("zip");
    std::fs::write(&zpath, zip).map_err(|e| e.to_string())?;
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("tar.exe");
    let ok = hidden(&mut std::process::Command::new(tar))
        .arg("-xf")
        .arg(&zpath)
        .arg("-C")
        .arg(dir)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::fs::remove_file(&zpath);
    if !ok || !dir.join("manifest.json").exists() {
        let _ = std::fs::remove_dir_all(dir);
        return Err("Не удалось распаковать расширение".into());
    }
    // Chrome-only signature data; WebView2 does not need it.
    let _ = std::fs::remove_dir_all(dir.join("_metadata"));
    Ok(())
}

/// Installs an extension from a Chrome Web Store link (or its id).
#[tauri::command(async)]
pub fn ext_install(app: AppHandle, input: String) -> Result<String, String> {
    let id = store_id(&input).ok_or("Нужна ссылка на расширение из Chrome Web Store (chromewebstore.google.com/detail/…)")?;
    let root = ext_root().ok_or("Нет папки данных")?;
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let url = format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={PROD_VERSION}&acceptformat=crx2,crx3&x=id%3D{id}%26uc"
    );
    let out = hidden(&mut std::process::Command::new("curl.exe"))
        .args(["-s", "-f", "-L", "--max-time", "120"])
        .arg(&url)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err("Не удалось скачать расширение из Chrome Web Store".into());
    }
    let dir = root.join(&id);
    unpack_crx(&out.stdout, &dir)?;
    let path = dir.to_string_lossy().to_string();
    with_profile(&app, move |profile, tx| unsafe {
        let done = tx.clone();
        let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |res, ext| {
            let r = match (res, ext) {
                (Ok(()), Some(ext)) => Ok(ext_info(&ext).1),
                (Err(e), _) => Err(format!("Расширение не установилось: {}", e.message())),
                _ => Err("Расширение не установилось".into()),
            };
            let _ = done.send(r);
            Ok(())
        }));
        if let Err(e) = profile.AddBrowserExtension(&HSTRING::from(path.as_str()), &handler) {
            let _ = tx.send(Err(format!("Расширение не установилось: {}", e.message())));
        }
    })
}

/// Finds an installed extension by its WebView2 id and acts on it.
fn with_ext(
    app: &AppHandle,
    id: String,
    act: impl FnOnce(ICoreWebView2BrowserExtension, mpsc::Sender<Result<(), String>>) + Send + 'static,
) -> Result<(), String> {
    with_profile(app, move |profile, tx| unsafe {
        let done = tx.clone();
        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
            let mut found = None;
            if let Some(list) = list {
                let mut n = 0u32;
                let _ = list.Count(&mut n);
                for i in 0..n {
                    if let Ok(ext) = list.GetValueAtIndex(i) {
                        if ext_info(&ext).0 == id {
                            found = Some(ext);
                            break;
                        }
                    }
                }
            }
            match found {
                Some(ext) => act(ext, done),
                None => {
                    let _ = done.send(Err("Расширение не найдено".into()));
                }
            }
            Ok(())
        }));
        if profile.GetBrowserExtensions(&handler).is_err() {
            let _ = tx.send(Err("Расширения недоступны".into()));
        }
    })
}

#[tauri::command(async)]
pub fn ext_remove(app: AppHandle, id: String, name: String) -> Result<(), String> {
    with_ext(&app, id, |ext, tx| unsafe {
        let done = tx.clone();
        let handler = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |res| {
            let _ = done.send(res.map_err(|e| e.message().to_string()));
            Ok(())
        }));
        if ext.Remove(&handler).is_err() {
            let _ = tx.send(Err("Не удалось удалить расширение".into()));
        }
    })?;
    // Delete its unpacked files too.
    for (dir, m) in manifests() {
        if real_name(&dir, &m) == name || m["name"].as_str() == Some(name.as_str()) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    Ok(())
}

#[tauri::command(async)]
pub fn ext_enable(app: AppHandle, id: String, on: bool) -> Result<(), String> {
    with_ext(&app, id, move |ext, tx| unsafe {
        let done = tx.clone();
        let handler = BrowserExtensionEnableCompletedHandler::create(Box::new(move |res| {
            let _ = done.send(res.map_err(|e| e.message().to_string()));
            Ok(())
        }));
        if ext.Enable(on, &handler).is_err() {
            let _ = tx.send(Err("Не удалось переключить расширение".into()));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Downloads and unpacks a real extension (`OTTERIUM_CRX_TEST_DIR`).
    #[test]
    fn real_crx() {
        let Some(dir) = std::env::var_os("OTTERIUM_CRX_TEST_DIR") else { return };
        for id in ["eimadpbcbfnmbkopoojfekhnkhdbieeh", "ddkjiahejlhfcafbddmgiahcphecmpfh"] {
            let url = format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion={PROD_VERSION}&acceptformat=crx2,crx3&x=id%3D{id}%26uc");
            let out = std::process::Command::new("curl.exe").args(["-s", "-f", "-L", "--max-time", "120"]).arg(&url).output().unwrap();
            assert!(out.status.success(), "download {id}");
            let d = std::path::Path::new(&dir).join(id);
            unpack_crx(&out.stdout, &d).unwrap();
            let raw = std::fs::read(d.join("manifest.json")).unwrap();
            let m: serde_json::Value = serde_json::from_slice(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw)).unwrap();
            println!("{id}: name={} mv={} page={:?} icon={}", real_name(&d, &m), m["manifest_version"], page_of(&m), icon_data(&d, &m).map(|i| i.len()).unwrap_or(0));
        }
    }

    #[test]
    fn ids() {
        assert_eq!(
            store_id("https://chromewebstore.google.com/detail/ublock-origin-lite/ddkjiahejlhfcafbddmgiahcphecmpfh").as_deref(),
            Some("ddkjiahejlhfcafbddmgiahcphecmpfh")
        );
        assert_eq!(
            store_id("https://chrome.google.com/webstore/detail/dark-reader/eimadpbcbfnmbkopoojfekhnkhdbieeh?hl=ru").as_deref(),
            Some("eimadpbcbfnmbkopoojfekhnkhdbieeh")
        );
        assert_eq!(store_id("eimadpbcbfnmbkopoojfekhnkhdbieeh").as_deref(), Some("eimadpbcbfnmbkopoojfekhnkhdbieeh"));
        assert!(store_id("https://example.com/detail/eimadpbcbfnmbkopoojfekhnkhdbieeh").is_none());
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
    }
}
