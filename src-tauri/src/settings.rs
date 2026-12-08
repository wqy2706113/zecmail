//! GUI settings, kept in `gui-settings.json` in the app config directory.
//!
//! This file holds no secrets: the network, how to reach a node, and which
//! wallet files have finished the backup check. Once a wallet is open, its
//! node settings live in the wallet file (`Wallet::set_rpc_config`); these
//! are the settings for the next wallet created or restored.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zecnero_wallet::{Network, NodeMode, RpcConfig};

const FILE: &str = "gui-settings.json";

/// Test-only: points "Public node" at another gateway (for example a local
/// zecnero-gateway) without touching the user's settings.
const PUBLIC_URL_OVERRIDE: &str = "ZECNERO_GUI_PUBLIC_NODE_URL";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub network: Network,
    /// How to reach a node. Settings written before node modes existed have
    /// none, and keep using the user's own node.
    #[serde(default = "legacy_mode")]
    pub node_mode: NodeMode,
    /// `None` means the network's default RPC port (own node).
    pub rpc_port: Option<u16>,
    /// `None` means the default cookie path for the network (own node).
    pub cookie_path: Option<String>,
    /// The node URL for `NodeMode::Custom`.
    #[serde(default)]
    pub custom_url: Option<String>,
    /// Debug option, off by default: spend mature coinbase to transparent
    /// outputs without shielding it first. Only Zecnero Testnet and a Regtest
    /// node with `should_allow_unshielded_coinbase_spends` accept that; the
    /// Mainnet rule (API v2.0) forbids it. The library holds it for one
    /// session, so it is passed again on every unlock.
    #[serde(default, alias = "regtestCoinbaseSpendable")]
    pub allow_unshielded_coinbase: bool,
    /// Wallet files whose recovery phrase check passed.
    #[serde(default)]
    pub verified: Vec<PathBuf>,
}

fn legacy_mode() -> NodeMode {
    NodeMode::OwnNode
}

/// The public Mainnet node of the phone builds: a JSON-RPC gateway that
/// answers like zecnero-gateway (the wallet's methods and `GET /health`).
// TODO(zecnero): decide the name; tools/build-android.sh refuses a release
// build while this is a `.invalid` placeholder.
const MOBILE_MAINNET_NODE_URL: &str = "https://mainnet-node.zecnero.invalid";

/// The networks the settings page offers, each with its public node (empty
/// if it has none). The desktop page keeps Testnet and Regtest.
fn networks() -> Vec<(Network, String)> {
    let nets: &[Network] =
        if cfg!(mobile) { &[Network::Mainnet, Network::Testnet] } else { &[Network::Testnet, Network::Regtest] };
    nets.iter().map(|&n| (n, public_config(n).map(|c| c.url).unwrap_or_default())).collect()
}

impl Default for Settings {
    /// A fresh install: on a phone, Mainnet through its public node; on the
    /// desktop, Testnet through the public node.
    fn default() -> Self {
        Settings {
            network: if cfg!(mobile) { Network::Mainnet } else { Network::Testnet },
            node_mode: NodeMode::Public,
            rpc_port: None,
            cookie_path: None,
            custom_url: None,
            allow_unshielded_coinbase: false,
            verified: Vec::new(),
        }
    }
}

/// What the settings page shows and sends back.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub network: Network,
    pub node_mode: NodeMode,
    pub rpc_port: u16,
    pub cookie_path: String,
    #[serde(default)]
    pub custom_url: String,
    #[serde(default)]
    pub allow_unshielded_coinbase: bool,
    /// Read-only: the public node's URL, if the network has one.
    #[serde(default)]
    pub public_url: String,
    /// Read-only: the networks to offer, with their public node URLs.
    #[serde(default)]
    pub networks: Vec<(Network, String)>,
}

/// The public node for `network`, if it has one.
pub fn public_config(network: Network) -> Option<RpcConfig> {
    let mut c = match network {
        Network::Mainnet if cfg!(mobile) => {
            RpcConfig { mode: NodeMode::Public, ..RpcConfig::custom(MOBILE_MAINNET_NODE_URL).ok()? }
        }
        _ => RpcConfig::public(network).ok()?,
    };
    if let Some(u) = std::env::var_os(PUBLIC_URL_OVERRIDE) {
        c.url = u.to_string_lossy().trim().trim_end_matches('/').to_string();
    }
    Some(c)
}

fn own_config(network: Network, port: Option<u16>, cookie: Option<&str>) -> RpcConfig {
    let mut cfg = RpcConfig::default_for(network);
    if let Some(port) = port {
        cfg.url = format!("http://127.0.0.1:{port}");
    }
    if let Some(p) = cookie.filter(|p| !p.trim().is_empty()) {
        cfg.cookie_path = Some(PathBuf::from(p.trim()));
    }
    cfg
}

impl Settings {
    pub fn load(dir: &Path) -> Settings {
        fs::read(dir.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| format!("Cannot create settings folder: {e}"))?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        let body = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&tmp, body).map_err(|e| format!("Cannot write settings: {e}"))?;
        fs::rename(&tmp, dir.join(FILE)).map_err(|e| format!("Cannot write settings: {e}"))
    }

    /// The node a new wallet uses. The public node where the network has one;
    /// Regtest has none, so "public" means your own node there.
    pub fn rpc_config(&self) -> RpcConfig {
        let own = || own_config(self.network, self.rpc_port, self.cookie_path.as_deref());
        match self.node_mode {
            NodeMode::Public => public_config(self.network).unwrap_or_else(own),
            NodeMode::Custom => self
                .custom_url
                .as_deref()
                .and_then(|u| RpcConfig::custom(u).ok())
                .unwrap_or_else(own),
            NodeMode::OwnNode => own(),
        }
    }

    pub fn view(&self) -> SettingsView {
        view_of(self.network, &self.rpc_config(), self.allow_unshielded_coinbase, self.custom_url.as_deref())
    }

    pub fn apply(&mut self, v: SettingsView) -> Result<RpcConfig, String> {
        let cfg = config_from_view(&v)?;
        // Switching network turns the debug option off again.
        self.allow_unshielded_coinbase = v.network == self.network && v.allow_unshielded_coinbase;
        self.network = v.network;
        self.node_mode = cfg.mode;
        match cfg.mode {
            NodeMode::OwnNode => {
                let default = own_config(v.network, None, None);
                self.rpc_port = (cfg.url != default.url).then_some(v.rpc_port);
                let cookie = v.cookie_path.trim().to_string();
                let default_cookie = default.cookie_path.map(|p| p.display().to_string()).unwrap_or_default();
                self.cookie_path = (!cookie.is_empty() && cookie != default_cookie).then_some(cookie);
            }
            NodeMode::Custom => self.custom_url = Some(cfg.url.clone()),
            NodeMode::Public => {}
        }
        Ok(cfg)
    }

    pub fn is_verified(&self, wallet: &Path) -> bool {
        self.verified.iter().any(|p| p == wallet)
    }

    pub fn set_verified(&mut self, wallet: &Path, yes: bool) {
        self.verified.retain(|p| p != wallet);
        if yes {
            self.verified.push(wallet.to_path_buf());
        }
    }
}

/// The page's view of a node configuration (the open wallet's, or the one for
/// the next wallet).
pub fn view_of(network: Network, cfg: &RpcConfig, allow_unshielded_coinbase: bool, custom: Option<&str>) -> SettingsView {
    let own = if cfg.mode == NodeMode::OwnNode { cfg.clone() } else { own_config(network, None, None) };
    SettingsView {
        network,
        node_mode: cfg.mode,
        rpc_port: port_of(&own.url).unwrap_or(0),
        cookie_path: own.cookie_path.map(|p| p.display().to_string()).unwrap_or_default(),
        custom_url: if cfg.mode == NodeMode::Custom { cfg.url.clone() } else { custom.unwrap_or("").to_string() },
        allow_unshielded_coinbase,
        public_url: public_config(network).map(|c| c.url).unwrap_or_default(),
        networks: networks(),
    }
}

/// Checks what the page sent and turns it into a node configuration.
pub fn config_from_view(v: &SettingsView) -> Result<RpcConfig, String> {
    match v.node_mode {
        NodeMode::Public => public_config(v.network)
            .ok_or_else(|| format!("There is no public node for {}. Choose your own node.", v.network)),
        NodeMode::Custom => RpcConfig::custom(v.custom_url.trim()).map_err(|_| {
            "Enter the node's address starting with https:// (http:// only for 127.0.0.1).".to_string()
        }),
        NodeMode::OwnNode => {
            if v.rpc_port == 0 {
                return Err("Port must be a number from 1 to 65535.".into());
            }
            Ok(own_config(v.network, Some(v.rpc_port), Some(&v.cookie_path)))
        }
    }
}

fn port_of(url: &str) -> Option<u16> {
    url.rsplit(':').next()?.trim_end_matches('/').parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own_view(network: Network, port: u16, cookie: &str) -> SettingsView {
        SettingsView {
            network,
            node_mode: NodeMode::OwnNode,
            rpc_port: port,
            cookie_path: cookie.into(),
            custom_url: String::new(),
            allow_unshielded_coinbase: false,
            public_url: String::new(),
            networks: Vec::new(),
        }
    }

    #[test]
    fn fresh_install_uses_the_public_node() {
        let s = Settings::default();
        assert_eq!(s.node_mode, NodeMode::Public);
        let c = s.rpc_config();
        assert_eq!(c.mode, NodeMode::Public);
        assert!(c.cookie_path.is_none());
        let v = s.view();
        assert_eq!((v.node_mode, v.public_url.is_empty()), (NodeMode::Public, false));
    }

    #[test]
    fn old_settings_keep_their_own_node() {
        let s: Settings = serde_json::from_str(r#"{"network":"Testnet","rpcPort":18732,"cookiePath":null,"verified":[]}"#).unwrap();
        assert_eq!(s.node_mode, NodeMode::OwnNode);
        assert_eq!(s.rpc_config().url, "http://127.0.0.1:18732");
    }

    #[test]
    fn regtest_has_no_public_node() {
        let s = Settings { network: Network::Regtest, ..Settings::default() };
        assert_eq!(s.rpc_config().mode, NodeMode::OwnNode);
        let mut v = own_view(Network::Regtest, 18732, "");
        v.node_mode = NodeMode::Public;
        assert!(config_from_view(&v).unwrap_err().contains("no public node"));
    }

    #[test]
    fn phones_start_on_mainnet_and_offer_testnet() {
        let s = Settings::default();
        let offered: Vec<Network> = s.view().networks.iter().map(|n| n.0).collect();
        if cfg!(mobile) {
            assert_eq!((s.network, offered), (Network::Mainnet, vec![Network::Mainnet, Network::Testnet]));
            let node = s.rpc_config();
            assert_eq!((node.mode, node.url.as_str()), (NodeMode::Public, MOBILE_MAINNET_NODE_URL));
        } else {
            assert_eq!((s.network, offered), (Network::Testnet, vec![Network::Testnet, Network::Regtest]));
        }
        assert!(s.view().networks.iter().all(|(n, url)| url.is_empty() == (*n == Network::Regtest)));
        let mut v = own_view(Network::Mainnet, 8732, "");
        assert!(config_from_view(&v).is_ok());
        v.node_mode = NodeMode::Public;
        assert_eq!(config_from_view(&v).is_ok(), cfg!(mobile));
        v.network = Network::Testnet;
        assert!(config_from_view(&v).is_ok());
    }

    #[test]
    fn custom_url_must_be_https_off_loopback() {
        let mut s = Settings::default();
        let mut v = own_view(Network::Testnet, 18732, "");
        v.node_mode = NodeMode::Custom;
        v.custom_url = "http://node.example.org".into();
        assert!(s.apply(v.clone()).is_err());
        v.custom_url = "https://node.example.org/".into();
        let c = s.apply(v.clone()).unwrap();
        assert_eq!((c.mode, c.url.as_str()), (NodeMode::Custom, "https://node.example.org"));
        assert_eq!(s.rpc_config(), c);
        v.custom_url = "http://127.0.0.1:38800".into();
        assert!(s.apply(v).is_ok());
    }

    #[test]
    fn port_override_is_loopback() {
        let s = Settings { node_mode: NodeMode::OwnNode, rpc_port: Some(28732), ..Settings::default() };
        assert_eq!(s.rpc_config().url, "http://127.0.0.1:28732");
    }

    #[test]
    fn wsl_cookie_path_is_kept_verbatim() {
        let mut s = Settings::default();
        let p = r"\\wsl$\Ubuntu\home\you\.cache\zebra\.cookie";
        s.apply(own_view(Network::Regtest, 18232, p)).unwrap();
        assert_eq!(s.rpc_config().cookie_path.unwrap(), PathBuf::from(p));
        assert_eq!(s.view().rpc_port, 18232);
    }

    #[test]
    fn coinbase_option_is_off_by_default_and_after_a_network_switch() {
        let mut s = Settings::default();
        assert!(!s.allow_unshielded_coinbase);
        // Phones start on Mainnet; from there, Testnet would be a switch.
        s.network = Network::Testnet;
        let v = |network, on| SettingsView { allow_unshielded_coinbase: on, ..own_view(network, 18732, "") };
        s.apply(v(Network::Testnet, true)).unwrap();
        assert!(s.allow_unshielded_coinbase);
        s.apply(v(Network::Regtest, true)).unwrap();
        assert!(!s.allow_unshielded_coinbase);
    }

    #[test]
    fn old_settings_field_name_still_loads() {
        let s: Settings =
            serde_json::from_str(r#"{"network":"Regtest","regtestCoinbaseSpendable":true}"#)
                .unwrap();
        assert!(s.allow_unshielded_coinbase);
    }

    #[test]
    fn verified_round_trips() {
        let dir = std::env::temp_dir().join(format!("zmr-gui-settings-{}", std::process::id()));
        let mut s = Settings::default();
        s.set_verified(Path::new("/w/a.wallet"), true);
        s.save(&dir).unwrap();
        let back = Settings::load(&dir);
        assert!(back.is_verified(Path::new("/w/a.wallet")));
        assert!(!back.is_verified(Path::new("/w/b.wallet")));
        assert_eq!(back.node_mode, NodeMode::Public);
        let _ = fs::remove_dir_all(&dir);
    }
}
