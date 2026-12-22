//! Ephemeral projection of mainnet Z identity reservations for the local signer.
//! There is no import for events, lock flags or a serialized registry.
use crate::public::{atomic_marker_hash, read_block};
use std::collections::HashSet;
use zsocial::Event;

include!("registry.rs");

#[cfg(test)]
#[path = "reservation_tests.rs"]
mod tests;

// Last mainnet header before the native identity registry starts at 8356.
// This anchors replay, it does not establish consensus for subsequent blocks.
const BASE: u32 = 8355;
const PARENT: &str = "2cdd0faa97ec6bf4a4fcc2c4f195b219ad8ad0c9a218b0868b8dd2bc7946efd5";

pub struct Reservations {
    height: u32,
    hash: String,
    seen: HashSet<String>,
    registry: Registry,
    pins: BTreeMap<(String, String), u32>,
}

impl Default for Reservations {
    fn default() -> Self {
        Self {
            height: BASE,
            hash: PARENT.to_owned(),
            seen: HashSet::new(),
            registry: Registry::default(),
            pins: BTreeMap::new(),
        }
    }
}

impl Reservations {
    pub fn cursor(&self) -> (u32, &str) {
        (self.height, &self.hash)
    }

    pub fn current(&self, height: u32, hash: &str) -> bool {
        height > BASE && self.cursor() == (height, hash)
    }

    pub fn push(&mut self, height: u32, raw: &[u8]) -> Result<(), String> {
        if self.height.checked_add(1) != Some(height) {
            return Err("Noncontiguous Z identity history".into());
        }
        let (header, _, events) = read_block(height, raw)?;
        if header.prev_hash != self.hash {
            return Err("Z identity history changed".into());
        }
        self.apply(height, u64::from(header.time), events);
        self.height = height;
        self.hash = header.hash;
        Ok(())
    }

    // read_block verified every event signature, its canonical Orchard
    // outputs and, for a settlement, the spent marker and seller payment.
    fn apply(&mut self, height: u32, time: u64, mut events: Vec<(String, Event)>) {
        // Keep matching pin markers through the full window, including after
        // payment or a competing bid. No promotion rights are inferred here.
        self.pins.retain(|_, deadline| *deadline >= height);
        for (_, event) in &events {
            if event.kind != "pinlock" || event.network != "mainnet" {
                continue;
            }
            let Ok(t) = serde_json::from_str::<Value>(&event.text) else { continue };
            let (Some(post), Some(marker)) = (t["post"].as_str(), t["marker"].as_str()) else { continue };
            if post == event.target && zsocial::valid_id(marker) && zsocial::valid_id(post)
                && self.seen.insert(event.id.clone())
            {
                self.pins.insert((post.to_owned(), marker.to_owned()),
                    height.saturating_add(atomic::window(&event.network)));
            }
        }
        events.retain(|(_, e)| e.kind.starts_with('z'));
        events.sort_unstable_by(|a, b| a.1.id.cmp(&b.1.id));
        for (txid, event) in events {
            if self.seen.insert(event.id.clone()) {
                let sale = (event.kind == "zsettle2").then_some(txid.as_str());
                self.registry.apply_mined(&event, height, time, sale);
            }
        }
        self.registry.expire(height);
    }

    /// No local community signing key is needed. Only a matching spend
    /// nullifier can bind a wallet note to a public listing.
    pub fn deadline(&self, nullifier: &str) -> Option<u32> {
        self.registry
            .assets
            .values()
            .filter_map(|a| a.offer.as_ref())
            .filter(|o| {
                o.atomic && !o.lock.is_empty() && atomic_marker_hash(&o.id, nullifier) == o.marker
            })
            .map(|o| o.deadline)
            .chain(self.pins.iter().filter_map(|((post, marker), deadline)| {
                (atomic_marker_hash(post, nullifier) == *marker).then_some(*deadline)
            }))
            .max()
    }
}
