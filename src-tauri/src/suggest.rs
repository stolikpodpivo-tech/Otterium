//! Search suggestions for the new tab page: what the chosen search engine
//! suggests for the typed text (the same service other browsers use).

use tauri::{AppHandle, Manager};

use crate::state::AppState;

fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Suggestion service of each search engine (OpenSearch JSON: [query, [..]]).
fn endpoint(provider: &str, q: &str) -> Option<String> {
    let enc: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
    Some(match provider {
        "google" => format!("https://suggestqueries.google.com/complete/search?client=firefox&oe=utf-8&ie=utf-8&q={enc}"),
        "yandex" => format!("https://suggest.yandex.ru/suggest-ff.cgi?part={enc}"),
        "duckduckgo" => format!("https://duckduckgo.com/ac/?type=list&q={enc}"),
        _ => return None,
    })
}

#[tauri::command(async)]
pub fn search_suggest(app: AppHandle, query: String) -> Vec<String> {
    let q = query.trim();
    if q.is_empty() || q.chars().count() > 200 || q.contains("://") {
        return Vec::new();
    }
    let provider = {
        let state = app.state::<AppState>();
        let provider = state.config.lock().map(|c| c.search_provider.clone()).unwrap_or_default();
        provider
    };
    let Some(url) = endpoint(&provider, q) else { return Vec::new() };
    let Ok(out) = hidden(&mut std::process::Command::new(crate::vpn::CURL))
        .args(["-s", "-f", "-L", "--max-time", "4", "-A", "Mozilla/5.0"])
        .arg(&url)
        .output()
    else {
        return Vec::new();
    };
    let body = String::from_utf8_lossy(&out.stdout);
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) else { return Vec::new() };
    v.get(1)
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).filter(|s| !s.is_empty()).take(8).collect())
        .unwrap_or_default()
}
