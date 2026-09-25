//! GUI settings, kept in `gui-settings.json` in the app config directory.
//!
//! This file holds no secrets: the network, how to reach the node, and
//! which wallet files have finished the backup check. Once a wallet is
//! open, the RPC settings are also written into the wallet file through
//! `Wallet::set_rpc_config`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zecnero_wallet::{Network, RpcConfig};

const FILE: &str = "gui-settings.json";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub network: Network,
    /// `None` means the network's default RPC port.
    pub rpc_port: Option<u16>,
    /// `None` means the default cookie path for the network.
    pub cookie_path: Option<String>,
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

impl Default for Settings {
    fn default() -> Self {
        Settings {
            network: Network::Testnet,
            rpc_port: None,
            cookie_path: None,
            allow_unshielded_coinbase: false,
            verified: Vec::new(),
        }
    }
}

/// What the settings page shows and sends back.
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub network: Network,
    pub rpc_port: u16,
    pub cookie_path: String,
    #[serde(default)]
    pub allow_unshielded_coinbase: bool,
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

    pub fn rpc_config(&self) -> RpcConfig {
        let mut cfg = RpcConfig::default_for(self.network);
        if let Some(port) = self.rpc_port {
            cfg.url = format!("http://127.0.0.1:{port}");
        }
        if let Some(p) = self.cookie_path.as_deref().filter(|p| !p.trim().is_empty()) {
            cfg.cookie_path = Some(PathBuf::from(p.trim()));
        }
        cfg
    }

    pub fn view(&self) -> SettingsView {
        let cfg = self.rpc_config();
        SettingsView {
            network: self.network,
            rpc_port: port_of(&cfg.url).unwrap_or(0),
            cookie_path: cfg
                .cookie_path
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            allow_unshielded_coinbase: self.allow_unshielded_coinbase,
        }
    }

    pub fn apply(&mut self, v: SettingsView) -> Result<(), String> {
        if v.rpc_port == 0 {
            return Err("Port must be a number from 1 to 65535.".into());
        }
        // Switching network turns the debug option off again.
        self.allow_unshielded_coinbase = v.network == self.network && v.allow_unshielded_coinbase;
        self.network = v.network;
        let default = Settings {
            network: v.network,
            ..Settings::default()
        }
        .view();
        self.rpc_port = (v.rpc_port != default.rpc_port).then_some(v.rpc_port);
        let cookie = v.cookie_path.trim().to_string();
        self.cookie_path = (!cookie.is_empty() && cookie != default.cookie_path).then_some(cookie);
        Ok(())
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

fn port_of(url: &str) -> Option<u16> {
    url.rsplit(':').next()?.trim_end_matches('/').parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_override_is_loopback() {
        let s = Settings {
            rpc_port: Some(28732),
            ..Settings::default()
        };
        assert_eq!(s.rpc_config().url, "http://127.0.0.1:28732");
    }

    #[test]
    fn wsl_cookie_path_is_kept_verbatim() {
        let mut s = Settings::default();
        let p = r"\\wsl$\Ubuntu\home\coco\.cache\zebra\.cookie";
        s.apply(SettingsView {
            network: Network::Regtest,
            rpc_port: 18232,
            cookie_path: p.into(),
            allow_unshielded_coinbase: false,
        })
        .unwrap();
        assert_eq!(s.rpc_config().cookie_path.unwrap(), PathBuf::from(p));
        assert_eq!(s.view().rpc_port, 18232);
    }

    #[test]
    fn coinbase_option_is_off_by_default_and_after_a_network_switch() {
        let mut s = Settings::default();
        assert!(!s.allow_unshielded_coinbase);
        let v = |network, on| SettingsView {
            network,
            rpc_port: 18732,
            cookie_path: String::new(),
            allow_unshielded_coinbase: on,
        };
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
        let _ = fs::remove_dir_all(&dir);
    }
}
