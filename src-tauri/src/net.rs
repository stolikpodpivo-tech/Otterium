use reqwest::Client;
use std::time::Duration;
use url::Url;

pub const MAX_BACKGROUND_BYTES: usize = 12 * 1024 * 1024;

/// Two clients are kept around:
/// * `h2` is the dependable everyday client (HTTP/2, HTTP/1.1, Brotli, gzip).
/// * `h3` uses QUIC/HTTP/3 with prior knowledge. It is attempted first for
///   background image downloads and silently falls back to `h2` when the host
///   does not speak HTTP/3.
pub struct HttpClient {
    h2: Client,
    h3: Option<Client>,
}

impl HttpClient {
    pub fn new() -> Result<Self, String> {
        let base = || {
            Client::builder()
                .user_agent("Otterium/0.1 (+https://github.com/otterium/otterium)")
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(35))
                .redirect(reqwest::redirect::Policy::limited(5))
                .brotli(true)
                .gzip(true)
        };
        let h2 = base()
            .build()
            .map_err(|e| format!("HTTP client build failed: {e:?}"))?;
        let h3 = base()
            .timeout(Duration::from_secs(12))
            .http3_prior_knowledge()
            .build()
            .ok();
        Ok(Self { h2, h3 })
    }

    pub async fn fetch_image(&self, raw_url: &str) -> Result<(Vec<u8>, String), String> {
        validate_public_url(raw_url)?;

        // Try QUIC first. A wrong guess only costs a few seconds because the
        // HTTP/3 client has a short timeout.
        let mut response = None;
        if let Some(h3) = &self.h3 {
            if let Ok(resp) = h3.get(raw_url).send().await {
                if resp.status().is_success() {
                    response = Some(resp);
                }
            }
        }
        let resp = match response {
            Some(resp) => resp,
            None => self
                .h2
                .get(raw_url)
                .send()
                .await
                .map_err(|e| format!("Не удалось скачать фон: {e}"))?,
        };

        if !resp.status().is_success() {
            return Err(format!("Сервер ответил {}", resp.status()));
        }
        if let Some(len) = resp.content_length() {
            if len as usize > MAX_BACKGROUND_BYTES {
                return Err("Файл больше 12 МБ".into());
            }
        }

        let declared = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Ошибка загрузки фона: {e}"))?;
        if bytes.len() > MAX_BACKGROUND_BYTES {
            return Err("Файл больше 12 МБ".into());
        }
        let mime = detect_image_mime(&bytes, &declared)
            .ok_or_else(|| "Поддерживаются только PNG, JPEG, GIF и WebP".to_string())?;
        Ok((bytes.to_vec(), mime.to_string()))
    }
}

fn validate_public_url(raw: &str) -> Result<(), String> {
    let url = Url::parse(raw).map_err(|_| "Некорректный URL".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Разрешены только http:// и https://".into());
    }
    let host = url.host_str().ok_or_else(|| "В URL нет хоста".to_string())?;
    let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if host == "localhost"
        || host.ends_with(".local")
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host == "::1"
        || host == "0.0.0.0"
    {
        return Err("Локальные адреса запрещены".into());
    }
    if let Some(rest) = host.strip_prefix("172.") {
        if let Some(second) = rest.split('.').next().and_then(|s| s.parse::<u8>().ok()) {
            if (16..=31).contains(&second) {
                return Err("Локальные адреса запрещены".into());
            }
        }
    }
    Ok(())
}

pub fn detect_image_mime(bytes: &[u8], declared: &str) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    // Some CDNs serve images as application/octet-stream.
    match declared.split(';').next().unwrap_or("").trim() {
        "image/png" => Some("image/png"),
        "image/jpeg" | "image/jpg" => Some("image/jpeg"),
        "image/gif" => Some("image/gif"),
        "image/webp" => Some("image/webp"),
        _ => None,
    }
}

pub fn extension_for_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "png",
    }
}
