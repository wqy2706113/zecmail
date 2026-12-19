//! Fee-only public Zecnero publications. Keep this encrypted log separate
//! from the relay outbox, and never infer consent from a sync or an unlock.
use super::super::{fill_view, lock_for, msg, refuse_during_setup, ROUND_WAIT, WALLET_WAIT};
use super::{lock, wire, App, Network, Vault, LOCKED};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use zecnero_wallet::{params::REGTEST_GENESIS_HASH, rpc::Rpc, SendPreview, WalletError};
use zsocial::{Event, MAX_BYTES, MAX_EVENTS};

const HISTORY: u32 = 1440;
const BATCH: u32 = 12;
const OFFLINE: &str = "Wallet node unavailable";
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
}
impl Index {
    // Older readers skipped v2 events. They also strip this version field on
    // write. Never sell against their incomplete history, even after downgrade.
    pub fn ensure_market_history(&mut self) {
        if self.market_version != 2 {
            self.market_version = 2;
            if self.cursor.last != 0 {
                self.cursor = Cursor {
                    floor: self.cursor.floor,
                    ..Default::default()
                };
                self.entries.retain(|r| r.height.is_none());
                self.tip = 0;
            }
        }
    }
    pub fn anchor(&self) -> &str {
        &self.cursor.hash
    }
    pub fn first(&self) -> u32 {
        self.cursor.first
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
        self.cursor.first.saturating_sub(self.cursor.floor)
    }
    pub fn confirmed(&self, id: &str) -> bool {
        self.entries
            .iter()
            .any(|r| r.event.id == id && r.height.is_some())
    }
    pub fn ids(&self, mined: bool) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|r| r.height.is_some() == mined)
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
        let mut seqs = HashMap::new();
        let mut size = 0;
        // All identity actions are ordered by inclusion and event ID, independently
        // of the prunable post cache. Replaying a signed action at a later height
        // cannot move it to a different point in the ownership history.
        let event_key = |e: &Event| {
            if e.kind.starts_with('z') {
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
            if event.kind == "zsettle2" && sale_tx.is_none() {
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
        // Do not expire pending messages before the relevant blocks are scanned.
        if self.remaining() == 0 {
            let last = self.height();
            self.entries
                .retain(|r| r.height.is_some() || r.expiry.is_some_and(|e| e >= last));
        }
        // Bound the public cache and leave room for the next local publication.
        // Pending attempts are never evicted to make room for network traffic.
        if self.entries.len() >= MAX_EVENTS || size + zsocial::MAX_WIRE > MAX_BYTES {
            // Reserve space for the complete identity ledger and local pending
            // operations before selecting recent posts. Pruning an old mint or
            // transfer would produce a different current owner on a fresh client.
            let priority = |x: &Entry| {
                (
                    x.height.is_none() || x.event.kind.starts_with('z'),
                    x.height.unwrap_or(u32::MAX),
                )
            };
            self.entries.sort_unstable_by(|a, b| {
                priority(b)
                    .cmp(&priority(a))
                    .then(b.event.id.cmp(&a.event.id))
            });
            let mut used = 0;
            let mut kept = 0;
            self.entries.retain(|r| {
                if r.height.is_some()
                    && !r.event.kind.starts_with('z')
                    && (kept + 1 >= MAX_EVENTS
                        || used + r.event.wire_len() + zsocial::MAX_WIRE > MAX_BYTES)
                {
                    return false;
                }
                used += r.event.wire_len();
                kept += 1;
                true
            });
            if kept > MAX_EVENTS || used > MAX_BYTES {
                return Err(FULL.into());
            }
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
    if let Some(old) = v.quote.take() {
        w.mail_discard_preview(old.id());
    }
    let preview = if event.kind == "zhold2" {
        let (listing, marker) = event.text.split_once('|').ok_or(STALE)?;
        w.preview_atomic_reservation(&payments, listing, marker)
            .map_err(msg)?
    } else {
        w.preview_social_memos(&payments).map_err(msg)?
    };
    if preview.amount != 0
        || preview.fee == 0
        || preview.total_in.checked_sub(preview.change) != Some(preview.fee)
        || preview.recipients != payments
        || preview.inputs != 0
        || preview.orchard_notes == 0
    {
        w.mail_discard_preview(&preview.id);
        return Err("Invalid community fee preview".into());
    }
    let out = json!({"id":preview.id,"network":v.network,"fee":preview.fee,"parts":payments.len(),"event":event});
    v.quote = Some(Quote { preview, event });
    Ok(out)
}

pub(super) fn confirm(
    app: &App,
    network: Network,
    generation: u128,
    id: &str,
) -> Result<Value, String> {
    refuse_during_setup(app)?;
    // Epoch and single-use ID are checked again under both locks after the sync.
    app.worker.fresh_round(ROUND_WAIT);
    let (signed, rpc, epoch, event_id) = {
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
        if v.quote.as_ref().is_none_or(|q| q.id() != id) {
            return Err(STALE.into());
        }
        let Quote { event, preview } = v.quote.take().ok_or(STALE)?;
        if let Err(e) = check(v, &event).and_then(|_| super::zid::check(v, &event, w)) {
            w.mail_discard_preview(id);
            return Err(e);
        }
        let signed = w.sign_send(&preview).map_err(msg)?;
        // A durable local reservation prevents author sequence reuse after a crash.
        // No bytes may be sent until both encrypted stores have been saved.
        let mut next = v.chain.clone();
        let event_id = event.id.clone();
        next.reserve(event, signed.expiry_height);
        if let Err(e) = v
            .save_index(&next)
            .and_then(|_| w.prepare_broadcast(&signed).map_err(msg))
        {
            let _ = w.discard_unpublished_social(&signed);
            let _ = v.save_index(&v.chain);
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
    let _ = (method, err);
    OFFLINE.to_string()
}

fn hash(rpc: &Rpc, height: u32) -> Result<String, String> {
    let id = rpc
        .block_hash(height)
        .map_err(|e| rpc_error("getblockhash", e))?
        .to_ascii_lowercase();
    if !zsocial::valid_id(&id) {
        return Err(INVALID.into());
    }
    Ok(id)
}

fn fetch(
    rpc: &Rpc,
    network: Network,
    mut c: Cursor,
    active: impl Fn() -> bool,
) -> Result<Batch, String> {
    let info = rpc
        .blockchain_info()
        .map_err(|e| rpc_error("getblockchaininfo", e))?;
    if info["chain"].as_str() != Some(network.node_chain_name())
        || (hash(rpc, 0)? == REGTEST_GENESIS_HASH) != (network == Network::Regtest)
    {
        return Err(WRONG.into());
    }
    let tip = info["blocks"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|n| *n < u32::MAX)
        .ok_or(OFFLINE)?;
    if tip < c.last {
        return Err(CHANGED.into());
    }
    let reset = c.last != 0 && hash(rpc, c.last)? != c.hash;
    if reset {
        c = Cursor {
            floor: c.floor,
            ..Default::default()
        };
    }
    let mut out = Batch {
        cursor: c.clone(),
        tip,
        reset,
        events: vec![],
        times: HashMap::new(),
        sales: HashMap::new(),
    };
    if tip == 0 {
        return Ok(out);
    }
    // Existing vaults have both scan boundaries but no header summaries. Fetch
    // one overlapping window on upgrade, keeping their backfill cursor intact.
    let upgrade = c.last != 0 && c.blocks.is_empty();
    let backfill = c.last == tip && !upgrade;
    let (start, end) = if c.last == 0 {
        if c.floor == 0 {
            c.floor = tip.saturating_sub(HISTORY - 1).max(1);
        }
        (tip.saturating_sub(BATCH - 1).max(c.floor), tip)
    } else if backfill {
        if c.first <= c.floor {
            return Ok(out);
        }
        (c.first.saturating_sub(BATCH).max(c.floor), c.first - 1)
    } else if upgrade {
        let end = tip.min(c.last.saturating_add(BATCH));
        (end.saturating_sub(BATCH - 1).max(c.first).max(1), end)
    } else {
        (c.last + 1, tip.min(c.last.saturating_add(BATCH)))
    };
    let calls: Vec<_> = (start..=end)
        .map(|h| ("getblock", json!([h.to_string(), 0])))
        .collect();
    let mut prev = if c.last == 0 || backfill || start <= c.last {
        hash(rpc, start - 1)?
    } else {
        c.hash.clone()
    };
    if c.last == 0 || backfill {
        c.first = start;
        c.before = prev.clone();
    }
    if !active() {
        return Err(LOCKED.into());
    }
    // Some wallet gateways accept individual getblock requests but reject a
    // JSON-RPC array at the HTTP layer. Only retry these idempotent reads.
    // Remember this capability to avoid hitting a rejected route every round.
    let mut blocks = Vec::new();
    if !c.single_reads {
        match rpc.batch(&calls) {
            Ok(rs) if rs.iter().all(|r| r.as_ref().is_ok_and(|v| v.is_string())) => blocks = rs,
            Err(e @ (WalletError::NodeBusy(_) | WalletError::CookieUnreadable(_))) => {
                return Err(rpc_error("getblock batch", e))
            }
            _ => c.single_reads = true,
        }
    }
    if c.single_reads {
        for (method, params) in &calls {
            if !active() {
                return Err(LOCKED.into());
            }
            let value = rpc
                .call(method, params.clone())
                .map_err(|e| rpc_error("single getblock", e))?;
            blocks.push(Ok(value));
        }
    }
    if blocks.len() != calls.len() {
        return Err(INVALID.into());
    }
    for (h, result) in (start..=end).zip(blocks) {
        if !active() {
            return Err(LOCKED.into());
        }
        let value = result.map_err(|e| rpc_error("getblock", e))?;
        let raw = value
            .as_str()
            .filter(|s| s.len() <= 4_000_000)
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
                if network == Network::Regtest {
                    zsocial::now()
                } else {
                    u64::from(hdr.time)
                },
            );
            for (txid, e) in events {
                if e.kind == "zsettle2" {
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
        if hash(rpc, end)? != prev {
            return Err(CHANGED.into());
        }
        c.last = end;
        c.hash = prev;
    }
    out.cursor = c;
    Ok(out)
}

pub(super) fn scan(
    app: &App,
    network: Network,
    generation: u128,
    cursor: Cursor,
) -> Result<Value, String> {
    let config = lock(&app.view).rpc.clone().ok_or(OFFLINE)?;
    let mut rpc = Rpc::new(config).map_err(|_| OFFLINE)?;
    rpc.set_retries(false);
    rpc.set_response_limit(u64::from(BATCH) * 4_000_000 + 65536);
    let mut cursor = cursor;
    let deep = lock(&app.social.vault)
        .as_ref()
        .is_some_and(|v| v.chain.full_z_history);
    let floor = super::zid::origin(network);
    if deep && cursor.floor > floor {
        cursor.floor = floor;
    }
    let mut batch = fetch(&rpc, network, cursor, || app.social.active(generation))?;
    if deep && batch.cursor.floor > floor {
        batch.cursor.floor = floor;
    }
    if !app.social.active(generation) {
        return Err(LOCKED.into());
    }
    let peer_hint = super::peers::probe(app, network, rpc.config());
    let mut guard = lock(&app.social.vault);
    let v = guard
        .as_mut()
        .filter(|v| v.generation == generation && v.chain.enabled)
        .ok_or(LOCKED)?;
    if let Some(hint) = peer_hint {
        *lock(&app.social.peer_hint) = Some(hint);
    }
    let mut received = 0;
    if batch.cursor != v.chain.cursor || batch.tip != v.chain.tip || batch.reset {
        let mut next = v.chain.clone();
        received = next.apply(batch, &v.me)?;
        v.save_index(&next)?;
        v.chain = next;
    }
    Ok(json!({"sent":0,"received":received,"errors":[]}))
}

#[cfg(test)]
mod tests;
