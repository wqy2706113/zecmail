//! Short-lived replicas of recently confirmed public images. The worker
//! belongs to an unlocked vault and one instance of bundled Kubo. It never
//! accepts CIDs from IPC, reads mail, or reaches a configured third-party RPC.
use super::{ipfs, lock, unread, App, AppState, Vault};
use std::{
    collections::{HashMap, HashSet},
    sync::{atomic::Ordering, Arc, Weak},
    thread,
    time::{Duration, Instant},
};
use zsocial::Media;

const WINDOW: usize = 64;
const ANNOUNCE_AFTER: Duration = Duration::from_secs(6 * 3600);
const IDLE: Duration = Duration::from_secs(5);

pub(super) struct Worker {
    generation: u128,
    epoch: u64,
    backend: ipfs::Backend,
}

fn enabled(v: &Vault) -> bool {
    matches!(v.network.as_str(), "mainnet" | "testnet")
        && v.chain.enabled
        && !v.chain.no_auto_share
        && v.data.auto_media
        && ipfs::defaults(&v.data)
        && ipfs::automatic(&v.data)
}

#[derive(Clone)]
struct Candidate {
    id: String,
    image: Media,
}

fn recent(v: &Vault) -> Vec<Candidate> {
    let mut entries: Vec<_> = v
        .chain
        .entries
        .iter()
        .filter(|row| {
            row.height.is_some_and(|h| h != 0 && h <= v.chain.height())
                && row.event.network == v.network
                && !row.event.media.is_empty()
                && matches!(row.event.kind.as_str(), "post" | "reply" | "repost")
        })
        .collect();
    if entries.is_empty() {
        return Vec::new();
    }
    // Backfill arrives out of order. Prioritize inclusion height, never an
    // untrusted author timestamp. A duplicate does not take up another slot.
    entries.sort_unstable_by_key(|row| std::cmp::Reverse(row.height));
    let rows = v.visible_posts();
    let mut visible = HashMap::new();
    let mut seen = HashSet::new();
    let mut selected = Vec::new();
    for row in entries {
        let e = &row.event;
        if !unread::visible_thread(&e.id, &rows, &mut visible) {
            continue;
        }
        for m in &e.media {
            if seen.insert((&m.cid, &m.thumb)) {
                selected.push(Candidate {
                    id: e.id.clone(),
                    image: m.clone(),
                });
                if selected.len() == WINDOW {
                    return selected;
                }
            }
        }
    }
    selected
}

type Pair = (String, String);
#[derive(Default)]
struct Schedule {
    due: HashMap<Pair, (Instant, u32)>,
}

impl Schedule {
    fn next(&mut self, candidates: Vec<Candidate>, now: Instant) -> Option<Candidate> {
        let keys: HashSet<_> = candidates
            .iter()
            .map(|c| (&c.image.cid, &c.image.thumb))
            .collect();
        self.due
            .retain(|(cid, thumb), _| keys.contains(&(cid, thumb)));
        candidates.into_iter().find(|c| {
            let key = (c.image.cid.clone(), c.image.thumb.clone());
            self.due.get(&key).is_none_or(|(at, _)| now >= *at)
        })
    }
    fn finish(&mut self, image: Media, success: bool, now: Instant) {
        let key = (image.cid, image.thumb);
        let retry = self.due.get(&key).map_or(0, |e| e.1);
        let value = if success {
            (now + ANNOUNCE_AFTER, 0)
        } else {
            // Slow or offline publishers cannot stall later images forever.
            (now + Duration::from_secs(30 << retry), (retry + 1).min(6))
        };
        self.due.insert(key, value);
    }
}

impl Worker {
    fn inspect<T>(&self, app: &App, f: impl FnOnce(&Vault) -> T) -> Option<T> {
        let vault = lock(&app.social.vault);
        let v = vault.as_ref()?;
        if !app.unlocked.load(Ordering::SeqCst)
            || app.mail_epoch.load(Ordering::SeqCst) != self.epoch
            || v.generation != self.generation
            || !enabled(v)
            || !self
                .backend
                .same_managed_node(&ipfs::backend(&app.social, &v.data).ok()?)
        {
            return None;
        }
        Some(f(v))
    }
    fn allows(&self, app: &App, item: &Candidate) -> bool {
        self.inspect(app, |v| {
            let posts = v.visible_posts();
            unread::visible_thread(&item.id, &posts, &mut HashMap::new())
                && posts
                    .get(item.id.as_str())
                    .is_some_and(|e| e.network == v.network && e.media.contains(&item.image))
        }) == Some(true)
    }

    fn run(self: Arc<Self>, weak: Weak<App>) {
        let mut schedule = Schedule::default();
        #[cfg(not(test))]
        let mut wake = Instant::now();
        loop {
            let Some(app) = weak.upgrade() else { return };
            let Some((next, cache)) = self.inspect(&app, |v| {
                (
                    schedule.next(recent(v), Instant::now()),
                    app.config_dir
                        .join("community-v1")
                        .join("media")
                        .join(&v.network),
                )
            }) else {
                return;
            };
            // If the community WebView is no longer visible, the wallet's
            // cached tip can still wake the existing single block reader.
            #[cfg(not(test))]
            if Instant::now() >= wake {
                super::history::start(&app);
                wake = Instant::now() + Duration::from_secs(20);
            }
            drop(app);
            let pause = if let Some(item) = next {
                // No application lock or strong application reference during I/O.
                let result = self.backend.share_temporarily(&cache, &item.image, || {
                    weak.upgrade().is_some_and(|app| self.allows(&app, &item))
                });
                #[cfg(test)]
                if result.is_ok() {
                    if let Some(app) = weak.upgrade() {
                        app.social.shared_pairs.fetch_add(1, Ordering::Release);
                    }
                }
                schedule.finish(item.image, result.is_ok(), Instant::now());
                Duration::from_millis(900)
            } else {
                IDLE
            };
            thread::sleep(pause);
        }
    }
}

pub(super) fn start(app: &AppState) {
    let vault = lock(&app.social.vault);
    let Some(v) = vault.as_ref().filter(|v| enabled(v)) else {
        return;
    };
    if !app.unlocked.load(Ordering::SeqCst) {
        return;
    }
    let Ok(backend) = ipfs::backend(&app.social, &v.data) else {
        return;
    };
    if !backend.is_managed() {
        return;
    }
    let epoch = app.mail_epoch.load(Ordering::SeqCst);
    let mut slot = lock(&app.social.share_worker);
    if slot.upgrade().is_some_and(|w| {
        w.epoch == epoch && w.generation == v.generation && w.backend.same_managed_node(&backend)
    }) {
        return;
    }
    let worker = Arc::new(Worker {
        generation: v.generation,
        epoch,
        backend,
    });
    *slot = Arc::downgrade(&worker);
    let weak = Arc::downgrade(app);
    let _ = thread::Builder::new()
        .name("community-public-images".into())
        .spawn(move || worker.run(weak));
}

#[cfg(test)]
mod tests;
