//! Startup and crash log.
//!
//! A release build has no console (`windows_subsystem = "windows"`), so a
//! panic or a startup error used to end the process without a trace. This
//! module installs a panic hook and gives `main` a place to record errors.
//!
//! Entries go to `<data dir>/app.zecmail.masquerade.desktop/logs/gui.log`
//! (`%APPDATA%\app.zecmail.masquerade.desktop\logs\gui.log` on Windows), one line each,
//! prefixed with a UTC timestamp. When the file passes `MAX_BYTES` it is
//! renamed to `gui.log.1` (replacing the older one), so at most two files
//! of about 1 MiB exist.
//!
//! Never pass secrets here: no seed words, passphrase, WIF, key, memo or
//! address book entry. Callers log fixed text, versions, paths of program
//! files and library error messages, which do not contain secrets. Panic
//! messages are cut to `MAX_MSG` characters.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "gui.log";
const MAX_BYTES: u64 = 1024 * 1024;
const MAX_MSG: usize = 2000;

static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();

/// `<data dir>/app.zecmail.masquerade.desktop/logs`, the same base the wallet file uses. A
/// test instance (ZECNERO_GUI_CONFIG_DIR set) logs into that folder instead.
pub fn log_dir() -> Option<PathBuf> {
    // Mock command tests can log before startup. Never use an installed profile.
    if cfg!(test) {
        return Some(std::env::temp_dir().join(format!("zecmail-test-logs-{}", std::process::id())));
    }
    DIR.get_or_init(|| match std::env::var_os("ZECNERO_GUI_CONFIG_DIR") {
        Some(d) => Some(PathBuf::from(d).join("logs")),
        None => dirs::data_dir().map(|d| d.join("app.zecmail.masquerade.desktop").join("logs")),
    })
    .clone()
}

/// Install the panic hook. Call first thing in `main`.
pub fn init() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown location".into());
        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        error(&clip(&format!(
            "panic in thread '{thread}' at {at}; payload omitted"
        )));
        if cfg!(debug_assertions) {
            prev(info);
        }
    }));
}

pub fn info(msg: &str) {
    write("INFO", msg);
}

pub fn error(msg: &str) {
    write("ERROR", msg);
}

fn write(level: &str, msg: &str) {
    let Some(dir) = log_dir() else { return };
    let _ = append(
        &dir,
        &format!("{} {level} {}\n", timestamp(now()), one_line(msg)),
    );
}

fn append(dir: &Path, line: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(FILE);
    if fs::metadata(&path)
        .map(|m| m.len() >= MAX_BYTES)
        .unwrap_or(false)
    {
        let _ = fs::rename(&path, dir.join(format!("{FILE}.1")));
    }
    let mut opts = OpenOptions::new();
    opts.create(true).append(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let mut file = opts.open(&path)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(
            fs::Permissions::from_mode(0o600)
        )?;
    }

    file.write_all(line.as_bytes())
}

fn clip(s: &str) -> String {
    if s.chars().count() <= MAX_MSG {
        s.to_string()
    } else {
        s.chars().take(MAX_MSG).collect::<String>() + "…"
    }
}

fn one_line(s: &str) -> String {
    s.replace(['\r', '\n'], " | ")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `YYYY-MM-DDTHH:MM:SSZ` from Unix seconds (civil-from-days, H. Hinnant).
fn timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// A native error box, for failures before or instead of the window.
#[cfg(windows)]
pub fn message_box(title: &str, text: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            hwnd: *mut core::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            kind: u32,
        ) -> i32;
    }
    const MB_OK_ICONERROR_SETFOREGROUND: u32 = 0x0000_0010 | 0x0001_0000;
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (t, c) = (w(text), w(title));
    // SAFETY: both buffers are NUL-terminated UTF-16 and outlive the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            t.as_ptr(),
            c.as_ptr(),
            MB_OK_ICONERROR_SETFOREGROUND,
        );
    }
}

#[cfg(not(windows))]
pub fn message_box(title: &str, text: &str) {
    eprintln!("{title}: {text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(timestamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(timestamp(1_790_000_000), "2026-09-21T14:13:20Z");
    }

    #[test]
    fn rotates_at_cap() {
        let dir = std::env::temp_dir().join(format!("zmr-crashlog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE), vec![b'x'; MAX_BYTES as usize]).unwrap();
        append(&dir, "new\n").unwrap();
        assert_eq!(fs::read(dir.join(FILE)).unwrap(), b"new\n");
        assert_eq!(
            fs::metadata(dir.join(format!("{FILE}.1"))).unwrap().len(),
            MAX_BYTES
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clips_and_flattens() {
        assert_eq!(one_line("a\r\nb"), "a |  | b");
        assert_eq!(clip(&"y".repeat(MAX_MSG + 5)).chars().count(), MAX_MSG + 1);
    }
}
