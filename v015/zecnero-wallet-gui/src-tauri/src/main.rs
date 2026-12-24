// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod commands;
mod crashlog;
mod onboarding;
#[cfg(windows)]
mod private_storage;
mod qr;
mod settings;
mod fullnode;
mod status;
#[cfg(windows)]
mod webview2;
mod worker;

fn main() {
    #[cfg(windows)]
    if let Err(e) = private_storage::preflight() {
        crashlog::message_box("Zecmail Masquerade", &format!("Cannot verify private storage.\n\n{e}"));
        std::process::exit(1);
    }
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
    #[cfg(windows)]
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
            crashlog::message_box("Zecmail Masquerade", webview2::NOT_INSTALLED);
            std::process::exit(1);
        }
        webview2::Check::InstalledButFailed { version, error } => {
            crashlog::error(&format!(
                "WebView2 runtime query failed ({error}) although the registry lists {version}; {}",
                webview2::diagnostics()
            ));
            crashlog::message_box(
                "Zecmail Masquerade",
                &webview2::installed_but_failed(&version, &error, &log),
            );
            std::process::exit(1);
        }
    }

    if let Err(e) = app::run() {
        crashlog::error(&format!("startup failed: {e}"));
        crashlog::message_box(
            "Zecmail Masquerade",
            &format!("Zecmail Masquerade could not start:\n\n{e}\n\nDetails are in {log}"),
        );
        std::process::exit(1);
    }
}
