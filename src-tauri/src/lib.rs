// The desktop browser (multi-webview tabs, WebView2 tuning) is desktop-only.
// Android/iOS use the small mobile UI in `src/mobile` instead.
#[cfg(desktop)]
mod browser;
#[cfg(desktop)]
mod commands;
#[cfg(desktop)]
mod default_browser;
#[cfg(desktop)]
mod history;
#[cfg(desktop)]
mod model;
#[cfg(desktop)]
mod hotkeys;
#[cfg(desktop)]
mod tray;
#[cfg(desktop)]
mod vpn;
#[cfg(desktop)]
mod extensions;
#[cfg(desktop)]
mod passwords;
#[cfg(desktop)]
mod state;
#[cfg(desktop)]
mod updater;
#[cfg(desktop)]
mod suggest;
#[cfg(desktop)]
mod cleanup;
#[cfg(desktop)]
mod mini;
#[cfg(desktop)]
mod ext_popup;
#[cfg(desktop)]
mod ctx_menu;
#[cfg(desktop)]
mod downloads;
#[cfg(desktop)]
mod page_menu;

#[cfg(desktop)]
use model::Config;
#[cfg(desktop)]
use state::{AppState, Ui};
#[cfg(desktop)]
use std::sync::Mutex;
#[cfg(desktop)]
use tauri::Manager;

#[cfg(mobile)]
#[tauri::mobile_entry_point]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Otterium");
}

#[cfg(desktop)]
pub fn run() {
    // Otterium VPN must be up before the first page view exists.
    vpn::prepare();
    default_browser::set_launch_urls(default_browser::urls_from_args(std::env::args()));
    tauri::Builder::default()
        // A second launch (a link clicked in another app) hands its links to
        // the running browser instead of starting another copy.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(window) = app.get_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
            let urls = default_browser::urls_from_args(argv);
            if urls.is_empty() {
                return;
            }
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                for url in urls {
                    if let Err(e) = browser::open_tab(&app, Some(url), false) {
                        eprintln!("could not open link: {e}");
                    }
                }
            });
        }))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;

            let config = Config::load(&dir);
            let history = history::open(&dir)
                .map_err(|e| std::io::Error::other(format!("history init failed: {e}")))?;

            app.manage(AppState {
                dir,
                config: Mutex::new(config),
                ui: Mutex::new(Ui::new()),
                history: Mutex::new(history),
            });
            #[cfg(desktop)]
            hotkeys::init(app.handle());
            #[cfg(desktop)]
            if let Err(e) = tray::init(app.handle()) {
                eprintln!("tray icon failed: {e}");
            }
            browser::start_housekeeping(app.handle().clone());
            #[cfg(desktop)]
            downloads::init(app.handle());
            default_browser::register_in_background();

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. } => {
                    let minimized = window.is_minimized().unwrap_or(false);
                    browser::window_minimized_changed(window.app_handle(), minimized);
                    if !minimized {
                        browser::resize_content(window.app_handle());
                    }
                }
                tauri::WindowEvent::CloseRequested { .. } => {
                    browser::persist_session(window.app_handle());
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            browser::init,
            browser::new_tab,
            browser::select_tab,
            browser::close_tab,
            browser::navigate,
            browser::go_back,
            browser::go_forward,
            browser::reload,
            browser::stop_loading,
            browser::go_home,
            browser::reopen_tab,
            browser::set_chrome_height,
            browser::set_sidebar_width,
            browser::set_overlay,
            browser::set_content_visible,
            browser::set_dock_visible,
            browser::show_menu,
            browser::hide_menu,
            browser::set_menu_size,
            browser::menu_action,
            browser::open_dock,
            browser::close_dock,
            browser::resize_dock,
            browser::reload_dock,
            browser::open_dock_in_tab,
            browser::toggle_tab_mute,
            browser::open_external,
            browser::print_page,
            browser::find_in_page,
            browser::eval_js,
            commands::get_config,
            commands::update_settings,
            browser::clear_browsing_data,
            commands::history_list,
            commands::history_clear,
            commands::history_delete,
            passwords::password_offer_answer,
            passwords::passwords_list,
            passwords::password_reveal,
            passwords::password_delete,
            passwords::password_add,
            passwords::passwords_clear,
            passwords::passwords_import_csv,
            hotkeys::hotkeys_list,
            hotkeys::hotkeys_set,
            hotkeys::hotkeys_record,
            hotkeys::hotkeys_teach_discord,
            tray::tray_update,
            vpn::vpn_state,
            vpn::vpn_add,
            vpn::vpn_refresh,
            vpn::vpn_remove,
            vpn::vpn_select,
            vpn::vpn_set_direct_ru,
            vpn::vpn_connect,
            vpn::vpn_ping,
            vpn::vpn_best,
            vpn::vpn_seed,
            vpn::vpn_countries,
            suggest::search_suggest,
            browser::set_ui_zoom,
            browser::set_media_volume,
            browser::get_media_volume,
            browser::media_action,
            browser::park_dock_player,
            browser::close_player,
            browser::player_info,
            browser::set_bottom_inset,
            browser::set_dock_mobile,
            browser::set_page_zoom,
            browser::closed_tabs,
            browser::reopen_closed,
            browser::duplicate_tab,
            browser::close_tabs,
            browser::pin_tab,
            browser::move_tab,
            browser::reload_tab,
            browser::new_tab_after,
            mini::mini_open,
            mini::mini_close,
            mini::mini_source,
            ext_popup::ext_popup_open,
            ext_popup::ext_popup_close,
            ctx_menu::show_ctx,
            ctx_menu::ctx_payload,
            ctx_menu::set_ctx_size,
            ctx_menu::hide_ctx,
            ctx_menu::ctx_choose,
            ctx_menu::ctx_highlight,
            ctx_menu::update_ctx,
            ctx_menu::ctx_act,
            ctx_menu::clipboard_text,
            ctx_menu::qr_svg,
            downloads::downloads_list,
            downloads::download_action,
            downloads::downloads_default_dir,
            downloads::pick_download_dir,
            vpn::traffic_rules,
            vpn::traffic_rules_set,
            page_menu::page_menu_pick,
            browser::reader_mode,
            browser::open_next,
            extensions::ext_list,
            extensions::ext_install,
            extensions::ext_remove,
            extensions::ext_enable,
            vpn::vpn_install_core,
            default_browser::default_browser_status,
            default_browser::make_default_browser,
            updater::check_update,
            updater::install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Otterium");
}
