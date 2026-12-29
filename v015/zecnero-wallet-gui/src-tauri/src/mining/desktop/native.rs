//! macOS session state. Only the most recent reason and second are saved.
use super::super::{engine::Snapshot, package, LastStop};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Supervisor {
    pub(super) active: bool,
    pub(super) exiting: bool,
    file: Option<PathBuf>,
    previous: Option<LastStop>,
}

pub(super) fn stop_reason(
    exiting: bool,
    unlocked: bool,
    same_wallet: bool,
) -> Option<&'static str> {
    if exiting {
        Some("app_exit")
    } else if !unlocked {
        Some("wallet_locked")
    } else if !same_wallet {
        Some("wallet_changed")
    } else {
        None
    }
}

impl Supervisor {
    pub(super) fn load(&mut self, base: &Path) {
        if self.file.is_some() {
            return;
        }
        let path = base.join("mining-last-stop.json");
        self.previous = fs::symlink_metadata(&path)
            .ok()
            .filter(|m| m.is_file() && m.len() <= 256)
            .and_then(|_| fs::read(&path).ok())
            .and_then(|b| serde_json::from_slice::<LastStop>(&b).ok())
            .filter(|s| {
                (1..=253402300799).contains(&s.at)
                    && matches!(
                        s.reason.as_str(),
                        "manual"
                            | "wallet_locked"
                            | "wallet_changed"
                            | "network_changed"
                            | "app_exit"
                            | "engine_exit"
                            | "telemetry_lost"
                            | "unexpected_algorithm"
                            | "interrupted"
                            | "launch_failed"
                    )
            });
        self.file = Some(path);
    }
    pub(super) fn record(&mut self, stop: LastStop) {
        // Diagnostics are best effort. A read-only or full disk must never prevent a stop.
        self.previous = Some(stop);
        let Some(path) = &self.file else { return };
        let Ok(bytes) = serde_json::to_vec(&self.previous) else {
            return;
        };
        let temp = path.with_file_name(format!(".mining-stop-{}.tmp", super::nonce()));
        if package::write_new(&temp, &bytes, false).is_ok() && fs::rename(&temp, path).is_err() {
            let _ = fs::remove_file(&temp);
        }
    }
    pub(super) fn finish(&mut self, cause: Option<LastStop>, fallback: &'static str) {
        if std::mem::take(&mut self.active) {
            self.record(cause.unwrap_or_else(|| LastStop::new(fallback)));
        }
    }
    pub(super) fn observe(&mut self, mut data: Snapshot) -> Snapshot {
        if !data.running {
            self.finish(data.last_stop.take(), "interrupted");
        }
        data.last_stop = self.previous.clone();
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_native_session_needs_no_webview_ticks() {
        let mut s = Supervisor {
            active: true,
            ..Default::default()
        };
        for uptime_secs in [0, 131, 141, 600, 86400] {
            let data = Snapshot {
                running: true,
                uptime_secs,
                ..Default::default()
            };
            assert!(s.observe(data).running);
            assert!(s.active && stop_reason(false, true, true).is_none());
        }
        assert_eq!(stop_reason(true, true, true), Some("app_exit"));
        assert_eq!(stop_reason(false, false, true), Some("wallet_locked"));
        assert_eq!(stop_reason(false, true, false), Some("wallet_changed"));
    }
    #[test]
    fn first_stop_wins_and_only_reason_and_time_survive_reopen() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(super::super::nonce());
        package::private_dir(&base).unwrap();
        let path = base.join("mining-last-stop.json");
        let mut s = Supervisor::default();
        s.load(&base);
        assert!(s.previous.is_none());
        for reason in [
            "manual",
            "wallet_locked",
            "network_changed",
            "wallet_changed",
            "app_exit",
            "launch_failed",
        ] {
            s.active = true;
            s.finish(None, reason);
            s.finish(None, "app_exit");
            let mut other = Supervisor::default();
            other.load(&base);
            assert_eq!(other.previous.unwrap().reason, reason);
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
            let obj: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(obj.as_object().unwrap().len(), 2);
            assert!(obj["at"].as_u64().unwrap() > 0);
        }
        s.active = true;
        s.observe(Snapshot {
            last_stop: Some(LastStop::new("engine_exit")),
            ..Default::default()
        });
        s.finish(None, "manual");
        assert_eq!(s.previous.unwrap().reason, "engine_exit");
        fs::write(&path, br#"{"reason":"unexpected text","at":200}"#).unwrap();
        let mut s = Supervisor::default();
        s.load(&base);
        assert!(s.previous.is_none());
        fs::remove_file(path).unwrap();
        fs::remove_dir(base).unwrap();
    }
}
