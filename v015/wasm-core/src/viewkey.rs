//! Viewing keys: export (ZIP-316 unified full and incoming viewing keys, the ZIP-32 Sapling
//! extended full viewing key) and import, for watch-only wallets (API v4.2).
//!
//! Encodings, all with Zecnero's prefixes from the vendored zcash_protocol constants:
//!
//! | key | Mainnet | Testnet | Regtest |
//! |---|---|---|---|
//! | unified full viewing key (UFVK, ZIP-316) | `nuview1…` | `nuviewtest1…` | `nuviewregtest1…` |
//! | unified incoming viewing key (UIVK, ZIP-316) | `nuivk1…` | `nuivktest1…` | `nuivkregtest1…` |
//! | Sapling extended full viewing key (ZIP-32) | `nxviews1…` | `nxviewtestsapling1…` | `nxviewregtestsapling1…` |
//! | Sapling incoming viewing key (spec "Sapling Encodings") | `nivks1…` | `nivktestsapling1…` | `nivkregtestsapling1…` |
//!
//! The HRPs are those of the vendored zcash_protocol constants, except the Sapling incoming
//! viewing key's, which zcash_protocol does not carry: Mainnet and Testnet from the spec's
//! table ("Sapling Encodings", `sec:addressencodings`), Regtest by the same pattern as the
//! other Regtest prefixes. A bare Sapling `ivk` (32 bytes) has no diversifier key, so it can
//! decrypt deposits but can neither make addresses nor say which diversified address was paid:
//! it is exported for other tools, and a watch-only wallet imports the unified incoming viewing
//! key instead (also offered with only its Sapling item: diversifier key and `ivk`, ZIP-316).
//!
//! The keys are those of account 0 (`m_Sapling/32'/coin_type'/0'`, `m_Orchard/32'/coin_type'/0'`;
//! coin type 8733 on Mainnet, 1 on Testnet and Regtest). The transparent (mining) key is not
//! part of any export: transparent addresses only receive coinbase on Zecnero, and an exchange
//! never takes transparent deposits.
//!
//! Mainnet is Orchard only (API v4.3): its keys carry only the Orchard item, it has no Sapling
//! forms, and an imported Mainnet key is used for its Orchard item alone.
//!
//! What each key reveals:
//! - **Full viewing key** (UFVK or Sapling extfvk): every incoming payment (amount, memo,
//!   receiving address) and every outgoing payment (recipient, amount, memo) of the account,
//!   and which notes are spent, so the exact balance. Not the power to spend.
//! - **Incoming viewing key** (UIVK): incoming payments to the account's external addresses
//!   (amount, memo, receiving address) only. Not spends, change, outgoing payments or the
//!   balance after spends. Not the power to spend.

use orchard::keys::{
    FullViewingKey as OrchardFvk, IncomingViewingKey as OrchardIvk,
    OutgoingViewingKey as OrchardOvk, Scope as OScope,
};
use sapling::keys::{NullifierDerivingKey, OutgoingViewingKey, PreparedIncomingViewingKey};
use sapling::zip32::{
    DiversifiableFullViewingKey, ExtendedFullViewingKey, IncomingViewingKey as SaplingIvk,
};
use sapling::PaymentAddress;
use serde::{Deserialize, Serialize};
use zcash_address::unified::{self, Container, Encoding};
use zcash_protocol::consensus::{NetworkConstants, NetworkType, Parameters};
use zip32::Scope;

use crate::error::{Result, WalletError};
use crate::params::Network;

/// A wallet's Sapling viewing capability.
// One per wallet: the size difference between the variants does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum SaplingView {
    /// Full viewing key: both scopes, nullifiers, outgoing recovery.
    Full(DiversifiableFullViewingKey),
    /// Incoming viewing key: external scope only, no nullifiers.
    Incoming(SaplingIvk),
}

/// A wallet's Orchard viewing capability.
#[derive(Clone, Debug)]
pub enum OrchardView {
    Full(OrchardFvk),
    Incoming(OrchardIvk),
}

/// Viewing keys of one account: what a scan, the address book and the history need. A
/// seeded wallet has full keys for both pools; a watch-only wallet has what was imported.
#[derive(Clone, Debug)]
pub struct ViewingKeys {
    pub sapling: Option<SaplingView>,
    pub orchard: Option<OrchardView>,
}

/// What a watch-only wallet can see (API v4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewScope {
    /// A full viewing key: incoming, outgoing, spends and the exact balance.
    Full,
    /// An incoming viewing key: incoming payments to external addresses only.
    Incoming,
}

/// The encodings of one account's viewing keys, as `export` returns them (API v4.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewingKeyExport {
    pub network: Network,
    /// ZIP-316 unified full viewing key: Sapling and Orchard items (`nuview1…`). `None` for a
    /// watch-only wallet imported from an incoming viewing key.
    pub ufvk: Option<String>,
    /// ZIP-316 unified incoming viewing key: Sapling and Orchard items (`nuivk1…`).
    pub uivk: String,
    /// ZIP-32 Sapling extended full viewing key (`nxviews1…`), the zcashd
    /// `z_exportviewingkey` format. Only from a seeded wallet (it carries the chain code), or
    /// from a watch-only wallet imported from one.
    pub sapling_extfvk: Option<String>,
    /// The Sapling incoming viewing key as a UIVK with only its Sapling item (`nuivk1…`): the
    /// Sapling-only key a watch-only wallet can import.
    pub sapling_uivk: Option<String>,
    /// The bare Sapling incoming viewing key in the spec's encoding (`nivks1…`). It cannot make
    /// addresses or attribute deposits to them, so watch-only wallets do not import it.
    pub sapling_ivk: Option<String>,
}

/// HRP of a bare Sapling incoming viewing key (spec "Sapling Encodings").
pub fn sapling_ivk_hrp(network: Network) -> &'static str {
    match network {
        Network::Mainnet => "nivks",
        Network::Testnet => "nivktestsapling",
        Network::Regtest => "nivkregtestsapling",
    }
}

/// HRP of a bare (non-extended) Sapling full viewing key (spec "Sapling Encodings").
fn sapling_fvk_hrp(network: Network) -> &'static str {
    match network {
        Network::Mainnet => "nviews",
        Network::Testnet => "nviewtestsapling",
        Network::Regtest => "nviewregtestsapling",
    }
}

fn net_type(network: Network) -> NetworkType {
    network.params().network_type()
}

fn bad(m: impl Into<String>) -> WalletError {
    WalletError::InvalidKey(m.into())
}

impl ViewingKeys {
    /// Full keys of a seeded wallet.
    pub fn full(dfvk: DiversifiableFullViewingKey, ofvk: OrchardFvk) -> ViewingKeys {
        ViewingKeys {
            sapling: Some(SaplingView::Full(dfvk)),
            orchard: Some(OrchardView::Full(ofvk)),
        }
    }

    /// The full Orchard key alone: a seeded wallet on a network without Sapling (Mainnet).
    pub fn orchard_only(ofvk: OrchardFvk) -> ViewingKeys {
        ViewingKeys {
            sapling: None,
            orchard: Some(OrchardView::Full(ofvk)),
        }
    }

    /// Full or incoming. A key that is full in one pool and incoming in the other does not
    /// exist in either encoding, so one answer covers both pools.
    pub fn scope(&self) -> ViewScope {
        let full = matches!(self.sapling, Some(SaplingView::Full(_)) | None)
            && matches!(self.orchard, Some(OrchardView::Full(_)) | None);
        if full {
            ViewScope::Full
        } else {
            ViewScope::Incoming
        }
    }

    /// The Sapling full viewing key, if this is one.
    pub fn sapling_dfvk(&self) -> Option<&DiversifiableFullViewingKey> {
        match &self.sapling {
            Some(SaplingView::Full(d)) => Some(d),
            _ => None,
        }
    }

    /// The Orchard full viewing key, if this is one.
    pub fn orchard_fvk(&self) -> Option<&OrchardFvk> {
        match &self.orchard {
            Some(OrchardView::Full(f)) => Some(f),
            _ => None,
        }
    }

    /// Prepared Sapling IVKs to trial-decrypt with: external and internal for a full key,
    /// external only for an incoming key.
    pub fn sapling_ivks(&self) -> Vec<(Scope, PreparedIncomingViewingKey)> {
        match &self.sapling {
            Some(SaplingView::Full(d)) => vec![
                (
                    Scope::External,
                    PreparedIncomingViewingKey::new(&d.to_ivk(Scope::External)),
                ),
                (
                    Scope::Internal,
                    PreparedIncomingViewingKey::new(&d.to_ivk(Scope::Internal)),
                ),
            ],
            Some(SaplingView::Incoming(i)) => vec![(Scope::External, i.prepare())],
            None => vec![],
        }
    }

    /// Sapling nullifier deriving key of `scope` (full keys only).
    pub fn sapling_nk(&self, scope: Scope) -> Option<NullifierDerivingKey> {
        self.sapling_dfvk().map(|d| d.to_nk(scope))
    }

    /// Sapling outgoing viewing key of `scope` (full keys only).
    pub fn sapling_ovk(&self, scope: Scope) -> Option<OutgoingViewingKey> {
        self.sapling_dfvk().map(|d| d.to_ovk(scope))
    }

    /// Orchard IVKs to trial-decrypt with, with their scopes.
    pub fn orchard_ivks(&self) -> Vec<(OScope, OrchardIvk)> {
        match &self.orchard {
            Some(OrchardView::Full(f)) => vec![
                (OScope::External, f.to_ivk(OScope::External)),
                (OScope::Internal, f.to_ivk(OScope::Internal)),
            ],
            Some(OrchardView::Incoming(i)) => vec![(OScope::External, i.clone())],
            None => vec![],
        }
    }

    /// Orchard outgoing viewing keys (full keys only).
    pub fn orchard_ovks(&self) -> Vec<OrchardOvk> {
        self.orchard_fvk()
            .map(|f| vec![f.to_ovk(OScope::External), f.to_ovk(OScope::Internal)])
            .unwrap_or_default()
    }

    /// The external Sapling address at the first valid diversifier index >= `j`.
    pub fn sapling_address_from(&self, j: u128) -> Result<(u128, PaymentAddress)> {
        let idx = zip32::DiversifierIndex::try_from(j)
            .map_err(|_| WalletError::Internal("diversifier index".into()))?;
        let found = match &self.sapling {
            Some(SaplingView::Full(d)) => d.find_address(idx),
            Some(SaplingView::Incoming(i)) => i.find_address(idx),
            None => {
                return Err(WalletError::WatchOnly(
                    "this watch-only wallet has no Sapling key".into(),
                ))
            }
        };
        let (i, a) = found.ok_or_else(|| WalletError::Internal("no diversifier found".into()))?;
        Ok((u128::from(i), a))
    }

    /// The external Orchard address at diversifier index `j` (every index is valid).
    pub fn orchard_address(&self, j: u128) -> Option<orchard::Address> {
        let idx = zip32::DiversifierIndex::try_from(j).ok()?;
        match &self.orchard {
            Some(OrchardView::Full(f)) => Some(f.address_at(idx, OScope::External)),
            Some(OrchardView::Incoming(i)) => Some(i.address_at(idx)),
            None => None,
        }
    }

    /// Diversifier index and scope of one of this account's Sapling addresses.
    pub fn sapling_index_of(&self, a: &PaymentAddress) -> Option<(u128, Scope)> {
        match &self.sapling {
            Some(SaplingView::Full(d)) => d.decrypt_diversifier(a).map(|(j, s)| (u128::from(j), s)),
            Some(SaplingView::Incoming(i)) => i
                .decrypt_diversifier(a)
                .map(|j| (u128::from(j), Scope::External)),
            None => None,
        }
    }

    /// Diversifier index and scope of one of this account's Orchard addresses.
    pub fn orchard_index_of(&self, a: &orchard::Address) -> Option<(u128, OScope)> {
        for (scope, ivk) in self.orchard_ivks() {
            if let Some(j) = ivk.diversifier_index(a) {
                return Some((u128::from(j), scope));
            }
        }
        None
    }

    /// The Sapling change (internal) address, full keys only.
    pub fn sapling_change_address(&self) -> Option<PaymentAddress> {
        self.sapling_dfvk().map(|d| d.change_address().1)
    }

    /// The Orchard change (internal) address, full keys only.
    pub fn orchard_change_address(&self) -> Option<orchard::Address> {
        self.orchard_fvk()
            .map(|f| f.address_at(0u32, OScope::Internal))
    }

    /// ZIP-316 unified full viewing key, if both parts are full keys.
    pub fn encode_ufvk(&self, network: Network) -> Option<String> {
        if self.scope() != ViewScope::Full {
            return None;
        }
        let mut items = vec![];
        if let Some(f) = self.orchard_fvk() {
            items.push(unified::Fvk::Orchard(f.to_bytes()));
        }
        if let Some(d) = self.sapling_dfvk() {
            items.push(unified::Fvk::Sapling(d.to_bytes()));
        }
        unified::Ufvk::try_from_items(items)
            .ok()
            .map(|u| u.encode(&net_type(network)))
    }

    fn sapling_ivk(&self) -> Option<SaplingIvk> {
        match &self.sapling {
            Some(SaplingView::Full(d)) => Some(d.to_external_ivk()),
            Some(SaplingView::Incoming(i)) => Some(i.clone()),
            None => None,
        }
    }

    fn orchard_ivk(&self) -> Option<OrchardIvk> {
        match &self.orchard {
            Some(OrchardView::Full(f)) => Some(f.to_ivk(OScope::External)),
            Some(OrchardView::Incoming(i)) => Some(i.clone()),
            None => None,
        }
    }

    /// ZIP-316 unified incoming viewing key (external scope).
    pub fn encode_uivk(&self, network: Network) -> Result<String> {
        let mut items = vec![];
        if let Some(i) = self.orchard_ivk() {
            items.push(unified::Ivk::Orchard(i.to_bytes()));
        }
        if let Some(i) = self.sapling_ivk() {
            items.push(unified::Ivk::Sapling(i.to_bytes()));
        }
        let u = unified::Uivk::try_from_items(items)
            .map_err(|e| WalletError::Internal(format!("unified IVK: {e}")))?;
        Ok(u.encode(&net_type(network)))
    }

    /// The Sapling incoming viewing key as a UIVK with only a Sapling item.
    pub fn encode_sapling_uivk(&self, network: Network) -> Option<String> {
        let i = self.sapling_ivk()?;
        unified::Uivk::try_from_items(vec![unified::Ivk::Sapling(i.to_bytes())])
            .ok()
            .map(|u| u.encode(&net_type(network)))
    }

    /// The bare Sapling incoming viewing key, `nivks1…` (32 bytes, Bech32).
    pub fn encode_sapling_ivk(&self, network: Network) -> Option<String> {
        let i = self.sapling_ivk()?;
        let hrp = bech32::Hrp::parse(sapling_ivk_hrp(network)).expect("valid HRP");
        bech32::encode::<bech32::Bech32>(hrp, &i.to_bytes()[32..]).ok()
    }

    /// The same keys reduced to incoming viewing keys (what a deposit watcher needs).
    pub fn to_incoming(&self) -> ViewingKeys {
        ViewingKeys {
            sapling: self.sapling_ivk().map(SaplingView::Incoming),
            orchard: self.orchard_ivk().map(OrchardView::Incoming),
        }
    }
}

/// Encodes a ZIP-32 Sapling extended full viewing key with the network's HRP (Bech32, as
/// zcashd's `z_exportviewingkey`).
pub fn encode_sapling_extfvk(network: Network, xfvk: &ExtendedFullViewingKey) -> String {
    let mut v = vec![];
    xfvk.write(&mut v).expect("vec write");
    let hrp = bech32::Hrp::parse(network.params().hrp_sapling_extended_full_viewing_key())
        .expect("valid HRP");
    bech32::encode::<bech32::Bech32>(hrp, &v).expect("length within Bech32 limits")
}

/// What `decode` found.
#[derive(Clone, Debug)]
pub struct DecodedKey {
    pub keys: ViewingKeys,
    /// "ufvk", "uivk" or "sapling-extfvk".
    pub encoding: &'static str,
}

/// Parses a viewing key of `network`: a unified full or incoming viewing key, or a Sapling
/// extended full viewing key. Refuses Zcash keys, other Zecnero networks' keys, spending keys
/// and keys with no shielded item this wallet can scan.
pub fn decode(network: Network, s: &str) -> Result<DecodedKey> {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    if lower.contains("secret") {
        return Err(bad("this is a spending key, not a viewing key; a watch-only wallet never holds a spending key"));
    }
    for (p, what) in [
        ("uview", "unified full viewing key"),
        ("uivk", "unified incoming viewing key"),
        ("zxview", "Sapling viewing key"),
    ] {
        if lower.starts_with(p) {
            return Err(bad(format!(
                "this is a Zcash {what}; Zecnero viewing keys start with nuview, nuivk or nxview (see `viewing-key`)"
            )));
        }
    }
    let want = net_type(network);
    let found_name = |n: NetworkType| match n {
        NetworkType::Main => "Mainnet",
        NetworkType::Test => "Testnet",
        NetworkType::Regtest => "Regtest",
    };
    if let Ok((net, ufvk)) = unified::Ufvk::decode(s) {
        if net != want {
            return Err(WalletError::WrongNetwork {
                expected: network,
                found: found_name(net).into(),
            });
        }
        let mut k = ViewingKeys {
            sapling: None,
            orchard: None,
        };
        for item in ufvk.items() {
            match item {
                unified::Fvk::Sapling(b) => {
                    k.sapling = Some(SaplingView::Full(
                        DiversifiableFullViewingKey::from_bytes(&b)
                            .ok_or_else(|| bad("invalid Sapling item"))?,
                    ))
                }
                unified::Fvk::Orchard(b) => {
                    k.orchard = Some(OrchardView::Full(
                        OrchardFvk::from_bytes(&b).ok_or_else(|| bad("invalid Orchard item"))?,
                    ))
                }
                // Transparent (mining) and unknown items are not scanned.
                _ => {}
            }
        }
        return checked(network, k, "ufvk");
    }
    if let Ok((net, uivk)) = unified::Uivk::decode(s) {
        if net != want {
            return Err(WalletError::WrongNetwork {
                expected: network,
                found: found_name(net).into(),
            });
        }
        let mut k = ViewingKeys {
            sapling: None,
            orchard: None,
        };
        for item in uivk.items() {
            match item {
                unified::Ivk::Sapling(b) => {
                    k.sapling = Some(SaplingView::Incoming(
                        Option::from(SaplingIvk::from_bytes(&b))
                            .ok_or_else(|| bad("invalid Sapling item"))?,
                    ))
                }
                unified::Ivk::Orchard(b) => {
                    k.orchard = Some(OrchardView::Incoming(
                        Option::from(OrchardIvk::from_bytes(&b))
                            .ok_or_else(|| bad("invalid Orchard item"))?,
                    ))
                }
                _ => {}
            }
        }
        return checked(network, k, "uivk");
    }
    if let Ok(parsed) = bech32::primitives::decode::CheckedHrpstring::new::<bech32::Bech32>(s) {
        let hrp = parsed.hrp().to_string();
        for n in [Network::Mainnet, Network::Testnet, Network::Regtest] {
            if hrp == sapling_ivk_hrp(n) || hrp == sapling_fvk_hrp(n) {
                return Err(bad(format!(
                    "a bare Sapling {} key ({hrp}…) has no diversifier key, so a watch-only wallet could neither make \
                     deposit addresses nor attribute deposits to them; import the unified {} viewing key \
                     (`viewing-key{}` on the wallet that holds the seed) instead",
                    if hrp.starts_with("nivk") { "incoming viewing" } else { "full viewing" },
                    if hrp.starts_with("nivk") { "incoming" } else { "full" },
                    if hrp.starts_with("nivk") { " --incoming" } else { "" },
                )));
            }
            if hrp == n.params().hrp_sapling_extended_full_viewing_key() {
                if n != network {
                    return Err(WalletError::WrongNetwork {
                        expected: network,
                        found: n.to_string(),
                    });
                }
                let bytes: Vec<u8> = parsed.byte_iter().collect();
                let x = ExtendedFullViewingKey::read(&bytes[..])
                    .map_err(|_| bad("invalid Sapling extended full viewing key"))?;
                let k = ViewingKeys {
                    sapling: Some(SaplingView::Full(x.to_diversifiable_full_viewing_key())),
                    orchard: None,
                };
                return checked(network, k, "sapling-extfvk");
            }
        }
    }
    Err(bad(
        "not a Zecnero viewing key (expected nuview…, nuivk… or nxview…)",
    ))
}

fn checked(network: Network, mut k: ViewingKeys, encoding: &'static str) -> Result<DecodedKey> {
    // No Sapling note can exist on a network without Sapling: its Sapling item is not scanned.
    if !network.sapling_allowed_at(1) {
        k.sapling = None;
        if k.orchard.is_none() {
            return Err(bad(format!(
                "Zecnero {network} is Orchard only and this key has no Orchard item; import the unified viewing key \
                 (`viewing-key`) of a {network} wallet"
            )));
        }
    }
    if k.sapling.is_none() && k.orchard.is_none() {
        return Err(bad(
            "the key has no Sapling or Orchard item; transparent viewing keys are not supported",
        ));
    }
    Ok(DecodedKey { keys: k, encoding })
}

/// The warnings the CLI prints before a viewing key (API v4.2).
pub const FULL_KEY_WARNING: &str = "A FULL viewing key shows everything this wallet receives and sends: every \
incoming and outgoing amount, memo and address, and the exact balance, now and for all past and future \
transactions. It cannot spend. Anyone who has it can watch this wallet forever: give it only to systems you \
control (an exchange's cold watch-only view, an auditor), never paste it into a website, and store it like a \
password.";

pub const INCOMING_KEY_WARNING: &str = "An INCOMING viewing key shows every payment this wallet receives on its \
addresses (amount, memo, receiving address), now and for all past and future transactions. It does not show \
spends, change or outgoing payments, and it cannot spend. Use it for a deposit watcher; keep it private, as \
it reveals every deposit.";

