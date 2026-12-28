//! Linux: pages keep the engine's own context menu.

use tauri::AppHandle;

#[tauri::command]
pub fn page_menu_pick(_app: AppHandle, _req: u64, _command: i32) {}
