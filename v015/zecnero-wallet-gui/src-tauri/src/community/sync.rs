//! Per-origin cursors are append positions, never author timestamps. Only
//! events created with the local social key are eligible for outbound upload.
use super::{valid_profile, Data, Vault};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    time::{Duration, Instant},
};
use url::{Host, Url};
use zsocial::{Event, Page, MAX_BYTES, MAX_EVENTS, MAX_WIRE, PAGE};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Cursor {
    pub sent: usize,
    pub after: usize,
}

pub(super) fn origin(input: &str) -> Result<String, String> {
    let bad = "Use an HTTPS relay origin or loopback HTTP origin, without credentials or paths";
    if input.len() > 512 || input.contains(['@', '\\']) || input.chars().any(char::is_whitespace) {
        return Err(bad.into());
    }
    let mut u = Url::parse(input).map_err(|_| bad)?;
    let local = match u.host().ok_or(bad)? {
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
        Host::Domain("localhost") => {
            u.set_host(Some("127.0.0.1")).map_err(|_| bad)?;
            true
        }
        _ => false,
    };
    if !(u.scheme() == "https" || u.scheme() == "http" && local)
        || u.port() == Some(0)
        || u.path() != "/"
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err(bad.into());
    }
    Ok(u.origin().ascii_serialization())
}

#[derive(Default, Serialize)]
pub(super) struct Outcome {
    sent: usize,
    received: usize,
    errors: Vec<String>,
}

pub(super) struct Round {
    network: String,
    cursors: HashMap<String, Cursor>,
    mine: Vec<Event>,
    incoming: Vec<Event>,
    outcome: Outcome,
}

fn read(r: ureq::Response, limit: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    r.into_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| "Incomplete relay response")?;
    if out.len() > limit {
        return Err("Oversized relay response".into());
    }
    Ok(out)
}

impl Round {
    pub fn plan(v: &Vault) -> Self {
        Self {
            network: v.network.clone(),
            cursors: v.data.cursors.clone(),
            mine: v
                .data
                .events
                .iter()
                .filter(|e| e.author == v.me)
                .cloned()
                .collect(),
            incoming: vec![],
            outcome: Outcome::default(),
        }
    }

    pub fn exchange(&mut self, active: impl Fn() -> bool) {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .try_proxy_from_env(false)
            .timeout_connect(Duration::from_secs(4))
            .timeout(Duration::from_secs(8))
            .build();
        for (base, cur) in &mut self.cursors {
            let prefix = format!("{base}/zsocial/v1/{}", self.network);
            let deadline = Instant::now() + Duration::from_secs(12);
            let ready = || active() && Instant::now() < deadline;
            // A failed write must not prevent reading available history.
            let push = (|| -> Result<(), String> {
                for event in self.mine.iter().skip(cur.sent).take(16) {
                    if !ready() {
                        break;
                    }
                    let body = serde_json::to_vec(event).map_err(|_| "Encoding failed")?;
                    let response = match agent
                        .post(&format!("{prefix}/events"))
                        .set("Content-Type", "application/json")
                        .send_bytes(&body)
                    {
                        Ok(r) if r.status() == 201 => r,
                        Err(ureq::Error::Status(409, r)) => r, // ACK lost on a previous attempt
                        _ => return Err("Relay did not accept the event".into()),
                    };
                    if read(response, 64)? != event.id.as_bytes() {
                        return Err("Bad relay receipt".into());
                    }
                    cur.sent += 1;
                    self.outcome.sent += 1;
                }
                Ok(())
            })();
            if let Err(err) = push {
                self.outcome.errors.push(format!("{base} · {err}"))
            }
            let pull = (|| -> Result<(), String> {
                for _ in 0..3 {
                    if !ready() {
                        break;
                    }
                    let r = match agent.get(&format!("{prefix}/{}", cur.after)).call() {
                        Ok(r) if r.status() == 200 => r,
                        Err(ureq::Error::Status(416, _)) => {
                            *cur = Cursor::default();
                            return Err("Relay history reset. Resyncing".into());
                        }
                        _ => return Err("Cannot read relay history".into()),
                    };
                    let page: Page = serde_json::from_slice(&read(r, PAGE * (MAX_WIRE + 1) + 128)?)
                        .map_err(|_| "Invalid relay page")?;
                    let n = page.events.len();
                    if n > PAGE || page.cursor != cur.after + n || page.cursor > MAX_EVENTS {
                        return Err("Invalid relay cursor".into());
                    }
                    cur.after = page.cursor;
                    for event in page.events {
                        if event.verify(&self.network, zsocial::now()).is_ok()
                            && valid_profile(&event)
                        {
                            self.incoming.push(event)
                        } else {
                            self.outcome
                                .errors
                                .push(format!("{base} · invalid event rejected"))
                        }
                    }
                    if n < PAGE {
                        break;
                    }
                }
                Ok(())
            })();
            if let Err(err) = pull {
                self.outcome.errors.push(format!("{base} · {err}"))
            }
        }
    }

    pub fn merge(mut self, v: &mut Vault) -> Result<Outcome, String> {
        if self.cursors == v.data.cursors && self.incoming.is_empty() {
            return Ok(self.outcome);
        }
        let mut data = v.data.clone();
        data.cursors = self.cursors;
        let mut ids = HashSet::new();
        let mut sequences = HashSet::new();
        let mut bytes = 0;
        for e in &data.events {
            ids.insert(e.id.clone());
            sequences.insert((e.author.clone(), e.seq));
            bytes += e.wire_len();
        }
        for e in self.incoming {
            if !ids.insert(e.id.clone()) {
                continue;
            }
            if !sequences.insert((e.author.clone(), e.seq)) {
                self.outcome
                    .errors
                    .push("Conflicting author sequence rejected".into());
                continue;
            }
            bytes += e.wire_len();
            if data.events.len() >= MAX_EVENTS || bytes > MAX_BYTES {
                return Err("Community log full".into());
            }
            data.events.push(e);
            self.outcome.received += 1;
        }
        v.save(&data)?;
        v.data = data;
        Ok(self.outcome)
    }
}

pub(super) fn pending(data: &Data, me: &str) -> usize {
    let mine = data.events.iter().filter(|e| e.author == me).count();
    let replicated = data.cursors.values().map(|c| c.sent).min().unwrap_or(0);
    mine.saturating_sub(replicated)
}
