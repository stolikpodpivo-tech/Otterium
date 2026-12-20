use crate::model::Config;
use chrono::Utc;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

const TELEGRAM_BOT: &str = "https://t.me/otterium_bot";

/// Installs a panic hook that writes a self-contained recovery page and opens it
/// in Microsoft Edge. The hook must never panic itself and must not touch any
/// application mutexes: a panic can happen while a lock is held.
pub fn install_panic_hook(app: AppHandle) {
    static FIRED: AtomicBool = AtomicBool::new(false);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !FIRED.swap(true, Ordering::SeqCst) {
            if let Ok(dir) = app.path().app_data_dir() {
                let config = Config::load(&dir);
                let message = info
                    .payload()
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| info.payload().downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "Неизвестная ошибка".to_string());
                let location = info
                    .location()
                    .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                    .unwrap_or_else(|| "неизвестно".to_string());
                let crash_id = new_crash_id();
                let version = app.package_info().version.to_string();
                let _ = show_recovery_page(
                    &dir,
                    &crash_id,
                    &message,
                    &location,
                    &version,
                    config.crash_reports,
                    false,
                );
            }
        }
        previous(info);
    }));
}

pub fn new_crash_id() -> String {
    let id = uuid::Uuid::new_v4().simple().to_string().to_uppercase();
    format!("OTR-{}", &id[..8])
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Writes `crash.html` (and, when the user opted in, an anonymous
/// `crash-report.json`) and opens the page in Edge.
#[allow(clippy::too_many_arguments)]
pub fn show_recovery_page(
    dir: &Path,
    crash_id: &str,
    message: &str,
    location: &str,
    version: &str,
    reports_enabled: bool,
    is_preview: bool,
) -> Result<(), String> {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join("last-crash-id.txt"), crash_id);

    let mut report_written = false;
    if reports_enabled && !is_preview {
        let report = serde_json::json!({
            "crashId": crash_id,
            "timestamp": Utc::now().to_rfc3339(),
            "version": version,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "message": message,
            "location": location,
            "note": "Anonymous Otterium crash report. No URLs, history, passwords or identifiers are included."
        });
        if let Ok(json) = serde_json::to_vec_pretty(&report) {
            report_written = std::fs::write(dir.join("crash-report.json"), json).is_ok();
        }
    }

    let telegram = format!("{TELEGRAM_BOT}?start=crash_{}", urlencoding(crash_id));
    let report_note = if report_written {
        "<p class=\"muted\">Анонимный отчёт сохранён локально: <a class=\"link\" href=\"crash-report.json\">crash-report.json</a>. При желании приложите его к сообщению в Telegram.</p>"
            .to_string()
    } else if reports_enabled {
        "<p class=\"muted\">Анонимные отчёты включены, но сохранить файл не удалось.</p>".to_string()
    } else {
        "<p class=\"muted\">Анонимные отчёты о сбоях выключены. Технические детали не сохранялись. Включить их можно в настройках Otterium.</p>".to_string()
    };

    let details = if is_preview {
        String::new()
    } else {
        format!(
            "<details class=\"details\"><summary>Технические детали</summary><pre>{}</pre><pre class=\"muted\">{}</pre></details>",
            escape(message),
            escape(location)
        )
    };

    let heading = if is_preview {
        "Экран восстановления"
    } else {
        "Otterium неожиданно закрылся"
    };
    let subtitle = if is_preview {
        "Так выглядит страница, которую Otterium открывает в Microsoft Edge после сбоя."
    } else {
        "Не переживайте: история, пароли и открытые вкладки сохранены локально. Вот что можно сделать."
    };

    let html = RECOVERY_TEMPLATE
        .replace("{{HEADING}}", heading)
        .replace("{{SUBTITLE}}", subtitle)
        .replace("{{CRASH_ID}}", &escape(crash_id))
        .replace("{{VERSION}}", &escape(version))
        .replace("{{TIME}}", &Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .replace("{{TELEGRAM}}", &telegram)
        .replace("{{REPORT_NOTE}}", &report_note)
        .replace("{{DETAILS}}", &details);

    let path = dir.join("crash.html");
    std::fs::write(&path, html).map_err(|e| format!("Не удалось записать страницу восстановления: {e}"))?;
    open_in_edge(&path);
    Ok(())
}

fn open_in_edge(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(url) = url::Url::from_file_path(path) {
            use std::process::Command;
            let _ = Command::new("cmd")
                .args(["/C", "start", "", "msedge", url.as_str()])
                .spawn();
            return;
        }
    }
    let _ = open::that(path);
}

fn urlencoding(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

pub fn open_preview(app: &AppHandle) -> Result<(), String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Не удалось найти папку приложения: {e}"))?;
    let config = Config::load(&dir);
    let version = app.package_info().version.to_string();
    show_recovery_page(
        &dir,
        &new_crash_id(),
        "Демонстрационный отчёт: приложение работает штатно.",
        "preview",
        &version,
        config.crash_reports,
        true,
    )
}

const RECOVERY_TEMPLATE: &str = r##"<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Otterium — восстановление</title>
<style>
  :root { color-scheme: dark; --purple:#a855f7; --purple2:#7c3aed; --bg:#0f0818; --panel:#1b1128; --text:#f3ecff; --muted:#a99bbd; }
  * { box-sizing:border-box; }
  body { margin:0; min-height:100vh; display:grid; place-items:center; padding:32px;
    font-family:"Segoe UI Variable Display","Segoe UI",system-ui,-apple-system,sans-serif;
    color:var(--text); background:
      radial-gradient(1000px 600px at 15% -10%, rgba(168,85,247,.28), transparent 60%),
      radial-gradient(800px 500px at 110% 100%, rgba(124,58,237,.22), transparent 60%),
      var(--bg); }
  .card { width:min(720px,100%); background:linear-gradient(160deg,rgba(35,22,52,.92),rgba(20,12,32,.96));
    border:1px solid rgba(168,85,247,.28); border-radius:28px; padding:40px; box-shadow:0 40px 120px rgba(0,0,0,.55); }
  .badge { width:76px; height:76px; border-radius:24px; display:grid; place-items:center; margin-bottom:22px;
    background:linear-gradient(145deg,var(--purple),var(--purple2)); box-shadow:0 16px 40px rgba(124,58,237,.4); }
  .badge svg { width:52px; height:52px; }
  h1 { margin:0 0 10px; font-size:clamp(26px,4vw,36px); letter-spacing:-.02em; }
  .sub { margin:0 0 28px; color:var(--muted); font-size:16px; line-height:1.6; }
  .idbox { display:flex; gap:10px; align-items:center; padding:14px 16px; border-radius:16px;
    background:rgba(168,85,247,.1); border:1px solid rgba(168,85,247,.22); margin-bottom:18px; }
  .idbox .label { color:var(--muted); font-size:12px; text-transform:uppercase; letter-spacing:.12em; }
  .idbox code { margin-left:auto; font-size:16px; font-weight:700; letter-spacing:.05em; color:#d8b4fe; }
  .buttons { display:flex; flex-wrap:wrap; gap:10px; margin:26px 0 18px; }
  button, .btn { appearance:none; border:0; cursor:pointer; text-decoration:none; display:inline-flex; gap:9px;
    align-items:center; justify-content:center; padding:13px 20px; border-radius:13px; font-size:14px; font-weight:600;
    font-family:inherit; color:#fff; background:linear-gradient(145deg,var(--purple),var(--purple2));
    box-shadow:0 12px 26px rgba(124,58,237,.28); transition:transform .15s ease, filter .15s ease; }
  button:hover, .btn:hover { transform:translateY(-1px); filter:brightness(1.08); }
  button.secondary { background:rgba(255,255,255,.06); border:1px solid rgba(255,255,255,.12); box-shadow:none; }
  .steps { display:grid; gap:12px; margin:26px 0 4px; }
  .step { display:flex; gap:14px; align-items:flex-start; padding:14px 16px; border-radius:14px; background:rgba(255,255,255,.035); }
  .step .num { width:26px; height:26px; flex:none; border-radius:9px; display:grid; place-items:center; font-size:12px; font-weight:800;
    color:#e9d5ff; background:rgba(168,85,247,.18); border:1px solid rgba(168,85,247,.25); }
  .step p { margin:0; color:#cbbfe0; font-size:14px; line-height:1.55; }
  .muted { color:var(--muted); font-size:13px; line-height:1.6; margin:12px 0 0; }
  .link { color:#c084fc; }
  .details { margin-top:18px; border-top:1px solid rgba(255,255,255,.08); padding-top:16px; }
  summary { cursor:pointer; color:var(--muted); font-size:13px; }
  pre { white-space:pre-wrap; word-break:break-word; padding:12px; border-radius:10px; background:rgba(0,0,0,.28);
    font-size:12px; color:#d8ccec; max-height:240px; overflow:auto; }
  .meta { display:flex; gap:16px; flex-wrap:wrap; margin-top:26px; color:var(--muted); font-size:12px; }
  .meta b { color:#cfc0e8; font-weight:600; }
  .footer { margin-top:26px; text-align:center; color:#7d6f92; font-size:11px; }
  #copy-status { color:#86efac; font-size:12px; align-self:center; opacity:0; transition:opacity .2s; }
  #copy-status.show { opacity:1; }
</style>
</head>
<body>
  <main class="card">
    <div class="badge" aria-hidden="true">
      <svg viewBox="0 0 64 64" fill="none"><circle cx="32" cy="30" r="19" fill="#f5edff"/><circle cx="14" cy="17" r="7" fill="#e9d5ff"/><circle cx="50" cy="17" r="7" fill="#e9d5ff"/><circle cx="25" cy="28" r="2.6" fill="#4c1d95"/><circle cx="39" cy="28" r="2.6" fill="#4c1d95"/><ellipse cx="32" cy="36" rx="10" ry="7.5" fill="#ede4fb"/><path d="M32 32.5c2 0 3.2 1.2 3.2 2.4 0 1.6-1.5 2.8-3.2 2.8s-3.2-1.2-3.2-2.8c0-1.2 1.2-2.4 3.2-2.4Z" fill="#6d28d9"/><path d="M32 37.7c0 2.4-2.2 3.4-4.2 3.1M32 37.7c0 2.4 2.2 3.4 4.2 3.1" stroke="#7c3aed" stroke-width="1.5" stroke-linecap="round"/></svg>
    </div>
    <h1>{{HEADING}}</h1>
    <p class="sub">{{SUBTITLE}}</p>
    <div class="idbox">
      <span class="label">Crash ID</span>
      <code id="crash-id">{{CRASH_ID}}</code>
    </div>
    <div class="buttons">
      <button id="copy-btn">Скопировать crash ID</button>
      <a class="btn secondary" href="{{TELEGRAM}}" target="_blank" rel="noreferrer">Отправить отчёт в Telegram</a>
      <span id="copy-status">Скопировано</span>
    </div>
    {{REPORT_NOTE}}
    <div class="steps">
      <div class="step"><span class="num">1</span><p>Снова откройте Otterium. Вкладки, история и хранилище паролей сохраняются локально и восстанавливаются после перезапуска.</p></div>
      <div class="step"><span class="num">2</span><p>Если проблема повторяется, скопируйте crash ID и отправьте его боту Otterium в Telegram — без истории, паролей и адресов страниц.</p></div>
      <div class="step"><span class="num">3</span><p>Можно очистить кэш в настройках: это не затрагивает пароли и историю. Отчёты о сбоях всегда остаются анонимными и необязательными.</p></div>
    </div>
    {{DETAILS}}
    <div class="meta">
      <span>Версия <b>{{VERSION}}</b></span>
      <span>Время <b>{{TIME}}</b></span>
      <span>Движок <b>WebView2</b></span>
    </div>
    <p class="footer">Otterium · open-source browser · MIT License</p>
  </main>
<script>
  const id = document.getElementById('crash-id').textContent.trim();
  const status = document.getElementById('copy-status');
  document.getElementById('copy-btn').addEventListener('click', async () => {
    let ok = false;
    try { await navigator.clipboard.writeText(id); ok = true; } catch (_) {}
    if (!ok) {
      const ta = document.createElement('textarea');
      ta.value = id; ta.style.position = 'fixed'; ta.style.opacity = '0';
      document.body.appendChild(ta); ta.select();
      try { ok = document.execCommand('copy'); } catch (_) {}
      ta.remove();
    }
    if (ok) { status.classList.add('show'); setTimeout(() => status.classList.remove('show'), 1800); }
  });
</script>
</body>
</html>"##;
