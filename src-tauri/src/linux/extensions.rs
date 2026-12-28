//! Linux: WebKitGTK has no Chrome extensions, so these commands only say so.

use tauri::AppHandle;

const NO: &str = "Расширения Chrome пока работают только в Otterium для Windows";

#[tauri::command(async)]
pub fn ext_list(_app: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    Ok(Vec::new())
}

#[tauri::command(async)]
pub fn ext_install(_app: AppHandle, _input: String) -> Result<String, String> {
    Err(NO.into())
}

#[tauri::command(async)]
pub fn ext_remove(_app: AppHandle, _id: String, _name: String) -> Result<(), String> {
    Err(NO.into())
}

#[tauri::command(async)]
pub fn ext_enable(_app: AppHandle, _id: String, _on: bool) -> Result<(), String> {
    Err(NO.into())
}
