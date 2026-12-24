//! The sync worker: one background thread while a wallet is open.
//!
//! Each round takes the wallet lock only to copy what the round needs
//! (`begin_sync`) and to apply the results (`finish_sync`, which saves); the
//! network I/O in between runs without it. A round scans for at most a few
//! seconds, so the status and the saved file move on steadily during a long
//! scan, and every page reads the refreshed view without waiting. Caught up,
//! the worker waits 10 s (or until woken by a send, an import or a settings
//! change) before the next round.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use zecnero_wallet::WalletError;

use crate::commands::{fill_view, lock, lock_for, msg, App};
use crate::status::NodeState;

/// Longest a round scans before it applies what it has.
const ROUND_BUDGET: Duration = Duration::from_secs(3);
/// Pause between rounds once caught up, and after a failed round (the client
/// already backs off 1-8 s on a busy or unreachable public node).
const IDLE: Duration = Duration::from_secs(10);
/// A tip that rises this much between two rounds less than a minute apart
/// means the node is catching up.
const RACING_BLOCKS: u32 = 3;

type Signal = Arc<(Mutex<bool>, Condvar)>;

#[derive(Default)]
pub struct Worker {
    ctl: Mutex<Option<(Arc<AtomicBool>, Signal)>>,
    /// Rounds started and finished, for `fresh_round`.
    rounds: Arc<(Mutex<(u64, u64)>, Condvar)>,
}

enum Outcome {
    CaughtUp,
    More,
    Failed,
    /// The wallet was busy (signing) or closed.
    Skipped,
}

impl Worker {
    pub fn start(&self, app: Arc<App>) {
        let stop = Arc::new(AtomicBool::new(false));
        let wake: Signal = Arc::new((Mutex::new(false), Condvar::new()));
        *lock(&self.ctl) = Some((stop.clone(), wake.clone()));
        let rounds = self.rounds.clone();
        let _ = std::thread::Builder::new().name("wallet-sync".into()).spawn(move || run(app, stop, wake, rounds));
    }

    /// Stops the worker. It exits at its next check, at the latest when the
    /// network call in progress returns.
    pub fn stop(&self) {
        if let Some((stop, wake)) = lock(&self.ctl).take() {
            stop.store(true, Ordering::SeqCst);
            *lock(&wake.0) = true;
            wake.1.notify_all();
        }
        let (m, c) = &*self.rounds;
        drop(lock(m));
        c.notify_all();
    }

    /// Starts the next round now instead of after the idle pause.
    pub fn wake(&self) {
        if let Some((_, wake)) = lock(&self.ctl).as_ref() {
            *lock(&wake.0) = true;
            wake.1.notify_all();
        }
    }

    /// Wakes the worker and waits, at most `wait`, for a round that starts
    /// after this call to finish.
    pub fn fresh_round(&self, wait: Duration) {
        if lock(&self.ctl).is_none() {
            return;
        }
        let (m, c) = &*self.rounds;
        let target = lock(m).0 + 1;
        self.wake();
        let deadline = Instant::now() + wait;
        let mut g = lock(m);
        while g.1 < target {
            let now = Instant::now();
            if now >= deadline || lock(&self.ctl).is_none() {
                return;
            }
            g = c.wait_timeout(g, deadline - now).map(|(g, _)| g).unwrap_or_else(|e| e.into_inner().0);
        }
    }
}

fn run(app: Arc<App>, stop: Arc<AtomicBool>, wake: Signal, rounds: Arc<(Mutex<(u64, u64)>, Condvar)>) {
    let mut last_tip: Option<(u32, Instant)> = None;
    while !stop.load(Ordering::SeqCst) {
        lock(&rounds.0).0 += 1;
        let outcome = round(&app, &stop, &mut last_tip);
        {
            let mut r = lock(&rounds.0);
            r.1 = r.0;
            rounds.1.notify_all();
        }
        let pause = match outcome {
            Outcome::More => continue,
            Outcome::Skipped => Duration::from_millis(500),
            Outcome::CaughtUp | Outcome::Failed => IDLE,
        };
        let (m, c) = &*wake;
        let mut woken = lock(m);
        let deadline = Instant::now() + pause;
        while !*woken && !stop.load(Ordering::SeqCst) {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            woken = c.wait_timeout(woken, deadline - now).map(|(g, _)| g).unwrap_or_else(|e| e.into_inner().0);
        }
        *woken = false;
    }
}

fn round(app: &App, stop: &AtomicBool, last_tip: &mut Option<(u32, Instant)>) -> Outcome {
    let job = {
        let Ok(mut g) = lock_for(&app.wallet, Duration::from_secs(2)) else { return Outcome::Skipped };
        let Some(w) = g.as_mut() else { return Outcome::Skipped };
        match w.begin_sync() {
            Ok(j) => j,
            Err(e) => {
                lock(&app.view).node.problem = Some(msg(e));
                return Outcome::Failed;
            }
        }
    };
    // Network I/O, without the wallet lock.
    let out = job.run(Some(ROUND_BUDGET));
    let mut g = loop {
        if stop.load(Ordering::SeqCst) {
            return Outcome::Skipped;
        }
        if let Ok(g) = lock_for(&app.wallet, Duration::from_secs(1)) {
            break g;
        }
    };
    let Some(w) = g.as_mut() else { return Outcome::Skipped };
    let res = w.finish_sync(out);
    let mut v = lock(&app.view);
    fill_view(&mut v, w);
    let mut node = NodeState { pending: false, ..v.node.clone() };
    if let Some(n) = w.last_node_view() {
        node.tip = Some(n.tip);
        node.peers = n.peers;
        node.health = n.health.clone();
    }
    let outcome = match res {
        Ok(r) => {
            node.reachable = true;
            node.rate_limited = false;
            node.wrong_network = None;
            node.problem = None;
            node.racing = match *last_tip {
                Some((t, at)) => r.tip_height >= t + RACING_BLOCKS && at.elapsed() < Duration::from_secs(60),
                None => false,
            };
            *last_tip = Some((r.tip_height, Instant::now()));
            if r.done {
                Outcome::CaughtUp
            } else {
                Outcome::More
            }
        }
        Err(e) => {
            match &e {
                WalletError::NodeBusy(_) => {
                    node.rate_limited = true;
                }
                WalletError::NodeUnreachable(_) | WalletError::CookieUnreadable(_) | WalletError::NonLoopbackRpc(_) | WalletError::InvalidNodeUrl(_) => {
                    node.reachable = false;
                    node.rate_limited = false;
                }
                WalletError::NodeNetworkMismatch { node: chain, .. } => {
                    node.reachable = true;
                    node.wrong_network = Some(chain.clone());
                }
                _ => {
                    node.reachable = true;
                    node.rate_limited = false;
                    node.problem = Some(e.to_string());
                }
            }
            Outcome::Failed
        }
    };
    v.node = node;
    outcome
}
