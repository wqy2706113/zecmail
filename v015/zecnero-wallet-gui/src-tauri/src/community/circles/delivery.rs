//! A separate per-dialog capability permits delivery to exactly one origin.
//! Queue entries are already encrypted. MLS state, decrypted frames, joining
//! cards, pending invitation secrets and exporter keys never enter HTTP code.
use super::*;
#[cfg(test)]
mod tests;
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload as AeadPayload},
    XChaCha20Poly1305, XNonce,
};
use std::{
    collections::VecDeque,
    io::Read,
    time::{Duration, Instant},
};

const FRAME: usize = 350_000;
const BATCH: usize = 16;
const DISABLED: &str = "Private delivery requires consent";
const RETRY: &str = "Private relay unavailable, queued packets retained";

struct Permission {
    token: Zeroizing<String>,
    generation: u128,
    origin: String,
    network: String,
    dialog: Option<Zeroizing<String>>,
}
#[derive(Default)]
pub(in super::super) struct Grant(Mutex<Option<Permission>>);
impl Grant {
    pub(in super::super) fn issue(
        &self,
        generation: u128,
        net: &str,
        dialog: Option<&str>,
        origin: String,
    ) -> String {
        let token = fresh();
        *super::super::lock(&self.0) = Some(Permission {
            token: Zeroizing::new(token.clone()),
            generation,
            origin,
            network: net.into(),
            dialog: dialog.map(|s| Zeroizing::new(s.to_owned())),
        });
        token
    }
    pub(in super::super) fn check(
        &self,
        generation: u128,
        net: &str,
        dialog: Option<&str>,
        token: &str,
    ) -> R<String> {
        let guard = super::super::lock(&self.0);
        guard
            .as_ref()
            .filter(|p| {
                p.generation == generation
                    && p.network == net
                    && p.token.as_str() == token
                    && p.dialog.as_ref().map(|v| v.as_str()) == dialog
            })
            .map(|p| p.origin.clone())
            .ok_or_else(|| DISABLED.into())
    }
    pub(in super::super) fn revoke(&self, token: Option<&str>) {
        let mut g = super::super::lock(&self.0);
        if token.is_none()
            || g.as_ref().is_some_and(|p| {
                Some(p.token.as_str()) == token
                    || p.dialog.as_ref().is_some_and(|d| Some(d.as_str()) == token)
            })
        {
            g.take();
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Outbound {
    topic: String,
    body: String,
    end: bool,
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct State {
    origin: String,
    pending: VecDeque<Outbound>,
    after: BTreeMap<String, usize>,
    recent: VecDeque<String>,
    next: usize,
    stale: usize,
    rejected: usize,
}
impl State {
    pub(super) fn check(&self, origin: &str) -> R<()> {
        require(!self.origin.is_empty() && self.origin == origin)
    }
    pub(super) fn summary(&self) -> Value {
        json!({"origin":self.origin,"pending":self.pending.len(),"stale":self.stale,"rejected":self.rejected})
    }
    pub(super) fn remember(&mut self, id: String) {
        if self.recent.len() >= 4096 {
            self.recent.pop_front();
        }
        self.recent.push_back(id);
    }
    pub(super) fn retire(&mut self, topic: &str) {
        let before = self.pending.len();
        self.pending.retain(|e| e.topic != topic || e.end);
        self.stale = self.stale.saturating_add(before - self.pending.len());
    }
    pub(super) fn enqueue(&mut self, dest: Mailbox, end: bool, packet: &str) -> R<()> {
        require(!self.origin.is_empty() && !packet.is_empty())?;
        let body = dest.seal(packet)?;
        if self.pending.len() >= 256
            || self.pending.iter().map(|m| m.body.len()).sum::<usize>() + body.len()
                > 8 * 1024 * 1024
        {
            return Err(LIMIT.into());
        }
        self.pending.push_back(Outbound {
            topic: dest.topic,
            body,
            end,
        });
        Ok(())
    }
}

fn load(v: &Vault) -> R<Store> {
    let raw = v.circle_state()?.ok_or(DISABLED)?;
    decode(&raw)
}
pub(in super::super) fn configure(v: &Vault, origin: &str, approval: bool, ack: bool) -> R<String> {
    require(approval && zsocial::valid_network(&v.network) && ack == (v.network == "mainnet"))?;
    let base = super::super::sync::origin(origin)?;
    let mut s = load(v)?;
    if s.delivery.origin != base {
        // No queued ciphertext is ever silently forwarded to another server.
        require(s.delivery.pending.is_empty())?;
        s.delivery.origin = base.clone();
        s.delivery.after.clear();
        s.delivery.next = 0;
        v.save_circles(&Zeroizing::new(encode(&s)?))?;
    }
    Ok(base)
}

enum Purpose {
    Epoch(String),
    Welcome(String),
    Answer(String),
}
pub(super) struct Mailbox {
    key: Zeroizing<[u8; 32]>,
    pub(super) topic: String,
    purpose: Purpose,
}
impl Mailbox {
    fn new(key: Zeroizing<[u8; 32]>, purpose: Purpose) -> Self {
        let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
        hash.update(b"ZecMail/ZME1/route\0");
        hash.update(&*key);
        Self {
            key,
            topic: hex::encode(hash.finish()),
            purpose,
        }
    }
    pub(super) fn epoch(g: &MlsGroup, p: &Provider, net: &str) -> R<Self> {
        let bytes = Zeroizing::new(
            g.export_secret(p.crypto(), "ZecMail/ZME1/epoch", net.as_bytes(), 32)
                .map_err(|_| FAIL)?,
        );
        let mut key = Zeroizing::new([0; 32]);
        key.copy_from_slice(&bytes);
        Ok(Self::new(key, Purpose::Epoch(group_id(g))))
    }
    // The Offer ID is fresh 256-bit randomness known to the endpoints of
    // the HPKE invitation. It never appears in a URL, an ACK or an event.
    fn invite(token: &str, net: &str, stage: &str, purpose: Purpose) -> R<Self> {
        require(id(token))?;
        let secret = Zeroizing::new(hex::decode(token).map_err(|_| BAD)?);
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &secret);
        let tag = ring::hmac::sign(&key, format!("ZecMail/ZME1/{net}/{stage}").as_bytes());
        let mut bytes = Zeroizing::new([0; 32]);
        bytes.copy_from_slice(tag.as_ref());
        Ok(Self::new(bytes, purpose))
    }
    pub(super) fn welcome(group: &str, token: &str, net: &str) -> R<Self> {
        Self::invite(token, net, "welcome", Purpose::Welcome(group.into()))
    }
    pub(super) fn answer(token: &str, net: &str) -> R<Self> {
        Self::invite(token, net, "answer", Purpose::Answer(token.into()))
    }
    fn seal(&self, packet: &str) -> R<String> {
        let nonce = rand::random::<[u8; 24]>();
        let mut wire = nonce.to_vec();
        let cipher = XChaCha20Poly1305::new((&*self.key).into());
        wire.extend(
            cipher
                .encrypt(
                    XNonce::from_slice(&nonce),
                    AeadPayload {
                        msg: packet.as_bytes(),
                        aad: self.topic.as_bytes(),
                    },
                )
                .map_err(|_| FAIL)?,
        );
        let body = format!("ZME1.{}", B64.encode(wire));
        require(body.len() <= FRAME)?;
        Ok(body)
    }
    fn open(&self, body: &str) -> R<String> {
        require(body.len() <= FRAME)?;
        let wire = un64(body.strip_prefix("ZME1.").ok_or(BAD)?)?;
        require(wire.len() > 40)?;
        let cipher = XChaCha20Poly1305::new((&*self.key).into());
        let clear = cipher
            .decrypt(
                XNonce::from_slice(&wire[..24]),
                AeadPayload {
                    msg: &wire[24..],
                    aad: self.topic.as_bytes(),
                },
            )
            .map_err(|_| BAD)?;
        let packet = String::from_utf8(clear).map_err(|_| BAD)?;
        // No generic import via the relay. Each mailbox has one purpose.
        match (&self.purpose, unpack::<Packet>(&packet, CAP)?) {
            (Purpose::Epoch(k), Packet::Mls { group, .. }) if k == &group => {}
            (Purpose::Welcome(k), Packet::Mls { group, welcome, .. })
                if k == &group && !welcome.is_empty() => {}
            (Purpose::Answer(_), Packet::Private { .. }) => {}
            _ => return Err(BAD.into()),
        }
        Ok(packet)
    }
}

fn incoming(s: &mut Store, net: &str, now: u64) -> R<Vec<Mailbox>> {
    let c = Client::open(s, net, now)?;
    let mut boxes = vec![];
    for k in c.s.groups.keys() {
        boxes.push(Mailbox::epoch(&c.group(k)?, &c.p, net)?);
    }
    for a in c.s.accepted.values().filter(|a| a.expires > now) {
        boxes.push(Mailbox::welcome(&a.group, &a.id, net)?);
    }
    for p in c.s.pending.values().filter(|p| p.expires > now) {
        boxes.push(Mailbox::answer(&p.id, net)?);
    }
    Ok(boxes)
}

fn read(r: ureq::Response, limit: usize) -> R<String> {
    let mut body = String::new();
    r.into_reader()
        .take(limit as u64 + 1)
        .read_to_string(&mut body)
        .map_err(|_| RETRY)?;
    require(body.len() <= limit)?;
    Ok(body)
}
fn page(agent: &ureq::Agent, url: &str, limited: &mut bool) -> R<Vec<String>> {
    let response = match agent.get(url).set("Cache-Control", "no-store").call() {
        Ok(r) if r.status() == 200 => r,
        Err(ureq::Error::Status(429, _)) => {
            *limited = true;
            return Err(RETRY.into());
        }
        _ => return Err(RETRY.into()),
    };
    let frames: Vec<String> =
        serde_json::from_str(&read(response, 2 * FRAME + 128)?).map_err(|_| BAD)?;
    require(frames.len() <= BATCH && frames.iter().all(|f| f.len() <= FRAME))?;
    Ok(frames)
}
struct Subscription {
    topic: String,
    after: usize,
    events: Vec<String>,
}
pub(in super::super) struct Round {
    origin: String,
    net: String,
    push: Vec<Outbound>,
    pull: Vec<Subscription>,
    ack: Vec<bool>,
    fetched: usize,
    failed: bool,
    limited: bool,
    closed: Option<String>,
}
impl Round {
    pub(in super::super) fn plan(v: &Vault, origin: String) -> R<Self> {
        let mut s = load(v)?;
        s.delivery.check(&origin)?;
        let all = incoming(&mut s, &v.network, zsocial::now())?;
        let start = s.delivery.next % all.len().max(1);
        let pull = all
            .iter()
            .cycle()
            .skip(start)
            .take(all.len().min(BATCH))
            .map(|m| Subscription {
                topic: m.topic.clone(),
                after: *s.delivery.after.get(&m.topic).unwrap_or(&0),
                events: Vec::new(),
            })
            .collect();
        Ok(Self {
            origin,
            net: v.network.clone(),
            push: s.delivery.pending.iter().take(BATCH).cloned().collect(),
            pull,
            ack: vec![],
            fetched: 0,
            failed: false,
            limited: false,
            closed: None,
        })
    }

    // Only opaque route digests and authenticated ciphertext are kept while
    // the vault lock is released. No redirects, browser origins or proxies.
    pub(in super::super) fn exchange(&mut self, active: impl Fn() -> bool) {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .try_proxy_from_env(false)
            .timeout_connect(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .build();
        let prefix = format!("{}/zmc/v1/{}", self.origin, self.net);
        let deadline = Instant::now() + Duration::from_secs(8);
        let ready = || active() && Instant::now() < deadline;
        for entry in &self.push {
            if !ready() {
                break;
            }
            let command = if entry.end { "end" } else { "append" };
            let r = agent
                .post(&format!("{prefix}/{}/{command}", entry.topic))
                .set("Content-Type", "application/octet-stream")
                .send_bytes(entry.body.as_bytes());
            let reply = match r {
                Ok(r) if r.status() == 201 => r,
                Err(ureq::Error::Status(409, r)) => r,
                // A relay cannot revoke membership or remove queued messages.
                // Wait for a verified owner commit or keep retrying.
                Err(ureq::Error::Status(410, _)) if !entry.end => {
                    self.closed = Some(entry.topic.clone());
                    break;
                }
                Err(ureq::Error::Status(429, _)) => {
                    self.limited = true;
                    self.failed = true;
                    return;
                }
                _ => {
                    self.failed = true;
                    break;
                }
            };
            let index = read(reply, 8)
                .ok()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|i| *i < 64_000);
            let Some(index) = index else {
                self.failed = true;
                break;
            };
            if !ready() {
                break;
            }
            let result = page(
                &agent,
                &format!("{prefix}/{}/{index}", entry.topic),
                &mut self.limited,
            );
            if !result.is_ok_and(|p| p.first() == Some(&entry.body)) {
                self.failed = true;
                break;
            }
            self.ack.push(true);
        }
        let mut budget = BATCH;
        for sub in &mut self.pull {
            if self.limited || !ready() || budget == 0 {
                break;
            }
            let result = page(
                &agent,
                &format!("{prefix}/{}/{}", sub.topic, sub.after),
                &mut self.limited,
            );
            self.fetched += 1;
            match result {
                Ok(mut events) => {
                    events.truncate(budget);
                    budget -= events.len();
                    sub.events = events
                }
                Err(_) => {
                    self.failed = true;
                    break;
                }
            }
        }
    }

    pub(in super::super) fn merge(self, v: &Vault, active: impl Fn() -> bool) -> R<Value> {
        require(active() && v.network == self.net)?;
        let mut s = load(v)?;
        s.delivery.check(&self.origin)?;
        let now = zsocial::now();
        let mut changed = false;
        for sent in self.push.iter().take(self.ack.len()) {
            let Some(front) = s.delivery.pending.front() else {
                break;
            };
            require(front.topic == sent.topic && front.body == sent.body)?;
            s.delivery.pending.pop_front();
            changed = true;
        }
        let current = incoming(&mut s, &self.net, now)?;
        let mut received = 0;
        let mut next = false;
        let mut blocked = false;
        for sub in &self.pull {
            if sub.events.is_empty() {
                continue;
            }
            let Some(mailbox) = current.iter().find(|m| m.topic == sub.topic) else {
                continue;
            };
            let mut pos = *s.delivery.after.get(&sub.topic).unwrap_or(&0);
            if pos != sub.after {
                continue;
            }
            for wire in &sub.events {
                require(active())?;
                let packet = mailbox.open(wire);
                if let Ok(packet) = packet {
                    let hash = output_hash(&packet);
                    if !s.delivery.recent.contains(&hash) {
                        // A failed import must not consume an MLS secret or advance
                        // a membership transition. Always mutate a disposable copy.
                        let mut trial: Store = decode(&Zeroizing::new(encode(&s)?))?;
                        let result = process(
                            &mut trial,
                            &self.net,
                            now,
                            Action::Import {
                                packet,
                                approve_request: false,
                            },
                            true,
                        );
                        match result {
                            Ok(_) => {
                                if let Purpose::Answer(expected) = &mailbox.purpose {
                                    require(
                                        s.pending.contains_key(expected)
                                            && !trial.pending.contains_key(expected),
                                    )?;
                                }
                                s = trial;
                                received += 1;
                            }
                            Err(e) if e == LIMIT => {
                                // Leave a full queue/history recoverable. Succeeding
                                // pushes or explicit intervention can free space.
                                blocked = true;
                                break;
                            }
                            Err(_) => {
                                // An authenticated but unusable MLS packet may be a
                                // missing predecessor. Do not leapfrog it or accept
                                // a later update. Manual import can repair the gap.
                                blocked = true;
                                break;
                            }
                        }
                    }
                } else {
                    // Anyone learning a mailbox URL can post noise. Never let
                    // unauthenticated data stall later genuine messages.
                    s.delivery.rejected = s.delivery.rejected.saturating_add(1);
                }
                pos += 1;
                s.delivery.after.insert(sub.topic.clone(), pos);
                changed = true;
            }
            next |= sub.events.len() == BATCH;
        }
        let still = incoming(&mut s, &self.net, now)?;
        s.delivery
            .after
            .retain(|topic, _| still.iter().any(|m| &m.topic == topic));
        if !still.is_empty() && self.fetched > 0 {
            let n = s.delivery.next.wrapping_add(self.fetched) % still.len();
            changed |= n != s.delivery.next;
            s.delivery.next = n;
        }
        let summary = s.delivery.summary();
        let failed = self.failed
            || self
                .closed
                .is_some_and(|topic| s.delivery.pending.iter().any(|p| p.topic == topic));
        let more = next || received > 0 || !s.delivery.pending.is_empty();
        let view = if received > 0 {
            Client::open(&mut s, &self.net, now)?.view("")?
        } else {
            Value::Null
        };
        require(active())?;
        if changed {
            v.save_circles(&Zeroizing::new(encode(&s)?))?;
        }
        require(active())?;
        Ok(
            json!({"failed":failed,"limited":self.limited,"received":received,"blocked":blocked,"delivery":summary,
            "view":view,"more":more}),
        )
    }
}
