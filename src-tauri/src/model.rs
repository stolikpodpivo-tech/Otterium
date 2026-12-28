use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use url::Url;

pub const SEARCH_PROVIDERS: [&str; 4] = ["google", "yandex", "duckduckgo", "custom"];

/// Persistent user preferences. New fields get defaults, so old config files
/// keep working after an update.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub search_provider: String,
    pub custom_search_url: String,
    pub restore_session: bool,
    /// Offer to save logins and fill them in (password manager).
    pub offer_passwords: bool,
    /// How files are fetched: auto (fastest), browser (as the VPN is set),
    /// vpn (always through it) or direct.
    pub download_route: String,
    /// Where files go; empty: the system Downloads folder.
    pub download_dir: String,
    /// Open the downloads window when a download starts.
    pub download_popup: bool,
}

pub const DOWNLOAD_ROUTES: [&str; 4] = ["auto", "browser", "vpn", "direct"];

impl Default for Config {
    fn default() -> Self {
        Self {
            search_provider: "google".into(),
            custom_search_url: String::new(),
            restore_session: true,
            offer_passwords: true,
            download_route: "auto".into(),
            download_dir: String::new(),
            download_popup: true,
        }
    }
}

impl Config {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("config.json")
    }

    pub fn load(dir: &Path) -> Self {
        let mut cfg: Config = std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        cfg.sanitize();
        cfg
    }

    pub fn sanitize(&mut self) {
        if !SEARCH_PROVIDERS.contains(&self.search_provider.as_str()) {
            self.search_provider = "google".into();
        }
        if !DOWNLOAD_ROUTES.contains(&self.download_route.as_str()) {
            self.download_route = "auto".into();
        }
        self.custom_search_url = self.custom_search_url.trim().to_string();
        if !self.custom_search_url.is_empty() && !is_valid_search_template(&self.custom_search_url) {
            self.custom_search_url.clear();
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let raw = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = dir.join("config.json.tmp");
        std::fs::write(&tmp, raw).map_err(|e| e.to_string())?;
        let target = Self::path(dir);
        if target.exists() {
            let _ = std::fs::remove_file(&target);
        }
        std::fs::rename(tmp, target).map_err(|e| e.to_string())
    }

    pub fn search_url(&self, query: &str) -> String {
        let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        let (template, is_custom) = match self.search_provider.as_str() {
            "yandex" => ("https://yandex.ru/search/?text={query}".to_string(), false),
            "duckduckgo" => ("https://duckduckgo.com/?q={query}".to_string(), false),
            "custom" if !self.custom_search_url.is_empty() => {
                (self.custom_search_url.clone(), true)
            }
            _ => ("https://www.google.com/search?q={query}".to_string(), false),
        };

        if template.contains("{query}") {
            template.replace("{query}", &encoded)
        } else if is_custom {
            let sep = if template.contains('?') { '&' } else { '?' };
            format!("{template}{sep}q={encoded}")
        } else {
            template
        }
    }
}

pub fn is_valid_search_template(value: &str) -> bool {
    match Url::parse(value) {
        Ok(url) => matches!(url.scheme(), "http" | "https") && url.host_str().is_some(),
        Err(_) => false,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TabView {
    pub id: String,
    pub title: String,
    pub url: Option<String>,
    pub loading: bool,
    pub audible: bool,
    pub muted: bool,
    pub favicon: Option<String>,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NavView {
    pub tab_id: String,
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub secure: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TabsPayload {
    pub tabs: Vec<TabView>,
    pub active_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitPayload {
    pub config: Config,
    pub tabs: Vec<TabView>,
    pub active_id: Option<String>,
    pub nav: NavView,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at: String,
}

/// Partial settings updates coming from the frontend.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SettingsUpdate {
    pub search_provider: Option<String>,
    pub custom_search_url: Option<String>,
    pub restore_session: Option<bool>,
    pub offer_passwords: Option<bool>,
    pub download_route: Option<String>,
    pub download_dir: Option<String>,
    pub download_popup: Option<bool>,
}

/// Turns whatever the user typed into a URL.
///
/// Rules:
///   * whitespace present          -> search
///   * no dot (e.g. `123`)         -> search
///   * dot and no spaces           -> URL, `https://` added when missing
///   * `localhost` / `host:port`   -> URL
pub fn resolve_input(input: &str, config: &Config) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Введите адрес или поисковый запрос".into());
    }

    if input.eq_ignore_ascii_case("otterium://settings")
        || input.eq_ignore_ascii_case("otterium:settings")
        || input.eq_ignore_ascii_case("settings")
    {
        return Ok("otterium://settings".to_string());
    }

    // An explicit scheme is only accepted for the web. file:, javascript: etc.
    // never reach a WebView. A lone number after the colon (`localhost:3000`)
    // is a port, not a scheme.
    let has_space = input.chars().any(char::is_whitespace);
    if !has_space {
        if let Some((scheme, rest)) = input.split_once(':') {
            let is_scheme = scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
                && !scheme.contains('.')
                && !rest.chars().all(|c| c.is_ascii_digit());
            if is_scheme {
                if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
                    return normalize_http_url(input)
                        .ok_or_else(|| "Некорректный адрес".to_string());
                }
                if scheme.eq_ignore_ascii_case("otterium") {
                    return Ok("otterium://settings".to_string());
                }
                // Pages of installed extensions (their menus and settings).
                if scheme.eq_ignore_ascii_case("chrome-extension") {
                    return url::Url::parse(input)
                        .ok()
                        .filter(|u| u.host_str().is_some_and(|h| h.len() == 32 && h.bytes().all(|b| (b'a'..=b'p').contains(&b))))
                        .map(|u| u.to_string())
                        .ok_or_else(|| "Некорректный адрес".to_string());
                }
                return Err("Otterium открывает только адреса http://, https:// или otterium://".into());
            }
        }
    }

    if !has_space && looks_like_host(input) {
        let scheme = scheme_for_host(input);
        let candidate = format!("{scheme}://{input}");
        if let Some(url) = normalize_http_url(&candidate) {
            return Ok(url);
        }
    }

    Ok(config.search_url(input))
}

/// Picks the scheme for a URL typed without one. Local hosts and explicit
/// ports almost always serve plain HTTP (dev servers, routers), everything
/// else is assumed to be HTTPS these days.
fn scheme_for_host(input: &str) -> &'static str {
    if input.starts_with('[') {
        // IPv6 literal, e.g. [::1] or [::1]:8080
        return "http";
    }
    if let Some((host, port)) = input.rsplit_once(':') {
        if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
            return if looks_like_host(host) { "http" } else { "https" };
        }
    }
    let host = input.trim_end_matches('.');
    if host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "0.0.0.0"
        || host == "::1"
    {
        return "http";
    }
    "https"
}

fn looks_like_host(input: &str) -> bool {
    if input.contains(char::is_whitespace) {
        return false;
    }
    if input.eq_ignore_ascii_case("localhost") {
        return true;
    }
    // host:port, e.g. localhost:3000 or 192.168.1.10:8080
    if let Some((host, port)) = input.rsplit_once(':') {
        if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
            return looks_like_host(host);
        }
    }
    // A dot means "this is a domain/IP", so `example.com` is a URL while a
    // plain number like `123` is a search query.
    input.contains('.') || input.starts_with('[')
}

fn normalize_http_url(raw: &str) -> Option<String> {
    let mut url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return None;
    }
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Some(url.to_string())
}

pub fn pretty_host(raw: &str) -> String {
    Url::parse(raw)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
        .unwrap_or_else(|| raw.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_searches() {
        let cfg = Config::default();
        assert!(resolve_input("123", &cfg)
            .unwrap()
            .starts_with("https://www.google.com/search?q=123"));
        assert!(resolve_input("hello world", &cfg)
            .unwrap()
            .starts_with("https://www.google.com/search?q=hello+world"));
    }

    #[test]
    fn domains_are_urls() {
        let cfg = Config::default();
        assert_eq!(resolve_input("example.com", &cfg).unwrap(), "https://example.com/");
        assert_eq!(
            resolve_input("http://localhost:3000/x", &cfg).unwrap(),
            "http://localhost:3000/x"
        );
        assert_eq!(
            resolve_input("192.168.0.1", &cfg).unwrap(),
            "https://192.168.0.1/"
        );
    }

    #[test]
    fn local_hosts_use_http() {
        let cfg = Config::default();
        assert_eq!(resolve_input("localhost", &cfg).unwrap(), "http://localhost/");
        assert_eq!(
            resolve_input("localhost:3000", &cfg).unwrap(),
            "http://localhost:3000/"
        );
        assert_eq!(
            resolve_input("example.com:8080", &cfg).unwrap(),
            "http://example.com:8080/"
        );
        assert_eq!(resolve_input("example.com", &cfg).unwrap(), "https://example.com/");
    }

    #[test]
    fn anchors_survive() {
        let cfg = Config::default();
        assert_eq!(
            resolve_input("example.com/docs#install", &cfg).unwrap(),
            "https://example.com/docs#install"
        );
    }

    #[test]
    fn dangerous_schemes_are_rejected() {
        let cfg = Config::default();
        assert!(resolve_input("javascript:alert(1)", &cfg).is_err());
        assert!(resolve_input("file:///C:/Windows", &cfg).is_err());
    }
}
