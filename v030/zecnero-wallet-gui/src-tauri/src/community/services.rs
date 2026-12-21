//! Isolated service protocol exercise. No access to the wallet, persisted
//! community identity, RPC, relay, system clock or any transfer command.
//! A random per-session fixture authority and mock recipients are NOT valid
//! production credentials or addresses. A real chain needs conditional,
//! atomic settlement and an independently verifiable entitlement issuer.
use ring::{
    digest::{digest, SHA256},
    signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use zeroize::Zeroizing;
use zsocial::valid_id;

const DOMAIN: &str = "ZecMail/isolated-services/v1";
const PERIOD: u64 = 6 * 3600;
const CUTOFF: u64 = 300;
const SEATS: usize = 5;
const ZMR: u64 = 100_000_000;
const MOCK_NETWORK: u64 = 20_000;
const MAX_ORDERS: usize = 128;
const MAX_BLOCKS: usize = 512;
const MAX_MESSAGE: usize = 4096;
const LIMIT: &str = "lab_limit";
const INVALID: &str = "invalid_order";
const STALE: &str = "stale";
const LEVELS: [u8; 8] = [1, 7, 10, 7, 10, 1, 8, 11];
type Check<T> = Result<T, &'static str>;

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Action {
    Status,
    Quote {
        actor: usize,
        area: String,
        post: String,
        replace: String,
    },
    Confirm {
        id: String,
        approved: bool,
    },
    Cancel {
        id: String,
    },
    Fill {
        area: String,
        approved: bool,
    },
    Mine {
        seconds: u64,
    },
    Reorg,
    Reset,
}

fn rate(level: u8) -> u64 {
    match level {
        7 => 90,
        10 => 80,
        _ => 100,
    }
}
fn price(area: &str) -> Check<u64> {
    match area {
        "group" => Ok(ZMR),
        "all" => Ok(2 * ZMR),
        "frequency" | "deep-web" | "ghost-files" | "cypherpunk" | "midnight" => Ok(ZMR / 5),
        _ => Err(INVALID),
    }
}
fn key() -> Check<Ed25519KeyPair> {
    let seed = Zeroizing::new(rand::random::<[u8; 32]>());
    zsocial::key(&seed).map_err(|_| INVALID)
}
fn public(k: &Ed25519KeyPair) -> String {
    hex::encode(k.public_key().as_ref())
}
fn unique() -> String {
    hex::encode(rand::random::<[u8; 32]>())
}
fn encode<T: Serialize>(purpose: &str, value: &T) -> Check<Vec<u8>> {
    // Wire order is the declared field order of the versioned structs.
    let bytes = serde_json::to_vec(&(DOMAIN, purpose, value)).map_err(|_| INVALID)?;
    if bytes.len() > MAX_MESSAGE {
        return Err(INVALID);
    }
    Ok(bytes)
}
fn hash(bytes: &[u8]) -> String {
    hex::encode(digest(&SHA256, bytes))
}
fn verify(who: &str, bytes: &[u8], sig: &str) -> Check<()> {
    if !valid_id(who) || sig.len() != 128 || sig.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(INVALID);
    }
    let pk = hex::decode(who).map_err(|_| INVALID)?;
    let signature = hex::decode(sig).map_err(|_| INVALID)?;
    UnparsedPublicKey::new(&ED25519, pk)
        .verify(bytes, &signature)
        .map_err(|_| INVALID)
}

// Compensation is a conditional output of *one* signed order. It cannot
// be submitted separately, discounted, or counted as treasury revenue.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
struct Compensation {
    version: u8,
    replaces: String,
    beneficiary: String,
    amount: u64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
#[derive(PartialEq)]
struct Order {
    version: u8,
    network: String,
    kind: String,
    nonce: String,
    actor: String,
    level: u8,
    area: String,
    post: String,
    treasury: String,
    base: u64,
    discount: u64,
    service: u64,
    compensation: Option<Compensation>,
    fee: u64,
    total: u64,
    duration: u64,
    valid_until: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signed {
    order: Order,
    // The authority attests to the actor and level of exactly one order.
    entitlement: String,
    signature: String,
}
impl Signed {
    fn sign(order: Order, actor: &Ed25519KeyPair, issuer: &Ed25519KeyPair) -> Check<Self> {
        let entitlement = hex::encode(issuer.sign(&encode("entitlement", &order)?));
        let signature = hex::encode(actor.sign(&encode("order", &(&order, &entitlement))?));
        Ok(Self {
            order,
            entitlement,
            signature,
        })
    }
    fn id(&self, trusted: &str) -> Check<String> {
        let o = &self.order;
        if o.version != 1 || o.network != DOMAIN || o.treasury != trusted || !valid_id(&o.nonce) {
            return Err(INVALID);
        }
        let bytes = encode("signed", self)?;
        verify(trusted, &encode("entitlement", o)?, &self.entitlement)?;
        verify(
            &o.actor,
            &encode("order", &(o, &self.entitlement))?,
            &self.signature,
        )?;
        Ok(hash(&bytes))
    }
}

#[derive(Default, Clone)]
struct Block {
    time: u64,
    orders: Vec<Signed>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
struct Receipt {
    id: String,
    order: Order,
    inclusion: usize,
    start: u64,
    end: u64,
    replaced_by: Option<String>,
    status: &'static str,
    reason: Option<&'static str>,
}
#[derive(Default, Debug, PartialEq)]
struct State {
    time: u64,
    receipts: Vec<Receipt>,
    income: u64,
    compensation: u64,
}
impl State {
    fn active<'a>(&'a self, area: &'a str) -> impl Iterator<Item = &'a Receipt> {
        self.receipts
            .iter()
            .filter(move |r| r.order.area == area && r.status == "active")
    }
    fn target(
        &self,
        area: &str,
        post: &str,
        actor: &str,
        replace: &str,
    ) -> Check<Option<Compensation>> {
        if area == "group" {
            return if post.is_empty() && replace.is_empty() {
                Ok(None)
            } else {
                Err(INVALID)
            };
        }
        if !valid_id(post) {
            return Err(INVALID);
        }
        if self.active(area).any(|r| r.order.post == post) {
            return Err("duplicate");
        }
        if self.active(area).count() < SEATS {
            return if replace.is_empty() {
                Ok(None)
            } else {
                Err(STALE)
            };
        }
        if replace.is_empty() {
            return Err("full");
        }
        let r = self.active(area).find(|r| r.id == replace).ok_or(STALE)?;
        if r.order.actor == actor {
            return Err("own");
        }
        if r.order.compensation.is_some() {
            return Err("protected");
        }
        if r.end.saturating_sub(self.time) < CUTOFF {
            return Err("closing");
        }
        Ok(Some(Compensation {
            version: 1,
            replaces: r.id.clone(),
            beneficiary: r.order.actor.clone(),
            amount: r.order.service,
        }))
    }
    fn validate(&self, order: &Order) -> Check<()> {
        if order.valid_until < self.time || order.valid_until > self.time.saturating_add(900) {
            return Err(STALE);
        }
        let base = price(&order.area)?;
        let service = base * rate(order.level) / 100;
        let replace = order
            .compensation
            .as_ref()
            .map_or("", |c| c.replaces.as_str());
        let comp = self.target(&order.area, &order.post, &order.actor, replace)?;
        let kind = if order.area == "group" {
            "group_create"
        } else if comp.is_some() {
            "bid"
        } else {
            "pin"
        };
        if order.kind != kind
            || order.base != base
            || order.service != service
            || order.discount != 100 - rate(order.level)
            || order.fee != MOCK_NETWORK
            || order.total != service + MOCK_NETWORK + comp.as_ref().map_or(0, |c| c.amount)
            || order.compensation != comp
            || order.duration != if kind == "group_create" { 0 } else { PERIOD }
        {
            return Err(INVALID);
        }
        Ok(())
    }
    fn commit(&mut self, r: &mut Receipt) -> Check<()> {
        self.validate(&r.order)?;
        let end = self.time.checked_add(r.order.duration).ok_or(INVALID)?;
        if let Some(c) = &r.order.compensation {
            let old = self
                .receipts
                .iter_mut()
                .find(|old| old.id == c.replaces)
                .ok_or(STALE)?;
            old.replaced_by = Some(r.id.clone());
            old.status = "replaced";
            self.compensation += c.amount;
        }
        self.income += r.order.service;
        r.start = self.time;
        r.end = end;
        r.status = if r.order.area == "group" {
            "completed"
        } else {
            "active"
        };
        Ok(())
    }
    // Reconstruct from canonical blocks. A block counts as the first
    // confirmation. Only its successor can activate an order. Concurrent
    // claims in one block are ordered by authenticated ID, never arrival.
    fn replay(trusted: &str, blocks: &[Block], queue: &[Signed]) -> Check<Self> {
        if blocks.len() > MAX_BLOCKS
            || blocks.iter().map(|b| b.orders.len()).sum::<usize>() + queue.len() > MAX_ORDERS
        {
            return Err(LIMIT);
        }
        let mut state = Self::default();
        let mut seen = BTreeSet::new();
        for (i, (orders, inclusion_time)) in blocks
            .iter()
            .map(|b| (b.orders.as_slice(), b.time))
            .chain(std::iter::once((
                queue,
                blocks.last().map_or(0, |b| b.time),
            )))
            .enumerate()
        {
            let confirmed = blocks.get(i + 1);
            let time = confirmed.map_or(inclusion_time, |b| b.time);
            if time < inclusion_time || time < state.time {
                return Err(INVALID);
            }
            state.time = time;
            for r in &mut state.receipts {
                if r.status == "active" && r.end <= time {
                    r.status = "expired";
                }
            }
            let mut sorted = BTreeMap::new();
            for entry in orders {
                // Ignore unauthenticated bytes before they can reserve IDs.
                if let Ok(id) = entry.id(trusted) {
                    sorted.insert(id, &entry.order);
                }
            }
            for (id, order) in sorted {
                if !seen.insert(order.nonce.clone()) {
                    continue;
                }
                let mut r = Receipt {
                    id,
                    order: order.clone(),
                    inclusion: i + 1,
                    start: 0,
                    end: 0,
                    replaced_by: None,
                    reason: None,
                    status: if i == blocks.len() {
                        "queued"
                    } else {
                        "pending"
                    },
                };
                if confirmed.is_some() {
                    if let Err(reason) = state.commit(&mut r) {
                        r.status = "rejected";
                        r.reason = Some(reason);
                    }
                }
                state.receipts.push(r);
            }
        }
        Ok(state)
    }
}

#[derive(Default)]
pub(super) struct Lab {
    generation: u128,
    sandbox: Option<Sandbox>,
}
impl Lab {
    pub(super) fn run(&mut self, generation: u128, action: Action) -> Result<Value, String> {
        if self.generation != generation
            || self.sandbox.is_none()
            || matches!(&action, Action::Reset)
        {
            self.sandbox = Some(Sandbox::new()?);
            self.generation = generation;
        }
        self.sandbox
            .as_mut()
            .ok_or(INVALID)?
            .run(action)
            .map_err(str::to_owned)
    }
}

struct Sandbox {
    issuer: Ed25519KeyPair,
    actors: Vec<Ed25519KeyPair>,
    blocks: Vec<Block>,
    queue: Vec<Signed>,
    quote: Option<(usize, Order)>,
}
impl Sandbox {
    fn new() -> Check<Self> {
        Ok(Self {
            issuer: key()?,
            actors: LEVELS.iter().map(|_| key()).collect::<Check<_>>()?,
            blocks: vec![],
            queue: vec![],
            quote: None,
        })
    }
    fn state(&self) -> Check<State> {
        State::replay(&public(&self.issuer), &self.blocks, &self.queue)
    }
    fn quote(
        &self,
        state: &State,
        i: usize,
        area: String,
        mut post: String,
        replace: &str,
    ) -> Check<Order> {
        if state.receipts.len() >= MAX_ORDERS || self.blocks.len() + 2 > MAX_BLOCKS {
            return Err(LIMIT);
        }
        let actor = public(self.actors.get(i).ok_or(INVALID)?);
        let base = price(&area)?;
        if post.is_empty() && area != "group" {
            post = unique();
        }
        let comp = state.target(&area, &post, &actor, replace)?;
        if state.receipts.iter().any(|r| {
            matches!(r.status, "queued" | "pending")
                && r.order.area == area
                && ((!post.is_empty() && post == r.order.post)
                    || (r.order.actor == actor
                        && (area == "group"
                            || (!replace.is_empty()
                                && r.order
                                    .compensation
                                    .as_ref()
                                    .is_some_and(|c| c.replaces == replace)))))
        }) {
            return Err("duplicate");
        }
        let level = LEVELS[i];
        let service = base * rate(level) / 100;
        let total = service + MOCK_NETWORK + comp.as_ref().map_or(0, |c| c.amount);
        let group = area == "group";
        let kind = if group {
            "group_create"
        } else if comp.is_some() {
            "bid"
        } else {
            "pin"
        };
        Ok(Order {
            version: 1,
            network: DOMAIN.into(),
            kind: kind.into(),
            nonce: unique(),
            actor,
            level,
            area,
            post,
            treasury: public(&self.issuer),
            base,
            discount: 100 - rate(level),
            service,
            compensation: comp,
            fee: MOCK_NETWORK,
            total,
            duration: if group { 0 } else { PERIOD },
            valid_until: state.time + 900,
        })
    }
    fn run(&mut self, action: Action) -> Check<Value> {
        let state = self.state()?;
        let mut quote = None;
        match action {
            Action::Status | Action::Reset => (),
            Action::Quote {
                actor,
                area,
                post,
                replace,
            } => {
                self.quote = None;
                let o = self.quote(&state, actor, area, post, &replace)?;
                quote = Some(o.clone());
                self.quote = Some((actor, o));
            }
            Action::Confirm { id, approved } => {
                if !self.quote.as_ref().is_some_and(|(_, o)| o.nonce == id) {
                    return Err(STALE);
                }
                let (i, o) = self.quote.take().ok_or(STALE)?;
                if !approved {
                    return Err("approval");
                }
                state.validate(&o)?;
                self.queue
                    .push(Signed::sign(o, &self.actors[i], &self.issuer)?);
            }
            Action::Cancel { id } => {
                if self.quote.as_ref().is_some_and(|(_, o)| o.nonce == id) {
                    self.quote = None;
                }
            }
            Action::Fill { area, approved } => {
                if !approved
                    || area == "group"
                    || state.active(&area).next().is_some()
                    || state
                        .receipts
                        .iter()
                        .any(|r| matches!(r.status, "pending" | "queued"))
                {
                    return Err(STALE);
                }
                if state.receipts.len() + SEATS > MAX_ORDERS {
                    return Err(LIMIT);
                }
                let mut orders = Vec::new();
                for i in 3..8 {
                    let o = self.quote(&state, i, area.clone(), String::new(), "")?;
                    orders.push(Signed::sign(o, &self.actors[i], &self.issuer)?);
                }
                self.blocks.push(Block {
                    time: state.time + 60,
                    orders,
                });
                self.blocks.push(Block {
                    time: state.time + 120,
                    orders: vec![],
                });
                self.quote = None;
            }
            Action::Mine { seconds } => {
                if !matches!(seconds, 60 | 3600 | PERIOD) {
                    return Err(INVALID);
                }
                if self.blocks.len() >= MAX_BLOCKS {
                    return Err(LIMIT);
                }
                self.blocks.push(Block {
                    time: state.time + seconds,
                    orders: std::mem::take(&mut self.queue),
                });
                self.quote = None;
            }
            Action::Reorg => {
                self.blocks.pop().ok_or(STALE)?;
                self.queue.clear();
                self.quote = None;
            }
        }
        let s = self.state()?;
        let actors = self
            .actors
            .iter()
            .enumerate()
            .map(|(i, k)| json!({"id":public(k),"level":LEVELS[i]}))
            .collect::<Vec<_>>();
        Ok(
            json!({"network":DOMAIN, "treasury":public(&self.issuer), "income":s.income, "outflow":0,
            "compensation":s.compensation,"height":self.blocks.len(), "time":s.time, "actors":actors,
            "seats":SEATS,"cutoff":CUTOFF,"confirmations":2, "records":s.receipts, "quote":quote}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn filled() -> Sandbox {
        let mut s = Sandbox::new().unwrap();
        s.run(Action::Fill {
            area: "all".into(),
            approved: true,
        })
        .unwrap();
        s
    }
    fn prepare(s: &mut Sandbox, actor: usize, area: &str, post: &str, replace: &str) -> Order {
        let value = s
            .run(Action::Quote {
                actor,
                area: area.into(),
                post: post.into(),
                replace: replace.into(),
            })
            .unwrap();
        serde_json::from_value(value["quote"].clone()).unwrap()
    }
    fn confirm(s: &mut Sandbox, o: Order) {
        s.run(Action::Confirm {
            id: o.nonce,
            approved: true,
        })
        .unwrap();
    }
    fn mine(s: &mut Sandbox, seconds: u64) {
        s.run(Action::Mine { seconds }).unwrap();
    }
    #[test]
    fn exact_service_price_is_the_only_discounted_component() {
        let mut s = Sandbox::new().unwrap();
        for (i, level) in LEVELS.iter().enumerate() {
            for (area, base) in [("all", 2 * ZMR), ("midnight", ZMR / 5), ("group", ZMR)] {
                let o = prepare(&mut s, i, area, "", "");
                let net = match level {
                    7 => base * 9 / 10,
                    10 => base * 8 / 10,
                    _ => base,
                };
                assert_eq!(
                    (o.base, o.service, o.total, o.fee),
                    (base, net, net + MOCK_NETWORK, MOCK_NETWORK)
                );
            }
        }
        for level in 0..=255 {
            if level != 7 && level != 10 {
                assert_eq!(rate(level), 100);
            }
        }
        let group = prepare(&mut s, 2, "group", "", "");
        confirm(&mut s, group);
        mine(&mut s, 60);
        mine(&mut s, 60);
        let state = s.state().unwrap();
        assert_eq!(state.income, 80_000_000);
        assert_eq!(state.receipts[0].status, "completed");
        assert_eq!(state.active("group").count(), 0);
    }
    #[test]
    fn five_seats_compensation_and_independent_areas() {
        let mut s = filled();
        let state = s.state().unwrap();
        assert_eq!(state.active("all").count(), 5);
        let old = state.active("all").find(|r| r.order.level == 7).unwrap();
        let actor = public(&s.actors[2]);
        let post = unique();
        assert_eq!(state.target("all", &post, &actor, ""), Err("full"));
        assert_eq!(
            state.target("all", &old.order.post, &actor, &old.id),
            Err("duplicate")
        );
        assert_eq!(
            state.target("all", &post, &old.order.actor, &old.id),
            Err("own")
        );
        assert_eq!(
            state.target("midnight", &old.order.post, &actor, ""),
            Ok(None)
        );
        let bid = prepare(&mut s, 2, "all", &post, &old.id);
        assert_eq!(bid.compensation.as_ref().unwrap().amount, 180_000_000);
        assert_eq!(
            bid.compensation.as_ref().unwrap().beneficiary,
            old.order.actor
        );
        assert_eq!(bid.total, 340_000_000 + MOCK_NETWORK);
        confirm(&mut s, bid);
        mine(&mut s, 60);
        assert_eq!(s.state().unwrap().income, state.income);
        mine(&mut s, 60);
        let next = s.state().unwrap();
        assert_eq!(next.active("all").count(), 5);
        let winner = next.active("all").find(|r| r.order.post == post).unwrap();
        assert_eq!(winner.end, next.time + PERIOD);
        assert_eq!(next.compensation, 180_000_000);
        assert_eq!(next.income, state.income + 160_000_000);
        assert_eq!(
            next.target("all", &unique(), &old.order.actor, &winner.id),
            Err("protected")
        );
        assert_eq!(next.target("all", &unique(), &actor, &old.id), Err(STALE));
        mine(&mut s, PERIOD);
        assert_eq!(s.state().unwrap().active("all").count(), 0);
        s.run(Action::Reorg).unwrap();
        assert_eq!(s.state().unwrap(), next);
        s.run(Action::Reorg).unwrap();
        let rolled = s.state().unwrap();
        assert_eq!((rolled.income, rolled.compensation), (state.income, 0));
        assert_eq!(rolled.receipts.last().unwrap().status, "pending");
        assert!(rolled.active("all").any(|r| r.id == old.id));
    }
    #[test]
    fn competing_bids_rebuild_in_stable_order_without_double_debit() {
        let mut s = filled();
        let initial = s.state().unwrap();
        let first = &initial.receipts[0].id;
        for i in 0..2 {
            let o = prepare(&mut s, i, "all", "", first);
            confirm(&mut s, o);
        }
        s.queue.push(s.queue[0].clone());
        mine(&mut s, 60);
        mine(&mut s, 60);
        let final_state = s.state().unwrap();
        assert_eq!(final_state.receipts.len(), 7);
        assert_eq!(final_state.receipts[6].status, "rejected");
        assert_eq!(final_state.receipts[5].status, "active");
        assert_eq!(final_state.compensation, initial.receipts[0].order.service);
        assert_eq!(
            final_state.income,
            initial.income + final_state.receipts[5].order.service
        );
        s.blocks[2].orders.reverse();
        assert_eq!(final_state, s.state().unwrap());
    }
    #[test]
    fn permission_staleness_cutoff_and_expiry() {
        let mut s = filled();
        let mut state = s.state().unwrap();
        let old = state.receipts[0].clone();
        let actor = public(&s.actors[0]);
        state.time = old.end - CUTOFF;
        assert!(state.target("all", &unique(), &actor, &old.id).is_ok());
        state.time += 1;
        assert_eq!(
            state.target("all", &unique(), &actor, &old.id),
            Err("closing")
        );
        let o = prepare(&mut s, 0, "all", "", &old.id);
        let id = o.nonce.clone();
        assert_eq!(
            s.run(Action::Confirm {
                id: id.clone(),
                approved: false
            }),
            Err("approval")
        );
        assert!(s.queue.is_empty());
        assert_eq!(s.run(Action::Confirm { id, approved: true }), Err(STALE));
        let canceled = prepare(&mut s, 0, "all", "", &old.id);
        s.run(Action::Cancel {
            id: canceled.nonce.clone(),
        })
        .unwrap();
        assert_eq!(
            s.run(Action::Confirm {
                id: canceled.nonce,
                approved: true
            }),
            Err(STALE)
        );
        let o = prepare(&mut s, 0, "all", "", &old.id);
        let id = o.nonce.clone();
        confirm(&mut s, o);
        assert_eq!(s.run(Action::Confirm { id, approved: true }), Err(STALE));
        mine(&mut s, 60);
        mine(&mut s, 3600);
        let after = s.state().unwrap();
        assert_eq!(after.receipts.last().unwrap().reason, Some(STALE));
        assert_eq!(after.compensation, 0);
        assert_eq!(after.income, state.income);
        let new = prepare(&mut s, 0, "midnight", "", "");
        mine(&mut s, 60);
        assert_eq!(
            s.run(Action::Confirm {
                id: new.nonce,
                approved: true
            }),
            Err(STALE)
        );
    }
    #[test]
    fn reject_forged_proofs_wrong_network_and_underpayment() {
        let mut s = filled();
        let initial = s.state().unwrap();
        let o = prepare(&mut s, 0, "all", "", &initial.receipts[0].id);
        let mut signed = Signed::sign(o.clone(), &s.actors[0], &s.issuer).unwrap();
        signed.order.level = 10;
        signed.signature = hex::encode(
            s.actors[0].sign(&encode("order", &(&signed.order, &signed.entitlement)).unwrap()),
        );
        assert!(signed.id(&public(&s.issuer)).is_err());
        for changed in [
            "wrong_network",
            "wrong_version",
            "wrong_actor",
            "wrong_issuer",
            "oversized",
            "forged_proof",
        ] {
            let mut order = o.clone();
            let mut issuer = &s.issuer;
            let mut actor = &s.actors[0];
            match changed {
                "wrong_network" => order.network = "mainnet".into(),
                "wrong_version" => order.version = 2,
                "wrong_actor" => actor = &s.actors[1],
                "wrong_issuer" => issuer = &s.actors[1],
                "oversized" => order.post = "a".repeat(MAX_MESSAGE),
                _ => (),
            }
            let result = Signed::sign(order, actor, issuer).and_then(|mut p| {
                if changed == "forged_proof" {
                    p.entitlement = "0".repeat(128);
                }
                p.id(&public(&s.issuer))
            });
            assert!(result.is_err());
        }
        let mut under = o;
        under.compensation.as_mut().unwrap().amount -= 1;
        under.total -= 1;
        s.queue
            .push(Signed::sign(under, &s.actors[0], &s.issuer).unwrap());
        mine(&mut s, 60);
        mine(&mut s, 60);
        let next = s.state().unwrap();
        assert_eq!(next.receipts.last().unwrap().reason, Some(INVALID));
        assert_eq!((next.income, next.compensation), (initial.income, 0));
        let invalid =
            json!({"cmd":"quote","area":"all","actor":0,"post":"","replace":"","level":10});
        assert!(serde_json::from_value::<Action>(invalid).is_err());
    }
    #[test]
    fn session_change_and_invalid_clock_fail_closed() {
        let mut s = filled();
        s.blocks[1].time = 1;
        assert_eq!(s.state(), Err(INVALID));
        let mut lab = Lab::default();
        let one = lab
            .run(
                1,
                Action::Fill {
                    area: "all".into(),
                    approved: true,
                },
            )
            .unwrap();
        let two = lab.run(2, Action::Status).unwrap();
        assert_ne!(one["treasury"], two["treasury"]);
        assert_eq!(two["income"], 0);
        assert_eq!(two["records"], json!([]));
    }
}
