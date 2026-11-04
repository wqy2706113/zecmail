// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod crashlog;
mod onboarding;
mod qr;
mod settings;
mod status;
mod webview2;
mod worker;

use tauri::Manager;

fn main() {
    crashlog::init();
    crashlog::info(&format!(
        "start v{} ({} {})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));

    // Without the runtime Tauri cannot create the window and used to exit
    // without a word. Say what is wrong instead, and only claim the runtime
    // is missing when the registry agrees.
    let log = crashlog::log_dir()
        .map(|d| d.join("gui.log").display().to_string())
        .unwrap_or_else(|| "the wallet's logs folder".into());
    match webview2::check() {
        webview2::Check::Ok(v) => crashlog::info(&format!(
            "WebView2 runtime {v}; {}",
            webview2::diagnostics()
        )),
        webview2::Check::NotInstalled(e) => {
            crashlog::error(&format!(
                "WebView2 runtime query failed ({e}) and the registry lists no runtime; {}",
                webview2::diagnostics()
            ));
            crashlog::message_box("Zecnero Wallet", webview2::NOT_INSTALLED);
            std::process::exit(1);
        }
        webview2::Check::InstalledButFailed { version, error } => {
            crashlog::error(&format!(
                "WebView2 runtime query failed ({error}) although the registry lists {version}; {}",
                webview2::diagnostics()
            ));
            crashlog::message_box(
                "Zecnero Wallet",
                &webview2::installed_but_failed(&version, &error, &log),
            );
            std::process::exit(1);
        }
    }

    if let Err(e) = run() {
        crashlog::error(&format!("startup failed: {e}"));
        crashlog::message_box(
            "Zecnero Wallet",
            &format!("Zecnero Wallet could not start:\n\n{e}\n\nDetails are in {log}"),
        );
        std::process::exit(1);
    }
}

fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .setup(|app| {
            // ZECNERO_GUI_CONFIG_DIR is for testing a packaged build without
            // touching the user's settings (pair it with WEBVIEW2_USER_DATA_FOLDER).
            let dir = match std::env::var_os("ZECNERO_GUI_CONFIG_DIR") {
                Some(d) => {
                    crashlog::info("settings folder overridden by ZECNERO_GUI_CONFIG_DIR");
                    std::path::PathBuf::from(d)
                }
                None => app.path().app_config_dir()?,
            };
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
            commands::receive_unified_address,
            commands::receive_new_unified_address,
            commands::shield_preview,
            commands::move_to_orchard_preview,
        ])
        .run(tauri::generate_context!())
}
