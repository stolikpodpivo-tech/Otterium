//! Registers Otterium with Windows as a web browser (per user, no admin rights)
//! so it shows up in Settings → Apps → Default apps, and reports whether it is
//! the current default. Windows does not let programs make themselves the
//! default: the user confirms it in Settings, which we open for them.

pub const PROG_ID: &str = "OtteriumHTML";
pub const PDF_PROG_ID: &str = "OtteriumPDF";

/// File types Otterium offers to open (Settings → Default apps), like other
/// browsers do. PDF has its own document type, the rest are web documents.
pub const FILE_TYPES: [&str; 9] = [".avif", ".htm", ".html", ".pdf", ".shtml", ".svg", ".webp", ".xht", ".xhtml"];

/// `file:///…` for a local file of one of [`FILE_TYPES`] that exists.
pub fn local_file_url(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches('"');
    let path = if raw.to_ascii_lowercase().starts_with("file:") {
        url::Url::parse(raw).ok()?.to_file_path().ok()?
    } else {
        std::path::PathBuf::from(raw)
    };
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    if !FILE_TYPES.iter().any(|t| t[1..] == ext) || !path.is_file() {
        return None;
    }
    let path = path.canonicalize().unwrap_or(path);
    // canonicalize adds the \\?\ prefix on Windows; a file URL wants it gone.
    let path = std::path::PathBuf::from(path.to_string_lossy().trim_start_matches(r"\\?\").to_string());
    url::Url::from_file_path(&path).ok().map(|u| u.to_string())
}
pub const APP_KEY: &str = "Otterium";

/// Links Otterium was started with; the first `init` opens them as tabs.
static LAUNCH_URLS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn set_launch_urls(urls: Vec<String>) {
    if let Ok(mut v) = LAUNCH_URLS.lock() {
        *v = urls;
    }
}

pub fn take_launch_urls() -> Vec<String> {
    LAUNCH_URLS.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
}

/// URLs and files passed on the command line (`otterium.exe "https://…"`,
/// or a page, PDF or picture opened from Explorer). Other local files and
/// other schemes are never opened.
pub fn urls_from_args<I: IntoIterator<Item = String>>(args: I) -> Vec<String> {
    args.into_iter()
        .skip(1)
        .map(|a| a.trim().trim_matches('"').to_string())
        .filter_map(|a| {
            let l = a.to_ascii_lowercase();
            if l.starts_with("http://") || l.starts_with("https://") {
                Some(a)
            } else {
                local_file_url(&a)
            }
        })
        .collect()
}

#[cfg(windows)]
mod imp {
    use super::{APP_KEY, FILE_TYPES, PDF_PROG_ID, PROG_ID};
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;

    const CAPS: &str = r"Software\Clients\StartMenuInternet\Otterium\Capabilities";

    fn set(root: &RegKey, path: &str, name: &str, value: &str) -> std::io::Result<()> {
        let (key, _) = root.create_subkey(path)?;
        key.set_value(name, &value.to_string())
    }

    pub fn register() -> std::io::Result<()> {
        let exe = std::env::current_exe()?;
        let exe = exe.to_string_lossy().to_string();
        let icon = format!("\"{exe}\",0");
        let open = format!("\"{exe}\" \"%1\"");
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);

        // The document types links and files point at.
        for (id, name) in [(PROG_ID, "Otterium HTML Document"), (PDF_PROG_ID, "Otterium PDF Document")] {
            let cls = format!(r"Software\Classes\{id}");
            set(&hkcu, &cls, "", name)?;
            set(&hkcu, &cls, "FriendlyTypeName", name)?;
            set(&hkcu, &format!(r"{cls}\Application"), "ApplicationName", "Otterium")?;
            set(&hkcu, &format!(r"{cls}\Application"), "ApplicationIcon", &icon)?;
            set(&hkcu, &format!(r"{cls}\Application"), "ApplicationCompany", "Silentium")?;
            set(&hkcu, &format!(r"{cls}\DefaultIcon"), "", &icon)?;
            set(&hkcu, &format!(r"{cls}\shell\open\command"), "", &open)?;
        }

        // The browser entry shown in Default apps.
        let client = r"Software\Clients\StartMenuInternet\Otterium";
        set(&hkcu, client, "", "Otterium")?;
        set(&hkcu, &format!(r"{client}\DefaultIcon"), "", &icon)?;
        set(&hkcu, &format!(r"{client}\shell\open\command"), "", &format!("\"{exe}\""))?;
        set(&hkcu, CAPS, "ApplicationName", "Otterium")?;
        set(&hkcu, CAPS, "ApplicationIcon", &icon)?;
        set(&hkcu, CAPS, "ApplicationDescription", "Otterium — fast, private browser")?;
        set(&hkcu, &format!(r"{CAPS}\StartMenu"), "StartMenuInternet", APP_KEY)?;
        for scheme in ["http", "https"] {
            set(&hkcu, &format!(r"{CAPS}\URLAssociations"), scheme, PROG_ID)?;
        }
        for ext in FILE_TYPES {
            let id = if ext == ".pdf" { PDF_PROG_ID } else { PROG_ID };
            set(&hkcu, &format!(r"{CAPS}\FileAssociations"), ext, id)?;
            // "Open with" lists Otterium for the type.
            set(&hkcu, &format!(r"Software\Classes\{ext}\OpenWithProgids"), id, "")?;
        }
        set(&hkcu, r"Software\RegisteredApplications", APP_KEY, CAPS)?;
        Ok(())
    }

    /// The browser the user picked for a link scheme. Newer Windows 11 builds
    /// keep the choice in `UserChoiceLatest\ProgId` and may leave an old one in
    /// `UserChoice`, so the newer place wins.
    fn chosen(hkcu: &RegKey, scheme: &str) -> Option<String> {
        let base = format!(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{scheme}");
        let read = |path: String| {
            hkcu.open_subkey_with_flags(path, KEY_READ)
                .and_then(|k| k.get_value::<String, _>("ProgId"))
                .ok()
                .filter(|id| !id.is_empty())
        };
        read(format!(r"{base}\UserChoiceLatest\ProgId"))
            .or_else(|| read(format!(r"{base}\UserChoiceLatest")))
            .or_else(|| read(format!(r"{base}\UserChoice")))
    }

    pub fn is_default() -> bool {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        ["https", "http"]
            .iter()
            .all(|s| chosen(&hkcu, s).is_some_and(|id| id.eq_ignore_ascii_case(PROG_ID)))
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn register() -> std::io::Result<()> {
        Ok(())
    }
    pub fn is_default() -> bool {
        false
    }
}

/// Writes the registration in the background. Skipped for debug builds so a
/// dev binary in `target\debug` never takes over the installed browser.
pub fn register_in_background() {
    if cfg!(debug_assertions) {
        return;
    }
    std::thread::spawn(|| {
        if let Err(e) = imp::register() {
            eprintln!("default browser registration failed: {e}");
        }
    });
}

#[tauri::command(async)]
pub fn default_browser_status() -> bool {
    imp::is_default()
}

/// Opens Windows Settings on Otterium's Default apps page.
#[tauri::command(async)]
pub fn make_default_browser() -> Result<(), String> {
    if !cfg!(debug_assertions) {
        let _ = imp::register();
    }
    let page = format!("ms-settings:defaultapps?registeredAppUser={APP_KEY}");
    open::that_detached(&page)
        .or_else(|_| open::that_detached("ms-settings:defaultapps"))
        .map_err(|e| format!("Не удалось открыть настройки Windows: {e}"))
}
