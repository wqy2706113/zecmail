//! GUI settings, kept in `gui-settings.json` in the app config directory.
//!
//! This file holds no secrets: the network, how to reach a node on each
//! network, and which wallet files have finished the backup check. Once a
//! wallet is open, its node settings live in the wallet file
//! (`Wallet::set_rpc_config`); these are the settings for the next wallet
//! created or restored.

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
    /// The node settings of the other networks, as last saved, so that a
    /// switch and back finds each network's own node again and a node is
    /// never carried over to a network it does not serve.
    #[serde(default)]
    pub other_networks: Vec<NetworkNode>,
}

/// One network's node settings while another network is selected.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NetworkNode {
    pub network: Network,
    pub node_mode: NodeMode,
    pub rpc_port: Option<u16>,
    pub cookie_path: Option<String>,
    pub custom_url: Option<String>,
}

fn legacy_mode() -> NodeMode {
    NodeMode::OwnNode
}

/// The public Mainnet node: zecnero-gateway, which serves the wallet's
/// methods and `GET /health`. The library has no public Mainnet node.
const MAINNET_NODE_URL: &str = "https://rpc.zecnero.org";

/// A custom URL can point at the same public gateway. Use the parsed host
/// only, so a path or explicit port cannot accidentally opt out of pacing.
pub(crate) fn public_gateway(config: &RpcConfig) -> bool {
    config.mode == NodeMode::Public
        || (config.mode == NodeMode::Custom && url::Url::parse(&config.url).is_ok_and(|endpoint| {
            matches!(endpoint.host_str().map(|h| h.trim_end_matches('.')), Some("rpc.zecnero.org" | "node.zecnero.org"))
        }))
}

/// The networks the settings page offers, each with its public node (empty
/// if it has none). Phones offer no Regtest: there is no node on the phone.
fn networks() -> Vec<(Network, String)> {
    let nets: &[Network] = if cfg!(mobile) {
        &[Network::Mainnet, Network::Testnet]
    } else {
        &[Network::Mainnet, Network::Testnet, Network::Regtest]
    };
    nets.iter().map(|&n| (n, public_config(n).map(|c| c.url).unwrap_or_default())).collect()
}

impl Default for Settings {
    /// Safe baseline for legacy and malformed settings. Fresh installs use fresh().
    fn default() -> Self {
        Settings {
            network: Network::Mainnet,
            node_mode: NodeMode::OwnNode,
            rpc_port: None,
            cookie_path: None,
            custom_url: None,
            allow_unshielded_coinbase: false,
            verified: Vec::new(),
            other_networks: Vec::new(),
        }
    }
}

/// What the settings page shows and sends back.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(default)]
    pub managed: bool,
    #[serde(default)]
    pub managed_available: bool,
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
        Network::Mainnet => RpcConfig { mode: NodeMode::Public, ..RpcConfig::custom(MAINNET_NODE_URL).ok()? },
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
    fn fresh(android: bool) -> Settings {
        let mut s = Self::default();
        if android {
            s.node_mode = NodeMode::Public;
        } else if let Some(cfg) = crate::fullnode::config() {
            s.rpc_port = Some(crate::fullnode::PORT);
            s.cookie_path = cfg.cookie_path.map(|p| p.to_string_lossy().into_owned());
        }
        s
    }
    pub fn load(dir: &Path) -> Settings {
        match fs::read(dir.join(FILE)) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound =>
                Self::fresh(cfg!(target_os = "android")),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| format!("Cannot create settings folder: {e}"))?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        let body = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&tmp, body).map_err(|e| format!("Cannot write settings: {e}"))?;
        fs::rename(&tmp, dir.join(FILE)).map_err(|e| format!("Cannot write settings: {e}"))
    }

    /// Invalid or absent settings fall back only to loopback. Never select a
    /// public server because the user's chosen node is unreachable.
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

    /// The page's view for `network`: the current settings, or what was last
    /// saved for that network (loopback if nothing was).
    pub fn view_for(&self, network: Network) -> SettingsView {
        if network == self.network {
            return self.view();
        }
        let mut other = if network == Network::Mainnet {
            Self::fresh(cfg!(target_os = "android"))
        } else { Settings { network, ..Settings::default() } };
        if let Some(n) = self.other_networks.iter().find(|n| n.network == network) {
            other.set_node(n);
        }
        other.view()
    }

    fn node(&self) -> NetworkNode {
        NetworkNode {
            network: self.network,
            node_mode: self.node_mode,
            rpc_port: self.rpc_port,
            cookie_path: self.cookie_path.clone(),
            custom_url: self.custom_url.clone(),
        }
    }

    fn set_node(&mut self, n: &NetworkNode) {
        self.node_mode = n.node_mode;
        self.rpc_port = n.rpc_port;
        self.cookie_path = n.cookie_path.clone();
        self.custom_url = n.custom_url.clone();
    }

    pub fn apply(&mut self, v: SettingsView) -> Result<RpcConfig, String> {
        let cfg = config_from_view(&v)?;
        // Switching network turns the debug option off again.
        self.allow_unshielded_coinbase = v.network == self.network && v.allow_unshielded_coinbase;
        if v.network != self.network {
            // Keep this network's node for a switch back, and start the next
            // network from its own saved node, never from this one.
            let from = self.node();
            self.other_networks.retain(|n| n.network != from.network);
            self.other_networks.push(from);
            let next = match self.other_networks.iter().position(|n| n.network == v.network) {
                Some(i) => self.other_networks.remove(i),
                None => Settings::default().node(),
            };
            self.set_node(&next);
        }
        self.network = v.network;
        self.node_mode = cfg.mode;
        match cfg.mode {
            NodeMode::OwnNode => {
                let default = own_config(v.network, None, None);
                self.rpc_port = (cfg.url != default.url).then(|| port_of(&cfg.url)).flatten();
                let cookie = cfg.cookie_path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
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
    let managed = crate::fullnode::selected(network, cfg);
    let own = if !managed && cfg.mode == NodeMode::OwnNode { cfg.clone() } else { own_config(network, None, None) };
    SettingsView {
        managed,
        managed_available: network == Network::Mainnet && crate::fullnode::AVAILABLE,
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
    if v.managed {
        if v.node_mode != NodeMode::OwnNode || v.network != Network::Mainnet {
            return Err("The integrated node is for Mainnet only.".into());
        }
        return crate::fullnode::config().ok_or_else(|| "The integrated node is not installed.".to_string());
    }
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
            managed: false, managed_available: false,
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
    fn new_android_public_and_desktop_profiles_keep_distinct_defaults() {
        let android = Settings::fresh(true);
        assert_eq!(android.node_mode, NodeMode::Public);
        assert_eq!(android.rpc_config().url, MAINNET_NODE_URL);
        let mut desktop = Settings::fresh(false);
        assert_eq!(desktop.node_mode, NodeMode::OwnNode);
        let v = desktop.view();
        assert_eq!(v.managed, crate::fullnode::AVAILABLE);
        let rpc = desktop.apply(v.clone()).unwrap();
        assert_eq!(desktop.rpc_config(), rpc);
        let mut bad = v.clone();
        bad.network = Network::Testnet;
        bad.managed = true;
        assert!(config_from_view(&bad).is_err());
        let mut manual = v;
        manual.managed = false;
        desktop.apply(manual).unwrap();
        assert_eq!(desktop.rpc_config(), RpcConfig::default_for(Network::Mainnet));
    }

    #[test]
    fn baseline_uses_loopback_and_public_rpc_requires_a_choice() {
        let s = Settings::default();
        assert_eq!(s.node_mode, NodeMode::OwnNode);
        let c = s.rpc_config();
        assert_eq!(c, RpcConfig::default_for(Network::Mainnet));
        let v = s.view();
        assert_eq!((v.node_mode, v.public_url.is_empty()), (NodeMode::OwnNode, false));
        assert_eq!(s.view_for(Network::Testnet).node_mode, NodeMode::OwnNode);
        let old: Settings = serde_json::from_str(r#"{"network":"Mainnet","nodeMode":"Public"}"#).unwrap();
        assert_eq!(old.rpc_config().mode, NodeMode::Public);
        let broken = Settings { node_mode: NodeMode::Custom, custom_url: Some("broken".into()), ..s };
        assert_eq!(broken.rpc_config(), c);
    }

    #[test]
    fn public_gateway_pacing_covers_custom_aliases() {
        assert!(public_gateway(&public_config(Network::Mainnet).unwrap()));
        assert!(public_gateway(&RpcConfig::custom("https://RPC.ZECNERO.ORG.:443/path").unwrap()));
        assert!(!public_gateway(&RpcConfig::custom("https://rpc.zecnero.org.example.com").unwrap()));
        assert!(!public_gateway(&Settings::default().rpc_config()));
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
    fn fresh_install_starts_on_mainnet_and_offers_testnet() {
        let s = Settings::default();
        let offered: Vec<Network> = s.view().networks.iter().map(|n| n.0).collect();
        let node = s.rpc_config();
        assert_eq!((s.network, node.mode, node.url.as_str()), (Network::Mainnet, NodeMode::OwnNode, "http://127.0.0.1:8732"));
        if cfg!(mobile) {
            assert_eq!(offered, vec![Network::Mainnet, Network::Testnet]);
        } else {
            assert_eq!(offered, vec![Network::Mainnet, Network::Testnet, Network::Regtest]);
        }
        assert!(s.view().networks.iter().all(|(n, url)| url.is_empty() == (*n == Network::Regtest)));
        let mut v = own_view(Network::Mainnet, 8732, "");
        assert_eq!(config_from_view(&v).unwrap().url, "http://127.0.0.1:8732");
        v.node_mode = NodeMode::Public;
        assert_eq!(config_from_view(&v).unwrap().url, MAINNET_NODE_URL);
        v.network = Network::Testnet;
        assert_eq!(config_from_view(&v).unwrap().url, zecnero_wallet::PUBLIC_NODE_URL);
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
    fn each_network_keeps_its_own_node() {
        let mut s = Settings { node_mode: NodeMode::Public, ..Settings::default() };
        let mut testnet = own_view(Network::Testnet, 0, "");
        testnet.node_mode = NodeMode::Custom;
        testnet.custom_url = "https://testnet-node.example.org".into();
        s.apply(testnet).unwrap();
        // Mainnet was left on its public node; the Testnet's node does not come along.
        let mainnet = s.view_for(Network::Mainnet);
        assert_eq!((mainnet.node_mode, mainnet.custom_url.as_str()), (NodeMode::Public, ""));
        s.apply(mainnet).unwrap();
        assert_eq!((s.rpc_config().url.as_str(), s.custom_url.as_deref()), (MAINNET_NODE_URL, None));
        s.apply(own_view(Network::Regtest, 18232, "")).unwrap();
        let dir = std::env::temp_dir().join(format!("zmr-gui-networks-{}", std::process::id()));
        s.save(&dir).unwrap();
        let mut s = Settings::load(&dir);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(s.view_for(Network::Mainnet).node_mode, NodeMode::Public);
        let testnet = s.view_for(Network::Testnet);
        assert_eq!(
            (testnet.node_mode, testnet.custom_url.as_str()),
            (NodeMode::Custom, "https://testnet-node.example.org")
        );
        s.apply(testnet).unwrap();
        assert_eq!(s.rpc_config().url, "https://testnet-node.example.org");
        assert_eq!(s.view_for(Network::Regtest).rpc_port, 18232);
        let others: Vec<Network> = s.other_networks.iter().map(|n| n.network).collect();
        assert_eq!(others, [Network::Mainnet, Network::Regtest]);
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
        // A fresh install is on Mainnet; from there, Testnet would be a switch.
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
        assert_eq!(back.node_mode, NodeMode::OwnNode);
        let _ = fs::remove_dir_all(&dir);
    }
}
