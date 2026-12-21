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
fn depth(n: &str) -> u32 {
    if n == "regtest" {
        2
    } else {
        21
    }
}
fn basis(h: u32, n: &str) -> u32 {
    h.saturating_sub(depth(n) - 1)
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
fn ready(i: &chain::Index) -> bool {
    i.enabled && !i.limited() && i.first() == 1 && i.height() == i.tip && i.tip > 0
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
            o.order == e.target
                && o.author == e.author
                && h >= o.height.saturating_add(depth(net))
                && h <= o.bill.deadline
                && bill == o.bill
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
// Replay at explicit mined checkpoints. A 21-deep order freezes all amounts,
// including compensation even if the old seat expires while waiting.
fn replay(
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
        if t.post != e.target
            || *ph > t.basis
            || t.basis == 0
            || post.author != e.author
            || (t.area != "all" && t.area != board(&post.text))
            || !valid_id(&t.marker)
            || !canonical(n, &t.payout)
            || t.payout == treasury
            || !(depth(net)..=depth(net) + zecnero_wallet::params::EXPIRY_DELTA)
                .contains(&h.saturating_sub(t.basis))
            || price(&t.area, rights[&(t.basis, e.author.clone())]).1 != t.service
            || deletes
                .iter()
                .any(|(id, author, d)| *id == t.post && *author == e.author && *d <= t.basis)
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
    if !ready(&v.chain) {
        return (false, vec![]);
    }
    let mut rows = replay(&v.chain, &v.network, address, &v.me, None)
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
    let b = replay(i, net, addr, me, None).0;
    b.holds
        .into_iter()
        .map(|h| h.order)
        .chain(b.settled)
        .collect()
}
pub(super) fn summary(v: &Vault) -> Value {
    let addr = &v.data.treasury;
    if !ready(&v.chain) {
        return json!({"ready":false,"treasury":addr});
    }
    let (book, r) = replay(&v.chain, &v.network, addr, &v.me, None);
    let (level, global) = price("all", r);
    json!({"ready":true,"treasury":addr,"seats":book.seats,"holds":book.holds,"now":book.now,"depth":depth(&v.network),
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
        let (book, r) = replay(&v.chain, &v.network, &v.data.treasury, &v.me, None);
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
            treasury: v.data.treasury.clone(),
            refund,
            beneficiary,
            marker: w.atomic_marker(&post).map_err(msg)?,
        };
        v.publish(draft("pinlock", &post, &t)?)?
    };
    chain::preview(app, n, g, e)
}
pub(super) fn payment(v: &Vault, id: &str) -> Result<Event, String> {
    let (b, _) = replay(&v.chain, &v.network, &v.data.treasury, &v.me, None);
    let h = b
        .holds
        .iter()
        .find(|h| {
            h.author == v.me
                && h.order == id
                && h.height.saturating_add(depth(&v.network)) <= v.chain.tip + 1
                && h.bill.deadline >= v.chain.tip + 5
        })
        .ok_or(CHANGED)?;
    v.publish(draft("pinpay", id, &h.bill)?)
}
pub(super) fn check_sync(v: &Vault, w: &Wallet) -> Result<(), String> {
    if network(&v.network) != Some(w.network()) || !canonical(w.network(), &v.data.treasury) {
        return Err("Verify the treasury address first".into());
    }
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
    if e.kind == "pinlock" {
        let (b, _) = replay(&v.chain, &v.network, &v.data.treasury, &v.me, Some(e));
        if !b.holds.iter().any(|h| h.order == e.id)
            || terms(e).ok_or(CHANGED)?.basis != basis(v.chain.tip, &v.network)
        {
            return Err(CHANGED.into());
        }
    } else if payment(v, &e.target)?.text != e.text {
        return Err(CHANGED.into());
    }
    Ok(())
}
pub(super) fn bill(e: &Event) -> Result<(Bill, Payment, Option<Payment>), String> {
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
    let Ok((b, service, comp)) = bill(e) else {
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
    use super::*;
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
