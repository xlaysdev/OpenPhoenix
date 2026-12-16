#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod secrets;
mod state;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let path = app.path().app_config_dir()?.join("settings.json");
            app.manage(state::AppState::new(path));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::save_settings,
            commands::connect_bot,
            commands::resume_bot,
            commands::disconnect_bot,
            commands::reconnect_gateway,
            commands::gateway_status,
            commands::guilds,
            commands::channels,
            commands::messages,
            commands::members,
            commands::roles,
            commands::user_profile,
            commands::pick_images,
            commands::discard_images,
            commands::send_message,
            commands::oauth_login,
            commands::oauth_cancel,
            commands::oauth_logout,
            commands::oauth_account,
            commands::open_external,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start OpenPhoenix");
}
