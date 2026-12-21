//! Supplemental connected-peer counts for custom nodes that expose neither
//! /health peers nor getpeerinfo to the wallet worker. Keep this out of the
//! wallet send gate, the community vault and all event formats.
use super::super::View;
use super::{lock, App, Network, Session};
use serde_json::{json, Value};
use std::{
    io::Read,
    time::{Duration, Instant},
};
use zecnero_wallet::{NodeMode, RpcConfig};

const MAX_RESPONSE: u64 = 64 * 1024;

pub(super) struct Hint {
    network: Network,
    endpoint: String,
    checked: Instant,
    count: Option<u32>,
}

impl Hint {
    fn valid_for(&self, network: Network, cfg: &RpcConfig) -> bool {
        let ttl = if self.count.is_some() { 60 } else { 300 };
        self.network == network
            && cfg.mode == NodeMode::Custom
            && self.endpoint == cfg.url
            && self.checked.elapsed() < Duration::from_secs(ttl)
    }
}

impl Session {
    pub(in super::super) fn cached_peers(&self, view: &View) -> Option<u32> {
        let network = view.network?;
        let cfg = view.rpc.as_ref()?;
        lock(&self.peer_hint)
            .as_ref()
            .filter(|h| h.valid_for(network, cfg))
            .and_then(|h| h.count)
    }
}

/// Called only from a successful chain sync on the blocking pool. The request
/// carries no wallet credentials, cookies or account data. Never follow a
/// redirect or reuse this result for another endpoint.
pub(super) fn probe(app: &App, network: Network, cfg: &RpcConfig) -> Option<Hint> {
    if cfg.mode != NodeMode::Custom || cfg.cookie_path.is_some() || cfg.validate().is_err() {
        return None;
    }
    {
        let view = lock(&app.view);
        if view.network != Some(network)
            || view.rpc.as_ref() != Some(cfg)
            || !view.node.available()
            || view.node.connected_peers().is_some()
            || lock(&app.social.peer_hint)
                .as_ref()
                .is_some_and(|h| h.valid_for(network, cfg))
        {
            return None;
        }
    }
    let count = connections(&cfg.url);
    Some(Hint {
        network,
        endpoint: cfg.url.clone(),
        checked: Instant::now(),
        count,
    })
}

fn connections(url: &str) -> Option<u32> {
    let body = json!({"jsonrpc":"2.0","id":1,"method":"getnetworkinfo","params":[]});
    let response = ureq::AgentBuilder::new()
        .redirects(0)
        .try_proxy_from_env(false)
        .timeout(Duration::from_secs(2))
        .build()
        .post(url)
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .ok()?;
    if response.status() != 200 {
        return None;
    }
    parse_count(response.into_reader())
}

fn parse_count(input: impl Read) -> Option<u32> {
    let mut bytes = Vec::new();
    input.take(MAX_RESPONSE + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > MAX_RESPONSE as usize {
        return None;
    }
    let answer: Value = serde_json::from_slice(&bytes).ok()?;
    if answer["id"] != 1 || !answer["error"].is_null() {
        return None;
    }
    u32::try_from(answer["result"]["connections"].as_u64()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::NodeState;
    use zecnero_wallet::Health;

    #[test]
    fn optional_peer_response_is_bounded_and_strict() {
        for count in [0_u32, 5, u32::MAX] {
            let body = json!({"id":1,"result":{"connections":count},"error":null});
            assert_eq!(parse_count(body.to_string().as_bytes()), Some(count));
        }
        for body in [
            json!({"id":2,"result":{"connections":8}}),
            json!({"id":1,"error":{"code":-32601},"result":{"connections":8}}),
            json!({"id":1,"result":{"connections":"9"}}),
            json!({"id":1,"result":{"connections":u64::MAX}}),
            json!({"id":1,"result":{"connections":-1}}),
            json!({"id":1,"result":{"connections":false}}),
            json!({"id":1,"result":{"connections":2,"extra":"x".repeat(MAX_RESPONSE as usize)}}),
        ] {
            assert_eq!(parse_count(body.to_string().as_bytes()), None);
        }
    }

    #[test]
    fn status_keeps_unknown_counts_and_health_separate() {
        let s = Session::default();
        let mut view = View {
            network: Some(Network::Mainnet),
            rpc: Some(RpcConfig::custom("https://node.invalid").unwrap()),
            node: NodeState {
                reachable: true,
                tip: Some(1234),
                ..Default::default()
            },
            ..Default::default()
        };
        let status = |v: &View, unlocked| super::super::super::network_status(v, unlocked, &s);
        assert_eq!(
            status(&view, true),
            json!({"available":true,"height":1234,"network":"mainnet","peers":null,"network_height":null,"synced":null})
        );
        *lock(&s.peer_hint) = Some(Hint {
            network: Network::Mainnet,
            endpoint: view.rpc.as_ref().unwrap().url.clone(),
            checked: Instant::now(),
            count: Some(5),
        });
        assert_eq!(status(&view, true)["peers"], 5);
        view.network = Some(Network::Testnet);
        assert!(status(&view, true)["peers"].is_null());
        view.network = Some(Network::Mainnet);
        view.rpc = Some(RpcConfig::custom("https://other.invalid").unwrap());
        assert!(status(&view, true)["peers"].is_null());
        view.node.peers = Some(8);
        assert_eq!(status(&view, true)["peers"], 8);
        view.node.health = Some(Health {
            height: Some(1233),
            peers: Some(0),
            synced: Some(false),
            network_height: Some(1236),
        });
        assert_eq!(
            status(&view, true),
            json!({"available":true,"height":1234,"network":"mainnet","peers":0,"network_height":1236,"synced":false})
        );
        for locked in [false, true] {
            view.node.rate_limited = !locked;
            let answer = status(&view, !locked);
            assert_eq!(answer["available"], false);
            for field in ["peers", "height", "network_height", "synced"] {
                assert!(answer[field].is_null());
            }
        }
        assert!(status(&view, false)["network"].is_null());
        s.clear();
        assert!(lock(&s.peer_hint).is_none());
    }
}
