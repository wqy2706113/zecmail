//! Private, per-user full node. Uses a different P2P port, cookie and database
//! from a separately administered zecnerod. Only the child we own is stopped.
use std::path::PathBuf;
use zecnero_wallet::{Network, NodeMode, RpcConfig};

pub const AVAILABLE: bool = cfg!(all(desktop, feature = "embedded-node"));
pub const PORT: u16 = 38732;

pub fn directory() -> Option<PathBuf> {
    dirs::data_local_dir().map(|dir| dir.join("Zecmail-Masquerade-Node"))
}

pub fn config() -> Option<RpcConfig> {
    if !AVAILABLE {
        return None;
    }
    let mut rpc = RpcConfig::default_for(Network::Mainnet);
    rpc.url = format!("http://127.0.0.1:{PORT}");
    rpc.cookie_path = Some(directory()?.join("session.cookie"));
    Some(rpc)
}

pub fn selected(net: Network, cfg: &RpcConfig) -> bool {
    net == Network::Mainnet
        && cfg.mode == NodeMode::OwnNode
        && config().is_some_and(|own| own.url == cfg.url && own.cookie_path == cfg.cookie_path)
}

#[derive(Clone, Default, serde::Serialize)]
pub struct Status {
    pub phase: &'static str,
    pub blocks: Option<u32>,
    pub peers: Option<u32>,
    pub wsl: bool,
}

#[cfg(not(all(desktop, feature = "embedded-node")))]
#[derive(Default)]
pub struct Service;
#[cfg(not(all(desktop, feature = "embedded-node")))]
impl Service {
    pub fn select(&self, _: Network, _: &RpcConfig) {}
    pub fn status(&self) -> Status {
        Status::default()
    }
    pub fn shutdown(&self) {}
}

#[cfg(all(desktop, feature = "embedded-node"))]
mod managed;
#[cfg(all(desktop, feature = "embedded-node"))]
pub use managed::Service;
