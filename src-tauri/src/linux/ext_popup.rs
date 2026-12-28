//! Linux: no extensions, so no extension popups.

use tauri::AppHandle;

#[tauri::command(async)]
pub fn ext_popup_open(_app: AppHandle, _id: String, _page: String, _right: f64, _top: f64) -> Result<(), String> {
    Err("Расширения Chrome пока работают только в Otterium для Windows".into())
}

#[tauri::command(async)]
pub fn ext_popup_close(_app: AppHandle) {}
