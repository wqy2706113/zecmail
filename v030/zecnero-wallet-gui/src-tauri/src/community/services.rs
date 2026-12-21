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
const QUOTE_TTL: u64 = 15 * 60;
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
        if order.valid_until < self.time || order.valid_until > self.time.saturating_add(QUOTE_TTL)
        {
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
    fn commit(&mut self, r: &mut Receipt, included_at: u64) -> Check<()> {
        // The signed expiry defines a 15-minute validity window. A later
        // confirmation must not make a future-dated inclusion valid.
        if r.order.valid_until > included_at.saturating_add(QUOTE_TTL) {
            return Err(STALE);
        }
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
                // A nonce is unique within a signing identity. Another
                // actor cannot consume the rightful actor's replay slot.
                if !seen.insert((order.actor.clone(), order.nonce.clone())) {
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
                    if let Err(reason) = state.commit(&mut r, inclusion_time) {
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
    fn authorize(&self, state: &State, index: usize, order: Order) -> Check<Signed> {
        let actor = self.actors.get(index).ok_or(INVALID)?;
        // The fixture issuer independently binds the reviewed price to its
        // own actor table. Historical replay uses the original attestation.
        if order.actor != public(actor) || LEVELS.get(index) != Some(&order.level) {
            return Err(INVALID);
        }
        state.validate(&order)?;
        let signed = Signed::sign(order, actor, &self.issuer)?;
        signed.id(&public(&self.issuer))?;
        Ok(signed)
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
            valid_until: state.time.checked_add(QUOTE_TTL).ok_or(INVALID)?,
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
                let signed = self.authorize(&state, i, o)?;
                self.queue.push(signed);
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
                    orders.push(self.authorize(&state, i, o)?);
                }
                let confirmed = state.time.checked_add(120).ok_or(INVALID)?;
                self.blocks.push(Block {
                    time: confirmed - 60,
                    orders,
                });
                self.blocks.push(Block {
                    time: confirmed,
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
                    time: state.time.checked_add(seconds).ok_or(INVALID)?,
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

    #[test]
    fn concurrent_direct_pins_and_a_second_board_have_separate_capacity() {
        let mut s = Sandbox::new().unwrap();
        for actor in 0..=SEATS {
            let o = prepare(&mut s, actor, "all", "", "");
            confirm(&mut s, o);
        }
        let first = s.queue[0].order.post.clone();
        let duplicate = || Action::Quote {
            actor: 7,
            area: "all".into(),
            post: first.clone(),
            replace: String::new(),
        };
        assert_eq!(s.run(duplicate()), Err("duplicate"));
        let queued = s.state().unwrap();
        assert!(queued.receipts.iter().all(|r| r.status == "queued"));
        mine(&mut s, 60);
        assert_eq!(s.run(duplicate()), Err("duplicate"));
        let pending = s.state().unwrap();
        assert!(pending.receipts.iter().all(|r| r.status == "pending"));
        assert_eq!((pending.income, pending.compensation), (0, 0));
        mine(&mut s, 60);
        let decided = s.state().unwrap();
        assert_eq!(decided.active("all").count(), SEATS);
        assert_eq!(decided.receipts[SEATS].reason, Some("full"));
        assert_eq!(
            decided.income,
            decided.active("all").map(|r| r.order.service).sum::<u64>()
        );
        s.blocks[0].orders.reverse();
        assert_eq!(s.state().unwrap(), decided);

        let post = &decided.receipts[0].order.post;
        let board = prepare(&mut s, 2, "deep-web", post, "");
        confirm(&mut s, board);
        mine(&mut s, 60);
        mine(&mut s, 60);
        let combined = s.state().unwrap();
        assert_eq!(combined.active("deep-web").count(), 1);
        assert_eq!(combined.active("all").count(), SEATS);
        assert_eq!(combined.income, decided.income + 16_000_000);
        mine(&mut s, PERIOD);
        let expired = s.state().unwrap();
        assert_eq!(expired.active("all").count(), 0);
        assert_eq!(expired.active("deep-web").count(), 0);
        let repeat = prepare(&mut s, 1, "all", post, "");
        assert_eq!(repeat.service, 180_000_000);
        assert!(repeat.compensation.is_none());
    }

    #[test]
    fn discounted_board_bid_reorg_across_exact_cutoff_reverts_both_credits() {
        let mut s = Sandbox::new().unwrap();
        let area = "ghost-files";
        s.run(Action::Fill {
            area: area.into(),
            approved: true,
        })
        .unwrap();
        let initial = s.state().unwrap();
        let old = initial.active(area).find(|r| r.order.level == 10).unwrap();
        let cutoff = old.end - CUTOFF;
        // Advance only the test chain. The second confirmation lands at 5:00 left.
        s.blocks.push(Block {
            time: cutoff - 120,
            orders: vec![],
        });
        let bid = prepare(&mut s, 1, area, "", &old.id);
        let c = bid.compensation.as_ref().unwrap();
        assert_eq!(
            (c.amount, bid.service, bid.fee, bid.total),
            (
                16_000_000,
                18_000_000,
                MOCK_NETWORK,
                34_000_000 + MOCK_NETWORK
            )
        );
        assert_eq!(c.beneficiary, old.order.actor);
        confirm(&mut s, bid);
        mine(&mut s, 60);
        let pending = s.state().unwrap();
        assert!(pending.active(area).any(|r| r.id == old.id));
        assert_eq!((pending.income, pending.compensation), (initial.income, 0));
        mine(&mut s, 60);
        let won = s.state().unwrap();
        let winner = won.receipts.last().unwrap();
        assert_eq!((winner.start, winner.end), (cutoff, cutoff + PERIOD));
        assert_eq!(won.income, initial.income + 18_000_000);
        assert_eq!(won.compensation, 16_000_000);
        let replaced = won.receipts.iter().find(|r| r.id == old.id).unwrap();
        assert_eq!(replaced.replaced_by.as_ref(), Some(&winner.id));
        assert_eq!(
            won.target(area, &unique(), &public(&s.actors[0]), &winner.id),
            Err("protected")
        );
        s.run(Action::Reorg).unwrap();
        assert_eq!(s.state().unwrap(), pending);
        s.blocks.push(Block {
            time: cutoff + 1,
            orders: vec![],
        });
        let late = s.state().unwrap();
        assert_eq!(late.receipts.last().unwrap().reason, Some("closing"));
        assert!(late
            .active(area)
            .any(|r| r.id == old.id && r.replaced_by.is_none()));
        assert_eq!((late.income, late.compensation), (initial.income, 0));
        s.run(Action::Reorg).unwrap();
        mine(&mut s, 60);
        assert_eq!(s.state().unwrap(), won);
    }

    #[test]
    fn issuer_rechecks_level_and_actor_even_for_internally_consistent_prices() {
        let mut s = Sandbox::new().unwrap();
        let state = s.state().unwrap();
        let mut forged = prepare(&mut s, 0, "group", "", "");
        forged.level = 10;
        forged.service = 80_000_000;
        forged.discount = 20;
        forged.total = forged.service + MOCK_NETWORK;
        assert!(state.validate(&forged).is_ok());
        let id = forged.nonce.clone();
        s.quote = Some((0, forged));
        assert_eq!(s.run(Action::Confirm { id, approved: true }), Err(INVALID));
        assert!(s.queue.is_empty() && s.quote.is_none());
        let other = prepare(&mut s, 5, "group", "", "");
        assert_eq!(other.level, LEVELS[0]);
        assert!(s.authorize(&state, 0, other).is_err());
        let injected = json!({"cmd":"confirm","id":unique(),"approved":true,"service":0});
        assert!(serde_json::from_value::<Action>(injected).is_err());
    }

    #[test]
    fn signed_invalid_bid_terms_never_credit_compensation_or_income() {
        let mut s = filled();
        let initial = s.state().unwrap();
        let old = &initial.receipts[0];
        let bid = prepare(&mut s, 2, "all", "", &old.id);
        // These are signed by both fixture keys to exercise settlement rules
        // independently of the earlier envelope and signature checks.
        let mutations: [fn(&mut Order); 9] = [
            |o| o.compensation.as_mut().unwrap().version = 2,
            |o| o.compensation.as_mut().unwrap().beneficiary = o.actor.clone(),
            |o| {
                o.compensation.as_mut().unwrap().amount += 1;
                o.total += 1;
            },
            |o| {
                o.fee -= 1;
                o.total -= 1;
            },
            |o| o.total = u64::MAX,
            |o| o.base -= 1,
            |o| o.duration += 1,
            |o| o.discount += 1,
            |o| o.kind = "pin".into(),
        ];
        for mutate in mutations {
            let mut order = bid.clone();
            order.nonce = unique();
            mutate(&mut order);
            s.queue
                .push(Signed::sign(order, &s.actors[2], &s.issuer).unwrap());
        }
        mine(&mut s, 60);
        mine(&mut s, 60);
        let after = s.state().unwrap();
        assert_eq!(after.receipts.len(), SEATS + mutations.len());
        assert!(after.receipts[SEATS..]
            .iter()
            .all(|r| r.status == "rejected"
                && r.reason == Some(INVALID)
                && r.start == 0
                && r.end == 0));
        assert!(after
            .active("all")
            .any(|r| r.id == old.id && r.replaced_by.is_none()));
        assert_eq!((after.income, after.compensation), (initial.income, 0));
    }

    #[test]
    fn validity_window_covers_inclusion_and_confirmation_and_replay_is_actor_scoped() {
        let mut s = Sandbox::new().unwrap();
        let first = prepare(&mut s, 1, "group", "", "");
        let mut other = prepare(&mut s, 2, "group", "", "");
        other.nonce = first.nonce.clone();
        let signed = Signed::sign(first.clone(), &s.actors[1], &s.issuer).unwrap();
        let copied_nonce = Signed::sign(other, &s.actors[2], &s.issuer).unwrap();
        let mut invalid = signed.clone();
        invalid.signature = "0".repeat(128);
        let issuer = public(&s.issuer);
        let mut chain = [
            Block {
                time: 0,
                orders: vec![invalid],
            },
            Block {
                time: 1,
                orders: vec![copied_nonce, signed.clone()],
            },
            Block {
                time: QUOTE_TTL,
                orders: vec![signed],
            },
            Block {
                time: QUOTE_TTL + 60,
                orders: vec![],
            },
        ];
        let valid = State::replay(&issuer, &chain, &[]).unwrap();
        assert_eq!(valid.receipts.len(), 2);
        assert!(valid
            .receipts
            .iter()
            .all(|r| r.status == "completed" && r.inclusion == 2));
        assert_eq!(valid.income, 170_000_000);
        chain[2].time += 1;
        let expired = State::replay(&issuer, &chain, &[]).unwrap();
        assert_eq!(expired.income, 0);
        assert!(expired.receipts.iter().all(|r| r.reason == Some(STALE)));
        let mut future = first;
        future.valid_until = 2 + QUOTE_TTL;
        chain[1].orders = vec![Signed::sign(future, &s.actors[1], &s.issuer).unwrap()];
        let early = State::replay(&issuer, &chain, &[]).unwrap();
        assert_eq!(early.receipts.len(), 1);
        assert_eq!(early.receipts[0].reason, Some(STALE));
        assert_eq!(early.income, 0);
    }

    #[test]
    fn last_two_blocks_allow_exactly_one_settlement_and_reorg_frees_capacity() {
        let mut s = Sandbox::new().unwrap();
        s.blocks = (1..=MAX_BLOCKS - 2)
            .map(|i| Block {
                time: i as u64 * 60,
                orders: vec![],
            })
            .collect();
        let o = prepare(&mut s, 2, "cypherpunk", "", "");
        confirm(&mut s, o);
        mine(&mut s, 60);
        let attempt = || Action::Quote {
            actor: 1,
            area: "frequency".into(),
            post: String::new(),
            replace: String::new(),
        };
        assert_eq!(s.run(attempt()), Err(LIMIT));
        mine(&mut s, 60);
        let full = s.state().unwrap();
        assert_eq!(full.income, 16_000_000);
        assert_eq!(s.run(Action::Mine { seconds: 60 }), Err(LIMIT));
        assert_eq!(s.state().unwrap(), full);
        s.run(Action::Reorg).unwrap();
        assert_eq!(s.state().unwrap().income, 0);
        s.run(Action::Reorg).unwrap();
        assert!(s.run(attempt()).is_ok());
    }
}
