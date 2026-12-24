//! PIN1 is an application rule. Consensus enforces the marker input and
//! recipient outputs together. It cannot require any client to show a post.
use super::super::{lock_for, msg, WALLET_WAIT};
use super::{chain, lock, zid, App, Network, Vault, LOCKED};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use zecnero_wallet::{
    orchard_pool::encode_orchard_only,
    shield::orchard_receiver,
    wallet::{atomic_marker_hash, atomic_sale_key, Payment},
    Wallet,
};
use zsocial::{valid_id, Draft, Event};

const CHANGED: &str = "Pin or price changed. Sync and review again.";
const HISTORY: &str = "Wait for full community history and matching wallet tip.";
const BOARDS: [&str; 5] = [
    "frequency",
    "deep-web",
    "ghost-files",
    "cypherpunk",
    "midnight",
];
const HOURS: [usize; 14] = [
    0, 1, 4, 10, 24, 48, 96, 168, 288, 480, 800, 1280, 2048, 3200,
];
// Discount checkpoints and the release of a losing reservation's note
// retain the conservative confirmation threshold, independent of payment.
fn checkpoint_depth(n: &str) -> u32 {
    if n == "regtest" {
        2
    } else {
        21
    }
}
fn basis(h: u32, n: &str) -> u32 {
    h.saturating_sub(checkpoint_depth(n) - 1)
}

// Part of both signed messages. Omit this field on legacy terms so their
// exact canonical bytes and their original settlement window are preserved.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
enum Rules {
    #[default]
    Legacy,
    #[serde(rename = "v2")]
    V2,
}
impl Rules {
    fn current(net: &str) -> Self {
        if net == "mainnet" {
            Self::V2
        } else {
            Self::Legacy
        }
    }
    fn legacy(&self) -> bool {
        self == &Self::Legacy
    }
    fn hold_depth(self, net: &str) -> u32 {
        if self == Self::V2 && net == "mainnet" {
            6
        } else {
            checkpoint_depth(net)
        }
    }
    fn post_depth(self, net: &str) -> u32 {
        if self == Self::V2 && net == "mainnet" {
            1
        } else {
            checkpoint_depth(net)
        }
    }
}
fn network(n: &str) -> Option<Network> {
    match n {
        "mainnet" => Some(Network::Mainnet),
        "regtest" => Some(Network::Regtest),
        _ => None,
    }
}
pub(super) fn canonical(n: Network, s: &str) -> bool {
    s.len() <= 256 && orchard_receiver(n, s).is_ok_and(|a| encode_orchard_only(n, &a) == s)
}

// Only a single canonical mainnet Orchard receiver can enable the market.
// Never fall back to an imported vault, a relay or a caller-supplied address.
fn official() -> Option<&'static str> {
    static ADDRESS: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    *ADDRESS.get_or_init(|| {
        let s = include_str!("official_treasury.txt").trim();
        canonical(Network::Mainnet, s).then_some(s)
    })
}

fn market<'a>(net: &str, configured: &'a str) -> Option<&'a str> {
    match net {
        "mainnet" => official(),
        "regtest" if canonical(Network::Regtest, configured) => Some(configured),
        _ => None,
    }
}

fn address(v: &Vault) -> Result<&str, String> {
    market(&v.network, &v.data.treasury)
        .ok_or_else(|| "No valid community treasury for this network".into())
}

// Keep the raw historical index intact for reservation recovery. No old
// market is actionable or visible as a mainnet promotion in the client.
pub(super) fn displayed(e: &Event) -> bool {
    if e.network != "mainnet" || !e.kind.starts_with("pin") {
        return true;
    }
    official().is_some_and(|a| terms(e).is_some_and(|t| t.treasury == a))
}
fn ready(i: &chain::Index) -> bool {
    i.enabled && !i.limited() && i.first() == 1 && i.height() == i.tip && i.tip > 0
}
fn deleted(v: &Vault, post: &str) -> bool {
    v.chain.entries.iter().any(|r| {
        r.event.kind == "delete"
            && r.event.target == post
            && r.event.author == v.me
            && r.event.network == v.network
    })
}
fn price(area: &str, (hours, owns): (usize, bool)) -> (usize, u64) {
    let level = HOURS.partition_point(|&t| t <= hours);
    let pct = match (owns, level) {
        (true, 7) => 90,
        (true, 10) => 80,
        _ => 100,
    };
    (level, if area == "all" { 2_000_000 } else { 200_000 } * pct)
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Terms {
    pub area: String,
    pub post: String,
    pub replace: String,
    pub basis: u32,
    pub treasury: String,
    pub payout: String,
    pub service: u64,
    pub refund: u64,
    pub beneficiary: String,
    pub marker: String,
    #[serde(default, skip_serializing_if = "Rules::legacy")]
    rules: Rules,
}
#[derive(Serialize, Deserialize, PartialEq, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Bill {
    pub terms: Terms,
    pub deadline: u32,
}
#[derive(Serialize, Clone)]
struct Hold {
    order: String,
    author: String,
    height: u32,
    bill: Bill,
}
impl Hold {
    fn payable_at(&self, height: u32, net: &str) -> bool {
        height.saturating_sub(self.height) >= self.bill.terms.rules.hold_depth(net)
            && height <= self.bill.deadline
    }
    fn preview_at(&self, tip: u32, net: &str) -> bool {
        self.payable_at(tip.saturating_add(1), net) && self.bill.deadline.saturating_sub(tip) >= 5
    }
}
#[derive(Serialize, Clone)]
struct Seat {
    id: String,
    author: String,
    end: u64,
    terms: Terms,
    tx: String,
}
#[derive(Default)]
struct Book {
    now: u64,
    seats: Vec<Seat>,
    holds: Vec<Hold>,
    deposits: Vec<Value>,
    settled: HashSet<String>,
}
fn parse<T: serde::de::DeserializeOwned + Serialize>(e: &Event) -> Option<T> {
    let t = serde_json::from_str(&e.text).ok()?;
    (serde_json::to_string(&t).ok()? == e.text).then_some(t)
}
pub(super) fn terms(e: &Event) -> Option<Terms> {
    match e.kind.as_str() {
        "pinlock" => parse(e),
        "pinpay" => parse::<Bill>(e).map(|b| b.terms),
        _ => None,
    }
}
fn draft<T: Serialize>(k: &str, target: &str, t: &T) -> Result<Draft, String> {
    Ok(Draft {
        kind: k.into(),
        target: target.into(),
        text: serde_json::to_string(t).map_err(|_| CHANGED)?,
        ..Default::default()
    })
}
fn board(text: &str) -> &str {
    text.strip_prefix("#ZecMail/")
        .and_then(|r| r.split_once('\n'))
        .map(|r| r.0)
        .filter(|b| BOARDS.contains(b))
        .unwrap_or("frequency")
}
impl Book {
    fn advance(&mut self, h: u32, t: u64) {
        self.now = self.now.max(t);
        self.seats.retain(|r| r.end > self.now);
        self.holds.retain(|r| r.bill.deadline >= h);
    }
    fn quote(
        &self,
        owner: &str,
        area: &str,
        post: &str,
        replace: &str,
    ) -> Result<(u64, String), String> {
        let held = |id: &str| self.holds.iter().any(|r| r.bill.terms.replace == id);
        let seats: Vec<_> = self.seats.iter().filter(|s| s.terms.area == area).collect();
        let holds: Vec<_> = self
            .holds
            .iter()
            .map(|o| &o.bill.terms)
            .filter(|t| t.area == area)
            .collect();
        if seats.iter().any(|r| r.terms.post == post)
            || holds.iter().any(|t| t.post == post)
            || self
                .holds
                .iter()
                .any(|r| r.author == owner && r.bill.terms.area == area)
        {
            return Err(CHANGED.into());
        }
        let occupied = seats.len()
            + holds
                .iter()
                .filter(|t| !seats.iter().any(|s| s.id == t.replace))
                .count();
        if replace.is_empty() && occupied < 5 {
            return Ok((0, String::new()));
        }
        if seats.len() != 5 || held(replace) {
            return Err(CHANGED.into());
        }
        let old = seats.into_iter().find(|r| r.id == replace).ok_or(CHANGED)?;
        if old.author == owner || old.terms.refund != 0 || old.end.saturating_sub(self.now) < 300 {
            return Err(CHANGED.into());
        }
        Ok((old.terms.service, old.terms.payout.clone()))
    }
    fn settle(&mut self, h: u32, e: &Event, net: &str, tx: Option<&str>) {
        let Some(tx) = tx.filter(|id| valid_id(id)) else {
            return;
        };
        let Some(bill) = parse::<Bill>(e) else { return };
        let Some(pos) = self.holds.iter().position(|o| {
            o.order == e.target && o.author == e.author && o.payable_at(h, net) && bill == o.bill
        }) else {
            return;
        };
        self.holds.remove(pos);
        self.deposits
            .push(json!({"txid":tx,"height":h,"amount":bill.terms.service}));
        self.settled.insert(e.target.clone());
        self.seats.retain(|s| s.id != bill.terms.replace);
        self.seats.push(Seat {
            id: e.id.clone(),
            author: e.author.clone(),
            end: self.now.saturating_add(21600),
            terms: bill.terms,
            tx: tx.into(),
        });
    }
}
// Replay signed rules for each reservation. The discount checkpoint freezes
// all amounts, including compensation if the old seat expires while waiting.
fn replay_market(
    i: &chain::Index,
    net: &str,
    treasury: &str,
    me: &str,
    extra: Option<&Event>,
) -> (Book, (usize, bool)) {
    let mut book = Book::default();
    let Some(n) = network(net) else {
        return (book, (0, false));
    };
    let mut queries = BTreeSet::from([(basis(i.tip, net), me.to_string())]);
    let mut ops = vec![];
    let mut posts = HashMap::new();
    let mut deletes = HashSet::new();
    for r in &i.entries {
        let Some(h) = r.height else { continue };
        let e = &r.event;
        if e.network != net || r.included == 0 {
            continue;
        }
        match e.kind.as_str() {
            "post" => {
                posts.insert(e.id.as_str(), (h, e));
            }
            "delete" => {
                deletes.insert((e.target.as_str(), e.author.as_str(), h));
            }
            "pinlock" | "pinpay" => ops.push((h, r.included, e, r.sale_tx.as_deref())),
            _ => {}
        }
    }
    let now = i.tip_time();
    if let Some(e) = extra {
        ops.push((i.tip.saturating_add(1), now, e, None))
    }
    ops.sort_by_key(|(h, _, e, _)| (*h, &e.id));
    for (_, _, e, _) in &ops {
        if e.kind == "pinlock" {
            if let Some(t) = terms(e).filter(|t| t.treasury == treasury) {
                queries.insert((t.basis, e.author.clone()));
            }
        }
    }
    let rights = zid::pin_rights(i, net, &queries);
    let current = rights[&(basis(i.tip, net), me.into())];
    if treasury.is_empty() {
        return (book, current);
    }
    for (h, at, e, tx) in ops {
        if e.kind == "pinpay" {
            if terms(e).is_some_and(|t| t.treasury == treasury) {
                book.advance(h, at);
                book.settle(h, e, net, tx);
            }
            continue;
        }
        let Some(t) = terms(e).filter(|t| t.treasury == treasury) else {
            continue;
        };
        let Some((ph, post)) = posts.get(t.post.as_str()) else {
            continue;
        };
        // The signed discount basis also fixes the tip at preview time.
        // Never count a post added after that tip, even if mining is delayed.
        let checkpoint = checkpoint_depth(net);
        let post_cutoff = t.basis.saturating_add(checkpoint - t.rules.post_depth(net));
        let delete_cutoff = if t.rules.legacy() { t.basis } else { h };
        if t.post != e.target
            || (!t.rules.legacy() && (net != "mainnet" || *ph == 0))
            || *ph > post_cutoff
            || t.basis == 0
            || post.author != e.author
            || (t.area != "all" && t.area != board(&post.text))
            || !valid_id(&t.marker)
            || !canonical(n, &t.payout)
            || t.payout == treasury
            || !(checkpoint..=checkpoint + zecnero_wallet::params::EXPIRY_DELTA)
                .contains(&h.saturating_sub(t.basis))
            || price(&t.area, rights[&(t.basis, e.author.clone())]).1 != t.service
            || deletes
                .iter()
                .any(|(id, author, d)| *id == t.post && *author == e.author && *d <= delete_cutoff)
        {
            continue;
        }
        book.advance(h, at);
        if book.quote(&e.author, &t.area, &t.post, &t.replace).ok()
            != Some((t.refund, t.beneficiary.clone()))
        {
            continue;
        }
        book.holds.push(Hold {
            author: e.author.clone(),
            order: e.id.clone(),
            height: h,
            bill: Bill {
                terms: t,
                deadline: h.saturating_add(zid::hold_window(net)),
            },
        });
    }
    book.advance(i.tip, now);
    (book, current)
}
pub(super) fn receipts(v: &Vault, address: &str) -> (bool, Vec<Value>) {
    if !ready(&v.chain) || market(&v.network, address) != Some(address) {
        return (false, vec![]);
    }
    let mut rows = replay_market(&v.chain, &v.network, address, &v.me, None)
        .0
        .deposits;
    rows.reverse();
    (true, rows)
}
// A losing reservation can release its input only after a mature, complete
// replay. Keep settled markers protected until deadline in case of a reorg.
pub(super) fn mature(i: &chain::Index, net: &str, h: u32) -> bool {
    ready(i) && h <= basis(i.tip, net)
}
pub(super) fn protected_pins(i: &chain::Index, net: &str, addr: &str, me: &str) -> HashSet<String> {
    // Old orders still protect their own funding notes until settlement or
    // expiry. Only this reconciliation path replays an old mainnet market.
    let b = replay_market(i, net, addr, me, None).0;
    b.holds
        .into_iter()
        .map(|h| h.order)
        .chain(b.settled)
        .collect()
}
pub(super) fn summary(v: &Vault) -> Value {
    let addr = market(&v.network, &v.data.treasury).unwrap_or_default();
    let official = v.network == "mainnet" && !addr.is_empty();
    if !ready(&v.chain) {
        return json!({"ready":false,"treasury":addr,"official":official});
    }
    let (book, r) = replay_market(&v.chain, &v.network, addr, &v.me, None);
    let (level, global) = price("all", r);
    let rules = Rules::current(&v.network);
    json!({"ready":true,"treasury":addr,"official":official,"seats":book.seats,"holds":book.holds,"now":book.now,
        "depth":rules.hold_depth(&v.network),"post_depth":rules.post_depth(&v.network),
        "hours":r.0,"owns":r.1,"level":level,"global":global,"board":price("frequency",r).1,
        "basis":basis(v.chain.tip,&v.network)})
}
pub(super) fn reserve(
    app: &App,
    g: u128,
    n: Network,
    post: String,
    area: String,
    replace: String,
) -> Result<Value, String> {
    if !valid_id(&post)
        || (area != "all" && !BOARDS.contains(&area.as_str()))
        || (!replace.is_empty() && !valid_id(&replace))
    {
        return Err(CHANGED.into());
    }
    let e = {
        let guard = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = guard.as_ref().filter(|w| w.network() == n).ok_or(LOCKED)?;
        let session = lock(&app.social.vault);
        let v = session
            .as_ref()
            .filter(|v| v.generation == g)
            .ok_or(LOCKED)?;
        check_sync(v, w)?;
        let treasury = address(v)?;
        let (book, r) = replay_market(&v.chain, &v.network, treasury, &v.me, None);
        let (refund, beneficiary) = book.quote(&v.me, &area, &post, &replace)?;
        let ua = w.unified_address().map_err(msg)?.address;
        let payout = encode_orchard_only(n, &orchard_receiver(n, &ua).map_err(msg)?);
        let t = Terms {
            service: price(&area, r).1,
            area,
            post: post.clone(),
            replace,
            basis: basis(v.chain.tip, &v.network),
            payout,
            treasury: treasury.into(),
            refund,
            beneficiary,
            marker: w.atomic_marker(&post).map_err(msg)?,
            rules: Rules::current(&v.network),
        };
        v.publish(draft("pinlock", &post, &t)?)?
    };
    chain::preview(app, n, g, e)
}
pub(super) fn payment(v: &Vault, id: &str) -> Result<Event, String> {
    let (b, _) = replay_market(&v.chain, &v.network, address(v)?, &v.me, None);
    let h = b
        .holds
        .iter()
        .find(|h| {
            h.author == v.me
                && h.order == id
                && h.preview_at(v.chain.tip, &v.network)
                && (h.bill.terms.rules.legacy() || !deleted(v, &h.bill.terms.post))
        })
        .ok_or(CHANGED)?;
    v.publish(draft("pinpay", id, &h.bill)?)
}
pub(super) fn check_sync(v: &Vault, w: &Wallet) -> Result<(), String> {
    if network(&v.network) != Some(w.network()) {
        return Err(CHANGED.into());
    }
    address(v)?;
    let sync = w.sync_state();
    if !ready(&v.chain)
        || !sync.caught_up
        || sync.node_tip != Some(v.chain.tip)
        || w.atomic_anchor().as_deref() != Some(v.chain.anchor())
    {
        return Err(HISTORY.into());
    }
    if v.chain
        .entries
        .iter()
        .any(|r| r.height.is_none() && r.event.author == v.me && r.event.kind.starts_with("pin"))
    {
        return Err("Wait for the pending pin transaction".into());
    }
    Ok(())
}
pub(super) fn check(v: &Vault, w: &Wallet, e: &Event) -> Result<(), String> {
    if !e.kind.starts_with("pin") {
        return Ok(());
    }
    check_sync(v, w)?;
    let treasury = address(v)?;
    if e.network != v.network || terms(e).is_none_or(|t| t.treasury != treasury) {
        return Err(CHANGED.into());
    }
    if e.kind == "pinlock" {
        let t = terms(e).ok_or(CHANGED)?;
        let (b, _) = replay_market(&v.chain, &v.network, treasury, &v.me, Some(e));
        if !b.holds.iter().any(|h| h.order == e.id)
            || t.rules != Rules::current(&v.network)
            || t.basis != basis(v.chain.tip, &v.network)
            || deleted(v, &t.post)
        {
            return Err(CHANGED.into());
        }
    } else if payment(v, &e.target)?.text != e.text {
        return Err(CHANGED.into());
    }
    Ok(())
}
pub(super) fn bill(e: &Event) -> Result<(Bill, Payment, Option<Payment>), String> {
    if !displayed(e) {
        return Err(CHANGED.into());
    }
    bill_for_proof(e)
}
// The historical decoder must still authenticate both outputs of an older
// transaction to preserve already-signed orders during wallet recovery.
fn bill_for_proof(e: &Event) -> Result<(Bill, Payment, Option<Payment>), String> {
    if e.kind != "pinpay" {
        return Err(CHANGED.into());
    }
    let b = parse::<Bill>(e).ok_or(CHANGED)?;
    let t = &b.terms;
    let pay = |to: &str, amount| Payment {
        to: to.into(),
        amount,
        memo: Some(format!("ZID2:{}", e.target)),
    };
    let service = pay(&t.treasury, t.service);
    let compensation = (t.refund > 0).then(|| pay(&t.beneficiary, t.refund));
    Ok((b, service, compensation))
}
pub(super) fn paid(n: Network, tx: &zecnero_wallet::ReadTransaction, e: &Event) -> bool {
    let Ok((b, service, comp)) = bill_for_proof(e) else {
        return false;
    };
    let Some(bundle) = tx.orchard_bundle() else {
        return false;
    };
    let expiry = u32::from(tx.expiry_height());
    if expiry == 0
        || expiry > b.deadline
        || tx.transparent_bundle().is_some()
        || tx.sapling_bundle().is_some()
        || !bundle.actions().iter().any(|a| {
            atomic_marker_hash(&b.terms.post, &hex::encode(a.nullifier().to_bytes()))
                == b.terms.marker
        })
    {
        return false;
    }
    let ovk =
        orchard::keys::OutgoingViewingKey::from(atomic_sale_key(&format!("PIN1:{}", e.target)));
    let mut expected: Vec<_> = std::iter::once(service).chain(comp).collect();
    let mut tag = [0u8; 512];
    let m = format!("ZID2:{}", e.target);
    if m.len() > 512 {
        return false;
    }
    tag[..m.len()].copy_from_slice(m.as_bytes());
    for (i, _, note, a, memo) in bundle.recover_outputs_with_ovks(&[ovk]) {
        if memo != tag
            || note.recipient() != a
            || orchard::note::ExtractedNoteCommitment::from(note.commitment())
                != *bundle.actions()[i].cmx()
        {
            return false;
        }
        let Some(pos) = expected.iter().position(|p| {
            p.amount > 0 && note.value().inner() == p.amount && encode_orchard_only(n, &a) == p.to
        }) else {
            return false;
        };
        expected.remove(pos);
    }
    expected.is_empty()
}

#[cfg(test)]
mod tests {
    use super::super::tests::Scratch;
    use super::*;

    fn test_receiver(n: Network, index: u128) -> String {
        let account = zecnero_wallet::orchard_pool::OrchardKeys::from_seed(n, &[55; 32]).unwrap();
        encode_orchard_only(n, &account.address(index).unwrap())
    }

    #[test]
    fn signed_pin_rules_preserve_historical_posts_and_payment_thresholds() {
        fn at(v: &mut Vault, tip: u32) {
            v.chain.tip = tip;
            v.chain.cursor = serde_json::from_value(json!({
                "first":1,"last":tip,"floor":1,"before":"","hash":""
            }))
            .unwrap();
        }
        let dir = Scratch::new();
        let mut v = Vault::open(&dir.0.join("pin-rules"), "mainnet", "pin-test-only").unwrap();
        let treasury = official().unwrap();
        let post = v
            .publish(Draft {
                kind: "post".into(),
                text: "Test post".into(),
                ..Default::default()
            })
            .unwrap();
        let market = |v: &Vault| replay_market(&v.chain, "mainnet", treasury, &v.me, None).0;
        for (rules, post_height, confirmations) in [(Rules::Legacy, 8400, 21), (Rules::V2, 8420, 6)]
        {
            v.chain.entries.clear();
            v.chain.enabled = true;
            at(&mut v, 8420);
            let terms = Terms {
                rules,
                area: "all".into(),
                post: post.id.clone(),
                replace: String::new(),
                basis: basis(v.chain.tip, "mainnet"),
                treasury: treasury.into(),
                payout: test_receiver(Network::Mainnet, 2),
                service: 200_000_000,
                refund: 0,
                beneficiary: String::new(),
                marker: "cd".repeat(32),
            };
            v.chain.reserve(post.clone(), 8460);
            let lock = v
                .publish(draft("pinlock", &post.id, &terms).unwrap())
                .unwrap();
            assert_eq!(lock.text.contains("\"rules\""), rules == Rules::V2);
            let eligible = |v: &Vault| {
                !replay_market(&v.chain, "mainnet", treasury, &v.me, Some(&lock))
                    .0
                    .holds
                    .is_empty()
            };
            assert!(!eligible(&v));
            v.chain.entries[0].included = post.created;
            v.chain.entries[0].height = Some(post_height + 1);
            assert!(!eligible(&v));
            v.chain.entries[0].height = Some(post_height);
            assert!(eligible(&v));
            if rules == Rules::V2 {
                let delete = v
                    .publish(Draft {
                        kind: "delete".into(),
                        target: post.id.clone(),
                        ..Default::default()
                    })
                    .unwrap();
                v.chain.reserve(delete, 8460);
                v.chain.entries[1].height = Some(8420);
                v.chain.entries[1].included = post.created;
                assert!(!eligible(&v));
                v.chain.entries.pop();
            }
            v.chain.reserve(lock.clone(), 8460);
            v.chain.entries[1].height = Some(8421);
            v.chain.entries[1].included = lock.created;
            let first_tip = 8421 + confirmations - 1;
            at(&mut v, first_tip - 1);
            assert!(payment(&v, &lock.id).is_err());
            at(&mut v, first_tip);
            assert_eq!(summary(&v)["depth"], 6);
            assert_eq!(summary(&v)["post_depth"], 1);
            assert_eq!(mature(&v.chain, "mainnet", 8421), rules == Rules::Legacy);
            let pay = payment(&v, &lock.id).unwrap();
            let mut charge = parse::<Bill>(&pay).unwrap();
            assert_eq!(charge.terms, terms);
            let tx = "ab".repeat(32);
            let mut book = market(&v);
            charge.terms.rules = if rules == Rules::V2 {
                Rules::Legacy
            } else {
                Rules::V2
            };
            let switched = v
                .publish(draft("pinpay", &lock.id, &charge).unwrap())
                .unwrap();
            book.settle(8450, &switched, "mainnet", Some(&tx));
            book.settle(first_tip, &pay, "mainnet", Some(&tx));
            assert!(book.seats.is_empty());
            book.settle(first_tip + 1, &pay, "mainnet", Some(&tx));
            assert_eq!(book.seats.len(), 1);
            at(&mut v, 8560);
            assert!(payment(&v, &lock.id).is_ok());
            at(&mut v, 8561);
            assert!(payment(&v, &lock.id).is_err());
        }
    }

    #[test]
    fn fixed_mainnet_treasury_ignores_vault_and_preserves_legacy_protection() {
        let dir = Scratch::new();
        let mut v = Vault::open(&dir.0.join("pins"), "mainnet", "pin-test-only").unwrap();
        let other = (0..2)
            .map(|i| test_receiver(Network::Mainnet, i))
            .find(|addr| Some(addr.as_str()) != official())
            .unwrap();
        v.data.treasury = other.clone();
        assert_eq!(market("mainnet", &other), official());
        let initial = v.snapshot();
        assert_eq!(initial["treasury_admin"], cfg!(feature = "treasury-admin"));
        assert_eq!(initial["promotions"]["official"], official().is_some());
        assert_eq!(
            initial["promotions"]["treasury"],
            official().unwrap_or_default()
        );
        let t = 1_700_000_000;
        let post = Event::sign(
            &[32; 32],
            "mainnet",
            t,
            1,
            Draft {
                kind: "post".into(),
                text: "test".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let old = Terms {
            rules: Rules::Legacy,
            area: "all".into(),
            post: post.id.clone(),
            replace: String::new(),
            basis: 8400,
            treasury: other.clone(),
            payout: test_receiver(Network::Mainnet, 2),
            service: 200_000_000,
            refund: 0,
            beneficiary: String::new(),
            marker: "ab".repeat(32),
        };
        let hold = Event::sign(
            &[32; 32],
            "mainnet",
            t,
            2,
            draft("pinlock", &post.id, &old).unwrap(),
        )
        .unwrap();
        let charge = Bill {
            terms: old,
            deadline: 8565,
        };
        let pay = Event::sign(
            &[32; 32],
            "mainnet",
            t,
            3,
            draft("pinpay", &hold.id, &charge).unwrap(),
        )
        .unwrap();
        v.chain = serde_json::from_value(json!({
            "enabled":true,"reserved":0,"entries":[],"tip":8441,
            "cursor":{"first":1,"last":8441,"floor":1,"before":"","hash":""}
        }))
        .unwrap();
        for (height, e) in [(8400, &post), (8421, &hold)] {
            v.chain.entries.push(
                serde_json::from_value(json!({
                    "event":e, "height":height, "included":t, "expiry":null
                }))
                .unwrap(),
            );
        }
        assert!(protected_pins(&v.chain, "mainnet", &other, &v.me).contains(&hold.id));
        assert!(bill_for_proof(&pay).is_ok());
        assert!(bill(&pay).is_err());
        assert!(!receipts(&v, &other).0);
        let snap = v.snapshot();
        assert_eq!(snap["promotions"]["holds"], json!([]));
        assert_eq!(snap["events"].as_array().unwrap().len(), 1);
        assert_eq!(snap["chain_ids"], json!([post.id]));
        assert!(snap["chain_heights"].get(hold.id.as_str()).is_none());
    }

    #[test]
    fn regtest_treasury_can_change_and_compensation_keeps_its_recipient() {
        let first = test_receiver(Network::Regtest, 0);
        let second = test_receiver(Network::Regtest, 1);
        for addr in [&first, &second] {
            assert_eq!(market("regtest", addr), Some(addr.as_str()));
        }
        assert!(market("regtest", "").is_none());
        assert!(market("mainnet", &first) != Some(first.as_str()));
        for (net, treasury, beneficiary) in
            std::iter::once(("regtest", first.as_str(), second.clone()))
                .chain(official().map(|addr| ("mainnet", addr, test_receiver(Network::Mainnet, 3))))
        {
            let charge = Bill {
                terms: Terms {
                    rules: Rules::Legacy,
                    area: "all".into(),
                    post: "01".repeat(32),
                    replace: "02".repeat(32),
                    basis: 8400,
                    treasury: treasury.into(),
                    payout: test_receiver(network(net).unwrap(), 4),
                    service: 180_000_000,
                    refund: 200_000_000,
                    beneficiary: beneficiary.clone(),
                    marker: "03".repeat(32),
                },
                deadline: 8565,
            };
            let e = Event::sign(
                &[32; 32],
                net,
                1_700_000_000,
                3,
                draft("pinpay", &"04".repeat(32), &charge).unwrap(),
            )
            .unwrap();
            let (_, service, refund) = bill(&e).unwrap();
            assert_eq!(
                (service.to.as_str(), service.amount),
                (treasury, 180_000_000)
            );
            let refund = refund.unwrap();
            assert_eq!((refund.to, refund.amount), (beneficiary, 200_000_000));
        }
    }
    #[test]
    fn mainnet_eligibility_at_confirmed_checkpoint_counts_hours_not_level_claims() {
        let mut index = chain::Index::default();
        let stamp = 1_700_000_000u64;
        let mut owner = String::new();
        for k in 1..=482u32 {
            let d = match k {
                1 => Draft {
                    kind: "zmint".into(),
                    text: "af01".repeat(256),
                    ..Default::default()
                },
                _ => Draft {
                    kind: "post".into(),
                    text: "Hello".into(),
                    ..Default::default()
                },
            };
            let e = Event::sign(&[23; 32], "mainnet", stamp, k.into(), d).unwrap();
            owner = e.author.clone();
            index.reserve(e, 9000);
            let r = index.entries.last_mut().unwrap();
            r.height = Some(8400 + k);
            r.included = stamp + u64::from(k.max(3)) * 3600;
        }
        let queries = [8400, 8497, 8498, 8570, 8882].map(|h| (h, owner.clone()));
        let results = zid::pin_rights(&index, "mainnet", &queries.clone().into());
        let values = queries.map(|q| results[&q]);
        assert_eq!(
            values,
            [(0, false), (95, true), (96, true), (168, true), (480, true)]
        );
        assert_eq!(price("all", values[2]), (7, 180_000_000));
        assert_eq!(price("midnight", values[4]), (10, 16_000_000));
        assert_eq!(price("all", values[3]), (8, 200_000_000));
        assert_eq!(price("all", (480, false)), (10, 200_000_000));
        assert_eq!(basis(8518, "mainnet"), 8498);
    }
    #[test]
    fn bid_freezes_compensation_and_seat_even_on_expiry_and_late_payment_fails() {
        let mut b = Book::default();
        for i in 0..5 {
            let t = Terms {
                rules: Rules::Legacy,
                area: "all".into(),
                post: format!("p{i}"),
                replace: String::new(),
                basis: 210,
                treasury: "t".into(),
                payout: "old".into(),
                service: 180_000_000,
                refund: 0,
                beneficiary: String::new(),
                marker: "a".repeat(64),
            };
            b.seats.push(Seat {
                id: i.to_string(),
                author: "original".into(),
                end: if i == 0 { 1000 } else { 2000 },
                terms: t,
                tx: "t".into(),
            });
        }
        assert!(b.quote("original", "all", "test", "0").is_err());
        b.advance(401, 700);
        assert_eq!(
            b.quote("new", "all", "test", "0").unwrap(),
            (180_000_000, "old".into())
        );
        let mut t = b.seats[0].terms.clone();
        t.replace = "0".into();
        t.post = "p6".into();
        t.beneficiary = "old".into();
        t.refund = t.service;
        let bill = Bill {
            terms: t,
            deadline: 545,
        };
        let e = Event::sign(
            &[33; 32],
            "mainnet",
            1_700_000_000,
            3,
            draft("pinpay", &"a".repeat(64), &bill).unwrap(),
        )
        .unwrap();
        b.holds.push(Hold {
            order: e.target.clone(),
            height: 401,
            author: e.author.clone(),
            bill,
        });
        assert!(b.quote("other", "all", "other", "0").is_err());
        b.advance(410, 1001);
        assert!(b.quote("other", "all", "other", "").is_err());
        let tx = "a".repeat(64);
        b.settle(421, &e, "mainnet", Some(&tx));
        b.settle(422, &e, "mainnet", None);
        b.settle(546, &e, "mainnet", Some(&tx));
        assert_eq!(b.seats.len(), 4);
        b.settle(422, &e, "mainnet", Some(&tx));
        b.settle(423, &e, "mainnet", Some(&tx));
        assert_eq!(b.seats.len(), 5);
        assert!(b.quote("other", "all", "other", &e.id).is_err());
        b.advance(560, 22601);
        assert!(b.seats.is_empty());
        assert_eq!(b.deposits.len(), 1);
        assert_eq!(b.deposits[0]["txid"], tx);
        assert_eq!(b.deposits[0]["height"], 422);
        assert!(b.settled.contains(&e.target));
    }
}
