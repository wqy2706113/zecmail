//! Fee-only public Zecnero publications. Keep this encrypted log separate
//! from the relay outbox, and never infer consent from a sync or an unlock.
use super::super::{fill_view, lock_for, msg, refuse_during_setup, ROUND_WAIT, WALLET_WAIT};
use super::{lock, promotion, wire, App, Network, Vault, LOCKED};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use zecnero_wallet::{
    params::{EXPIRY_DELTA, REGTEST_GENESIS_HASH},
    rpc::Rpc,
    RpcConfig, SendPreview, Wallet, WalletError,
};
use zsocial::{Event, MAX_BYTES, MAX_EVENTS};

// Height zero is the network anchor. Block 1 is the first scannable block,
// irrespective of the wallet birthday or the date Community was enabled.
const FIRST_BLOCK: u32 = 1;
const BATCH: u32 = 12;
const MAX_HEX: usize = 4_000_000;
const SINGLE_CONCURRENCY: usize = 3;
// One reader per unlocked session. Pace *all* public requests, even
// unsupported array probes, controls and fallback singles.
const PUBLIC_SPACING: Duration = Duration::from_millis(125);
const PROBE_AFTER: Duration = Duration::from_secs(300);
const OFFLINE: &str = "Wallet node unavailable";
const BUSY: &str = "Community node busy or rate limited";
const READER_FAILED: &str = "Community reader unavailable";
const READ_FAILED: &str = "Community node read interrupted";
const AUTH_FAILED: &str = "Community node authentication failed";
const RPC_FAILED: &str = "Community node rejected the request";
const WRONG: &str = "Wrong community network";
const INVALID: &str = "Invalid community block";
const STALE: &str = "Community chain preview expired";
const CHANGED: &str = "Community chain changed. Please sync again.";
const FULL: &str = "Community chain index full";
const UNCERTAIN: &str = "Community broadcast uncertain. Check wallet history before retrying.";

pub(super) struct Quote {
    preview: SendPreview,
    event: Event,
}
impl Quote {
    pub fn id(&self) -> &str {
        &self.preview.id
    }
}

/// The most recent fully checked blocks, including transactions unrelated
/// to Community. No addresses, memos or transaction identifiers are stored.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct Block {
    height: u32,
    time: u32,
    txs: usize,
    hash: String,
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
pub(super) struct Cursor {
    // Both boundaries are anchored. Backfill is contiguous with the newest blocks.
    first: u32,
    before: String,
    last: u32,
    hash: String,
    floor: u32,
    #[serde(default)]
    single_reads: bool,
    #[serde(default)]
    blocks: Vec<Block>,
    // Stop retrying the same oversized batch on every UI tick. A changed
    // tip (including a reorg) may permit progress again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    limited_at: Option<u32>,
    // Anchor of a v3 reader that may have ignored new order formats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recheck: Option<(u32, String)>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Entry {
    pub event: Event,
    pub height: Option<u32>,
    #[serde(default)]
    pub included: u64,
    // Set only by a verified block read. Unmined local quotes never carry it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sale_tx: Option<String>,
    // Only our explicitly approved attempts have an expiry.
    expiry: Option<u32>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Index {
    pub enabled: bool,
    pub entries: Vec<Entry>,
    pub reserved: u64,
    pub cursor: Cursor,
    pub tip: u32,
    #[serde(default)]
    pub growth: super::zid::Growth,
    #[serde(default)]
    pub full_z_history: bool,
    #[serde(default)]
    market_version: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) read_through: Option<u32>,
    // Local to the encrypted index. Older clients ignore unknown index
    // fields, but reject unknown fields in the account vault.
    #[cfg(all(windows, feature = "bundled-kubo"))]
    #[serde(default)]
    pub(super) no_auto_share: bool,
}
impl Index {
    // Older readers skipped v2 events. They also strip this version field on
    // write. Never sell against their incomplete history, even after downgrade.
    pub fn ensure_market_history(&mut self) {
        // No v4 orders were issued by this app at or before this height.
        // Preserve the encrypted prefix, then revalidate the old anchor
        // before continuing with the newer event decoder.
        const LAST_V3: u32 = 11_540;
        if self.height() > 0 && self.read_through.is_none() {
            self.read_through = Some(self.height());
        }
        if self.market_version == 3
            && self.height() > LAST_V3
            && self.first() > 0
            && self.first() <= LAST_V3
            && zsocial::valid_id(self.anchor())
        {
            self.cursor.recheck = Some((self.height(), self.anchor().to_string()));
            self.cursor.last = LAST_V3;
            self.cursor.hash.clear();
            self.cursor.blocks.clear();
            self.cursor.limited_at = None;
            self.entries.retain_mut(|r| {
                if r.height.is_some_and(|h| h > LAST_V3) {
                    if r.expiry.is_none() {
                        return false;
                    }
                    r.height = None;
                    r.sale_tx = None;
                }
                true
            });
        } else if self.market_version != 4
            && !(self.market_version == 3 && self.height() <= LAST_V3)
        {
            if self.cursor.last != 0 {
                self.cursor = Cursor {
                    floor: self.cursor.floor,
                    ..Default::default()
                };
                self.entries.retain(|r| r.height.is_none());
                self.tip = 0;
            }
        }
        self.market_version = 4;
        // Preserve a v2 reader's interval and both anchors, even if its old
        // 1,440-block scan was reported complete. Resume just below first.
        self.cursor.floor = FIRST_BLOCK;
    }
    pub fn tip_time(&self) -> u64 {
        self.blocks().first().map_or(0, |b| u64::from(b.time))
    }
    pub fn anchor(&self) -> &str {
        &self.cursor.hash
    }
    pub fn first(&self) -> u32 {
        self.cursor.first
    }
    pub fn floor(&self) -> u32 {
        FIRST_BLOCK
    }
    pub fn limited(&self) -> bool {
        self.cursor.limited_at.is_some()
    }
    pub fn blocks(&self) -> &[Block] {
        if self.enabled {
            &self.cursor.blocks
        } else {
            &[]
        }
    }
    pub fn height(&self) -> u32 {
        self.cursor.last
    }
    pub fn remaining(&self) -> u32 {
        self.first().saturating_sub(self.floor())
    }
    pub fn confirmed(&self, id: &str) -> bool {
        self.entries
            .iter()
            .any(|r| r.event.id == id && r.height.is_some())
    }
    pub fn ids(&self, mined: bool) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|r| r.height.is_some() == mined && promotion::displayed(&r.event))
            .map(|r| r.event.id.as_str())
            .collect()
    }
    pub(super) fn reserve(&mut self, event: Event, expiry: u32) {
        self.reserved = self.reserved.max(event.seq);
        self.entries.push(Entry {
            event,
            included: 0,
            sale_tx: None,
            height: None,
            expiry: Some(expiry),
        });
    }
    // Never let a capacity error commit a partial interval. In particular a
    // historical block cannot be marked scanned while silently dropping a
    // post, deletion, or identity event from that very block.
    fn advance(&self, batch: Batch, me: &str) -> Result<(Self, usize), String> {
        let tip = batch.tip;
        let mut next = self.clone();
        match next.apply(batch, me) {
            Ok(n) => Ok((next, n)),
            Err(e) if e == FULL => {
                drop(next);
                let mut paused = self.clone();
                paused.cursor.limited_at = Some(tip);
                paused.tip = tip;
                Ok((paused, 0))
            }
            Err(e) => Err(e),
        }
    }
    // Operates on a disposable candidate copy, published only after the
    // entire batch and encrypted write succeed (see advance and scan).
    fn apply(&mut self, batch: Batch, me: &str) -> Result<usize, String> {
        let Batch {
            cursor,
            tip,
            reset,
            events,
            times,
            sales,
        } = batch;
        if reset {
            // A disconnected block is no longer evidence of inclusion. Only retain
            // unexpired local attempts while rebuilding the old span.
            self.entries.retain_mut(|r| {
                r.height = None;
                r.sale_tx = None;
                r.expiry.is_some_and(|e| e >= tip)
            });
        }
        self.tip = tip;
        self.cursor = cursor;
        // Initial download and older history never produce notifications.
        // On a reorg keep the watermark rather than counting all replayed posts.
        if self.read_through.is_none() && self.height() > 0 {
            self.read_through = Some(tip.max(self.height()));
        }
        let mut seqs = HashMap::new();
        let mut size = 0;
        // All identity actions are ordered by inclusion and event ID, independently
        // of the post sequence. Replaying a signed action at a later height
        // cannot move it to a different point in the ownership history.
        let event_key = |e: &Event| {
            if e.kind.starts_with('z') || e.kind.starts_with("pin") {
                (e.id.clone(), 0)
            } else {
                (e.author.clone(), e.seq)
            }
        };
        for (i, r) in self.entries.iter().enumerate() {
            seqs.insert(event_key(&r.event), i);
            size += r.event.wire_len();
        }
        let mut count = 0;
        for (height, event) in events {
            let included = times.get(&height).copied().unwrap_or(event.created);
            let key = event_key(&event);
            let sale_tx = sales.get(&event.id).cloned();
            if matches!(event.kind.as_str(), "zsettle2" | "pinpay") && sale_tx.is_none() {
                continue;
            }
            if let Some(&i) = seqs.get(&key) {
                let old = &mut self.entries[i];
                // First inclusion wins, including when reading history newest first.
                // The lexicographically smaller ID breaks a same-block tie.
                if old
                    .height
                    .is_some_and(|h| (h, &old.event.id) <= (height, &event.id))
                {
                    continue;
                }
                if old.event.id != event.id {
                    size = size - old.event.wire_len() + event.wire_len();
                    old.event = event;
                    old.expiry = None;
                    count += 1;
                } else if old.height.is_none() {
                    count += 1
                }
                old.height = Some(height);
                old.included = included;
                old.sale_tx = sale_tx;
                continue;
            }
            size += event.wire_len();
            if event.author == me {
                self.reserved = self.reserved.max(event.seq)
            }
            seqs.insert(key, self.entries.len());
            self.entries.push(Entry {
                event,
                included,
                sale_tx,
                height: Some(height),
                expiry: None,
            });
            count += 1;
        }
        // A wallet expiry is at most target + EXPIRY_DELTA. Once that
        // entire interval is known we can retire an unmined attempt even
        // while much older community history is still being downloaded.
        let (first, last) = (self.first(), self.height());
        self.entries.retain(|r| {
            r.height.is_some()
                || r.expiry.is_some_and(|e| {
                    e >= last || first > e.saturating_sub(EXPIRY_DELTA).max(FIRST_BLOCK)
                })
        });
        // Preserve the memory and encrypted-file safety bounds. Account for
        // expired pending entries before declaring the byte limit reached.
        if self.entries.len() > MAX_EVENTS
            || (size > MAX_BYTES
                && self
                    .entries
                    .iter()
                    .map(|r| r.event.wire_len())
                    .sum::<usize>()
                    > MAX_BYTES)
        {
            return Err(FULL.into());
        }
        Ok(count)
    }
}
struct Batch {
    cursor: Cursor,
    tip: u32,
    reset: bool,
    events: Vec<(u32, Event)>,
    times: HashMap<u32, u64>,
    sales: HashMap<String, String>,
}

pub(super) fn check(v: &Vault, event: &Event) -> Result<(), String> {
    if !v.chain.enabled
        || v.me != event.author
        || event.network != v.network
        || event.seq <= v.chain.reserved
        || v.chain
            .entries
            .iter()
            .any(|e| e.event.author == v.me && e.event.seq >= event.seq)
        || v.data
            .events
            .iter()
            .any(|e| e.author == v.me && e.seq >= event.seq)
    {
        return Err(STALE.into());
    }
    if matches!(
        event.kind.as_str(),
        "reaction" | "reply" | "repost" | "delete"
    ) && (!v.chain.confirmed(&event.target)
        || v.chain.entries.iter().any(|r| {
            r.event.kind == "delete"
                && r.event.target == event.target
                && v.chain
                    .entries
                    .iter()
                    .any(|t| t.event.id == event.target && t.event.author == r.event.author)
        }))
    {
        return Err(STALE.into());
    }
    if v.chain.entries.len() >= MAX_EVENTS
        || v.chain
            .entries
            .iter()
            .map(|r| r.event.wire_len())
            .sum::<usize>()
            + event.wire_len()
            > MAX_BYTES
    {
        return Err(FULL.into());
    }
    Ok(())
}

pub(super) fn preview(
    app: &App,
    network: Network,
    generation: u128,
    event: Event,
) -> Result<Value, String> {
    refuse_during_setup(app)?;
    let payments = wire::payments(network, &event)?;
    app.worker.fresh_round(ROUND_WAIT);
    let mut guard = lock_for(&app.wallet, WALLET_WAIT)?;
    let w = guard
        .as_mut()
        .filter(|w| w.network() == network)
        .ok_or(LOCKED)?;
    let mut session = lock(&app.social.vault);
    let v = session
        .as_mut()
        .filter(|v| v.generation == generation)
        .ok_or(LOCKED)?;
    check(v, &event)?;
    super::zid::check(v, &event, w)?;
    promotion::check(v, w, &event)?;
    if let Some(old) = v.quote.take() {
        w.mail_discard_preview(old.id());
    }
    let mut outputs = Vec::new();
    let preview = if event.kind == "pinpay" {
        let (b, service, comp) = promotion::bill(&event)?;
        let p = w
            .preview_pin_purchase(
                &service,
                &payments,
                &b.terms.post,
                &b.terms.marker,
                &event.target,
                b.deadline,
                comp.as_ref(),
            )
            .map_err(msg)?;
        outputs.push(service);
        outputs.extend(comp);
        p
    } else if event.kind == "pinlock" {
        let t = promotion::terms(&event).ok_or(STALE)?;
        w.preview_atomic_reservation(&payments, &t.post, &t.marker)
            .map_err(msg)?
    } else if event.kind == "zhold2" {
        let (listing, marker) = event.text.split_once('|').ok_or(STALE)?;
        w.preview_atomic_reservation(&payments, listing, marker)
            .map_err(msg)?
    } else {
        w.preview_social_memos(&payments).map_err(msg)?
    };
    let amount = outputs.iter().map(|p| p.amount).sum::<u64>();
    outputs.extend_from_slice(&payments);
    if preview.amount != amount
        || preview.fee == 0
        || preview.total_in.checked_sub(preview.change) != Some(preview.fee + amount)
        || preview.recipients != outputs
        || preview.inputs != 0
        || preview.orchard_notes == 0
    {
        w.mail_discard_preview(&preview.id);
        return Err("Invalid community fee preview".into());
    }
    let out = json!({
        "terms": promotion::terms(&event),
        "expiry": preview.expiry_height,
        "total": preview.fee + amount,
        "id": preview.id,
        "network": v.network,
        "fee": preview.fee,
        "parts": payments.len(),
        // These are public-channel receivers only. Never include wallet change.
        "memo_addresses": payments.iter().map(|p| p.to.as_str()).collect::<Vec<_>>(),
        "bytes": payments.iter().filter_map(|p| p.memo.as_deref()).map(str::len).sum::<usize>(),
        "event": event,
    });
    v.quote = Some(Quote { preview, event });
    Ok(out)
}

pub(super) fn confirm(
    app: &App,
    network: Network,
    generation: u128,
    id: &str,
    pin_total: Option<u64>,
) -> Result<Value, String> {
    refuse_during_setup(app)?;
    // Epoch and single-use ID are checked again under both locks after the sync.
    app.worker.fresh_round(ROUND_WAIT);
    let (signed, rpc, epoch, event_id, is_hold) = {
        let mut guard = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = guard
            .as_mut()
            .filter(|w| w.network() == network)
            .ok_or(LOCKED)?;
        let mut session = lock(&app.social.vault);
        let v = session
            .as_mut()
            .filter(|v| v.generation == generation)
            .ok_or(LOCKED)?;
        if v.quote.as_ref().is_none_or(|q| {
            q.id() != id
                || q.event.kind.starts_with("pin") != pin_total.is_some()
                || pin_total.is_some_and(|t| q.preview.fee.checked_add(q.preview.amount) != Some(t))
        }) {
            return Err(STALE.into());
        }
        let Quote { event, preview } = v.quote.take().ok_or(STALE)?;
        if let Err(e) = check(v, &event)
            .and_then(|_| super::zid::check(v, &event, w))
            .and_then(|_| promotion::check(v, w, &event))
        {
            w.mail_discard_preview(id);
            return Err(e);
        }
        let signed = w.sign_send(&preview).map_err(msg)?;
        let is_pinpay = event.kind == "pinpay";
        if is_pinpay
            && (!promotion::displayed(&event) || !wire::verify_purchase(network, &signed, &event))
        {
            let _ = w.discard_unpublished_pin(&signed);
            fill_view(&mut lock(&app.view), w);
            return Err("Signed payment verification failed. Nothing sent.".into());
        }
        // A durable local reservation prevents author sequence reuse after a crash.
        // No bytes may be sent until both encrypted stores have been saved.
        let mut next = v.chain.clone();
        let event_id = event.id.clone();
        let is_hold = matches!(event.kind.as_str(), "zhold2" | "pinlock");
        if is_hold {
            // Persist the binding before ANY network submission, including
            // recovery by the background rebroadcaster after a crash.
            if let Err(e) = protect_hold(w, &event, signed.expiry_height) {
                let _ = w.discard_unpublished_social(&signed);
                fill_view(&mut lock(&app.view), w);
                return Err(e);
            }
        }
        next.reserve(event, signed.expiry_height);
        if let Err(e) = v
            .save_index(&next)
            .and_then(|_| w.prepare_broadcast(&signed).map_err(msg))
        {
            let rollback = if is_pinpay {
                w.discard_unpublished_pin(&signed)
            } else {
                w.discard_unpublished_social(&signed)
            };
            if rollback.is_ok() && v.save_index(&v.chain).is_ok() && is_hold {
                let _ = w.release_atomic_order(&event_id);
            }
            fill_view(&mut lock(&app.view), w);
            return Err(e);
        }
        v.chain = next;
        fill_view(&mut lock(&app.view), w);
        (
            signed,
            w.rpc_config().clone(),
            app.mail_epoch.load(super::Ordering::SeqCst),
            event_id,
            is_hold,
        )
    };
    let result = signed.send(&rpc);
    if matches!(
        result,
        Err(WalletError::Rpc { .. } | WalletError::TooLarge(_))
    ) {
        // Follow the core's definitive rejection policy in the originating session only.
        let mut guard = lock_for(&app.wallet, WALLET_WAIT).map_err(|_| UNCERTAIN)?;
        if app.mail_epoch.load(super::Ordering::SeqCst) != epoch {
            return Err(UNCERTAIN.into());
        }
        let w = guard.as_mut().ok_or(UNCERTAIN)?;
        w.record_broadcast(&signed, &result)
            .map_err(|_| UNCERTAIN)?;
        if is_hold {
            w.release_atomic_order(&event_id).map_err(|_| UNCERTAIN)?;
        }
        fill_view(&mut lock(&app.view), w);
        let mut session = lock(&app.social.vault);
        if let Some(v) = session.as_mut().filter(|v| v.generation == generation) {
            v.chain
                .entries
                .retain(|r| r.height.is_some() || r.event.id != event_id);
            v.save_index(&v.chain)?;
        }
        return Err("Node rejected the community transaction. Check wallet history.".into());
    }
    app.worker.wake();
    if result.as_ref().ok() != Some(&signed.txid) {
        return Err(UNCERTAIN.into());
    }
    let guard = lock(&app.social.vault);
    let v = guard
        .as_ref()
        .filter(|v| v.generation == generation)
        .ok_or(UNCERTAIN)?;
    Ok(v.snapshot())
}

fn rpc_error(method: &str, err: WalletError) -> String {
    #[cfg(test)]
    eprintln!("{} failed ({})", method, err.kind());
    let _ = method;
    // Do not expose URLs, cookie paths or response bodies to the WebView.
    match err {
        WalletError::NodeBusy(_) | WalletError::Rpc { code: -28, .. } => BUSY,
        WalletError::NodeUnreachable(_) => READ_FAILED,
        WalletError::CookieUnreadable(_) => AUTH_FAILED,
        WalletError::NodeNetworkMismatch { .. } | WalletError::WrongNetwork { .. } => WRONG,
        _ => RPC_FAILED,
    }
    .to_owned()
}

fn transient(error: &str) -> bool {
    matches!(error, BUSY | READ_FAILED)
}

// Count completed reads, never UI polls. Both background and foreground
// scans reuse this state only for the current vault generation and RPC.
#[derive(Default)]
struct ReadFailures(u8);

impl ReadFailures {
    fn observe(&mut self, error: Option<&str>) -> Option<u64> {
        if !error.is_some_and(transient) {
            self.0 = 0;
            return None;
        }
        self.0 = self.0.saturating_add(1);
        match self.0 {
            1 => Some(2),
            2 => Some(4),
            _ => None,
        }
    }
}

fn checked_hash(value: &str) -> Result<String, String> {
    let id = value.to_ascii_lowercase();
    if !zsocial::valid_id(&id) {
        return Err(INVALID.into());
    }
    Ok(id)
}

/// Keep the HTTPS pool and the gateway's working batch size for this
/// unlocked session and node only. A timeout on a large response must not
/// permanently disable batching in the encrypted cursor.
pub(super) struct Reader {
    rpc: Rpc,
    failures: ReadFailures,
    generation: u128,
    width: usize,
    retry: Option<Instant>,
    public_next: Option<Instant>,
}

impl Reader {
    fn new(config: RpcConfig, generation: u128) -> Result<Self, String> {
        let public_next = crate::settings::public_gateway(&config).then(Instant::now);
        let mut rpc = Rpc::new(config).map_err(|_| OFFLINE)?;
        rpc.set_retries(false);
        rpc.set_response_limit((MAX_HEX + 65536) as u64);
        Ok(Self {
            rpc,
            failures: ReadFailures::default(),
            generation,
            width: BATCH as usize,
            retry: None,
            public_next,
        })
    }

    fn pace(&mut self, active: &impl Fn() -> bool) -> Result<(), String> {
        if let Some(next) = self.public_next {
            if let Some(delay) = next.checked_duration_since(Instant::now()) {
                std::thread::sleep(delay);
            }
            self.public_next = Some(Instant::now() + PUBLIC_SPACING);
        }
        if !active() {
            return Err(LOCKED.into());
        }
        Ok(())
    }

    fn hash(&mut self, height: u32, active: &impl Fn() -> bool) -> Result<String, String> {
        self.pace(active)?;
        let id = self.rpc.block_hash(height).map_err(|e| rpc_error("getblockhash", e))?;
        checked_hash(&id)
    }

    fn read(
        &mut self,
        mut calls: &[(&str, Value)],
        active: &(impl Fn() -> bool + Sync),
    ) -> Result<Vec<Value>, String> {
        let mut out = Vec::with_capacity(calls.len());
        if self.retry.is_some_and(|at| Instant::now() >= at) {
            self.width = BATCH as usize;
            self.retry = None;
        }
        while !calls.is_empty() {
            self.pace(active)?;
            let n = self.width.min(calls.len());
            if n > 1 {
                self.rpc.set_response_limit((n * MAX_HEX + 65536) as u64);
                let response = self.rpc.history_batch(&calls[..n]);
                self.rpc.set_response_limit((MAX_HEX + 65536) as u64);
                match response {
                    Ok(Some(items)) => {
                        for value in items {
                            out.push(value.map_err(|e| rpc_error("history result", e))?);
                        }
                        calls = &calls[n..];
                        continue;
                    }
                    // Never turn a rate limit or auth failure into more requests.
                    Err(e @ (WalletError::NodeBusy(_) | WalletError::CookieUnreadable(_))) => {
                        return Err(rpc_error("history batch", e));
                    }
                    _ => {
                        self.width = if n > 4 { 4 } else { 1 };
                        self.retry = Some(Instant::now() + PROBE_AFTER);
                        continue;
                    }
                }
            }
            // Gateways refusing arrays still permit independent read-only
            // requests. Finish one bounded group before queuing another,
            // collecting in height order even when replies arrive in reverse.
            let size = if self.public_next.is_some() { 1 } else { SINGLE_CONCURRENCY.min(calls.len()) };
            let group = &calls[..size];
            let rpc = &self.rpc;
            let read_one = |(method, args): &(&str, Value)| {
                if !active() {
                    return Err(LOCKED.to_string());
                }
                rpc.call(method, args.clone())
                    .map_err(|e| rpc_error(method, e))
            };
            std::thread::scope(|scope| -> Result<(), String> {
                let mut pending = Vec::with_capacity(size - 1);
                for call in &group[1..] {
                    pending.push(
                        std::thread::Builder::new()
                            .spawn_scoped(scope, move || read_one(call))
                            .map_err(|_| READER_FAILED)?,
                    );
                }
                out.push(read_one(&group[0])?);
                for handle in pending {
                    out.push(handle.join().map_err(|_| READER_FAILED)??);
                }
                Ok(())
            })?;
            calls = &calls[size..];
        }
        if !active() {
            return Err(LOCKED.into());
        }
        Ok(out)
    }
}

fn span(c: &Cursor, tip: u32) -> Option<(u32, u32, bool)> {
    if tip == 0 || c.limited_at == Some(tip) {
        return None;
    }
    // Existing vaults can have both scan boundaries but no header summaries.
    // Fetch one overlapping window, keeping their backfill cursor intact.
    let upgrade = c.last != 0 && c.blocks.is_empty();
    let backfill = c.last == tip && !upgrade;
    let (start, end) = if c.last == 0 {
        (tip.saturating_sub(BATCH - 1).max(FIRST_BLOCK), tip)
    } else if backfill {
        if c.first <= FIRST_BLOCK {
            return None;
        }
        (c.first.saturating_sub(BATCH).max(FIRST_BLOCK), c.first - 1)
    } else if upgrade {
        let end = tip.min(c.last.saturating_add(BATCH));
        (
            end.saturating_sub(BATCH - 1).max(c.first).max(FIRST_BLOCK),
            end,
        )
    } else {
        (c.last + 1, tip.min(c.last.saturating_add(BATCH)))
    };
    Some((start, end, backfill))
}

fn fetch(
    reader: &mut Reader,
    network: Network,
    mut c: Cursor,
    active: impl Fn() -> bool + Sync,
) -> Result<Batch, String> {
    if !active() {
        return Err(LOCKED.into());
    }
    // In steady-state backfill the next lower boundary is already known.
    // Request all four control reads together. Discard the speculation if
    // the tip changed and we need to follow new blocks or handle a reorg.
    let (info, genesis, last, before) = if let Some((start, _, true)) = span(&c, c.last) {
        let values = reader.read(
            &[
                ("getblockchaininfo", json!([])),
                ("getblockhash", json!([0])),
                ("getblockhash", json!([c.last])),
                ("getblockhash", json!([start - 1])),
            ],
            &active,
        )?;
        let [info, genesis, last, before]: [Value; 4] = values.try_into().map_err(|_| INVALID)?;
        (
            info,
            checked_hash(genesis.as_str().ok_or(INVALID)?)?,
            Some(checked_hash(last.as_str().ok_or(INVALID)?)?),
            Some(checked_hash(before.as_str().ok_or(INVALID)?)?),
        )
    } else {
        reader.pace(&active)?;
        let info = reader
            .rpc
            .blockchain_info()
            .map_err(|e| rpc_error("getblockchaininfo", e))?;
        if info["chain"].as_str() != Some(network.node_chain_name()) {
            return Err(WRONG.into());
        }
        if !active() {
            return Err(LOCKED.into());
        }
        (info, reader.hash(0, &active)?, None, None)
    };
    if info["chain"].as_str() != Some(network.node_chain_name())
        || (genesis == REGTEST_GENESIS_HASH) != (network == Network::Regtest)
    {
        return Err(WRONG.into());
    }
    let tip = info["blocks"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|n| *n < u32::MAX)
        .ok_or(INVALID)?;
    if tip < c.last || c.recheck.as_ref().is_some_and(|(height, _)| tip < *height) {
        return Err(CHANGED.into());
    }
    c.floor = FIRST_BLOCK;
    let mut rewind = false;
    if let Some((old_height, old_hash)) = c.recheck.take() {
        if !active() {
            return Err(LOCKED.into());
        }
        c.hash = reader.hash(c.last, &active)?;
        rewind = reader.hash(old_height, &active)? != old_hash;
    }
    let reset = rewind
        || c.last != 0
            && match last {
                Some(id) => id != c.hash,
                None => reader.hash(c.last, &active)? != c.hash,
            };
    if reset {
        c = Cursor {
            floor: c.floor,
            ..Default::default()
        };
    }
    // Reuse the verified tip for up to four contiguous, linked history
    // pages when the gateway is fast. Return promptly on any new post.
    let started = Instant::now();
    let historical = c.last != 0 && c.last == tip && !c.blocks.is_empty();
    let mut page = fetch_page(reader, network, c, tip, reset, before, &active)?;
    for _ in 1..4 {
        if !historical
            || page.cursor.first <= FIRST_BLOCK
            || page.cursor.single_reads
            || page.cursor.limited_at.is_some()
            || !page.events.is_empty()
            || started.elapsed().as_millis() >= 1500
        {
            break;
        }
        // There were no events in the preceding pages. Their checked
        // anchors are carried by cursor and no event metadata is needed.
        match fetch_page(
            reader,
            network,
            page.cursor.clone(),
            tip,
            false,
            None,
            &active,
        ) {
            Ok(older) => page = older,
            Err(e) if transient(&e) => break,
            Err(e) => return Err(e),
        }
    }
    Ok(page)
}

fn fetch_page(
    reader: &mut Reader,
    network: Network,
    mut c: Cursor,
    tip: u32,
    reset: bool,
    before: Option<String>,
    active: &(impl Fn() -> bool + Sync),
) -> Result<Batch, String> {
    let mut out = Batch {
        cursor: c.clone(),
        tip,
        reset,
        events: vec![],
        times: HashMap::new(),
        sales: HashMap::new(),
    };
    let Some((start, end, backfill)) = span(&c, tip) else {
        return Ok(out);
    };
    if !active() {
        return Err(LOCKED.into());
    }
    c.limited_at = None;
    let calls: Vec<_> = (start..=end)
        .map(|h| ("getblock", json!([h.to_string(), 0])))
        .collect();
    let mut prev = match before {
        Some(anchor) if backfill => anchor,
        _ if c.last == 0 || backfill || start <= c.last => reader.hash(start - 1, active)?,
        _ => c.hash.clone(),
    };
    if c.last == 0 || backfill {
        c.first = start;
        c.before = prev.clone();
    }
    let blocks = reader.read(&calls, active)?;
    c.single_reads = reader.width == 1;
    if blocks.len() != calls.len() {
        return Err(INVALID.into());
    }
    for (h, value) in (start..=end).zip(blocks) {
        if !active() {
            return Err(LOCKED.into());
        }
        let raw = value
            .as_str()
            .filter(|s| s.len() <= MAX_HEX)
            .ok_or(INVALID)?;
        let bytes = hex::decode(raw).map_err(|_| INVALID)?;
        let (hdr, txs, events) = wire::read_block(network, &bytes).map_err(|_| INVALID)?;
        if hdr.prev_hash != prev || (h == c.last && hdr.hash != c.hash) {
            return Err(CHANGED.into());
        }
        prev = hdr.hash;
        if !backfill {
            c.blocks.insert(
                0,
                Block {
                    height: h,
                    time: hdr.time,
                    txs,
                    hash: prev.clone(),
                },
            );
            c.blocks.truncate(BATCH as usize);
        }
        if backfill || h > c.last {
            out.times.insert(
                h,
                if network == Network::Regtest
                    && !events.iter().any(|(_, e)| e.kind.starts_with("pin"))
                {
                    zsocial::now()
                } else {
                    u64::from(hdr.time)
                },
            );
            for (txid, e) in events {
                if matches!(e.kind.as_str(), "zsettle2" | "pinpay") {
                    out.sales.insert(e.id.clone(), txid);
                }
                out.events.push((h, e));
            }
        }
    }
    if backfill {
        if prev != out.cursor.before {
            return Err(CHANGED.into());
        }
    } else {
        if !active() {
            return Err(LOCKED.into());
        }
        if reader.hash(end, active)? != prev {
            return Err(CHANGED.into());
        }
        c.last = end;
        c.hash = prev;
    }
    out.cursor = c;
    Ok(out)
}

fn protect_hold(w: &mut Wallet, e: &Event, last_inclusion: u32) -> Result<(), String> {
    if e.kind == "pinlock" {
        let t = promotion::terms(e).ok_or(STALE)?;
        return w
            .protect_atomic_order(
                &e.id,
                &t.post,
                &t.marker,
                last_inclusion.saturating_add(super::zid::hold_window(&e.network)),
            )
            .map_err(msg);
    }
    let (listing, marker) = e.text.split_once('|').ok_or(STALE)?;
    let deadline = last_inclusion.saturating_add(super::zid::hold_window(&e.network));
    w.protect_atomic_order(&e.id, listing, marker, deadline)
        .map_err(msg)
}

// Also covers migration from a client that only saved the signed hold
// in its encrypted community index. Never bind an unrelated user's funds.
pub(super) fn reconcile(w: &mut Wallet, v: &Vault, index: &Index) -> Result<(), String> {
    if !w.is_watch_only() {
        let mut cache = std::collections::HashMap::new();
        for row in &index.entries {
            let e = &row.event;
            if e.kind != "pinlock" || e.network != v.network {
                continue;
            }
            let Some(t) = promotion::terms(e) else {
                continue;
            };
            if let Some(h) = row.height.or(row.expiry) {
                let bound = w.has_atomic_order(&e.id);
                if h.saturating_add(super::zid::hold_window(&e.network)) < index.height()
                    || !(bound || w.owns_atomic_marker(&t.post, &t.marker))
                    || !promotion::canonical(w.network(), &t.treasury)
                {
                    continue;
                }
                if row.height.is_some() && promotion::mature(index, &e.network, h) {
                    let live = cache.entry(t.treasury.clone()).or_insert_with(|| {
                        promotion::protected_pins(index, &e.network, &t.treasury, &v.me)
                    });
                    if !live.contains(&e.id) {
                        if bound {
                            w.release_atomic_order(&e.id).map_err(msg)?;
                        }
                        continue;
                    }
                } else if !bound && e.author != v.me {
                    continue;
                }
                protect_hold(w, e, h)?;
            }
        }
    }
    if w.is_watch_only()
        || !index
            .entries
            .iter()
            .any(|r| matches!(r.event.kind.as_str(), "zhold2" | "pinlock"))
            && !v
                .chain
                .entries
                .iter()
                .any(|r| matches!(r.event.kind.as_str(), "zhold2" | "pinlock"))
    {
        return Ok(());
    }
    let active = super::zid::active_holds(index, &v.network);
    for row in &index.entries {
        let e = &row.event;
        if e.kind != "zhold2" || e.network != v.network {
            continue;
        }
        if let Some(h) = row.height {
            if let Some(ids) = &active {
                if !ids.contains(&e.id) {
                    if w.has_atomic_order(&e.id) {
                        w.release_atomic_order(&e.id).map_err(msg)?;
                    }
                    continue;
                }
                // A restored spending wallet may have a different community
                // key. Only bind a foreign hold if its marker matches locally.
                if e.author == v.me
                    || e.text
                        .split_once('|')
                        .is_some_and(|(l, m)| w.owns_atomic_marker(l, m))
                {
                    protect_hold(w, e, h)?;
                }
            } else if e.author == v.me && e.verify(&v.network, row.included.max(e.created)).is_ok()
            {
                protect_hold(w, e, h)?;
            }
        } else if e.author == v.me {
            if let Some(expiry) = row.expiry {
                protect_hold(w, e, expiry)?;
            }
        }
    }
    // Retire an unmined attempt only after the entire possible inclusion
    // range has been scanned. A reset by itself proves nothing.
    for old in &v.chain.entries {
        if matches!(old.event.kind.as_str(), "zhold2" | "pinlock")
            && old.height.is_none()
            && old.event.author == v.me
            && old.expiry.is_some_and(|t| {
                index.height() > t
                    && index.first() > 0
                    && index.first() <= t.saturating_sub(EXPIRY_DELTA).max(FIRST_BLOCK)
            })
            && !index.limited()
            && !index.entries.iter().any(|r| r.event.id == old.event.id)
        {
            w.release_atomic_order(&old.event.id).map_err(msg)?;
        }
    }
    Ok(())
}

pub(super) fn scan(
    app: &App,
    network: Network,
    generation: u128,
    cursor: Cursor,
) -> Result<Value, String> {
    let config = lock(&app.view).rpc.clone().ok_or(OFFLINE)?;
    // The scheduler serializes scans. Take the client out, so a logout
    // never waits for a pool lock held by a pending network request.
    let cached = lock(&app.social.chain_rpc).take();
    let mut reader = match cached {
        Some(reader) if reader.generation == generation && reader.rpc.config() == &config => reader,
        _ => Reader::new(config.clone(), generation)?,
    };
    let active = || app.social.active(generation) && lock(&app.view).rpc.as_ref() == Some(&config);
    let fetched = fetch(&mut reader, network, cursor.clone(), active);
    let pause = reader
        .failures
        .observe(fetched.as_ref().err().map(String::as_str));
    if !active() {
        return Err(LOCKED.into());
    }
    {
        let guard = lock(&app.social.vault);
        if !guard
            .as_ref()
            .is_some_and(|v| v.generation == generation && v.chain.enabled)
        {
            return Err(LOCKED.into());
        }
        *lock(&app.social.chain_rpc) = Some(reader);
    }
    if let Some(seconds) = pause {
        // Only read-only scans enter this path. Leave the verified cursor,
        // last-success timestamp and any pending transaction state intact.
        return Ok(json!({"sent":0,"received":0,"errors":[],"unchanged":true,
                         "retrying":true,"retry_after":seconds}));
    }
    let batch = fetched?;
    let peer_hint = super::peers::probe(app, network, &config);
    // Same order as confirm. Never hold a wallet mutex during node I/O.
    let mut wallet = lock_for(&app.wallet, WALLET_WAIT)?;
    let w = wallet
        .as_mut()
        .filter(|w| w.network() == network && w.rpc_config() == &config)
        .ok_or(LOCKED)?;
    let mut guard = lock(&app.social.vault);
    let v = guard
        .as_mut()
        .filter(|v| v.generation == generation && v.chain.enabled)
        .ok_or(LOCKED)?;
    if v.chain.cursor != cursor {
        return Err(CHANGED.into());
    }
    if let Some(hint) = peer_hint {
        *lock(&app.social.peer_hint) = Some(hint);
    }
    let mut received = 0;
    if batch.cursor != v.chain.cursor || batch.tip != v.chain.tip || batch.reset {
        let (next, count) = v.chain.advance(batch, &v.me)?;
        received = count;
        let was = w.atomic_protected_value();
        reconcile(w, v, &next)?;
        if was != w.atomic_protected_value() {
            fill_view(&mut lock(&app.view), w);
        }
        v.save_index(&next)?;
        v.chain = next;
    }
    Ok(json!({"sent":0,"received":received,"errors":[],"public_node":crate::settings::public_gateway(&config)}))
}

#[cfg(test)]
mod tests;
