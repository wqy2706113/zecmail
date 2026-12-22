//! Startup check for the WebView2 runtime, with a diagnosis that tells
//! "runtime not installed" apart from "installed but could not be used".
//!
//! `WebView2Loader.dll` itself is a load-time import of the exe (the
//! windows-gnu build cannot link Microsoft's static loader, which is an
//! MSVC library). If it is missing, Windows refuses to start the process
//! with its own "WebView2Loader.dll was not found" dialog before any of
//! this code runs, so that case never reaches here. What does reach here is
//! the runtime query failing; 0x80070002 (file not found) from it means
//! no runtime was found where the loader looked.

/// What the startup check found.
pub enum Check {
    Ok(String),
    /// The query failed and the EdgeUpdate registry has no runtime either.
    NotInstalled(String),
    /// The query failed although the registry lists a runtime version.
    InstalledButFailed {
        version: String,
        error: String,
    },
}

pub fn check() -> Check {
    match tauri::webview_version() {
        Ok(v) => Check::Ok(v),
        Err(e) => {
            let error = e.to_string();
            match registry_version() {
                Some(version) => Check::InstalledButFailed { version, error },
                None => Check::NotInstalled(error),
            }
        }
    }
}

pub const NOT_INSTALLED: &str = "Zecmail Masquerade needs the Microsoft Edge WebView2 Runtime, \
which is not installed on this PC.\n\n\
Install the \"Evergreen Standalone Installer\" (x64) from\n\
https://developer.microsoft.com/microsoft-edge/webview2/\n\
then start the wallet again.";

pub fn installed_but_failed(version: &str, error: &str, log: &str) -> String {
    format!(
        "The Microsoft Edge WebView2 Runtime {version} is installed, but Zecmail Masquerade \
could not use it:\n\n{error}\n\n\
Make sure WebView2Loader.dll from the same zip is next to zecnero-wallet-gui.exe \
(extract the whole zip, do not run the exe from inside it), then try again. \
Details are in {log}"
    )
}

/// Everything that helps explain a failure, for the log. No secrets here.
pub fn diagnostics() -> String {
    let mut out = Vec::new();
    out.push(format!(
        "loader: {}",
        loader_path().unwrap_or_else(|| "not loaded".into())
    ));
    out.push(format!(
        "registry runtime: {}",
        registry_version().unwrap_or_else(|| "none".into())
    ));
    for var in [
        "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER",
        "WEBVIEW2_RELEASE_CHANNEL_PREFERENCE",
    ] {
        if let Some(v) = std::env::var_os(var) {
            out.push(format!("{var}={}", v.to_string_lossy()));
        }
    }
    out.join("; ")
}

/// The runtime's client GUID in the EdgeUpdate registry (Evergreen runtime).
#[cfg(windows)]
const CLIENT: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Microsoft's documented detection: `pv` under the client key, per-machine
/// (32-bit view on 64-bit Windows, then native) or per-user. Missing, empty
/// or "0.0.0.0" means not installed.
#[cfg(windows)]
pub fn registry_version() -> Option<String> {
    type Hkey = isize;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001u32 as i32 as isize;
    const HKEY_LOCAL_MACHINE: Hkey = 0x8000_0002u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: Hkey,
            sub_key: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut core::ffi::c_void,
            len: *mut u32,
        ) -> i32;
    }
    let places = [
        (
            HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\WOW6432Node\{CLIENT}"),
        ),
        (HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\{CLIENT}")),
        (HKEY_CURRENT_USER, format!(r"Software\{CLIENT}")),
    ];
    for (root, key) in places {
        let mut buf = [0u16; 128];
        let mut len = (buf.len() * 2) as u32;
        let (k, v) = (wide(&key), wide("pv"));
        // SAFETY: NUL-terminated key and value names; `len` is the buffer size in bytes.
        let rc = unsafe {
            RegGetValueW(
                root,
                k.as_ptr(),
                v.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len,
            )
        };
        if rc == 0 {
            let n = (len as usize / 2).min(buf.len());
            let s = String::from_utf16_lossy(&buf[..n])
                .trim_end_matches('\0')
                .trim()
                .to_string();
            if !s.is_empty() && s != "0.0.0.0" {
                return Some(s);
            }
        }
    }
    None
}

#[cfg(not(windows))]
pub fn registry_version() -> Option<String> {
    None
}

/// Full path of the WebView2Loader.dll this process loaded.
#[cfg(windows)]
fn loader_path() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
        fn GetModuleFileNameW(module: isize, buf: *mut u16, size: u32) -> u32;
    }
    let name = wide("WebView2Loader.dll");
    // SAFETY: NUL-terminated name; the buffer length is passed in u16 units.
    unsafe {
        let h = GetModuleHandleW(name.as_ptr());
        if h == 0 {
            return None;
        }
        let mut buf = [0u16; 1024];
        let n = GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) as usize;
        (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
    }
}

#[cfg(not(windows))]
fn loader_path() -> Option<String> {
    None
}
