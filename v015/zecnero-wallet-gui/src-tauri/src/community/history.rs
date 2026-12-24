//! Read public blocks while the community vault is unlocked. This worker has
//! no publication path and never syncs a relay. Only the native session owns
//! progress, so closing a WebView or navigating to mail cannot interrupt it.
use super::{chain, lock, App, AppState, Network, Reset, Vault};
use serde_json::{json, Value};
use std::{
    sync::{atomic::Ordering, Arc, Weak},
    thread,
    time::Duration,
};

#[derive(Default)]
pub(super) struct Progress {
    generation: Option<u128>,
    worker: Weak<()>,
    received: Option<u64>,
    error: Option<String>,
    retrying: bool,
}

impl Progress {
    fn owns(&self, generation: u128) -> bool {
        self.generation == Some(generation) && self.worker.strong_count() > 0
    }
    // A foreground refresh joins the current reader instead of starting
    // another scan. No result yet must not be reported as a successful sync.
    pub(super) fn take(&mut self, generation: u128) -> Option<Value> {
        if self.generation != Some(generation) {
            return None;
        }
        let active = self.owns(generation);
        let count = self.received.take();
        let error = self.error.clone();
        let retrying = self.retrying;
        if !active {
            *self = Self::default();
            if count.is_none() {
                return None;
            }
        }
        Some(json!({"sent":0,"received":count.unwrap_or(0),
            "scanning":active, "unchanged":count.is_none(), "retrying":retrying,
            "errors":error.into_iter().collect::<Vec<_>>()}))
    }
}

fn needed(index: &chain::Index) -> bool {
    index.enabled
        && !index.limited()
        && (index.height() == 0 || index.remaining() > 0 || index.height() < index.tip)
}

fn eligible(v: &Vault) -> bool {
    v.network == "mainnet" && needed(&v.chain)
}

// A badge poll can wake the single reader even after backfill has ended.
// Use the wallet's cached tip as a hint only. A new block still has to pass
// the same independent community block and chain checks.
fn should_wake(v: &Vault, observed: u32) -> bool {
    eligible(v)
        || (v.network == "mainnet"
            && v.chain.enabled
            && !v.chain.limited()
            && observed > v.chain.height())
}

pub(super) fn start(app: &AppState) {
    launch(app, |app, g, c| chain::scan(app, Network::Mainnet, g, c))
}

fn launch(
    app: &AppState,
    read: impl Fn(&App, u128, chain::Cursor) -> Result<Value, String> + Send + 'static,
) {
    let observed = {
        let view = lock(&app.view);
        if view.network == Some(Network::Mainnet) && view.node.available() {
            view.node.tip.unwrap_or(0)
        } else {
            0
        }
    };
    let (generation, token) = {
        let vault = lock(&app.social.vault);
        let Some(v) = vault.as_ref().filter(|v| should_wake(v, observed)) else {
            return;
        };
        let mut p = lock(&app.social.history);
        if p.owns(v.generation) {
            return;
        }
        let token = Arc::new(());
        *p = Progress {
            generation: Some(v.generation),
            worker: Arc::downgrade(&token),
            ..Default::default()
        };
        (v.generation, token)
    };
    let weak = Arc::downgrade(app);
    // A failed spawn drops the token. Foreground sync remains available.
    let _ = thread::Builder::new()
        .name("community-history".into())
        .spawn(move || {
            let _token = token;
            let mut delay = Duration::ZERO;
            let mut wait = 2;
            loop {
                thread::sleep(delay);
                let Some(app) = weak.upgrade() else { break };
                let state = super::super::status(&app);
                if !state.unlocked || state.needs_backup || state.network != Network::Mainnet {
                    break;
                }
                let session = &app.social;
                let (cursor, previous) = {
                    let vault = lock(&session.vault);
                    let Some(v) = vault
                        .as_ref()
                        .filter(|v| v.generation == generation && should_wake(v, observed))
                    else {
                        break;
                    };
                    if !lock(&session.history).owns(generation) {
                        break;
                    }
                    if session.syncing.swap(true, Ordering::AcqRel) {
                        delay = Duration::from_millis(250);
                        continue;
                    }
                    (v.chain.cursor.clone(), (v.chain.first(), v.chain.height()))
                };
                let _reset = Reset(&session.syncing);
                let result = read(&app, generation, cursor);
                let vault = lock(&session.vault);
                let Some(v) = vault.as_ref().filter(|v| v.generation == generation) else {
                    break;
                };
                let mut p = lock(&session.history);
                if !p.owns(generation) {
                    break;
                }
                match result {
                    Ok(report) => {
                        if let Some(seconds) = report["retry_after"].as_u64() {
                            p.retrying = true;
                            p.error = None;
                            delay = Duration::from_secs(seconds);
                            wait = seconds * 2;
                            continue;
                        }
                        p.retrying = false;
                        let received = report["received"].as_u64().unwrap_or(0);
                        p.received = Some(p.received.unwrap_or(0).saturating_add(received));
                        p.error = None;
                        wait = 2;
                        if !eligible(v) {
                            break;
                        }
                        delay = if previous == (v.chain.first(), v.chain.height()) {
                            Duration::from_secs(10)
                        } else {
                            Duration::from_millis(90)
                        };
                    }
                    Err(e) => {
                        p.retrying = false;
                        p.error = Some(e);
                        delay = Duration::from_secs(wait);
                        wait = (wait * 2).min(60);
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::super::{tests::Scratch, PrivateScope, Request};
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn later_wallet_tip_wakes_an_idle_reader() {
        let temp = Scratch::new();
        let mut v = Vault::open(
            &temp.0.join("test.vault"),
            "mainnet",
            "test-only history password",
        )
        .unwrap();
        v.chain.cursor = serde_json::from_value(json!({"first":1,"before":"",
            "last":41,"hash":"","floor":1,"blocks":[]}))
        .unwrap();
        v.chain.tip = 41;
        assert!(!should_wake(&v, 41));
        assert!(should_wake(&v, 42));
        v.chain.enabled = false;
        assert!(!should_wake(&v, 42));
    }

    #[test]
    fn status_does_not_mark_an_unfinished_read_as_success() {
        let token = Arc::new(());
        let mut p = Progress {
            generation: Some(3),
            worker: Arc::downgrade(&token),
            ..Default::default()
        };
        assert!(p.take(4).is_none());
        assert_eq!(p.take(3).unwrap()["unchanged"], true);
        p.received = Some(1);
        p.retrying = true;
        let pending = p.take(3).unwrap();
        assert_eq!(pending["received"], 1);
        assert_eq!(pending["retrying"], true);
        for _ in 0..4 {
            let poll = p.take(3).unwrap();
            assert_eq!(poll["unchanged"], true);
            assert_eq!(poll["retrying"], true);
            assert_eq!(poll["errors"], json!([]));
        }
        p.retrying = false;
        p.error = Some("offline".into());
        assert_eq!(p.take(3).unwrap()["errors"], json!(["offline"]));
        p.error = None;
        p.received = Some(2);
        drop(token);
        let result = p.take(3).unwrap();
        assert_eq!(result["received"], 2);
        assert_eq!(result["scanning"], false);
        assert!(p.take(3).is_none());
    }

    #[test]
    fn backfill_runs_without_webview_joins_and_stops_on_lock() {
        let temp = Scratch::new();
        let app = App::new(temp.0.clone());
        let mut v = Vault::open(
            &temp.0.join("test.vault"),
            "mainnet",
            "test-only history password",
        )
        .unwrap();
        v.chain.enabled = false;
        assert!(!eligible(&v));
        v.chain.enabled = true;
        let generation = v.generation;
        *lock(&app.social.vault) = Some(v);
        app.unlocked.store(true, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        let (go, pause) = mpsc::channel();
        launch(&app, move |app, g, _| {
            tx.send(g).unwrap();
            pause.recv_timeout(Duration::from_secs(5)).unwrap();
            // Simulate progress without a wallet or an external connection.
            if let Some(v) = lock(&app.social.vault).as_mut() {
                v.chain.cursor = serde_json::from_value(json!({"first":30, "before":"",
                    "last":41, "hash":"", "floor":1, "blocks":[]}))
                .unwrap();
            }
            Ok(json!({"received":1}))
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), generation);
        let (other, second) = mpsc::channel();
        launch(&app, move |_, _, _| {
            other.send(()).unwrap();
            Err("duplicate".into())
        });
        assert!(matches!(
            second.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        go.send(()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), generation);
        assert_eq!(
            lock(&app.social.history).take(generation).unwrap()["received"],
            1
        );
        app.social.clear();
        go.send(()).unwrap();
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        assert!(!app.social.syncing.load(Ordering::Acquire));
        assert!(lock(&app.social.history).take(generation).is_none());
    }

    #[test]
    fn desktop_bridge_disables_withdrawn_features_and_keeps_mail_and_pins() {
        let private = |scope| Request::PrivateLoad {
            reference: String::new(),
            approved: true,
            network: "mainnet".into(),
            scope,
            mainnet_ack: true,
            group_session: None,
        };
        assert!(super::super::retired(&private(PrivateScope::Group)));
        assert!(super::super::retired(&Request::CircleOpen {
            network: "mainnet".into(),
            approved: true
        }));
        assert!(!super::super::retired(&private(PrivateScope::Mail)));
        assert!(!super::super::retired(&Request::PinPayment {
            order: "test".into()
        }));
    }
}
