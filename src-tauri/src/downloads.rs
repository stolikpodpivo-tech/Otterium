//! Downloads: Otterium's own engine instead of the Edge one.
//!
//! When a page starts a download (http/https), Otterium takes its address,
//! cookies, browser name and the page it came from, cancels the WebView2
//! download and fetches the file itself with the system curl into
//! `<file>.otpart`. That makes every download resumable:
//! * pause and continue pick up where they stopped (HTTP Range);
//! * when the internet drops, the download waits and goes on by itself when
//!   it comes back;
//! * the list is saved on disk, so after a restart, a crash or a power cut
//!   unfinished files continue from where they were.
//! Downloads a page makes itself (blob:, data:) stay with WebView2.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
#[cfg(windows)]
use webview2_com::Microsoft::Web::WebView2::Win32::*;
#[cfg(windows)]
use webview2_com::{take_pwstr, BytesReceivedChangedEventHandler, DownloadStartingEventHandler, GetCookiesCompletedHandler, StateChangedEventHandler};
#[cfg(windows)]
use windows_core::{Interface, PWSTR};

/// What the main window sees.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: u64,
    pub url: String,
    pub path: String,
    pub name: String,
    pub total: i64,
    pub received: i64,
    /// progress, waiting (no internet), paused, done, failed, canceled
    pub state: String,
    pub error: String,
    pub started: i64,
    /// How it is fetched: "" (not chosen yet), "direct" or a server name.
    pub route: String,
    pub country: String,
}

/// A download as kept on disk (with what it takes to ask the server again).
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Job {
    id: u64,
    url: String,
    path: String,
    total: i64,
    received: i64,
    state: String,
    error: String,
    started: i64,
    ua: String,
    referer: String,
    cookie: String,
    /// Handled by WebView2 (blob:, data:): cannot be resumed by Otterium.
    native: bool,
    route: String,
    country: String,
}

impl Job {
    fn view(&self) -> Download {
        Download {
            id: self.id,
            url: self.url.clone(),
            path: self.path.clone(),
            name: file_name(&self.path),
            total: self.total,
            received: self.received,
            state: self.state.clone(),
            error: self.error.clone(),
            started: self.started,
            route: self.route.clone(),
            country: self.country.clone(),
        }
    }
    fn part(&self) -> PathBuf {
        PathBuf::from(format!("{}.otpart", self.path))
    }
    fn active(&self) -> bool {
        matches!(self.state.as_str(), "progress" | "waiting")
    }
}

static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());
static RUNNING: Mutex<Option<std::collections::HashSet<u64>>> = Mutex::new(None);
static LAST_SAVE: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_EMIT: Mutex<Option<Instant>> = Mutex::new(None);
const MAX_KEPT: usize = 80;

#[cfg(windows)]
thread_local! {
    // Downloads WebView2 keeps (blob:, data:) live on the UI thread.
    static OPS: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>> = RefCell::new(HashMap::new());
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
}

fn store_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("downloads.json"))
}

fn save(app: &AppHandle) {
    let Some(file) = store_file(app) else { return };
    let list = JOBS.lock().map(|l| l.clone()).unwrap_or_default();
    if let Ok(raw) = serde_json::to_vec(&list) {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = file.with_extension("json.tmp");
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    }
    if let Ok(mut t) = LAST_SAVE.lock() {
        *t = Some(Instant::now());
    }
}

fn emit(app: &AppHandle) {
    let list: Vec<Download> = JOBS.lock().map(|l| l.iter().map(Job::view).collect()).unwrap_or_default();
    let _ = app.emit_to("main", "downloads", list);
}

/// Sends the list now, or at most four times a second while bytes flow.
fn changed(app: &AppHandle, important: bool) {
    let due = LAST_EMIT.lock().map(|mut t| {
        let ok = important || t.is_none_or(|t| t.elapsed() > Duration::from_millis(250));
        if ok {
            *t = Some(Instant::now());
        }
        ok
    });
    if due.unwrap_or(true) {
        emit(app);
    }
    let save_due = important || LAST_SAVE.lock().map(|t| t.is_none_or(|t| t.elapsed() > Duration::from_secs(3))).unwrap_or(true);
    if save_due {
        save(app);
    }
}

fn update(id: u64, f: impl FnOnce(&mut Job)) -> Option<Job> {
    let mut l = JOBS.lock().ok()?;
    let j = l.iter_mut().find(|j| j.id == id)?;
    f(j);
    Some(j.clone())
}

fn job(id: u64) -> Option<Job> {
    JOBS.lock().ok()?.iter().find(|j| j.id == id).cloned()
}

fn next_id() -> u64 {
    let now = chrono::Utc::now().timestamp_millis() as u64;
    let max = JOBS.lock().map(|l| l.iter().map(|j| j.id).max().unwrap_or(0)).unwrap_or(0);
    now.max(max + 1)
}

fn add(app: &AppHandle, job: Job) {
    if let Ok(mut l) = JOBS.lock() {
        l.insert(0, job);
        // Old finished entries go first when the list is long.
        while l.len() > MAX_KEPT {
            match l.iter().rposition(|j| !j.active() && j.state != "paused") {
                Some(i) => {
                    l.remove(i);
                }
                None => break,
            }
        }
    }
    changed(app, true);
}

/// A name that is not taken yet: "file (1).zip".
fn free_path(path: &str) -> String {
    let p = Path::new(path);
    if !p.exists() && !PathBuf::from(format!("{path}.otpart")).exists() {
        return path.to_string();
    }
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
    for n in 1..1000 {
        let c = dir.join(format!("{stem} ({n}){ext}"));
        let s = c.to_string_lossy().to_string();
        if !c.exists() && !PathBuf::from(format!("{s}.otpart")).exists() {
            return s;
        }
    }
    path.to_string()
}

// ---------------------------------------------------------------------------
// The engine
// ---------------------------------------------------------------------------

fn curl() -> std::process::Command {
    let mut cmd = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Below this size the file comes faster than the routes can be measured.
const PROBE_FROM: i64 = 8 * 1024 * 1024;

/// Bytes a second one route gives for this file (0: does not work).
fn probe(j: &Job, proxy: Option<&str>, from: i64) -> f64 {
    let mut cmd = curl();
    cmd.args(["-s", "-L", "--ssl-no-revoke", "--connect-timeout", "4", "--max-time", "5", "-o", "NUL", "-w", "%{http_code} %{speed_download}"]);
    cmd.arg("-r").arg(format!("{}-{}", from, from + 4 * 1024 * 1024 - 1));
    if !j.ua.is_empty() {
        cmd.args(["-A", &j.ua]);
    }
    if !j.referer.is_empty() {
        cmd.args(["-e", &j.referer]);
    }
    if !j.cookie.is_empty() {
        cmd.arg("-H").arg(format!("Cookie: {}", j.cookie));
    }
    if let Some(p) = proxy {
        cmd.args(["-x", p]);
    }
    cmd.arg(&j.url);
    let Ok(out) = cmd.output() else { return 0.0 };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut it = text.split_whitespace();
    let code: u32 = it.next().and_then(|c| c.parse().ok()).unwrap_or(0);
    let speed: f64 = it.next().and_then(|c| c.parse().ok()).unwrap_or(0.0);
    if code == 200 || code == 206 { speed } else { 0.0 }
}

fn setting(app: &AppHandle) -> String {
    app.state::<crate::state::AppState>().config.lock().map(|c| c.download_route.clone()).unwrap_or_else(|_| "auto".into())
}

/// The way the user chose in the settings, or the quickest one ("auto"):
/// direct or through a VPN server, measured at once for a few seconds.
fn choose_route(app: &AppHandle, id: u64, measure: bool) -> Option<crate::vpn::Route> {
    let j = job(id)?;
    let https = j.url.starts_with("https://");
    match setting(app).as_str() {
        "direct" => return crate::vpn::download_routes(0, https).into_iter().next(),
        "vpn" => {
            // The browser's VPN server, or (with the VPN off) the quickest one.
            let mut routes = crate::vpn::download_routes(if crate::vpn::is_on() { 0 } else { 1 }, true);
            if routes.len() > 1 {
                return Some(routes.swap_remove(1));
            }
            return routes.into_iter().next();
        }
        "browser" => {
            let mut routes = crate::vpn::download_routes(0, https);
            let i = if crate::vpn::is_on() && routes.len() > 1 { 1 } else { 0 };
            return Some(routes.swap_remove(i));
        }
        _ => {}
    }
    let big = measure && (j.total == 0 || j.total - j.received >= PROBE_FROM);
    let mut routes = crate::vpn::download_routes(if big { 3 } else { 0 }, https);
    if routes.len() > 1 && big {
        update(id, |x| x.route.clear());
        changed(app, true);
        let from = std::fs::metadata(j.part()).map(|m| m.len() as i64).unwrap_or(0);
        let speeds: Vec<f64> = std::thread::scope(|sc| {
            let hs: Vec<_> = routes.iter().map(|r| { let p = r.proxy.clone(); let j = &j; sc.spawn(move || probe(j, p.as_deref(), from)) }).collect();
            hs.into_iter().map(|h| h.join().unwrap_or(0.0)).collect()
        });
        // The browser's own way wins unless another is clearly faster.
        let default = if crate::vpn::is_on() && routes.len() > 1 { 1 } else { 0 };
        let mut best = default;
        for (i, s) in speeds.iter().enumerate() {
            if *s > speeds[best] * 1.25 {
                best = i;
            }
        }
        if speeds.iter().all(|s| *s <= 0.0) {
            best = default;
        }
        let r = routes.swap_remove(best);
        drop(routes); // stops the servers that lost
        Some(r)
    } else {
        // A small file: the browser's own way.
        let i = if crate::vpn::is_on() && routes.len() > 1 { 1 } else { 0 };
        Some(routes.swap_remove(i))
    }
}

/// Starts (or continues) download `id` in the background, once.
fn start(app: &AppHandle, id: u64) {
    {
        let mut r = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        let set = r.get_or_insert_with(Default::default);
        if !set.insert(id) {
            return; // already running: no second copy
        }
    }
    update(id, |j| {
        j.state = "progress".into();
        j.error.clear();
    });
    changed(app, true);
    let app = app.clone();
    std::thread::spawn(move || {
        run(&app, id);
        if let Ok(mut r) = RUNNING.lock() {
            if let Some(set) = r.as_mut() {
                set.remove(&id);
            }
        }
    });
}

enum Outcome {
    Done,
    Stopped,
    Network,
    NoRange,
    Failed(String),
}

fn run(app: &AppHandle, id: u64) {
    let mut fresh_tries = 0;
    let mut route: Option<crate::vpn::Route> = None;
    // While the internet is down, do not start test servers again and again.
    let mut offline = 0u32;
    loop {
        let Some(j) = job(id) else { return };
        if !j.active() {
            return; // paused or canceled meanwhile
        }
        if route.is_none() {
            route = choose_route(app, id, offline < 2);
            let (label, country) = route.as_ref().map(|r| (if r.proxy.is_none() { "direct".to_string() } else { r.label.clone() }, r.country.clone())).unwrap_or_default();
            update(id, |x| { x.route = label; x.country = country; });
            changed(app, true);
            if !job(id).is_some_and(|x| x.active()) {
                return;
            }
        }
        let j = job(id).unwrap_or(j);
        let proxy = route.as_ref().and_then(|r| r.proxy.clone());
        let before = j.received;
        let outcome = fetch(app, &j, proxy.as_deref());
        if job(id).is_some_and(|x| x.received > before) {
            offline = 0;
        }
        match outcome {
            Outcome::Done => {
                let part = j.part();
                let target = if Path::new(&j.path).exists() { free_path(&j.path) } else { j.path.clone() };
                let ok = std::fs::rename(&part, &target).is_ok();
                let size = std::fs::metadata(&target).map(|m| m.len() as i64).unwrap_or(j.received);
                update(id, |x| {
                    if ok {
                        x.state = "done".into();
                        x.path = target.clone();
                        x.received = size;
                        x.total = size;
                        x.cookie.clear();
                    } else {
                        x.state = "failed".into();
                        x.error = "Не удалось сохранить файл".into();
                    }
                });
                changed(app, true);
                let _ = app.emit_to("main", "download-done", id);
                return;
            }
            Outcome::Stopped => return,
            Outcome::NoRange => {
                // The server cannot continue from the middle: start over.
                fresh_tries += 1;
                let _ = std::fs::remove_file(j.part());
                update(id, |x| x.received = 0);
                if fresh_tries > 2 {
                    update(id, |x| {
                        x.state = "failed".into();
                        x.error = "Сервер не даёт докачать файл".into();
                    });
                    changed(app, true);
                    return;
                }
            }
            Outcome::Network => {
                // This way broke: pick again (another may work).
                route = None;
                offline += 1;
                // No internet: wait and try again until it is back.
                if update(id, |x| if x.state == "progress" { x.state = "waiting".into() }).is_none_or(|x| x.state != "waiting") {
                    return;
                }
                changed(app, true);
                for _ in 0..10 {
                    std::thread::sleep(Duration::from_millis(500));
                    if job(id).is_none_or(|x| x.state != "waiting") {
                        return;
                    }
                }
                update(id, |x| if x.state == "waiting" { x.state = "progress".into() });
                changed(app, true);
            }
            Outcome::Failed(why) => {
                update(id, |x| {
                    if x.active() {
                        x.state = "failed".into();
                        x.error = why;
                    }
                });
                changed(app, true);
                return;
            }
        }
    }
}

/// One curl run; follows the file size for progress.
fn fetch(app: &AppHandle, j: &Job, proxy: Option<&str>) -> Outcome {
    let part = j.part();
    let have = std::fs::metadata(&part).map(|m| m.len() as i64).unwrap_or(0);
    if j.total > 0 && have >= j.total {
        return Outcome::Done;
    }
    let mut cmd = curl();
    cmd.args(["-s", "-S", "-L", "-f", "--ssl-no-revoke", "--compressed", "--connect-timeout", "15", "--speed-limit", "1", "--speed-time", "40", "-D", "-"]);
    if have > 0 {
        cmd.args(["-C", "-"]);
    }
    if !j.ua.is_empty() {
        cmd.args(["-A", &j.ua]);
    }
    if !j.referer.is_empty() {
        cmd.args(["-e", &j.referer]);
    }
    if !j.cookie.is_empty() {
        cmd.arg("-H").arg(format!("Cookie: {}", j.cookie));
    }
    if let Some(p) = proxy {
        cmd.args(["-x", p]);
    }
    cmd.arg("-o").arg(&part).arg(&j.url);
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Outcome::Failed(format!("Не удалось начать загрузку: {e}")),
    };
    crate::vpn::kill_with_browser(&child);
    // Response headers (stdout): the full size of the file.
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let id = j.id;
    let offset = have;
    let headers = std::thread::spawn(move || {
        let mut total: Option<i64> = None;
        let mut status = 0u32;
        if let Some(out) = stdout {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                let l = line.trim();
                let low = l.to_ascii_lowercase();
                if low.starts_with("http/") {
                    status = l.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
                } else if let Some(v) = low.strip_prefix("content-range:") {
                    if let Some(t) = v.rsplit('/').next().and_then(|t| t.trim().parse::<i64>().ok()) {
                        total = Some(t);
                    }
                } else if let Some(v) = low.strip_prefix("content-length:") {
                    if let Ok(n) = v.trim().parse::<i64>() {
                        if status == 200 {
                            total = Some(n);
                        } else if status == 206 && total.is_none() {
                            total = Some(n + offset);
                        }
                    }
                }
                if let Some(t) = total {
                    update(id, |x| x.total = t);
                }
            }
        }
        status
    });
    let errors = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut e) = stderr {
            let _ = std::io::Read::read_to_string(&mut e, &mut s);
        }
        s
    });
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let size = std::fs::metadata(&part).map(|m| m.len() as i64).unwrap_or(0);
        let still = update(id, |x| x.received = size).is_some_and(|x| x.active());
        changed(app, false);
        if !still {
            let _ = child.kill();
            let _ = child.wait();
            return Outcome::Stopped;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let code = status.code().unwrap_or(-1);
                let http = headers.join().unwrap_or(0);
                let err = errors.join().unwrap_or_default();
                let size = std::fs::metadata(&part).map(|m| m.len() as i64).unwrap_or(0);
                update(id, |x| x.received = size);
                return match code {
                    0 => Outcome::Done,
                    33 | 36 => Outcome::NoRange,
                    // 416: asked past the end — the file is already whole.
                    22 if http == 416 => Outcome::Done,
                    5 | 6 | 7 | 18 | 28 | 35 | 52 | 55 | 56 | 92 | 97 => Outcome::Network,
                    22 => Outcome::Failed(if http == 403 || http == 401 || http == 410 {
                        "Ссылка устарела: скачайте файл заново со страницы".into()
                    } else if http > 0 {
                        format!("Сервер ответил ошибкой {http}")
                    } else {
                        "Сервер ответил ошибкой".into()
                    }),
                    23 => Outcome::Failed("Не удалось записать файл: проверьте место на диске".into()),
                    _ => Outcome::Failed(err.lines().last().unwrap_or("Ошибка загрузки").trim().trim_start_matches("curl: ").to_string()),
                };
            }
            Ok(None) => {}
            Err(_) => return Outcome::Network,
        }
    }
}

/// Loads the saved list at start. Downloads that were running when the
/// browser closed (or the power went off) continue by themselves.
pub fn init(app: &AppHandle) {
    let Some(file) = store_file(app) else { return };
    let list: Vec<Job> = std::fs::read(&file).ok().and_then(|r| serde_json::from_slice(&r).ok()).unwrap_or_default();
    let mut resume = Vec::new();
    {
        let Ok(mut l) = JOBS.lock() else { return };
        *l = list;
        for j in l.iter_mut() {
            if j.native && matches!(j.state.as_str(), "progress" | "waiting" | "paused") {
                j.state = "failed".into();
                j.error = "Загрузка прервалась вместе с браузером".into();
            } else if j.active() {
                j.received = std::fs::metadata(j.part()).map(|m| m.len() as i64).unwrap_or(0);
                resume.push(j.id);
            } else if j.state == "paused" {
                j.received = std::fs::metadata(j.part()).map(|m| m.len() as i64).unwrap_or(0);
            }
        }
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // Let the window come up first.
        std::thread::sleep(Duration::from_secs(2));
        for id in resume {
            start(&app, id);
        }
        emit(&app);
    });
}

// ---------------------------------------------------------------------------
// WebView2
// ---------------------------------------------------------------------------

#[cfg(windows)]
unsafe fn text(f: impl FnOnce(*mut PWSTR) -> windows_core::Result<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
}

/// Hooks the downloads of one page view (called on the UI thread).
#[cfg(windows)]
pub fn attach(app: &AppHandle, core: &ICoreWebView2) {
    let Ok(core4) = core.cast::<ICoreWebView2_4>() else { return };
    let app = app.clone();
    let core_main = core.clone();
    let mut token = 0i64;
    unsafe {
        let _ = core4.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                // Our list replaces the Edge download bubble.
                let _ = args.SetHandled(true);
                let Ok(op) = args.DownloadOperation() else { return Ok(()) };
                let url = text(|p| op.Uri(p));
                let mut path = text(|p| args.ResultFilePath(p));
                let dir = app.state::<crate::state::AppState>().config.lock().map(|c| c.download_dir.clone()).unwrap_or_default();
                if !dir.is_empty() && Path::new(&dir).is_dir() {
                    path = Path::new(&dir).join(file_name(&path)).to_string_lossy().to_string();
                    let _ = args.SetResultFilePath(&windows_core::HSTRING::from(path.as_str()));
                }
                let mut total = 0i64;
                let _ = op.TotalBytesToReceive(&mut total);
                let web = url.starts_with("http://") || url.starts_with("https://");
                if !web {
                    native(&app, op, url, path, total);
                    return Ok(());
                }
                // Our engine: the same request with the page's cookies.
                let ua = core_main.Settings().ok().and_then(|s| s.cast::<ICoreWebView2Settings2>().ok()).map(|s| text(|p| s.UserAgent(p))).unwrap_or_default();
                let referer = text(|p| core_main.Source(p));
                let Ok(deferral) = args.GetDeferral() else { return Ok(()) };
                let _ = args.SetCancel(true);
                let a = app.clone();
                let make = move |cookie: String| {
                    let path = free_path(&path);
                    let id = next_id();
                    add(&a, Job {
                        id,
                        url: url.clone(),
                        path,
                        total: total.max(0),
                        received: 0,
                        state: "progress".into(),
                        error: String::new(),
                        started: chrono::Utc::now().timestamp_millis(),
                        ua: ua.clone(),
                        referer: referer.clone(),
                        cookie,
                        native: false,
                        route: String::new(),
                        country: String::new(),
                    });
                    start(&a, id);
                    let _ = a.emit_to("main", "download-started", id);
                };
                let manager = core_main.cast::<ICoreWebView2_2>().ok().and_then(|c| c.CookieManager().ok());
                let target = text(|p| op.Uri(p));
                let wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
                let asked = manager.map(|m| {
                    let d = deferral.clone();
                    let make = make.clone();
                    m.GetCookies(
                        windows_core::PCWSTR(wide.as_ptr()),
                        &GetCookiesCompletedHandler::create(Box::new(move |_, list| {
                            let mut parts = Vec::new();
                            if let Some(list) = list {
                                let mut n = 0u32;
                                let _ = list.Count(&mut n);
                                for i in 0..n {
                                    if let Ok(c) = list.GetValueAtIndex(i) {
                                        parts.push(format!("{}={}", text(|p| c.Name(p)), text(|p| c.Value(p))));
                                    }
                                }
                            }
                            let _ = d.Complete();
                            make(parts.join("; "));
                            Ok(())
                        })),
                    )
                    .is_ok()
                });
                if asked != Some(true) {
                    let _ = deferral.Complete();
                    make(String::new());
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

/// A download WebView2 keeps (generated by the page itself).
#[cfg(windows)]
unsafe fn native(app: &AppHandle, op: ICoreWebView2DownloadOperation, url: String, path: String, total: i64) {
    let id = next_id();
    add(app, Job {
        id,
        url: if url.len() > 300 { String::new() } else { url },
        path,
        total: total.max(0),
        state: "progress".into(),
        started: chrono::Utc::now().timestamp_millis(),
        native: true,
        ..Default::default()
    });
    let _ = app.emit_to("main", "download-started", id);
    OPS.with(|o| o.borrow_mut().insert(id, op.clone()));
    let read = |op: &ICoreWebView2DownloadOperation| {
        let mut st = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
        let _ = op.State(&mut st);
        let mut total = 0i64;
        let _ = op.TotalBytesToReceive(&mut total);
        let mut got = 0i64;
        let _ = op.BytesReceived(&mut got);
        let state = if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
            "done"
        } else if st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
            let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
            let _ = op.InterruptReason(&mut why);
            if why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED { "canceled" } else { "failed" }
        } else {
            "progress"
        };
        (state, total, got)
    };
    let a = app.clone();
    let mut t = 0i64;
    let _ = op.add_BytesReceivedChanged(
        &BytesReceivedChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(op) = sender {
                let (_, total, got) = read(&op);
                update(id, |j| { j.received = got; j.total = total.max(0); });
                changed(&a, false);
            }
            Ok(())
        })),
        &mut t,
    );
    let a = app.clone();
    let _ = op.add_StateChanged(
        &StateChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(op) = sender {
                let (state, total, got) = read(&op);
                let path = text(|p| op.ResultFilePath(p));
                update(id, |j| {
                    j.state = state.into();
                    j.total = total.max(0);
                    j.received = got;
                    if !path.is_empty() {
                        j.path = path;
                    }
                });
                if state != "progress" {
                    OPS.with(|o| o.borrow_mut().remove(&id));
                }
                changed(&a, true);
            }
            Ok(())
        })),
        &mut t,
    );
}

/// Linux: a page asked to download `url`; our engine takes it over (the
/// engine's own download is cancelled by the caller).
#[cfg(not(windows))]
pub fn take_over(app: &AppHandle, url: &str, referer: &str, suggested: &Path) {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    let name = suggested
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .or_else(|| url::Url::parse(url).ok().and_then(|u| u.path_segments()?.last().map(|s| s.to_string())).filter(|n| !n.is_empty()))
        .unwrap_or_else(|| "download".into());
    let dir = app.state::<crate::state::AppState>().config.lock().map(|c| c.download_dir.clone()).unwrap_or_default();
    let dir = if !dir.is_empty() && Path::new(&dir).is_dir() { dir } else { downloads_default_dir() };
    let _ = std::fs::create_dir_all(&dir);
    let path = free_path(&Path::new(&dir).join(name).to_string_lossy());
    let id = next_id();
    add(app, Job {
        id,
        url: url.to_string(),
        path,
        state: "progress".into(),
        started: chrono::Utc::now().timestamp_millis(),
        referer: referer.to_string(),
        ..Default::default()
    });
    start(app, id);
    let _ = app.emit_to("main", "download-started", id);
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn downloads_list() -> Vec<Download> {
    JOBS.lock().map(|l| l.iter().map(Job::view).collect()).unwrap_or_default()
}

/// pause, resume, cancel, retry, open, folder, remove, clear (finished ones).
#[tauri::command]
pub fn download_action(app: AppHandle, id: u64, action: String) -> Result<(), String> {
    let j = job(id);
    match action.as_str() {
        "pause" => {
            if j.as_ref().is_some_and(|j| j.native) {
                return Err("Эту загрузку нельзя поставить на паузу".into());
            }
            update(id, |x| if x.active() { x.state = "paused".into() });
            changed(&app, true);
        }
        "resume" | "retry" => {
            let Some(j) = j else { return Ok(()) };
            if j.native {
                return Err("Эту загрузку можно только скачать заново со страницы".into());
            }
            if action == "retry" && j.state == "failed" {
                let _ = std::fs::remove_file(j.part());
                update(id, |x| x.received = 0);
            }
            update(id, |x| x.state = "progress".into());
            start(&app, id);
        }
        "cancel" => {
            if let Some(j) = &j {
                #[cfg(windows)]
                if j.native {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        OPS.with(|o| {
                            if let Some(op) = o.borrow().get(&id) {
                                unsafe {
                                    let _ = op.Cancel();
                                }
                            }
                        });
                        changed(&a, true);
                    });
                    return Ok(());
                }
            }
            update(id, |x| x.state = "canceled".into());
            changed(&app, true);
            // The engine stops within a moment; then the piece is removed.
            if let Some(j) = j {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(900));
                    let _ = std::fs::remove_file(j.part());
                });
            }
        }
        "open" => {
            let path = j.map(|j| j.path).unwrap_or_default();
            if !Path::new(&path).exists() {
                return Err("Файл не найден: возможно, его переместили или удалили".into());
            }
            open::that(&path).map_err(|e| e.to_string())?;
        }
        "folder" => {
            let Some(j) = j else { return Ok(()) };
            let path = if Path::new(&j.path).exists() { j.path.clone() } else { j.part().to_string_lossy().to_string() };
            if Path::new(&path).exists() {
                // Explorer reads `/select,"path"` itself: a path with spaces
                // quoted as one whole argument opens Documents instead.
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn();
                }
                #[cfg(not(windows))]
                let _ = open::that(Path::new(&path).parent().unwrap_or(Path::new(&path)));
            } else if let Some(dir) = Path::new(&j.path).parent() {
                let _ = open::that(dir);
            }
        }
        "remove" => {
            if let Ok(mut l) = JOBS.lock() {
                l.retain(|x| x.id != id || x.active() || x.state == "paused");
            }
            changed(&app, true);
        }
        "clear" => {
            if let Ok(mut l) = JOBS.lock() {
                l.retain(|x| x.active() || x.state == "paused");
            }
            changed(&app, true);
        }
        _ => {}
    }
    Ok(())
}

/// The system Downloads folder (shown when no folder is chosen).
#[tauri::command]
pub fn downloads_default_dir() -> String {
    #[cfg(windows)]
    return std::env::var("USERPROFILE").map(|h| format!("{h}\\Downloads")).unwrap_or_default();
    #[cfg(not(windows))]
    return std::env::var("XDG_DOWNLOAD_DIR")
        .ok()
        .filter(|d| !d.is_empty())
        .or_else(|| std::env::var("HOME").ok().map(|h| format!("{h}/Downloads")))
        .unwrap_or_default();
}

/// Asks for a folder (the Windows folder picker). None: the user closed it.
#[tauri::command]
pub async fn pick_download_dir(app: AppHandle) -> Option<String> {
    #[cfg(windows)]
    let owner = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize).unwrap_or(0);
    #[cfg(not(windows))]
    let owner = { let _ = &app; 0 };
    tauri::async_runtime::spawn_blocking(move || pick_folder(owner)).await.ok().flatten()
}

#[cfg(windows)]
fn pick_folder(owner: isize) -> Option<String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dialog.GetOptions().ok()?;
        dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        dialog.Show(Some(HWND(owner as *mut _))).ok()?;
        let item = dialog.GetResult().ok()?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        out
    }
}
/// Linux: the desktop's folder picker (zenity on GNOME, kdialog on KDE).
#[cfg(not(windows))]
fn pick_folder(_: isize) -> Option<String> {
    let tries: [(&str, &[&str]); 2] = [
        ("zenity", &["--file-selection", "--directory"]),
        ("kdialog", &["--getexistingdirectory"]),
    ];
    for (bin, args) in tries {
        if let Ok(out) = std::process::Command::new(bin).args(args).output() {
            let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return if out.status.success() && !dir.is_empty() { Some(dir) } else { None };
        }
    }
    None
}
