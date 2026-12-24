//! The Android and iOS builds of the app, started by [`mobile_main`]. The
//! desktop binary builds the same modules itself (`main.rs`): tauri-build links
//! its Windows manifest into binaries only, and the unit tests need it to
//! start. So on desktop this library is empty.
// MinGW's linker warns about the empty export list of the empty desktop DLL.
#![cfg_attr(desktop, allow(linker_messages))]
#![cfg(mobile)]

mod app;
mod commands;
#[allow(dead_code)] // `message_box` is for the desktop binary
mod crashlog;
mod onboarding;
mod qr;
mod settings;
mod fullnode;
mod status;
mod worker;

/// Entry point of the Android and iOS apps. The WebView2 check in `main.rs` is
/// Windows only, so mobile starts the app directly. Nothing is logged before
/// `run`'s setup has given the log a folder.
#[tauri::mobile_entry_point]
pub fn mobile_main() {
    crashlog::init();
    if let Err(e) = app::run() {
        crashlog::error(&format!("startup failed: {e}"));
    }
}
