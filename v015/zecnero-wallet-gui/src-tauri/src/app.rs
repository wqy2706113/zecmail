//! The app itself, shared by the desktop binary (`main.rs`) and the Android
//! and iOS library (`lib.rs`).

use tauri::Manager;

use crate::{commands, crashlog};

/// Builds and runs the app: the desktop binary's `main` and the mobile entry
/// point (`lib.rs`) both call it.
pub fn run() -> tauri::Result<()> {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(commands::android_documents::init());
    let builder = builder
        .setup(|app| {
            // The `dirs` crate, which zecnero-wallet uses for the wallet file, the logs and
            // parameter files, finds no data folder on Android (no HOME there). Point it at
            // the app's private storage before anything asks for it.
            #[cfg(target_os = "android")]
            {
                std::env::set_var("XDG_DATA_HOME", app.path().app_data_dir()?);
                std::env::set_var("XDG_CACHE_HOME", app.path().app_cache_dir()?);
            }
            #[cfg(mobile)]
            crashlog::info(&format!(
                "start v{} ({} {})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            ));
            // ZECNERO_GUI_CONFIG_DIR is for testing a packaged build without
            // touching the user's settings (pair it with WEBVIEW2_USER_DATA_FOLDER).
            let dir = match std::env::var_os("ZECNERO_GUI_CONFIG_DIR") {
                Some(d) => {
                    crashlog::info("settings folder overridden by ZECNERO_GUI_CONFIG_DIR");
                    std::path::PathBuf::from(d)
                }
                None => app.path().app_config_dir()?,
            };
            std::fs::create_dir_all(&dir)?;

            let wallet_dir =
                std::env::var_os("ZECNERO_GUI_WALLET_DIR")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| dir.join("wallets"));

            std::fs::create_dir_all(wallet_dir)?;

            app.manage(commands::App::new(dir));
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) && window.label() == "main" {
                if let Some(app) = window.try_state::<commands::AppState>() {
                    #[cfg(desktop)]
                    commands::mining::shutdown(&app);
                    app.stop_ipfs();
                    app.full_node.shutdown();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_state,
            commands::mining::mining,
            commands::community::community,
            commands::community::zmail::z_mail_proof,
            commands::mail_blocklist,
            commands::mail_block,
            commands::mail_unblock,
            commands::mail_hpke_status,
            commands::mail_hpke_mainnet,
            commands::mail_hpke_unlock,
            commands::mail_hpke_lock,
            commands::vault::wallet_capabilities,
            commands::vault::wallet_backup,
            commands::vault::migration_backup,
            commands::vault::migration_restore,
            commands::vault::migration_history,
            commands::vault::wallet_secret,
            commands::vault::restore_backup,
            commands::vault::restore_watch,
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
            commands::node_retry,
            commands::wallet_overview,
            commands::wallet_history,
            commands::mail_inbox_probe,
            commands::mail_network_status,
            commands::mail_fee_probe,
            commands::mail_send_preview,
            commands::mail_send_confirm,
            commands::mail_outbox_list,
            commands::mail_send_cancel,
            commands::mail_identity_get,
            commands::mail_identity_create,
            commands::mail_contacts_get,
            commands::mail_contact_import,
            commands::mail_contact_inspect,
            commands::mail_identity_qr,
            commands::mail_identity_export,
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
            commands::receive_unified_address,
            commands::receive_new_unified_address,
            commands::shield_preview,
            commands::move_to_orchard_preview,
        ]);
    #[cfg(target_os = "macos")]
    {
        // Cmd+Q can bypass the normal close-window path.
        let app = builder.build(tauri::generate_context!())?;
        app.run(|handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = handle.try_state::<commands::AppState>() {
                    commands::mining::shutdown(&state);
                }
            }
        });
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    builder.run(tauri::generate_context!())
}
