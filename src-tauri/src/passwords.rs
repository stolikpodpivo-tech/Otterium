//! Password manager.
//!
//! * Storage: one file, `passwords.bin` in the app data folder. It is the JSON
//!   list of logins encrypted with Windows DPAPI for the current Windows user,
//!   the same protection Chromium uses on Windows. Nothing leaves the computer.
//! * Pages: a small script (`PAGE_SCRIPT`) runs in every web page. It asks for
//!   logins when the page has a password field and reports a submitted login.
//!   It talks to Rust through WebView2 web messages that start with `otpw:`.
//!   The site a message belongs to is always taken from WebView2 (the address
//!   of the document that sent it), never from the message itself.
//! * Logins are filled only on HTTPS pages (and http://localhost).
//! * Import: CSV files exported by Chrome, Edge, Yandex, Opera, Brave,
//!   Vivaldi, Firefox, Safari and Bitwarden.

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// Runs in the main frame of every web page.
pub const PAGE_SCRIPT: &str = include_str!("password_page.js");

const FILE: &str = "passwords.bin";
/// Extra DPAPI entropy: another program cannot decrypt the file with a bare
/// CryptUnprotectData call.
const ENTROPY: &[u8] = b"Otterium password store v1";

#[derive(Serialize, Deserialize, Default)]
struct Store {
    #[serde(default)]
    entries: Vec<Entry>,
    /// Sites where the user chose "never save".
    #[serde(default)]
    never: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Entry {
    id: String,
    origin: String,
    username: String,
    password: String,
    created: i64,
    updated: i64,
}

/// What the settings page sees: never the password itself.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordView {
    id: String,
    origin: String,
    host: String,
    username: String,
    updated: i64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OfferPayload {
    tab_id: String,
    host: String,
    username: String,
    update: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    added: usize,
    updated: usize,
    skipped: usize,
}

struct Pending {
    origin: String,
    username: String,
    password: String,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
/// Login waiting for the user's answer, per tab.
static PENDING: Mutex<Option<HashMap<String, Pending>>> = Mutex::new(None);

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn file_path(app: &AppHandle) -> PathBuf {
    app.state::<AppState>().dir.join(FILE)
}

/// `https://example.com` for any address on that site, `None` for anything
/// that is not a web page.
pub fn origin_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let host = u.host_str()?.to_ascii_lowercase();
    Some(match u.port() {
        Some(p) => format!("{}://{}:{}", u.scheme(), host, p),
        None => format!("{}://{}", u.scheme(), host),
    })
}

fn host_of(origin: &str) -> String {
    url::Url::parse(origin)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
        .unwrap_or_else(|| origin.to_string())
}

/// Whether a login saved for host `saved` is offered on host `page`: the
/// same host, or one is a subdomain of the other (`vk.com` and `id.vk.com`).
/// Sibling subdomains (`mail.google.com` and `sites.google.com`) are not.
fn same_site(page: &str, saved: &str) -> bool {
    page == saved || page.ends_with(&format!(".{saved}")) || saved.ends_with(&format!(".{page}"))
}

/// Pages where filling a password is allowed.
fn secure(origin: &str) -> bool {
    origin.starts_with("https://")
        || origin == "http://localhost"
        || origin.starts_with("http://localhost:")
        || origin.starts_with("http://127.0.0.1")
}

// ---------------------------------------------------------------------------
// Encrypted file
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod dpapi {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
    }

    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        v
    }

    pub fn protect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
        let (input, ent) = (blob(data), blob(entropy));
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(&input, None, Some(&ent), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                .map_err(|e| e.to_string())?;
            Ok(take(out))
        }
    }

    pub fn unprotect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
        let (input, ent) = (blob(data), blob(entropy));
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(&input, None, Some(&ent), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                .map_err(|e| e.to_string())?;
            Ok(take(out))
        }
    }
}

#[cfg(not(windows))]
mod dpapi {
    pub fn protect(_: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
        Err("Менеджер паролей пока работает только в Windows".into())
    }
    pub fn unprotect(_: &[u8], _: &[u8]) -> Result<Vec<u8>, String> {
        Err("Менеджер паролей пока работает только в Windows".into())
    }
}

fn load(path: &Path) -> Store {
    let Ok(raw) = std::fs::read(path) else { return Store::default() };
    match dpapi::unprotect(&raw, ENTROPY).ok().and_then(|plain| serde_json::from_slice(&plain).ok()) {
        Some(store) => store,
        None => {
            // Unreadable (another Windows user or a damaged file): keep it
            // aside instead of overwriting it, and start an empty store.
            let aside = path.with_extension(format!("unreadable-{}", now()));
            let _ = std::fs::rename(path, aside);
            Store::default()
        }
    }
}

fn save(path: &Path, store: &Store) -> Result<(), String> {
    let plain = serde_json::to_vec(store).map_err(|e| e.to_string())?;
    let sealed = dpapi::protect(&plain, ENTROPY)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, sealed).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Runs `f` on the store (loaded on first use) and writes it back when `f`
/// reports a change.
fn with_store<T>(app: &AppHandle, f: impl FnOnce(&mut Store) -> (T, bool)) -> Result<T, String> {
    let path = file_path(app);
    let mut guard = STORE.lock().map_err(|_| "Хранилище паролей недоступно".to_string())?;
    let store = guard.get_or_insert_with(|| load(&path));
    let (out, changed) = f(store);
    if changed {
        save(&path, store)?;
    }
    Ok(out)
}

fn upsert(store: &mut Store, origin: &str, username: &str, password: &str) -> UpsertResult {
    let t = now();
    if let Some(e) = store.entries.iter_mut().find(|e| e.origin == origin && e.username == username) {
        if e.password == password {
            return UpsertResult::Same;
        }
        e.password = password.to_string();
        e.updated = t;
        return UpsertResult::Updated;
    }
    store.entries.push(Entry {
        id: uuid::Uuid::new_v4().to_string(),
        origin: origin.to_string(),
        username: username.to_string(),
        password: password.to_string(),
        created: t,
        updated: t,
    });
    UpsertResult::Added
}

#[derive(PartialEq)]
enum UpsertResult {
    Added,
    Updated,
    Same,
}

// ---------------------------------------------------------------------------
// Messages from web pages
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct PageMessage {
    t: String,
    #[serde(default)]
    u: String,
    #[serde(default)]
    p: String,
}

fn offers_enabled(app: &AppHandle) -> bool {
    app.state::<AppState>().config.lock().map(|c| c.offer_passwords).unwrap_or(true)
}

/// Handles one `otpw:` message from the page in tab `tab_id`. `source` is the
/// address of the page, as WebView2 reports it. Returns the reply for the page.
pub fn on_page_message(app: &AppHandle, tab_id: &str, source: &str, body: &str) -> Option<String> {
    let origin = origin_of(source)?;
    let msg: PageMessage = serde_json::from_str(body).ok()?;
    match msg.t.as_str() {
        // The page shows a login form: the saved accounts for this site
        // (user names only; a password goes to the page when one is picked).
        "ask" => {
            if !secure(&origin) {
                return None;
            }
            let page = host_of(&origin);
            let items = with_store(app, |s| {
                let mut list: Vec<&Entry> = s.entries.iter().filter(|e| same_site(&page, &host_of(&e.origin))).collect();
                // This exact address first, then the newest.
                list.sort_by_key(|e| (host_of(&e.origin) != page, std::cmp::Reverse(e.updated)));
                let mut seen = std::collections::HashSet::new();
                let items: Vec<serde_json::Value> = list
                    .iter()
                    .filter(|e| seen.insert(e.username.clone()))
                    .take(20)
                    .map(|e| serde_json::json!({ "u": e.username, "h": host_of(&e.origin) }))
                    .collect();
                (items, false)
            })
            .ok()?;
            Some(format!("otpw:{}", serde_json::json!({ "t": "list", "items": items })))
        }
        // The user picked an account in the suggestion list.
        "pick" => {
            if !secure(&origin) {
                return None;
            }
            let page = host_of(&origin);
            let password = with_store(app, |s| {
                let mut list: Vec<&Entry> = s
                    .entries
                    .iter()
                    .filter(|e| e.username == msg.u && same_site(&page, &host_of(&e.origin)))
                    .collect();
                list.sort_by_key(|e| (host_of(&e.origin) != page, std::cmp::Reverse(e.updated)));
                (list.first().map(|e| e.password.clone()), false)
            })
            .ok()??;
            Some(format!("otpw:{}", serde_json::json!({ "t": "fill", "u": msg.u, "p": password })))
        }
        "save" => {
            let (username, password) = (msg.u.trim().to_string(), msg.p);
            if password.is_empty() || password.len() > 1024 || username.len() > 512 || !offers_enabled(app) {
                return None;
            }
            let (never, known) = with_store(app, |s| {
                let never = s.never.contains(&origin);
                let known = s
                    .entries
                    .iter()
                    .find(|e| e.origin == origin && e.username == username)
                    .map(|e| e.password == password);
                ((never, known), false)
            })
            .ok()?;
            if never || known == Some(true) {
                return None;
            }
            let offer = OfferPayload {
                tab_id: tab_id.to_string(),
                host: host_of(&origin),
                username: username.clone(),
                update: known.is_some(),
            };
            if let Ok(mut p) = PENDING.lock() {
                p.get_or_insert_with(HashMap::new)
                    .insert(tab_id.to_string(), Pending { origin, username, password });
            }
            let _ = app.emit_to("main", "password-offer", offer);
            None
        }
        _ => None,
    }
}

fn take_pending(tab_id: &str) -> Option<Pending> {
    PENDING.lock().ok()?.as_mut()?.remove(tab_id)
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// The user answered the "save password?" bar: `save`, `never` or `dismiss`.
#[tauri::command]
pub fn password_offer_answer(app: AppHandle, tab_id: String, answer: String) -> Result<(), String> {
    let Some(p) = take_pending(&tab_id) else { return Ok(()) };
    match answer.as_str() {
        "save" => with_store(&app, |s| {
            let r = upsert(s, &p.origin, &p.username, &p.password);
            ((), r != UpsertResult::Same)
        }),
        "never" => with_store(&app, |s| {
            if s.never.contains(&p.origin) {
                return ((), false);
            }
            s.never.push(p.origin.clone());
            ((), true)
        }),
        _ => Ok(()),
    }
}

#[tauri::command]
pub fn passwords_list(app: AppHandle) -> Result<Vec<PasswordView>, String> {
    with_store(&app, |s| {
        let mut list: Vec<PasswordView> = s
            .entries
            .iter()
            .map(|e| PasswordView {
                id: e.id.clone(),
                origin: e.origin.clone(),
                host: host_of(&e.origin),
                username: e.username.clone(),
                updated: e.updated,
            })
            .collect();
        list.sort_by(|a, b| a.host.cmp(&b.host).then(a.username.cmp(&b.username)));
        (list, false)
    })
}

#[tauri::command]
pub fn password_reveal(app: AppHandle, id: String) -> Result<String, String> {
    with_store(&app, |s| (s.entries.iter().find(|e| e.id == id).map(|e| e.password.clone()), false))?
        .ok_or_else(|| "Пароль не найден".to_string())
}

#[tauri::command]
pub fn password_delete(app: AppHandle, id: String) -> Result<(), String> {
    with_store(&app, |s| {
        let before = s.entries.len();
        s.entries.retain(|e| e.id != id);
        ((), s.entries.len() != before)
    })
}

#[tauri::command]
pub fn password_add(app: AppHandle, site: String, username: String, password: String) -> Result<(), String> {
    let site = site.trim();
    let with_scheme = if site.contains("://") { site.to_string() } else { format!("https://{site}") };
    let origin = origin_of(&with_scheme).ok_or_else(|| "Некорректный адрес сайта".to_string())?;
    if password.is_empty() {
        return Err("Введите пароль".into());
    }
    with_store(&app, |s| {
        let r = upsert(s, &origin, username.trim(), &password);
        ((), r != UpsertResult::Same)
    })
}

/// Removes every saved login and every "never save" site.
#[tauri::command]
pub fn passwords_clear(app: AppHandle) -> Result<(), String> {
    with_store(&app, |s| {
        s.entries.clear();
        s.never.clear();
        ((), true)
    })
}

/// Imports a CSV file exported by another browser or password manager.
#[tauri::command]
pub fn passwords_import_csv(app: AppHandle, text: String) -> Result<ImportResult, String> {
    let rows = parse_csv(text.trim_start_matches('\u{feff}'));
    let mut it = rows.into_iter();
    let header: Vec<String> = it
        .next()
        .ok_or_else(|| "Файл пустой".to_string())?
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let col = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
    let url_i = col(&["url", "login_uri", "website", "web site", "origin", "hostname"])
        .ok_or_else(|| "Не найден столбец с адресом сайта (url)".to_string())?;
    let user_i = col(&["username", "login_username", "login", "user", "email"]);
    let pass_i = col(&["password", "login_password"])
        .ok_or_else(|| "Не найден столбец с паролями (password)".to_string())?;

    with_store(&app, |s| {
        let mut res = ImportResult { added: 0, updated: 0, skipped: 0 };
        for row in it {
            let get = |i: usize| row.get(i).map(|v| v.trim()).unwrap_or("");
            let url = get(url_i);
            let with_scheme = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
            let (Some(origin), password) = (origin_of(&with_scheme), row.get(pass_i).map(String::as_str).unwrap_or(""))
            else {
                res.skipped += 1;
                continue;
            };
            if password.is_empty() || url.is_empty() {
                res.skipped += 1;
                continue;
            }
            let username = user_i.map(get).unwrap_or("");
            match upsert(s, &origin, username, password) {
                UpsertResult::Added => res.added += 1,
                UpsertResult::Updated => res.updated += 1,
                UpsertResult::Same => res.skipped += 1,
            }
        }
        let changed = res.added + res.updated > 0;
        (res, changed)
    })
}

/// RFC 4180 CSV: quoted fields, doubled quotes, line breaks inside quotes.
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|f| !f.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            _ => field.push(c),
        }
    }
    row.push(field);
    if row.iter().any(|f| !f.is_empty()) {
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_and_newlines() {
        let rows = parse_csv("name,url,username,password\n\"a, b\",https://x.com/login,\"u\"\"1\",\"p\nq\"\r\n");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], vec!["a, b", "https://x.com/login", "u\"1", "p\nq"]);
    }

    #[test]
    fn origins() {
        assert_eq!(origin_of("https://WWW.Example.com/a?b").as_deref(), Some("https://www.example.com"));
        assert_eq!(origin_of("http://localhost:8080/x").as_deref(), Some("http://localhost:8080"));
        assert_eq!(origin_of("android://abc@com.app/"), None);
        assert!(secure("https://a.com") && !secure("http://a.com"));
    }

    #[test]
    fn sites() {
        assert!(same_site("vk.com", "vk.com"));
        assert!(same_site("id.vk.com", "vk.com"));
        assert!(same_site("vk.com", "m.vk.com"));
        assert!(same_site(&host_of("https://www.vk.com"), &host_of("https://vk.com")));
        assert!(!same_site("mail.google.com", "sites.google.com"));
        assert!(!same_site("evilvk.com", "vk.com"));
    }

    #[test]
    fn dpapi_roundtrip() {
        let sealed = dpapi::protect(b"secret", ENTROPY).unwrap();
        assert_ne!(sealed, b"secret");
        assert_eq!(dpapi::unprotect(&sealed, ENTROPY).unwrap(), b"secret");
        assert!(dpapi::unprotect(&sealed, b"other").is_err());
    }
}
