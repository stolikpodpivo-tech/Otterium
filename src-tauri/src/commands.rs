use crate::model::{Config, HistoryEntry, SettingsUpdate};
use crate::state::AppState;
use tauri::{AppHandle, Emitter, Manager};

#[tauri::command]
pub fn get_config(app: AppHandle) -> Result<Config, String> {
    let state = app.state::<AppState>();
    let cfg = state
        .config
        .lock()
        .map_err(|_| "Ошибка конфигурации".to_string())?;
    Ok(cfg.clone())
}

#[tauri::command]
pub fn update_settings(app: AppHandle, update: SettingsUpdate) -> Result<Config, String> {
    let state = app.state::<AppState>();
    let cfg = {
        let mut cfg = state
            .config
            .lock()
            .map_err(|_| "Ошибка конфигурации".to_string())?;
        if let Some(provider) = update.search_provider {
            cfg.search_provider = provider;
        }
        if let Some(url) = update.custom_search_url {
            cfg.custom_search_url = url;
        }
        if let Some(restore) = update.restore_session {
            cfg.restore_session = restore;
        }
        if let Some(offer) = update.offer_passwords {
            cfg.offer_passwords = offer;
        }
        if let Some(v) = update.download_route {
            cfg.download_route = v;
        }
        if let Some(v) = update.download_dir {
            cfg.download_dir = v;
        }
        if let Some(v) = update.download_popup {
            cfg.download_popup = v;
        }
        cfg.sanitize();
        cfg.save(&state.dir)?;
        cfg.clone()
    };
    let _ = app.emit_to("main", "config-changed", cfg.clone());
    Ok(cfg)
}

#[tauri::command]
pub fn history_list(
    app: AppHandle,
    query: Option<String>,
    limit: Option<u32>,
) -> Vec<HistoryEntry> {
    let state = app.state::<AppState>();
    crate::history::list(&state.history, query, limit)
}

#[tauri::command]
pub fn history_clear(app: AppHandle) {
    let state = app.state::<AppState>();
    crate::history::clear(&state.history);
}

#[tauri::command]
pub fn history_delete(app: AppHandle, id: i64) {
    let state = app.state::<AppState>();
    crate::history::delete(&state.history, id);
}
