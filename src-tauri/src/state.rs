use crate::model::Config;
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
use tauri::Webview;

pub const BLANK_TITLE: &str = "Новая вкладка";
pub const SETTINGS_URL: &str = "otterium://settings";
pub const SETTINGS_TITLE: &str = "Настройки";

#[derive(Clone)]
pub struct Tab {
    pub id: String,
    pub title: String,
    /// Web address loaded (or to be loaded) in this tab's own webview.
    pub url: Option<String>,
    /// Internal page shown on top of the web page (`otterium://settings`).
    /// The tab's webview, if any, is kept hidden underneath, so "Back" returns
    /// to the page exactly as it was.
    pub internal: Option<String>,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub audible: bool,
    pub muted: bool,
    /// Icon address reported by the page.
    pub favicon: Option<String>,
    /// Every tab owns a webview while it is "awake". Sleeping tabs keep only
    /// their URL and title and get a fresh webview when selected again.
    pub webview: Option<Webview>,
    pub last_active: Instant,
    /// The hidden webview was asked to suspend (no timers, no scripts).
    pub suspended: bool,
    /// The webview is currently shown.
    pub visible: bool,
    /// Pinned: a small icon at the start of the tab strip that is not
    /// closed by accident.
    pub pinned: bool,
    /// The tab a link in which opened this one in the background: tabs
    /// opened from one page line up after it in the order they were opened.
    pub opener: Option<String>,
}

/// A tab that was closed, for "Reopen closed tab" and the list of them.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedTab {
    pub url: String,
    pub title: String,
    pub favicon: Option<String>,
}

impl Tab {
    pub fn blank(id: String) -> Self {
        Self {
            id,
            title: BLANK_TITLE.into(),
            url: None,
            internal: None,
            loading: false,
            can_back: false,
            can_forward: false,
            audible: false,
            muted: false,
            favicon: None,
            webview: None,
            last_active: Instant::now(),
            suspended: false,
            visible: false,
            pinned: false,
            opener: None,
        }
    }

    pub fn open(id: String, url: String) -> Self {
        Self {
            title: crate::model::pretty_host(&url),
            url: Some(url),
            loading: true,
            ..Tab::blank(id)
        }
    }

    /// The web page of this tab is what the user currently sees.
    pub fn shows_web(&self) -> bool {
        self.internal.is_none() && self.url.is_some()
    }
}

pub struct Ui {
    pub tabs: Vec<Tab>,
    pub active: Option<String>,
    /// Height of the browser chrome in logical pixels.
    pub chrome_height: f64,
    /// Width occupied by sidebar in logical pixels.
    pub sidebar_width: f64,
    /// A modal of the chrome UI is covering the content area.
    pub overlay: bool,
    /// Docked side webview (web panel).
    pub dock: Option<Webview>,
    pub dock_url: Option<String>,
    pub dock_bounds: Option<(f64, f64, f64, f64)>, // x,y,w,h logical
    pub dock_hidden: bool,
    /// Panel sites that have hotkeys stay loaded (hidden) when the panel
    /// switches to another site, so their hotkeys keep working: (url, view).
    pub dock_kept: Vec<(String, Webview)>,
    pub closed: Vec<ClosedTab>,
    /// The active page requested HTML fullscreen (YouTube, video players).
    pub fullscreen: bool,
    /// A panel site that kept playing after the panel was closed (the
    /// bottom player): (url, view). Its view is hidden but keeps playing.
    pub player: Option<(String, Webview)>,
    /// Height of the bottom player bar in logical pixels (0 = none).
    pub bottom_inset: f64,
    /// The panel view shows sites as on a phone.
    pub dock_mobile: bool,
}

impl Ui {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active: None,
            chrome_height: 96.0,
            sidebar_width: 0.0,
            overlay: false,
            dock: None,
            dock_url: None,
            dock_bounds: None,
            dock_hidden: false,
            dock_kept: Vec::new(),
            closed: Vec::new(),
            fullscreen: false,
            player: None,
            bottom_inset: 0.0,
            dock_mobile: false,
        }
    }

    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_mut(&mut self, id: &str) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active.as_deref().and_then(|id| self.tab(id))
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        let id = self.active.clone()?;
        self.tab_mut(&id)
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.active.as_deref() == Some(id)
    }
}

pub struct AppState {
    pub dir: PathBuf,
    pub config: Mutex<Config>,
    pub ui: Mutex<Ui>,
    pub history: Mutex<Connection>,
}
