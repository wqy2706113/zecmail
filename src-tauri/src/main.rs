// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod onboarding;
mod qr;
mod settings;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            app.manage(commands::App::new(dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_state,
            commands::unlock,
            commands::lock_wallet,
            commands::onboard_new,
            commands::onboard_reveal,
            commands::onboard_challenge,
            commands::onboard_verify,
            commands::onboard_discard,
            commands::restore_wallet,
            commands::restore_check_birthday,
            commands::settings_get,
            commands::settings_set,
            commands::node_test,
            commands::wallet_overview,
            commands::wallet_history,
            commands::receive_address,
            commands::receive_new_address,
            commands::send_preview,
            commands::send_cancel,
            commands::send_confirm,
            commands::import_key,
            commands::import_sweep_preview,
            commands::import_shield_preview,
            commands::scan_progress,
            commands::receive_new_shielded_address,
            commands::wallet_rescan,
            commands::receive_shielded_address,
            commands::shield_preview,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the wallet");
}
