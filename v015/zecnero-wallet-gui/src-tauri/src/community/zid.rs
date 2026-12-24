//! Z identity. The index is a deterministic projection of mined, signed
//! community events. Only avatar ownership is transferable. No account secrets,
//! reputation, online time or mail association are transferable.
use super::super::{fill_view, lock_for, msg, refuse_during_setup, ROUND_WAIT, WALLET_WAIT};
use super::{chain::Index, lock, App, Network, Vault, LOCKED};
use ring::digest::{digest, SHA256};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    time::Instant,
};
use zecnero_wallet::{SendPreview, Wallet};
use zsocial::Event;

mod atomic;
pub(super) use atomic::{marker, split_confirm, split_preview, SplitQuote};

const STALE: &str = "Z identity changed. Sync and review again.";
const HISTORY: &str = "Sync Z identity history first";
const TEST: &str = "Z trades are test-network only";
const PAID: &str = "Payment already submitted. Check wallet history.";
const RECEIPT: &str = "No matching confirmed Z payment";
const WAIT: &str = "Wait for pending Z actions to settle";
pub(super) fn origin(n: Network) -> u32 {
    if n == Network::Mainnet {
        8356
    } else {
        1
    }
}
fn ready(i: &Index, net: &str) -> bool {
    i.enabled
        && !i.limited()
        && i.first() > 0
        && i.first() <= if net == "mainnet" { 8356 } else { 1 }
        && i.height() == i.tip
}

pub(super) fn hold_window(network: &str) -> u32 {
    atomic::window(network)
}

// A partial chain can tell us that a local hold was mined, but cannot
// establish that it lost a race or settled. Only a complete replay can.
pub(super) fn active_holds(i: &Index, net: &str) -> Option<HashSet<String>> {
    ready(i, net).then(|| {
        Registry::load(i, net)
            .assets
            .into_values()
            .filter_map(|a| a.offer)
            .filter(|o| o.atomic && !o.lock.is_empty())
            .map(|o| o.lock)
            .collect()
    })
}

#[derive(Default, Clone, Deserialize, Serialize)]
pub(super) struct Growth {
    seconds: u64,
    day: u64,
    today: u64,
    // A local payment journal is never sent in public events.
    payments: BTreeMap<String, String>,
}
impl Growth {
    fn accrue(&mut self, now: u64, delta: u64) {
        let day = now / 86400;
        if delta > 90 || day < self.day {
            return;
        }
        if day > self.day {
            self.day = day;
            self.today = 0
        }
        let amount = delta.min(28800u64.saturating_sub(self.today));
        self.today += amount;
        self.seconds = self.seconds.saturating_add(amount).min(3200 * 3600);
    }
}
#[derive(Clone, Serialize)]
struct Bid {
    id: String,
    buyer: String,
}
#[derive(Clone, Serialize, Default)]
struct Offer {
    atomic: bool,
    depth: u32,
    marker: String,
    deadline: u32,
    pay_from: u32,
    pay_until: u32,
    id: String,
    price: String,
    address: String,
    bids: Vec<Bid>,
    buyer: String,
    lock: String,
    locked_at: u32,
}
impl Offer {
    fn settlement_text(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}",
            self.id, self.lock, self.marker, self.price, self.address, self.deadline
        )
    }
    fn expired(&self, h: u32) -> bool {
        self.atomic && !self.lock.is_empty() && h > self.deadline
    }
}
#[derive(Serialize)]
struct Asset {
    id: String,
    owner: String,
    creator: String,
    pixels: String,
    minted: u64,
    height: u32,
    transfers: u32,
    mail: String,
    fingerprint: String,
    offer: Option<Offer>,
}
#[derive(Default, Serialize)]
struct Registry {
    assets: BTreeMap<String, Asset>,
    primary: BTreeMap<String, String>,
    minutes: BTreeMap<String, u64>,
    trades: Vec<Value>,
}
fn blank(s: &str) -> bool {
    s.as_bytes().iter().all(|c| *c == s.as_bytes()[0])
}
fn test_trade(k: &str) -> bool {
    matches!(k, "zbid" | "zlock" | "zfill")
}
impl Registry {
    fn load(index: &Index, network: &str) -> Self {
        let mut r = Self::default();
        let mut rows = index
            .entries
            .iter()
            .filter_map(|x| Some((x.height?, x)))
            .filter(|(h, x)| {
                *h >= if network == "mainnet" { 8356 } else { 1 }
                    && x.event.kind.starts_with('z')
                    && x.event.network == network
            })
            .collect::<Vec<_>>();
        rows.sort_by(|(ha, a), (hb, b)| ha.cmp(hb).then(a.event.id.cmp(&b.event.id)));
        for (h, row) in rows {
            let e = &row.event;
            let time = if row.included > 0 {
                row.included
            } else {
                e.created
            };
            if e.verify(network, time).is_ok() && super::valid_profile(e) {
                r.apply_mined(e, h, time, row.sale_tx.as_deref());
            }
        }
        r.expire(index.height());
        r
    }
    fn expire(&mut self, h: u32) {
        for a in self.assets.values_mut() {
            if a.offer.as_ref().is_some_and(|o| o.expired(h)) {
                a.offer = None;
            }
        }
    }
    fn apply(&mut self, e: &Event, h: u32, time: u64) -> bool {
        self.apply_mined(e, h, time, None)
    }
    fn apply_mined(&mut self, e: &Event, h: u32, time: u64, sale_tx: Option<&str>) -> bool {
        let who = &e.author;
        let id = &e.target;
        if e.network == "mainnet" && test_trade(&e.kind) {
            return false;
        }
        if e.kind == "zmint" {
            if e.text.len() != 1024 || blank(&e.text) || self.assets.contains_key(&e.id) {
                return false;
            }
            self.assets.insert(
                e.id.clone(),
                Asset {
                    id: e.id.clone(),
                    pixels: e.text.clone(),
                    creator: who.clone(),
                    owner: who.clone(),
                    height: h,
                    minted: time,
                    transfers: 0,
                    mail: String::new(),
                    fingerprint: String::new(),
                    offer: None,
                },
            );
            self.primary.insert(who.clone(), e.id.clone());
            return true;
        }
        let Some(a) = self.assets.get_mut(id) else {
            return false;
        };
        let own = &a.owner == who;
        // A state change must follow the previous one. Competing bids may
        // coexist in the same block. A reservation points to a specific bid.
        if h <= a.height {
            return false;
        }
        if let Some(o) = a.offer.as_ref() {
            if o.expired(h) {
                a.offer = None;
            } else if o.atomic && !o.lock.is_empty() && e.kind != "zsettle2" {
                return false;
            }
        }
        match e.kind.as_str() {
            "zpick" if own => {
                self.primary.insert(who.clone(), id.clone());
            }
            "zlevel" if own => {
                let Ok(m) = e.text.parse::<u64>() else {
                    return false;
                };
                if m <= self.minutes.get(who).copied().unwrap_or(0) || m > 192000 {
                    return false;
                }
                self.minutes.insert(who.clone(), m);
            }
            "zbind" if own => {
                if !super::zmail::valid(e) {
                    return false;
                }
                let Ok(v) = serde_json::from_str::<Value>(&e.text) else {
                    return false;
                };
                let Some(key) = v["key"].as_str() else {
                    return false;
                };
                let Ok(raw) = hex::decode(key) else {
                    return false;
                };
                // One active binding per mail public key. A copied public
                // profile alone has no signing authority.
                for item in self
                    .assets
                    .values_mut()
                    .filter(|x| x.mail == key || x.owner == *who)
                {
                    item.mail.clear();
                    item.fingerprint.clear();
                }
                let a = self.assets.get_mut(id).unwrap();
                a.mail = key.into();
                a.fingerprint = hex::encode(digest(&SHA256, &raw));
                self.primary.insert(who.clone(), id.clone());
            }
            "zunbind" if own && !a.mail.is_empty() => {
                a.mail.clear();
                a.fingerprint.clear();
            }
            "zask" | "zlist2" if own && a.offer.is_none() => {
                let Some((price, address, six)) = e.z_listing() else {
                    return false;
                };
                a.offer = Some(Offer {
                    id: e.id.clone(),
                    price: price.into(),
                    address: address.into(),
                    atomic: e.kind == "zlist2",
                    depth: atomic::depth(&e.network, six),
                    ..Default::default()
                });
            }
            "zupgrade" if own => {
                let Some((listing, six)) = e.z_upgrade() else {
                    return false;
                };
                let Some(o) = a.offer.as_mut() else {
                    return false;
                };
                if o.atomic || o.id != listing || !o.bids.is_empty() || !o.lock.is_empty() {
                    return false;
                }
                o.atomic = true;
                o.depth = atomic::depth(&e.network, six);
                o.id = e.id.clone();
            }
            "zhold2" if !own => {
                let Some(o) = a.offer.as_mut() else {
                    return false;
                };
                let Some((listing, marker)) = e.text.split_once('|') else {
                    return false;
                };
                if !o.atomic || !o.lock.is_empty() || o.id != listing || !zsocial::valid_id(marker)
                {
                    return false;
                }
                o.lock = e.id.clone();
                o.buyer = who.clone();
                o.locked_at = h;
                o.marker = marker.into();
                o.deadline = h.saturating_add(atomic::window(&e.network));
                // First eligible tip includes the lock block. The signed payment
                // must be mined strictly later. Keep the expiry buffer separate.
                o.pay_from = h.saturating_add(o.depth - 1);
                o.pay_until = o.deadline.saturating_sub(6);
            }
            "zbid" if !own => {
                let Some(o) = a.offer.as_mut() else {
                    return false;
                };
                if o.atomic
                    || o.id != e.text
                    || !o.lock.is_empty()
                    || o.bids.len() >= 64
                    || o.bids.iter().any(|b| &b.buyer == who)
                {
                    return false;
                }
                o.bids.push(Bid {
                    id: e.id.clone(),
                    buyer: who.clone(),
                });
                return true;
            }
            "zlock" if own => {
                let Some(o) = a.offer.as_mut() else {
                    return false;
                };
                if o.atomic {
                    return false;
                }
                let Some(b) = o.bids.iter().find(|b| b.id == e.text) else {
                    return false;
                };
                if !o.lock.is_empty() {
                    return false;
                }
                o.buyer = b.buyer.clone();
                o.lock = e.id.clone();
                o.locked_at = h;
                o.bids.clear();
            }
            "zdrop" => {
                let Some(o) = a.offer.as_mut() else {
                    return false;
                };
                if !o.lock.is_empty() {
                    if &o.buyer != who || e.text != o.lock {
                        return false;
                    }
                    a.offer = None;
                } else if own && e.text == o.id {
                    a.offer = None;
                } else if o.bids.iter().any(|b| &b.buyer == who && e.text == b.id) {
                    o.bids.retain(|b| b.id != e.text);
                    return true;
                } else {
                    return false;
                }
            }
            "zfill" | "zsettle2" => {
                let Some(o) = a.offer.as_ref() else {
                    return false;
                };
                if o.lock.is_empty() || o.buyer.is_empty() {
                    return false;
                }
                if o.atomic {
                    if e.kind != "zsettle2"
                        || who != &o.buyer
                        || h <= o.pay_from
                        || h > o.deadline
                        || e.text != o.settlement_text()
                        || !sale_tx.is_some_and(zsocial::valid_id)
                    {
                        return false;
                    }
                } else if e.kind != "zfill"
                    || !own
                    || o.lock != e.text
                    || h < o.locked_at.saturating_add(2)
                {
                    return false;
                }
                let seller = a.owner.clone();
                self.trades
                    .push(json!({"id":e.id,"asset":id,"price":o.price,"time":time,
                    "seller":seller,"buyer":o.buyer,"atomic":o.atomic,"txid":sale_tx,"height":h,"listing":o.id}));
                a.owner = o.buyer.clone();
                a.transfers += 1;
                a.mail.clear();
                a.fingerprint.clear();
                a.offer = None;
                self.primary.insert(a.owner.clone(), id.clone());
                if self.primary.get(&seller) == Some(id) {
                    self.primary.remove(&seller);
                    if let Some(other) = self.assets.values().find(|x| x.owner == seller) {
                        self.primary.insert(seller, other.id.clone());
                    }
                }
            }
            _ => return false,
        }
        self.assets.get_mut(id).unwrap().height = h;
        true
    }
}

// Compute from included posts, not viewer filters. Deduplication uses the
// signing key and the target, not a mutable nickname. A removal undoes credit.
#[derive(Default, Serialize)]
struct Score {
    posts: u32,
    activity: u32,
    likes: u32,
}
fn scores(i: &Index) -> BTreeMap<&str, Score> {
    let mut rows = i
        .entries
        .iter()
        .filter_map(|r| Some((r.height?, r)))
        .collect::<Vec<_>>();
    rows.sort_by(|(ha, a), (hb, b)| ha.cmp(hb).then(a.event.id.cmp(&b.event.id)));
    let deleted: HashSet<_> = rows
        .iter()
        .filter(|(_, r)| r.event.kind == "delete")
        .map(|(_, r)| (&r.event.author, &r.event.target))
        .collect();
    let visible = |e: &Event| !deleted.contains(&(&e.author, &e.id));
    let posts: HashMap<_, _> = rows
        .iter()
        .filter(|(_, x)| {
            matches!(x.event.kind.as_str(), "post" | "reply" | "repost") && visible(&x.event)
        })
        .map(|(_, r)| (&r.event.id, &r.event.author))
        .collect();
    let mut scores = BTreeMap::new();
    let mut days = HashMap::new();
    let mut pairs = HashSet::new();
    let mut fans = HashSet::new();
    for (_, r) in rows {
        let e = &r.event;
        if !visible(e) {
            continue;
        }
        let day = (if r.included == 0 {
            e.created
        } else {
            r.included
        }) / 86400;
        let (who, kind, points, max) = match e.kind.as_str() {
            "post" => (&e.author, 0, 2, 10),
            "reply" | "repost" if posts.get(&e.target).is_some_and(|p| *p != &e.author) => {
                (&e.author, 1, 1, 10)
            }
            "reaction" => {
                let Some(&to) = posts.get(&e.target) else {
                    continue;
                };
                if to == &e.author
                    || !pairs.insert((&e.author, &e.target))
                    || !fans.insert((&e.author, to, day))
                {
                    continue;
                }
                (to, 2, 3, 30)
            }
            _ => continue,
        };
        let used = days.entry((who, kind, day)).or_insert(0);
        if *used >= max {
            continue;
        }
        *used += points;
        let s = scores.entry(who.as_str()).or_insert_with(Score::default);
        match kind {
            0 => s.posts += points,
            1 => s.activity += points,
            _ => s.likes += points,
        }
    }
    scores
}
pub(super) fn owns(v: &Vault, asset: &str) -> bool {
    ready(&v.chain, &v.network)
        && Registry::load(&v.chain, &v.network)
            .assets
            .get(asset)
            .is_some_and(|a| a.owner == v.me)
}
pub(super) fn mail_cards(v: &Vault) -> Value {
    if !ready(&v.chain, &v.network) {
        return json!([]);
    }
    let r = Registry::load(&v.chain, &v.network);
    Value::Array(
        r.assets
            .values()
            .filter(|a| !a.mail.is_empty())
            .map(|a| {
                json!({
                    "key":a.mail,"fingerprint":a.fingerprint,"id":a.id,"pixels":a.pixels
                })
            })
            .collect(),
    )
}
// Only adopt the owner's signed public level after a complete replay.
// It is a display floor, never a credit, discount or payment authorization.
// Two devices can both have been online at the same time. Do not add clocks.
fn account_seconds(v: &Vault, registry: &Registry) -> u64 {
    let local = v.chain.growth.seconds;
    if !ready(&v.chain, &v.network) {
        return local;
    }
    let minutes = registry.minutes.get(&v.me).copied().unwrap_or(0);
    local.max(minutes.min(192_000) * 60)
}

pub(super) fn summary(v: &Vault) -> Value {
    let i = &v.chain;
    if !i.enabled {
        return Value::Null;
    }
    let r = Registry::load(i, &v.network);
    let g = &i.growth;
    let seconds = account_seconds(v, &r);
    let paid: Vec<_> = g.payments.keys().collect();
    json!({"ready":ready(i,&v.network),"deep":i.full_z_history,"first":i.first(),"registry":r,"scores":scores(i),
        "seconds":seconds,"today":if zsocial::now()/86400==g.day{g.today}else{0},"paid":paid,"atomic":{"available":true,"enabled":v.atomic_enabled,"depth":atomic::depth(&v.network,true),"window":atomic::window(&v.network)}})
}
pub(super) fn pulse(app: &App, generation: u128) -> Result<Value, String> {
    let available = {
        let view = lock(&app.view);
        view.node.available()
            && view.node.connected_peers() != Some(0)
            && !view
                .node
                .health
                .as_ref()
                .is_some_and(|h| h.synced == Some(false))
    };
    let mut guard = lock(&app.social.vault);
    let v = guard
        .as_mut()
        .filter(|v| v.generation == generation)
        .ok_or(LOCKED)?;
    let now = Instant::now();
    let registry = ready(&v.chain, &v.network).then(|| Registry::load(&v.chain, &v.network));
    let eligible = available && registry.as_ref().is_some_and(|r| r.primary.contains_key(&v.me));
    let mut g = v.chain.growth.clone();
    if let Some(r) = &registry {
        g.seconds = account_seconds(v, r);
    }
    let last = std::mem::replace(&mut v.z_last, eligible.then_some(now));
    if let Some(previous) = last.filter(|_| eligible) {
        g.accrue(zsocial::now(), now.duration_since(previous).as_secs());
    }
    if g.seconds != v.chain.growth.seconds {
        let old = std::mem::replace(&mut v.chain.growth, g);
        if let Err(e) = v.save_index(&v.chain) {
            v.chain.growth = old;
            return Err(e);
        }
    }
    Ok(
        json!({"seconds":v.chain.growth.seconds,"today":if zsocial::now()/86400==v.chain.growth.day{v.chain.growth.today}else{0},"online":eligible,"unread_available":v.chain.enabled}),
    )
}

fn pending(v: &Vault) -> bool {
    v.chain
        .entries
        .iter()
        .any(|x| x.height.is_none() && x.event.author == v.me && x.event.kind.starts_with('z'))
}
fn memo(order: &str) -> String {
    format!("ZID1:{order}")
}
fn require_test(v: &Vault, w: &Wallet) -> Result<(), String> {
    if !matches!(
        (v.network.as_str(), w.network()),
        ("regtest", Network::Regtest) | ("testnet", Network::Testnet)
    ) {
        return Err(TEST.into());
    }
    if !ready(&v.chain, &v.network)
        || w.sync_state().node_tip != Some(v.chain.tip)
        || !w.sync_state().caught_up
    {
        return Err(HISTORY.into());
    }
    Ok(())
}
fn accepted(
    v: &Vault,
    w: &Wallet,
    asset: &str,
    order: &str,
    buying: bool,
) -> Result<Offer, String> {
    require_test(v, w)?;
    let r = Registry::load(&v.chain, &v.network);
    let a = r.assets.get(asset).ok_or(STALE)?;
    let o = a
        .offer
        .as_ref()
        .filter(|o| !o.atomic && !order.is_empty() && o.lock == order && !o.buyer.is_empty())
        .ok_or(STALE)?;
    if (if buying { &o.buyer } else { &a.owner }) != &v.me || v.chain.tip <= o.locked_at {
        return Err(STALE.into());
    }
    if buying && v.chain.growth.payments.contains_key(order) {
        return Err(PAID.into());
    }
    Ok(o.clone())
}
fn received(w: &Wallet, o: &Offer) -> bool {
    let m = memo(&o.lock);
    w.local_history(usize::MAX).iter().any(|row| {
        row.orchard
            && !row.is_coinbase
            && row.net > 0
            && row.net.to_string() == o.price
            && row.height.is_some_and(|h| h > o.locked_at)
            && row.confirmations >= 2
            && row.memos.len() == 1
            && row.memos[0] == m
    })
}
pub(super) fn check(v: &Vault, e: &Event, w: &Wallet) -> Result<(), String> {
    if !e.kind.starts_with('z') {
        return Ok(());
    }
    if !ready(&v.chain, &v.network) || (v.network == "mainnet" && v.chain.tip < 8356) {
        return Err(HISTORY.into());
    }
    if pending(v) {
        return Err(WAIT.into());
    }
    if test_trade(&e.kind) {
        require_test(v, w)?;
    }
    if e.kind == "zlevel" && e.text.parse::<u64>().unwrap_or(u64::MAX) > v.chain.growth.seconds / 60
    {
        return Err(STALE.into());
    }
    if e.kind == "zsettle2" {
        return Err(STALE.into());
    }
    if matches!(e.kind.as_str(), "zlist2" | "zupgrade" | "zhold2") {
        atomic::require(v, w)?;
        if e.kind == "zupgrade" {
            if e.z_upgrade()
                .is_none_or(|(_, six)| six != (v.network == "mainnet"))
            {
                return Err(STALE.into());
            }
            let r = Registry::load(&v.chain, &v.network);
            let o = r
                .assets
                .get(&e.target)
                .and_then(|a| a.offer.as_ref())
                .ok_or(STALE)?;
            if o.address != w.unified_address().map_err(msg)?.address {
                return Err(STALE.into());
            }
        }
        if e.kind == "zhold2" {
            let (listing, marker) = e.text.split_once('|').ok_or(STALE)?;
            atomic::listing(v, w, &e.target, listing)?;
            if marker != w.atomic_marker(listing).map_err(msg)? {
                return Err(STALE.into());
            }
        }
    }
    if matches!(e.kind.as_str(), "zask" | "zlist2") {
        let (_, address, six) = e.z_listing().ok_or(STALE)?;
        if six != (v.network == "mainnet" && e.kind == "zlist2")
            || address != w.unified_address().map_err(msg)?.address
        {
            return Err(STALE.into());
        }
    }
    if e.kind == "zdrop" && v.chain.growth.payments.contains_key(&e.text) {
        return Err(PAID.into());
    }
    if e.kind == "zfill" {
        let offer = accepted(v, w, &e.target, &e.text, false)?;
        if !received(w, &offer) {
            return Err(RECEIPT.into());
        }
    }
    let mut r = Registry::load(&v.chain, &v.network);
    if !r.apply(e, v.chain.tip.saturating_add(1), zsocial::now()) {
        return Err(STALE.into());
    }
    Ok(())
}
pub(super) struct PaymentQuote {
    pub preview: SendPreview,
    asset: String,
    order: String,
    settlement: Option<Event>,
}
pub(super) fn receipt(app: &App, g: u128, asset: &str, order: &str) -> Result<Value, String> {
    let wallet = lock_for(&app.wallet, WALLET_WAIT)?;
    let w = wallet.as_ref().ok_or(LOCKED)?;
    let session = lock(&app.social.vault);
    let v = session
        .as_ref()
        .filter(|v| v.generation == g)
        .ok_or(LOCKED)?;
    let o = accepted(v, w, asset, order, false)?;
    Ok(json!({"received":received(w,&o)}))
}
fn verify(p: &SendPreview, o: &Offer) -> Result<(), String> {
    let total = p.amount.checked_add(p.fee).ok_or(STALE)?;
    if p.to != o.address
        || p.amount.to_string() != o.price
        || p.kind != "shielded"
        || p.is_sweep
        || p.inputs != 0
        || p.fee == 0
        || !p.recipients.is_empty()
        || p.notes == 0
        || p.memo.as_deref() != Some(memo(&o.lock).as_str())
        || p.total_in.checked_sub(p.change) != Some(total)
    {
        return Err(STALE.into());
    }
    Ok(())
}
pub(super) fn pay_preview(app: &App, g: u128, asset: &str, order: &str) -> Result<Value, String> {
    refuse_during_setup(app)?;
    app.worker.fresh_round(ROUND_WAIT);
    let mut wallet = lock_for(&app.wallet, WALLET_WAIT)?;
    let w = wallet.as_mut().ok_or(LOCKED)?;
    let mut session = lock(&app.social.vault);
    let v = session
        .as_mut()
        .filter(|v| v.generation == g)
        .ok_or(LOCKED)?;
    if pending(v) {
        return Err(WAIT.into());
    }
    if Registry::load(&v.chain, &v.network)
        .assets
        .get(asset)
        .and_then(|a| a.offer.as_ref())
        .is_some_and(|o| o.atomic)
    {
        return atomic::preview(v, w, asset, order);
    }
    let o = accepted(v, w, asset, order, true)?;
    if let Some(q) = v.z_quote.take() {
        w.mail_discard_preview(&q.preview.id);
    }
    let preview = w
        .preview_send_shielded(
            &o.address,
            o.price.parse().map_err(|_| STALE)?,
            Some(&memo(order)),
        )
        .map_err(msg)?;
    if let Err(e) = verify(&preview, &o) {
        w.mail_discard_preview(&preview.id);
        return Err(e);
    }
    let out = json!({"id":preview.id,"asset":asset,"order":order,"address":preview.to,
        "price":o.price,"fee":preview.fee.to_string(),"network":v.network});
    v.z_quote = Some(PaymentQuote {
        preview,
        asset: asset.into(),
        order: order.into(),
        settlement: None,
    });
    Ok(out)
}
pub(super) fn pay_confirm(app: &App, g: u128, id: &str) -> Result<Value, String> {
    refuse_during_setup(app)?;
    app.worker.fresh_round(ROUND_WAIT);
    let (signed, rpc) = {
        let mut wallet = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = wallet.as_mut().ok_or(LOCKED)?;
        let mut session = lock(&app.social.vault);
        let v = session
            .as_mut()
            .filter(|v| v.generation == g)
            .ok_or(LOCKED)?;
        if pending(v) {
            return Err(WAIT.into());
        }
        if !v.z_quote.as_ref().is_some_and(|q| q.preview.id == id) {
            return Err(STALE.into());
        }
        let q = v.z_quote.take().ok_or(STALE)?;
        let result = if let Some(e) = &q.settlement {
            atomic::verify(v, w, &q.asset, &q.order, e, &q.preview)
        } else {
            accepted(v, w, &q.asset, &q.order, true).and_then(|o| verify(&q.preview, &o))
        };
        if let Err(e) = result {
            w.mail_discard_preview(id);
            return Err(e);
        }
        let signed = w.sign_send(&q.preview).map_err(msg)?;
        fill_view(&mut lock(&app.view), w);
        let mut next = v.chain.clone();
        if let Some(e) = q.settlement {
            if !super::wire::verify_purchase(w.network(), &signed, &e) {
                return Err(STALE.into());
            }
            next.reserve(e, signed.expiry_height);
        }
        // Fail closed after an ambiguous wallet write. Never offer another payment
        // for this same reservation even after restart or an IPC timeout.
        next.growth
            .payments
            .insert(q.order.clone(), signed.txid.clone());
        v.save_index(&next)?;
        v.chain = next;
        w.prepare_broadcast(&signed).map_err(msg)?;
        (signed, w.rpc_config().clone())
    };
    let outcome = signed.send(&rpc);
    app.worker.wake();
    if outcome.as_ref().ok() != Some(&signed.txid) {
        return Err(PAID.into());
    }
    Ok(json!({"txid":signed.txid}))
}
#[cfg(test)]
mod regtest;
#[cfg(test)]
mod tests;

// Apply ownership to a sorted set of pricing checkpoints in a single pass.
// Client clock, local minutes, biographies and declared zlevel are not evidence.
pub(super) fn pin_rights(
    index: &Index,
    net: &str,
    queries: &std::collections::BTreeSet<(u32, String)>,
) -> BTreeMap<(u32, String), (usize, bool)> {
    let mut rows: Vec<_> = index
        .entries
        .iter()
        .filter_map(|r| Some((r.height?, r)))
        .filter(|(_, r)| r.event.network == net)
        .collect();
    rows.sort_by(|(h, r), (k, t)| (h, &r.event.id).cmp(&(k, &t.event.id)));
    let mut it = rows.into_iter().peekable();
    let mut registry = Registry::default();
    let mut buckets: HashMap<&str, HashSet<u64>> = HashMap::new();
    let mut posts = HashSet::new();
    let mut out = BTreeMap::new();
    for (height, owner) in queries {
        while it.peek().is_some_and(|(h, _)| h <= height) {
            let (h, r) = it.next().unwrap();
            let e = &r.event;
            if r.included == 0 {
                continue;
            }
            // Rows have already passed the signed block reader, never relay rows.
            if e.kind.starts_with('z') && (net != "mainnet" || h >= 8356) {
                registry.apply_mined(e, h, r.included, r.sale_tx.as_deref());
            } else if e.kind == "post" || (e.kind == "reply" && posts.contains(e.target.as_str())) {
                posts.insert(e.id.as_str());
                buckets
                    .entry(&e.author)
                    .or_default()
                    .insert(r.included / 3600);
            }
        }
        let owns = registry.assets.values().any(|a| a.owner == *owner);
        out.insert(
            (*height, owner.clone()),
            (buckets.get(owner.as_str()).map_or(0, |b| b.len()), owns),
        );
    }
    out
}
