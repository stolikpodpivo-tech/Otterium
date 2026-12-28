//! Otterium VPN: the browser's own traffic goes through the user's server
//! (their own keys or subscription, the same links Happ, v2rayN and others
//! take: vless://, vmess://, trojan://, ss://). Other programs are not
//! affected.
//!
//! * The Xray core (open source, XTLS/Xray-core) is downloaded the first time
//!   the user turns the VPN on, checked against its published SHA-256, and
//!   kept in the local app data folder. The installer stays small.
//! * At start, before any page exists, Otterium starts the core with a local
//!   SOCKS port and hands WebView2 `--proxy-server` through
//!   `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, together with the browser's
//!   usual arguments, so every page view gets the same settings. WebView2
//!   cannot change the proxy while running, so turning the VPN on or off
//!   restarts the browser (tabs come back).
//! * The core runs in a Windows job object: it stops with the browser, even
//!   if the browser crashes.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::AppHandle;

const IDENTIFIER: &str = "com.otterium.browser";
const FILE: &str = "vpn.json";
#[cfg(windows)]
const CORE_URL: &str = "https://github.com/XTLS/Xray-core/releases/latest/download/Xray-windows-64.zip";
#[cfg(all(not(windows), target_arch = "aarch64"))]
const CORE_URL: &str = "https://github.com/XTLS/Xray-core/releases/latest/download/Xray-linux-arm64-v8a.zip";
#[cfg(all(not(windows), not(target_arch = "aarch64")))]
const CORE_URL: &str = "https://github.com/XTLS/Xray-core/releases/latest/download/Xray-linux-64.zip";
const CORE_NAME: &str = if cfg!(windows) { "xray.exe" } else { "xray" };
pub(crate) const CURL: &str = if cfg!(windows) { "curl.exe" } else { "curl" };

/// Linux: the local SOCKS port pages are sent to (WebKitGTK takes the proxy
/// per view, not from the environment). 0: no proxy.
pub(crate) static PROXY_PORT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
/// Free public server lists (collected by others from open sources). They
/// come and go, so Otterium checks that a server really works before using it.
const FREE_SUBS: [(&str, &str); 3] = [
    ("Бесплатные серверы 1", "https://raw.githubusercontent.com/barry-far/V2ray-Config/main/Sub1.txt"),
    ("Бесплатные серверы 2", "https://raw.githubusercontent.com/MatinGhanbari/v2ray-configs/main/subscriptions/v2ray/subs/sub1.txt"),
    ("Бесплатные серверы 3", "https://raw.githubusercontent.com/mahdibland/V2RayAggregator/master/Eternity.txt"),
];
/// At most this many servers are taken from one subscription.
const MAX_PER_SUB: usize = 200;
const WAIT_ARG: &str = "--otterium-wait-pid=";
const ENV_ARGS: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default, rename_all = "camelCase")]
struct Server {
    id: String,
    name: String,
    uri: String,
    /// Subscription it came from.
    sub: Option<String>,
    /// Two-letter country code (lowercase); empty when it could not be found.
    country: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default, rename_all = "camelCase")]
struct Sub {
    id: String,
    url: String,
    name: String,
    updated: i64,
    /// One of the free public lists Otterium adds on its own.
    free: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default, rename_all = "camelCase")]
struct VpnFile {
    enabled: bool,
    direct_ru: bool,
    selected: Option<String>,
    servers: Vec<Server>,
    subs: Vec<Sub>,
    /// The free lists were added once (the user may delete them).
    seeded: bool,
    /// "all": with the VPN on, everything goes through it (full tunnel);
    /// "custom": the user's own rules below are used.
    traffic_mode: String,
    /// The user's own traffic rules, checked first (custom mode only).
    rules: Vec<Rule>,
    /// Expert: extra Xray routing rules (a JSON array), after the user's.
    xray_rules: String,
}

/// "this site goes through the VPN / directly / nowhere".
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Rule {
    /// A site (example.com), an address or network (1.2.3.4, 10.0.0.0/8),
    /// or an Xray matcher (keyword:, regexp:, full:, geosite:, geoip:).
    pattern: String,
    /// vpn, direct or block.
    action: String,
}

/// The rule as Xray takes it; `None` when it cannot be read.
fn xray_rule(r: &Rule) -> Option<Value> {
    let tag = match r.action.as_str() {
        "vpn" => "proxy",
        "direct" => "direct",
        "block" => "block",
        _ => return None,
    };
    let mut p = r.pattern.trim().to_ascii_lowercase();
    if p.is_empty() {
        return None;
    }
    if p.starts_with("geoip:") || p.parse::<std::net::IpAddr>().is_ok() || (p.contains('/') && p.split('/').next().is_some_and(|a| a.parse::<std::net::IpAddr>().is_ok())) {
        return Some(json!({ "type": "field", "ip": [p], "outboundTag": tag }));
    }
    let expert = ["domain:", "full:", "keyword:", "regexp:", "geosite:"].iter().any(|k| p.starts_with(k));
    if !expert {
        // A pasted link or "*.site.com": keep just the site.
        if let Some(rest) = p.split_once("://").map(|x| x.1.to_string()) {
            p = rest;
        }
        p = p.split(['/', '?', '#']).next().unwrap_or("").trim_start_matches("*.").trim_start_matches('.').to_string();
        if let Some((host, port)) = p.rsplit_once(':') {
            if port.chars().all(|c| c.is_ascii_digit()) {
                p = host.to_string();
            }
        }
        if p.is_empty() || p.contains(' ') {
            return None;
        }
        p = format!("domain:{p}");
    }
    Some(json!({ "type": "field", "domain": [p], "outboundTag": tag }))
}

/// Custom mode is on (old files with rules count as custom).
fn custom_mode(f: &VpnFile) -> bool {
    match f.traffic_mode.as_str() {
        "custom" => true,
        "all" => false,
        _ => !f.rules.is_empty() || !f.xray_rules.trim().is_empty(),
    }
}

/// The user's rules, then the expert ones, as Xray routing rules.
fn user_rules(f: &VpnFile) -> Vec<Value> {
    if !custom_mode(f) {
        return Vec::new();
    }
    let mut out: Vec<Value> = f.rules.iter().filter_map(xray_rule).collect();
    if let Ok(Value::Array(extra)) = serde_json::from_str::<Value>(&f.xray_rules) {
        out.extend(extra.into_iter().filter(|v| v.is_object()));
    }
    out
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Status {
    /// `off`, `on` or `error`.
    state: String,
    server: String,
    error: String,
}

static STATUS: Mutex<Option<Status>> = Mutex::new(None);
static FILE_LOCK: Mutex<()> = Mutex::new(());

#[cfg(windows)]
fn roaming_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(IDENTIFIER))
}
#[cfg(windows)]
fn core_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(IDENTIFIER).join("xray"))
}
/// Linux: ~/.config/com.otterium.browser (where Tauri keeps the app config).
#[cfg(not(windows))]
fn roaming_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(base.join(IDENTIFIER))
}
/// Linux: ~/.local/share/com.otterium.browser/xray.
#[cfg(not(windows))]
fn core_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local").join("share")))?;
    Some(base.join(IDENTIFIER).join("xray"))
}
fn core_exe() -> Option<PathBuf> {
    core_dir().map(|d| d.join(CORE_NAME))
}

fn load() -> VpnFile {
    roaming_dir()
        .and_then(|d| std::fs::read(d.join(FILE)).ok())
        .and_then(|raw| serde_json::from_slice::<VpnFile>(&raw).ok())
        .map(|mut f| {
            // Keys saved by older versions that the core does not accept.
            f.servers.retain(|s| parse_link(&s.uri).is_some());
            if f.selected.as_ref().is_some_and(|id| !f.servers.iter().any(|s| &s.id == id)) {
                f.selected = f.servers.first().map(|s| s.id.clone());
            }
            f
        })
        .unwrap_or_default()
}

fn save(f: &VpnFile) -> Result<(), String> {
    let dir = roaming_dir().ok_or("Нет папки данных")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(f).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join(FILE)).map_err(|e| e.to_string())
}

fn edit<T>(f: impl FnOnce(&mut VpnFile) -> Result<T, String>) -> Result<T, String> {
    let _g = FILE_LOCK.lock().map_err(|_| "VPN недоступен".to_string())?;
    let mut file = load();
    let out = f(&mut file)?;
    save(&file)?;
    Ok(out)
}

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..10].to_string()
}

fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

// ---------------------------------------------------------------------------
// Share links -> Xray outbound
// ---------------------------------------------------------------------------

fn b64(s: &str) -> Option<Vec<u8>> {
    let clean: String = s.trim().chars().filter(|c| !c.is_whitespace()).collect();
    let clean = clean.replace('-', "+").replace('_', "/");
    let clean = clean.trim_end_matches('=');
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in clean.bytes() {
        let v = T.iter().position(|&t| t == c)? as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn pct(s: &str) -> String {
    url::form_urlencoded::parse(format!("x={}", s.replace('+', "%2B")).as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_else(|| s.to_string())
}

struct Link {
    name: String,
    host: String,
    port: u16,
    outbound: Value,
}

type Params = std::collections::HashMap<String, String>;

fn stream(net: &str, security: &str, p: &Params, host: &str) -> Value {
    let get = |k: &str| p.get(k).cloned().unwrap_or_default();
    let net = match net {
        "" => "tcp",
        "splithttp" => "xhttp",
        other => other,
    };
    let mut s = json!({ "network": net, "security": if security.is_empty() { "none" } else { security } });
    let sni = if get("sni").is_empty() { get("host") } else { get("sni") };
    let fp = if get("fp").is_empty() { "chrome".to_string() } else { get("fp") };
    match security {
        "tls" => {
            let mut tls = json!({ "serverName": if sni.is_empty() { host.to_string() } else { sni }, "fingerprint": fp });
            let alpn = get("alpn");
            if !alpn.is_empty() {
                tls["alpn"] = json!(alpn.split(',').map(str::trim).collect::<Vec<_>>());
            }
            // The core no longer has "allowInsecure": such servers get a normal
            // certificate check (and are skipped if it fails).
            s["tlsSettings"] = tls;
        }
        "reality" => {
            s["realitySettings"] = json!({
                "serverName": sni, "fingerprint": fp, "publicKey": get("pbk"),
                "shortId": get("sid"), "spiderX": get("spx"),
            });
        }
        _ => {}
    }
    let path = if get("path").is_empty() { "/".to_string() } else { get("path") };
    let h = get("host");
    match net {
        "ws" => s["wsSettings"] = json!({ "path": path, "host": h }),
        "httpupgrade" => s["httpupgradeSettings"] = json!({ "path": path, "host": h }),
        "grpc" => {
            s["grpcSettings"] = json!({ "serviceName": get("serviceName"), "multiMode": get("mode") == "multi" })
        }
        "xhttp" => {
            let mode = if get("mode").is_empty() { "auto".to_string() } else { get("mode") };
            s["xhttpSettings"] = json!({ "path": path, "host": h, "mode": mode });
        }
        "tcp" if get("headerType") == "http" => {
            s["tcpSettings"] = json!({ "header": { "type": "http", "request": {
                "path": [path], "headers": { "Host": if h.is_empty() { vec![] } else { vec![h] } } } } });
        }
        _ => {}
    }
    s
}

fn params(u: &url::Url) -> Params {
    u.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect()
}

fn frag_name(u: &url::Url, host: &str) -> String {
    u.fragment().map(pct).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| host.to_string())
}

/// Shadowsocks ciphers the core supports.
const SS_METHODS: &[&str] = &[
    "aes-128-gcm", "aes-256-gcm", "chacha20-poly1305", "chacha20-ietf-poly1305", "xchacha20-poly1305",
    "xchacha20-ietf-poly1305", "none", "plain", "2022-blake3-aes-128-gcm", "2022-blake3-aes-256-gcm",
    "2022-blake3-chacha20-poly1305",
];

fn private_host(host: &str) -> bool {
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v)) => v.is_private() || v.is_loopback() || v.is_link_local(),
        Ok(std::net::IpAddr::V6(v)) => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00,
        Err(_) => host == "localhost",
    }
}

fn parse_link(raw: &str) -> Option<Link> {
    let raw = raw.trim();
    let scheme = raw.split("://").next()?.to_ascii_lowercase();
    match scheme.as_str() {
        "vless" | "trojan" => {
            let u = url::Url::parse(raw).ok()?;
            let host = u.host_str()?.trim_matches(['[', ']']).to_string();
            let port = u.port()?;
            let user = pct(u.username());
            if user.is_empty() {
                return None;
            }
            let p = params(&u);
            let get = |k: &str| p.get(k).cloned().unwrap_or_default();
            let default_sec = if scheme == "trojan" { "tls" } else { "none" };
            let sec = if get("security").is_empty() { default_sec.to_string() } else { get("security") };
            // The core refuses VLESS with no encryption at all (except on a
            // local network); such keys are not secure anyway.
            if scheme == "vless" && sec == "none" && !private_host(&host) {
                return None;
            }
            let stream = stream(&get("type"), &sec, &p, &host);
            let outbound = if scheme == "vless" {
                let enc = if get("encryption").is_empty() { "none".to_string() } else { get("encryption") };
                json!({ "protocol": "vless", "settings": { "vnext": [{ "address": host, "port": port,
                    "users": [{ "id": user, "encryption": enc, "flow": get("flow") }] }] }, "streamSettings": stream })
            } else {
                json!({ "protocol": "trojan", "settings": { "servers": [{ "address": host, "port": port, "password": user }] },
                    "streamSettings": stream })
            };
            Some(Link { name: frag_name(&u, &host), host, port, outbound })
        }
        "vmess" => {
            let body = raw.splitn(2, "://").nth(1)?;
            let body = body.split('#').next()?;
            let v: Value = serde_json::from_slice(&b64(body)?).ok()?;
            let s = |k: &str| match &v[k] {
                Value::String(x) => x.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            let host = s("add");
            let port: u16 = s("port").parse().ok()?;
            if host.is_empty() || s("id").is_empty() {
                return None;
            }
            let mut p = Params::new();
            for (k, key) in [("sni", "sni"), ("host", "host"), ("path", "path"), ("alpn", "alpn"), ("fp", "fp"), ("headerType", "type")] {
                p.insert(k.to_string(), s(key));
            }
            if s("net") == "grpc" {
                p.insert("serviceName".into(), s("path"));
            }
            let sec = if s("tls") == "tls" { "tls" } else { "none" };
            let stream = stream(&s("net"), sec, &p, &host);
            let scy = if s("scy").is_empty() { "auto".to_string() } else { s("scy") };
            let aid: u32 = s("aid").parse().unwrap_or(0);
            let name = if s("ps").trim().is_empty() { host.clone() } else { s("ps") };
            let outbound = json!({ "protocol": "vmess", "settings": { "vnext": [{ "address": host, "port": port,
                "users": [{ "id": s("id"), "alterId": aid, "security": scy }] }] }, "streamSettings": stream });
            Some(Link { name, host, port, outbound })
        }
        "ss" => {
            let rest = raw.splitn(2, "://").nth(1)?;
            let (rest, name) = match rest.split_once('#') {
                Some((r, n)) => (r, pct(n)),
                None => (rest, String::new()),
            };
            let rest = rest.split(['?', '/']).next()?;
            // SIP002: userinfo@host:port, or legacy: base64(method:password@host:port).
            let (userinfo, hostport) = match rest.rsplit_once('@') {
                Some((ui, hp)) => (
                    b64(ui).and_then(|b| String::from_utf8(b).ok()).filter(|s| s.contains(':')).unwrap_or_else(|| pct(ui)),
                    hp.to_string(),
                ),
                None => {
                    let dec = String::from_utf8(b64(rest)?).ok()?;
                    let (ui, hp) = dec.rsplit_once('@')?;
                    (ui.to_string(), hp.to_string())
                }
            };
            let (method, password) = userinfo.split_once(':')?;
            if !SS_METHODS.contains(&method.to_ascii_lowercase().as_str()) {
                return None;
            }
            let (host, port) = hostport.rsplit_once(':')?;
            let host = host.trim_matches(['[', ']']).to_string();
            let port: u16 = port.parse().ok()?;
            let outbound = json!({ "protocol": "shadowsocks", "settings": { "servers": [{ "address": host, "port": port,
                "method": method, "password": password }] } });
            let name = if name.trim().is_empty() { host.clone() } else { name };
            Some(Link { name, host, port, outbound })
        }
        _ => None,
    }
}

/// Links from a subscription body: base64 of a link list, or the plain list.
fn links_in(text: &str) -> Vec<String> {
    let plain = if text.contains("://") {
        text.to_string()
    } else {
        b64(text).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default()
    };
    plain.lines().map(str::trim).filter(|l| parse_link(l).is_some()).map(String::from).collect()
}

fn config(server: &Server, port: u16, direct_ru: bool) -> Option<Value> {
    let link = parse_link(&server.uri)?;
    let mut proxy = link.outbound;
    proxy["tag"] = json!("proxy");
    let mut rules = user_rules(&load());
    rules.push(json!({ "type": "field", "ip": ["geoip:private"], "outboundTag": "direct" }));
    if direct_ru {
        rules.push(json!({ "type": "field", "domain": ["domain:ru", "domain:su", "domain:xn--p1ai", "geosite:category-ru"], "outboundTag": "direct" }));
        rules.push(json!({ "type": "field", "ip": ["geoip:ru"], "outboundTag": "direct" }));
    }
    Some(json!({
        "log": { "loglevel": "warning" },
        "inbounds": [{ "tag": "in", "listen": "127.0.0.1", "port": port, "protocol": "socks",
            "settings": { "udp": true, "auth": "noauth" },
            "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true } }],
        "outbounds": [proxy, { "protocol": "freedom", "tag": "direct" }, { "protocol": "blackhole", "tag": "block" }],
        "routing": { "domainStrategy": "AsIs", "rules": rules },
    }))
}

/// The always-on local proxy with the VPN off: everything goes direct,
/// except what the user's rules send through the VPN or block.
fn direct_config(port: u16) -> Value {
    let f = load();
    let rules = user_rules(&f);
    let mut outbounds = vec![json!({ "protocol": "freedom", "tag": "direct" }), json!({ "protocol": "blackhole", "tag": "block" })];
    let wants_vpn = rules.iter().any(|r| r["outboundTag"] == "proxy");
    let server = f.servers.iter().find(|s| Some(&s.id) == f.selected.as_ref()).or(f.servers.first());
    let proxy = if wants_vpn { server.and_then(|s| parse_link(&s.uri)) } else { None };
    let rules: Vec<Value> = match proxy {
        Some(link) => {
            let mut o = link.outbound;
            o["tag"] = json!("proxy");
            outbounds.push(o);
            rules
        }
        // No server to send them to: those sites go direct.
        None => rules.into_iter().filter(|r| r["outboundTag"] != "proxy").collect(),
    };
    json!({
        "log": { "loglevel": "warning" },
        "inbounds": [{ "tag": "in", "listen": "127.0.0.1", "port": port, "protocol": "socks",
            "settings": { "udp": true, "auth": "noauth" },
            "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true } }],
        "outbounds": outbounds,
        "routing": { "domainStrategy": "AsIs", "rules": rules },
    })
}

// ---------------------------------------------------------------------------
// Server countries
// ---------------------------------------------------------------------------

/// Countries that have a flag picture in the browser.
const COUNTRIES: &str = "ad ae af ag ai al am ao aq ar as at au aw ax az ba bb bd be bf bg bh bi bj bl bm bn bo bq br bs bt bv bw by bz ca cc cd cf cg ch ci ck cl cm cn co cr cu cv cw cx cy cz de dj dk dm do dz ec ee eg eh er es et eu fi fj fk fm fo fr ga gb gd ge gf gg gh gi gl gm gn gp gq gr gs gt gu gw gy hk hm hn hr ht hu id ie il im in io iq ir is it je jm jo jp ke kg kh ki km kn kp kr kw ky kz la lb lc li lk lr ls lt lu lv ly ma mc md me mf mg mh mk ml mm mn mo mp mq mr ms mt mu mv mw mx my mz na nc ne nf ng ni nl no np nr nu nz om pa pe pf pg ph pk pl pm pn pr ps pt pw py qa re ro rs ru rw sa sb sc sd se sg sh si sj sk sl sm sn so sr ss st sv sx sy sz tc td tf tg th tj tk tl tm tn to tr tt tv tw tz ua ug um un us uy uz va vc ve vg vi vn vu wf ws xk ye yt za zm zw";

fn known_country(code: &str) -> bool {
    code.len() == 2 && COUNTRIES.split(' ').any(|c| c == code)
}

/// A flag emoji (🇩🇪) or a code like "DE", "[NL]", "US-1" in the server name.
fn country_from_name(name: &str) -> Option<String> {
    let chars: Vec<char> = name.chars().collect();
    for w in chars.windows(2) {
        let ri = |c: char| (0x1F1E6..=0x1F1FF).contains(&(c as u32)).then(|| (b'a' + (c as u32 - 0x1F1E6) as u8) as char);
        if let (Some(a), Some(b)) = (ri(w[0]), ri(w[1])) {
            let code = format!("{a}{b}");
            if known_country(&code) {
                return Some(code);
            }
        }
    }
    // A standalone two-letter capital code at the start: "NL 1", "[DE]", "US-Fast".
    let t = name.trim_start_matches(|c: char| !c.is_alphanumeric());
    let mut it = t.chars();
    if let (Some(a), Some(b)) = (it.next(), it.next()) {
        let next = it.next();
        if a.is_ascii_uppercase() && b.is_ascii_uppercase() && next.map_or(true, |c| !c.is_alphanumeric()) {
            let code = format!("{a}{b}").to_ascii_lowercase();
            if code != "uk" && known_country(&code) {
                return Some(code);
            }
            if code == "uk" {
                return Some("gb".into());
            }
        }
    }
    None
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*i)?;
        *i += 1;
        v |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Reads one length-delimited field list: calls `f(field, bytes)` for each.
fn fields<'a>(b: &'a [u8], mut f: impl FnMut(u64, &'a [u8], u64)) -> Option<()> {
    let mut i = 0;
    while i < b.len() {
        let key = varint(b, &mut i)?;
        match key & 7 {
            0 => {
                let v = varint(b, &mut i)?;
                f(key >> 3, &[], v);
            }
            2 => {
                let len = varint(b, &mut i)? as usize;
                let part = b.get(i..i + len)?;
                i += len;
                f(key >> 3, part, 0);
            }
            1 => i += 8,
            5 => i += 4,
            _ => return None,
        }
    }
    Some(())
}

const COUNTRY_DB_URL: &str = "https://github.com/Loyalsoldier/v2ray-rules-dat/releases/latest/download/geoip.dat";
const COUNTRY_DB: &str = "countries.dat";

/// Downloads the full country database once (checked against its SHA-256).
fn ensure_country_db() -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    let dir = core_dir()?;
    let path = dir.join(COUNTRY_DB);
    if path.exists() {
        return Some(path);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let tmp = dir.join(format!("{COUNTRY_DB}.part"));
    let ok = hidden(&mut std::process::Command::new(CURL))
        .args(["-s", "-f", "-L", "--max-time", "300", "-o"])
        .arg(&tmp)
        .arg(COUNTRY_DB_URL)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let sum = hidden(&mut std::process::Command::new(CURL))
        .args(["-s", "-f", "-L", "--max-time", "30"])
        .arg(format!("{COUNTRY_DB_URL}.sha256sum"))
        .output()
        .ok()?;
    let expected = String::from_utf8_lossy(&sum.stdout).split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    let bytes = std::fs::read(&tmp).ok();
    let good = ok
        && expected.len() == 64
        && bytes.is_some_and(|b| Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect::<String>() == expected);
    if !good {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    std::fs::rename(&tmp, &path).ok()?;
    Some(path)
}

/// Country codes for IP addresses from a geoip.dat (protobuf GeoIPList).
/// The most specific matching network wins.
fn countries_of(db: &std::path::Path, ips: &[std::net::IpAddr]) -> Vec<Option<String>> {
    let mut out: Vec<(u8, Option<String>)> = vec![(0, None); ips.len()];
    let Ok(data) = std::fs::read(db) else { return vec![None; ips.len()] };
    // Sorted keys per family, with their positions in `ips`.
    let mut v4: Vec<(u128, usize)> = Vec::new();
    let mut v6: Vec<(u128, usize)> = Vec::new();
    for (i, ip) in ips.iter().enumerate() {
        match ip {
            std::net::IpAddr::V4(v) => v4.push((u32::from(*v) as u128, i)),
            std::net::IpAddr::V6(v) => v6.push((u128::from(*v), i)),
        }
    }
    v4.sort();
    v6.sort();
    let _ = fields(&data, |field, entry, _| {
        if field != 1 {
            return;
        }
        let mut code = String::new();
        let mut cidrs: Vec<&[u8]> = Vec::new();
        let _ = fields(entry, |f, b, _| match f {
            1 => code = String::from_utf8_lossy(b).to_ascii_lowercase(),
            2 => cidrs.push(b),
            _ => {}
        });
        if !known_country(&code) {
            return;
        }
        for c in cidrs {
            let (mut ip, mut prefix): (&[u8], u64) = (&[], 0);
            let _ = fields(c, |f, b, v| match f {
                1 => ip = b,
                2 => prefix = v,
                _ => {}
            });
            let (keys, bits) = match ip.len() {
                4 => (&v4, 32u32),
                16 => (&v6, 128u32),
                _ => continue,
            };
            if keys.is_empty() {
                continue;
            }
            let prefix = (prefix as u32).min(bits);
            let base: u128 = ip.iter().fold(0u128, |a, &x| (a << 8) | x as u128);
            let host_bits = bits - prefix;
            let span: u128 = if host_bits >= 128 { u128::MAX } else { (1u128 << host_bits) - 1 };
            let lo = base & !span;
            let hi = lo | span;
            let first = keys.partition_point(|(k, _)| *k < lo);
            for (k, i) in keys[first..].iter().take_while(|(k, _)| *k <= hi) {
                let _ = k;
                if (prefix as u8) >= out[*i].0 {
                    out[*i] = (prefix as u8, Some(code.clone()));
                }
            }
        }
    });
    out.into_iter().map(|(_, c)| c).collect()
}

/// Finds the country of every server that has none yet (by its name, then by
/// its IP address). Returns how many got one.
#[tauri::command(async)]
pub fn vpn_countries() -> usize {
    let f = load();
    let todo: Vec<Server> = f.servers.iter().filter(|s| s.country.is_none()).cloned().collect();
    if todo.is_empty() {
        return 0;
    }
    let mut found: Vec<(String, String)> = Vec::new();
    let mut by_ip: Vec<(String, std::net::IpAddr)> = Vec::new();
    // Resolve names many at a time.
    for chunk in todo.chunks(48) {
        let handles: Vec<_> = chunk
            .iter()
            .cloned()
            .map(|s| {
                std::thread::spawn(move || {
                    if let Some(c) = country_from_name(&s.name) {
                        return (s.id, Some(Ok(c)));
                    }
                    let ip = parse_link(&s.uri).and_then(|l| {
                        use std::net::ToSocketAddrs;
                        (l.host.as_str(), l.port).to_socket_addrs().ok()?.next().map(|a| a.ip())
                    });
                    (s.id, ip.map(Err))
                })
            })
            .collect();
        for h in handles {
            match h.join() {
                Ok((id, Some(Ok(c)))) => found.push((id, c)),
                Ok((id, Some(Err(ip)))) => by_ip.push((id, ip)),
                Ok((id, None)) => found.push((id, String::new())),
                Err(_) => {}
            }
        }
    }
    let db = if by_ip.is_empty() { None } else { ensure_country_db() };
    if let Some(db) = db {
        let ips: Vec<std::net::IpAddr> = by_ip.iter().map(|(_, ip)| *ip).collect();
        for ((id, _), c) in by_ip.iter().zip(countries_of(&db, &ips)) {
            found.push((id.clone(), c.unwrap_or_default()));
        }
    }
    let n = found.iter().filter(|(_, c)| !c.is_empty()).count();
    let _ = edit(|f| {
        for (id, c) in &found {
            if let Some(s) = f.servers.iter_mut().find(|s| &s.id == id) {
                s.country = Some(c.clone());
            }
        }
        Ok(())
    });
    n
}

// ---------------------------------------------------------------------------
// Core process
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub(crate) fn kill_with_browser(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::*;
    unsafe {
        let Ok(job) = CreateJobObjectW(None, None) else { return };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
        // The job handle stays open for the browser's lifetime on purpose.
    }
}
#[cfg(not(windows))]
pub(crate) fn kill_with_browser(_: &std::process::Child) {}

/// The local proxy keeps the same port from start to start (the page
/// engine remembers it); another free one only when it is taken.
fn steady_port() -> Option<u16> {
    let file = core_dir()?.join("port.txt");
    if let Some(p) = std::fs::read_to_string(&file).ok().and_then(|t| t.trim().parse::<u16>().ok()) {
        if p > 1024 && std::net::TcpListener::bind(("127.0.0.1", p)).is_ok() {
            return Some(p);
        }
    }
    let p = free_port()?;
    let _ = std::fs::write(&file, p.to_string());
    Some(p)
}

fn free_port() -> Option<u16> {
    std::net::TcpListener::bind("127.0.0.1:0").ok()?.local_addr().ok().map(|a| a.port())
}

fn set_status(state: &str, server: &str, error: &str) {
    if let Ok(mut s) = STATUS.lock() {
        *s = Some(Status { state: state.into(), server: server.into(), error: error.into() });
    }
}

/// Checks a config with the core itself (`xray run -test`).
fn test_config(exe: &Path, cfg: &Path) -> Result<(), String> {
    let out = hidden(&mut std::process::Command::new(exe))
        .args(["run", "-test", "-c"])
        .arg(cfg)
        .current_dir(exe.parent().unwrap_or(Path::new(".")))
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let line = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
    Err(line.chars().take(200).collect())
}

/// The local proxy the browser always uses (when the core is installed):
/// its port never changes while the browser runs, only what is behind it.
struct Router {
    port: u16,
    child: std::process::Child,
    /// The server behind it, or `None` for direct.
    server: Option<Server>,
    direct_ru: bool,
}

static ROUTER: Mutex<Option<Router>> = Mutex::new(None);

pub(crate) fn router_port() -> Option<u16> {
    ROUTER.lock().ok()?.as_ref().map(|r| r.port)
}

/// Puts `server` (or direct, for `None`) behind the local proxy, on the
/// same port, without restarting the browser.
fn switch_router(server: Option<&Server>, direct_ru: bool) -> Result<(), String> {
    let mut guard = ROUTER.lock().map_err(|_| "VPN недоступен".to_string())?;
    let r = guard.as_mut().ok_or("Местный прокси не запущен")?;
    let port = r.port;
    let cfg = match server {
        Some(s) => config(s, port, direct_ru).ok_or("Ключ сервера не распознан")?,
        None => direct_config(port),
    };
    let _ = r.child.kill();
    let _ = r.child.wait();
    // The port is free again right after the old core exits.
    let mut last = String::new();
    for _ in 0..10 {
        match spawn_core(&cfg, port) {
            Ok(child) => {
                r.child = child;
                r.server = server.cloned();
                r.direct_ru = direct_ru;
                return Ok(());
            }
            Err(e) => last = e,
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    // Never leave the browser without internet: fall back to direct.
    if server.is_some() {
        if let Ok(child) = spawn_core(&direct_config(port), port) {
            r.child = child;
            r.server = None;
        }
    }
    Err(last)
}

/// Restarts the local proxy if it ever stops, so the browser keeps working.
fn watch_router() {
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(2));
        let dead = ROUTER
            .lock()
            .ok()
            .and_then(|mut g| g.as_mut().map(|r| matches!(r.child.try_wait(), Ok(Some(_)))))
            .unwrap_or(false);
        if dead {
            let (server, ru) = ROUTER
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|r| (r.server.clone(), r.direct_ru)))
                .unwrap_or((None, false));
            if switch_router(server.as_ref(), ru).is_err() {
                let _ = switch_router(None, false);
            }
        }
    });
}

/// Called before the browser starts: waits for a previous copy that is
/// restarting, then starts the VPN when it is on.
pub fn prepare() {
    // Never reuse a proxy address inherited from the copy that restarted us.
    std::env::remove_var(ENV_ARGS);
    // A restart (VPN on/off) waits for the old copy to close first.
    if let Some(pid) = std::env::args().find_map(|a| a.strip_prefix(WAIT_ARG).and_then(|p| p.parse::<u32>().ok())) {
        wait_for_exit(pid);
    }
    crate::cleanup::stale_processes(IDENTIFIER);
    let file = load();
    // Without the core there is no local proxy yet: the browser goes direct
    // (turning the VPN on the first time restarts it once).
    if !core_exe().is_some_and(|p| p.exists()) {
        if file.enabled {
            set_status("error", "", "Ядро VPN не установлено");
        } else {
            set_status("off", "", "");
        }
        return;
    }
    let mut vpn_on = false;
    let router = if file.enabled && !file.servers.is_empty() {
        // The chosen server usually works; if not, try a few others (by ping).
        match find_working(&file, file.selected.as_deref(), 4, Duration::from_secs(20)) {
            Some((server, port, child)) => {
                if file.selected.as_deref() != Some(server.id.as_str()) {
                    let _ = edit(|f| {
                        f.selected = Some(server.id.clone());
                        Ok(())
                    });
                }
                set_status("on", &server.name, "");
                vpn_on = true;
                Some(Router { port, child, server: Some(server), direct_ru: file.direct_ru })
            }
            None => {
                set_status("error", "", "Серверы не отвечают, браузер работает без VPN");
                None
            }
        }
    } else {
        if file.enabled {
            set_status("error", "", "Нет серверов");
        } else {
            set_status("off", "", "");
        }
        None
    };
    let router = router.or_else(|| {
        let port = steady_port()?;
        let child = spawn_core(&direct_config(port), port).ok()?;
        Some(Router { port, child, server: None, direct_ru: false })
    });
    let Some(router) = router else { return };
    let port = router.port;
    if let Ok(mut g) = ROUTER.lock() {
        *g = Some(router);
    }
    watch_router();
    // With the VPN on at start, WebRTC may not go around it; with it off,
    // calls (Discord and others) keep working directly.
    let webrtc = if vpn_on { " --force-webrtc-ip-handling-policy=disable_non_proxied_udp" } else { "" };
    let args = format!("{} --proxy-server=socks5://127.0.0.1:{port}{webrtc}", crate::browser::BROWSER_ARGS);
    std::env::set_var(ENV_ARGS, args);
    PROXY_PORT.store(port, std::sync::atomic::Ordering::Relaxed);
}

fn start_core(server: &Server, direct_ru: bool) -> Result<(u16, std::process::Child), String> {
    let port = free_port().ok_or("Нет свободного порта")?;
    let cfg = config(server, port, direct_ru).ok_or("Ключ сервера не распознан")?;
    spawn_core(&cfg, port).map(|c| (port, c))
}

/// Starts the core with a config and waits until its local port answers.
fn spawn_core(cfg: &Value, port: u16) -> Result<std::process::Child, String> {
    let exe = core_exe().filter(|p| p.exists()).ok_or("Ядро VPN не установлено")?;
    let path = exe.with_file_name(format!("otterium-{port}.json"));
    std::fs::write(&path, serde_json::to_vec_pretty(&cfg).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let child = hidden(&mut std::process::Command::new(&exe))
        .args(["run", "-c"])
        .arg(&path)
        .current_dir(exe.parent().unwrap_or(Path::new(".")))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Не удалось запустить ядро VPN: {e}"))?;
    kill_with_browser(&child);
    let mut child = child;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        if std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(200)).is_ok() {
            let _ = std::fs::remove_file(&path);
            return Ok(child);
        }
        if let Ok(Some(_)) = child.try_wait() {
            return Err(test_config(&exe, &path).err().unwrap_or_else(|| "Ядро VPN остановилось".into()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = std::fs::remove_file(&path);
    Err("Ядро VPN не ответило".into())
}

/// Whether the internet opens through the local proxy (a real page request).
fn proxy_works(port: u16, secs: u32) -> bool {
    let out = hidden(&mut std::process::Command::new(CURL))
        .args(["-s", "-o", "NUL", "-w", "%{http_code}", "--max-time", &secs.to_string()])
        .arg("--socks5-hostname")
        .arg(format!("127.0.0.1:{port}"))
        .arg("https://www.gstatic.com/generate_204")
        .output();
    matches!(out, Ok(o) if String::from_utf8_lossy(&o.stdout).trim() == "204")
}

/// Starts the core with a server and checks the internet opens through it.
fn try_server(server: &Server, direct_ru: bool, secs: u32) -> Option<(u16, std::process::Child)> {
    let (port, mut child) = start_core(server, direct_ru).ok()?;
    if proxy_works(port, secs) {
        Some((port, child))
    } else {
        let _ = child.kill();
        let _ = child.wait();
        None
    }
}

/// TCP connect time to each server, measured many at a time.
fn ping_all(servers: &[Server], timeout: Duration) -> Vec<(String, Option<u32>)> {
    let mut out = Vec::with_capacity(servers.len());
    for chunk in servers.chunks(48) {
        let handles: Vec<_> = chunk
            .iter()
            .cloned()
            .map(|s| {
                std::thread::spawn(move || {
                    let ms = parse_link(&s.uri).and_then(|l| {
                        use std::net::ToSocketAddrs;
                        let addr = (l.host.as_str(), l.port).to_socket_addrs().ok()?.next()?;
                        let t = Instant::now();
                        std::net::TcpStream::connect_timeout(&addr, timeout).ok()?;
                        Some(t.elapsed().as_millis() as u32)
                    });
                    (s.id, ms)
                })
            })
            .collect();
        out.extend(handles.into_iter().filter_map(|h| h.join().ok()));
    }
    out
}

/// Finds a working server: `first` (if given), then the others by ping.
/// Returns the server and its running core.
fn find_working(f: &VpnFile, first: Option<&str>, tries: usize, deadline: Duration) -> Option<(Server, u16, std::process::Child)> {
    let start = Instant::now();
    let mut order: Vec<Server> = Vec::new();
    if let Some(s) = first.and_then(|id| f.servers.iter().find(|s| s.id == id)) {
        order.push(s.clone());
    }
    let mut pings: Vec<(String, u32)> = ping_all(&f.servers, Duration::from_millis(1500))
        .into_iter()
        .filter_map(|(id, ms)| ms.map(|m| (id, m)))
        .collect();
    pings.sort_by_key(|p| p.1);
    for (id, _) in pings {
        if order.len() >= tries {
            break;
        }
        if let Some(s) = f.servers.iter().find(|s| s.id == id) {
            if !order.iter().any(|o| o.id == s.id) {
                order.push(s.clone());
            }
        }
    }
    for s in order {
        if start.elapsed() > deadline {
            break;
        }
        if let Some((port, child)) = try_server(&s, f.direct_ru, 6) {
            return Some((s, port, child));
        }
    }
    None
}

#[cfg(windows)]
fn wait_for_exit(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(h, 15_000);
            let _ = CloseHandle(h);
        }
    }
}
#[cfg(not(windows))]
fn wait_for_exit(_: u32) {}

/// Starts a new copy of the browser (after this one closes) and closes this one.
fn restart(app: &AppHandle) -> Result<(), String> {
    crate::browser::persist_session(app);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .env_remove(ENV_ARGS)
        .arg(format!("{WAIT_ARG}{}", std::process::id()))
        .spawn()
        .map_err(|e| format!("Не удалось перезапустить браузер: {e}"))?;
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ServerView {
    id: String,
    name: String,
    proto: String,
    host: String,
    port: u16,
    sub: Option<String>,
    country: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VpnState {
    enabled: bool,
    direct_ru: bool,
    selected: Option<String>,
    servers: Vec<ServerView>,
    subs: Vec<Sub>,
    status: Status,
    core_installed: bool,
    seeded: bool,
    /// The local proxy runs, so changes apply without a restart.
    live: bool,
}

fn state() -> VpnState {
    let f = load();
    let servers = f
        .servers
        .iter()
        .map(|s| {
            let l = parse_link(&s.uri);
            ServerView {
                id: s.id.clone(),
                name: s.name.clone(),
                proto: s.uri.split("://").next().unwrap_or("").to_ascii_uppercase(),
                host: l.as_ref().map(|l| l.host.clone()).unwrap_or_default(),
                port: l.map(|l| l.port).unwrap_or(0),
                sub: s.sub.clone(),
                country: s.country.clone(),
            }
        })
        .collect();
    VpnState {
        enabled: f.enabled,
        direct_ru: f.direct_ru,
        selected: f.selected,
        servers,
        subs: f.subs,
        status: STATUS.lock().ok().and_then(|s| s.clone()).unwrap_or_else(|| Status { state: "off".into(), ..Default::default() }),
        core_installed: core_exe().is_some_and(|p| p.exists()),
        seeded: f.seeded,
        live: router_port().is_some(),
    }
}

#[tauri::command]
pub fn vpn_state() -> VpnState {
    state()
}

/// A stable id of this computer for subscription panels that limit devices
/// (Remnawave and others require an `x-hwid` header). Derived from the
/// Windows machine id, so it never reveals it.
fn hwid() -> String {
    use sha2::{Digest, Sha256};
    #[cfg(windows)]
    let guid: String = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey("SOFTWARE\\Microsoft\\Cryptography")
        .and_then(|k| k.get_value("MachineGuid"))
        .unwrap_or_default();
    #[cfg(not(windows))]
    let guid = String::new();
    let hash = Sha256::digest(format!("otterium-hwid:{guid}").as_bytes());
    hash.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn fetch_sub(url: &str) -> Result<(Vec<String>, String), String> {
    let agent = format!("Otterium/{}", env!("CARGO_PKG_VERSION"));
    let out = hidden(&mut std::process::Command::new(CURL))
        .args(["-s", "-f", "-L", "--max-time", "20", "-A", &agent, "-D", "-"])
        .args(["-H", &format!("x-hwid: {}", hwid())])
        .args(["-H", "x-device-os: Windows", "-H", "x-ver-os: 10", "-H", "x-device-model: Otterium"])
        .arg(url)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Не удалось загрузить подписку".into());
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    // Headers of the last response, then the body.
    let (head, body) = match text.rfind("\r\n\r\n") {
        Some(i) if text[..i].contains("HTTP/") => (text[..i].to_string(), text[i + 4..].to_string()),
        _ => (String::new(), text),
    };
    let mut title = String::new();
    for line in head.lines() {
        if let Some(v) = line.strip_prefix("profile-title:").or_else(|| line.strip_prefix("Profile-Title:")) {
            let v = v.trim();
            title = v
                .strip_prefix("base64:")
                .and_then(|b| b64(b).and_then(|x| String::from_utf8(x).ok()))
                .unwrap_or_else(|| v.to_string());
        }
    }
    let links = links_in(&body);
    if links.is_empty() {
        return Err("В подписке нет поддерживаемых серверов".into());
    }
    Ok((links, title))
}

fn apply_sub(f: &mut VpnFile, sub_id: &str, links: Vec<String>) {
    let selected_uri = f.selected.as_ref().and_then(|id| f.servers.iter().find(|s| &s.id == id)).map(|s| s.uri.clone());
    f.servers.retain(|s| s.sub.as_deref() != Some(sub_id));
    for uri in links.into_iter().take(MAX_PER_SUB) {
        if f.servers.iter().any(|s| s.uri == uri) {
            continue;
        }
        let name = parse_link(&uri).map(|l| l.name).unwrap_or_default();
        let id = new_id();
        if selected_uri.as_deref() == Some(uri.as_str()) {
            f.selected = Some(id.clone());
        }
        let country = country_from_name(&name);
        f.servers.push(Server { id, name, uri, sub: Some(sub_id.to_string()), country });
    }
}

/// Adds a subscription address or one or more keys. Returns how many servers
/// were added.
#[tauri::command(async)]
pub fn vpn_add(text: String) -> Result<usize, String> {
    let text = text.trim().to_string();
    if text.starts_with("http://") || text.starts_with("https://") {
        let (links, title) = fetch_sub(&text)?;
        let count = links.len();
        edit(|f| {
            let id = match f.subs.iter().find(|s| s.url == text) {
                Some(s) => s.id.clone(),
                None => {
                    let id = new_id();
                    let name = if title.is_empty() {
                        url::Url::parse(&text).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default()
                    } else {
                        title.clone()
                    };
                    f.subs.push(Sub { id: id.clone(), url: text.clone(), name, updated: 0, free: false });
                    id
                }
            };
            if let Some(s) = f.subs.iter_mut().find(|s| s.id == id) {
                s.updated = chrono::Utc::now().timestamp();
            }
            apply_sub(f, &id, links);
            if f.selected.is_none() {
                f.selected = f.servers.first().map(|s| s.id.clone());
            }
            Ok(count)
        })
    } else {
        let links = links_in(&text);
        if links.is_empty() {
            return Err("Не похоже на ключ VPN. Нужна ссылка vless://, vmess://, trojan://, ss:// или адрес подписки".into());
        }
        edit(|f| {
            let mut n = 0;
            for uri in links {
                if f.servers.iter().any(|s| s.uri == uri) {
                    continue;
                }
                let name = parse_link(&uri).map(|l| l.name).unwrap_or_default();
                let country = country_from_name(&name);
                f.servers.push(Server { id: new_id(), name, uri, sub: None, country });
                n += 1;
            }
            if f.selected.is_none() {
                f.selected = f.servers.first().map(|s| s.id.clone());
            }
            Ok(n)
        })
    }
}

#[tauri::command(async)]
pub fn vpn_refresh() -> Result<usize, String> {
    let subs = load().subs;
    let mut total = 0;
    let mut last_err = None;
    for s in subs {
        match fetch_sub(&s.url) {
            Ok((links, _)) => {
                total += links.len();
                edit(|f| {
                    apply_sub(f, &s.id, links);
                    if let Some(x) = f.subs.iter_mut().find(|x| x.id == s.id) {
                        x.updated = chrono::Utc::now().timestamp();
                    }
                    Ok(())
                })?;
            }
            Err(e) => last_err = Some(e),
        }
    }
    match (total, last_err) {
        (0, Some(e)) => Err(e),
        _ => Ok(total),
    }
}

#[tauri::command]
pub fn vpn_remove(id: String) -> Result<(), String> {
    edit(|f| {
        f.servers.retain(|s| s.id != id);
        if f.subs.iter().any(|s| s.id == id) {
            f.subs.retain(|s| s.id != id);
            f.servers.retain(|s| s.sub.as_deref() != Some(id.as_str()));
        }
        if f.selected.as_ref().is_some_and(|sel| !f.servers.iter().any(|s| &s.id == sel)) {
            f.selected = f.servers.first().map(|s| s.id.clone());
        }
        Ok(())
    })
}

/// Picks a server; while the VPN is on the browser restarts to use it.
#[tauri::command(async)]
pub fn vpn_select(app: AppHandle, id: String) -> Result<bool, String> {
    let enabled = edit(|f| {
        if !f.servers.iter().any(|s| s.id == id) {
            return Err("Сервер не найден".into());
        }
        f.selected = Some(id.clone());
        Ok(f.enabled)
    })?;
    if enabled {
        check_selected()?;
        apply(&app)?;
    }
    Ok(enabled)
}

/// Puts the saved choice behind the local proxy (on/off, server, Russian
/// sites); restarts the browser only when there is no local proxy yet.
fn apply(app: &AppHandle) -> Result<(), String> {
    if router_port().is_none() {
        return restart(app);
    }
    let f = load();
    let result = if f.enabled {
        let first = f.selected.clone();
        let (server, _, mut child) = find_working(&f, first.as_deref(), 12, Duration::from_secs(70))
            .ok_or("Не нашлось рабочего сервера, обновите подписки или добавьте свой ключ")?;
        let _ = child.kill();
        let _ = child.wait();
        if first.as_deref() != Some(server.id.as_str()) {
            edit(|x| {
                x.selected = Some(server.id.clone());
                Ok(())
            })?;
        }
        switch_router(Some(&server), f.direct_ru).map(|_| server.name.clone())
    } else {
        switch_router(None, false).map(|_| String::new())
    };
    match result {
        Ok(name) if f.enabled => set_status("on", &name, ""),
        Ok(_) => set_status("off", "", ""),
        Err(e) => {
            let _ = edit(|x| {
                x.enabled = false;
                Ok(())
            });
            set_status("error", "", &e);
            notify(app);
            return Err(e);
        }
    }
    notify(app);
    Ok(())
}

/// Tells the window and the tray that the VPN changed.
fn notify(app: &AppHandle) {
    let _ = tauri::Emitter::emit_to(app, "main", "vpn-changed", ());
    crate::tray::refresh(app);
}

#[tauri::command(async)]
pub fn vpn_set_direct_ru(app: AppHandle, on: bool) -> Result<bool, String> {
    let enabled = edit(|f| {
        f.direct_ru = on;
        Ok(f.enabled)
    })?;
    if enabled {
        check_selected()?;
        apply(&app)?;
    }
    Ok(enabled)
}

/// Builds and tests the config of the selected server.
fn check_selected() -> Result<(), String> {
    let f = load();
    let server = f.servers.iter().find(|s| Some(&s.id) == f.selected.as_ref()).ok_or("Выберите сервер")?;
    let exe = core_exe().filter(|p| p.exists()).ok_or("Ядро VPN не установлено")?;
    let cfg = config(server, free_port().unwrap_or(10808), f.direct_ru).ok_or("Ключ сервера не распознан")?;
    let path = exe.with_file_name("otterium-test.json");
    std::fs::write(&path, serde_json::to_vec(&cfg).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let r = test_config(&exe, &path);
    let _ = std::fs::remove_file(&path);
    r.map_err(|e| format!("Сервер не подходит: {e}"))
}

/// Turns the VPN on or off, without restarting the browser (except the
/// very first time, before the local proxy exists).
#[tauri::command(async)]
pub fn vpn_connect(app: AppHandle, on: bool) -> Result<(), String> {
    if on {
        if !core_exe().is_some_and(|p| p.exists()) {
            install_core()?;
        }
        if load().servers.is_empty() {
            return Err("Сначала добавьте ключ или подписку".into());
        }
        // A broken chosen server is not an error: another working one is found.
        if check_selected().is_err() {
            let _ = edit(|f| {
                f.selected = None;
                Ok(())
            });
        }
        if router_port().is_none() {
            // First use: find a working server now, then restart once.
            let f = load();
            let (server, _, mut child) = find_working(&f, f.selected.as_deref(), 12, Duration::from_secs(70))
                .ok_or("Не нашлось рабочего сервера, обновите подписки или добавьте свой ключ")?;
            let _ = child.kill();
            let _ = child.wait();
            edit(|x| {
                x.selected = Some(server.id.clone());
                x.enabled = true;
                Ok(())
            })?;
            return restart(&app);
        }
    }
    edit(|f| {
        f.enabled = on;
        Ok(())
    })?;
    apply(&app)
}

/// Measures how fast each server answers (TCP connect time, in ms).
#[tauri::command(async)]
pub fn vpn_ping() -> Vec<(String, Option<u32>)> {
    ping_all(&load().servers, Duration::from_secs(3))
}

/// Finds the fastest server that really opens the internet and picks it.
/// While the VPN is on the browser restarts to use it.
#[tauri::command(async)]
pub fn vpn_best(app: AppHandle) -> Result<String, String> {
    if !core_exe().is_some_and(|p| p.exists()) {
        install_core()?;
    }
    let f = load();
    if f.servers.is_empty() {
        return Err("Сначала добавьте ключ или подписку".into());
    }
    let (server, _, mut child) = find_working(&f, None, 12, Duration::from_secs(70)).ok_or("Не нашлось рабочего сервера, обновите подписки")?;
    let _ = child.kill();
    let _ = child.wait();
    let enabled = edit(|x| {
        x.selected = Some(server.id.clone());
        Ok(x.enabled)
    })?;
    if enabled {
        apply(&app)?;
    }
    Ok(server.name)
}

/// Adds the free public lists once.
#[tauri::command(async)]
pub fn vpn_seed() -> Result<usize, String> {
    let first = edit(|f| {
        if f.seeded {
            return Ok(false);
        }
        f.seeded = true;
        Ok(true)
    })?;
    if !first {
        return Ok(0);
    }
    let mut total = 0;
    for (name, url) in FREE_SUBS {
        let Ok((links, _)) = fetch_sub(url) else { continue };
        total += links.len().min(MAX_PER_SUB);
        edit(|f| {
            let id = new_id();
            f.subs.push(Sub { id: id.clone(), url: url.into(), name: name.into(), updated: chrono::Utc::now().timestamp(), free: true });
            apply_sub(f, &id, links);
            if f.selected.is_none() {
                f.selected = f.servers.first().map(|s| s.id.clone());
            }
            Ok(())
        })?;
    }
    Ok(total)
}

/// Downloads the Xray core and checks it against the published SHA-256.
fn install_core() -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let dir = core_dir().ok_or("Нет папки данных")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip = dir.join("core.zip");
    let ok = hidden(&mut std::process::Command::new(CURL))
        .args(["-s", "-f", "-L", "--max-time", "300", "-o"])
        .arg(&zip)
        .arg(CORE_URL)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_file(&zip);
        return Err("Не удалось скачать ядро VPN".into());
    }
    let dgst = hidden(&mut std::process::Command::new(CURL))
        .args(["-s", "-f", "-L", "--max-time", "30"])
        .arg(format!("{CORE_URL}.dgst"))
        .output()
        .map_err(|e| e.to_string())?;
    let expected = String::from_utf8_lossy(&dgst.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("SHA2-256=").map(|h| h.trim().to_ascii_lowercase()))
        .ok_or("Не удалось проверить ядро VPN")?;
    let bytes = std::fs::read(&zip).map_err(|e| e.to_string())?;
    let actual: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected {
        let _ = std::fs::remove_file(&zip);
        return Err("Ядро VPN повреждено при скачивании, попробуйте ещё раз".into());
    }
    #[cfg(windows)]
    let ok = {
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
            .join("System32")
            .join("tar.exe");
        hidden(&mut std::process::Command::new(tar))
            .args(["-xf"])
            .arg(&zip)
            .args(["-C"])
            .arg(&dir)
            .args([CORE_NAME, "geoip.dat", "geosite.dat", "LICENSE"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    // Linux: unzip (bsdtar as a fallback), then make the core runnable.
    #[cfg(not(windows))]
    let ok = {
        let files = [CORE_NAME, "geoip.dat", "geosite.dat", "LICENSE"];
        let unzip = std::process::Command::new("unzip").arg("-o").arg("-q").arg(&zip).args(files).arg("-d").arg(&dir).status();
        let ok = unzip.map(|s| s.success()).unwrap_or(false)
            || std::process::Command::new("bsdtar").arg("-xf").arg(&zip).arg("-C").arg(&dir).args(files).status().map(|s| s.success()).unwrap_or(false);
        if ok {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir.join(CORE_NAME), std::fs::Permissions::from_mode(0o755));
        }
        ok
    };
    let _ = std::fs::remove_file(&zip);
    if !ok || !dir.join(CORE_NAME).exists() {
        return Err("Не удалось распаковать ядро VPN".into());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn vpn_install_core() -> Result<(), String> {
    install_core()
}

/// For the tray: turn on/off from the menu.
pub fn toggle_from_tray(app: &AppHandle) {
    let file = load();
    let on = !file.enabled;
    if on && file.servers.is_empty() {
        // Nothing to connect to yet: open the VPN window.
        crate::tray::show_main(app);
        let _ = tauri::Emitter::emit_to(app, "main", "menu-action", "vpn");
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = vpn_connect(app.clone(), on) {
            crate::tray::show_main(&app);
            let _ = tauri::Emitter::emit_to(&app, "main", "vpn-error", e);
        }
    });
}

pub fn is_on() -> bool {
    STATUS.lock().ok().and_then(|s| s.as_ref().map(|s| s.state == "on")).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        let v = parse_link("vless://11111111-2222-3333-4444-555555555555@example.com:443?type=tcp&security=reality&sni=www.microsoft.com&fp=chrome&pbk=abc&sid=12&flow=xtls-rprx-vision#My%20server").unwrap();
        assert_eq!(v.name, "My server");
        assert_eq!(v.port, 443);
        assert_eq!(v.outbound["streamSettings"]["realitySettings"]["publicKey"], "abc");
        assert_eq!(v.outbound["settings"]["vnext"][0]["users"][0]["flow"], "xtls-rprx-vision");

        let t = parse_link("trojan://pass@t.example.com:443?type=ws&path=%2Fws&host=t.example.com#Tro").unwrap();
        assert_eq!(t.outbound["streamSettings"]["security"], "tls");
        assert_eq!(t.outbound["streamSettings"]["wsSettings"]["path"], "/ws");

        // ss://base64(aes-256-gcm:secret)@1.2.3.4:8388#SS
        let s = parse_link("ss://YWVzLTI1Ni1nY206c2VjcmV0@1.2.3.4:8388#SS").unwrap();
        assert_eq!(s.outbound["settings"]["servers"][0]["method"], "aes-256-gcm");
        assert_eq!(s.outbound["settings"]["servers"][0]["password"], "secret");

        // vmess with base64 JSON
        let js = r#"{"v":"2","ps":"VM","add":"v.example.com","port":"443","id":"11111111-2222-3333-4444-555555555555","aid":"0","net":"ws","type":"none","host":"v.example.com","path":"/p","tls":"tls"}"#;
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut enc = String::new();
        for chunk in js.as_bytes().chunks(3) {
            let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
            let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
            for i in 0..4 {
                if i <= chunk.len() {
                    enc.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    enc.push('=');
                }
            }
        }
        let m = parse_link(&format!("vmess://{enc}")).unwrap();
        assert_eq!(m.name, "VM");
        assert_eq!(m.outbound["streamSettings"]["wsSettings"]["path"], "/p");

        assert!(parse_link("hello").is_none());
        assert_eq!(links_in(&format!("vless://u@h.com:1?security=tls#a\nvless://u@h.com:1#plain\nnot a link\nss://YWVzLTI1Ni1nY206c2VjcmV0@1.2.3.4:8388")).len(), 2);
    }

    /// Parses a saved subscription body (`OTTERIUM_SUB_FILE`) and writes the
    /// config of each server for the real core to test; prints counts only.
    #[test]
    fn saved_subscription() {
        let (Some(file), Some(dir)) = (std::env::var_os("OTTERIUM_SUB_FILE"), std::env::var_os("OTTERIUM_XRAY_TEST_DIR")) else { return };
        let body = std::fs::read_to_string(file).unwrap();
        let lines = body.lines().count();
        let links = links_in(&body);
        let total = if body.contains("://") { body.lines().filter(|l| l.contains("://")).count() } else { links.len() };
        println!("lines={lines} with_scheme={total} parsed={}", links.len());
        for (i, uri) in links.iter().enumerate() {
            let s = Server { id: i.to_string(), name: String::new(), uri: uri.clone(), sub: None, country: None };
            let cfg = config(&s, 10808, true).unwrap();
            std::fs::write(Path::new(&dir).join(format!("sub{i}.json")), serde_json::to_vec(&cfg).unwrap()).unwrap();
        }
    }

    /// Writes the config of every saved server (OTTERIUM_VPN_FILE) for the core to test.
    #[test]
    fn saved_servers() {
        let (Some(file), Some(dir)) = (std::env::var_os("OTTERIUM_VPN_FILE"), std::env::var_os("OTTERIUM_XRAY_TEST_DIR")) else { return };
        let f: VpnFile = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let mut none = 0;
        let before = f.servers.len();
        let kept: Vec<&Server> = f.servers.iter().filter(|s| parse_link(&s.uri).is_some()).collect();
        println!("kept={} dropped={}", kept.len(), before - kept.len());
        for (i, s) in kept.into_iter().enumerate() {
            match config(s, 10808, false) {
                Some(cfg) => std::fs::write(Path::new(&dir).join(format!("srv{i}.json")), serde_json::to_vec(&cfg).unwrap()).unwrap(),
                None => none += 1,
            }
        }
        println!("servers={} unparsed={none}", f.servers.len());
    }

    #[test]
    fn countries() {
        assert_eq!(country_from_name("🇩🇪 Germany").as_deref(), Some("de"));
        assert_eq!(country_from_name("[NL] fast").as_deref(), Some("nl"));
        assert_eq!(country_from_name("UK-1").as_deref(), Some("gb"));
        assert_eq!(country_from_name("My server").as_deref(), None);
        assert_eq!(country_from_name("VLESS").as_deref(), None);
        if let Some(db) = std::env::var_os("OTTERIUM_COUNTRY_DB") {
            let ips: Vec<std::net::IpAddr> = ["8.8.8.8", "77.88.8.8", "2a02:6b8::feed:0ff", "185.199.108.153", "95.217.0.1"].iter().map(|s| s.parse().unwrap()).collect();
            let t = Instant::now();
            let got = countries_of(Path::new(&db), &ips);
            println!("geoip: {got:?} in {:?}", t.elapsed());
            assert_eq!(got[0].as_deref(), Some("us"));
            assert_eq!(got[1].as_deref(), Some("ru"));
        }
    }

    /// Writes configs for every kind of link so the real core can test them
    /// (`OTTERIUM_XRAY_TEST_DIR`).
    #[test]
    fn write_sample_configs() {
        let Some(dir) = std::env::var_os("OTTERIUM_XRAY_TEST_DIR") else { return };
        let samples = [
            "vless://11111111-2222-3333-4444-555555555555@example.com:443?type=tcp&security=reality&sni=www.microsoft.com&fp=chrome&pbk=Z84J2IelR9ch3k8VtlVhhs5ycBUlXA7wHBWcBrjqnAw&sid=12&flow=xtls-rprx-vision#R",
            "vless://11111111-2222-3333-4444-555555555555@example.com:443?type=xhttp&security=tls&sni=example.com&path=%2Fx#X",
            "vless://11111111-2222-3333-4444-555555555555@example.com:443?type=grpc&security=tls&serviceName=g#G",
            "trojan://pass@t.example.com:443?type=ws&path=%2Fws&host=t.example.com#Tro",
            "ss://YWVzLTI1Ni1nY206c2VjcmV0@1.2.3.4:8388#SS",
        ];
        for (i, uri) in samples.iter().enumerate() {
            let s = Server { id: i.to_string(), name: String::new(), uri: uri.to_string(), sub: None, country: None };
            for ru in [false, true] {
                let cfg = config(&s, 10808, ru).unwrap();
                std::fs::write(Path::new(&dir).join(format!("c{i}_{ru}.json")), serde_json::to_vec_pretty(&cfg).unwrap()).unwrap();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Download routes
// ---------------------------------------------------------------------------

/// One way to fetch a file: directly, through the browser's VPN, or through
/// another server started just for the download (stopped when dropped).
pub(crate) struct Route {
    /// `None`: straight to the internet.
    pub proxy: Option<String>,
    /// Server name, or empty for direct.
    pub label: String,
    /// Country of the server (two letters), if known.
    pub country: String,
    child: Option<std::process::Child>,
}

impl Drop for Route {
    fn drop(&mut self) {
        if let Some(c) = self.child.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Servers that answered quickest lately (ids), kept a few minutes.
static FAST: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);

fn fastest_servers(f: &VpnFile, skip: Option<&str>, n: usize) -> Vec<Server> {
    let fresh = FAST.lock().ok().and_then(|g| g.as_ref().filter(|(t, _)| t.elapsed() < Duration::from_secs(600)).map(|(_, l)| l.clone()));
    let ids = fresh.unwrap_or_else(|| {
        // The user's own servers first, then a sample of the free ones:
        // pinging hundreds would take too long.
        let mut pool: Vec<Server> = f.servers.iter().filter(|s| !f.subs.iter().any(|u| u.free && Some(&u.id) == s.sub.as_ref())).take(48).cloned().collect();
        let free: Vec<Server> = f.servers.iter().filter(|s| !pool.iter().any(|p| p.id == s.id)).cloned().collect();
        let step = (free.len() / 48).max(1);
        pool.extend(free.into_iter().step_by(step).take(48));
        let mut pings: Vec<(String, u32)> = ping_all(&pool, Duration::from_millis(900)).into_iter().filter_map(|(id, ms)| ms.map(|m| (id, m))).collect();
        pings.sort_by_key(|p| p.1);
        let ids: Vec<String> = pings.into_iter().take(12).map(|p| p.0).collect();
        if let Ok(mut g) = FAST.lock() {
            *g = Some((Instant::now(), ids.clone()));
        }
        ids
    });
    ids.iter()
        .filter(|id| Some(id.as_str()) != skip)
        .filter_map(|id| f.servers.iter().find(|s| &s.id == id).cloned())
        .take(n)
        .collect()
}

/// The routes worth trying for a download: direct, the browser's VPN
/// server (when on) and up to `spare` other quick servers (only for https,
/// so nothing readable passes through a stranger's server).
pub(crate) fn download_routes(spare: usize, https: bool) -> Vec<Route> {
    let mut out = vec![Route { proxy: None, label: String::new(), country: String::new(), child: None }];
    let current = ROUTER.lock().ok().and_then(|g| g.as_ref().and_then(|r| r.server.clone().map(|s| (s, r.port))));
    let skip = current.as_ref().map(|(s, _)| s.id.clone());
    if let Some((s, port)) = current {
        out.push(Route { proxy: Some(format!("socks5h://127.0.0.1:{port}")), label: s.name, country: s.country.unwrap_or_default(), child: None });
    }
    if spare == 0 || !https || !core_exe().is_some_and(|p| p.exists()) {
        return out;
    }
    let f = load();
    if f.servers.is_empty() {
        return out;
    }
    let started: Vec<_> = fastest_servers(&f, skip.as_deref(), spare)
        .into_iter()
        .map(|s| std::thread::spawn(move || start_core(&s, false).ok().map(|(port, child)| (s, port, child))))
        .collect();
    for h in started {
        if let Ok(Some((s, port, child))) = h.join() {
            out.push(Route { proxy: Some(format!("socks5h://127.0.0.1:{port}")), label: s.name, country: s.country.unwrap_or_default(), child: Some(child) });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Traffic rules (for experienced users)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrafficRules {
    mode: String,
    rules: Vec<Rule>,
    xray_rules: String,
    core_installed: bool,
}

#[tauri::command]
pub fn traffic_rules() -> TrafficRules {
    let f = load();
    TrafficRules { mode: if custom_mode(&f) { "custom".into() } else { "all".into() }, rules: f.rules, xray_rules: f.xray_rules, core_installed: core_exe().is_some_and(|p| p.exists()) }
}

/// Saves the rules and puts them to work at once (same port, no restart).
#[tauri::command]
pub fn traffic_rules_set(mode: Option<String>, rules: Vec<Rule>, xray_rules: String) -> Result<(), String> {
    let xray = xray_rules.trim().to_string();
    if !xray.is_empty() {
        match serde_json::from_str::<Value>(&xray) {
            Ok(Value::Array(a)) if a.iter().all(|v| v.is_object()) => {}
            Ok(_) => return Err("Правила Xray: нужен список [ {…}, {…} ]".into()),
            Err(e) => return Err(format!("Правила Xray: ошибка в JSON — {e}")),
        }
    }
    for r in &rules {
        if !r.pattern.trim().is_empty() && xray_rule(r).is_none() {
            return Err(format!("Не понял правило «{}»", r.pattern.trim()));
        }
    }
    let rules: Vec<Rule> = rules.into_iter().filter(|r| !r.pattern.trim().is_empty()).collect();
    edit(|f| {
        if let Some(m) = mode.filter(|m| m == "all" || m == "custom") {
            f.traffic_mode = m;
        }
        f.rules = rules;
        f.xray_rules = xray;
        Ok(())
    })?;
    let current = ROUTER.lock().ok().and_then(|g| g.as_ref().map(|r| (r.server.clone(), r.direct_ru)));
    if let Some((server, ru)) = current {
        if let Err(e) = switch_router(server.as_ref(), ru) {
            // A bad expert rule must not leave the browser without internet.
            let _ = edit(|f| {
                f.xray_rules.clear();
                Ok(())
            });
            let _ = switch_router(server.as_ref(), ru);
            return Err(format!("Ядро VPN не приняло правила: {e}"));
        }
    }
    Ok(())
}
