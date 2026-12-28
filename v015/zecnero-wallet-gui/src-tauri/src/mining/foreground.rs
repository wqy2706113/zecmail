//! A service may report visibility or revoke an existing session. It has no
//! operation that can create a session, start a miner or change a payout.
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

pub(crate) fn budgets(cores: usize) -> [usize; 3] {
    let n = cores.max(1);
    [1, n.min(2), n.min(4)]
}

#[derive(Default)]
struct Service {
    key: Option<u128>,
    visible: Option<Instant>,
    stopped: Option<&'static str>,
    started: Option<Instant>,
}
impl Service {
    fn reserve(&mut self, key: u128, now: Instant) -> bool {
        if self.key.is_some() {
            return false;
        }
        *self = Self {
            key: Some(key),
            started: Some(now),
            ..Self::default()
        };
        true
    }
    fn report(&mut self, key: u128, code: i32, now: Instant) -> bool {
        if self.key != Some(key) || self.stopped.is_some() {
            return false;
        }
        let overdue = self
            .visible
            .is_some_and(|t| now.duration_since(t) > Duration::from_secs(10))
            || (self.visible.is_none()
                && self
                    .started
                    .is_some_and(|t| now.duration_since(t) > Duration::from_secs(90)));
        if code == 0 && !overdue {
            self.visible = Some(now);
            return true;
        }
        self.stopped = Some(match code {
            1 => "stopped",
            2 => "hot",
            3 => "notifications",
            _ => "unavailable",
        });
        false
    }
    fn ready(&self, key: u128, now: Instant) -> Result<bool, &'static str> {
        if self.key != Some(key) {
            return Err("denied");
        }
        if let Some(err) = self.stopped {
            return Err(err);
        }
        if self
            .visible
            .is_some_and(|t| now.duration_since(t) > Duration::from_secs(10))
        {
            return Err("unavailable");
        }
        Ok(self.visible.is_some())
    }
    fn release(&mut self, key: u128) {
        if self.key == Some(key) {
            *self = Self::default()
        }
    }
}
static SERVICE: Mutex<Service> = Mutex::new(Service {
    key: None,
    visible: None,
    stopped: None,
    started: None,
});

pub(crate) struct Ticket(u128);
impl Ticket {
    pub fn new(key: u128) -> Result<Self, String> {
        if !SERVICE
            .lock()
            .map_err(|_| "unavailable")?
            .reserve(key, Instant::now())
        {
            return Err("running".into());
        }
        Ok(Self(key))
    }
    pub fn ready(&self) -> Result<bool, &'static str> {
        SERVICE
            .lock()
            .map_err(|_| "unavailable")?
            .ready(self.0, Instant::now())
    }
}
impl Drop for Ticket {
    fn drop(&mut self) {
        SERVICE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .release(self.0);
    }
}

// JNI primitives only. The Java notification never receives a key or wallet state.
#[no_mangle]
pub extern "system" fn Java_app_zecmail_masquerade_MiningLiveService_nativeSignal(
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
    high: i64,
    low: i64,
    code: i32,
) -> u8 {
    let key = (u128::from(high as u64) << 64) | u128::from(low as u64);
    SERVICE
        .lock()
        .is_ok_and(|mut s| s.report(key, code, Instant::now())) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budget_limited_on_big_and_small_phones() {
        for n in 0..128 {
            let [a, b, c] = budgets(n);
            assert!(a == 1 && a <= b && b <= 2 && b <= c && c <= 4 && c <= n.max(1));
        }
    }
    #[test]
    fn service_cannot_start_or_replace_a_session() {
        let mut s = Service::default();
        let t = Instant::now();
        assert!(!s.report(5, 0, t));
        assert!(s.reserve(5, t));
        assert!(!s.reserve(7, t));
        assert!(!s.report(6, 0, t));
        assert_eq!(s.ready(5, t), Ok(false));
        assert!(s.report(5, 0, t));
        s.release(6);
        assert_eq!(s.ready(5, t), Ok(true));
        s.release(5);
        assert!(!s.report(5, 0, t));
    }
    #[test]
    fn native_service_can_outlive_the_browser_without_a_js_heartbeat() {
        let mut s = Service::default();
        let t = Instant::now();
        assert!(s.reserve(1, t));
        for i in 0..3600 {
            let now = t + Duration::from_secs(i * 2);
            assert!(s.report(1, 0, now));
            assert_eq!(s.ready(1, now), Ok(true));
        }
    }
    #[test]
    fn stop_heat_or_lost_notification_cannot_resume() {
        let mut s = Service::default();
        let t = Instant::now();
        for (code, reason) in [
            (1, "stopped"),
            (2, "hot"),
            (3, "notifications"),
            (9, "unavailable"),
        ] {
            assert!(s.reserve(1, t));
            assert!(s.report(1, 0, t));
            assert!(!s.report(1, code, t));
            assert!(!s.report(1, 0, t));
            assert_eq!(s.ready(1, t), Err(reason));
            s.release(1);
        }
    }
    #[test]
    fn stale_or_missing_service_fails_closed() {
        let t = Instant::now();
        let mut s = Service::default();
        assert!(s.reserve(1, t));
        assert!(!s.report(1, 0, t + Duration::from_secs(91)));
        s.release(1);
        assert!(s.reserve(2, t));
        assert!(s.report(2, 0, t));
        assert_eq!(s.ready(2, t + Duration::from_secs(11)), Err("unavailable"));
        assert!(!s.report(2, 0, t + Duration::from_secs(11)));
    }
}
