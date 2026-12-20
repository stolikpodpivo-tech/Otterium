//! Update check against the project's GitHub releases.
//!
//! The browser asks GitHub for the latest release (no data about the user is
//! sent, only a plain request). If it is newer, the UI offers it once; on
//! "Update" the installer is downloaded to the temp folder and started in
//! passive mode, which replaces the app and starts it again.
//! Uses Windows' own curl.exe, so no HTTP library is bundled.

use serde::Serialize;
use tauri::AppHandle;

const LATEST: &str = "https://api.github.com/repos/stolikpodpivo-tech/Otterium/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/stolikpodpivo-tech/Otterium/releases/download/";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    url: String,
    notes: String,
}

fn curl() -> std::process::Command {
    let mut cmd = std::process::Command::new("curl.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split(['-', '+']).next()?;
    let mut it = v.split('.').map(|p| p.parse::<u64>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

/// `Ok(None)`: this is the latest version. `Err`: GitHub could not be reached.
#[tauri::command(async)]
pub fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    if cfg!(debug_assertions) {
        return Ok(None);
    }
    const OFFLINE: &str = "Не удалось проверить обновления: нет связи с GitHub";
    let out = curl()
        .args(["-s", "-f", "-L", "--max-time", "15"])
        .args(["-H", "Accept: application/vnd.github+json", "-H", "User-Agent: Otterium-Updater"])
        .arg(LATEST)
        .output()
        .map_err(|_| OFFLINE.to_string())?;
    if !out.status.success() {
        return Err(OFFLINE.into());
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| OFFLINE.to_string())?;
    Ok(latest_newer(&app, &json))
}

fn latest_newer(app: &AppHandle, json: &serde_json::Value) -> Option<UpdateInfo> {
    if json["draft"].as_bool() == Some(true) || json["prerelease"].as_bool() == Some(true) {
        return None;
    }
    let tag = json["tag_name"].as_str()?;
    let latest = parse_version(tag)?;
    let current = parse_version(&app.package_info().version.to_string())?;
    if latest <= current {
        return None;
    }
    let url = json["assets"]
        .as_array()?
        .iter()
        .filter_map(|a| a["browser_download_url"].as_str())
        .find(|u| u.to_ascii_lowercase().ends_with("-setup.exe") && u.starts_with(DOWNLOAD_PREFIX))?
        .to_string();
    let notes: String = json["body"].as_str().unwrap_or("").chars().take(400).collect();
    Some(UpdateInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        url,
        notes,
    })
}

/// Downloads the installer and starts it; the browser then closes so the
/// installer can replace it.
#[tauri::command(async)]
pub fn install_update(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with(DOWNLOAD_PREFIX) || !url.to_ascii_lowercase().ends_with("-setup.exe") {
        return Err("Неверная ссылка на обновление".into());
    }
    let name = url.rsplit('/').next().unwrap_or("Otterium-setup.exe");
    let path = std::env::temp_dir().join(name);
    let status = curl()
        .args(["-s", "-f", "-L", "--max-time", "600", "-o"])
        .arg(&path)
        .arg(&url)
        .status()
        .map_err(|e| format!("Не удалось скачать обновление: {e}"))?;
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if !status.success() || size < 512 * 1024 {
        let _ = std::fs::remove_file(&path);
        return Err("Не удалось скачать обновление".into());
    }
    crate::browser::persist_session(&app);
    std::process::Command::new(&path)
        .args(["/P", "/UPDATE", "/R"])
        .spawn()
        .map_err(|e| format!("Не удалось запустить установщик: {e}"))?;
    app.exit(0);
    Ok(())
}
