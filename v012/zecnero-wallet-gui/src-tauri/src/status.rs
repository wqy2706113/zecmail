//! The sidebar status line.
//!
//! The node's own sync and the wallet's scan are separate facts, and each is
//! shown only when it is known. Nothing here uses zecnerod's time-based
//! `verificationprogress`: it stays below 100% whenever blocks come slower
//! than 75 s, which is how "Node syncing" and "100.0%" once showed together.
//!
//! - The node is syncing only if it says so (`/health` "synced": false on the
//!   public node) or its tip is visibly racing ahead (3 or more blocks between
//!   two rounds a few seconds apart; zecnerod reports no peer heights, so an
//!   own node's target is not known and no "of N" is shown for it).
//! - The wallet is scanning while its scanned height is below the node's tip:
//!   "block X of N", both real heights.
//! - No percentages.

use serde::Serialize;
use zecnero_wallet::{Health, Network, NodeMode, WalletSyncState};

/// What the last sync rounds said about the node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeState {
    /// No round has finished since the wallet was opened or the node changed.
    pub pending: bool,
    pub reachable: bool,
    pub rate_limited: bool,
    pub wrong_network: Option<String>,
    /// A round failed for another reason (for example a reorg deeper than 20).
    pub problem: Option<String>,
    pub tip: Option<u32>,
    pub peers: Option<u32>,
    pub health: Option<Health>,
    /// The tip went up by 3 or more blocks between the last two rounds.
    pub racing: bool,
}

impl NodeState {
    pub fn available(&self) -> bool {
        self.reachable && !self.pending && !self.rate_limited && self.wrong_network.is_none()
    }

    /// Zero is a node report. None means no count was supplied.
    pub fn connected_peers(&self) -> Option<u32> {
        self.health.as_ref().and_then(|h| h.peers).or(self.peers)
    }
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct SyncView {
    /// Everything is caught up: the dot turns orange.
    pub ok: bool,
    pub label: String,
    pub detail: String,
}

pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn node_word(mode: NodeMode) -> &'static str {
    match mode {
        NodeMode::Public => "Public node",
        NodeMode::OwnNode => "Your node",
        NodeMode::Custom => "Custom node",
    }
}

fn peers_text(n: Option<u32>) -> String {
    match n {
        Some(1) => "1 peer".into(),
        Some(n) => format!("{n} peers"),
        None => String::new(),
    }
}

fn join(parts: &[String]) -> String {
    parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(" \u{b7} ")
}

/// The status line. `scanned_live` is the scan position read while a round
/// runs (it moves ahead of `wallet.scanned_height` between saves).
pub fn sync_view(mode: NodeMode, network: Network, node: &NodeState, wallet: &WalletSyncState, scanned_live: Option<u32>) -> SyncView {
    let who = node_word(mode);
    let v = |ok: bool, label: String, detail: String| SyncView { ok, label, detail };
    if node.pending {
        return v(false, "Connecting\u{2026}".into(), who.into());
    }
    if node.rate_limited {
        return v(false, format!("{who} busy"), "Too many requests; retrying shortly".into());
    }
    if !node.reachable {
        let label = if mode == NodeMode::OwnNode { "Node offline".to_string() } else { format!("{who} unreachable") };
        let detail = if mode == NodeMode::OwnNode { "Is zecnerod running? Retrying" } else { "Retrying" };
        return v(false, label, detail.into());
    }
    if let Some(chain) = &node.wrong_network {
        return v(false, "Wrong network".into(), format!("The node is on {chain}"));
    }
    let Some(tip) = node.tip else {
        return v(false, "Connecting\u{2026}".into(), who.into());
    };
    let peers = node.connected_peers();
    let detail = join(&[who.into(), peers_text(peers)]);
    if network != Network::Regtest && peers == Some(0) {
        return v(false, format!("Waiting for peers \u{b7} block {}", group(tip.into())), who.into());
    }
    // The wallet has already seen blocks the node has not: the node is behind.
    let seen = wallet.scanned_height.unwrap_or(0).max(wallet.transparent_height);
    if seen > tip {
        return v(false, format!("Syncing \u{b7} block {} of {}", group(tip.into()), group(seen.into())), detail);
    }
    let health_syncing = network != Network::Regtest && node.health.as_ref().and_then(|h| h.synced) == Some(false);
    if health_syncing || node.racing {
        let of = node
            .health
            .as_ref()
            .and_then(|h| h.network_height)
            .filter(|n| *n > tip)
            .map(|n| format!(" of {}", group(n.into())))
            .unwrap_or_default();
        return v(false, format!("Syncing \u{b7} block {}{of}", group(tip.into())), detail);
    }
    let scanned = wallet.scanned_height.max(scanned_live.filter(|s| *s <= tip)).unwrap_or(0);
    let at = scanned.min(if wallet.transparent_height > 0 { wallet.transparent_height } else { scanned });
    if at < tip || wallet.scanned_height.is_none() {
        return v(
            false,
            format!("Scanning your wallet \u{b7} block {} of {}", group(at.into()), group(tip.into())),
            detail,
        );
    }
    if let Some(p) = &node.problem {
        return v(false, "Sync problem".into(), p.clone());
    }
    v(true, format!("Synced \u{b7} block {}", group(tip.into())), detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn up(tip: u32, peers: u32) -> NodeState {
        NodeState { reachable: true, tip: Some(tip), peers: Some(peers), ..Default::default() }
    }

    fn wallet(scanned: u32, t: u32) -> WalletSyncState {
        WalletSyncState { birthday: 1, scanned_height: Some(scanned), transparent_height: t, node_tip: None, caught_up: false }
    }

    const T: Network = Network::Testnet;

    #[test]
    fn synced_is_tip_and_scan_never_the_estimate() {
        // The screenshot's case: tip 2,134, time estimate below 100%. Synced.
        let s = sync_view(NodeMode::OwnNode, T, &up(2134, 3), &wallet(2134, 2134), None);
        assert_eq!(s, SyncView { ok: true, label: "Synced \u{b7} block 2,134".into(), detail: "Your node \u{b7} 3 peers".into() });
        assert!(!s.label.contains('%') && !s.detail.contains('%'));
    }

    #[test]
    fn scanning_shows_real_heights() {
        let s = sync_view(NodeMode::Public, T, &up(2134, 7), &wallet(2050, 2134), None);
        assert_eq!(s.label, "Scanning your wallet \u{b7} block 2,050 of 2,134");
        assert!(!s.ok);
        // The live position from the running round is shown, not the last save.
        let s = sync_view(NodeMode::Public, T, &up(2134, 7), &wallet(2050, 2134), Some(2100));
        assert_eq!(s.label, "Scanning your wallet \u{b7} block 2,100 of 2,134");
        // Nothing scanned yet.
        let w = WalletSyncState { birthday: 1, ..Default::default() };
        assert_eq!(sync_view(NodeMode::Public, T, &up(2134, 7), &w, None).label, "Scanning your wallet \u{b7} block 0 of 2,134");
    }

    #[test]
    fn node_syncing_only_when_known() {
        // The public node says it is behind and knows the peers' tip.
        let mut n = up(1900, 5);
        n.health = Some(Health { height: Some(1900), peers: Some(5), synced: Some(false), network_height: Some(2134) });
        assert_eq!(sync_view(NodeMode::Public, T, &n, &wallet(1900, 1900), None).label, "Syncing \u{b7} block 1,900 of 2,134");
        // Own node racing ahead: syncing, with no made-up target.
        let mut n = up(1900, 3);
        n.racing = true;
        assert_eq!(sync_view(NodeMode::OwnNode, T, &n, &wallet(1900, 1900), None).label, "Syncing \u{b7} block 1,900");
        // A node behind what the wallet has already scanned (switched to a new node).
        assert_eq!(sync_view(NodeMode::OwnNode, T, &up(1800, 3), &wallet(2134, 2134), None).label, "Syncing \u{b7} block 1,800 of 2,134");
        // synced unknown (null) is not "syncing".
        let mut n = up(2134, 5);
        n.health = Some(Health { height: Some(2134), peers: Some(5), synced: None, network_height: None });
        assert!(sync_view(NodeMode::Public, T, &n, &wallet(2134, 2134), None).ok);
    }

    #[test]
    fn offline_busy_no_peers_wrong_network() {
        let off = NodeState { reachable: false, ..Default::default() };
        assert_eq!(sync_view(NodeMode::OwnNode, T, &off, &wallet(10, 10), None).label, "Node offline");
        assert_eq!(sync_view(NodeMode::Public, T, &off, &wallet(10, 10), None).label, "Public node unreachable");
        let busy = NodeState { reachable: true, rate_limited: true, ..Default::default() };
        assert_eq!(sync_view(NodeMode::Public, T, &busy, &wallet(10, 10), None).label, "Public node busy");
        assert_eq!(sync_view(NodeMode::OwnNode, T, &up(0, 0), &wallet(0, 0), None).label, "Waiting for peers \u{b7} block 0");
        // Regtest never has peers.
        assert!(sync_view(NodeMode::OwnNode, Network::Regtest, &up(5, 0), &wallet(5, 5), None).ok);
        let wrong = NodeState { reachable: true, wrong_network: Some("main".into()), ..Default::default() };
        assert_eq!(sync_view(NodeMode::OwnNode, T, &wrong, &wallet(0, 0), None).label, "Wrong network");
        let pending = NodeState { pending: true, ..Default::default() };
        assert_eq!(sync_view(NodeMode::Public, T, &pending, &wallet(0, 0), None).label, "Connecting\u{2026}");
    }

    #[test]
    fn groups_thousands() {
        assert_eq!(group(0), "0");
        assert_eq!(group(999), "999");
        assert_eq!(group(4812), "4,812");
        assert_eq!(group(1_234_567), "1,234,567");
    }
}
