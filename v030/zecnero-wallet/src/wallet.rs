//! The wallet: encrypted state, address management, sync, balance, history, sending.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rand::RngCore;
use secp256k1::SecretKey;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::error::{Result, WalletError};
use crate::keys::{self, Chain, SeedPhrase};
use crate::params::{check_linked_constants, Network, COINBASE_MATURITY};
use crate::rpc::{Health, NodeMode, NodeUtxo, Rpc, RpcConfig};
use crate::sapling::TxInfo;
use crate::storage;
use crate::sync::{self, NodeView, SyncJob, SyncOutcome, WalletSyncState};
use crate::tx::{self, Coin, Plan};

mod atomic;
mod backup;
pub use atomic::{atomic_marker_hash, atomic_sale_key};

pub type Zatoshis = u64;

/// Addresses scanned past the last used one when restoring/syncing.
pub const GAP_LIMIT: u32 = 20;
/// Previews older than this are refused by `confirm_send`.
pub const PREVIEW_TTL_SECS: u64 = 600;
/// While the scan is behind the node's tip, `finish_sync` saves at most this often.
const SAVE_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Serialize, Deserialize)]
struct ImportedKey {
    secret_hex: String,
    address: String,
    label: Option<String>,
}

impl Drop for ImportedKey {
    fn drop(&mut self) {
        self.secret_hex.zeroize();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct PendingTx {
    pub(crate) txid: String,
    inputs: Vec<String>,
    to: String,
    amount: u64,
    fee: u64,
    change: u64,
    change_address: Option<String>,
    pub(crate) expiry_height: u32,
    created: u64,
    /// Sapling notes this transaction spends (nullifiers), locked until it settles.
    #[serde(default)]
    nullifiers: Vec<String>,
    /// Sapling change value (to our internal address), shown as pending.
    #[serde(default)]
    shielded_change: u64,
    /// Orchard change value (to our internal address), shown as pending. Wallet file v2.
    #[serde(default)]
    orchard_change: u64,
    /// The signed transaction, hex, so that a sync can broadcast it again when the node has
    /// dropped it. Empty until the caller broadcasts it, and for a send signed by an older
    /// wallet.
    #[serde(default)]
    raw_hex: String,
    // Public recovery is restricted to the seller or reviewed PIN1 outputs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    atomic_sale: bool,
    // Older records and ordinary Z identity sales have no PIN1 metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pin: Option<atomic::PinPending>,
}

/// A watch-only wallet's key (API v4.2): the viewing key as imported. Such a file has no
/// `seed_phrase`, so a wallet before v4.2 refuses to open it ("missing field") instead of
/// misreading it.
#[derive(Serialize, Deserialize)]
pub(crate) struct WatchOnlyData {
    pub(crate) viewing_key: String,
    /// "ufvk", "uivk" or "sapling-extfvk".
    pub(crate) encoding: String,
    pub(crate) imported: u64,
}

impl Drop for WatchOnlyData {
    fn drop(&mut self) {
        self.viewing_key.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct WalletData {
    /// Empty (and left out of the file) for a watch-only wallet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    seed_phrase: String,
    pub(crate) network: Network,
    pub(crate) rpc: RpcConfig,
    next_external: u32,
    next_internal: u32,
    #[serde(default)]
    imported: Vec<ImportedKey>,
    #[serde(default)]
    labels: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) pending: Vec<PendingTx>,
    /// Local V2 holds survive restarts even if Community is closed. This
    /// registry is encrypted with the wallet and never sent to a node.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    atomic_orders: BTreeMap<String, atomic::Protection>,
    #[serde(default)]
    coinbase_cache: BTreeMap<String, bool>,
    /// Sapling scan state (absent in v1 files: created on open with birthday 1).
    #[serde(default)]
    pub(crate) sapling: Option<crate::sapling::SaplingState>,
    /// Transparent state from the last sync (absent in files before API v3).
    #[serde(default)]
    transparent: TransparentState,
    /// Watch-only wallets (API v4.2): the imported viewing key, instead of a seed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) watch_only: Option<WatchOnlyData>,
    /// Exchange tooling (API v4.2): the deposit address book and withdrawal records.
    #[serde(
        default,
        skip_serializing_if = "crate::exchange::ExchangeData::is_empty"
    )]
    pub(crate) exchange: crate::exchange::ExchangeData,
    /// When `create` made the seed, Unix seconds (API v4.8). Absent for a restored or
    /// watch-only wallet and in files from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created: Option<u64>,

    // v1.x files also carry `regtest_coinbase_spendable`; serde ignores it. The
    // unshielded-coinbase exception is now per session (`set_allow_unshielded_coinbase`).
}

/// The wallet's transparent coins and transactions as of the node tip `height`, kept in the
/// file so balance and history show at once, without a node.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
struct TransparentState {
    /// Node tip at the last refresh (0: never refreshed).
    height: u32,
    utxos: Vec<StoredUtxo>,
    /// Transactions of the wallet's transparent addresses, by txid.
    txs: BTreeMap<String, TxInfo>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct StoredUtxo {
    #[serde(flatten)]
    node: NodeUtxo,
    coinbase: bool,
}

impl Drop for WalletData {
    fn drop(&mut self) {
        self.seed_phrase.zeroize();
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressKind {
    Receive,
    Change,
    Imported,
    /// A Sapling shielded address (API v2.1).
    Sapling,
    /// A unified address: an Orchard receiver, and a Sapling one where the network has Sapling
    /// (API v4). No transparent receiver since API v4.3: transparent addresses only receive
    /// mined coins, so payers never see one.
    Unified,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AddressInfo {
    pub address: String,
    pub kind: AddressKind,
    pub index: Option<u32>,
    pub path: Option<String>,
    pub label: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Balance {
    pub tip_height: u32,
    pub spendable: Zatoshis,
    pub immature: Zatoshis,
    pub coinbase_shield_only: Zatoshis,
    pub pending_incoming: Zatoshis,
    /// Sapling notes with at least one confirmation, not locked by a pending send (v2.1).
    pub shielded_spendable: Zatoshis,
    /// Sapling change of our own unconfirmed sends (v2.1).
    pub shielded_pending: Zatoshis,
    /// Confirmed Orchard funds available for ordinary sends, excluding V2 holds.
    #[serde(default)]
    pub orchard_spendable: Zatoshis,
    /// Confirmed Orchard funds reserved for V2 settlement, excluding pending inputs.
    #[serde(default)]
    pub atomic_protected: Zatoshis,
    /// Orchard change (and shielded amounts) of our own unconfirmed sends (v4).
    #[serde(default)]
    pub orchard_pending: Zatoshis,
    /// Sapling notes that can never be spent: the network is Orchard only from the next block
    /// (the Testnet from NU2). Not in `shielded_spendable` or `total` (v4.4).
    #[serde(default)]
    pub sapling_frozen: Zatoshis,
    /// Everything that can still be spent: transparent parts plus shielded parts.
    pub total: Zatoshis,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub txid: String,
    pub height: Option<u32>,
    pub confirmations: u32,
    pub time: Option<i64>,
    pub net: i64,
    pub fee: Option<Zatoshis>,
    pub is_coinbase: bool,
    pub counterparties: Vec<String>,
    /// The transaction moved Sapling funds of this wallet (v2.1).
    #[serde(default)]
    pub shielded: bool,
    /// Text memos received in this transaction (v2.1).
    #[serde(default)]
    pub memos: Vec<String>,
    /// Text memos this wallet sent in this transaction, once it is mined (API v4.8).
    #[serde(default)]
    pub sent_memos: Vec<String>,
    /// The transaction moved Orchard funds of this wallet (v4). `shielded` is set too.
    #[serde(default)]
    pub orchard: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SendPreview {
    pub id: String,
    pub to: String,
    pub amount: Zatoshis,
    pub fee: Zatoshis,
    pub change: Zatoshis,
    pub change_address: Option<String>,
    pub inputs: u32,
    pub total_in: Zatoshis,
    pub dust_added_to_fee: Zatoshis,
    pub is_sweep: bool,
    pub expiry_height: u32,
    /// "transparent", "shield" (mined/transparent coins into a shielded pool), "shielded"
    /// (spends shielded notes), "move" (Sapling notes into the wallet's own Orchard address,
    /// `preview_move_to_orchard`, v4.4) or "consolidate" (Orchard notes into one at the wallet's
    /// own Orchard address, `preview_send_split`, v4.7) or "atomic" (one publicly recoverable seller output).
    #[serde(default)]
    pub kind: String,
    /// Memo text for a Sapling recipient. v2.1.
    #[serde(default)]
    pub memo: Option<String>,
    /// Number of shielded notes spent, Sapling and Orchard (inputs counts transparent
    /// inputs). v2.1; Orchard notes counted since v4.
    #[serde(default)]
    pub notes: u32,
    /// Of `notes`, how many are Orchard notes. v4.
    #[serde(default)]
    pub orchard_notes: u32,
    /// The pool that receives the shielded amount of a shield and the change: "sapling",
    /// "orchard", or empty for a transparent send. v4.
    #[serde(default)]
    pub own_pool: String,
    /// Every payment of a multi-recipient send, in output order; empty for a
    /// single-recipient preview. `to` is then the first recipient and `amount` the total.
    /// v2.4.
    #[serde(default)]
    pub recipients: Vec<Payment>,
    /// Transparent coins a sweep or a shield left out, each worth less than the 5,000-zat
    /// ZIP-317 fee it would add (`tx::set_aside_uneconomic`). They stay in the wallet. v4.6.
    #[serde(default)]
    pub skipped: Vec<Coin>,
    /// Orchard actions of the transaction, padded (`shield::orchard_actions`): its proof's
    /// size, for `shield::orchard_build_estimate`. 0 without an Orchard bundle. v4.7.
    #[serde(default)]
    pub orchard_actions: u32,
}

/// One payment of a multi-recipient send (API v2.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Payment {
    pub to: String,
    pub amount: Zatoshis,
    /// Memo text, for a shielded recipient only.
    #[serde(default)]
    pub memo: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SentTransaction {
    pub txid: String,
    pub preview: SendPreview,
}

/// A signed transaction that has not been broadcast (API v2.4). Its inputs are locked in
/// the wallet file, exactly as for a sent one, until it confirms or passes `expiry_height`.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SignedTransaction {
    pub txid: String,
    pub raw_hex: String,
    pub expiry_height: u32,
    pub preview: SendPreview,
}

/// Most recipients in one multi-recipient send. At ZIP-317 rates this stays far below the
/// fee cap.
pub const MAX_RECIPIENTS: usize = 50;

/// A send or a sweep in one or more transactions (API v4.7), each a preview of its own, so that
/// no transaction spends more than [`Wallet::split_spends`] notes: an Orchard proof grows by about
/// a second per note on a fast desktop, and by several on a phone.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SplitPreview {
    /// The transactions, to be signed in this order with `sign_send` (or `confirm_send`). Signing
    /// one restarts the `PREVIEW_TTL_SECS` of the others, so a part waits for the parts before it.
    pub parts: Vec<SendPreview>,
    /// The payment still to make once the parts are mined, when they only consolidate notes
    /// (`preview_send_split`), and about the fee it will pay. Preview it again then.
    pub then: Option<Payment>,
    pub then_fee: Zatoshis,
    /// Spendable notes a sweep left in the wallet: each worth no more than the 5,000-zat fee it
    /// would add, or past the `tx::MAX_INPUTS` notes one sweep takes. `left_value` is their total.
    pub notes_left: u32,
    pub left_value: Zatoshis,
}

impl SplitPreview {
    fn one(preview: SendPreview) -> SplitPreview {
        SplitPreview { parts: vec![preview], then: None, then_fee: 0, notes_left: 0, left_value: 0 }
    }

    /// The fee of every part together, and of the payment still to make.
    pub fn fee(&self) -> Zatoshis {
        self.parts.iter().map(|p| p.fee).sum::<Zatoshis>() + self.then_fee
    }
}

/// `total` inputs as few parts of at most `per` as can hold them, of sizes that differ by 1 at
/// most, the larger first.
fn part_sizes(total: usize, per: usize) -> Vec<usize> {
    let k = total.div_ceil(per.max(1));
    (0..k).map(|i| total / k + usize::from(i < total % k)).collect()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct NodeStatus {
    pub reachable: bool,
    pub chain: Option<String>,
    pub network_matches: bool,
    pub blocks: Option<u32>,
    pub best_block_hash: Option<String>,
    /// zecnerod's time-based estimate (tip / height expected at 75 s blocks).
    /// Information only: it stays below 1.0 whenever blocks come slower than
    /// the target (e.g. while ASERT recovers from a hashrate drop), so it must
    /// never gate anything.
    pub verification_progress: Option<f64>,
    /// Connected peers (`getpeerinfo` on your own node, `/health` on the public node).
    /// zecnerod reports no peer heights.
    #[serde(default)]
    pub peers: Option<u32>,
    /// See [`is_synced`].
    pub synced: bool,
    pub error: Option<String>,
    /// How the node is reached (API v3).
    #[serde(default)]
    pub mode: NodeMode,
    /// The public node's `/health` (API v3).
    #[serde(default)]
    pub health: Option<Health>,
    /// The node refused because of its rate limit (API v3).
    #[serde(default)]
    pub rate_limited: bool,
}

/// Whether the node can be used for sending: reachable, on the wallet's
/// network, reporting a tip, and (except on Regtest, which has no peers)
/// connected to at least one peer. Deliberately not based on
/// `verificationprogress`. zecnerod's `getpeerinfo` has no peer heights,
/// so "not behind its peers" cannot be checked beyond having peers; the
/// wallet itself always scans to the node's tip before a preview.
pub fn is_synced(reachable: bool, network_matches: bool, tip: Option<u32>, network: Network, peers: Option<u32>) -> bool {
    reachable && network_matches && tip.is_some() && (network == Network::Regtest || peers.unwrap_or(0) > 0)
}

/// [`is_synced`] for any node mode: the public node's peer count and its own "synced"
/// come from `/health`; an unknown peer count there is not held against it.
pub fn is_synced_mode(mode: NodeMode, reachable: bool, network_matches: bool, tip: Option<u32>, network: Network, peers: Option<u32>, health: Option<&Health>) -> bool {
    match mode {
        NodeMode::OwnNode => is_synced(reachable, network_matches, tip, network, peers),
        // A Regtest node never has peers, so it never reports itself synced.
        _ if network == Network::Regtest => reachable && network_matches && tip.is_some(),
        _ => {
            reachable
                && network_matches
                && tip.is_some()
                && health.and_then(|h| h.synced) != Some(false)
                && health.and_then(|h| h.peers).or(peers) != Some(0)
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SyncReport {
    pub tip_height: u32,
    pub new_addresses: u32,
    pub utxos: u32,
    /// The wallet has caught up with the node (API v3).
    #[serde(default)]
    pub done: bool,
    /// Last block scanned for Sapling notes (API v3).
    #[serde(default)]
    pub scanned_height: Option<u32>,
}

struct KeyEntry {
    sk: SecretKey,
    kind: AddressKind,
    index: Option<u32>,
}

impl Drop for KeyEntry {
    fn drop(&mut self) {
        self.sk.non_secure_erase();
    }
}

enum PlanKind {
    Transparent { plan: Plan, dest: keys::Destination, change_index: Option<u32> },
    Shielded(crate::shield::ShieldedPlan),
}

struct PreviewState {
    preview: SendPreview,
    kind: PlanKind,
    // Never derived from the memo, recipient, or other caller-supplied preview fields.
    atomic: Option<atomic::Sale>,
    // The fee payment for a hold must leave its selected purchase input available.
    reserved_nf: Option<String>,
    created: u64,
    target_height: u32,
    /// The first part's id, for every part of a [`SplitPreview`].
    group: Option<String>,
}

pub struct Wallet {
    path: PathBuf,
    passphrase: Zeroizing<String>,
    /// The file's key, derived from the passphrase when the wallet was opened or created or its
    /// passphrase changed; saves reuse it (`storage::FileKey`).
    file_key: storage::FileKey,
    pub(crate) data: WalletData,
    keys: HashMap<String, KeyEntry>,
    /// Spending keys: `None` in a watch-only wallet (API v4.2).
    sapling_keys: Option<crate::sapling::SaplingKeys>,
    orchard_keys: Option<crate::orchard_pool::OrchardKeys>,
    /// Viewing keys: derived from the seed, or the imported key of a watch-only wallet.
    pub(crate) view: crate::viewkey::ViewingKeys,
    progress: std::sync::Arc<crate::sapling::ScanProgress>,
    order: Vec<String>,
    /// What the node said in the last successful sync round.
    node: Option<NodeView>,
    /// The node passed the genesis check (redone after a node change).
    genesis_ok: bool,
    /// Bumped whenever the Sapling state is replaced locally (rescan), so a sync round
    /// that started before cannot overwrite it.
    sapling_gen: u64,
    /// When false, reads and sends use the last sync round instead of syncing first.
    auto_sync: bool,
    /// Look-ahead addresses by (chain, index): derived once per session.
    lookahead: HashMap<(u8, u32), String>,
    /// Session-only opt-in to the Testnet/Regtest unshielded-coinbase exception.
    allow_unshielded_coinbase: bool,
    /// Session-only: treat this Regtest node as shielded-only (its knob is not visible).
    force_shielded_only: bool,
    /// Session-only: treat this Regtest node as Orchard only (its knob is not visible).
    force_orchard_only: bool,
    /// Per-unlock Mainnet consent. Never serialized or included in backups.
    mail_hpke_mainnet: Option<std::sync::Arc<()>>,
    /// Exclusive lock on `<wallet>.lock`, held while this Wallet exists.
    _lock: std::fs::File,
    previews: HashMap<String, PreviewState>,
    /// Session-only: inputs of one pool that one transaction spends at most; `tx::MAX_INPUTS`
    /// until a node refuses a transaction as too large (`halve_input_cap`).
    input_cap: usize,
    /// Session-only: shielded notes one transaction of a split preview spends at most.
    split_spends: usize,
    /// When this session last wrote the file.
    saved_at: Instant,
    /// A sync round changed the wallet and left the save for later (`finish_sync`).
    unsaved: bool,
}

impl Drop for Wallet {
    fn drop(&mut self) {
        // A sync round behind the tip may have left its results for a later save (`finish_sync`).
        if self.unsaved {
            let _ = self.save();
        }
    }
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn default_wallet_path(network: Network) -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("zecnero-wallet").join(match network {
        Network::Testnet => "testnet.wallet",
        Network::Regtest => "regtest.wallet",
        Network::Mainnet => "mainnet.wallet",
    })
}

impl Wallet {
    // ------------------------------------------------------------------ lifecycle

    /// Creates a wallet with a new seed, whose scan starts at the block after the node's tip.
    /// The node is asked with retries for about 15 s; if it does not answer, or is on another
    /// network, nothing is created and its error is returned, for the caller to try again or
    /// ask the user where to start (`create_with_birthday`). Before v4.8 the scan then started
    /// at block 1 without a word.
    pub fn create(path: &Path, passphrase: &str, network: Network, rpc: RpcConfig) -> Result<(Wallet, SeedPhrase)> {
        let seed = SeedPhrase::generate();
        let w = Self::init(path, passphrase, network, rpc, &seed)?;
        Ok((w, seed))
    }

    /// As `create`, with the scan starting at `birthday` (1 scans the whole chain) and no
    /// network I/O: for when the node could not be reached and the user chose to go on.
    /// API v4.8.
    pub fn create_with_birthday(
        path: &Path,
        passphrase: &str,
        network: Network,
        rpc: RpcConfig,
        birthday: u32,
    ) -> Result<(Wallet, SeedPhrase)> {
        let seed = SeedPhrase::generate();
        let birthday = Some(birthday.max(1));
        let w = Self::init_with(path, passphrase, network, rpc, &seed, birthday, Some(now()))?;
        Ok((w, seed))
    }

    pub fn restore(path: &Path, passphrase: &str, words: &str, network: Network, rpc: RpcConfig) -> Result<Wallet> {
        let seed = SeedPhrase::parse(words)?;
        let mut w = Self::init_with(path, passphrase, network, rpc, &seed, Some(1), None)?;
        // Best effort: the wallet exists even if the node is down; sync() can run later.
        let _ = w.sync();
        Ok(w)
    }

    pub fn validate_seed_phrase(words: &str) -> Result<()> {
        SeedPhrase::parse(words).map(|_| ())
    }

    /// Restore with a Sapling birthday height: shielded scanning starts there (v2.1).
    /// Use the height of the wallet's first transaction or earlier; 1 scans everything.
    pub fn restore_with_birthday(
        path: &Path,
        passphrase: &str,
        words: &str,
        network: Network,
        rpc: RpcConfig,
        birthday: u32,
    ) -> Result<Wallet> {
        let seed = SeedPhrase::parse(words)?;
        let mut w = Self::init_with(path, passphrase, network, rpc, &seed, Some(birthday.max(1)), None)?;
        let _ = w.sync();
        Ok(w)
    }

    /// As `restore_with_birthday` (birthday 1 when `None`), without the first sync: the
    /// caller syncs, e.g. on a background thread with progress. No network I/O. API v3.
    pub fn restore_without_sync(
        path: &Path,
        passphrase: &str,
        words: &str,
        network: Network,
        rpc: RpcConfig,
        birthday: Option<u32>,
    ) -> Result<Wallet> {
        let seed = SeedPhrase::parse(words)?;
        Self::init_with(path, passphrase, network, rpc, &seed, Some(birthday.unwrap_or(1).max(1)), None)
    }

    fn init(path: &Path, passphrase: &str, network: Network, rpc: RpcConfig, seed: &SeedPhrase) -> Result<Wallet> {
        Self::init_with(path, passphrase, network, rpc, seed, None, Some(now()))
    }

    fn init_with(
        path: &Path,
        passphrase: &str,
        network: Network,
        rpc: RpcConfig,
        seed: &SeedPhrase,
        birthday: Option<u32>,
        created: Option<u64>,
    ) -> Result<Wallet> {
        check_linked_constants()?;
        rpc.validate()?;
        if passphrase.is_empty() {
            return Err(WalletError::Internal("passphrase must not be empty".into()));
        }
        if path.exists() {
            return Err(WalletError::FileExists(path.to_path_buf()));
        }
        let lock = storage::lock_wallet(path)?;
        if path.exists() {
            return Err(WalletError::FileExists(path.to_path_buf()));
        }
        let data = WalletData {
            seed_phrase: seed.phrase().to_string(),
            network,
            rpc,
            next_external: 1,
            next_internal: 0,
            imported: vec![],
            labels: BTreeMap::new(),
            pending: vec![],
            atomic_orders: BTreeMap::new(),
            coinbase_cache: BTreeMap::new(),
            sapling: None,
            transparent: TransparentState::default(),
            watch_only: None,
            exchange: Default::default(),
            created,
        };
        // New wallet: nothing can have been paid to it before the current tip, so scanning
        // starts there. Restore: the given birthday, or 1 (full scan).
        let birthday = match birthday {
            Some(b) => b,
            None => first_block_after_tip(&data.rpc, network)?,
        };
        let mut data = data;
        data.sapling = Some(crate::sapling::SaplingState::new(birthday));
        let key = storage::FileKey::new(passphrase)?;
        let mut w = Wallet::from_data(path, passphrase, key, data, lock)?;
        w.save()?;
        Ok(w)
    }

    /// Creates a watch-only wallet from a viewing key (API v4.2): a unified full viewing key
    /// (`nuview…`), a unified incoming viewing key (`nuivk…`) or a Sapling extended full
    /// viewing key (`nxview…`) of this network. The shielded scan starts at `birthday` (the
    /// height of the account's first transaction or earlier; 1 scans everything). No spending
    /// key is ever stored: every send, shield and sign is refused with `WatchOnly`. The file is
    /// encrypted with `passphrase` like any wallet file (format 2). No network I/O; the caller
    /// syncs.
    pub fn import_viewing_key(
        path: &Path,
        passphrase: &str,
        network: Network,
        rpc: RpcConfig,
        key: &str,
        birthday: u32,
    ) -> Result<Wallet> {
        check_linked_constants()?;
        rpc.validate()?;
        let decoded = crate::viewkey::decode(network, key)?;
        if passphrase.is_empty() {
            return Err(WalletError::Internal("passphrase must not be empty".into()));
        }
        if path.exists() {
            return Err(WalletError::FileExists(path.to_path_buf()));
        }
        let lock = storage::lock_wallet(path)?;
        if path.exists() {
            return Err(WalletError::FileExists(path.to_path_buf()));
        }
        let data = WalletData {
            seed_phrase: String::new(),
            network,
            rpc,
            next_external: 0,
            next_internal: 0,
            imported: vec![],
            labels: BTreeMap::new(),
            pending: vec![],
            atomic_orders: BTreeMap::new(),
            coinbase_cache: BTreeMap::new(),
            sapling: Some(crate::sapling::SaplingState::new(birthday.max(1))),
            transparent: TransparentState::default(),
            watch_only: Some(WatchOnlyData {
                viewing_key: key.trim().to_string(),
                encoding: decoded.encoding.to_string(),
                imported: now(),
            }),
            exchange: Default::default(),
            created: None,
        };
        let key = storage::FileKey::new(passphrase)?;
        let mut w = Wallet::from_data(path, passphrase, key, data, lock)?;
        w.save()?;
        Ok(w)
    }

    /// This wallet's viewing keys (API v4.2), after checking `passphrase` again as
    /// `reveal_seed` does. A seeded wallet exports its unified full and incoming viewing
    /// keys, its Sapling extended full viewing key and its Sapling-only incoming viewing key;
    /// a watch-only wallet exports what its imported key allows (an incoming one: no full
    /// keys). On a network without Sapling (Mainnet) the unified keys carry only their Orchard
    /// item and there are no Sapling forms (API v4.3). See `viewkey` for what each reveals.
    pub fn export_viewing_keys(
        &self,
        passphrase: &str,
    ) -> Result<crate::viewkey::ViewingKeyExport> {
        if !subtle_eq::ct_eq(passphrase.as_bytes(), self.passphrase.as_bytes()) {
            return Err(WalletError::WrongPassphrase);
        }
        let net = self.data.network;
        #[allow(deprecated)]
        let sapling_extfvk = match (&self.sapling_keys, &self.data.watch_only) {
            _ if !net.sapling_allowed_at(1) => None,
            (Some(k), _) => Some(crate::viewkey::encode_sapling_extfvk(
                net,
                &k.xsk.to_extended_full_viewing_key(),
            )),
            (None, Some(w)) if w.encoding == "sapling-extfvk" => Some(w.viewing_key.clone()),
            _ => None,
        };
        Ok(crate::viewkey::ViewingKeyExport {
            network: net,
            ufvk: self.view.encode_ufvk(net),
            uivk: self.view.encode_uivk(net)?,
            sapling_extfvk,
            sapling_uivk: self.view.encode_sapling_uivk(net),
            sapling_ivk: self.view.encode_sapling_ivk(net),
        })
    }

    pub fn open(path: &Path, passphrase: &str) -> Result<Wallet> {
        check_linked_constants()?;
        let lock = storage::lock_wallet(path)?;
        let (net, version, pt, key) = storage::read_with_key(path, passphrase)?;
        let data: WalletData =
            serde_json::from_slice(&pt).map_err(|e| WalletError::CorruptWalletFile(e.to_string()))?;
        if data.network != net {
            return Err(WalletError::CorruptWalletFile("network mismatch".into()));
        }
        let mut w = Wallet::from_data(path, passphrase, key, data, lock)?;
        if version < storage::VERSION {
            w.migrate_from(version)?;
        }
        Ok(w)
    }

    /// Wallet file v1 (zecnero-wallet 0.2.x) to v2. A v1 file has no Orchard tree in its scan
    /// checkpoints, so the shielded scan starts again from the wallet's birthday: that finds
    /// the Sapling notes again and any Orchard note ever sent to this seed, and builds the
    /// Orchard tree and witnesses. Keys, addresses, labels, imported keys, pending sends and
    /// the transparent state are kept. The v1 file is copied to `<wallet>.v1.bak` first, and
    /// the v2 file is written at once so no v0.2.x wallet can open it and drop Orchard state.
    fn migrate_from(&mut self, version: u32) -> Result<()> {
        if version != 1 {
            return Err(WalletError::UnsupportedWalletVersion(version));
        }
        let mut name = self.path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        name.push(".v1.bak");
        let bak = self.path.with_file_name(name);
        if !bak.exists() {
            let raw = std::fs::read(&self.path)?;
            storage::atomic_write(&bak, &raw)?;
        }
        let st = self.data.sapling.as_mut().expect("set in from_data");
        let (b, next, cur) = (st.birthday, st.next_diversifier, st.current_diversifier);
        *st = crate::sapling::SaplingState::new(b);
        st.next_diversifier = next;
        st.current_diversifier = cur;
        self.sapling_gen += 1;
        self.save()
    }

    fn from_data(
        path: &Path,
        passphrase: &str,
        file_key: storage::FileKey,
        mut data: WalletData,
        lock: std::fs::File,
    ) -> Result<Wallet> {
        if data.sapling.is_none() {
            data.sapling = Some(crate::sapling::SaplingState::new(1));
        }
        let (sapling_keys, orchard_keys, view) = match &data.watch_only {
            Some(w) => {
                let d = crate::viewkey::decode(data.network, &w.viewing_key)
                    .map_err(|e| WalletError::CorruptWalletFile(format!("watch-only key: {e}")))?;
                (None, None, d.keys)
            }
            None => {
                let seed = SeedPhrase::parse(&data.seed_phrase)?.to_seed();
                let s = crate::sapling::SaplingKeys::from_seed(data.network, &seed[..]);
                let o = crate::orchard_pool::OrchardKeys::from_seed(data.network, &seed[..])?;
                // A network without Sapling (Mainnet) scans, exports and makes addresses with
                // the Orchard key only. The Sapling spending key is still derived: the builder
                // takes it for its outgoing viewing keys, and it never pays or receives there.
                let view = if data.network.sapling_allowed_at(1) {
                    crate::viewkey::ViewingKeys::full(s.dfvk.clone(), o.fvk.clone())
                } else {
                    crate::viewkey::ViewingKeys::orchard_only(o.fvk.clone())
                };
                (Some(s), Some(o), view)
            }
        };
        let mut w = Wallet {
            path: path.to_path_buf(),
            passphrase: Zeroizing::new(passphrase.to_string()),
            file_key,
            data,
            keys: HashMap::new(),
            sapling_keys,
            orchard_keys,
            view,
            progress: Default::default(),
            order: vec![],
            node: None,
            genesis_ok: false,
            sapling_gen: 0,
            auto_sync: true,
            lookahead: HashMap::new(),
            allow_unshielded_coinbase: false,
            force_shielded_only: false,
            force_orchard_only: false,
            mail_hpke_mainnet: None,
            _lock: lock,
            previews: HashMap::new(),
            input_cap: tx::MAX_INPUTS,
            split_spends: tx::MAX_INPUTS,
            saved_at: Instant::now(),
            unsaved: false,
        };
        w.rebuild_keys()?;
        Ok(w)
    }

    fn seed(&self) -> Result<Zeroizing<[u8; 64]>> {
        self.require_spend("this needs the seed")?;
        Ok(SeedPhrase::parse(&self.data.seed_phrase)?.to_seed())
    }

    /// Whether this is a watch-only wallet (API v4.2): it has viewing keys and no seed, so it
    /// scans, shows notes, balances and history, and refuses every send, shield and sign.
    pub fn is_watch_only(&self) -> bool {
        self.data.watch_only.is_some()
    }

    /// What this wallet can see (API v4.2): `Full` for a seeded wallet or one watching a full
    /// viewing key, `Incoming` for one watching an incoming viewing key (no spends, no change,
    /// no outgoing payments).
    pub fn view_scope(&self) -> crate::viewkey::ViewScope {
        self.view.scope()
    }

    /// `WatchOnly` for a watch-only wallet.
    pub(crate) fn require_spend(&self, what: &str) -> Result<()> {
        if self.is_watch_only() {
            return Err(WalletError::WatchOnly(format!(
                "{what}, and this wallet has only a viewing key. It can show deposits and balances but never \
                 spend; send from the wallet that holds the seed."
            )));
        }
        Ok(())
    }

    fn rebuild_keys(&mut self) -> Result<()> {
        self.keys.clear();
        self.order.clear();
        if self.is_watch_only() {
            return Ok(());
        }
        let seed = self.seed()?;
        let net = self.data.network;
        for (chain, n, kind) in [
            (Chain::External, self.data.next_external, AddressKind::Receive),
            (Chain::Internal, self.data.next_internal, AddressKind::Change),
        ] {
            for i in 0..n {
                let sk = keys::derive_secret(net, &seed[..], chain, i)?;
                self.insert_key(sk, kind, Some(i));
            }
        }
        let imported: Vec<(String, String)> =
            self.data.imported.iter().map(|k| (k.secret_hex.clone(), k.address.clone())).collect();
        for (hexs, addr) in imported {
            let mut b = Zeroizing::new(hex::decode(&hexs).map_err(|_| WalletError::CorruptWalletFile("imported key".into()))?);
            let sk = SecretKey::from_slice(&b).map_err(|_| WalletError::CorruptWalletFile("imported key".into()))?;
            b.zeroize();
            let mut hexs = hexs;
            hexs.zeroize();
            if keys::address_of(net, &sk) != addr {
                return Err(WalletError::CorruptWalletFile("imported key/address mismatch".into()));
            }
            self.insert_key(sk, AddressKind::Imported, None);
        }
        Ok(())
    }

    fn insert_key(&mut self, sk: SecretKey, kind: AddressKind, index: Option<u32>) -> String {
        let addr = keys::address_of(self.data.network, &sk);
        if !self.keys.contains_key(&addr) {
            self.order.push(addr.clone());
            self.keys.insert(addr.clone(), KeyEntry { sk, kind, index });
        }
        addr
    }

    pub(crate) fn save(&mut self) -> Result<()> {
        let pt = Zeroizing::new(serde_json::to_vec(&self.data).map_err(|e| WalletError::Internal(e.to_string()))?);
        storage::write_with_key(&self.path, self.data.network, &self.file_key, &pt)?;
        self.saved_at = Instant::now();
        self.unsaved = false;
        Ok(())
    }

    pub fn verify_seed(&self, words: &str) -> bool {
        if self.is_watch_only() {
            return false;
        }
        match SeedPhrase::parse(words) {
            Ok(s) => {
                use subtle_eq::ct_eq;
                ct_eq(s.phrase().as_bytes(), self.data.seed_phrase.as_bytes())
            }
            Err(_) => false,
        }
    }

    pub fn reveal_seed(&self, passphrase: &str) -> Result<SeedPhrase> {
        if !subtle_eq::ct_eq(passphrase.as_bytes(), self.passphrase.as_bytes()) {
            return Err(WalletError::WrongPassphrase);
        }
        self.require_spend("there is no seed to show")?;
        SeedPhrase::parse(&self.data.seed_phrase)
    }

    pub fn change_passphrase(&mut self, old: &str, new: &str) -> Result<()> {
        if !subtle_eq::ct_eq(old.as_bytes(), self.passphrase.as_bytes()) {
            return Err(WalletError::WrongPassphrase);
        }
        if new.is_empty() {
            return Err(WalletError::Internal("passphrase must not be empty".into()));
        }
        // A new salt and key, so that the old passphrase opens nothing written from now on.
        let key = storage::FileKey::new(new)?;
        let prev = std::mem::replace(&mut self.passphrase, Zeroizing::new(new.to_string()));
        let prev_key = std::mem::replace(&mut self.file_key, key);
        if let Err(e) = self.save() {
            // The file still has the old passphrase: later saves of this session must keep it.
            self.passphrase = prev;
            self.file_key = prev_key;
            return Err(e);
        }
        Ok(())
    }

    pub fn network(&self) -> Network {
        self.data.network
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// When this wallet's seed was made, Unix seconds, if `create` made it (API v4.8); None
    /// for a restored or watch-only wallet and for one created before. The seed can have no
    /// coins from before then on any network, so a wallet of the same seed on another network
    /// can start its scan there (see [`birthday_at`]).
    pub fn created(&self) -> Option<u64> {
        self.data.created
    }

    // ------------------------------------------------------------------ settings

    pub fn rpc_config(&self) -> &RpcConfig {
        &self.data.rpc
    }

    pub fn set_rpc_config(&mut self, rpc: RpcConfig) -> Result<()> {
        rpc.validate()?;
        if rpc != self.data.rpc {
            self.node = None;
            self.genesis_ok = false;
        }
        self.data.rpc = rpc;
        self.save()
    }

    /// With auto-sync on (the default), `balance`, `history`, the previews and
    /// `confirm_send` sync with the node first. A caller that runs its own sync rounds
    /// (`begin_sync` / `SyncJob::run` / `finish_sync`, e.g. on a background thread) turns
    /// it off; those calls then use the last round and never touch the network. API v3.
    pub fn set_auto_sync(&mut self, on: bool) {
        self.auto_sync = on;
    }

    fn sync_if_auto(&mut self) -> Result<()> {
        if self.auto_sync {
            self.sync()?;
        }
        Ok(())
    }

    /// Opt in to spending mature transparent coinbase into transparent outputs, for this
    /// session only (never saved). Mainnet consensus forbids this (Zcash §7.1.2), so it is
    /// off by default on every network and mined coins must be shielded first. Zecnero's
    /// Testnet (zecnerod 19a186671) and a Regtest node configured with
    /// `should_allow_unshielded_coinbase_spends = true` accept it. There is no Mainnet
    /// wallet yet; when there is, this must return an error there. (API v2.)
    pub fn set_allow_unshielded_coinbase(&mut self, on: bool) -> Result<()> {
        if on && self.data.network == Network::Mainnet {
            return Err(WalletError::Internal(
                "Mainnet consensus requires mined coins to be shielded first; the unshielded-coinbase exception is Testnet/Regtest only".into(),
            ));
        }
        self.allow_unshielded_coinbase = on;
        Ok(())
    }

    /// Treat the network as shielded-only now (API v3.2), for a Regtest node run with
    /// `transparent_outputs_only_in_coinbase = true`, whose setting the wallet cannot see.
    /// Session only. `false` returns to the network's own rule (`Network::shielded_only_at`),
    /// which this cannot relax.
    pub fn set_shielded_only(&mut self, on: bool) -> Result<()> {
        self.force_shielded_only = on;
        Ok(())
    }

    /// Whether a payment built now is shielded-only (API v3.2): true on Mainnet, on the
    /// Testnet once the next block is at or above `params::TESTNET_SHIELDED_ONLY_HEIGHT`, and
    /// on Regtest with `set_shielded_only(true)`. Then every transparent recipient (sends,
    /// sweeps, multi-recipient payouts, z->t) is refused with `ShieldedOnly`, and transparent
    /// funds move only into shielded outputs (a shield, or a send to a Sapling address with
    /// Sapling change). Before activation a transparent payment's expiry is capped below the
    /// activation height (`params::expiry_for`), so it cannot be mined under the new rule.
    pub fn shielded_only(&self) -> bool {
        self.force_shielded_only || self.data.network.shielded_only_at(self.chain_tip() + 1)
    }

    /// Treat this Regtest node as Orchard only now (API v4.3), for a node run with
    /// `orchard_only = true`, whose setting the wallet cannot see: Mainnet's rule, so a
    /// Regtest wallet behaves as a Mainnet one. Session only. Refused on Mainnet and the
    /// Testnet, which follow their own rule.
    pub fn set_orchard_only(&mut self, on: bool) -> Result<()> {
        if self.data.network != Network::Regtest {
            return Err(WalletError::Internal(
                "set_orchard_only is for Regtest; Mainnet and the Testnet follow their own rule"
                    .into(),
            ));
        }
        self.force_orchard_only = on;
        Ok(())
    }

    /// Whether a payment built now may use Sapling (API v4.3; a height gate since v4.4): never
    /// on Mainnet, which is Orchard only from height 1; on the Testnet while the next block is
    /// below NU2 (`params::TESTNET_NU2_HEIGHT`); on Regtest below the node's NU2 height, and
    /// not at all with `set_orchard_only(true)`. Where it may not, a Sapling address and a
    /// unified address without an Orchard receiver are refused with `OrchardOnly`, shields and
    /// change go to Orchard, Sapling notes are not spent (the balance shows them as
    /// `sapling_frozen`), unified addresses carry only an Orchard receiver and
    /// `sapling_address` is refused.
    pub fn sapling_allowed(&self) -> bool {
        !self.force_orchard_only && self.data.network.sapling_allowed_at(self.chain_tip() + 1)
    }

    /// The first block from which this wallet's network is Orchard only, when it is still
    /// ahead (the Testnet before NU2, a Regtest node with NU2): until then Sapling notes can
    /// be spent, and `preview_move_to_orchard` moves them. `None` once it is reached, where
    /// there is none, and on Mainnet. API v4.4.
    pub fn orchard_only_ahead(&self) -> Option<u32> {
        if !self.sapling_allowed() {
            return None;
        }
        self.data
            .network
            .orchard_only_height()
            .filter(|h| *h > self.chain_tip() + 1)
    }

    /// " from block H (NU2)" where the network became Orchard only at an upgrade, for messages.
    fn orchard_only_since(&self) -> String {
        match self.data.network.orchard_only_height() {
            Some(h) if h > 1 && !self.force_orchard_only => format!(" from block {h} (NU2)"),
            _ => String::new(),
        }
    }

    /// Where change goes when the payment does not decide it: Sapling only while the network
    /// allows Sapling and has no Orchard-only height ahead, so that no new Sapling note is
    /// made that would be frozen at NU2. Before NU1 change cannot go to Orchard.
    fn sapling_change(&self) -> bool {
        self.sapling_allowed()
            && (!self.orchard_active() || self.data.network.orchard_only_height().is_none())
    }

    /// The unified address prefix of this wallet's network, for messages.
    fn unified_hint(&self) -> &'static str {
        match self.data.network {
            Network::Mainnet => "nu1…",
            Network::Testnet => "nutest1…",
            Network::Regtest => "nuregtest1…",
        }
    }

    fn refuse_sapling_recipient(&self, to: &str) -> WalletError {
        WalletError::OrchardOnly(format!(
            "{to} has no Orchard receiver. Zecnero {} is Orchard only{}: no transaction can pay a Sapling address. Ask \
             for a unified address ({}) instead.",
            self.data.network,
            self.orchard_only_since(),
            self.unified_hint()
        ))
    }

    fn refuse_sapling_shield(&self) -> WalletError {
        WalletError::OrchardOnly(format!(
            "Zecnero {} is Orchard only{}: mined coins are shielded into Orchard (shield without --pool)",
            self.data.network,
            self.orchard_only_since()
        ))
    }

    /// Mined coinbase that is not mature yet (API v4.3): its total and the first block in
    /// which some of it can be shielded (`COINBASE_MATURITY` blocks after it was mined).
    /// `None` when nothing is immature. From the last sync, no node needed.
    pub fn immature_coinbase(&self) -> Option<(Zatoshis, u32)> {
        let target = self.data.transparent.height + 1;
        let immature: Vec<&StoredUtxo> = self
            .data
            .transparent
            .utxos
            .iter()
            .filter(|u| u.coinbase && target.saturating_sub(u.node.height) < COINBASE_MATURITY)
            .collect();
        let first = immature
            .iter()
            .map(|u| u.node.height + COINBASE_MATURITY)
            .min()?;
        Some((immature.iter().map(|u| u.node.satoshis).sum(), first))
    }

    /// Whether a payment built now may use Orchard (API v4.0): from NU1 on every network
    /// (`Network::orchard_at` for the next block). Before NU1 the wallet builds no Orchard
    /// bundle: `preview_shield_to(Pool::Orchard)` shields to Sapling, a unified address is paid
    /// through its Sapling receiver (refused when it has none), change stays in Sapling and
    /// Orchard notes are not spent. So a 0.3 wallet installed before NU1 is safe on the
    /// Testnet, whose older nodes still map the Genesis branch to the pre-NU6.2 circuit.
    pub fn orchard_active(&self) -> bool {
        self.data.network.orchard_at(self.chain_tip() + 1)
    }

    fn refuse_orchard_before_nu1(&self, what: &str) -> WalletError {
        let at = match self.data.network.nu1_height() {
            Some(h) => format!("block {h}"),
            None => "NU1, which this Regtest node does not schedule".into(),
        };
        WalletError::Refused(format!(
            "{what}: Orchard payments start at {at} (the network upgrade NU1). Until then pay a Sapling address, \
             or a unified address that has a Sapling receiver."
        ))
    }

    /// Before NU1 (`orchard_active` false) a unified address's Orchard receiver is not paid:
    /// its Sapling receiver is, with the same memo, or the payment is refused when it has none.
    fn gate_orchard_recipient(&self, r: crate::shield::Recipient) -> Result<crate::shield::Recipient> {
        match r {
            crate::shield::Recipient::Orchard { address, .. }
                if !self.orchard_active() && !self.sapling_allowed() =>
            {
                Err(self.refuse_orchard_before_nu1(&address))
            }
            crate::shield::Recipient::Orchard { address, memo_hex } if !self.orchard_active() => {
                let ua = crate::orchard_pool::decode_unified(self.data.network, &address)?
                    .ok_or_else(|| WalletError::InvalidAddress(format!("{address} is not a unified address")))?;
                match ua.sapling {
                    Some(sa) => Ok(crate::shield::Recipient::Sapling {
                        address: crate::sapling::encode_address(self.data.network, &sa),
                        memo_hex,
                    }),
                    None => Err(self.refuse_orchard_before_nu1(&address)),
                }
            }
            r => Ok(r),
        }
    }

    /// Orchard notes a payment built now may spend: none before NU1.
    fn orchard_notes_now(&self) -> Vec<crate::orchard_pool::OrchardNoteRec> {
        if self.orchard_active() {
            self.spendable_orchard_notes()
        } else {
            vec![]
        }
    }

    /// The expiry height for a transaction built for `target`, or `ShieldedOnly` when it has
    /// transparent outputs and the rule is active.
    fn expiry_for(&self, target: u32, transparent_outputs: bool) -> Result<u32> {
        if transparent_outputs && self.force_shielded_only {
            return Err(self.refuse_transparent_recipient("this payment"));
        }
        crate::params::expiry_for(self.data.network, target, transparent_outputs)
            .ok_or_else(|| self.refuse_transparent_recipient("this payment"))
    }

    /// `expiry_for` for a shielded plan, capped below the Orchard-only height when it spends or
    /// creates a Sapling note (`params::sapling_expiry`), or refused from that height.
    fn shielded_expiry_for(&self, target: u32, plan: &crate::shield::ShieldedPlan) -> Result<u32> {
        let expiry = self.expiry_for(target, plan_has_t_out(plan))?;
        if !plan_uses_sapling(plan) {
            return Ok(expiry);
        }
        crate::params::sapling_expiry(self.data.network, target, expiry).ok_or_else(|| {
            WalletError::OrchardOnly(format!(
                "this payment spends or creates a Sapling note, and Zecnero {} is Orchard only{}; preview it again",
                self.data.network,
                self.orchard_only_since()
            ))
        })
    }

    fn refuse_transparent_recipient(&self, to: &str) -> WalletError {
        let (t, z) = match self.data.network {
            Network::Mainnet => ("N1…", "a unified address (nu1…)"),
            Network::Testnet => (
                "nm…",
                "a unified (nutest1…) or Sapling (ntestsapling1…) address",
            ),
            Network::Regtest => (
                "nm…",
                "a unified (nuregtest1…) or Sapling (nregtestsapling1…) address",
            ),
        };
        let z = if self.sapling_allowed() {
            z.to_string()
        } else {
            format!("a unified address ({})", self.unified_hint())
        };
        WalletError::ShieldedOnly(format!(
            "{to} is a transparent address. Zecnero payments are shielded: transparent addresses ({t}) only receive mined \
             coins. Pay {z} instead. To spend mined coins, shield them first."
        ))
    }

    /// Deprecated v1 name for `set_allow_unshielded_coinbase`. It is now session-only
    /// and allowed on Testnet as well as Regtest.
    pub fn set_regtest_coinbase_spendable(&mut self, on: bool) -> Result<()> {
        self.set_allow_unshielded_coinbase(on)
    }

    pub fn node_status(&self) -> NodeStatus {
        node_status(&self.data.rpc, self.data.network)
    }

    /// The node as of the last successful sync round, without asking it. API v3.
    pub fn last_node_view(&self) -> Option<&NodeView> {
        self.node.as_ref()
    }

    /// How far the wallet has got, without asking the node. API v3.
    pub fn sync_state(&self) -> WalletSyncState {
        let st = self.data.sapling.as_ref();
        let scanned = st.and_then(|s| s.scanned_height());
        let t = self.data.transparent.height;
        let node_tip = self.node.as_ref().map(|n| n.tip);
        WalletSyncState {
            birthday: st.map(|s| s.birthday).unwrap_or(1),
            scanned_height: scanned,
            transparent_height: t,
            node_tip,
            caught_up: node_tip.is_some_and(|n| scanned == Some(n) && t == n),
        }
    }

    /// The send gate (see [`sync::send_gate`]) for the last sync round. API v3.
    pub fn check_send_gate(&self) -> Result<()> {
        sync::send_gate(self.data.network, self.data.rpc.mode, &self.sync_state(), self.node.as_ref(), now())
    }

    // ------------------------------------------------------------------ addresses

    pub fn addresses(&self) -> Vec<AddressInfo> {
        self.order.iter().map(|a| self.info(a)).collect()
    }

    fn info(&self, a: &str) -> AddressInfo {
        let k = &self.keys[a];
        let net = self.data.network;
        let label = self
            .data
            .labels
            .get(a)
            .cloned()
            .or_else(|| self.data.imported.iter().find(|i| i.address == a).and_then(|i| i.label.clone()));
        AddressInfo {
            address: a.to_string(),
            kind: k.kind,
            index: k.index,
            path: k.index.map(|i| {
                keys::derivation_path(net, if k.kind == AddressKind::Change { Chain::Internal } else { Chain::External }, i)
            }),
            label,
        }
    }

    fn all_addresses(&self) -> Vec<String> {
        self.order.clone()
    }

    fn derive_next(&mut self, chain: Chain) -> Result<(u32, String)> {
        let seed = self.seed()?;
        let (i, kind) = match chain {
            Chain::External => (self.data.next_external, AddressKind::Receive),
            Chain::Internal => (self.data.next_internal, AddressKind::Change),
        };
        let sk = keys::derive_secret(self.data.network, &seed[..], chain, i)?;
        let addr = self.insert_key(sk, kind, Some(i));
        match chain {
            Chain::External => self.data.next_external += 1,
            Chain::Internal => self.data.next_internal += 1,
        }
        Ok((i, addr))
    }

    pub fn new_receive_address(&mut self) -> Result<AddressInfo> {
        let (_, a) = self.derive_next(Chain::External)?;
        self.save()?;
        Ok(self.info(&a))
    }

    /// First receive address with no known transaction, from local data only (no node
    /// needed). If every receive address has been used, a new one is derived and saved.
    /// Before the first sync every address counts as unused. API v3: no longer asks the node.
    pub fn receive_address(&mut self) -> Result<AddressInfo> {
        let used = self.used_addresses();
        let first = self
            .order
            .iter()
            .find(|a| self.keys[*a].kind == AddressKind::Receive && !used.contains(*a))
            .cloned();
        match first {
            Some(a) => Ok(self.info(&a)),
            None => self.new_receive_address(),
        }
    }

    /// The current receive addresses without any change: the transparent one `receive_address`
    /// would return (or the newest if all are used) and the Sapling one, or the unified one on
    /// a network without Sapling (API v4.3). Never saves, never touches the node. API v3.
    pub fn current_addresses(&self) -> Result<(AddressInfo, AddressInfo)> {
        self.require_spend("a watch-only wallet has no transparent addresses")?;
        let used = self.used_addresses();
        let receive: Vec<&String> = self.order.iter().filter(|a| self.keys[*a].kind == AddressKind::Receive).collect();
        let t = receive.iter().find(|a| !used.contains(**a)).or(receive.last()).expect("at least one receive address");
        let shielded = if self.sapling_allowed() { self.sapling_address()? } else { self.unified_address()? };
        Ok((self.info(t), shielded))
    }

    fn used_addresses(&self) -> HashSet<String> {
        let t = &self.data.transparent;
        t.txs
            .values()
            .flat_map(|x| x.outputs.iter().filter_map(|(_, a)| a.clone()))
            .chain(t.utxos.iter().map(|u| u.node.address.clone()))
            .collect()
    }

    pub fn import_wif(&mut self, wif: &str, label: Option<String>) -> Result<AddressInfo> {
        self.require_spend("importing a private key")?;
        let sk = keys::parse_wif(self.data.network, wif)?;
        let addr = keys::address_of(self.data.network, &sk);
        if self.keys.contains_key(&addr) {
            return Ok(self.info(&addr));
        }
        self.data.imported.push(ImportedKey {
            secret_hex: hex::encode(sk.secret_bytes()),
            address: addr.clone(),
            label,
        });
        self.insert_key(sk, AddressKind::Imported, None);
        self.save()?;
        Ok(self.info(&addr))
    }

    // ------------------------------------------------------------------ sync

    /// Step 1 of a sync round (see the `sync` module): copies what the round needs. Local
    /// and quick. API v3.
    pub fn begin_sync(&mut self) -> Result<SyncJob> {
        self.data.rpc.validate()?;
        let seed = if self.is_watch_only() {
            None
        } else {
            Some(self.seed()?)
        };
        let mut lookahead = vec![];
        for (chain, tag) in [(Chain::External, 0u8), (Chain::Internal, 1u8)] {
            // A watch-only wallet has no transparent keys.
            let Some(seed) = &seed else { break };
            let start = match chain {
                Chain::External => self.data.next_external,
                Chain::Internal => self.data.next_internal,
            };
            for i in start..start + GAP_LIMIT {
                let a = match self.lookahead.get(&(tag, i)) {
                    Some(a) => a.clone(),
                    None => {
                        let a = keys::address_of(self.data.network, &keys::derive_secret(self.data.network, &seed[..], chain, i)?);
                        self.lookahead.insert((tag, i), a.clone());
                        a
                    }
                };
                lookahead.push((chain, i, a));
            }
        }
        let t = &self.data.transparent;
        Ok(SyncJob {
            network: self.data.network,
            rpc: self.data.rpc.clone(),
            check_genesis: !self.genesis_ok,
            known: self.all_addresses(),
            lookahead,
            stored: t.txs.iter().map(|(k, v)| (k.clone(), v.height)).collect(),
            pending: self
                .data
                .pending
                .iter()
                .map(|p| (p.txid.clone(), p.raw_hex.clone(), p.expiry_height))
                .collect(),
            sapling: self.data.sapling.clone().unwrap_or_else(|| crate::sapling::SaplingState::new(1)),
            sapling_gen: self.sapling_gen,
            keys: self.view.clone(),
            progress: self.progress.clone(),
        })
    }

    /// Step 3 of a sync round: applies what `SyncJob::run` fetched and saves: at once when the
    /// scan is at the node's tip, otherwise at most every 30 seconds (what is left is saved when
    /// the wallet is dropped). Local and quick. Results of a round started before a rescan or a
    /// node change are dropped. API v3.
    pub fn finish_sync(&mut self, out: SyncOutcome) -> Result<SyncReport> {
        if out.rpc != self.data.rpc {
            return Err(WalletError::Internal("the node settings changed during the sync; sync again".into()));
        }
        let probe = out.probe?;
        let tip = probe.view.tip;
        self.genesis_ok = true;
        self.node = Some(probe.view);
        let mut changed = false;
        let mut new_addresses = 0;
        let mut first_err: Option<WalletError> = None;
        let mut more = false;

        match out.transparent {
            // As for the scan: a node more than a reorg behind is lagging; keep what we have.
            Some(Ok(t)) if t.tip + crate::sapling::REORG_DEPTH < self.data.transparent.height => {
                first_err = Some(WalletError::NotSynced(format!(
                    "the node is at block {}, more than {} blocks behind this wallet (block {})",
                    t.tip,
                    crate::sapling::REORG_DEPTH,
                    self.data.transparent.height
                )));
            }
            Some(Ok(t)) => {
                // Gap limit: derive up to the highest used look-ahead index of each chain.
                for chain in [Chain::External, Chain::Internal] {
                    if let Some(m) = t.used.iter().filter(|(c, _)| *c == chain).map(|(_, i)| *i).max() {
                        while match chain {
                            Chain::External => self.data.next_external,
                            Chain::Internal => self.data.next_internal,
                        } <= m
                        {
                            self.derive_next(chain)?;
                            new_addresses += 1;
                        }
                        // Their transactions are fetched in the next round.
                        more = true;
                    }
                }
                let mut txs = std::mem::take(&mut self.data.transparent.txs);
                for i in t.fetched {
                    txs.insert(i.txid.clone(), i);
                }
                let listed: HashSet<&String> = t.txids.iter().collect();
                txs.retain(|k, _| listed.contains(k));
                let mut utxos = Vec::with_capacity(t.utxos.len());
                for u in t.utxos {
                    // A caching node may list coins from a block newer than the tip it
                    // reported; they count once that tip is reached (pending sends keep
                    // their change until then).
                    if u.height > t.tip {
                        continue;
                    }
                    let Some(k) = self.keys.get(&u.address) else { continue };
                    // Only standard P2PKH outputs to our own key are ever used.
                    if u.script != hex::encode(tx::p2pkh_script(&keys::hash160(&keys::pubkey_of(&k.sk)))) {
                        continue;
                    }
                    let coinbase = match txs.get(&u.txid) {
                        Some(i) => i.coinbase,
                        // Details missing (should not happen): the stricter case.
                        None => self.data.coinbase_cache.get(&u.txid).copied().unwrap_or(true),
                    };
                    utxos.push(StoredUtxo { node: u, coinbase });
                }
                let new_state = TransparentState { height: t.tip, utxos, txs };
                if new_state.height != self.data.transparent.height
                    || new_state.txs != self.data.transparent.txs
                    || new_state.utxos.len() != self.data.transparent.utxos.len()
                    || new_state.utxos.iter().zip(&self.data.transparent.utxos).any(|(a, b)| a.node != b.node)
                {
                    changed = true;
                }
                self.data.transparent = new_state;
            }
            Some(Err(e)) => first_err = Some(e),
            None => {}
        }

        let mut scanned_done = false;
        if out.sapling_gen == self.sapling_gen {
            let before = self.data.sapling.as_ref().and_then(|s| s.scanned_height());
            if out.sapling.scanned_height() != before || self.data.sapling.as_ref().map(|s| s.txs.len()) != Some(out.sapling.txs.len()) {
                changed = true;
            }
            self.data.sapling = Some(out.sapling);
            match out.scan {
                Some(Ok(r)) => scanned_done = r.done,
                Some(Err(e)) => {
                    first_err.get_or_insert(e);
                }
                None => {}
            }
        } else {
            more = true;
        }

        // Settle pending sends: drop those mined, or expired and not in the mempool.
        let scanned = self.data.sapling.as_ref().and_then(|s| s.scanned_height()).unwrap_or(0);
        let t_height = self.data.transparent.height;
        // Mined only once its block is final in both the scan and the transparent state: its
        // effect is in the balance before the pending entry goes, and until then a reorg can
        // remove the block, after which zecnerod does not take the transaction back into its
        // mempool and the next round broadcasts it again. (A caching node can answer address
        // queries from a newer block than its tip.)
        let settled_at = scanned.min(t_height);
        let mined = |txid: &str, d: &WalletData| {
            let at = |t: &TxInfo| t.height.is_some_and(|h| h + crate::sapling::REORG_DEPTH <= settled_at);
            d.transparent.txs.get(txid).is_some_and(at) || d.sapling.as_ref().is_some_and(|s| s.txs.get(txid).is_some_and(at))
        };
        let before = self.data.pending.len();
        let pending = std::mem::take(&mut self.data.pending);
        let mut keep = vec![];
        for p in pending {
            let expired = tip >= p.expiry_height
                && scanned >= p.expiry_height
                && t_height >= p.expiry_height
                && out.mempool.as_ref().is_some_and(|m| !m.contains(&p.txid));
            if !mined(&p.txid, &self.data) && !expired {
                keep.push(p);
            } else if p.atomic_sale {
                // The normal wallet OVKs cannot recover these public outputs.
                // On retirement retain the verified recipients only in the
                // matching mined transaction, never in an unmined record.
                if let Some(tx) = self.data.sapling.as_mut().and_then(|s| s.txs.get_mut(&p.txid)) {
                    if tx.height.is_some() && tx.sent_to.is_empty() {
                        tx.sent_to.push((p.to, p.amount));
                        if let Some(payment) = p.pin.and_then(|pin| pin.compensation) {
                            tx.sent_to.push(payment);
                        }
                    }
                }
            }
        }
        self.data.pending = keep;
        // Expiry takes effect immediately after the deadline. Keep the
        // binding for a short rollback, then retire it during normal sync.
        let prior = self.data.atomic_orders.len();
        self.data.atomic_orders.retain(|_, h| h.until.saturating_add(crate::sapling::REORG_DEPTH) >= settled_at.min(tip));
        changed |= self.data.atomic_orders.len() != prior;
        if self.data.pending.len() != before || new_addresses > 0 {
            changed = true;
        }
        // Behind the tip a round ends every few seconds, and writing the whole file after each
        // one took a good part of a long scan.
        self.unsaved |= changed;
        if self.unsaved && (scanned >= tip || self.saved_at.elapsed() >= SAVE_INTERVAL) {
            self.save()?;
        }
        if let Some(e) = first_err {
            return Err(e);
        }
        let s = self.sync_state();
        Ok(SyncReport {
            tip_height: tip,
            new_addresses,
            utxos: self.data.transparent.utxos.len() as u32,
            done: !more && scanned_done && s.caught_up,
            scanned_height: s.scanned_height,
        })
    }

    /// Syncs with the node until the wallet has caught up: gap-limit address discovery,
    /// transparent coins and transactions, and the Sapling scan. Saves as `finish_sync` does:
    /// every 30 seconds or so while scanning, and on reaching the tip.
    pub fn sync(&mut self) -> Result<SyncReport> {
        let mut new_addresses = 0;
        let mut last = None;
        let mut stalls = 0;
        loop {
            let job = self.begin_sync()?;
            let out = job.run(Some(Duration::from_secs(10)));
            let r = self.finish_sync(out)?;
            new_addresses += r.new_addresses;
            if r.done {
                return Ok(SyncReport { new_addresses, ..r });
            }
            let pos = (r.scanned_height, r.tip_height, self.order.len(), r.utxos);
            if last == Some(pos) {
                stalls += 1;
                if stalls >= 3 {
                    return Err(WalletError::Internal(format!(
                        "sync made no progress (scanned {:?}, node {}); try again",
                        r.scanned_height, r.tip_height
                    )));
                }
            } else {
                stalls = 0;
            }
            last = Some(pos);
        }
    }

    fn locked_nullifiers(&self) -> HashSet<String> {
        self.data.pending.iter().flat_map(|p| p.nullifiers.iter().cloned()).collect()
    }

    // Only the order-aware selector may promote these to spendable funds.
    fn unlocked_orchard_notes(&self) -> Vec<crate::orchard_pool::OrchardNoteRec> {
        let locked = self.locked_nullifiers();
        let Some(st) = &self.data.sapling else { return vec![] };
        let Some(h) = st.scanned_height() else { return vec![] };
        st.orchard_notes()
            .iter()
            .filter(|n| n.spent_in.is_none() && !locked.contains(&n.nullifier) && n.height <= h)
            .cloned()
            .collect()
    }

    fn spendable_orchard_notes(&self) -> Vec<crate::orchard_pool::OrchardNoteRec> {
        self.orchard_funds().0
    }

    /// Sapling notes a payment built now may spend: none where the network has no Sapling.
    fn sapling_notes_now(&self) -> Vec<crate::sapling::NoteRec> {
        if self.sapling_allowed() {
            self.spendable_notes()
        } else {
            vec![]
        }
    }

    fn spendable_notes(&self) -> Vec<crate::sapling::NoteRec> {
        let locked = self.locked_nullifiers();
        let Some(st) = &self.data.sapling else { return vec![] };
        let Some(h) = st.scanned_height() else { return vec![] };
        st.notes()
            .iter()
            .filter(|n| n.spent_in.is_none() && !locked.contains(&n.nullifier) && n.height <= h)
            .cloned()
            .collect()
    }

    /// The wallet's Sapling receive address (diversifier index 0 or the latest one handed
    /// out by `new_sapling_address`). v2.1. Refused with `OrchardOnly` on a network without
    /// Sapling (Mainnet): use `unified_address` (API v4.3).
    pub fn sapling_address(&self) -> Result<AddressInfo> {
        if !self.sapling_allowed() {
            return Err(self.no_sapling_address());
        }
        let st = self
            .data
            .sapling
            .as_ref()
            .ok_or_else(|| WalletError::Internal("no sapling state".into()))?;
        let (j, a) = self
            .view
            .sapling_address_from(st.current_diversifier.unwrap_or(0))?;
        Ok(self.sapling_info(j, &a))
    }

    /// A fresh diversified Sapling address (all are scanned by the same key). v2.1. Refused
    /// with `OrchardOnly` on a network without Sapling: use `new_unified_address` (API v4.3).
    pub fn new_sapling_address(&mut self) -> Result<AddressInfo> {
        if !self.sapling_allowed() {
            return Err(self.no_sapling_address());
        }
        let j = self.next_address_index()?;
        let (j, a) = self.view.sapling_address_from(j)?;
        Ok(self.sapling_info(j, &a))
    }

    fn no_sapling_address(&self) -> WalletError {
        WalletError::OrchardOnly(format!(
            "Zecnero {} is Orchard only{} and has no Sapling addresses: give payers the unified address ({}) instead",
            self.data.network,
            self.orchard_only_since(),
            self.unified_hint()
        ))
    }

    /// Whether this wallet's unified addresses carry a Sapling receiver: where the network
    /// allows Sapling and the wallet has a Sapling key.
    fn unified_has_sapling(&self) -> bool {
        self.sapling_allowed() && self.view.sapling.is_some()
    }

    /// The first address index at or after `j` that can be handed out. With a Sapling
    /// receiver it must be a valid Sapling diversifier index; without one (Orchard only)
    /// every index is valid, so a watch-only copy that holds only the Orchard key counts the
    /// same indices.
    fn address_index_from(&self, j: u128) -> Result<u128> {
        if self.unified_has_sapling() {
            Ok(self.view.sapling_address_from(j)?.0)
        } else {
            Ok(j)
        }
    }

    /// Moves to the next address index, strictly after the current one (the default one
    /// counts as current), saves it, and returns it.
    pub(crate) fn next_address_index(&mut self) -> Result<u128> {
        let st = self
            .data
            .sapling
            .as_ref()
            .ok_or_else(|| WalletError::Internal("no sapling state".into()))?;
        let current = match st.current_diversifier {
            Some(j) => j,
            None => self.address_index_from(0)?,
        };
        let j = self.address_index_from(current.max(st.next_diversifier.saturating_sub(1)) + 1)?;
        let st = self.data.sapling.as_mut().expect("checked above");
        st.next_diversifier = j + 1;
        st.current_diversifier = Some(j);
        self.save()?;
        Ok(j)
    }

    fn sapling_info(&self, j: u128, a: &sapling::PaymentAddress) -> AddressInfo {
        AddressInfo {
            address: crate::sapling::encode_address(self.data.network, a),
            kind: AddressKind::Sapling,
            index: u32::try_from(j).ok(),
            path: Some(format!("m_Sapling/32'/{}'/0' d{}", {
                self.data.network.coin_type()
            }, j)),
            label: None,
        }
    }

    /// The wallet's unified address (ZIP-316) at the current address index (the one
    /// `sapling_address` shows): its Orchard receiver, and its Sapling receiver where the
    /// network has Sapling. Mainnet's carries the Orchard receiver only. No transparent
    /// receiver (API v4.3): the transparent address is for mined coins, see `receive_address`.
    /// Never saves, never touches the node. API v4.
    pub fn unified_address(&self) -> Result<AddressInfo> {
        let st = self.data.sapling.as_ref().ok_or_else(|| WalletError::Internal("no sapling state".into()))?;
        self.shielded_unified_address(st.current_diversifier.unwrap_or(0))
    }

    /// The unified address at the first address index >= `j` that can be handed out (API
    /// v4.2): an Orchard receiver, a Sapling one where the network has Sapling, never a
    /// transparent one. What an exchange gives as a deposit address.
    pub fn shielded_unified_address(&self, j: u128) -> Result<AddressInfo> {
        let j = self.address_index_from(j)?;
        let oa = self.view.orchard_address(j).ok_or_else(|| {
            WalletError::WatchOnly("this watch-only wallet has no Orchard key, so no unified address; use a Sapling address".into())
        })?;
        let c = self.data.network.coin_type();
        let (sa, path) = if self.unified_has_sapling() {
            let (_, sa) = self.view.sapling_address_from(j)?;
            (
                Some(sa),
                format!("m_Orchard/32'/{c}'/0' + m_Sapling/32'/{c}'/0' d{j}"),
            )
        } else {
            (None, format!("m_Orchard/32'/{c}'/0' d{j}"))
        };
        Ok(AddressInfo {
            address: crate::orchard_pool::encode_unified(
                self.data.network,
                &oa,
                sa.as_ref(),
                None,
            )?,
            kind: AddressKind::Unified,
            index: u32::try_from(j).ok(),
            path: Some(path),
            label: None,
        })
    }

    /// A unified address with fresh shielded receivers: moves to the next address index and
    /// returns the unified address there. API v4.
    pub fn new_unified_address(&mut self) -> Result<AddressInfo> {
        self.next_address_index()?;
        self.unified_address()
    }

    /// Forget shielded scan state and rescan from `birthday` (default: the current
    /// birthday). Transparent state always comes fresh from the node. v2.1.
    /// A handle for polling scan progress from another thread (`scanned` / `target`
    /// heights) while `sync`, `rescan` or `balance` runs. Take it before locking the wallet
    /// for the long call. v2.2.
    pub fn scan_progress(&self) -> std::sync::Arc<crate::sapling::ScanProgress> {
        self.progress.clone()
    }

    pub fn rescan(&mut self, birthday: Option<u32>) -> Result<SyncReport> {
        let st = self.data.sapling.as_mut().ok_or_else(|| WalletError::Internal("no sapling state".into()))?;
        let b = birthday.unwrap_or(st.birthday).max(1);
        let next = st.next_diversifier;
        let cur = st.current_diversifier;
        *st = crate::sapling::SaplingState::new(b);
        st.next_diversifier = next;
        st.current_diversifier = cur;
        self.sapling_gen += 1;
        self.save()?;
        self.sync()
    }

    /// As `rescan`, without syncing: the next sync round starts the scan over. API v3.
    pub fn reset_scan(&mut self, birthday: Option<u32>) -> Result<u32> {
        let st = self.data.sapling.as_mut().ok_or_else(|| WalletError::Internal("no sapling state".into()))?;
        let b = birthday.unwrap_or(st.birthday).max(1);
        let (next, cur) = (st.next_diversifier, st.current_diversifier);
        *st = crate::sapling::SaplingState::new(b);
        st.next_diversifier = next;
        st.current_diversifier = cur;
        self.sapling_gen += 1;
        self.progress.scanned.store(b.saturating_sub(1), std::sync::atomic::Ordering::Relaxed);
        self.save()?;
        Ok(b)
    }

    fn locked(&self) -> HashSet<String> {
        self.data.pending.iter().flat_map(|p| p.inputs.iter().cloned()).collect()
    }

    /// True when mature coinbase counts as `spendable` (the session opt-in is on), false
    /// when it is `coinbase_shield_only` (the default, Mainnet rule).
    pub fn transparent_coinbase_spendable(&self) -> bool {
        self.coinbase_spendable()
    }

    fn coinbase_spendable(&self) -> bool {
        self.allow_unshielded_coinbase
    }

    /// The node's tip as of the last sync round (the transparent refresh height before the
    /// first round of this session).
    pub(crate) fn chain_tip(&self) -> u32 {
        self.node.as_ref().map(|n| n.tip).unwrap_or(self.data.transparent.height)
    }

    fn spendable_coins(&self) -> Vec<Coin> {
        let locked = self.locked();
        let target = self.data.transparent.height + 1;
        self.data.transparent.utxos
            .iter()
            .filter(|u| !locked.contains(&format!("{}:{}", u.node.txid, u.node.output_index)))
            .filter(|u| {
                !u.coinbase || (self.coinbase_spendable() && target.saturating_sub(u.node.height) >= COINBASE_MATURITY)
            })
            .map(|u| Coin {
                txid: u.node.txid.clone(),
                vout: u.node.output_index,
                value: u.node.satoshis,
                address: u.node.address.clone(),
                height: u.node.height,
            })
            .collect()
    }

    pub fn balance(&mut self) -> Result<Balance> {
        self.sync_if_auto()?;
        Ok(self.local_balance())
    }

    /// The balance from the last sync, without touching the node. `tip_height` is the
    /// transparent refresh height; shielded amounts are as of the scanned height (see
    /// `sync_state`). API v3.
    pub fn local_balance(&self) -> Balance {
        let locked = self.locked();
        let target = self.data.transparent.height + 1;
        let mut b = Balance { tip_height: self.data.transparent.height, ..Default::default() };
        for u in &self.data.transparent.utxos {
            if locked.contains(&format!("{}:{}", u.node.txid, u.node.output_index)) {
                continue;
            }
            let v = u.node.satoshis;
            if !u.coinbase {
                b.spendable += v;
            } else if target.saturating_sub(u.node.height) < COINBASE_MATURITY {
                b.immature += v;
            } else if self.coinbase_spendable() {
                b.spendable += v;
            } else {
                b.coinbase_shield_only += v;
            }
        }
        // A send stays pending until both the transparent state and the scan include its block
        // (`finish_sync`); in the one that does, its change is already a coin or a note.
        let in_block = |txs: Option<&BTreeMap<String, TxInfo>>, at: u32, txid: &str| {
            txs.and_then(|t| t.get(txid)).and_then(|t| t.height).is_some_and(|h| h <= at)
        };
        let t = &self.data.transparent;
        let z = self.data.sapling.as_ref();
        let scanned = z.and_then(|s| s.scanned_height()).unwrap_or(0);
        let t_pending = |p: &&PendingTx| !in_block(Some(&t.txs), t.height, &p.txid);
        let z_pending = |p: &&PendingTx| !in_block(z.map(|s| &s.txs), scanned, &p.txid);
        b.pending_incoming = self.data.pending.iter().filter(t_pending).map(|p| p.change).sum();
        let sapling: Zatoshis = self.spendable_notes().iter().map(|n| n.value).sum();
        if self.sapling_allowed() {
            b.shielded_spendable = sapling;
        } else {
            b.sapling_frozen = sapling;
        }
        b.shielded_pending = self.data.pending.iter().filter(z_pending).map(|p| p.shielded_change).sum();
        let (available, protected) = self.orchard_funds();
        b.orchard_spendable = available.iter().map(|n| n.value).sum();
        b.atomic_protected = protected;
        b.orchard_pending = self.data.pending.iter().filter(z_pending).map(|p| p.orchard_change).sum();
        b.total = b.spendable
            + b.immature
            + b.coinbase_shield_only
            + b.pending_incoming
            + b.shielded_spendable
            + b.shielded_pending
            + b.orchard_spendable
            + b.atomic_protected
            + b.orchard_pending;
        b
    }

    pub fn history(&mut self, limit: usize) -> Result<Vec<HistoryEntry>> {
        self.sync_if_auto()?;
        Ok(self.local_history(limit))
    }

    /// History from what the wallet has on file, newest first, without touching the node.
    /// Shielded transactions come from the wallet's own scan, so the node is never asked
    /// about them. API v3.
    pub fn local_history(&self, limit: usize) -> Vec<HistoryEntry> {
        let ours: HashSet<&String> = self.order.iter().collect();
        let t_txs = &self.data.transparent.txs;
        let empty = BTreeMap::new();
        let z_txs = self.data.sapling.as_ref().map(|s| &s.txs).unwrap_or(&empty);
        let notes: &[crate::sapling::NoteRec] = self.data.sapling.as_ref().map(|s| s.notes()).unwrap_or(&[]);
        let onotes: &[crate::orchard_pool::OrchardNoteRec] = self.data.sapling.as_ref().map(|s| s.orchard_notes()).unwrap_or(&[]);
        let tip = self.chain_tip().max(self.data.sapling.as_ref().and_then(|s| s.scanned_height()).unwrap_or(0));

        let mut out = vec![];
        let mut seen = HashSet::new();
        for info in t_txs.values().chain(z_txs.values()) {
            if !seen.insert(info.txid.clone()) {
                continue;
            }
            out.push(self.entry(info, &ours, t_txs, notes, onotes, tip));
        }
        // Our own sends not seen in a block yet.
        let own_z = self
            .view
            .sapling_change_address()
            .map(|a| crate::sapling::encode_address(self.data.network, &a))
            .unwrap_or_default();
        let own_o = self
            .view
            .orchard_change_address()
            .map(|a| crate::orchard_pool::encode_orchard_only(self.data.network, &a))
            .unwrap_or_default();
        for p in &self.data.pending {
            if seen.contains(&p.txid) {
                continue;
            }
            let to_self = ours.contains(&p.to)
                || (!own_z.is_empty() && p.to == own_z)
                || (!own_o.is_empty() && p.to == own_o);
            let mut spent = if to_self { p.fee } else { p.amount + p.fee };
            let mut counterparties = if to_self || p.to.is_empty() { vec![] } else { vec![p.to.clone()] };
            if let Some((address, amount)) = p.pin.as_ref().and_then(|pin| pin.compensation.as_ref()) {
                spent += *amount;
                counterparties.push(address.clone());
            }
            out.push(HistoryEntry {
                txid: p.txid.clone(),
                height: None,
                confirmations: 0,
                time: Some(p.created as i64),
                net: -(spent as i64),
                fee: Some(p.fee),
                is_coinbase: false,
                counterparties,
                shielded: !p.nullifiers.is_empty() || p.shielded_change > 0 || p.orchard_change > 0,
                memos: vec![],
                sent_memos: vec![],
                orchard: p.orchard_change > 0,
            });
        }
        out.sort_by(|a, b| {
            let ka = a.height.unwrap_or(u32::MAX);
            let kb = b.height.unwrap_or(u32::MAX);
            kb.cmp(&ka).then(b.time.cmp(&a.time)).then(a.txid.cmp(&b.txid))
        });
        out.truncate(limit);
        out
    }

    fn entry(
        &self,
        t: &TxInfo,
        ours: &HashSet<&String>,
        t_txs: &BTreeMap<String, TxInfo>,
        notes: &[crate::sapling::NoteRec],
        onotes: &[crate::orchard_pool::OrchardNoteRec],
        tip: u32,
    ) -> HistoryEntry {
        let id = &t.txid;
        let mut received = 0i64;
        let mut out_total = 0i64;
        let mut counterparties = vec![];
        for (v, a) in &t.outputs {
            out_total += *v as i64;
            match a {
                Some(a) if ours.contains(a) => received += *v as i64,
                Some(a) => counterparties.push(a.clone()),
                None => {}
            }
        }
        // An input is ours only if it spends an output of one of our transactions (every
        // transaction paying our addresses is on file).
        let mut spent = 0i64;
        let mut in_total = 0i64;
        let mut all_ours = !t.coinbase;
        for (ptx, n) in &t.inputs {
            match t_txs.get(ptx).and_then(|p| p.outputs.get(*n as usize)) {
                Some((v, Some(a))) if ours.contains(a) => {
                    spent += *v as i64;
                    in_total += *v as i64;
                }
                _ => all_ours = false,
            }
        }
        let o_in: i64 = onotes.iter().filter(|n| &n.txid == id).map(|n| n.value as i64).sum();
        let o_spent: i64 = onotes.iter().filter(|n| n.spent_in.as_deref() == Some(id.as_str())).map(|n| n.value as i64).sum();
        let o_our_spends = onotes.iter().filter(|n| n.spent_in.as_deref() == Some(id.as_str())).count();
        let z_in: i64 = notes.iter().filter(|n| &n.txid == id).map(|n| n.value as i64).sum::<i64>() + o_in;
        let z_spent: i64 =
            notes.iter().filter(|n| n.spent_in.as_deref() == Some(id.as_str())).map(|n| n.value as i64).sum::<i64>() + o_spent;
        let our_spends = notes.iter().filter(|n| n.spent_in.as_deref() == Some(id.as_str())).count() as u32;
        if t.sapling_spends != our_spends {
            all_ours = false;
        }
        // Orchard actions hide which spends are dummies: value leaving the Orchard pool
        // counts as ours only if we spent Orchard notes in this transaction.
        if t.orchard_value_balance > 0 && o_our_spends == 0 {
            all_ours = false;
        }
        let memos: Vec<String> = notes
            .iter()
            .filter(|n| &n.txid == id && !n.internal)
            .map(|n| &n.memo)
            .chain(onotes.iter().filter(|n| &n.txid == id && !n.internal).map(|n| &n.memo))
            .filter_map(|m| crate::sapling::memo_text(m))
            .filter(|m| !m.is_empty())
            .collect();
        let fee = if all_ours && (in_total > 0 || t.sapling_spends > 0 || o_our_spends > 0) {
            let f = in_total - out_total + t.sapling_value_balance + t.orchard_value_balance;
            (f >= 0).then_some(f as u64)
        } else {
            None
        };
        let mut sent_memos = vec![];
        if spent == 0 && z_spent == 0 {
            counterparties.clear();
        } else {
            sent_memos.clone_from(&t.sent_memos);
            for (a, _) in &t.sent_to {
                if !counterparties.contains(a) {
                    counterparties.push(a.clone());
                }
            }
        }
        if let Some(p) = self.data.pending.iter().find(|p| &p.txid == id) {
            if spent + z_spent > 0 && !p.to.is_empty() && !counterparties.contains(&p.to) && !ours.contains(&p.to) {
                counterparties.push(p.to.clone());
            }
        }
        HistoryEntry {
            txid: id.clone(),
            height: t.height,
            confirmations: t.height.map(|h| tip.saturating_sub(h) + 1).unwrap_or(0),
            time: t.time,
            net: received - spent + z_in - z_spent,
            fee,
            is_coinbase: t.coinbase,
            counterparties,
            shielded: z_in > 0 || z_spent > 0,
            memos,
            sent_memos,
            orchard: o_in > 0 || o_spent > 0,
        }
    }

    // ------------------------------------------------------------------ sending

    /// Send from transparent funds. `to` may be a transparent or a Sapling address; a
    /// Sapling recipient makes this a t->z transaction whose change is shielded.
    pub fn preview_send(&mut self, to: &str, amount: Zatoshis) -> Result<SendPreview> {
        self.preview_send_memo(to, amount, None)
    }

    /// As `preview_send`, with a memo for a Sapling recipient (v2.1). A memo with a
    /// transparent recipient is refused.
    pub fn preview_send_memo(&mut self, to: &str, amount: Zatoshis, memo: Option<&str>) -> Result<SendPreview> {
        self.require_spend("sending needs a spending key")?;
        let recipient = self.parse_recipient(to, memo)?;
        self.sync_if_auto()?;
        self.check_send_gate()?;
        let recipient = self.gate_orchard_recipient(recipient)?;
        let coins = self.spendable_coins();
        match recipient {
            crate::shield::Recipient::Transparent(a) => {
                let dest = keys::parse_destination(self.data.network, &a)?;
                let plan = tx::select_at_most(&coins, amount, self.input_cap)?;
                self.make_preview(to, dest, plan, false)
            }
            r => {
                let plan = self.select_shielded(&coins, &[], &[], Some(r), amount)?;
                self.make_shielded_preview(to, plan, "transparent", false)
            }
        }
    }

    /// Sweep only the coins of one wallet address (e.g. a just-imported key) to `to`.
    /// Mature coinbase is included only with the unshielded-coinbase opt-in; otherwise use
    /// `preview_shield_from`. v2.2.
    pub fn preview_sweep_from(&mut self, from: &str, to: &str) -> Result<SendPreview> {
        self.require_spend("sweeping needs a spending key")?;
        if !self.keys.contains_key(from.trim()) {
            return Err(WalletError::InvalidAddress(format!("{from} is not an address of this wallet")));
        }
        if self.is_shielded_destination(to) {
            return self.sweep_shielded(Some(from.trim().to_string()), to);
        }
        let dest = keys::parse_destination(self.data.network, to)?;
        if self.shielded_only() {
            return Err(self.refuse_transparent_recipient(to.trim()));
        }
        self.sync_if_auto()?;
        self.check_send_gate()?;
        let coins: Vec<Coin> = self.spendable_coins().into_iter().filter(|c| c.address == from.trim()).collect();
        let (plan, skipped) = tx::select_sweep_at_most(&coins, self.input_cap)?;
        let preview = self.make_preview(to, dest, plan, true)?;
        Ok(self.with_skipped(preview, skipped))
    }

    /// As `preview_shield`, limited to the coins of one wallet address. v2.2.
    pub fn preview_shield_from(&mut self, from: &str) -> Result<SendPreview> {
        if !self.keys.contains_key(from.trim()) {
            return Err(WalletError::InvalidAddress(format!("{from} is not an address of this wallet")));
        }
        self.shield_impl(
            Some(from.trim().to_string()),
            crate::shield::Pool::Orchard,
            tx::MAX_INPUTS,
        )
    }

    pub fn preview_sweep(&mut self, to: &str) -> Result<SendPreview> {
        self.require_spend("sweeping needs a spending key")?;
        if self.is_shielded_destination(to) {
            return self.sweep_shielded(None, to);
        }
        let dest = keys::parse_destination(self.data.network, to)?;
        if self.shielded_only() {
            return Err(self.refuse_transparent_recipient(to.trim()));
        }
        self.sync_if_auto()?;
        self.check_send_gate()?;
        let coins = self.spendable_coins();
        let (plan, skipped) = tx::select_sweep_at_most(&coins, self.input_cap)?;
        let preview = self.make_preview(to, dest, plan, true)?;
        Ok(self.with_skipped(preview, skipped))
    }

    /// Sweep to a Sapling address (API v3.2): every spendable transparent coin (of `from`
    /// only, if given) into one Sapling output, no change. Mature coinbase is included only
    /// with the unshielded-coinbase opt-in, as for a transparent sweep; `preview_shield` moves
    /// mined coins to the wallet's own Sapling address.
    /// A Sapling address, or a unified address with a Sapling or Orchard receiver.
    fn is_shielded_destination(&self, to: &str) -> bool {
        crate::sapling::decode_address(self.data.network, to.trim()).is_some()
            || crate::orchard_pool::decode_unified(self.data.network, to.trim())
                .ok()
                .flatten()
                .is_some_and(|r| r.orchard.is_some() || r.sapling.is_some())
    }

    fn sweep_shielded(&mut self, from: Option<String>, to: &str) -> Result<SendPreview> {
        let recipient = self.parse_recipient(to, None)?;
        self.sync_if_auto()?;
        self.check_send_gate()?;
        let recipient = self.gate_orchard_recipient(recipient)?;
        let mut coins: Vec<Coin> =
            self.spendable_coins().into_iter().filter(|c| from.as_ref().is_none_or(|f| &c.address == f)).collect();
        let skipped = tx::set_aside_uneconomic(&mut coins)?;
        coins.sort_by(|a, b| b.value.cmp(&a.value).then(a.outpoint_key().cmp(&b.outpoint_key())));
        coins.truncate(self.input_cap);
        if coins.is_empty() {
            return Err(WalletError::InsufficientFunds { needed: 1, spendable: 0 });
        }
        let total: u64 = coins.iter().map(|c| c.value).sum();
        let target = self.chain_tip() + 1;
        let orchard_to = matches!(recipient, crate::shield::Recipient::Orchard { .. });
        let shape = crate::shield::Shape {
            t_inputs: coins.len(),
            sapling_outputs: usize::from(!orchard_to),
            orchard_outputs: usize::from(orchard_to),
            ..Default::default()
        };
        let fee = crate::shield::zip317_fee(self.data.network, target, &shape)?;
        if total < fee + tx::DUST {
            return Err(WalletError::InsufficientFunds { needed: fee + tx::DUST, spendable: total });
        }
        if fee > tx::FEE_CAP {
            return Err(WalletError::FeeCapExceeded { fee, cap: tx::FEE_CAP });
        }
        let plan = crate::shield::ShieldedPlan {
            t_inputs: coins,
            notes: vec![],
            orchard_notes: vec![],
            recipient: Some(recipient),
            amount: total - fee,
            more: vec![],
            change: 0,
            fee,
            own_pool: if orchard_to { crate::shield::Pool::Orchard } else { crate::shield::Pool::Sapling },
        };
        let preview = self.make_shielded_preview(to, plan, "transparent", true)?;
        Ok(self.with_skipped(preview, skipped))
    }

    /// Spend Sapling notes to a transparent or Sapling address, with an optional memo for
    /// a Sapling recipient. Change goes to the wallet's Sapling change address. v2.1.
    /// Spend shielded notes (Sapling and Orchard) to a transparent, Sapling or unified
    /// address, with an optional memo for a shielded recipient. Notes of the recipient's pool
    /// are used first. Change goes to the wallet's Orchard change address when Orchard notes
    /// are spent (or only Orchard is paid), else to its Sapling change address. v2.1; Orchard
    /// since v4.

    /// ZecMail experimental Orchard-only fee quote.
    /// Does not sign, broadcast, or retain a send preview.
    pub fn mail_fee_quote(
        &mut self,
        to: &str,
        memos: &[String],
    ) -> Result<(u64, u64)> {
        use crate::shield::{Recipient, PlannedPayment};


        self.require_spend(
            "sending mail needs a spending key"
        )?;

        if memos.is_empty() || memos.len() > 16 {
            return Err(WalletError::InvalidAmount(
                "Invalid mail fragment count".into()
            ));
        }

        self.mail_check_mainnet_frames(to, memos)?;
        self.sync_if_auto()?;
        self.check_send_gate()?;

        if !self.orchard_active() {
            return Err(WalletError::InvalidAmount(
                "Orchard is not active".into()
            ));
        }

        let mut payments = Vec::new();

        for memo in memos {
            if !memo.starts_with("ZMAIL1:")
                || memo.len() > 512
            {
                return Err(WalletError::InvalidAmount(
                    "Invalid ZecMail memo".into()
                ));
            }

            let recipient =
                self.parse_recipient(to, Some(memo))?;

            if !matches!(
                &recipient,
                Recipient::Orchard { .. }
            ) {
                return Err(WalletError::InvalidAddress(
                    "ZecMail requires an Orchard recipient".into()
                ));
            }

            payments.push(PlannedPayment {
                recipient,
                amount: tx::DUST,
            });
        }

        // Only Orchard inputs are eligible.
        let orchard_notes = self.orchard_notes_now();

        let plan = self.select_shielded_payments(
            &[],
            &[],
            &orchard_notes,
            payments,
        )?;

        let amount = tx::DUST * memos.len() as u64;

        Ok((amount, plan.fee))
    }

    pub fn preview_send_shielded(&mut self, to: &str, amount: Zatoshis, memo: Option<&str>) -> Result<SendPreview> {
        self.require_spend("sending needs a spending key")?;
        let recipient = self.parse_recipient(to, memo)?;
        self.sync_if_auto()?;
        self.check_send_gate()?;
        let recipient = self.gate_orchard_recipient(recipient)?;
        let notes = self.sapling_notes_now();
        let onotes = self.orchard_notes_now();
        let plan = self.select_shielded(&[], &notes, &onotes, Some(recipient), amount)?;
        self.make_shielded_preview(to, plan, "shielded", false)
    }

    /// Spend Sapling notes to several transparent or Sapling addresses in one transaction,
    /// for example a pool's batch payout. Recipients must be distinct. Change goes to the
    /// wallet's Sapling change address. v2.4.
    pub fn preview_send_many_shielded(&mut self, payments: &[Payment]) -> Result<SendPreview> {
        self.require_spend("sending needs a spending key")?;
        if payments.is_empty() {
            return Err(WalletError::InvalidAmount("no payments".into()));
        }
        if payments.len() > MAX_RECIPIENTS {
            return Err(WalletError::InvalidAmount(format!("more than {MAX_RECIPIENTS} recipients")));
        }
        let mut seen = HashSet::new();
        let mut planned = Vec::with_capacity(payments.len());
        for p in payments {
            if !seen.insert(p.to.trim().to_string()) {
                return Err(WalletError::InvalidAddress(format!("{} appears twice", p.to.trim())));
            }
            let recipient = self.parse_recipient(&p.to, p.memo.as_deref())?;
            planned.push(crate::shield::PlannedPayment { recipient, amount: p.amount });
        }
        self.sync_if_auto()?;
        self.check_send_gate()?;
        let planned = planned
            .into_iter()
            .map(|p| Ok(crate::shield::PlannedPayment { recipient: self.gate_orchard_recipient(p.recipient)?, amount: p.amount }))
            .collect::<Result<Vec<_>>>()?;
        let notes = self.sapling_notes_now();
        let onotes = self.orchard_notes_now();
        let plan = self.select_shielded_payments(&[], &notes, &onotes, planned)?;
        let mut preview = self.make_shielded_preview(&payments[0].to, plan, "shielded", false)?;
        let recipients: Vec<Payment> = payments
            .iter()
            .map(|p| Payment { to: p.to.trim().to_string(), amount: p.amount, memo: p.memo.clone().filter(|m| !m.is_empty()) })
            .collect();
        if let Some(st) = self.previews.get_mut(&preview.id) {
            st.preview.recipients = recipients.clone();
        }
        preview.recipients = recipients;
        Ok(preview)
    }

    /// Undo a local fee reservation only if broadcasting was never authorized.
    pub fn discard_unpublished_social(&mut self, signed: &SignedTransaction) -> Result<()> {
        let p = &signed.preview;
        if p.amount != 0 || p.recipients.is_empty() || !p.recipients.iter().all(|r|
            r.amount == 0 && r.memo.as_deref().is_some_and(|m| m.starts_with("ZSOCIAL1:"))
        ) {
            return Err(WalletError::PreviewStale("not a social preview".into()));
        }
        let i = self.data.pending.iter().position(|pending| pending.txid == signed.txid
            && pending.amount == 0 && pending.to == p.to && pending.fee == p.fee && pending.raw_hex.is_empty())
            .ok_or_else(|| WalletError::PreviewStale("not an unpublished social transaction".into()))?;
        self.data.pending.remove(i);
        self.save()
    }

    /// Preview a public ZSOCIAL1 message. The only value leaving the wallet is the
    /// ZIP-317 fee. Use the ordinary sign_send path after explicit confirmation.
    pub fn preview_social_memos(&mut self, payments: &[Payment]) -> Result<SendPreview> {
        self.require_spend("publishing requires a spending wallet")?;
        let planned = self.plan_social_frames(payments)?;
        self.sync_if_auto()?;
        self.check_send_gate()?;
        if !self.orchard_active() {
            return Err(self.refuse_orchard_before_nu1("social frames"));
        }
        // Never link a transparent input to a public message. A frame is a
        // zero-valued Orchard output, not a payment below the dust threshold.
        let plan = self.fund_shielded_payments(&[], &[], &self.orchard_notes_now(), planned)?;
        let mut preview = self.make_shielded_preview(&payments[0].to, plan, "shielded", false)?;
        preview.recipients = payments.to_vec();
        self.previews.get_mut(&preview.id).expect("new preview").preview = preview.clone();
        Ok(preview)
    }

    fn plan_social_frames(&self, payments: &[Payment]) -> Result<Vec<crate::shield::PlannedPayment>> {
        use crate::shield::{PlannedPayment, Recipient};
        const PREFIX: &str = "ZSOCIAL1:";
        if !(1..=40).contains(&payments.len()) {
            return Err(WalletError::InvalidAmount("expected 1 to 40 social frames".into()));
        }
        let mut planned = Vec::with_capacity(payments.len());
        for p in payments {
            let memo = p.memo.as_deref().unwrap_or_default();
            if p.amount != 0 || !memo.starts_with(PREFIX) || memo.len() == PREFIX.len()
                || memo.len() > 512 || memo.contains('\0')
            {
                return Err(WalletError::InvalidAmount("invalid zero-value ZSOCIAL1 frame".into()));
            }
            let recipient = self.parse_recipient(&p.to, Some(memo))?;
            if !matches!(recipient, Recipient::Orchard { .. }) {
                return Err(WalletError::InvalidAddress("social frames require Orchard".into()));
            }
            planned.push(PlannedPayment { recipient, amount: 0 });
        }
        Ok(planned)
    }

    /// Shield mature coinbase (and any other spendable transparent coins) into the
    /// wallet's own Orchard address (Sapling before NU1). This is how mined coins become
    /// spendable under the Mainnet rule. v2.1; Orchard by default since API v4.3. Immature
    /// coinbase stays where it is: see `immature_coinbase`. So does a coin worth less than the
    /// fee it would add (`SendPreview::skipped`, v4.6).
    pub fn preview_shield(&mut self) -> Result<SendPreview> {
        self.shield_impl(None, crate::shield::Pool::Orchard, tx::MAX_INPUTS)
    }

    /// As `preview_shield`, into the wallet's own address in `pool` (Orchard: the internal
    /// Orchard address of this wallet's account). API v4. `Pool::Sapling` is refused with
    /// `OrchardOnly` where the network has no Sapling.
    pub fn preview_shield_to(&mut self, pool: crate::shield::Pool) -> Result<SendPreview> {
        self.shield_impl(None, pool, tx::MAX_INPUTS)
    }

    /// As `preview_shield_from`, into `pool`. API v4.
    pub fn preview_shield_from_to(&mut self, from: &str, pool: crate::shield::Pool) -> Result<SendPreview> {
        if !self.keys.contains_key(from.trim()) {
            return Err(WalletError::InvalidAddress(format!("{from} is not an address of this wallet")));
        }
        self.shield_impl(Some(from.trim().to_string()), pool, tx::MAX_INPUTS)
    }

    /// Moves Sapling notes into this wallet's own Orchard address (API v4.4): every spendable
    /// Sapling note, largest first, at most `tx::MAX_INPUTS` in one transaction, with no
    /// Sapling output of value and no change (`kind` "move", `own_pool` "orchard"). From the
    /// Testnet's NU2 no transaction may spend a Sapling note, so a Sapling balance not moved
    /// before it can never be spent; this is the way to move it. The transaction expires below
    /// NU2 (`params::sapling_expiry`). Notes it spends are locked once it is signed, so calling
    /// this again (without waiting for a block) moves the next ones;
    /// `balance().shielded_spendable` is 0 once every note is on its way. Refused with
    /// `InsufficientFunds` when there is nothing to move, with `OrchardOnly` from NU2, and
    /// before NU1 (no Orchard yet). Confirm with `confirm_send`, or `sign_send` + `broadcast`.
    pub fn preview_move_to_orchard(&mut self) -> Result<SendPreview> {
        self.require_spend("moving notes needs a spending key")?;
        self.sync_if_auto()?;
        self.check_send_gate()?;
        let plan = self.move_plan(self.spendable_notes())?;
        let own = self.own_address(crate::shield::Pool::Orchard);
        self.make_shielded_preview(&own, plan, "move", true)
    }

    /// As [`Wallet::preview_send_shielded`], in transactions that spend at most
    /// [`Wallet::split_spends`] notes each. A payment that needs no more is one part. One that
    /// needs more starts with `kind` "consolidate" parts, each moving its notes into one note at
    /// the wallet's own Orchard address (no change); `then` is the payment, to preview again once
    /// they are mined, at about `then_fee`. Where consolidating cannot pay for itself (Sapling
    /// notes, or Orchard notes short of the extra fees) the payment stays one transaction.
    /// API v4.7.
    pub fn preview_send_split(&mut self, to: &str, amount: Zatoshis, memo: Option<&str>) -> Result<SplitPreview> {
        let single = self.preview_send_shielded(to, amount, memo)?;
        let per = self.split_spends();
        if single.notes as usize <= per || single.notes != single.orchard_notes {
            return Ok(SplitPreview::one(single));
        }
        let recipient = self.gate_orchard_recipient(self.parse_recipient(to, memo)?)?;
        let (net, target) = (self.data.network, self.chain_tip() + 1);
        let mut notes = self.orchard_notes_now();
        notes.sort_by(|a, b| b.value.cmp(&a.value).then(a.nullifier.cmp(&b.nullifier)));
        notes.retain(|n| n.value > tx::MARGINAL_FEE);
        notes.truncate(tx::MAX_INPUTS);
        let mut pay = crate::shield::Shape { orchard_outputs: 1, ..Default::default() };
        match recipient {
            crate::shield::Recipient::Transparent(_) => pay.t_outputs += 1,
            crate::shield::Recipient::Sapling { .. } => pay.sapling_outputs += 1,
            crate::shield::Recipient::Orchard { .. } => pay.orchard_outputs += 1,
        }
        let move_fee = |n| {
            let shape = crate::shield::Shape { orchard_spends: n, orchard_outputs: 1, ..Default::default() };
            crate::shield::zip317_fee(net, target, &shape)
        };
        let mut value = 0;
        for take in 1..=notes.len() {
            value += notes[take - 1].value;
            let sizes = part_sizes(take, per);
            let fees = sizes.iter().map(|&n| move_fee(n)).collect::<Result<Vec<_>>>()?;
            pay.orchard_spends = sizes.len();
            let then_fee = crate::shield::zip317_fee(net, target, &pay)?;
            if value < amount + then_fee + fees.iter().sum::<u64>() {
                continue;
            }
            self.previews.remove(&single.id);
            notes.truncate(take);
            let own = self.own_address(crate::shield::Pool::Orchard);
            let mut parts = vec![];
            for (n, fee) in sizes.into_iter().zip(fees) {
                let chunk: Vec<_> = notes.drain(..n).collect();
                let total: u64 = chunk.iter().map(|n| n.value).sum();
                let plan = crate::shield::ShieldedPlan {
                    t_inputs: vec![],
                    notes: vec![],
                    orchard_notes: chunk
                        .iter()
                        .map(|n| crate::shield::NoteRecKey { nullifier: n.nullifier.clone(), value: n.value })
                        .collect(),
                    recipient: None,
                    amount: total - fee,
                    more: vec![],
                    change: 0,
                    fee,
                    own_pool: crate::shield::Pool::Orchard,
                };
                let plan = self.finish_shielded(plan, 0, fee)?;
                parts.push(self.make_shielded_preview(&own, plan, "consolidate", true)?);
            }
            self.group_parts(&parts);
            let then = Payment { to: to.trim().to_string(), amount, memo: memo.map(str::to_string) };
            return Ok(SplitPreview { parts, then: Some(then), then_fee, notes_left: 0, left_value: 0 });
        }
        Ok(SplitPreview::one(single))
    }

    /// Sends every spendable Orchard note to `to`, with an optional memo for a shielded
    /// recipient, in transactions of at most [`Wallet::split_spends`] notes, each paying `to`
    /// its notes' value less its ZIP-317 fee, with no change (`kind` "shielded", `is_sweep`).
    /// Notes worth no more than the 5,000-zat fee they add are left out, as are those past the
    /// first `tx::MAX_INPUTS` (largest first); `notes_left` counts them. API v4.7.
    pub fn preview_sweep_notes(&mut self, to: &str, memo: Option<&str>) -> Result<SplitPreview> {
        self.require_spend("sending needs a spending key")?;
        let recipient = self.parse_recipient(to, memo)?;
        self.sync_if_auto()?;
        self.check_send_gate()?;
        let recipient = self.gate_orchard_recipient(recipient)?;
        let mut notes = self.orchard_notes_now();
        let (all, all_value) = (notes.len(), notes.iter().map(|n| n.value).sum::<u64>());
        notes.sort_by(|a, b| b.value.cmp(&a.value).then(a.nullifier.cmp(&b.nullifier)));
        notes.retain(|n| n.value > tx::MARGINAL_FEE);
        notes.truncate(tx::MAX_INPUTS);
        let target = self.chain_tip() + 1;
        let mut parts: Vec<SendPreview> = vec![];
        for n in part_sizes(notes.len(), self.split_spends()) {
            let chunk: Vec<_> = notes.drain(..n).collect();
            let total: u64 = chunk.iter().map(|n| n.value).sum();
            let mut plan = crate::shield::ShieldedPlan {
                t_inputs: vec![],
                notes: vec![],
                orchard_notes: chunk
                    .iter()
                    .map(|n| crate::shield::NoteRecKey { nullifier: n.nullifier.clone(), value: n.value })
                    .collect(),
                recipient: Some(recipient.clone()),
                amount: 0,
                more: vec![],
                change: 0,
                fee: 0,
                own_pool: crate::shield::Pool::Orchard,
            };
            let fee = crate::shield::zip317_fee(self.data.network, target, &plan.shape())?;
            // A last part of a note or two can fall short of the 2-action minimum fee.
            if total < fee + tx::DUST {
                continue;
            }
            plan.amount = total - fee;
            let plan = self.finish_shielded(plan, 0, fee)?;
            parts.push(self.make_shielded_preview(to, plan, "shielded", true)?);
        }
        if parts.is_empty() {
            let needed = 2 * tx::MARGINAL_FEE + tx::DUST;
            return Err(WalletError::InsufficientFunds { needed, spendable: all_value });
        }
        self.group_parts(&parts);
        let swept = parts.iter().map(|p| p.notes as usize).sum::<usize>();
        let left_value = all_value - parts.iter().map(|p| p.total_in).sum::<u64>();
        Ok(SplitPreview { parts, then: None, then_fee: 0, notes_left: (all - swept) as u32, left_value })
    }

    /// Marks previews as the parts of one split preview, for `sign_send`.
    fn group_parts(&mut self, parts: &[SendPreview]) {
        let group = parts.first().map(|p| p.id.clone());
        for p in parts {
            if let Some(st) = self.previews.get_mut(&p.id) {
                st.group.clone_from(&group);
            }
        }
    }

    /// Inputs of one pool that one transaction spends at most in this session.
    pub fn input_cap(&self) -> usize {
        self.input_cap
    }

    /// Shielded notes one transaction of a split preview (`preview_sweep_notes`) spends at most
    /// in this session: [`Wallet::set_split_spends`], within the input cap. `tx::MAX_INPUTS`
    /// until set. API v4.7.
    pub fn split_spends(&self) -> usize {
        self.split_spends.min(self.input_cap).max(1)
    }

    /// Sets [`Wallet::split_spends`] (at least 1), for example from how long a proof takes on
    /// this computer (`shield::orchard_build_estimate`). Session-only. API v4.7.
    pub fn set_split_spends(&mut self, n: usize) {
        self.split_spends = n.clamp(1, tx::MAX_INPUTS);
    }

    /// Halves [`Wallet::input_cap`] after a node refused a transaction as too large
    /// (`WalletError::TooLarge`, HTTP 413: it never reached the node), so the next preview spends
    /// fewer inputs. Returns the new cap, or None when it is already 1. Session-only.
    pub fn halve_input_cap(&mut self) -> Option<usize> {
        if self.input_cap <= 1 {
            return None;
        }
        self.input_cap /= 2;
        Some(self.input_cap)
    }

    /// How many of `available` inputs one transaction takes: at most the session's input cap,
    /// and few enough that `shape(n)` stays within zecnerod's largest transaction by
    /// [`crate::shield::estimated_size`].
    fn inputs_that_fit(
        &self,
        available: usize,
        target: u32,
        shape: impl Fn(usize) -> crate::shield::Shape,
    ) -> Result<usize> {
        let mut n = available.min(self.input_cap);
        while n > 1
            && crate::shield::estimated_size(self.data.network, target, &shape(n))?
                > crate::shield::MAX_TX_BYTES
        {
            n -= 1;
        }
        Ok(n)
    }

    /// The plan of `preview_move_to_orchard` for the next block, over `notes`: the largest of
    /// them that one transaction takes ([`Wallet::input_cap`], and the size of the largest
    /// transaction) into one Orchard output, less the ZIP-317 fee.
    fn move_plan(
        &self,
        mut notes: Vec<crate::sapling::NoteRec>,
    ) -> Result<crate::shield::ShieldedPlan> {
        if !self.sapling_allowed() {
            return Err(WalletError::OrchardOnly(format!(
                "Zecnero {} is Orchard only{}: Sapling notes can no longer be spent, so they cannot be moved",
                self.data.network,
                self.orchard_only_since()
            )));
        }
        if !self.orchard_active() {
            return Err(self.refuse_orchard_before_nu1("moving to Orchard"));
        }
        notes.sort_by(|a, b| b.value.cmp(&a.value).then(a.nullifier.cmp(&b.nullifier)));
        let target = self.chain_tip() + 1;
        let fit = self.inputs_that_fit(notes.len(), target, |n| crate::shield::Shape {
            sapling_spends: n,
            orchard_outputs: 1,
            ..Default::default()
        })?;
        notes.truncate(fit);
        if notes.is_empty() {
            return Err(WalletError::InsufficientFunds {
                needed: 1,
                spendable: 0,
            });
        }
        let total: u64 = notes.iter().map(|n| n.value).sum();
        let shape = crate::shield::Shape {
            sapling_spends: notes.len(),
            orchard_outputs: 1,
            ..Default::default()
        };
        let fee = crate::shield::zip317_fee(self.data.network, target, &shape)?;
        if total < fee + tx::DUST {
            return Err(WalletError::InsufficientFunds {
                needed: fee + tx::DUST,
                spendable: total,
            });
        }
        if fee > tx::FEE_CAP {
            return Err(WalletError::FeeCapExceeded {
                fee,
                cap: tx::FEE_CAP,
            });
        }
        Ok(crate::shield::ShieldedPlan {
            t_inputs: vec![],
            notes: notes
                .iter()
                .map(|n| crate::shield::NoteRecKey {
                    nullifier: n.nullifier.clone(),
                    value: n.value,
                })
                .collect(),
            orchard_notes: vec![],
            recipient: None,
            amount: total - fee,
            more: vec![],
            change: 0,
            fee,
            own_pool: crate::shield::Pool::Orchard,
        })
    }

    pub(crate) fn shield_impl(
        &mut self,
        from: Option<String>,
        pool: crate::shield::Pool,
        max_inputs: usize,
    ) -> Result<SendPreview> {
        self.require_spend("shielding needs a spending key")?;
        if pool == crate::shield::Pool::Sapling && !self.sapling_allowed() {
            return Err(self.refuse_sapling_shield());
        }
        self.sync_if_auto()?;
        self.check_send_gate()?;
        // Again for the tip the sync found, which may be past the Orchard-only height.
        if pool == crate::shield::Pool::Sapling && !self.sapling_allowed() {
            return Err(self.refuse_sapling_shield());
        }
        // Before NU1 a shield to Orchard goes to Sapling (the preview's `own_pool` says which),
        // except where there is no Sapling to go to.
        let pool = if pool == crate::shield::Pool::Orchard && !self.orchard_active() { crate::shield::Pool::Sapling } else { pool };
        if pool == crate::shield::Pool::Sapling && !self.sapling_allowed() {
            return Err(self.refuse_orchard_before_nu1("shielding"));
        }
        let locked = self.locked();
        let target = self.chain_tip() + 1;
        let mut coins: Vec<Coin> = self
            .data
            .transparent
            .utxos
            .iter()
            .filter(|u| !locked.contains(&format!("{}:{}", u.node.txid, u.node.output_index)))
            .filter(|u| !u.coinbase || target.saturating_sub(u.node.height) >= COINBASE_MATURITY)
            .filter(|u| from.as_ref().is_none_or(|f| &u.node.address == f))
            .map(|u| Coin {
                txid: u.node.txid.clone(),
                vout: u.node.output_index,
                value: u.node.satoshis,
                address: u.node.address.clone(),
                height: u.node.height,
            })
            .collect();
        let skipped = tx::set_aside_uneconomic(&mut coins)?;
        coins.sort_by(|a, b| b.value.cmp(&a.value).then(a.outpoint_key().cmp(&b.outpoint_key())));
        coins.truncate(max_inputs.clamp(1, self.input_cap));
        if coins.is_empty() {
            return Err(WalletError::InsufficientFunds { needed: 1, spendable: 0 });
        }
        let total: u64 = coins.iter().map(|c| c.value).sum();
        let shape = crate::shield::Shape {
            t_inputs: coins.len(),
            sapling_outputs: usize::from(pool == crate::shield::Pool::Sapling),
            orchard_outputs: usize::from(pool == crate::shield::Pool::Orchard),
            ..Default::default()
        };
        let fee = crate::shield::zip317_fee(self.data.network, target, &shape)?;
        if total < fee + tx::DUST {
            return Err(WalletError::InsufficientFunds { needed: fee + tx::DUST, spendable: total });
        }
        if fee > tx::FEE_CAP {
            return Err(WalletError::FeeCapExceeded { fee, cap: tx::FEE_CAP });
        }
        let plan = crate::shield::ShieldedPlan {
            t_inputs: coins,
            notes: vec![],
            orchard_notes: vec![],
            recipient: None,
            amount: total - fee,
            more: vec![],
            change: 0,
            fee,
            own_pool: pool,
        };
        let own = self.own_address(pool);
        let preview = self.make_shielded_preview(&own, plan, "shield", true)?;
        Ok(self.with_skipped(preview, skipped))
    }

    /// The wallet's internal (change) address in `pool`, as shown in previews.
    fn own_address(&self, pool: crate::shield::Pool) -> String {
        match pool {
            crate::shield::Pool::Sapling => self
                .view
                .sapling_change_address()
                .map(|a| crate::sapling::encode_address(self.data.network, &a))
                .unwrap_or_default(),
            crate::shield::Pool::Orchard => self
                .view
                .orchard_change_address()
                .map(|a| crate::orchard_pool::encode_orchard_only(self.data.network, &a))
                .unwrap_or_default(),
        }
    }

    fn parse_recipient(&self, to: &str, memo: Option<&str>) -> Result<crate::shield::Recipient> {
        let to = to.trim();
        let memo_hex = || -> Result<String> {
            let memo_bytes = match memo.filter(|m| !m.is_empty()) {
                Some(m) => {
                    let memo: zcash_protocol::memo::Memo = m
                        .parse()
                        .map_err(|_| WalletError::InvalidAmount("memo is longer than 512 bytes".into()))?;
                    zcash_protocol::memo::MemoBytes::from(memo)
                }
                None => zcash_protocol::memo::MemoBytes::empty(),
            };
            Ok(hex::encode(memo_bytes.as_array()))
        };
        if crate::sapling::decode_address(self.data.network, to).is_some() {
            if !self.sapling_allowed() {
                return Err(self.refuse_sapling_recipient(to));
            }
            return Ok(crate::shield::Recipient::Sapling { address: to.to_string(), memo_hex: memo_hex()? });
        }
        // A unified address (ZIP-316): pay its Orchard receiver, else its Sapling receiver,
        // else its transparent one. Without Sapling, only its Orchard receiver.
        if let Some(r) = crate::orchard_pool::decode_unified(self.data.network, to)? {
            if r.orchard.is_some() {
                return Ok(crate::shield::Recipient::Orchard { address: to.to_string(), memo_hex: memo_hex()? });
            }
            if !self.sapling_allowed() {
                return Err(self.refuse_sapling_recipient(to));
            }
            if let Some(sa) = r.sapling {
                return Ok(crate::shield::Recipient::Sapling {
                    address: crate::sapling::encode_address(self.data.network, &sa),
                    memo_hex: memo_hex()?,
                });
            }
            if memo.is_some_and(|m| !m.is_empty()) {
                return Err(WalletError::InvalidAddress("a memo needs a shielded recipient".into()));
            }
            let t = match (r.p2pkh, r.p2sh) {
                (Some(h), _) => keys::encode_p2pkh(self.data.network, &h),
                (None, Some(h)) => {
                    let mut v = zcash_protocol::consensus::NetworkConstants::b58_script_address_prefix(&self.data.network.params()).to_vec();
                    v.extend_from_slice(&h);
                    bs58::encode(v).with_check().into_string()
                }
                (None, None) => return Err(WalletError::InvalidAddress(format!("{to} has no receiver this wallet can pay"))),
            };
            if self.shielded_only() {
                return Err(self.refuse_transparent_recipient(to));
            }
            return Ok(crate::shield::Recipient::Transparent(t));
        }
        // Not Sapling: must be a transparent address of this network (the parser refuses
        // unified/Orchard and other networks with a clear error).
        keys::parse_destination(self.data.network, to)?;
        if self.shielded_only() {
            return Err(self.refuse_transparent_recipient(to));
        }
        if memo.is_some_and(|m| !m.is_empty()) {
            return Err(WalletError::InvalidAddress("a memo needs a shielded (Sapling or unified) recipient".into()));
        }
        Ok(crate::shield::Recipient::Transparent(to.to_string()))
    }

    /// Largest-first selection over shielded notes (the recipient's pool first, then the
    /// other pool), then transparent coins, with the ZIP-317 fee of the resulting shape.
    fn select_shielded(
        &self,
        coins: &[Coin],
        notes: &[crate::sapling::NoteRec],
        onotes: &[crate::orchard_pool::OrchardNoteRec],
        recipient: Option<crate::shield::Recipient>,
        amount: u64,
    ) -> Result<crate::shield::ShieldedPlan> {
        let recipient = recipient.ok_or_else(|| WalletError::Internal("a send needs a recipient".into()))?;
        self.select_shielded_payments(coins, notes, onotes, vec![crate::shield::PlannedPayment { recipient, amount }])
    }

    /// As `select_shielded`, for one or more payments.
    fn select_shielded_payments(
        &self,
        coins: &[Coin],
        notes: &[crate::sapling::NoteRec],
        onotes: &[crate::orchard_pool::OrchardNoteRec],
        payments: Vec<crate::shield::PlannedPayment>,
    ) -> Result<crate::shield::ShieldedPlan> {
        for p in &payments {
            if p.amount < tx::DUST {
                return Err(WalletError::AmountBelowDust { amount: p.amount, dust: tx::DUST });
            }
        }
        self.fund_shielded_payments(coins, notes, onotes, payments)
    }

    /// Called after checking either ordinary payment dust limits or the dedicated
    /// all-zero social frame constraints. Fee selection and change are identical.
    fn fund_shielded_payments(
        &self,
        coins: &[Coin],
        notes: &[crate::sapling::NoteRec],
        onotes: &[crate::orchard_pool::OrchardNoteRec],
        payments: Vec<crate::shield::PlannedPayment>,
    ) -> Result<crate::shield::ShieldedPlan> {
        self.fund_with_constraints(coins, notes, onotes, payments, None, 0)
    }

    fn fund_with_constraints(
        &self,
        coins: &[Coin],
        notes: &[crate::sapling::NoteRec],
        onotes: &[crate::orchard_pool::OrchardNoteRec],
        payments: Vec<crate::shield::PlannedPayment>,
        required_orchard: Option<&str>,
        min_change: u64,
    ) -> Result<crate::shield::ShieldedPlan> {
        use crate::shield::{Pool, Recipient};
        // Above the supply no transaction can carry it, and adding the fee could overflow.
        let amount = payments
            .iter()
            .try_fold(0u64, |s, p| s.checked_add(p.amount))
            .filter(|a| *a <= zcash_protocol::value::MAX_MONEY)
            .ok_or_else(|| WalletError::InvalidAmount("the payments add up to more than the money supply".into()))?;
        let target = self.chain_tip() + 1;
        let t_out = payments.iter().filter(|p| matches!(p.recipient, Recipient::Transparent(_))).count();
        if t_out > 0 && self.shielded_only() {
            return Err(self.refuse_transparent_recipient("a transparent recipient"));
        }
        let pays_orchard = payments.iter().any(|p| matches!(p.recipient, Recipient::Orchard { .. }));
        let pays_sapling = payments.iter().any(|p| matches!(p.recipient, Recipient::Sapling { .. }));
        // Orchard notes first when paying Orchard and not Sapling: that keeps value inside
        // one pool where it can.
        let orchard_first = pays_orchard && !pays_sapling;
        let mut cs = coins.to_vec();
        cs.sort_by(|a, b| b.value.cmp(&a.value).then(a.outpoint_key().cmp(&b.outpoint_key())));
        cs.truncate(self.input_cap);
        let mut ns = notes.to_vec();
        ns.sort_by(|a, b| b.value.cmp(&a.value).then(a.nullifier.cmp(&b.nullifier)));
        ns.truncate(self.input_cap);
        let mut os = onotes.to_vec();
        os.sort_by(|a, b| b.value.cmp(&a.value).then(a.nullifier.cmp(&b.nullifier)));
        if let Some(required) = required_orchard {
            let i = os.iter().position(|n| n.nullifier == required)
                .ok_or_else(|| WalletError::Refused("Atomic funding note unavailable".into()))?;
            os[..=i].rotate_right(1);
        }
        os.truncate(self.input_cap);
        let available: u64 = cs.iter().map(|c| c.value).sum::<u64>()
            + ns.iter().map(|n| n.value).sum::<u64>()
            + os.iter().map(|n| n.value).sum::<u64>();
        let mut plan = crate::shield::ShieldedPlan {
            t_inputs: vec![],
            notes: vec![],
            orchard_notes: vec![],
            recipient: None,
            amount: 0,
            more: vec![],
            change: 0,
            fee: 0,
            own_pool: Pool::Sapling,
        };
        {
            let mut it = payments.clone().into_iter();
            let first = it.next().ok_or_else(|| WalletError::Internal("a send needs a recipient".into()))?;
            plan.recipient = Some(first.recipient);
            plan.amount = first.amount;
            plan.more = it.collect();
        }
        let mut total = 0u64;
        let mut ci = cs.into_iter();
        let mut ni = ns.into_iter();
        let mut oi = os.into_iter();
        let net = self.data.network;
        loop {
            // Change goes where the spent shielded value came from: Orchard if any Orchard
            // note is spent, or if no Sapling note is spent and Orchard is paid. Always
            // Orchard where the network has no Sapling, or will have none from NU2.
            plan.own_pool = if !self.sapling_change()
                || !plan.orchard_notes.is_empty()
                || (plan.notes.is_empty() && pays_orchard)
            {
                Pool::Orchard
            } else {
                Pool::Sapling
            };
            plan.change = 0;
            let fee_nochange = crate::shield::zip317_fee(net, target, &plan.shape())?;
            plan.change = 1;
            let fee_change = crate::shield::zip317_fee(net, target, &plan.shape())?;
            plan.change = 0;
            if !plan.t_inputs.is_empty() || !plan.notes.is_empty() || !plan.orchard_notes.is_empty() {
                if min_change == 0 && total == amount + fee_nochange {
                    return self.finish_shielded(plan, 0, fee_nochange);
                }
                // A change note of any value: notes have no dust rule, and the fee stays ZIP-317.
                if total >= amount + fee_change + min_change.max(1) {
                    let change = total - amount - fee_change;
                    return self.finish_shielded(plan, change, fee_change);
                }
                // The remainder is more than the fee without change but does not pay for the
                // change output: take another input.
            }
            let next_o = |oi: &mut std::vec::IntoIter<crate::orchard_pool::OrchardNoteRec>, plan: &mut crate::shield::ShieldedPlan, total: &mut u64| {
                oi.next().map(|n| {
                    *total += n.value;
                    plan.orchard_notes.push(crate::shield::NoteRecKey { nullifier: n.nullifier.clone(), value: n.value });
                })
            };
            let next_s = |ni: &mut std::vec::IntoIter<crate::sapling::NoteRec>, plan: &mut crate::shield::ShieldedPlan, total: &mut u64| {
                ni.next().map(|n| {
                    *total += n.value;
                    plan.notes.push(crate::shield::NoteRecKey { nullifier: n.nullifier.clone(), value: n.value });
                })
            };
            let took = if orchard_first {
                next_o(&mut oi, &mut plan, &mut total).or_else(|| next_s(&mut ni, &mut plan, &mut total))
            } else {
                next_s(&mut ni, &mut plan, &mut total).or_else(|| next_o(&mut oi, &mut plan, &mut total))
            };
            if took.is_none() {
                if let Some(c) = ci.next() {
                    total += c.value;
                    plan.t_inputs.push(c);
                } else if min_change == 0 && total > amount + fee_nochange {
                    return Err(tx::change_unaffordable(
                        total - amount - fee_nochange,
                        amount + fee_change + 1 - total,
                    ));
                } else {
                    return Err(WalletError::InsufficientFunds { needed: amount + fee_change + min_change, spendable: available });
                }
            }
        }
    }

    fn finish_shielded(&self, mut plan: crate::shield::ShieldedPlan, change: u64, fee: u64) -> Result<crate::shield::ShieldedPlan> {
        if fee > tx::FEE_CAP {
            return Err(WalletError::FeeCapExceeded { fee, cap: tx::FEE_CAP });
        }
        plan.change = change;
        plan.fee = fee;
        Ok(plan)
    }

    fn make_shielded_preview(&mut self, to: &str, plan: crate::shield::ShieldedPlan, kind: &str, is_sweep: bool) -> Result<SendPreview> {
        self.require_spend("sending needs a spending key")?;
        let mut idb = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut idb);
        let target_height = self.chain_tip() + 1;
        let memo = match &plan.recipient {
            Some(crate::shield::Recipient::Sapling { memo_hex, .. }) | Some(crate::shield::Recipient::Orchard { memo_hex, .. }) => {
                crate::sapling::memo_text(memo_hex)
            }
            _ => None,
        };
        let change_address = (plan.change > 0).then(|| self.own_address(plan.own_pool));
        let own_pool = match plan.own_pool {
            crate::shield::Pool::Sapling => "sapling",
            crate::shield::Pool::Orchard => "orchard",
        };
        let preview = SendPreview {
            id: hex::encode(idb),
            to: to.trim().to_string(),
            amount: plan.paid(),
            fee: plan.fee,
            change: plan.change,
            change_address,
            inputs: plan.t_inputs.len() as u32,
            total_in: plan.t_inputs.iter().map(|c| c.value).sum::<u64>()
                + plan.notes.iter().map(|n| n.value).sum::<u64>()
                + plan.orchard_notes.iter().map(|n| n.value).sum::<u64>(),
            dust_added_to_fee: 0,
            is_sweep,
            expiry_height: self.shielded_expiry_for(target_height, &plan)?,
            kind: kind.to_string(),
            memo,
            notes: (plan.notes.len() + plan.orchard_notes.len()) as u32,
            orchard_notes: plan.orchard_notes.len() as u32,
            own_pool: own_pool.into(),
            recipients: vec![],
            skipped: vec![],
            orchard_actions: crate::shield::orchard_actions(self.data.network, target_height, &plan.shape())? as u32,
        };
        self.previews.insert(
            preview.id.clone(),
            PreviewState {
                preview: preview.clone(),
                kind: PlanKind::Shielded(plan),
                created: now(),
                target_height,
                group: None,
                atomic: None,
                reserved_nf: None,
            },
        );
        Ok(preview)
    }

    fn make_preview(&mut self, to: &str, dest: keys::Destination, plan: Plan, is_sweep: bool) -> Result<SendPreview> {
        self.require_spend("sending needs a spending key")?;
        tx::check_plan(&plan)?;
        // Checked again after the sync that every caller runs: the tip decides.
        if self.shielded_only() {
            return Err(self.refuse_transparent_recipient(to.trim()));
        }
        let expiry_height = self.expiry_for(self.chain_tip() + 1, true)?;
        // Change address: the next unused internal index. It is derived and persisted in
        // confirm_send before broadcasting.
        let (change_address, change_index) = if plan.change > 0 {
            let i = self.data.next_internal;
            let seed = self.seed()?;
            let sk = keys::derive_secret(self.data.network, &seed[..], Chain::Internal, i)?;
            (Some(keys::address_of(self.data.network, &sk)), Some(i))
        } else {
            (None, None)
        };
        let mut idb = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut idb);
        let target_height = self.chain_tip() + 1;
        let preview = SendPreview {
            id: hex::encode(idb),
            to: to.trim().to_string(),
            amount: plan.amount,
            fee: plan.fee,
            change: plan.change,
            change_address,
            inputs: plan.inputs.len() as u32,
            total_in: plan.inputs.iter().map(|c| c.value).sum(),
            dust_added_to_fee: plan.dust_added_to_fee,
            is_sweep,
            expiry_height,
            kind: "transparent".into(),
            memo: None,
            notes: 0,
            orchard_notes: 0,
            own_pool: String::new(),
            recipients: vec![],
            skipped: vec![],
            orchard_actions: 0,
        };
        self.previews.insert(
            preview.id.clone(),
            PreviewState {
                preview: preview.clone(),
                kind: PlanKind::Transparent { plan, dest, change_index },
                atomic: None,
                reserved_nf: None,
                created: now(),
                target_height,
                group: None,
            },
        );
        Ok(preview)
    }

    /// `preview` with the coins its sweep or shield left out, in the stored preview as well:
    /// `sign_send` refuses a preview that differs from the stored one.
    fn with_skipped(&mut self, mut preview: SendPreview, skipped: Vec<Coin>) -> SendPreview {
        if let Some(st) = self.previews.get_mut(&preview.id) {
            st.preview.skipped = skipped.clone();
        }
        preview.skipped = skipped;
        preview
    }

    /// Signs and broadcasts exactly the previewed transaction: `sign_send`, then
    /// `broadcast`.
    pub fn confirm_send(&mut self, preview: &SendPreview) -> Result<SentTransaction> {
        let signed = self.sign_send(preview)?;
        self.broadcast(&signed)
    }

    /// Signs exactly the previewed transaction and records it as pending in the wallet file,
    /// which locks its inputs, but does not broadcast it (API v2.4). A caller that must
    /// record the txid before anything leaves the machine (a pool's payout ledger) stores
    /// the result, then calls `broadcast`. A signed transaction that is never broadcast
    /// unlocks its inputs once the tip passes its expiry height.
    pub fn sign_send(&mut self, preview: &SendPreview) -> Result<SignedTransaction> {
        self.require_spend("signing needs a spending key")?;
        let st = self
            .previews
            .remove(&preview.id)
            .ok_or_else(|| WalletError::PreviewStale("unknown preview id".into()))?;
        if st.preview != *preview {
            return Err(WalletError::PreviewStale("preview was modified".into()));
        }
        if now().saturating_sub(st.created) > PREVIEW_TTL_SECS {
            return Err(WalletError::PreviewStale("preview older than 10 minutes".into()));
        }
        self.sync_if_auto()?;
        self.check_send_gate()?;
        let (raw, txid, pending) = match st.kind {
            PlanKind::Transparent { plan, dest, change_index } => {
                // The transparent-to-transparent path does not exist on a shielded-only network.
                if self.shielded_only() {
                    return Err(WalletError::ShieldedOnly("transparent-to-transparent payments are not allowed on this network".into()));
                }
                let available: HashSet<String> = self.spendable_coins().iter().map(Coin::outpoint_key).collect();
                if !plan.inputs.iter().all(|c| available.contains(&c.outpoint_key())) {
                    return Err(WalletError::PreviewStale("an input was spent or is no longer spendable".into()));
                }
                // Persist the change address before anything leaves the wallet.
                let change_hash = if let Some(ci) = change_index {
                    if self.data.next_internal != ci {
                        return Err(WalletError::PreviewStale("change index moved".into()));
                    }
                    let (_, addr) = self.derive_next(Chain::Internal)?;
                    if Some(&addr) != st.preview.change_address.as_ref() {
                        return Err(WalletError::Internal("change address mismatch".into()));
                    }
                    self.save()?;
                    Some(keys::hash160(&keys::pubkey_of(&self.keys[&addr].sk)))
                } else {
                    None
                };
                let target = self.chain_tip() + 1;
                let expiry = self.expiry_for(target.max(st.target_height), true)?;
                let keys = &self.keys;
                let signed = tx::build_and_sign(
                    self.data.network,
                    target.max(st.target_height),
                    expiry,
                    &plan,
                    &dest,
                    change_hash,
                    &|a: &str| keys.get(a).map(|k| k.sk),
                )?;
                let p = PendingTx {
                    txid: signed.txid.clone(),
                    inputs: plan.inputs.iter().map(Coin::outpoint_key).collect(),
                    to: st.preview.to.clone(),
                    amount: plan.amount,
                    fee: plan.fee,
                    change: plan.change,
                    change_address: st.preview.change_address.clone(),
                    expiry_height: expiry,
                    created: now(),
                    nullifiers: vec![],
                    shielded_change: 0,
                    orchard_change: 0,
                    atomic_sale: false,
                    pin: None,
                    // Kept for a re-broadcast only once the caller broadcasts it.
                    raw_hex: String::new(),
                };
                (signed.raw, signed.txid, p)
            }
            PlanKind::Shielded(plan) => {
                // Inputs must still be there: transparent coins unspent and unlocked,
                // notes unspent and unlocked.
                let locked = self.locked();
                let utxo_keys: HashSet<String> =
                    self.data.transparent.utxos.iter().map(|u| format!("{}:{}", u.node.txid, u.node.output_index)).collect();
                if !plan.t_inputs.iter().all(|c| utxo_keys.contains(&c.outpoint_key()) && !locked.contains(&c.outpoint_key())) {
                    return Err(WalletError::PreviewStale("an input was spent or is no longer spendable".into()));
                }
                let notes = self.spendable_notes();
                // Recheck live reservations even for previews made before a
                // hold. The sole exception comes from a private sale plan,
                // never from the supplied memo or preview kind.
                let onotes = match &st.atomic {
                    Some(sale) => sale.notes_for_signing(self)?,
                    None => self.spendable_orchard_notes(),
                };
                if let Some(nf) = st.reserved_nf.as_deref() {
                    if !onotes.iter().any(|n| n.nullifier == nf)
                        || plan.orchard_notes.iter().any(|n| n.nullifier == nf)
                    {
                        return Err(WalletError::Refused("Atomic funding note unavailable".into()));
                    }
                }
                if !plan.notes.iter().all(|k| notes.iter().any(|n| n.nullifier == k.nullifier))
                    || !plan.orchard_notes.iter().all(|k| onotes.iter().any(|n| n.nullifier == k.nullifier))
                {
                    return Err(WalletError::PreviewStale("a shielded note was spent or is no longer spendable".into()));
                }
                let target = self.chain_tip() + 1;
                if plan_uses_orchard(&plan) && !self.data.network.orchard_at(target) {
                    return Err(self.refuse_orchard_before_nu1("this payment"));
                }
                let sapling_allowed = self.sapling_allowed();
                if plan_uses_sapling(&plan) && !sapling_allowed {
                    return Err(WalletError::OrchardOnly(format!(
                        "this payment spends or creates a Sapling note, and Zecnero {} is Orchard only{}; preview it again",
                        self.data.network,
                        self.orchard_only_since()
                    )));
                }
                let natural = self.shielded_expiry_for(target, &plan)?;
                let (expiry, sale_order) = match &st.atomic {
                    Some(sale) => sale.authorize(preview, &plan, target, natural)?,
                    None if preview.kind == "atomic" => {
                        return Err(WalletError::PreviewStale("missing atomic order".into()));
                    }
                    None => (natural, None),
                };
                let state = self.data.sapling.as_ref().expect("set");
                let anchor = state.anchor()?;
                let orchard_anchor = state.orchard_anchor()?;
                let (Some(skeys), Some(okeys)) = (&self.sapling_keys, &self.orchard_keys) else {
                    return Err(WalletError::WatchOnly("no spending key".into()));
                };
                // Only Sapling spends and outputs need the Sapling parameters, which a wallet
                // without them downloads: an Orchard payment, as every one on Mainnet is, does not.
                let prover = plan_uses_sapling(&plan)
                    .then(crate::sapling::load_prover)
                    .transpose()?;
                let keys = &self.keys;
                let built = crate::shield::build_with_sale(
                    self.data.network,
                    target,
                    expiry,
                    sapling_allowed,
                    &plan,
                    &notes,
                    anchor,
                    &onotes,
                    orchard_anchor,
                    skeys,
                    okeys,
                    &|a: &str| keys.get(a).map(|k| k.sk),
                    prover.as_ref(),
                    sale_order,
                )?;
                let p = PendingTx {
                    txid: built.txid.clone(),
                    inputs: plan.t_inputs.iter().map(Coin::outpoint_key).collect(),
                    to: st.preview.to.clone(),
                    amount: plan.amount,
                    fee: plan.fee,
                    change: 0,
                    change_address: None,
                    expiry_height: built.expiry_height,
                    created: now(),
                    nullifiers: plan.notes.iter().chain(&plan.orchard_notes).map(|n| n.nullifier.clone()).collect(),
                    // A shield's whole amount lands in our own address in `own_pool`.
                    shielded_change: if plan.own_pool == crate::shield::Pool::Sapling { plan.to_self() } else { 0 },
                    orchard_change: if plan.own_pool == crate::shield::Pool::Orchard { plan.to_self() } else { 0 },
                    atomic_sale: sale_order.is_some(),
                    pin: if sale_order.is_some_and(|key| key.starts_with("PIN1:")) {
                        Some(atomic::PinPending::new(&built.txid, built.expiry_height, &built.raw, &st.preview)?)
                    } else {
                        None
                    },
                    raw_hex: String::new(),
                };
                (built.raw, built.txid, p)
            }
        };
        // Record as pending first so a crash after broadcast never double-spends.
        let expiry_height = pending.expiry_height;
        self.data.pending.push(pending);
        self.save()?;
        // The parts of a split preview were confirmed together, and each waited for the one
        // before it to be built.
        if let Some(g) = &st.group {
            let t = now();
            self.previews.values_mut().filter(|p| p.group.as_ref() == Some(g)).for_each(|p| p.created = t);
        }
        Ok(SignedTransaction { txid, raw_hex: hex::encode(&raw), expiry_height, preview: st.preview })
    }

    /// Broadcasts a transaction from `sign_send` (API v2.4). If the node rejects it, its
    /// inputs are unlocked again, as `confirm_send` always did.
    pub fn broadcast(&mut self, signed: &SignedTransaction) -> Result<SentTransaction> {
        // Saved before it can reach the node, so a crash after sending still leaves it for a
        // sync to broadcast again.
        if self.keep_for_rebroadcast(signed) {
            self.save()?;
        }
        let result = signed.send(&self.data.rpc);
        self.record_broadcast(signed, &result)?;
        result.map(|txid| SentTransaction { txid, preview: signed.preview.clone() })
    }

    /// Applies the outcome of [`SignedTransaction::send`]: a transaction the node
    /// definitely rejected (a JSON-RPC error), or that never reached it (HTTP 413, too large),
    /// is dropped from pending so its inputs are free again. Any other outcome keeps it pending: it may have reached the network, and
    /// later syncs settle it (mined, or expired and not in the mempool) and broadcast it again
    /// while the node has dropped it. API v3.
    pub fn record_broadcast(&mut self, signed: &SignedTransaction, result: &Result<String>) -> Result<()> {
        if let Err(WalletError::Rpc { .. } | WalletError::TooLarge(_)) = result {
            self.data.pending.retain(|p| p.txid != signed.txid);
            self.save()?;
        } else if self.keep_for_rebroadcast(signed) {
            self.save()?;
        }
        Ok(())
    }

    /// Persists an explicitly authorized broadcast before network I/O.
    /// A later sync may rebroadcast these same signed bytes.
    pub fn prepare_broadcast(&mut self, signed: &SignedTransaction) -> Result<()> {
        self.require_spend("broadcast requires a spending wallet")?;

        if signed.raw_hex.is_empty() {
            return Err(WalletError::Internal(
                "Empty signed transaction".into()
            ));
        }

        let pending = self.data.pending.iter_mut()
            .find(|p| p.txid == signed.txid)
            .ok_or_else(|| WalletError::PreviewStale(
                "Pending transaction not found".into()
            ))?;

        let changed = pending.raw_hex.is_empty();

        if changed {
            pending.raw_hex = signed.raw_hex.clone();
        } else if pending.raw_hex != signed.raw_hex {
            return Err(WalletError::Internal(
                "Signed transaction mismatch".into()
            ));
        }

        if let Err(e) = self.save() {
            if changed {
                if let Some(p) = self.data.pending.iter_mut()
                    .find(|p| p.txid == signed.txid)
                {
                    p.raw_hex.clear();
                }
            }
            return Err(e);
        }

        Ok(())
    }

    /// Stores the signed transaction with its pending send, so that a sync broadcasts it again
    /// when the node has dropped it (`SyncJob::run`). Only for a send its caller broadcast: one
    /// that is signed and never broadcast must never leave the wallet (API v2.4). Returns
    /// whether anything changed.
    pub(crate) fn keep_for_rebroadcast(&mut self, signed: &SignedTransaction) -> bool {
        match self
            .data
            .pending
            .iter_mut()
            .find(|p| p.txid == signed.txid && p.raw_hex.is_empty())
        {
            Some(p) => {
                p.raw_hex = signed.raw_hex.clone();
                true
            }
            None => false,
        }
    }
}

impl SignedTransaction {
    /// Broadcasts through the node in `rpc`, without touching the wallet, so a caller can
    /// do it without holding the wallet's lock; pass the result to
    /// [`Wallet::record_broadcast`]. "Already in the mempool" counts as success, and the
    /// request is never repeated once it may have reached the node. API v3.
    pub fn send(&self, rpc: &RpcConfig) -> Result<String> {
        let t = Rpc::new(rpc.clone())?.send_raw_transaction(&self.raw_hex, &self.txid)?;
        if t != self.txid {
            return Err(WalletError::Internal(format!("node returned txid {t}, expected {}", self.txid)));
        }
        Ok(t)
    }
}

pub fn node_status(rpc_cfg: &RpcConfig, network: Network) -> NodeStatus {
    let mut s = NodeStatus { mode: rpc_cfg.mode, ..Default::default() };
    let rpc = match Rpc::new(rpc_cfg.clone()) {
        Ok(r) => r,
        Err(e) => {
            s.error = Some(e.to_string());
            return s;
        }
    };
    match sync::probe(&rpc, network, true) {
        Ok(p) => {
            s.reachable = true;
            s.network_matches = true;
            s.chain = Some(p.chain);
            s.blocks = Some(p.view.tip);
            s.best_block_hash = p.view.best_block_hash;
            s.verification_progress = p.view.verification_progress;
            s.peers = p.view.peers;
            s.health = p.view.health;
        }
        Err(WalletError::NodeNetworkMismatch { node, .. }) => {
            s.reachable = true;
            s.chain = Some(node);
        }
        Err(e) => {
            s.rate_limited = matches!(e, WalletError::NodeBusy(_));
            s.reachable = !matches!(e, WalletError::NodeUnreachable(_) | WalletError::NodeBusy(_) | WalletError::CookieUnreadable(_));
            s.error = Some(e.to_string());
        }
    }
    s.synced = is_synced_mode(s.mode, s.reachable, s.network_matches, s.blocks, network, s.peers, s.health.as_ref());
    s
}

/// The block after the node's tip, where a new wallet's scan starts. Asked with retries, as
/// of a remote node, also of the user's own, which may be starting up. The tip of a node on
/// another network is no height on this one, so such a node is refused.
fn first_block_after_tip(rpc: &RpcConfig, network: Network) -> Result<u32> {
    let mut rpc = Rpc::new(rpc.clone())?;
    rpc.set_retries(true);
    let info = rpc.blockchain_info()?;
    let chain = info["chain"].as_str().unwrap_or_default();
    if chain != network.node_chain_name() {
        return Err(WalletError::NodeNetworkMismatch {
            wallet: network,
            node: chain.to_string(),
        });
    }
    let tip = info["blocks"].as_u64();
    tip.map(|t| t as u32 + 1)
        .ok_or_else(|| WalletError::Internal("getblockchaininfo without blocks".into()))
}

/// How long before a time [`birthday_at`] starts the scan. A block's time can be minutes
/// before it was mined (it only has to be later than the median of the 11 blocks before it),
/// the computer's clock can be off, and a date read as midnight UTC is up to 14 hours after
/// that day began in some time zones. A day is about 1,152 more blocks to scan.
pub const BIRTHDAY_MARGIN_SECS: u64 = 86_400;

/// The first block to scan for a wallet whose seed was made at `time` (Unix seconds), or
/// whose first transaction came no earlier: the last block whose time is at least
/// [`BIRTHDAY_MARGIN_SECS`] before it, or 1. Asks the node for its tip and the times of
/// about log2(tip) blocks. API v4.8.
pub fn birthday_at(rpc: &RpcConfig, time: u64) -> Result<u32> {
    let rpc = Rpc::new(rpc.clone())?;
    let before = time.saturating_sub(BIRTHDAY_MARGIN_SECS);
    // Block times rise with the height but for steps back of minutes, well inside the
    // margin, so a binary search finds the block. 0 and tip + 1 stand for "before" and
    // "after" without being asked for.
    let (mut lo, mut hi) = (0, rpc.block_count()? + 1);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if u64::from(rpc.block_time(mid)?) <= before {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok(lo.max(1))
}

/// Whether a shielded plan spends, pays or keeps anything in Orchard.
fn plan_uses_orchard(plan: &crate::shield::ShieldedPlan) -> bool {
    let s = plan.shape();
    s.orchard_spends > 0 || s.orchard_outputs > 0
}

/// Whether a shielded plan spends or creates a Sapling note.
fn plan_uses_sapling(plan: &crate::shield::ShieldedPlan) -> bool {
    let s = plan.shape();
    s.sapling_spends > 0 || s.sapling_outputs > 0
}

/// Whether a shielded plan pays a transparent recipient.
fn plan_has_t_out(plan: &crate::shield::ShieldedPlan) -> bool {
    plan.payments().iter().any(|p| matches!(p.recipient, crate::shield::Recipient::Transparent(_)))
}

mod subtle_eq {
    pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn synced_ignores_the_time_estimate() {
        use super::is_synced;
        use crate::Network::*;
        // The user's case: Testnet at its tip with peers, estimate 0.985. Synced.
        assert!(is_synced(true, true, Some(1051), Testnet, Some(3)));
        // No peers on Testnet: not usable.
        assert!(!is_synced(true, true, Some(1051), Testnet, Some(0)));
        assert!(!is_synced(true, true, Some(1051), Testnet, None));
        // Regtest has no peers by design.
        assert!(is_synced(true, true, Some(5), Regtest, Some(0)));
        assert!(!is_synced(false, true, Some(5), Regtest, None));
        assert!(!is_synced(true, false, Some(5), Testnet, Some(3)));
        assert!(!is_synced(true, true, None, Testnet, Some(3)));
    }

    use super::*;

    #[test]
    fn create_open_import_addresses() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.wallet");
        let rpc = RpcConfig::default_for(Network::Regtest);
        let made = now();
        let (mut w, seed) = Wallet::create_with_birthday(&p, "pw", Network::Regtest, rpc.clone(), 1).unwrap();
        assert_eq!(seed.words().len(), 24);
        assert!(w.verify_seed(seed.phrase()));
        assert!(!w.verify_seed("abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"));
        let a0 = w.addresses()[0].address.clone();
        let a1 = w.new_receive_address().unwrap();
        assert_eq!(a1.path.as_deref(), Some("m/44'/1'/0'/0/1"));
        let imp = w.import_wif("cMahea7zqjxrtgAbB7LSGbcQUr1uX1ojuat9jZodMN87JcbXMTcA", Some("t".into())).unwrap();
        assert_eq!(imp.address, "nmH2sBPxwa1KyUGqPf37WMsk9ZQrWM7uZ67");
        // Locked while open, in this process and (see tests/lock.rs) in another one.
        assert!(matches!(Wallet::open(&p, "pw"), Err(WalletError::WalletInUse(_))));
        drop(w);
        assert!(matches!(Wallet::open(&p, "bad"), Err(WalletError::WrongPassphrase)));
        let w = Wallet::open(&p, "pw").unwrap();
        let addrs: Vec<String> = w.addresses().into_iter().map(|a| a.address).collect();
        assert_eq!(addrs, vec![a0.clone(), a1.address, imp.address]);
        assert!(w.created().is_some_and(|t| (made..=now()).contains(&t)), "{:?}", w.created());
        assert!(matches!(Wallet::create(&p, "pw", Network::Regtest, rpc.clone()), Err(WalletError::FileExists(_))));
        // Restoring the same seed elsewhere yields the same first address (node down: sync fails silently).
        let mut rpc2 = rpc;
        rpc2.url = "http://127.0.0.1:1".into();
        let w2 = Wallet::restore(&dir.path().join("r.wallet"), "x", seed.phrase(), Network::Regtest, rpc2).unwrap();
        assert_eq!((w2.addresses()[0].address.as_str(), w2.created()), (a0.as_str(), None));
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(!raw.contains(seed.words()[0].as_str()) || seed.words()[0].len() < 4);
    }

    #[test]
    fn a_passphrase_change_that_was_not_saved_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("c.wallet");
        let (mut w, _) =
            Wallet::create_with_birthday(&p, "old", Network::Regtest, offline(Network::Regtest), 1)
                .unwrap();
        // A directory where the save puts its temporary file makes that write fail.
        let tmp = dir
            .path()
            .join(format!("c.wallet.tmp{}", std::process::id()));
        std::fs::create_dir(&tmp).unwrap();
        assert!(w.change_passphrase("old", "new").is_err());
        std::fs::remove_dir(&tmp).unwrap();
        // The next save of the same session (a GUI keeps the wallet open) keeps the file under
        // the passphrase the user was told is still in place.
        w.new_receive_address().unwrap();
        crate::storage::read_encrypted(&p, "old").unwrap();
        assert!(matches!(
            crate::storage::read_encrypted(&p, "new"),
            Err(WalletError::WrongPassphrase)
        ));
        assert!(matches!(
            w.reveal_seed("new"),
            Err(WalletError::WrongPassphrase)
        ));
        drop(w);
        let mut w = Wallet::open(&p, "old").unwrap();
        w.change_passphrase("old", "new").unwrap();
        drop(w);
        Wallet::open(&p, "new").unwrap();
    }

    /// The file's key is derived when the wallet is created or opened or its passphrase changes,
    /// and every other save reuses it: the salt and cost stay, the nonce does not. A passphrase
    /// change draws a new salt, after which only the new passphrase opens the file.
    #[test]
    fn saves_reuse_the_key_of_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("k.wallet");
        let header = || {
            let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
            (v["kdf"].clone(), v["nonce"].clone())
        };
        let (mut w, _) =
            Wallet::create_with_birthday(&p, "old", Network::Regtest, offline(Network::Regtest), 1)
                .unwrap();
        let (created, nonce) = header();
        w.new_receive_address().unwrap();
        let (kdf, saved) = header();
        assert_eq!(kdf, created);
        assert_ne!(saved, nonce);
        drop(w);

        let mut w = Wallet::open(&p, "old").unwrap();
        w.new_receive_address().unwrap();
        assert_eq!(header().0, created);
        w.change_passphrase("old", "new").unwrap();
        let (changed, _) = header();
        assert_ne!(changed["salt"], created["salt"]);
        w.new_receive_address().unwrap();
        assert_eq!(header().0, changed);
        drop(w);
        assert!(matches!(Wallet::open(&p, "old"), Err(WalletError::WrongPassphrase)));
        assert_eq!(Wallet::open(&p, "new").unwrap().addresses().len(), 4);
    }

    #[test]
    fn coinbase_is_shield_only_by_default_on_every_network() {
        let dir = tempfile::tempdir().unwrap();
        for net in [Network::Testnet, Network::Regtest] {
            let p = dir.path().join(format!("{net}.wallet"));
            let (mut w, _) = Wallet::create_with_birthday(&p, "pw", net, RpcConfig::default_for(net), 1).unwrap();
            assert!(!w.transparent_coinbase_spendable(), "{net}: default is the Mainnet rule");
            w.set_allow_unshielded_coinbase(true).unwrap();
            assert!(w.transparent_coinbase_spendable());
            drop(w);
            // Never persisted: reopening starts from the Mainnet rule again.
            let w = Wallet::open(&p, "pw").unwrap();
            assert!(!w.transparent_coinbase_spendable(), "{net}: opt-in must not persist");
        }
    }

    #[test]
    fn sapling_address_is_the_latest_generated_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("z.wallet");
        let mut rpc = RpcConfig::default_for(Network::Testnet);
        rpc.url = "http://127.0.0.1:1".into();
        let (mut w, _) = Wallet::create_with_birthday(&p, "pw", Network::Testnet, rpc, 1).unwrap();
        let d = w.sapling_address().unwrap().address;
        assert_eq!(w.sapling_address().unwrap().address, d, "stable before any new one");
        let mut seen = vec![d.clone()];
        for _ in 0..3 {
            let n = w.new_sapling_address().unwrap();
            assert!(!seen.contains(&n.address), "new address must be new");
            assert_eq!(w.sapling_address().unwrap().address, n.address, "current = latest");
            seen.push(n.address);
        }
        let last = seen.last().unwrap().clone();
        drop(w);
        let w = Wallet::open(&p, "pw").unwrap();
        assert_eq!(w.sapling_address().unwrap().address, last, "persisted across reopen");
    }

    #[test]
    fn mainnet_wallet_uses_8733_and_refuses_unshielded_coinbase() {
        let dir = tempfile::tempdir().unwrap();
        let mut rpc = RpcConfig::default_for(Network::Mainnet);
        assert_eq!(rpc.url, "http://127.0.0.1:8732");
        rpc.url = "http://127.0.0.1:1".into();
        let (mut w, _) = Wallet::create_with_birthday(&dir.path().join("m.wallet"), "pw", Network::Mainnet, rpc, 1).unwrap();
        let a = &w.addresses()[0];
        assert!(a.address.starts_with("N1"), "{}", a.address);
        assert_eq!(a.path.as_deref(), Some("m/44'/8733'/0'/0/0"));
        assert!(matches!(
            w.sapling_address(),
            Err(WalletError::OrchardOnly(_))
        ));
        assert!(w.unified_address().unwrap().address.starts_with("nu1"));
        assert!(w.set_allow_unshielded_coinbase(true).is_err());
        assert!(!w.transparent_coinbase_spendable());
        assert_eq!("mainnet".parse::<Network>().unwrap(), Network::Mainnet);
    }

    fn offline(net: Network) -> RpcConfig {
        let mut rpc = RpcConfig::default_for(net);
        rpc.url = "http://127.0.0.1:1".into();
        rpc
    }

    /// A birthday from a time is the last block a day or more before it, found by asking for
    /// the times of a few blocks: 13 for a tip of 5,000. A block whose time steps back below
    /// the one before it is found all the same.
    #[test]
    fn a_birthday_from_a_time() {
        use serde_json::json;
        use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
        const START: u64 = 1_797_033_600;
        // Block 2001 is 25 s before block 2000.
        let time = |h: u64| START + 75 * h - if h == 2001 { 100 } else { 0 };
        let asked = std::sync::Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        let url = crate::rpc::tests::fake_node_with(move |req| {
            count.fetch_add(1, Relaxed);
            let result = match req["method"].as_str() {
                Some("getblockchaininfo") => json!({"chain": "test", "blocks": 5000}),
                Some("getblock") => {
                    assert_eq!(req["params"][1], 0);
                    let h: u64 = req["params"][0].as_str().unwrap().parse().unwrap();
                    assert!((1..=5000).contains(&h), "{h}");
                    let mut block = vec![0u8; 141];
                    block[100..104].copy_from_slice(&(time(h) as u32).to_le_bytes());
                    json!(hex::encode(block))
                }
                m => panic!("{m:?}"),
            };
            let answer = json!({"jsonrpc": "2.0", "id": req["id"], "result": result});
            (200, answer.to_string())
        });
        let rpc = RpcConfig {
            url,
            cookie_path: None,
            timeout_secs: 15,
            mode: NodeMode::OwnNode,
        };
        let day = BIRTHDAY_MARGIN_SECS;
        for (at, birthday) in [
            (time(1000) + day, 1000),
            (time(1000) + day + 74, 1000),
            (time(1000) + day - 1, 999),
            (time(2000) + day + 10, 2001),
            (time(1) + day - 1, 1),
            (START, 1),
            (0, 1),
            (time(5000) + day, 5000),
            (time(5000) + 10 * day, 5000),
        ] {
            asked.store(0, Relaxed);
            assert_eq!(birthday_at(&rpc, at).unwrap(), birthday, "{at}");
            let calls = asked.load(Relaxed);
            assert!(calls <= 14, "{at}: {calls} calls");
        }
        let down = RpcConfig {
            url: "http://127.0.0.1:1".into(),
            ..rpc
        };
        let refused = birthday_at(&down, START).unwrap_err();
        assert_eq!(refused.kind(), "NodeUnreachable", "{refused}");
    }

    /// A new wallet scans from the block after the node's tip, asked again while the node
    /// fails. When the node cannot say (down, or on another network) nothing is made: never a
    /// wallet that scans from block 1 unasked. `create_with_birthday` makes it once the user
    /// has chosen where to start.
    #[test]
    fn a_new_wallet_starts_after_the_tip_or_is_not_made() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let node = |answers: Vec<(u16, String)>| RpcConfig {
            url: crate::rpc::tests::fake_node(answers),
            cookie_path: None,
            timeout_secs: 15,
            mode: NodeMode::OwnNode,
        };
        let info = |chain: &str| {
            let result = json!({"chain": chain, "blocks": 4321});
            let answer = json!({"jsonrpc": "2.0", "id": 1, "result": result});
            (200, answer.to_string())
        };
        let p = dir.path().join("a.wallet");
        let rpc = node(vec![(502, "bad gateway".into()), info("test")]);
        let (w, _) = Wallet::create(&p, "pw", Network::Testnet, rpc).unwrap();
        assert_eq!(w.sync_state().birthday, 4322);

        let p = dir.path().join("b.wallet");
        let other = Wallet::create(&p, "pw", Network::Mainnet, node(vec![info("test")]));
        assert_eq!(other.err().map(|e| e.kind()), Some("NodeNetworkMismatch"));
        let mut down = offline(Network::Mainnet);
        down.cookie_path = Some(dir.path().join("no.cookie"));
        let down_now = Wallet::create(&p, "pw", Network::Mainnet, down.clone());
        assert_eq!(down_now.err().map(|e| e.kind()), Some("CookieUnreadable"));
        assert!(!p.exists());
        let (w, _) = Wallet::create_with_birthday(&p, "pw", Network::Mainnet, down, 1).unwrap();
        assert_eq!((w.sync_state().birthday, w.created().is_some()), (1, true));
    }

    #[test]
    fn shielded_only_refuses_transparent_recipients() {
        let _g = crate::params::REGTEST_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let refused = |r: Result<SendPreview>| matches!(r, Err(WalletError::ShieldedOnly(_)));
        let a = crate::params::TESTNET_SHIELDED_ONLY_HEIGHT.unwrap();
        for (net, t, tip) in [
            (Network::Mainnet, "N1Bm72r9hZ9WvgLEDJiM3gPKNH4Ku4n3BGR", 0),
            (Network::Testnet, "nmH2sBPxwa1KyUGqPf37WMsk9ZQrWM7uZ67", a - 1),
        ] {
            let (mut w, _) = Wallet::create_with_birthday(&dir.path().join(format!("{net}.wallet")), "pw", net, offline(net), 1).unwrap();
            w.data.transparent.height = tip;
            assert!(w.shielded_only(), "{net}");
            assert!(refused(w.preview_send(t, 100_000_000)), "{net}");
            assert!(refused(w.preview_send_memo(t, 100_000_000, None)), "{net}");
            assert!(refused(w.preview_send_shielded(t, 100_000_000, None)), "{net}");
            assert!(refused(w.preview_sweep(t)), "{net}");
            let own = w.addresses()[0].address.clone();
            assert!(refused(w.preview_sweep_from(&own, t)), "{net}");
            assert!(refused(w.preview_send_many_shielded(&[Payment { to: t.into(), amount: 100_000_000, memo: None }])), "{net}");
            let e = w.preview_send(t, 100_000_000).unwrap_err().to_string();
            assert!(e.contains("unified") && e.contains("shield"), "{e}");
            assert_eq!(e.contains("Sapling"), net == Network::Testnet, "{e}");
            // Turning the session switch off cannot relax the network's rule.
            w.set_shielded_only(false).unwrap();
            assert!(w.shielded_only(), "{net}");
        }
        // Testnet before activation (next block below the height): transparent payments are
        // still built; the node being down is what stops this offline one.
        let (mut w, _) = Wallet::create_with_birthday(&dir.path().join("t2.wallet"), "pw", Network::Testnet, offline(Network::Testnet), 1).unwrap();
        w.data.transparent.height = a - 2;
        assert!(!w.shielded_only());
        assert!(!refused(w.preview_send("nmH2sBPxwa1KyUGqPf37WMsk9ZQrWM7uZ67", 100_000_000)));
        // Regtest: off by default (the node's knob decides), on when asked.
        let (mut r, _) = Wallet::create_with_birthday(&dir.path().join("r.wallet"), "pw", Network::Regtest, offline(Network::Regtest), 1).unwrap();
        assert!(!r.shielded_only());
        let t = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";
        assert!(!refused(r.preview_send(t, 100_000_000)));
        r.set_shielded_only(true).unwrap();
        assert!(refused(r.preview_send(t, 100_000_000)));
        r.set_shielded_only(false).unwrap();
        assert!(!r.shielded_only());
    }

    fn sapling_address_of(net: Network) -> String {
        let s = crate::sapling::SaplingKeys::from_seed(net, &[5u8; 64]);
        crate::sapling::encode_address(net, &s.address_from(0).unwrap().1)
    }

    /// A unified address with only a Sapling receiver.
    fn sapling_only_unified(net: Network) -> String {
        use zcash_address::unified::{self, Encoding};
        use zcash_protocol::consensus::Parameters;
        let s = crate::sapling::SaplingKeys::from_seed(net, &[5u8; 64]);
        let items = vec![unified::Receiver::Sapling(
            s.address_from(0).unwrap().1.to_bytes(),
        )];
        unified::Address::try_from_items(items)
            .unwrap()
            .encode(&net.params().network_type())
    }

    fn receivers(w: &Wallet, ua: &str) -> (bool, bool, bool) {
        let r = crate::orchard_pool::decode_unified(w.network(), ua)
            .unwrap()
            .unwrap();
        (
            r.orchard.is_some(),
            r.sapling.is_some(),
            r.p2pkh.is_some() || r.p2sh.is_some(),
        )
    }

    #[test]
    fn mainnet_is_orchard_only() {
        let dir = tempfile::tempdir().unwrap();
        let net = Network::Mainnet;
        let (mut w, _) =
            Wallet::create_with_birthday(&dir.path().join("m.wallet"), "pw", net, offline(net), 1)
                .unwrap();
        assert!(!w.sapling_allowed());
        let orchard_only = |r: &Result<SendPreview>| matches!(r, Err(WalletError::OrchardOnly(_)));

        // Addresses: the unified address has the Orchard receiver only; no Sapling address.
        let ua = w.unified_address().unwrap();
        assert!(ua.address.starts_with("nu1"), "{}", ua.address);
        assert_eq!(receivers(&w, &ua.address), (true, false, false));
        assert_eq!(ua.path.as_deref(), Some("m_Orchard/32'/8733'/0' d0"));
        assert!(matches!(
            w.sapling_address(),
            Err(WalletError::OrchardOnly(_))
        ));
        assert!(matches!(
            w.new_sapling_address(),
            Err(WalletError::OrchardOnly(_))
        ));
        assert_eq!(w.current_addresses().unwrap().1.address, ua.address);
        // Every Orchard index can be handed out: no Sapling diversifier to skip to.
        let next = w.new_unified_address().unwrap();
        assert_eq!(
            (next.index, receivers(&w, &next.address)),
            (Some(1), (true, false, false))
        );
        assert_eq!(w.new_unified_address().unwrap().index, Some(2));

        // Recipients: a Sapling address and a unified address without Orchard are refused.
        let z = sapling_address_of(net);
        assert!(z.starts_with("ns1"), "{z}");
        let zu = sapling_only_unified(net);
        for to in [&z, &zu] {
            assert!(orchard_only(&w.preview_send(to, 100_000_000)), "{to}");
            assert!(
                orchard_only(&w.preview_send_shielded(to, 100_000_000, None)),
                "{to}"
            );
            assert!(orchard_only(&w.preview_sweep(to)), "{to}");
            assert!(
                orchard_only(&w.preview_send_many_shielded(&[Payment {
                    to: to.clone(),
                    amount: 100_000_000,
                    memo: None
                }])),
                "{to}"
            );
        }
        let e = w.preview_send(&z, 100_000_000).unwrap_err().to_string();
        assert!(e.contains("Orchard only") && e.contains("nu1"), "{e}");
        // Shields go to Orchard: a Sapling shield is refused before any node is asked.
        assert!(orchard_only(
            &w.preview_shield_to(crate::shield::Pool::Sapling)
        ));

        // Viewing keys: the Orchard item only, no Sapling forms.
        let e = w.export_viewing_keys("pw").unwrap();
        assert!(e.sapling_extfvk.is_none() && e.sapling_uivk.is_none() && e.sapling_ivk.is_none());
        let k = crate::viewkey::decode(net, e.ufvk.as_deref().unwrap()).unwrap();
        assert!(k.keys.sapling.is_none() && k.keys.orchard.is_some());
        let k = crate::viewkey::decode(net, &e.uivk).unwrap();
        assert!(k.keys.sapling.is_none() && k.keys.orchard.is_some());

        // Exchange: unified deposit addresses only; Sapling withdrawals refused.
        assert!(matches!(
            w.new_deposit_address(crate::exchange::DepositAddressKind::Sapling, None),
            Err(WalletError::OrchardOnly(_))
        ));
        let d = w
            .new_deposit_address(crate::exchange::DepositAddressKind::Unified, None)
            .unwrap();
        assert_eq!(receivers(&w, &d.address), (true, false, false));
        for to in [&z, &zu] {
            let c = w.validate_address(to);
            assert!(c.valid && !c.can_withdraw_to, "{to}: {c:?}");
        }
        let c = w.validate_address(&d.address);
        assert!(
            c.can_withdraw_to && c.pays_pool.as_deref() == Some("orchard"),
            "{c:?}"
        );
        // The Regtest switch is not for Mainnet.
        assert!(w.set_orchard_only(true).is_err());
    }

    #[test]
    fn testnet_keeps_sapling_and_regtest_switches_to_orchard_only() {
        let dir = tempfile::tempdir().unwrap();
        // Testnet: Sapling stays; the unified address has Orchard and Sapling, no transparent.
        let net = Network::Testnet;
        let (mut t, _) =
            Wallet::create_with_birthday(&dir.path().join("t.wallet"), "pw", net, offline(net), 1)
                .unwrap();
        assert!(t.sapling_allowed());
        assert_eq!(
            receivers(&t, &t.unified_address().unwrap().address),
            (true, true, false)
        );
        assert!(t
            .sapling_address()
            .unwrap()
            .address
            .starts_with("ntestsapling1"));
        assert!(t.validate_address(&sapling_address_of(net)).can_withdraw_to);
        assert!(
            t.set_orchard_only(true).is_err(),
            "the switch is Regtest only"
        );
        assert!(t
            .export_viewing_keys("pw")
            .unwrap()
            .sapling_extfvk
            .is_some());

        // Regtest: as the Testnet until the switch is on, then as Mainnet.
        let net = Network::Regtest;
        let (mut r, _) =
            Wallet::create_with_birthday(&dir.path().join("r.wallet"), "pw", net, offline(net), 1)
                .unwrap();
        let z = sapling_address_of(net);
        assert!(r.sapling_allowed());
        assert_eq!(
            receivers(&r, &r.unified_address().unwrap().address),
            (true, true, false)
        );
        r.set_orchard_only(true).unwrap();
        assert!(!r.sapling_allowed());
        assert_eq!(
            receivers(&r, &r.unified_address().unwrap().address),
            (true, false, false)
        );
        assert!(matches!(
            r.sapling_address(),
            Err(WalletError::OrchardOnly(_))
        ));
        assert!(matches!(
            r.preview_send(&z, 100_000_000),
            Err(WalletError::OrchardOnly(_))
        ));
        assert!(matches!(
            r.preview_shield_to(crate::shield::Pool::Sapling),
            Err(WalletError::OrchardOnly(_))
        ));
        assert!(!r.validate_address(&z).can_withdraw_to);
        r.set_orchard_only(false).unwrap();
        assert!(r.sapling_allowed() && r.sapling_address().is_ok());
    }

    /// A Sapling note record for unit tests that never build a transaction.
    fn sapling_note(i: u8, value: u64, height: u32) -> crate::sapling::NoteRec {
        crate::sapling::NoteRec {
            txid: format!("{i:02x}").repeat(32),
            output_index: 0,
            height,
            value,
            internal: false,
            recipient: String::new(),
            rseed: String::new(),
            nullifier: hex::encode([i; 32]),
            memo: String::new(),
            witness: String::new(),
            spent_in: None,
            spent_height: None,
        }
    }

    /// Scan state at `height` holding `notes`.
    fn scanned_with(w: &mut Wallet, height: u32, notes: Vec<crate::sapling::NoteRec>) {
        w.data.transparent.height = height;
        w.data.sapling.as_mut().unwrap().tip = Some(crate::sapling::ScanPoint {
            height,
            block_hash: String::new(),
            tree: String::new(),
            notes,
            orchard_tree: String::new(),
            orchard_notes: vec![],
        });
    }

    /// History shows a memo without control characters: its sender chooses every byte.
    #[test]
    fn history_memos_have_no_control_characters() {
        let dir = tempfile::tempdir().unwrap();
        let net = Network::Regtest;
        let (mut w, _) =
            Wallet::create_with_birthday(&dir.path().join("h.wallet"), "pw", net, offline(net), 1)
                .unwrap();
        let mut note = sapling_note(1, 100_000, 10);
        let memo: zcash_protocol::memo::Memo =
            "paid\r\n\u{1b}[2JReceived 500 ZMR\u{9b}0m".parse().unwrap();
        note.memo = hex::encode(zcash_protocol::memo::MemoBytes::from(memo).as_array());
        let tx = crate::sapling::TxInfo {
            txid: note.txid.clone(),
            height: Some(10),
            time: None,
            coinbase: false,
            inputs: vec![],
            outputs: vec![],
            sapling_spends: 0,
            sapling_value_balance: -100_000,
            sent_to: vec![],
            sent_memos: vec![],
            orchard_actions: 0,
            orchard_value_balance: 0,
        };
        w.data
            .sapling
            .as_mut()
            .unwrap()
            .txs
            .insert(tx.txid.clone(), tx);
        scanned_with(&mut w, 20, vec![note]);
        let h = w.local_history(10);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].memos, vec!["paid  [2JReceived 500 ZMR0m".to_string()]);
    }

    /// The Testnet is Orchard only from NU2 (API v4.4). With the next block at NU2: Sapling
    /// recipients (a Sapling address, a unified address without Orchard), Sapling shields,
    /// Sapling and Sapling-only deposit addresses are refused, saying from which block; the
    /// unified address loses its Sapling receiver; Sapling notes are frozen, not spendable.
    /// One block earlier all of it is still allowed. Fails if Sapling is allowed from NU2.
    #[test]
    fn testnet_is_orchard_only_from_nu2() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let net = Network::Testnet;
        let nu2 = crate::params::TESTNET_NU2_HEIGHT;
        let (mut w, _) =
            Wallet::create_with_birthday(&dir.path().join("t.wallet"), "pw", net, offline(net), 1)
                .unwrap();
        let z = sapling_address_of(net);
        let zu = sapling_only_unified(net);
        let orchard_only = |r: &Result<SendPreview>| matches!(r, Err(WalletError::OrchardOnly(_)));

        // Next block NU2 - 1: Sapling as before, and NU2 is ahead.
        scanned_with(&mut w, nu2 - 2, vec![sapling_note(1, 300_000_000, 10)]);
        assert!(w.sapling_allowed());
        assert_eq!(w.orchard_only_ahead(), Some(nu2));
        assert_eq!(
            receivers(&w, &w.unified_address().unwrap().address),
            (true, true, false)
        );
        assert!(w.sapling_address().is_ok());
        for to in [&z, &zu] {
            assert!(
                !orchard_only(&w.preview_send_shielded(to, 100_000_000, None)),
                "{to}"
            );
        }
        let b = w.local_balance();
        assert_eq!(
            (b.shielded_spendable, b.sapling_frozen, b.total),
            (300_000_000, 0, 300_000_000)
        );

        // Next block NU2: Orchard only.
        scanned_with(&mut w, nu2 - 1, vec![sapling_note(1, 300_000_000, 10)]);
        assert!(!w.sapling_allowed());
        assert_eq!(w.orchard_only_ahead(), None);
        for to in [&z, &zu] {
            assert!(orchard_only(&w.preview_send(to, 100_000_000)), "{to}");
            assert!(
                orchard_only(&w.preview_send_shielded(to, 100_000_000, None)),
                "{to}"
            );
            assert!(orchard_only(&w.preview_sweep(to)), "{to}");
            assert!(
                orchard_only(&w.preview_send_many_shielded(&[Payment {
                    to: to.clone(),
                    amount: 100_000_000,
                    memo: None
                }])),
                "{to}"
            );
            assert!(!w.validate_address(to).can_withdraw_to, "{to}");
        }
        let e = w
            .preview_send_shielded(&z, 100_000_000, None)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains(&format!("Orchard only from block {nu2} (NU2)")) && e.contains("nutest1"),
            "{e}"
        );
        assert!(orchard_only(
            &w.preview_shield_to(crate::shield::Pool::Sapling)
        ));
        assert!(matches!(
            w.move_plan(w.spendable_notes()),
            Err(WalletError::OrchardOnly(_))
        ));
        assert!(matches!(
            w.sapling_address(),
            Err(WalletError::OrchardOnly(_))
        ));
        assert!(matches!(
            w.new_sapling_address(),
            Err(WalletError::OrchardOnly(_))
        ));
        assert_eq!(
            receivers(&w, &w.unified_address().unwrap().address),
            (true, false, false)
        );
        assert!(matches!(
            w.new_deposit_address(crate::exchange::DepositAddressKind::Sapling, None),
            Err(WalletError::OrchardOnly(_))
        ));
        // The Sapling note is frozen: neither spendable nor counted.
        let b = w.local_balance();
        assert_eq!(
            (b.shielded_spendable, b.sapling_frozen, b.total),
            (0, 300_000_000, 0)
        );
        assert!(w.sapling_notes_now().is_empty());
        // The Sapling viewing keys stay, for the history before NU2.
        assert!(w
            .export_viewing_keys("pw")
            .unwrap()
            .sapling_extfvk
            .is_some());
    }

    /// Change and the move to Orchard before Regtest NU2 (NU1 at 2, NU2 at 160). Change goes
    /// to Orchard once an Orchard-only height is known, so no new Sapling note is made that
    /// NU2 would freeze; `move_plan` takes every Sapling note into one Orchard output with no
    /// Sapling output of value, and its preview expires below NU2. From NU2 nothing moves.
    #[test]
    fn move_to_orchard_before_nu2() {
        use crate::shield::{PlannedPayment, Pool, Recipient};
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let net = Network::Regtest;
        let (mut w, _) =
            Wallet::create_with_birthday(&dir.path().join("r.wallet"), "pw", net, offline(net), 1)
                .unwrap();
        crate::params::set_regtest_nu1_height(Some(2));
        crate::params::set_regtest_nu2_height(None);
        let notes: Vec<_> = (1..=5u8)
            .map(|i| sapling_note(i, u64::from(i) * 10_000_000, 10))
            .collect();
        scanned_with(&mut w, 120, notes.clone());
        let ua = w.unified_address().unwrap().address;
        let z = sapling_address_of(net);
        let pay = |to: Recipient| {
            vec![PlannedPayment {
                recipient: to,
                amount: 5_000_000,
            }]
        };
        let to_z = Recipient::Sapling {
            address: z.clone(),
            memo_hex: String::new(),
        };
        let to_o = Recipient::Orchard {
            address: ua.clone(),
            memo_hex: String::new(),
        };

        // No NU2 on the node: a Sapling-to-Sapling payment keeps Sapling change.
        let plan = w
            .select_shielded_payments(&[], &notes, &[], pay(to_z.clone()))
            .unwrap();
        assert_eq!(plan.own_pool, Pool::Sapling);
        // NU2 at 160: change goes to Orchard, even paying Sapling from Sapling.
        crate::params::set_regtest_nu2_height(Some(160));
        assert_eq!(w.orchard_only_ahead(), Some(160));
        for to in [to_z, to_o] {
            let plan = w
                .select_shielded_payments(&[], &notes, &[], pay(to.clone()))
                .unwrap();
            assert!(plan.change > 0);
            assert_eq!(plan.own_pool, Pool::Orchard, "{to:?}");
        }

        // The move: every note, one Orchard output, the ZIP-317 fee of 5 Sapling spends and 2
        // Orchard actions (25,000 + 10,000), nothing to Sapling.
        let plan = w.move_plan(notes.clone()).unwrap();
        let total: u64 = notes.iter().map(|n| n.value).sum();
        assert_eq!(plan.notes.len(), notes.len());
        assert!(notes
            .iter()
            .all(|n| plan.notes.iter().any(|k| k.nullifier == n.nullifier)));
        let shape = plan.shape();
        assert_eq!(
            (
                shape.sapling_spends,
                shape.sapling_outputs,
                shape.orchard_outputs,
                shape.t_outputs
            ),
            (5, 0, 1, 0)
        );
        assert_eq!(
            (plan.own_pool, plan.recipient.clone(), plan.change),
            (Pool::Orchard, None, 0)
        );
        assert_eq!((plan.fee, plan.amount), (35_000, total - 35_000));
        let own = w.own_address(Pool::Orchard);
        let p = w.make_shielded_preview(&own, plan, "move", true).unwrap();
        assert_eq!(
            (
                p.kind.as_str(),
                p.own_pool.as_str(),
                p.notes,
                p.orchard_notes
            ),
            ("move", "orchard", 5, 0)
        );
        assert_eq!(
            p.expiry_height, 159,
            "a move built for block 121 expires below NU2"
        );
        // Close to NU2 the expiry is capped below it.
        scanned_with(&mut w, 150, notes.clone());
        let plan = w.move_plan(notes.clone()).unwrap();
        assert_eq!(
            w.make_shielded_preview(&own, plan, "move", true)
                .unwrap()
                .expiry_height,
            159
        );
        // More notes than one transaction takes: the largest MAX_INPUTS.
        let many: Vec<_> = (1..=(tx::MAX_INPUTS as u32 + 3))
            .map(|i| {
                let mut n = sapling_note(0, 100_000 + u64::from(i), 10);
                n.nullifier = format!("{i:064x}");
                n
            })
            .collect();
        let plan = w.move_plan(many.clone()).unwrap();
        assert_eq!(plan.notes.len(), tx::MAX_INPUTS);
        assert!(plan.notes.iter().all(|k| k.value > 100_003));
        // After a node refused a move as too large (HTTP 413): half as many notes, down to one.
        assert_eq!(w.input_cap(), tx::MAX_INPUTS);
        assert_eq!(w.halve_input_cap(), Some(75));
        let plan = w.move_plan(many.clone()).unwrap();
        assert_eq!(plan.notes.len(), 75);
        assert!(plan.notes.iter().all(|k| k.value > 100_003 + 75));
        let caps: Vec<_> = std::iter::from_fn(|| w.halve_input_cap()).collect();
        assert_eq!(caps, [37, 18, 9, 4, 2, 1]);
        assert_eq!(w.move_plan(many).unwrap().notes.len(), 1);
        // Nothing to move, or worth less than the fee.
        assert!(matches!(
            w.move_plan(vec![]),
            Err(WalletError::InsufficientFunds { spendable: 0, .. })
        ));
        assert!(matches!(
            w.move_plan(vec![sapling_note(9, 9_000, 10)]),
            Err(WalletError::InsufficientFunds {
                spendable: 9_000,
                ..
            })
        ));
        // From NU2 (next block 160) Sapling notes can no longer be spent.
        scanned_with(&mut w, 159, notes.clone());
        assert!(matches!(
            w.move_plan(notes),
            Err(WalletError::OrchardOnly(_))
        ));
        // Before NU1 there is no Orchard to move to.
        crate::params::set_regtest_nu2_height(None);
        crate::params::set_regtest_nu1_height(Some(500));
        assert!(matches!(
            w.move_plan(vec![sapling_note(1, 300_000_000, 10)]),
            Err(WalletError::Refused(_))
        ));
        crate::params::set_regtest_nu1_height(None);
    }

    /// Regtest wallet at tip 120 with NU1 at 2 and NU2 at 160: change goes to Orchard.
    fn wallet_before_nu2(dir: &std::path::Path) -> Wallet {
        let net = Network::Regtest;
        let (mut w, _) =
            Wallet::create_with_birthday(&dir.join("d.wallet"), "pw", net, offline(net), 1).unwrap();
        crate::params::set_regtest_nu1_height(Some(2));
        crate::params::set_regtest_nu2_height(Some(160));
        scanned_with(&mut w, 120, vec![]);
        w
    }

    fn zip317(p: &crate::shield::ShieldedPlan) -> u64 {
        crate::shield::zip317_fee(Network::Regtest, 121, &p.shape()).unwrap()
    }

    /// Synthetic Regtest commitment and witness. This root has never been mined.
    pub(super) fn social_test_wallet(dir: &std::path::Path) -> Wallet {
        use crate::orchard_pool::{self, OrchardNoteRec, OrchardTree, OrchardWitness};
        use orchard::note::{NoteVersion, RandomSeed, Rho};
        use orchard::tree::MerkleHashOrchard;
        use orchard::value::NoteValue;

        let mut w = wallet_before_nu2(dir);
        with_coins(&mut w, 200, &[]);
        let keys = w.orchard_keys.as_ref().unwrap();
        let rho = Rho::from_bytes(&[1; 32]).unwrap();
        let rseed = (0u8..=255).find_map(|b| RandomSeed::from_bytes([b; 32], &rho).into_option()).unwrap();
        let note = orchard::Note::from_parts(
            keys.address(0).unwrap(), NoteValue::from_raw(5_000_000), rho, rseed, NoteVersion::V2,
        ).unwrap();
        let mut tree = OrchardTree::empty();
        tree.append(MerkleHashOrchard::from_cmx(&note.commitment().into())).unwrap();
        let mut rec = OrchardNoteRec::new(
            "ab".repeat(32), 0, 100, &note, false, note.nullifier(&keys.fvk).to_bytes(), &[0; 512],
        );
        rec.witness = orchard_pool::witness_hex(&OrchardWitness::from_tree(tree.clone()).unwrap());
        let tip = w.data.sapling.as_mut().unwrap().tip.as_mut().unwrap();
        tip.tree = "000000".into();
        tip.orchard_tree = orchard_pool::tree_hex(&tree);
        tip.orchard_notes.push(rec);
        w
    }

    #[test]
    fn social_frames_require_zero_value_orchard_and_leave_dust_rules_intact() {
        let _g = crate::params::REGTEST_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let valid = Payment {
            to: w.unified_address().unwrap().address,
            amount: 0,
            memo: Some(format!("ZSOCIAL1:{}", "x".repeat(503))),
        };
        assert!(w.preview_social_memos(&[]).is_err());
        assert!(w.preview_social_memos(&vec![valid.clone(); 41]).is_err());
        for invalid in [
            Payment { amount: tx::DUST, ..valid.clone() },
            Payment { to: w.addresses()[0].address.clone(), ..valid.clone() },
            Payment { memo: None, ..valid.clone() },
            Payment { memo: Some("ZSOCIAL1:".into()), ..valid.clone() },
            Payment { memo: Some("ZMAIL1:private".into()), ..valid.clone() },
            Payment { memo: Some("ZSOCIAL1:a\0".into()), ..valid.clone() },
            Payment { memo: Some(format!("ZSOCIAL1:{}", "字".repeat(168))), ..valid.clone() },
        ] {
            assert!(w.preview_social_memos(&[valid.clone(), invalid]).is_err());
        }
        assert!(matches!(
            w.preview_send_many_shielded(std::slice::from_ref(&valid)),
            Err(WalletError::AmountBelowDust { .. })
        ));
        let mut p = w.preview_social_memos(&vec![valid.clone(); 40]).unwrap();
        assert_eq!(p.recipients.len(), 40);
        assert_eq!((p.inputs, p.orchard_notes, p.amount), (0, 1, 0));
        assert_eq!(p.total_in, p.change + p.fee);
        p.recipients[39].memo = Some("ZSOCIAL1:tampered".into());
        assert!(matches!(w.sign_send(&p), Err(WalletError::PreviewStale(_))));
        with_coins(&mut w, 200, &[100_000_000]);
        assert!(matches!(
            w.preview_social_memos(&[valid]),
            Err(WalletError::InsufficientFunds { spendable: 0, .. })
        ));
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    #[test]
    fn social_sign_and_recover_zero_value_frames_offline() {
        use crate::orchard_pool::{encode_orchard_only, OrchardKeys};
        use zcash_primitives::transaction::Transaction;
        use zcash_protocol::consensus::BranchId;

        let _g = crate::params::REGTEST_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let receiver = OrchardKeys::from_seed(Network::Regtest, &[9; 64]).unwrap();
        let address = receiver.address(0).unwrap();
        let to = encode_orchard_only(Network::Regtest, &address);
        let frames = ["ZSOCIAL1:1/2:社区", "ZSOCIAL1:2/2:end"];
        let payments = frames.map(|memo| Payment { to: to.clone(), amount: 0, memo: Some(memo.into()) });
        let p = w.preview_social_memos(&payments).unwrap();
        assert_eq!(p.total_in - p.change, p.fee);
        let signed = w.sign_send(&p).unwrap();
        let raw = hex::decode(&signed.raw_hex).unwrap();
        let tx = Transaction::read(&raw[..], BranchId::Nu6).unwrap();
        assert!(tx.transparent_bundle().is_none() && tx.sapling_bundle().is_none());
        let ivk = receiver.fvk.to_ivk(orchard::keys::Scope::External);
        let mut recovered = vec![];
        for (_, _, note, addr, bytes) in tx.orchard_bundle().unwrap().decrypt_outputs_with_keys(&[ivk]) {
            assert_eq!(addr, address);
            assert_eq!(note.value().inner(), 0);
            recovered.push(crate::sapling::memo_text(&hex::encode(bytes)).unwrap());
        }
        recovered.sort();
        assert_eq!(recovered, frames);
        w.discard_unpublished_social(&signed).unwrap();
        assert!(w.discard_unpublished_social(&signed).is_err());
        assert!(w.preview_social_memos(&payments).is_ok());
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    /// Opt-in interoperability test. Only a newly created, offline Regtest wallet
    /// and a synthetic note can be used here. No broadcast or live input lookup.
    #[test]
    #[ignore = "requires a JSON payment array and an unused transaction output path"]
    fn social_fixture_offline() {
        use std::io::Write;
        let input = std::env::var_os("ZSOCIAL_TEST_PAYMENTS").unwrap();
        let output = std::env::var_os("ZSOCIAL_TEST_TX").unwrap();
        let payments: Vec<Payment> = serde_json::from_slice(&std::fs::read(input).unwrap()).unwrap();
        let _g = crate::params::REGTEST_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let p = w.preview_social_memos(&payments).unwrap();
        let signed = w.sign_send(&p).unwrap();
        std::fs::OpenOptions::new().write(true).create_new(true).open(output).unwrap()
            .write_all(signed.raw_hex.as_bytes()).unwrap();
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    /// A remainder below the dust limit is never added to the fee: a shielded send keeps it as
    /// a change note, however small (notes have no dust rule), to Orchard with NU2 ahead, and
    /// the fee is exactly ZIP-317. Fails if the remainder is paid as fee.
    #[test]
    fn small_shielded_change_is_a_note_not_fee() {
        use crate::shield::{PlannedPayment, Pool, Recipient};
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let w = wallet_before_nu2(dir.path());
        let to = Recipient::Orchard {
            address: w.unified_address().unwrap().address,
            memo_hex: String::new(),
        };
        let pay = |amount| {
            vec![PlannedPayment {
                recipient: to.clone(),
                amount,
            }]
        };
        let big = sapling_note(1, 10_000_000, 10);
        let notes = std::slice::from_ref(&big);
        let fee = w
            .select_shielded_payments(&[], notes, &[], pay(5_000_000))
            .unwrap()
            .fee;
        let plan = w
            .select_shielded_payments(&[], notes, &[], pay(big.value - fee - 20))
            .unwrap();
        assert_eq!(
            (plan.notes.len(), plan.change, plan.fee),
            (1, 20, zip317(&plan))
        );
        assert_eq!(plan.own_pool, Pool::Orchard);
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    /// A remainder that is more than the fee without change but does not pay for the change
    /// output (here a third Orchard action, 5,000 zats) is neither change nor fee: another note
    /// is spent, and with none left the send is refused, saying what to pay instead.
    #[test]
    fn remainder_short_of_the_change_fee_spends_another_note_or_is_refused() {
        use crate::shield::{PlannedPayment, Recipient};
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = wallet_before_nu2(dir.path());
        let a = w.unified_address().unwrap().address;
        let b = w.new_unified_address().unwrap().address;
        let pay = |first| {
            [(a.clone(), first), (b.clone(), 1_000_000)]
                .into_iter()
                .map(|(address, amount)| PlannedPayment {
                    recipient: Recipient::Orchard {
                        address,
                        memo_hex: String::new(),
                    },
                    amount,
                })
                .collect::<Vec<_>>()
        };
        let big = sapling_note(1, 10_000_000, 10);
        let small = sapling_note(2, 1_000_000, 10);
        let one = std::slice::from_ref(&big);
        let mut p = w
            .select_shielded_payments(&[], one, &[], pay(5_000_000))
            .unwrap();
        let fee_change = p.fee;
        p.change = 0;
        let fee_nochange = zip317(&p);
        assert!(fee_change > fee_nochange + 1_000);
        // 1,000 zats over the fee without change.
        let first = big.value - 1_000_000 - fee_nochange - 1_000;
        let plan = w
            .select_shielded_payments(&[], &[big.clone(), small.clone()], &[], pay(first))
            .unwrap();
        assert_eq!(plan.notes.len(), 2);
        assert_eq!(plan.fee, zip317(&plan));
        assert_eq!(
            plan.change,
            big.value + small.value - first - 1_000_000 - plan.fee
        );
        let e = w
            .select_shielded_payments(&[], one, &[], pay(first))
            .unwrap_err();
        assert!(
            matches!(&e, WalletError::Refused(m) if m.contains("pay 1000 zats more")),
            "{e}"
        );
        // Paying the 1,000 zats as well: no change, and the fee is still ZIP-317.
        let plan = w
            .select_shielded_payments(&[], one, &[], pay(first + 1_000))
            .unwrap();
        assert_eq!((plan.change, plan.fee), (0, zip317(&plan)));
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    #[test]
    fn immature_coinbase_says_when_it_can_be_shielded() {
        let dir = tempfile::tempdir().unwrap();
        let net = Network::Regtest;
        let (mut w, _) =
            Wallet::create_with_birthday(&dir.path().join("c.wallet"), "pw", net, offline(net), 1)
                .unwrap();
        assert_eq!(w.immature_coinbase(), None);
        let address = w.addresses()[0].address.clone();
        let utxo = |height: u32, satoshis: u64, coinbase: bool| StoredUtxo {
            node: NodeUtxo {
                address: address.clone(),
                txid: format!("{height:064x}"),
                output_index: 0,
                script: String::new(),
                satoshis,
                height,
            },
            coinbase,
        };
        // Tip 200: coinbase from 101 on is immature (the next block is 201); 150 matures at 250.
        w.data.transparent.height = 200;
        w.data.transparent.utxos = vec![
            utxo(100, 1, true),
            utxo(150, 20, true),
            utxo(180, 300, true),
            utxo(190, 4000, false),
        ];
        assert_eq!(w.immature_coinbase(), Some((320, 250)));
        w.data.transparent.height = 280;
        assert_eq!(w.immature_coinbase(), None);
    }

    #[test]
    fn shielded_refused() {
        use zcash_protocol::consensus::NetworkType;
        use zcash_address::ToAddress;
        let z = zcash_address::ZcashAddress::from_sapling(NetworkType::Test, [7u8; 43]).encode();
        assert!(z.starts_with("ntestsapling1"), "{z}");
        assert!(matches!(keys::parse_destination(Network::Testnet, &z), Err(WalletError::ShieldedNotSupported(_))));
    }

    /// A send that is signed and never broadcast never leaves the wallet (API v2.4): a sync
    /// broadcasts a pending send again only once the caller has broadcast it. A pool that
    /// abandons a payout it signed, and pays the same balances again, relies on this. Fails if
    /// the sync gets the signed transaction from `sign_send`.
    #[test]
    fn zecmail_prepare_broadcast_persists_authorized_transaction() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());

        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("zecmail-test.wallet");
        let net = Network::Regtest;

        let (mut w, _) =
            Wallet::create_with_birthday(&path, "pw", net, offline(net), 1).unwrap();

        with_coins(&mut w, 200, &[100_000_000]);

        let to = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";

        let preview = w.preview_send(to, 50_000_000).unwrap();
        let signed = w.sign_send(&preview).unwrap();

        // Signing alone does not authorize broadcasting.
        assert_eq!(
            w.begin_sync().unwrap().pending,
            [(signed.txid.clone(), String::new(), signed.expiry_height)]
        );

        // Explicit authorization persists the original signed bytes.
        w.prepare_broadcast(&signed).unwrap();

        let expected = [(
            signed.txid.clone(),
            signed.raw_hex.clone(),
            signed.expiry_height,
        )];

        assert_eq!(
            w.begin_sync().unwrap().pending,
            expected
        );

        // Repeated authorization must not create another transaction.
        w.prepare_broadcast(&signed).unwrap();

        assert_eq!(
            w.begin_sync().unwrap().pending,
            expected
        );

        assert_eq!(w.data.pending.len(), 1);
        assert_eq!(
            w.data.pending[0].raw_hex,
            signed.raw_hex
        );

        let expected_disk =
            serde_json::to_value(&w.data).unwrap();

        // Close the wallet, then verify its encrypted persisted state.
        drop(w);

        let (saved_network, plaintext) =
            storage::read_encrypted(&path, "pw").unwrap();

        assert_eq!(saved_network, net);

        let actual_disk: serde_json::Value =
            serde_json::from_slice(&plaintext).unwrap();

        assert_eq!(actual_disk, expected_disk);
    }

    #[test]
    fn a_sync_broadcasts_again_only_what_the_caller_broadcast() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
        let dir = tempfile::tempdir().unwrap();
        let net = Network::Regtest;
        let (mut w, _) =
            Wallet::create_with_birthday(&dir.path().join("b.wallet"), "pw", net, offline(net), 1)
                .unwrap();
        w.set_auto_sync(false);
        scanned_with(&mut w, 200, vec![]);
        w.node = Some(NodeView {
            tip: 200,
            best_block_hash: None,
            verification_progress: None,
            peers: None,
            health: None,
            at: now(),
        });
        let own = w.addresses()[0].address.clone();
        let script = hex::encode(tx::p2pkh_script(&keys::hash160(&keys::pubkey_of(
            &w.keys[&own].sk,
        ))));
        let coin = |i: u8| StoredUtxo {
            node: NodeUtxo {
                address: own.clone(),
                txid: format!("{i:02x}").repeat(32),
                output_index: 0,
                script: script.clone(),
                satoshis: 100_000_000,
                height: 100,
            },
            coinbase: false,
        };
        w.data.transparent.utxos = vec![coin(1), coin(2), coin(3)];
        let to = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";
        let for_sync = |w: &mut Wallet| w.begin_sync().unwrap().pending;
        let sign = |w: &mut Wallet| {
            let preview = w.preview_send(to, 50_000_000).unwrap();
            w.sign_send(&preview).unwrap()
        };

        // Signed, not broadcast: a sync has nothing to send.
        let a = sign(&mut w);
        assert_eq!(
            for_sync(&mut w),
            [(a.txid.clone(), String::new(), a.expiry_height)]
        );

        // Broadcast through the wallet, outcome unknown (no node at 127.0.0.1:1): kept, and a
        // sync may send it again.
        let r = w.broadcast(&a);
        assert!(
            r.is_err() && !matches!(r, Err(WalletError::Rpc { .. })),
            "{r:?}"
        );
        assert_eq!(
            for_sync(&mut w),
            [(a.txid.clone(), a.raw_hex.clone(), a.expiry_height)]
        );

        // Broadcast without the wallet (`SignedTransaction::send`), then `record_broadcast`.
        let b = sign(&mut w);
        w.record_broadcast(&b, &Ok(b.txid.clone())).unwrap();
        let c = sign(&mut w);
        let refused = WalletError::Rpc {
            code: -26,
            message: "refused".into(),
        };
        w.record_broadcast(&c, &Err(refused)).unwrap();
        // Refused as too large (HTTP 413) before it reached the node: dropped, inputs free.
        let d = sign(&mut w);
        w.record_broadcast(&d, &Err(WalletError::TooLarge("HTTP 413".into())))
            .unwrap();
        assert_eq!(
            for_sync(&mut w),
            [
                (a.txid.clone(), a.raw_hex.clone(), a.expiry_height),
                (b.txid.clone(), b.raw_hex.clone(), b.expiry_height),
            ]
        );
    }

    /// Points `w` at a node at block `tip`, scanned and refreshed to it, with auto-sync off,
    /// and gives its first address a coin of each of `values`, mined at block 100 (not
    /// coinbase). Returns that address.
    pub(crate) fn with_coins(w: &mut Wallet, tip: u32, values: &[u64]) -> String {
        w.set_auto_sync(false);
        scanned_with(w, tip, vec![]);
        w.node = Some(NodeView {
            tip,
            best_block_hash: None,
            verification_progress: None,
            peers: None,
            health: None,
            at: now(),
        });
        let own = w.addresses()[0].address.clone();
        let utxos = values
            .iter()
            .enumerate()
            .map(|(i, v)| StoredUtxo {
                node: node_utxo(w, &own, &format!("{:064x}", i + 1), *v, 100),
                coinbase: false,
            })
            .collect();
        w.data.transparent.utxos = utxos;
        own
    }

    /// As [`with_coins`] with no coins, holding only `values` as Orchard notes to the wallet's
    /// first Orchard address, each with its witness (`orchard_pool::tests::notes_in_tree`), so
    /// a shielded send builds and proves for real. Pending sends are dropped.
    pub(crate) fn with_orchard_notes(w: &mut Wallet, tip: u32, values: &[u64]) {
        let okeys = w.orchard_keys.as_ref().unwrap();
        let (notes, tree) =
            crate::orchard_pool::tests::notes_in_tree(&okeys.fvk, okeys.address(0).unwrap(), values, tip);
        with_coins(w, tip, &[]);
        let st = w.data.sapling.as_mut().unwrap().tip.as_mut().unwrap();
        // An empty Sapling tree has the same encoding as an empty Orchard one.
        st.tree = crate::orchard_pool::tree_hex(&crate::orchard_pool::OrchardTree::empty());
        st.orchard_tree = crate::orchard_pool::tree_hex(&tree);
        st.orchard_notes = notes;
        w.data.pending.clear();
    }

    /// A preview counts the Orchard actions its proof covers: its spends or its outputs,
    /// whichever are more, and at least 2.
    #[test]
    fn previews_count_orchard_actions() {
        let dir = tempfile::tempdir().unwrap();
        let net = Network::Mainnet;
        let (mut w, _) = Wallet::create_with_birthday(&dir.path().join("a.wallet"), "pw", net, offline(net), 1).unwrap();
        with_orchard_notes(&mut w, 100_000, &[10_000_000; 5]);
        let to_addr = crate::orchard_pool::OrchardKeys::from_seed(net, &[5; 64]).unwrap().address(0).unwrap();
        let to = crate::orchard_pool::encode_orchard_only(net, &to_addr);
        let one = w.preview_send_shielded(&to, 5_000_000, None).unwrap();
        let all = w.preview_send_shielded(&to, 50_000_000 - 5 * tx::MARGINAL_FEE, None).unwrap();
        assert_eq!((one.orchard_notes, one.orchard_actions), (1, 2));
        assert_eq!((all.orchard_notes, all.change, all.orchard_actions), (5, 0, 5));
    }

    #[test]
    fn part_sizes_are_balanced() {
        assert_eq!(part_sizes(76, 25), vec![19; 4]);
        assert_eq!(part_sizes(100, 25), vec![25; 4]);
        assert_eq!(part_sizes(26, 25), vec![13, 13]);
        assert_eq!(part_sizes(7, 3), vec![3, 2, 2]);
        assert_eq!(part_sizes(5, 25), vec![5]);
        assert!(part_sizes(0, 25).is_empty());
    }

    // v0.4.2 wrote the same authenticated v2 container without a wallet
    // creation time or outgoing memo fields. Build that schema using fresh
    // fixture data, then check both native open and ZecMail backup import.
    #[test]
    fn zecmail_042_open_and_restore_preserve_history_and_orchard_hold() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("previous.wallet");
        let net = Network::Mainnet;
        let (mut source, seed) = Wallet::create_with_birthday(&path, "pw", net, offline(net), 1).unwrap();
        with_orchard_notes(&mut source, 100_000, &[50_000_000, 10_000_000]);
        let (order, listing, txid) = ("1".repeat(64), "2".repeat(64), "3".repeat(64));
        let marker = source.atomic_marker(&listing).unwrap();
        source.protect_atomic_order(&order, &listing, &marker, 100_200).unwrap();
        let address = source.addresses()[0].address.clone();
        let mut tx = tx_info(&txid, Some(99_999), false);
        tx.outputs.push((123_000, Some(address.clone())));
        source.data.transparent.txs.insert(txid.clone(), tx);
        let mut legacy = serde_json::to_value(&source.data).unwrap();
        legacy.as_object_mut().unwrap().remove("created").unwrap();
        legacy["transparent"]["txs"][&txid].as_object_mut().unwrap().remove("sent_memos").unwrap();
        drop(source);
        let plaintext = Zeroizing::new(serde_json::to_vec(&legacy).unwrap());
        storage::write_encrypted(&path, net, "pw", &plaintext).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let copy = dir.path().join("imported.wallet");
        for mut wallet in [
            Wallet::open(&path, "pw").unwrap(),
            Wallet::restore_backup(&copy, "pw", net, offline(net), &bytes).unwrap(),
        ] {
            assert!(wallet.created().is_none());
            assert!(wallet.verify_seed(seed.phrase()));
            assert_eq!(wallet.addresses()[0].address, address);
            assert!(wallet.data.transparent.txs[&txid].sent_memos.is_empty());
            assert!(wallet.has_atomic_order(&order));
            assert_eq!(wallet.atomic_protected_value(), 50_000_000);
            assert_eq!(wallet.local_balance().orchard_spendable, 10_000_000);
            wallet.save().unwrap();
            let reopened_path = wallet.path().to_owned();
            drop(wallet);
            let reopened = Wallet::open(&reopened_path, "pw").unwrap();
            assert_eq!(reopened.atomic_protected_value(), 50_000_000);
            assert!(reopened.data.transparent.txs.contains_key(&txid));
        }
    }

    #[test]
    fn zecmail_044_split_sends_and_sweeps_exclude_held_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let (mut w, to) = payouts_wallet(dir.path());
        let (order, listing) = ("1".repeat(64), "2".repeat(64));
        let marker = w.atomic_marker(&listing).unwrap();
        w.protect_atomic_order(&order, &listing, &marker, 100_200).unwrap();
        assert_eq!(w.atomic_protected_value(), 10_000_000);
        let sweep = w.preview_sweep_notes(&to, None).unwrap();
        assert_eq!(sweep.parts.iter().map(|p| p.total_in).sum::<u64>(), 750_000_000);
        let split = w.preview_send_split(&to, 700_000_000, None).unwrap();
        assert!(split.parts.len() > 1 && sweep.parts.len() > 1);
        for part in sweep.parts.iter().chain(&split.parts) {
            let PlanKind::Shielded(plan) = &w.previews[&part.id].kind else { panic!("unexpected plan") };
            assert!(plan.orchard_notes.iter().all(|n| atomic_marker_hash(&listing, &n.nullifier) != marker));
        }
        assert!(w.preview_send_split(&to, 751_000_000, None).is_err());
    }

    /// A Mainnet wallet holding 76 pool payouts of 0.1 ZMR and two notes too small to pay their
    /// fee, set to split at 25 notes, and an Orchard address of another wallet.
    fn payouts_wallet(dir: &std::path::Path) -> (Wallet, String) {
        let net = Network::Mainnet;
        let (mut w, _) = Wallet::create_with_birthday(&dir.join("a.wallet"), "pw", net, offline(net), 1).unwrap();
        let mut values = vec![10_000_000; 76];
        values.extend([3_000, 5_000]);
        with_orchard_notes(&mut w, 100_000, &values);
        w.set_split_spends(25);
        let to_addr = crate::orchard_pool::OrchardKeys::from_seed(net, &[5; 64]).unwrap().address(0).unwrap();
        (w, crate::orchard_pool::encode_orchard_only(net, &to_addr))
    }

    /// A sweep of many notes is several transactions of at most `split_spends` notes, each paying
    /// the recipient with no change at its own ZIP-317 fee; notes that do not pay their fee stay.
    #[test]
    fn a_sweep_of_many_notes_is_split() {
        let dir = tempfile::tempdir().unwrap();
        let (mut w, to) = payouts_wallet(dir.path());
        let split = w.preview_sweep_notes(&to, None).unwrap();
        let fee = 19 * tx::MARGINAL_FEE;
        assert_eq!(split.parts.len(), 4);
        for p in &split.parts {
            assert_eq!((p.notes, p.orchard_actions, p.fee, p.change), (19, 19, fee, 0));
            assert_eq!(p.amount, 19 * 10_000_000 - fee);
            assert_eq!((p.to.as_str(), p.kind.as_str(), p.is_sweep), (to.as_str(), "shielded", true));
            assert_eq!(w.previews[&p.id].group.as_deref(), Some(split.parts[0].id.as_str()));
        }
        assert_eq!((split.notes_left, split.left_value, split.then.clone(), split.fee()), (2, 8_000, None, 4 * fee));
        w.set_split_spends(150);
        let one = w.preview_sweep_notes(&to, None).unwrap();
        assert_eq!((one.parts.len(), one.parts[0].notes, one.parts[0].fee), (1, 76, 76 * tx::MARGINAL_FEE));
        assert_eq!(w.previews[&one.parts[0].id].group.as_deref(), Some(one.parts[0].id.as_str()));
    }

    /// A payment that needs more notes than `split_spends` first consolidates them at the wallet's
    /// own Orchard address, each part at its ZIP-317 fee, and leaves the payment for after; one
    /// that needs fewer is one transaction.
    #[test]
    fn a_send_of_many_notes_consolidates_first() {
        let dir = tempfile::tempdir().unwrap();
        let (mut w, to) = payouts_wallet(dir.path());
        let split = w.preview_send_split(&to, 750_000_000, None).unwrap();
        let fee = 19 * tx::MARGINAL_FEE;
        let own = w.own_address(crate::shield::Pool::Orchard);
        assert_eq!(split.parts.len(), 4);
        for p in &split.parts {
            assert_eq!((p.notes, p.fee, p.change, p.amount), (19, fee, 0, 19 * 10_000_000 - fee));
            assert_eq!((p.to.as_str(), p.kind.as_str()), (own.as_str(), "consolidate"));
        }
        let then = Payment { to: to.clone(), amount: 750_000_000, memo: None };
        assert_eq!((split.then, split.then_fee), (Some(then), 4 * tx::MARGINAL_FEE));
        assert_eq!(w.previews.len(), 4, "the one-transaction preview is dropped");
        let one = w.preview_send_split(&to, 100_000_000, None).unwrap();
        assert_eq!((one.parts.len(), one.parts[0].notes, one.parts[0].kind.as_str()), (1, 11, "shielded"));
        assert_eq!(one.then, None);
    }

    /// CPU time (user and system) this process has used, in seconds, from /proc/self/stat in
    /// clock ticks of 1/100 s; 0 where there is no /proc.
    fn cpu_seconds() -> f64 {
        let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else { return 0.0 };
        // Fields 14 and 15 (utime, stime), counted after the command name in parentheses.
        let rest = stat.rsplit_once(") ").map(|(_, r)| r).unwrap_or("");
        let f: Vec<f64> = rest.split(' ').skip(11).take(2).filter_map(|x| x.parse().ok()).collect();
        f.iter().sum::<f64>() / 100.0
    }

    /// A figure of /proc/self/status in MB ("VmRSS:" in use, "VmHWM:" the peak); 0 where there
    /// is no /proc.
    fn memory_mb(field: &str) -> i64 {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let kb = status.lines().find_map(|l| l.strip_prefix(field)).map(|v| v.trim().trim_end_matches(" kB"));
        kb.and_then(|v| v.parse().ok()).unwrap_or(0i64) / 1024
    }

    /// Orchard send times on this computer by the number of notes spent (a benchmark, ignored:
    /// run it in release and alone). A Mainnet send to another wallet that spends exactly `n`
    /// notes of 0.1 ZMR with no change: the preview (note selection), then `sign_send`; then
    /// the same notes again through the orchard crate's builder, as zcash_primitives' builder
    /// drives it: each note's record, nullifier and witness path, the unproven bundle, the Halo 2
    /// proof (with the CPU time it used over its wall time, and the memory it took at its peak)
    /// and the spend signatures. The rest of `sign_send` is the transaction around the bundle,
    /// its check against the plan and the wallet save, timed alone. The proving key is built once
    /// per process, before the first send. Last, the largest count again as bundles of at most
    /// `ZECNERO_BENCH_SPLIT` (25) notes, proven one after another and then at the same time.
    /// `ZECNERO_BENCH_NOTES=1,2,5` picks the counts; `RAYON_NUM_THREADS` caps the prover's
    /// threads.
    #[test]
    #[ignore = "benchmark: cargo test --release --lib orchard_send_times -- --ignored --nocapture"]
    fn orchard_send_times() {
        use zcash_primitives::transaction::builder::cached_orchard_proving_key;
        let (net, tip) = (Network::Mainnet, 100_000);
        let counts: Vec<usize> = std::env::var("ZECNERO_BENCH_NOTES")
            .unwrap_or_else(|_| "1,2,5,10,20,50,100".into())
            .split(',')
            .map(|s| s.trim().parse().unwrap())
            .collect();
        let dir = tempfile::tempdir().unwrap();
        let (mut w, _) = Wallet::create_with_birthday(&dir.path().join("b.wallet"), "pw", net, offline(net), 1).unwrap();
        let to_addr = crate::orchard_pool::OrchardKeys::from_seed(net, &[5; 64]).unwrap().address(0).unwrap();
        let to = crate::orchard_pool::encode_orchard_only(net, &to_addr);
        let version = zcash_primitives::transaction::components::orchard::bundle_version_for_branch(
            crate::params::branch_id_for(net, tip + 1),
            orchard::ValuePool::Orchard,
        )
        .unwrap();
        let (t, rss) = (Instant::now(), memory_mb("VmRSS:"));
        let pk = cached_orchard_proving_key(version.circuit_version());
        let more = memory_mb("VmRSS:") - rss;
        println!("proving key: {:.2} s, resident memory {more} MB more", t.elapsed().as_secs_f64());
        let threads = || std::fs::read_dir("/proc/self/task").map(|d| d.count()).unwrap_or(0);
        println!(
            "available parallelism {}, RAYON_NUM_THREADS {}, threads in the process before the first proof {}",
            std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
            std::env::var("RAYON_NUM_THREADS").unwrap_or_else(|_| "unset".into()),
            threads()
        );
        println!(
            "notes actions preview_ms paths_ms bundle_ms proof_s cpu/wall peak_mb sigs_ms sign_send_s save_ms bytes"
        );
        for &n in &counts {
            with_orchard_notes(&mut w, tip, &vec![10_000_000; n]);
            let shape = crate::shield::Shape { orchard_spends: n, orchard_outputs: 1, ..Default::default() };
            let fee = crate::shield::zip317_fee(net, tip + 1, &shape).unwrap();
            let t = Instant::now();
            let pv = w.preview_send_shielded(&to, 10_000_000 * n as u64 - fee, None).unwrap();
            let preview = t.elapsed();
            assert_eq!((pv.orchard_notes as usize, pv.change), (n, 0));
            let t = Instant::now();
            let signed = w.sign_send(&pv).unwrap();
            let sign_send = t.elapsed();

            let okeys = w.orchard_keys.as_ref().unwrap();
            let st = w.data.sapling.as_ref().unwrap();
            let anchor = st.orchard_anchor().unwrap();
            let t = Instant::now();
            let spends: Vec<_> = st
                .orchard_notes()
                .iter()
                .map(|rec| {
                    let note = rec.note().unwrap();
                    assert_eq!(hex::encode(note.nullifier(&okeys.fvk).to_bytes()), rec.nullifier);
                    let path: orchard::tree::MerklePath = rec.witness().unwrap().path().unwrap().into();
                    assert_eq!(path.root(note.commitment().into()), anchor);
                    (note, path)
                })
                .collect();
            let paths = t.elapsed();
            let t = Instant::now();
            let mut b = orchard::builder::Builder::new(
                orchard::builder::BundleType::DEFAULT,
                version,
                version.default_flags(),
                anchor,
            )
            .unwrap();
            for (note, path) in spends {
                b.add_spend(okeys.fvk.clone(), note, path).unwrap();
            }
            let value = orchard::value::NoteValue::from_raw(pv.amount);
            b.add_output(Some(okeys.ovk(orchard::keys::Scope::External)), to_addr, value, [0; 512]).unwrap();
            let (bundle, _) = b.build::<i64>(rand::rngs::OsRng).unwrap().unwrap();
            let actions = bundle.actions().len();
            let bundle_time = t.elapsed();
            // Writing 5 to clear_refs resets the peak (VmHWM) to the memory in use now.
            let _ = std::fs::write("/proc/self/clear_refs", "5");
            let (cpu, rss) = (cpu_seconds(), memory_mb("VmRSS:"));
            let t = Instant::now();
            let proven = bundle.create_proof(pk, rand::rngs::OsRng).unwrap();
            let proof = t.elapsed();
            let (cpu, peak) = (cpu_seconds() - cpu, memory_mb("VmHWM:") - rss);
            let t = Instant::now();
            proven.apply_signatures(rand::rngs::OsRng, [7; 32], &[okeys.ask()]).unwrap();
            let sigs = t.elapsed();
            let t = Instant::now();
            w.save().unwrap();
            let save = t.elapsed();
            let ms = |d: Duration| d.as_secs_f64() * 1000.0;
            println!(
                "{n:5} {actions:7} {:10.1} {:8.1} {:9.1} {:7.2} {:8.1} {peak:7} {:7.1} {:11.2} {:7.1} {:5}",
                ms(preview),
                ms(paths),
                ms(bundle_time),
                proof.as_secs_f64(),
                cpu / proof.as_secs_f64(),
                ms(sigs),
                sign_send.as_secs_f64(),
                ms(save),
                signed.raw_hex.len() / 2
            );
        }
        println!("threads in the process after the proofs {}", threads());

        // The largest count again as bundles of at most `per` notes each: proven one after
        // another, then all at once, each on a thread of its own.
        let total = *counts.iter().max().unwrap();
        let per: usize = std::env::var("ZECNERO_BENCH_SPLIT").map(|v| v.parse().unwrap()).unwrap_or(25);
        let okeys = w.orchard_keys.as_ref().unwrap();
        let values = vec![10_000_000; total];
        let own = okeys.address(0).unwrap();
        let (notes, tree) = crate::orchard_pool::tests::notes_in_tree(&okeys.fvk, own, &values, tip);
        let anchor = orchard::Anchor::from(tree.root());
        let bundles = || {
            notes
                .chunks(per)
                .map(|chunk| {
                    let mut b = orchard::builder::Builder::new(
                        orchard::builder::BundleType::DEFAULT,
                        version,
                        version.default_flags(),
                        anchor,
                    )
                    .unwrap();
                    for rec in chunk {
                        let path: orchard::tree::MerklePath = rec.witness().unwrap().path().unwrap().into();
                        b.add_spend(okeys.fvk.clone(), rec.note().unwrap(), path).unwrap();
                    }
                    let value = orchard::value::NoteValue::from_raw(10_000_000 * chunk.len() as u64 - 10_000);
                    b.add_output(None, to_addr, value, [0; 512]).unwrap();
                    b.build::<i64>(rand::rngs::OsRng).unwrap().unwrap().0
                })
                .collect::<Vec<_>>()
        };
        let parts = bundles();
        let _ = std::fs::write("/proc/self/clear_refs", "5");
        let (t, rss) = (Instant::now(), memory_mb("VmRSS:"));
        for b in parts {
            b.create_proof(pk, rand::rngs::OsRng).unwrap();
        }
        let (one_by_one, peak) = (t.elapsed(), memory_mb("VmHWM:") - rss);
        println!(
            "{total} notes in {} bundles of at most {per}: one after another {:.2} s, peak {peak} MB",
            notes.len().div_ceil(per),
            one_by_one.as_secs_f64()
        );
        let parts = bundles();
        let _ = std::fs::write("/proc/self/clear_refs", "5");
        let (t, rss, cpu) = (Instant::now(), memory_mb("VmRSS:"), cpu_seconds());
        std::thread::scope(|s| {
            for b in parts {
                s.spawn(move || b.create_proof(pk, rand::rngs::OsRng).unwrap());
            }
        });
        let (at_once, peak) = (t.elapsed(), memory_mb("VmHWM:") - rss);
        println!(
            "  all at once {:.2} s, cpu/wall {:.1}, peak {peak} MB",
            at_once.as_secs_f64(),
            (cpu_seconds() - cpu) / at_once.as_secs_f64()
        );
    }

    /// The node's record of output 0 of `txid`, paying `value` to `address` of `w` (P2PKH).
    fn node_utxo(w: &Wallet, address: &str, txid: &str, value: u64, height: u32) -> NodeUtxo {
        NodeUtxo {
            address: address.to_string(),
            txid: txid.to_string(),
            output_index: 0,
            script: hex::encode(tx::p2pkh_script(&keys::hash160(&keys::pubkey_of(
                &w.keys[address].sk,
            )))),
            satoshis: value,
            height,
        }
    }

    fn tx_info(txid: &str, height: Option<u32>, coinbase: bool) -> TxInfo {
        TxInfo {
            txid: txid.to_string(),
            height,
            time: None,
            coinbase,
            inputs: vec![],
            outputs: vec![],
            sapling_spends: 0,
            sapling_value_balance: 0,
            sent_to: vec![],
            sent_memos: vec![],
            orchard_actions: 0,
            orchard_value_balance: 0,
        }
    }

    /// An Orchard note record for unit tests that never build a transaction.
    pub(super) fn orchard_note(i: u8, value: u64, height: u32) -> crate::orchard_pool::OrchardNoteRec {
        crate::orchard_pool::OrchardNoteRec {
            txid: format!("{i:02x}").repeat(32),
            action_index: 0,
            height,
            value,
            internal: false,
            recipient: String::new(),
            rho: String::new(),
            rseed: String::new(),
            nullifier: hex::encode([i; 32]),
            memo: String::new(),
            witness: String::new(),
            spent_in: None,
            spent_height: None,
        }
    }

    /// A pending send of `txid` that spends the coins `inputs` and the notes `nullifiers`.
    fn pending(
        txid: &str,
        inputs: &[String],
        nullifiers: &[String],
        expiry_height: u32,
    ) -> PendingTx {
        PendingTx {
            txid: txid.to_string(),
            inputs: inputs.to_vec(),
            to: String::new(),
            amount: 0,
            fee: 0,
            change: 0,
            change_address: None,
            expiry_height,
            created: now(),
            nullifiers: nullifiers.to_vec(),
            shielded_change: 0,
            orchard_change: 0,
            atomic_sale: false,
            pin: None,
            raw_hex: String::new(),
        }
    }

    /// The scan state of `w`, moved to block `height` with these Orchard notes and these
    /// transactions added.
    fn scan_at(
        w: &Wallet,
        height: u32,
        orchard_notes: Vec<crate::orchard_pool::OrchardNoteRec>,
        txs: Vec<TxInfo>,
    ) -> crate::sapling::SaplingState {
        let mut st = w.data.sapling.clone().unwrap();
        st.tip = Some(crate::sapling::ScanPoint {
            height,
            block_hash: String::new(),
            tree: String::new(),
            notes: st.notes().to_vec(),
            orchard_tree: String::new(),
            orchard_notes,
        });
        for t in txs {
            st.txs.insert(t.txid.clone(), t);
        }
        st
    }

    /// The transparent answer of a round: the node at `tip` lists `utxos`, and `txs` with their
    /// details.
    fn fetch(tip: u32, utxos: Vec<NodeUtxo>, txs: Vec<TxInfo>) -> sync::TransparentFetch {
        let mut txids: Vec<String> = txs.iter().map(|t| t.txid.clone()).collect();
        for u in &utxos {
            if !txids.contains(&u.txid) {
                txids.push(u.txid.clone());
            }
        }
        sync::TransparentFetch {
            tip,
            used: vec![],
            txids,
            utxos,
            fetched: txs,
        }
    }

    /// What `SyncJob::run` hands `finish_sync` for a round with the node at `tip`: the
    /// transparent answer, the scan state (None: the wallet's own, unchanged) and the mempool.
    fn round(
        w: &Wallet,
        tip: u32,
        transparent: Option<Result<sync::TransparentFetch>>,
        sapling: Option<crate::sapling::SaplingState>,
        mempool: Option<HashSet<String>>,
    ) -> SyncOutcome {
        let sapling = sapling.unwrap_or_else(|| w.data.sapling.clone().unwrap());
        let scanned_to = sapling.scanned_height().unwrap_or(0);
        SyncOutcome {
            probe: Ok(sync::Probe {
                view: NodeView {
                    tip,
                    best_block_hash: None,
                    verification_progress: None,
                    peers: None,
                    health: None,
                    at: now(),
                },
                chain: "test".into(),
            }),
            transparent,
            mempool,
            sapling,
            sapling_gen: w.sapling_gen,
            scan: Some(Ok(crate::sapling::ScanReport {
                scanned_to,
                rewound_from: None,
                new_notes: 0,
                done: scanned_to == tip,
            })),
            rpc: w.data.rpc.clone(),
        }
    }

    /// A Regtest wallet with no NU1 or NU2 scheduled.
    pub(crate) fn regtest_wallet(dir: &std::path::Path) -> Wallet {
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
        let net = Network::Regtest;
        Wallet::create_with_birthday(&dir.join("w.wallet"), "pw", net, offline(net), 1)
            .unwrap()
            .0
    }

    #[test]
    fn pin_history_recovers_service_and_compensation_only_when_mined() {
        let _g = crate::params::REGTEST_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 200, &[]);
        let mut txs = vec![];
        for (key, height) in [("11", Some(201)), ("12", None)] {
            let id = key.repeat(32);
            let mut p = pending(&id, &[], &[], 220);
            assert!(!serde_json::to_string(&p).unwrap().contains("\"pin\""));
            p.to = "treasury".into();
            p.amount = 123_456;
            p.atomic_sale = true;
            p.pin = Some(serde_json::from_value(serde_json::json!({
                "binding": vec![0u8; 32], "compensation": ["previous", 200000]
            })).unwrap());
            w.data.pending.push(serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap());
            txs.push(tx_info(&id, height, false));
        }
        let out = round(&w, 225, Some(Ok(fetch(225, vec![], vec![]))),
            Some(scan_at(&w, 225, vec![], txs)), Some(HashSet::new()));
        w.finish_sync(out).unwrap();
        let txs = &w.data.sapling.as_ref().unwrap().txs;
        assert_eq!(txs[&"11".repeat(32)].sent_to,
            [("treasury".to_string(), 123_456), ("previous".to_string(), 200_000)]);
        assert!(txs[&"12".repeat(32)].sent_to.is_empty());
    }

    #[test]
    fn atomic_only_preserves_local_seller_after_pending_cleanup() {
        let _g = crate::params::REGTEST_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 200, &[]);
        let mut txs = vec![];
        for (key, sale, height) in [("01", true, Some(201)), ("02", false, Some(201)), ("03", true, None)] {
            let id = key.repeat(32);
            let mut p = pending(&id, &[], &[], 220);
            p.to = "seller".into();
            p.amount = 123_456;
            p.atomic_sale = sale;
            let saved = serde_json::to_string(&p).unwrap();
            assert_eq!(saved.contains("atomic_sale"), sale);
            w.data.pending.push(serde_json::from_str(&saved).unwrap());
            txs.push(tx_info(&id, height, false));
        }
        let out = round(&w, 225, Some(Ok(fetch(225, vec![], vec![]))),
            Some(scan_at(&w, 225, vec![], txs)), Some(HashSet::new()));
        w.finish_sync(out).unwrap();
        assert!(w.data.pending.is_empty());
        let txs = &w.data.sapling.as_ref().unwrap().txs;
        assert_eq!(txs[&"01".repeat(32)].sent_to, [("seller".to_string(), 123_456)]);
        assert!(txs[&"02".repeat(32)].sent_to.is_empty());
        assert!(txs[&"03".repeat(32)].sent_to.is_empty());
    }

    /// A round drops a pending send once it has expired: the tip, the scan and the transparent
    /// state at its expiry height or past it, and the node's mempool known not to hold it. A
    /// mined send stays while the scan or the transparent state lacks its block, and is gone
    /// once its block is final in both. Until then the send stays and its inputs stay locked,
    /// so a send whose fate is unknown is never spent twice.
    #[test]
    fn a_sync_settles_a_pending_send_only_when_it_is_sure() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        let own = with_coins(&mut w, 200, &[100_000_000]);
        let coin = node_utxo(&w, &own, &format!("{:064x}", 1), 100_000_000, 100);
        let coin_tx = || tx_info(&coin.txid, Some(100), false);
        let has = |w: &Wallet, txid: &str| w.data.pending.iter().any(|p| p.txid == txid);

        // Expired: only with everything at the expiry height and the mempool known.
        let sent = "ab".repeat(32);
        w.data
            .pending
            .push(pending(&sent, &[coin_key(&coin)], &[], 240));
        assert!(w.spendable_coins().is_empty());
        let none = HashSet::new();
        let holds = HashSet::from([sent.clone()]);
        for (tip, scanned, t_tip, mempool, why) in [
            (239, 239, 239, Some(none.clone()), "below the expiry height"),
            (240, 240, 240, None, "no mempool answer"),
            (240, 240, 240, Some(holds), "still in the mempool"),
            (240, 239, 240, Some(none.clone()), "the scan is behind"),
            (
                240,
                240,
                239,
                Some(none.clone()),
                "the transparent state is behind",
            ),
        ] {
            let out = round(
                &w,
                tip,
                Some(Ok(fetch(t_tip, vec![coin.clone()], vec![coin_tx()]))),
                Some(scan_at(&w, scanned, vec![], vec![])),
                mempool,
            );
            let _ = w.finish_sync(out);
            assert!(has(&w, &sent), "{why}");
            assert!(
                w.spendable_coins().is_empty(),
                "{why}: the input stays locked"
            );
        }
        let out = round(
            &w,
            240,
            Some(Ok(fetch(240, vec![coin.clone()], vec![coin_tx()]))),
            Some(scan_at(&w, 240, vec![], vec![])),
            Some(none),
        );
        w.finish_sync(out).unwrap();
        assert!(!has(&w, &sent));
        assert_eq!(w.spendable_coins().len(), 1, "the input is free again");

        // Mined in block 241: kept while the scan is a block behind, mempool or not.
        let mined = "cd".repeat(32);
        w.data.pending.push(pending(
            &mined,
            &[format!("{}:0", "ef".repeat(32))],
            &[],
            300,
        ));
        let t = |tip| {
            fetch(
                tip,
                vec![coin.clone()],
                vec![coin_tx(), tx_info(&mined, Some(241), false)],
            )
        };
        let out = round(
            &w,
            241,
            Some(Ok(t(241))),
            Some(scan_at(&w, 240, vec![], vec![])),
            None,
        );
        let _ = w.finish_sync(out);
        assert!(has(&w, &mined), "the scan is a block behind");
        let fin = 241 + crate::sapling::REORG_DEPTH;
        let out = round(
            &w,
            fin,
            Some(Ok(t(fin))),
            Some(scan_at(&w, fin, vec![], vec![])),
            None,
        );
        w.finish_sync(out).unwrap();
        assert!(!has(&w, &mined), "its block is final");
        // Saved: a reopened wallet has no pending send either.
        drop(w);
        let w = Wallet::open(&dir.path().join("w.wallet"), "pw").unwrap();
        assert!(w.data.pending.is_empty());
    }

    fn coin_key(u: &NodeUtxo) -> String {
        format!("{}:{}", u.txid, u.output_index)
    }

    /// A node more than `REORG_DEPTH` blocks below the wallet's transparent state is lagging:
    /// the round says so (`NotSynced`) and keeps the wallet's coins instead of taking the
    /// lagging node's view of them. Within reorg reach the node's view is taken.
    #[test]
    fn a_lagging_node_does_not_replace_the_transparent_state() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 200, &[100_000_000, 5_000]);
        let behind = 200 - crate::sapling::REORG_DEPTH - 1;
        let out = round(
            &w,
            behind,
            Some(Ok(fetch(behind, vec![], vec![]))),
            None,
            None,
        );
        assert!(matches!(w.finish_sync(out), Err(WalletError::NotSynced(_))));
        assert_eq!(
            (w.data.transparent.height, w.data.transparent.utxos.len()),
            (200, 2)
        );
        let reach = 200 - crate::sapling::REORG_DEPTH;
        let out = round(
            &w,
            reach,
            Some(Ok(fetch(reach, vec![], vec![]))),
            None,
            None,
        );
        w.finish_sync(out).unwrap();
        assert_eq!(
            (w.data.transparent.height, w.data.transparent.utxos.len()),
            (reach, 0)
        );
    }

    /// What a round takes from the node's list of coins: P2PKH outputs to this wallet's own
    /// keys only, none from a block above the tip the node reported (a caching node may list
    /// them), and a coin whose transaction details are missing counts as coinbase, the
    /// stricter case.
    #[test]
    fn a_sync_keeps_only_coins_this_wallet_can_spend() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        let own = with_coins(&mut w, 200, &[]);
        let good = node_utxo(&w, &own, &"01".repeat(32), 1_000, 150);
        let newer = node_utxo(&w, &own, &"02".repeat(32), 2_000, 201);
        let mut p2sh = node_utxo(&w, &own, &"03".repeat(32), 3_000, 150);
        p2sh.script = hex::encode([&[0xa9u8, 0x14][..], &[7; 20], &[0x87]].concat());
        let mut other_key = node_utxo(&w, &own, &"04".repeat(32), 4_000, 150);
        other_key.script = hex::encode(tx::p2pkh_script(&[7; 20]));
        let mut not_ours = node_utxo(&w, &own, &"05".repeat(32), 5_000, 150);
        not_ours.address = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND".into();
        let no_details = node_utxo(&w, &own, &"06".repeat(32), 6_000, 50);
        let t = fetch(
            200,
            vec![good.clone(), newer, p2sh, other_key, not_ours, no_details],
            vec![tx_info(&good.txid, Some(150), false)],
        );
        w.finish_sync(round(&w, 200, Some(Ok(t)), None, None))
            .unwrap();
        let kept: Vec<(u64, bool)> = w
            .data
            .transparent
            .utxos
            .iter()
            .map(|u| (u.node.satoshis, u.coinbase))
            .collect();
        assert_eq!(kept, [(1_000, false), (6_000, true)]);
        let b = w.local_balance();
        assert_eq!((b.spendable, b.coinbase_shield_only), (1_000, 6_000));
    }

    /// A round that began before a rescan or before a change of node is not applied: its scan
    /// state is dropped and the round is not done; with other node settings it is refused.
    #[test]
    fn a_round_from_before_a_rescan_or_a_node_change_is_not_applied() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 200, &[]);
        let ahead = scan_at(&w, 210, vec![], vec![]);
        let out = round(
            &w,
            210,
            Some(Ok(fetch(210, vec![], vec![]))),
            Some(ahead.clone()),
            None,
        );
        w.reset_scan(None).unwrap();
        let r = w.finish_sync(out).unwrap();
        assert!(!r.done);
        assert_eq!(w.sync_state().scanned_height, None);

        let mut out = round(
            &w,
            210,
            Some(Ok(fetch(210, vec![], vec![]))),
            Some(ahead),
            None,
        );
        out.rpc.url = "http://127.0.0.1:2".into();
        assert!(matches!(
            w.finish_sync(out),
            Err(WalletError::Internal(m)) if m.contains("node settings changed")
        ));
        assert_eq!(w.sync_state().scanned_height, None);
    }

    /// Gap limit: a round that finds a look-ahead address used derives every address of that
    /// chain up to it, the ones the round looked ahead with, and is not done (their
    /// transactions are fetched in the next round). They are saved.
    #[test]
    fn a_used_look_ahead_address_is_derived_with_the_ones_before_it() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 200, &[]);
        let (e, i) = (w.data.next_external, w.data.next_internal);
        let ahead = w.begin_sync().unwrap().lookahead;
        let looked = |chain: Chain, n: u32| {
            ahead
                .iter()
                .find(|(c, k, _)| *c == chain && *k == n)
                .map(|(_, _, a)| a.clone())
                .unwrap()
        };
        let mut t = fetch(200, vec![], vec![]);
        t.used = vec![(Chain::External, e + 2), (Chain::Internal, i)];
        let r = w
            .finish_sync(round(&w, 200, Some(Ok(t)), None, None))
            .unwrap();
        assert_eq!((r.new_addresses, r.done), (4, false));
        assert_eq!((w.data.next_external, w.data.next_internal), (e + 3, i + 1));
        drop(w);
        let w = Wallet::open(&dir.path().join("w.wallet"), "pw").unwrap();
        let have: Vec<String> = w.addresses().into_iter().map(|a| a.address).collect();
        for a in [looked(Chain::External, e + 2), looked(Chain::Internal, i)] {
            assert!(have.contains(&a), "{a}");
        }
    }

    /// While the scan is behind the node's tip, a round saves only when the last save is
    /// `SAVE_INTERVAL` old. The round that brings the scan to the tip saves at once, and what a
    /// round left unsaved is saved when the wallet is dropped.
    #[test]
    fn rounds_behind_the_tip_save_at_most_every_save_interval() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 90, &[]);
        let on_disk = || {
            let (_, pt) = storage::read_encrypted(&dir.path().join("w.wallet"), "pw").unwrap();
            let v: serde_json::Value = serde_json::from_slice(&pt).unwrap();
            v["sapling"]["tip"]["height"].as_u64()
        };
        let scan_to = |w: &mut Wallet, tip: u32, scanned: u32| {
            let out = round(w, tip, None, Some(scan_at(w, scanned, vec![], vec![])), None);
            w.finish_sync(out).unwrap();
        };
        scan_to(&mut w, 100, 100);
        assert_eq!(on_disk(), Some(100), "at the tip");
        scan_to(&mut w, 300, 150);
        assert_eq!(on_disk(), Some(100), "behind, saved just now");
        w.saved_at = Instant::now().checked_sub(SAVE_INTERVAL).unwrap();
        scan_to(&mut w, 300, 200);
        assert_eq!(on_disk(), Some(200), "behind, last saved SAVE_INTERVAL ago");
        scan_to(&mut w, 300, 250);
        assert_eq!(on_disk(), Some(200), "behind, saved just now");
        scan_to(&mut w, 300, 300);
        assert_eq!(on_disk(), Some(300), "reached the tip");
        scan_to(&mut w, 400, 350);
        assert_eq!(on_disk(), Some(300), "behind again");
        drop(w);
        assert_eq!(on_disk(), Some(350), "closed");
    }

    /// After a node refused a transaction as too large (HTTP 413), the shielded plans take at
    /// most `input_cap` inputs of each pool (API v4.5): a shield, or a sweep to a shielded
    /// address, the largest that many coins; a payment that many notes, refused when they do
    /// not cover it.
    #[test]
    fn shielded_plans_keep_to_the_input_cap() {
        use crate::shield::{PlannedPayment, Recipient};
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = wallet_before_nu2(dir.path());
        with_coins(&mut w, 120, &[300_000_000, 200_000_000, 100_000_000]);
        let ua = w.unified_address().unwrap().address;
        assert_eq!(w.preview_shield().unwrap().inputs, 3);
        while w.input_cap() > 2 {
            w.halve_input_cap().unwrap();
        }
        assert_eq!(w.input_cap(), 2);
        let p = w.preview_shield().unwrap();
        assert_eq!((p.inputs, p.total_in), (2, 500_000_000));
        let p = w.preview_sweep(&ua).unwrap();
        assert_eq!((p.inputs, p.total_in), (2, 500_000_000));

        let notes: Vec<_> = (1..=3)
            .map(|i| orchard_note(i, u64::from(i) * 100_000_000, 100))
            .collect();
        let pay = |amount| {
            vec![PlannedPayment {
                recipient: Recipient::Orchard {
                    address: ua.clone(),
                    memo_hex: String::new(),
                },
                amount,
            }]
        };
        let plan = w
            .select_shielded_payments(&[], &[], &notes, pay(400_000_000))
            .unwrap();
        assert_eq!(plan.orchard_notes.len(), 2);
        assert!(matches!(
            w.select_shielded_payments(&[], &[], &notes, pay(550_000_000)),
            Err(WalletError::InsufficientFunds {
                spendable: 500_000_000,
                ..
            })
        ));
        // Session-only: a reopened wallet starts from `tx::MAX_INPUTS` again.
        drop(w);
        let w = Wallet::open(&dir.path().join("d.wallet"), "pw").unwrap();
        assert_eq!(w.input_cap(), tx::MAX_INPUTS);
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    /// The method and parameters of each request a `recording_node` answered.
    type Requests = std::sync::Arc<std::sync::Mutex<Vec<(String, serde_json::Value)>>>;

    /// A node on 127.0.0.1 that answers one request per connection with the next of `results`
    /// (JSON-RPC results), and records the method and parameters of each request.
    fn recording_node(results: Vec<serde_json::Value>) -> (String, Requests) {
        use std::io::{BufRead, BufReader, Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let log = seen.clone();
        std::thread::spawn(move || {
            for result in results {
                let Ok((s, _)) = l.accept() else { return };
                let mut r = BufReader::new(s);
                let (mut line, mut len) = (String::new(), 0);
                while r.read_line(&mut line).is_ok_and(|n| n > 2) {
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let mut body = vec![0; len];
                let _ = r.read_exact(&mut body);
                let req: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                let method = req["method"].as_str().unwrap_or_default().to_string();
                log.lock().unwrap().push((method, req["params"].clone()));
                let body = serde_json::json!({"jsonrpc": "2.0", "id": req["id"], "result": result})
                    .to_string();
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = r.get_mut().write_all((head + &body).as_bytes());
            }
        });
        (url, seen)
    }

    /// A sync round broadcasts a pending send again only when the node has dropped it: the
    /// caller broadcast it (its signed transaction is on file), the scan is at the node's tip,
    /// and the send is neither mined, nor in the mempool, nor expired. Otherwise the round
    /// sends nothing.
    #[test]
    fn a_sync_round_broadcasts_again_only_a_dropped_send() {
        use serde_json::json;
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 200, &[]);
        let txid = "ab".repeat(32);
        let next = format!(
            "{:08x}",
            u32::from(crate::params::branch_id_for(Network::Regtest, 201))
        );
        let mut round_with = |raw: &str, expiry: u32, mempool: &[&String], mined: Option<u32>| {
            let (url, seen) = recording_node(vec![
                json!({"chain": "test", "blocks": 200, "consensus": {"nextblock": next}}),
                json!([]),
                json!(mempool),
                json!("cd".repeat(32)),
                json!(txid),
            ]);
            let mut job = w.begin_sync().unwrap();
            job.rpc = RpcConfig {
                url,
                cookie_path: None,
                timeout_secs: 15,
                mode: NodeMode::OwnNode,
            };
            job.check_genesis = false;
            job.known.clear();
            job.lookahead.clear();
            job.pending = vec![(txid.clone(), raw.to_string(), expiry)];
            job.sapling.tip = Some(crate::sapling::ScanPoint {
                height: 200,
                block_hash: "cd".repeat(32),
                tree: String::new(),
                notes: vec![],
                orchard_tree: "00".into(),
                orchard_notes: vec![],
            });
            if let Some(h) = mined {
                job.sapling
                    .txs
                    .insert(txid.clone(), tx_info(&txid, Some(h), false));
            }
            let out = job.run(None);
            assert!(out.probe.is_ok() && matches!(out.scan, Some(Ok(_))));
            seen
        };
        let methods = |calls: &[(String, serde_json::Value)]| {
            calls.iter().map(|(m, _)| m.clone()).collect::<Vec<_>>()
        };
        let read_only = [
            "getblockchaininfo",
            "getpeerinfo",
            "getrawmempool",
            "getblockhash",
        ];

        let calls = round_with("00ff", 240, &[], None).lock().unwrap().clone();
        assert_eq!(
            methods(&calls),
            [&read_only[..], &["sendrawtransaction"]].concat()
        );
        assert_eq!(calls[4].1, json!(["00ff"]));
        let other = "ef".repeat(32);
        let calls = round_with("00ff", 240, &[&other], None)
            .lock()
            .unwrap()
            .clone();
        assert_eq!(calls.len(), 5, "another transaction in the mempool");
        for (raw, expiry, in_mempool, mined, why) in [
            ("", 240, false, None, "signed and never broadcast"),
            ("00ff", 240, true, None, "in the mempool"),
            ("00ff", 200, false, None, "expired"),
            ("00ff", 240, false, Some(199), "mined"),
        ] {
            let mempool = if in_mempool { vec![&txid] } else { vec![] };
            let calls = round_with(raw, expiry, &mempool, mined)
                .lock()
                .unwrap()
                .clone();
            assert_eq!(methods(&calls), read_only, "{why}");
        }
    }

    /// A round asks for the transparent state only once its scan is at the node's tip. The send
    /// gate needs that state from the tip: a round whose scan stops short leaves the gate
    /// closed, and so does one that reaches the tip but gets no transparent state; the next
    /// round at the tip fetches it and opens the gate.
    #[test]
    fn the_transparent_state_is_fetched_by_the_round_at_the_tip() {
        use serde_json::json;
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 199, &[]);
        w.check_send_gate().unwrap();
        let next = format!(
            "{:08x}",
            u32::from(crate::params::branch_id_for(Network::Regtest, 201))
        );
        let info = json!({"chain": "test", "blocks": 200, "consensus": {"nextblock": next}});
        let hash = json!("cd".repeat(32));
        // A round with the node at block 200 and the scan at `scanned`: what it asked the node.
        let run = |w: &mut Wallet, scanned: u32, results: Vec<serde_json::Value>| {
            let (url, seen) = recording_node(results);
            let mut job = w.begin_sync().unwrap();
            job.rpc = RpcConfig {
                url,
                cookie_path: None,
                timeout_secs: 15,
                mode: NodeMode::OwnNode,
            };
            job.check_genesis = false;
            job.sapling.tip = Some(crate::sapling::ScanPoint {
                height: scanned,
                block_hash: "cd".repeat(32),
                tree: "000000".into(),
                notes: vec![],
                orchard_tree: "000000".into(),
                orchard_notes: vec![],
            });
            let mut out = job.run(None);
            // As if from the wallet's own node: `finish_sync` drops a round whose node changed.
            out.rpc = w.data.rpc.clone();
            let asked: Vec<String> = seen.lock().unwrap().iter().map(|(m, _)| m.clone()).collect();
            (out, asked)
        };
        let not_synced = |w: &Wallet, what: &str| {
            matches!(w.check_send_gate(), Err(WalletError::NotSynced(m)) if m.contains(what))
        };

        // The scan stops short of the tip (block 200 does not arrive): no address is asked about.
        let (out, asked) = run(
            &mut w,
            199,
            vec![info.clone(), json!([]), hash.clone(), json!("not a block")],
        );
        assert_eq!(asked, ["getblockchaininfo", "getpeerinfo", "getblockhash", "getblock"]);
        assert!(out.transparent.is_none());
        assert!(w.finish_sync(out).is_err());
        assert_eq!(w.sync_state().transparent_height, 199);
        assert!(not_synced(&w, "scanned to block 199 of 200"));

        // The scan reaches the tip but the transparent state does not come: still closed.
        let unreachable = WalletError::NodeUnreachable("refused".into());
        let scanned = scan_at(&w, 200, vec![], vec![]);
        assert!(w
            .finish_sync(round(&w, 200, Some(Err(unreachable)), Some(scanned), None))
            .is_err());
        assert!(not_synced(&w, "transparent balance is from block 199"));

        // With the scan at the tip the round asks for every address and its coins.
        let (out, asked) = run(
            &mut w,
            200,
            vec![info, json!([]), hash, json!([]), json!([]), json!([])],
        );
        assert_eq!(
            asked,
            [
                "getblockchaininfo",
                "getpeerinfo",
                "getblockhash",
                "getaddresstxids",
                "getaddresstxids",
                "getaddressutxos"
            ]
        );
        assert!(matches!(&out.transparent, Some(Ok(t)) if t.tip == 200));
        w.finish_sync(out).unwrap();
        assert_eq!(w.sync_state().transparent_height, 200);
        w.check_send_gate().unwrap();
    }

    /// `sign_send` signs exactly what was previewed, or nothing: a changed preview, one older
    /// than `PREVIEW_TTL_SECS`, one whose coin another signed send now holds, or one whose
    /// change address a sync handed out in the meantime, is `PreviewStale` and leaves no
    /// pending send. A preview is used up by the attempt.
    #[test]
    fn sign_send_refuses_a_preview_that_no_longer_holds() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 200, &[100_000_000, 100_000_000]);
        let to = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";
        let stale = |r: Result<SignedTransaction>| matches!(r, Err(WalletError::PreviewStale(_)));

        let p = w.preview_send(to, 10_000_000).unwrap();
        let mut changed = p.clone();
        changed.amount += 1;
        assert!(stale(w.sign_send(&changed)));
        assert!(stale(w.sign_send(&p)), "used up by the refused attempt");

        let p = w.preview_send(to, 10_000_000).unwrap();
        w.previews.get_mut(&p.id).unwrap().created -= PREVIEW_TTL_SECS + 1;
        assert!(stale(w.sign_send(&p)));

        // Both take the larger coin; the first one signed holds it.
        let a = w.preview_send(to, 10_000_000).unwrap();
        let b = w.preview_send(to, 10_000_000).unwrap();
        w.sign_send(&a).unwrap();
        assert!(stale(w.sign_send(&b)));
        assert_eq!(w.data.pending.len(), 1);

        // A sync finds the change address the preview chose already used, and derives it.
        let p = w.preview_send(to, 10_000_000).unwrap();
        let utxos: Vec<NodeUtxo> = w
            .data
            .transparent
            .utxos
            .iter()
            .map(|u| u.node.clone())
            .collect();
        let txs = utxos
            .iter()
            .map(|u| tx_info(&u.txid, Some(u.height), false))
            .collect();
        let mut t = fetch(200, utxos, txs);
        t.used = vec![(Chain::Internal, w.data.next_internal)];
        w.finish_sync(round(&w, 200, Some(Ok(t)), None, None))
            .unwrap();
        assert!(matches!(
            w.sign_send(&p),
            Err(WalletError::PreviewStale(m)) if m.contains("change index")
        ));
        assert_eq!(w.data.pending.len(), 1);
    }

    /// A wallet file v1 (zecnero-wallet 0.2.x) is migrated by `open`: first a byte-for-byte
    /// copy at `<wallet>.v1.bak`, then a v2 file whose shielded scan starts again from the
    /// birthday (a v1 checkpoint has no Orchard tree), keeping the keys, addresses,
    /// diversifiers, labels, imported keys, pending sends and the transparent state. A v2 file
    /// is not migrated again and the copy is never replaced; a newer file is refused untouched.
    #[test]
    fn a_v1_file_is_migrated_once_and_its_copy_kept() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let net = Network::Regtest;
        let p = dir.path().join("w.wallet");
        let mut w = regtest_wallet(dir.path());
        let own = with_coins(&mut w, 200, &[100_000_000]);
        w.new_receive_address().unwrap();
        let z = w.new_sapling_address().unwrap().address;
        w.import_wif(
            "cMahea7zqjxrtgAbB7LSGbcQUr1uX1ojuat9jZodMN87JcbXMTcA",
            Some("imported".into()),
        )
        .unwrap();
        w.data.labels.insert(own.clone(), "mining".into());
        w.data.sapling.as_mut().unwrap().birthday = 50;
        scanned_with(&mut w, 200, vec![sapling_note(1, 300_000_000, 120)]);
        w.data.pending.push(pending(
            &"ab".repeat(32),
            &[format!("{}:0", "ef".repeat(32))],
            &[],
            240,
        ));
        w.save().unwrap();
        let addresses: Vec<(String, Option<String>)> = w
            .addresses()
            .into_iter()
            .map(|a| (a.address, a.label))
            .collect();
        let st = w.data.sapling.as_ref().unwrap();
        let (next, cur) = (st.next_diversifier, st.current_diversifier);
        drop(w);

        // As 0.2.x wrote it: format v1, checkpoints without Orchard state, its own fields.
        let (_, pt) = storage::read_encrypted(&p, "pw").unwrap();
        let mut v: serde_json::Value = serde_json::from_slice(&pt).unwrap();
        let tip = v["sapling"]["tip"].as_object_mut().unwrap();
        tip.remove("orchard_tree");
        tip.remove("orchard_notes");
        v["regtest_coinbase_spendable"] = true.into();
        storage::write_encrypted_as(&p, net, "pw", &serde_json::to_vec(&v).unwrap(), 1).unwrap();
        let v1 = std::fs::read(&p).unwrap();

        let w = Wallet::open(&p, "pw").unwrap();
        let bak = dir.path().join("w.wallet.v1.bak");
        assert_eq!(std::fs::read(&bak).unwrap(), v1);
        assert_eq!(
            storage::read_encrypted_versioned(&p, "pw").unwrap().1,
            storage::VERSION
        );
        let st = w.data.sapling.as_ref().unwrap();
        assert_eq!(
            (
                st.birthday,
                st.scanned_height(),
                st.next_diversifier,
                st.current_diversifier
            ),
            (50, None, next, cur)
        );
        assert!(st.txs.is_empty() && st.history.is_empty());
        let kept: Vec<(String, Option<String>)> = w
            .addresses()
            .into_iter()
            .map(|a| (a.address, a.label))
            .collect();
        assert_eq!(kept, addresses);
        assert_eq!(w.sapling_address().unwrap().address, z);
        assert_eq!(w.data.labels.get(&own).map(String::as_str), Some("mining"));
        assert_eq!(w.data.pending.len(), 1);
        assert_eq!(
            (w.data.transparent.height, w.data.transparent.utxos.len()),
            (200, 1)
        );
        assert!(!w.transparent_coinbase_spendable());
        drop(w);

        // Opened again: a v2 file, so a scan made since stays; the copy stays the v1 file.
        let mut w = Wallet::open(&p, "pw").unwrap();
        scanned_with(&mut w, 200, vec![]);
        w.save().unwrap();
        drop(w);
        let w = Wallet::open(&p, "pw").unwrap();
        assert_eq!(w.sync_state().scanned_height, Some(200));
        assert_eq!(std::fs::read(&bak).unwrap(), v1);
        drop(w);

        // A file newer than this version writes is refused and left as it is.
        let (_, pt) = storage::read_encrypted(&p, "pw").unwrap();
        storage::write_encrypted_as(&p, net, "pw", &pt, storage::VERSION + 1).unwrap();
        let newer = std::fs::read(&p).unwrap();
        assert!(matches!(
            Wallet::open(&p, "pw"),
            Err(WalletError::UnsupportedWalletVersion(v)) if v == storage::VERSION + 1
        ));
        assert_eq!(std::fs::read(&p).unwrap(), newer);
    }

    /// After a node refused a transaction as too large (HTTP 413), every plan spends at most
    /// `input_cap` inputs (API v4.5), transparent sends and sweeps too: a sweep takes the
    /// largest that many coins, and a send they do not cover is refused. Fails if a
    /// transparent plan still takes up to `tx::MAX_INPUTS` coins: the CLI's retry then signs
    /// the same transaction again, down to an input cap of one.
    #[test]
    fn transparent_plans_keep_to_the_input_cap() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        let own = with_coins(&mut w, 200, &[300_000_000, 200_000_000, 100_000_000]);
        let to = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";
        // Refused as too large: it never reached the node, so its inputs are free at once.
        let p = w.preview_sweep(to).unwrap();
        assert_eq!(p.inputs, 3);
        let s = w.sign_send(&p).unwrap();
        w.record_broadcast(&s, &Err(WalletError::TooLarge("HTTP 413".into())))
            .unwrap();
        while w.input_cap() > 2 {
            w.halve_input_cap().unwrap();
        }
        let p = w.preview_sweep(to).unwrap();
        assert_eq!((p.inputs, p.total_in), (2, 500_000_000));
        let p = w.preview_sweep_from(&own, to).unwrap();
        assert_eq!((p.inputs, p.total_in), (2, 500_000_000));
        let p = w.preview_send(to, 400_000_000).unwrap();
        assert_eq!((p.inputs, p.total_in), (2, 500_000_000));
        assert!(matches!(
            w.preview_send(to, 550_000_000),
            Err(WalletError::TooManyInputs { max: 2 })
        ));
    }

    /// One coin of `big` zats and 100 of 54 zats, each worth less than the 5,000-zat fee it
    /// would add.
    fn big_and_uneconomic(big: u64) -> Vec<u64> {
        std::iter::once(big).chain([54; 100]).collect()
    }

    fn count_and_total(coins: &[Coin]) -> (usize, u64) {
        (coins.len(), coins.iter().map(|c| c.value).sum())
    }

    /// A shield leaves out coins worth less than the fee they would add (API v4.6). Spending
    /// all 101 of these takes 103 actions, a fee of 515,000 zats, more than they hold together;
    /// the one coin worth spending shields 385,000. Fails if a shield takes such coins.
    #[test]
    fn a_shield_leaves_out_coins_worth_less_than_their_fee() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = wallet_before_nu2(dir.path());
        with_coins(&mut w, 120, &big_and_uneconomic(400_000));
        let p = w.preview_shield().unwrap();
        assert_eq!((p.inputs, p.amount, p.fee), (1, 385_000, 15_000));
        assert_eq!(count_and_total(&p.skipped), (100, 5_400));
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    /// A transparent sweep leaves out the same coins: spending them all pays 495,000 zats more
    /// fee for 5,400 zats more input. The preview signs as shown, and the coins left out stay
    /// spendable. Fails if a sweep takes coins worth less than their fee.
    #[test]
    fn a_sweep_leaves_out_coins_worth_less_than_their_fee() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        let own = with_coins(&mut w, 200, &big_and_uneconomic(1_000_000_000));
        let to = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";
        let from = w.preview_sweep_from(&own, to).unwrap();
        let p = w.preview_sweep(to).unwrap();
        for p in [&from, &p] {
            assert_eq!((p.inputs, p.amount, p.fee), (1, 999_990_000, 10_000));
            assert_eq!(count_and_total(&p.skipped), (100, 5_400));
        }
        w.sign_send(&p).unwrap();
        assert_eq!(w.spendable_coins(), p.skipped);
    }

    /// As [`a_sweep_leaves_out_coins_worth_less_than_their_fee`], to an Orchard address.
    #[test]
    fn a_shielded_sweep_leaves_out_coins_worth_less_than_their_fee() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = wallet_before_nu2(dir.path());
        with_coins(&mut w, 120, &big_and_uneconomic(1_000_000_000));
        let ua = w.unified_address().unwrap().address;
        let p = w.preview_sweep(&ua).unwrap();
        assert_eq!((p.inputs, p.amount, p.fee), (1, 999_985_000, 15_000));
        assert_eq!(count_and_total(&p.skipped), (100, 5_400));
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    /// When every coin is worth less than the fee it would add, a shield or a sweep is refused
    /// with their count and total, and a coin of exactly 5,000 zats is worth spending.
    #[test]
    fn coins_all_worth_less_than_their_fee_are_refused() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = wallet_before_nu2(dir.path());
        with_coins(&mut w, 120, &[4_999, 54, 54]);
        let ua = w.unified_address().unwrap().address;
        for r in [w.preview_shield(), w.preview_sweep(&ua)] {
            assert!(
                matches!(&r, Err(WalletError::Refused(m)) if m.contains("(3 coins worth 5107 zats in total)")),
                "{r:?}"
            );
        }
        with_coins(&mut w, 120, &[100_000, 5_000, 4_999]);
        let p = w.preview_shield().unwrap();
        assert_eq!((p.inputs, p.total_in, p.fee), (2, 105_000, 20_000));
        assert_eq!(count_and_total(&p.skipped), (1, 4_999));
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    /// A pending send's change counts once in the balance: as pending until the wallet's own
    /// state has its block, then as a coin or a note. The pending entry stays at least until
    /// both the scan and the transparent state include the block (its inputs stay locked),
    /// so in between the change is already there: a transparent send's change coin while the
    /// scan is a block behind, an Orchard send's change note when the transparent refresh
    /// failed. Fails if the balance counts that change twice.
    #[test]
    fn pending_change_counts_once() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        with_coins(&mut w, 200, &[100_000_000]);
        let to = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";

        // Transparent: 0.5 ZMR out, the rest less the fee back as change, mined in block 201.
        let p = w.preview_send(to, 50_000_000).unwrap();
        let s = w.sign_send(&p).unwrap();
        let change = 100_000_000 - 50_000_000 - p.fee;
        assert_eq!(p.change, change);
        assert_eq!(w.local_balance().total, change);
        let change_address = p.change_address.clone().unwrap();
        let mined = |w: &Wallet, tip: u32| {
            let mut u = node_utxo(w, &change_address, &s.txid, change, 201);
            u.output_index = 1;
            fetch(tip, vec![u], vec![tx_info(&s.txid, Some(201), false)])
        };
        let out = round(
            &w,
            201,
            Some(Ok(mined(&w, 201))),
            Some(scan_at(&w, 200, vec![], vec![])),
            Some(HashSet::new()),
        );
        w.finish_sync(out).unwrap();
        assert_eq!(w.data.pending.len(), 1, "the scan is a block behind");
        let b = w.local_balance();
        assert_eq!(
            (b.spendable, b.pending_incoming, b.total),
            (change, 0, change)
        );
        let out = round(
            &w,
            201,
            Some(Ok(mined(&w, 201))),
            Some(scan_at(&w, 201, vec![], vec![])),
            Some(HashSet::new()),
        );
        w.finish_sync(out).unwrap();
        assert_eq!(w.local_balance().total, change);

        // Orchard: 0.3 ZMR out of a 1 ZMR note, its change note mined in block 202.
        w.data.sapling = Some(scan_at(
            &w,
            201,
            vec![orchard_note(1, 100_000_000, 150)],
            vec![],
        ));
        assert_eq!(w.local_balance().total, change + 100_000_000);
        let sent = "cd".repeat(32);
        let z_change = 100_000_000 - 30_000_000 - 15_000;
        let mut send = pending(&sent, &[], &[hex::encode([1u8; 32])], 240);
        send.orchard_change = z_change;
        w.data.pending.push(send);
        assert_eq!(w.local_balance().total, change + z_change);
        let mut spent = orchard_note(1, 100_000_000, 150);
        spent.spent_in = Some(sent.clone());
        spent.spent_height = Some(202);
        let scanned = scan_at(
            &w,
            202,
            vec![spent, orchard_note(2, z_change, 202)],
            vec![tx_info(&sent, Some(202), false)],
        );
        let busy = Err(WalletError::NodeBusy("HTTP 429".into()));
        let out = round(&w, 202, Some(busy), Some(scanned), Some(HashSet::new()));
        assert!(matches!(w.finish_sync(out), Err(WalletError::NodeBusy(_))));
        assert!(
            w.data.pending.iter().any(|p| p.txid == sent),
            "the transparent state is a block behind"
        );
        let b = w.local_balance();
        assert_eq!(
            (b.orchard_spendable, b.orchard_pending, b.total),
            (z_change, 0, change + z_change)
        );
        let out = round(
            &w,
            202,
            Some(Ok(mined(&w, 202))),
            None,
            Some(HashSet::new()),
        );
        w.finish_sync(out).unwrap();
        assert_eq!(w.local_balance().total, change + z_change);
    }

    /// A payment that a round saw mined, and whose block a reorg then removes, is broadcast
    /// again by the next round once the node no longer has it, and its coin stays locked
    /// meanwhile: zecnerod does not take back into its mempool a transaction it has seen mined
    /// (regtest_exchange_rpc reorgs a send only before the paying wallet's next sync). Fails if
    /// the first round settles the send for good: the wallet then forgets the signed
    /// transaction, the payment is never made, and its coin is spendable again.
    #[test]
    fn a_payment_whose_block_a_reorg_removes_is_broadcast_again() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = regtest_wallet(dir.path());
        let own = with_coins(&mut w, 200, &[100_000_000]);
        let coin = node_utxo(&w, &own, &format!("{:064x}", 1), 100_000_000, 100);
        let coin_tx = tx_info(&coin.txid, Some(100), false);
        let p = w
            .preview_send("nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND", 10_000_000)
            .unwrap();
        let s = w.sign_send(&p).unwrap();
        w.record_broadcast(&s, &Ok(s.txid.clone())).unwrap();
        let will_broadcast = |w: &mut Wallet| {
            w.begin_sync()
                .unwrap()
                .pending
                .iter()
                .any(|(txid, raw, _)| *txid == s.txid && *raw == s.raw_hex)
        };
        assert!(will_broadcast(&mut w));

        // Mined in block 201, which both the scan and the transparent state have.
        let change_address = p.change_address.clone().unwrap();
        let mut change = node_utxo(&w, &change_address, &s.txid, p.change, 201);
        change.output_index = 1;
        let sent = || tx_info(&s.txid, Some(201), false);
        let t = fetch(201, vec![change], vec![coin_tx.clone(), sent()]);
        let out = round(
            &w,
            201,
            Some(Ok(t)),
            Some(scan_at(&w, 201, vec![], vec![sent()])),
            Some(HashSet::new()),
        );
        w.finish_sync(out).unwrap();

        // A reorg replaces block 201: the coin is unspent again, and the payment is in no
        // block and not in the node's mempool.
        let mut st = scan_at(&w, 202, vec![], vec![]);
        st.txs.remove(&s.txid);
        let t = fetch(202, vec![coin.clone()], vec![coin_tx.clone()]);
        let out = round(&w, 202, Some(Ok(t)), Some(st), Some(HashSet::new()));
        w.finish_sync(out).unwrap();
        assert!(will_broadcast(&mut w), "the next round broadcasts it again");
        assert!(w.spendable_coins().is_empty(), "its coin stays locked");
    }

    /// A shielded payment above the money supply (21 million ZMR), or payments that add up to
    /// more, are refused before they are added to the fee, which overflows: a panic in a debug
    /// build (the exchange `serve` takes any u64 amount from its JSON-RPC) and in a release
    /// build a wrapped sum, so that the preview shows a total the transaction cannot carry.
    #[test]
    fn shielded_payments_above_the_supply_are_refused() {
        use crate::shield::{PlannedPayment, Recipient};
        use zcash_protocol::value::MAX_MONEY;
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let w = wallet_before_nu2(dir.path());
        let ua = w.unified_address().unwrap().address;
        let notes = [orchard_note(1, 100_000_000, 100)];
        let pay = |amounts: &[u64]| {
            amounts
                .iter()
                .map(|a| PlannedPayment {
                    recipient: Recipient::Orchard {
                        address: ua.clone(),
                        memo_hex: String::new(),
                    },
                    amount: *a,
                })
                .collect::<Vec<_>>()
        };
        for amounts in [
            vec![u64::MAX / 2 + 1, u64::MAX / 2 + 1],
            vec![u64::MAX],
            vec![MAX_MONEY + 1],
        ] {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                w.select_shielded_payments(&[], &[], &notes, pay(&amounts))
            }));
            assert!(
                matches!(r, Ok(Err(WalletError::InvalidAmount(_)))),
                "{amounts:?}: {:?}",
                r.map(|p| p.map(|p| p.paid()))
            );
        }
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }
}


// ===================================================
// ZecMail ID - encrypted wallet-bound identity
// ===================================================

mod mail_privacy;
pub use mail_privacy::{BlockedSender, InboxFilter, MailDelivery, MailSession, HPKE_PREFIX, HPKE_WIRE_LIMIT};

impl Wallet {
    fn mail_network_name(&self) -> &'static str {
        match self.data.network {
            Network::Mainnet => "mainnet",
            Network::Testnet => "testnet",
            Network::Regtest => "regtest",
        }
    }

    fn mail_identity_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_os_string();
        name.push(".zecmail-id");
        PathBuf::from(name)
    }

    fn mail_derive_key(
        &self,
        purpose: &str,
    ) -> Result<Zeroizing<[u8; 32]>> {
        let seed = self.seed()?;

        let key = ring::hmac::Key::new(
            ring::hmac::HMAC_SHA256,
            &seed[..],
        );

        let context = format!(
            "ZecMail/v1/{}/{}",
            self.mail_network_name(),
            purpose
        );

        let tag = ring::hmac::sign(
            &key,
            context.as_bytes()
        );

        let mut result =
            Zeroizing::new([0u8; 32]);

        result.copy_from_slice(tag.as_ref());

        Ok(result)
    }

    pub fn mail_identity_get(
        &self,
    ) -> Result<Option<crate::mail_identity::IdentityCard>> {
        self.require_spend(
            "mail identity needs a spending wallet"
        )?;

        let path = self.mail_identity_path();

        if !path.try_exists()? {
            return Ok(None);
        }

        let storage_key =
            self.mail_derive_key("identity-storage")?;

        let password = Zeroizing::new(
            hex::encode(&storage_key[..])
        );

        let (network, plaintext) =
            storage::read_encrypted(
                &path,
                &password
            )?;

        if network != self.data.network {
            return Err(WalletError::Internal(
                "Mail identity network mismatch".into()
            ));
        }

        let card: crate::mail_identity::IdentityCard =
            serde_json::from_slice(&plaintext)
                .map_err(|_| WalletError::Internal(
                    "Invalid encrypted mail identity".into()
                ))?;

        crate::mail_identity::verify_card(&card)
            .map_err(WalletError::Internal)?;

        if card.payload.network != self.mail_network_name() {
            return Err(WalletError::Internal(
                "Mail identity network mismatch".into()
            ));
        }

        let signing_key =
            self.mail_derive_key("identity-signing")?;

        let expected =
            crate::mail_identity::create_card(
                &signing_key,
                &card.payload.alias,
                self.mail_network_name(),
                &card.payload.reply_address,
            ).map_err(WalletError::Internal)?;

        if expected.payload.public_key
            != card.payload.public_key
        {
            return Err(WalletError::Internal(
                "Mail identity belongs to another wallet".into()
            ));
        }

        Ok(Some(card))
    }

    /// Authorize a Z identity link using the current verified mail identity.
    /// The UI never receives a signing key or a general-purpose signing primitive.
    pub fn mail_z_proof(&self, author: &str, asset: &str) -> Result<crate::mail_identity::ZMailProof> {
        let card = self.mail_identity_get()?.ok_or_else(|| {
            WalletError::Refused("Create a ZecMail identity first".into())
        })?;
        let seed = self.mail_derive_key("identity-signing")?;
        let proof = crate::mail_identity::ZMailProof::sign(
            &seed, self.mail_network_name(), author, asset,
        ).map_err(WalletError::Internal)?;
        if proof.key != card.payload.public_key {
            return Err(WalletError::Internal("Mail identity key mismatch".into()));
        }
        Ok(proof)
    }

    pub fn mail_identity_create(
        &self,
        alias: &str,
    ) -> Result<crate::mail_identity::IdentityCard> {
        self.require_spend(
            "mail identity needs a spending wallet"
        )?;

        let alias = alias.trim();

        if !crate::mail_identity::validate_alias(alias) {
            return Err(WalletError::InvalidAddress(
                "Invalid ZecMail alias".into()
            ));
        }

        let path = self.mail_identity_path();

        if path.try_exists()? {
            return Err(WalletError::Internal(
                "A ZecMail identity already exists".into()
            ));
        }

        let address =
            self.unified_address()?.address;

        let receivers =
            crate::orchard_pool::decode_unified(
                self.data.network,
                &address,
            )?.ok_or_else(|| {
                WalletError::InvalidAddress(
                    "Invalid unified address".into()
                )
            })?;

        let orchard = receivers.orchard.ok_or_else(|| {
            WalletError::InvalidAddress(
                "Orchard address required".into()
            )
        })?;

        // Store an Orchard-only receiving address.
        let address =
            crate::orchard_pool::encode_orchard_only(
                self.data.network,
                &orchard,
            );

        let signing_key =
            self.mail_derive_key("identity-signing")?;

        let card =
            crate::mail_identity::create_card(
                &signing_key,
                alias,
                self.mail_network_name(),
                &address,
            ).map_err(WalletError::Internal)?;

        let storage_key =
            self.mail_derive_key("identity-storage")?;

        let password = Zeroizing::new(
            hex::encode(&storage_key[..])
        );

        let plaintext = Zeroizing::new(
            serde_json::to_vec(&card)
                .map_err(|_| WalletError::Internal(
                    "Mail identity encoding failed".into()
                ))?
        );

        storage::write_encrypted(
            &path,
            self.data.network,
            &password,
            &plaintext,
        )?;

        Ok(card)
    }
}


// ===================================================
// ZecMail encrypted contacts

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct MailContactRecord {
    pub card: crate::mail_identity::IdentityCard,

    #[serde(default)]
    pub fingerprint_checked: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encryption: Option<crate::mail_keys::EncryptionCard>,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum MailContactStored {
    Record(MailContactRecord),
    Legacy(crate::mail_identity::IdentityCard),
}

// ===================================================

impl Wallet {
    fn mail_contacts_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_os_string();
        name.push(".zecmail-contacts");
        PathBuf::from(name)
    }

    pub fn mail_validate_contact(
        &self,
        card: &crate::mail_identity::IdentityCard,
    ) -> Result<String> {
        let fingerprint =
            crate::mail_identity::verify_card(card)
                .map_err(WalletError::Internal)?;

        if card.payload.network != self.mail_network_name() {
            return Err(WalletError::InvalidAddress(
                "Contact belongs to another network".into()
            ));
        }

        let address = &card.payload.reply_address;

        let receivers =
            crate::orchard_pool::decode_unified(
                self.data.network,
                address,
            )?.ok_or_else(|| {
                WalletError::InvalidAddress(
                    "Invalid contact address".into()
                )
            })?;

        if receivers.orchard.is_none()
            || receivers.sapling.is_some()
            || receivers.p2pkh.is_some()
            || receivers.p2sh.is_some()
        {
            return Err(WalletError::InvalidAddress(
                "Contact must use an Orchard-only address".into()
            ));
        }

        Ok(fingerprint)
    }

    pub fn mail_contacts_records(
        &self,
    ) -> Result<Vec<MailContactRecord>> {
        self.require_spend(
            "Mail contacts need an unlocked spending wallet"
        )?;

        let path = self.mail_contacts_path();

        if !path.try_exists()? {
            return Ok(Vec::new());
        }

        let key =
            self.mail_derive_key("contacts-storage")?;

        let password = Zeroizing::new(
            hex::encode(&key[..])
        );

        let (network, plaintext) =
            storage::read_encrypted(
                &path,
                &password
            )?;

        if network != self.data.network {
            return Err(WalletError::Internal(
                "Contact network mismatch".into()
            ));
        }

        let stored:
            Vec<MailContactStored> =
            serde_json::from_slice(&plaintext)
                .map_err(|_| WalletError::Internal(
                    "Invalid contact storage".into()
                ))?;

        let contacts: Vec<MailContactRecord> =
            stored.into_iter().map(|entry| {
                match entry {
                    MailContactStored::Record(record) => record,
                    MailContactStored::Legacy(card) => {
                        MailContactRecord {
                            card,
                            fingerprint_checked: false,
                            encryption: None,
                        }
                    }
                }
            }).collect();

        if contacts.len() > 200 {
            return Err(WalletError::Internal(
                "Too many contacts".into()
            ));
        }

        let mut seen =
            std::collections::HashSet::new();

        for record in &contacts {
            let fingerprint =
                self.mail_validate_contact(&record.card)?;
            if let Some(bound) = &record.encryption {
                self.mail_verify_capability(bound)?;
                if !record.fingerprint_checked ||
                    bound.payload.identity.signature != record.card.signature
                {
                    return Err(WalletError::Refused("Invalid HPKE contact binding".into()));
                }
            }

            if !seen.insert(fingerprint) {
                return Err(WalletError::Internal(
                    "Duplicate contact identity".into()
                ));
            }
        }

        Ok(contacts)
    }

    pub fn mail_contacts_get(
        &self,
    ) -> Result<Vec<crate::mail_identity::IdentityCard>> {
        Ok(self.mail_contacts_records()?
            .into_iter()
            .map(|record| record.card)
            .collect())
    }

    pub fn mail_contact_inspect(
        &self,
        json: &str,
    ) -> Result<crate::mail_identity::IdentityCard> {
        Ok(self.mail_inspect_record(json)?.card)
    }

    pub fn mail_contact_import(
        &self,
        json: &str,
        expected_fingerprint: &str,
    ) -> Result<MailContactRecord> {
        self.require_spend(
            "Contact import needs an unlocked spending wallet"
        )?;

        let mut record = self.mail_inspect_record(json)?;
        let card = &record.card;

        let fingerprint =
            self.mail_validate_contact(&card)?;

        let expected =
            expected_fingerprint.trim().to_ascii_lowercase();

        let fingerprint_checked = !expected.is_empty();

        if fingerprint_checked && fingerprint != expected {
            return Err(WalletError::Internal(
                "Contact fingerprint does not match".into()
            ));
        }

        let mut contacts =
            self.mail_contacts_records()?;

        if record.encryption.is_some() && !fingerprint_checked {
            return Err(WalletError::Refused(
                "Check the full identity fingerprint before importing an HPKE card".into()
            ));
        }

        let mut upgrade = None;
        for (index, existing) in contacts.iter().enumerate() {
            if existing.card.payload.public_key == card.payload.public_key {
                // A normal import can upgrade the existing signed card once.
                // Never let it remove or replace a pinned encryption key.
                if existing.encryption.is_some() || record.encryption.is_none()
                    || existing.card.signature != card.signature {
                    return Err(WalletError::Refused(
                        "This identity already exists. Existing HPKE keys cannot be replaced.".into()
                    ));
                }
                upgrade = Some(index);
            } else if (record.encryption.is_some() || existing.encryption.is_some())
                && existing.card.payload.reply_address.eq_ignore_ascii_case(&card.payload.reply_address) {
                return Err(WalletError::Refused("Conflicting HPKE recipient address".into()));
            }
        }
        record.fingerprint_checked = fingerprint_checked;
        if let Some(index) = upgrade {
            contacts[index] = record.clone();
        } else {
            if contacts.len() >= 200 {
                return Err(WalletError::Internal("Contact limit reached".into()));
            }
            contacts.push(record.clone());
        }

        let key =
            self.mail_derive_key("contacts-storage")?;

        let password = Zeroizing::new(
            hex::encode(&key[..])
        );

        let plaintext = Zeroizing::new(
            serde_json::to_vec(&contacts)
                .map_err(|_| WalletError::Internal(
                    "Contact encoding failed".into()
                ))?
        );

        storage::write_encrypted(
            &self.mail_contacts_path(),
            self.data.network,
            &password,
            &plaintext,
        )?;

        Ok(record)
    }

    pub fn mail_resolve_recipient(
        &self,
        input: &str,
    ) -> Result<String> {
        let input = input.trim();

        let alias =
            input.strip_suffix("@zecmail")
                .unwrap_or(input);

        // Direct addresses continue to the official
        // transaction recipient validator.
        if !crate::mail_identity::validate_alias(alias) {
            return Ok(input.to_owned());
        }

        let contacts =
            self.mail_contacts_get()?;

        let mut matches = Vec::new();

        for contact in contacts {
            if contact.payload.alias == alias {
                matches.push(
                    contact.payload.reply_address
                );
            }
        }

        // Permit resolving one's own alias.
        if let Some(own) = self.mail_identity_get()? {
            if own.payload.alias == alias {
                matches.push(
                    own.payload.reply_address
                );
            }
        }

        match matches.len() {
            0 => Err(WalletError::InvalidAddress(
                "ZecMail alias not found in local contacts".into()
            )),

            1 => Ok(matches.remove(0)),

            _ => Err(WalletError::InvalidAddress(
                "Ambiguous alias; select a contact by fingerprint".into()
            )),
        }
    }
}


// ===================================================
// ZecMail signed message preparation
// ===================================================

impl Wallet {
    pub fn mail_prepare_signed(
        &self,
        to: &str,
        id: &str,
        subject: &str,
        body: &str,
    ) -> Result<(String, String)> {
        let delivery = self.mail_prepare_delivery(to, id, subject, body)?;
        Ok((delivery.message.payload.recipient, delivery.wire))
    }

    pub fn mail_prepare_delivery(
        &self, to: &str, id: &str, subject: &str, body: &str,
    ) -> Result<MailDelivery> {
        self.require_spend(
            "Signing mail needs an unlocked spending wallet"
        )?;

        let sender = self.mail_identity_get()?
            .ok_or_else(|| WalletError::Internal(
                "Create your ZecMail identity first".into()
            ))?;

        let recipient =
            self.mail_resolve_recipient(to)?;

        let receivers =
            crate::orchard_pool::decode_unified(
                self.data.network,
                &recipient,
            )?.ok_or_else(|| {
                WalletError::InvalidAddress(
                    "An Orchard recipient is required".into()
                )
            })?;

        let orchard = receivers.orchard
            .ok_or_else(|| WalletError::InvalidAddress(
                "Recipient has no Orchard receiver".into()
            ))?;

        let recipient =
            crate::orchard_pool::encode_orchard_only(
                self.data.network,
                &orchard,
            );

        let key =
            self.mail_derive_key("identity-signing")?;

        let capability = self.mail_recipient_capability(&recipient)?;
        if body.starts_with("ZATT1\n") && capability.is_none() {
            return Err(WalletError::Refused(
                "Private attachments require a verified HPKE contact.".into()
            ));
        }
        let hpke_recipient = capability.as_ref().map(mail_privacy::binding_id).transpose()?;
        let payload = crate::mail_message::MailPayload {
            version: if capability.is_some() { 2 } else { 1 },
            id: id.to_owned(),
            sender,
            recipient: recipient.clone(),
            subject: subject.to_owned(),
            body: body.to_owned(),
            hpke_recipient,
        };

        let mail =
            crate::mail_message::sign_mail(
                &key,
                payload,
            ).map_err(WalletError::Internal)?;

        crate::mail_message::verify_mail(&mail)
            .map_err(WalletError::Internal)?;

        MailDelivery::prepare(self, mail, capability.as_ref())
    }
}


// ===================================================
// ZecMail real Orchard transaction preview
// ===================================================

impl Wallet {
    pub fn mail_preview_transaction(
        &mut self,
        to: &str,
        memos: &[String],
    ) -> Result<SendPreview> {
        use crate::shield::{Recipient, PlannedPayment};

        self.require_spend(
            "Mail sending requires a spending wallet"
        )?;


        if memos.is_empty() || memos.len() > 16 {
            return Err(WalletError::InvalidAmount(
                "Invalid mail fragment count".into()
            ));
        }

        self.mail_check_mainnet_frames(to, memos)?;
        self.sync_if_auto()?;
        self.check_send_gate()?;

        if !self.orchard_active() {
            return Err(WalletError::InvalidAmount(
                "Orchard is not active".into()
            ));
        }

        let mut planned = Vec::new();
        let mut payments = Vec::new();

        for memo in memos {
            if !memo.starts_with("ZMAIL1:")
                || memo.len() > 512
            {
                return Err(WalletError::InvalidAmount(
                    "Invalid mail fragment".into()
                ));
            }

            let recipient =
                self.parse_recipient(to, Some(memo))?;

            if !matches!(
                &recipient,
                Recipient::Orchard { .. }
            ) {
                return Err(WalletError::InvalidAddress(
                    "Mail requires an Orchard recipient".into()
                ));
            }

            planned.push(PlannedPayment {
                recipient,
                amount: tx::DUST,
            });

            payments.push(Payment {
                to: to.to_owned(),
                amount: tx::DUST,
                memo: Some(memo.clone()),
            });
        }

        let notes = self.orchard_notes_now();

        // No transparent or Sapling funding inputs.
        let plan = self.select_shielded_payments(
            &[],
            &[],
            &notes,
            planned,
        )?;

        let mut preview =
            self.make_shielded_preview(
                to,
                plan,
                "shielded",
                false,
            )?;

        if let Some(state) =
            self.previews.get_mut(&preview.id)
        {
            state.preview.recipients =
                payments.clone();
        }

        preview.recipients = payments;

        Ok(preview)
    }

    pub fn mail_discard_preview(
        &mut self,
        id: &str,
    ) {
        self.previews.remove(id);
    }
}


impl Wallet {
    /// Raw external Orchard text memos from the
    /// wallet's current confirmed scan state.
    pub fn mail_raw_memos(
        &self,
    ) -> Result<Vec<(String, u32, u32, String, String)>> {
        use zcash_protocol::memo::{Memo, MemoBytes};

        let Some(state) =
            self.data.sapling.as_ref()
        else {
            return Ok(Vec::new());
        };

        let Some(tip) = state.tip.as_ref()
        else {
            return Ok(Vec::new());
        };

        let mut rows = Vec::new();

        for record in &tip.orchard_notes {
            if record.internal
                || record.height > tip.height
            {
                continue;
            }

            let Ok(bytes) =
                hex::decode(&record.memo)
            else {
                continue;
            };

            let Ok(mb) =
                MemoBytes::from_bytes(&bytes)
            else {
                continue;
            };

            let Ok(Memo::Text(text)) =
                Memo::try_from(mb)
            else {
                continue;
            };

            let text: &str = &text;

            if !text.starts_with("ZMAIL1:") {
                continue;
            }

            let Ok(note) = record.note()
            else {
                continue;
            };

            let address =
                crate::orchard_pool::encode_orchard_only(
                    self.data.network,
                    &note.recipient(),
                );

            rows.push((
                record.txid.clone(),
                record.height,
                tip.height - record.height + 1,
                address,
                text.to_owned(),
            ));
        }

        Ok(rows)
    }
}


// ===================================================
// ZecMail v2 independent encryption vault
// ===================================================

impl Wallet {
    fn mail_v2_vault_path(&self) -> PathBuf {
        let mut name =
            self.path.as_os_str().to_os_string();

        name.push(".zecmail-keys-v2");

        PathBuf::from(name)
    }

    fn mail_v2_owner(
        &self,
        card: &crate::mail_identity::IdentityCard,
    ) -> Result<[u8; 32]> {
        crate::mail_identity::verify_card(card)
            .map_err(WalletError::Internal)?;

        let bytes = hex::decode(
            &card.payload.public_key
        ).map_err(|_| WalletError::Internal(
            "Invalid identity public key".into()
        ))?;

        bytes.try_into().map_err(|_| {
            WalletError::Internal(
                "Invalid identity key length".into()
            )
        })
    }

    pub fn mail_v2_exists(&self) -> Result<bool> {
        self.require_spend(
            "Mail encryption requires an unlocked wallet"
        )?;

        Ok(self.mail_v2_vault_path().try_exists()?)
    }

    pub fn mail_v2_create(
        &self,
        password: &str,
    ) -> Result<crate::mail_keys::EncryptionCard> {
        self.mail_hpke_guard()?;
        self.require_spend(
            "Mail encryption requires an unlocked wallet"
        )?;

        crate::mail_keys::validate_password(password)
            .map_err(WalletError::Internal)?;

        if subtle_eq::ct_eq(
            password.as_bytes(),
            self.passphrase.as_bytes(),
        ) {
            return Err(WalletError::Internal(
                "Use a password different from the wallet password"
                    .into()
            ));
        }

        if self.mail_v2_exists()? {
            return Err(WalletError::Internal(
                "Encryption vault already exists".into()
            ));
        }

        let identity = self.mail_identity_get()?
            .ok_or_else(|| WalletError::Internal(
                "Create a ZecMail identity first".into()
            ))?;

        let owner = self.mail_v2_owner(&identity)?;

        let secret =
            crate::mail_crypto::generate_secret()
                .map_err(WalletError::Internal)?;

        let public =
            crate::mail_crypto::public_key(&secret);

        let signer =
            self.mail_derive_key("identity-signing")?;

        let card =
            crate::mail_keys::create_binding(
                &signer,
                identity,
                &public,
            ).map_err(WalletError::Internal)?;

        crate::mail_keys::store_new(
            &self.mail_v2_vault_path(),
            self.data.network,
            password,
            &owner,
            &secret,
        ).map_err(WalletError::Internal)?;

        Ok(card)
    }

    pub fn mail_v2_get(
        &self,
        password: &str,
    ) -> Result<crate::mail_keys::EncryptionCard> {
        self.mail_hpke_guard()?;
        self.require_spend(
            "Mail encryption requires an unlocked wallet"
        )?;

        let identity = self.mail_identity_get()?
            .ok_or_else(|| WalletError::Internal(
                "ZecMail identity not found".into()
            ))?;

        let owner = self.mail_v2_owner(&identity)?;

        let secret =
            crate::mail_keys::load_secret(
                &self.mail_v2_vault_path(),
                self.data.network,
                password,
                &owner,
            ).map_err(WalletError::Internal)?;

        let public =
            crate::mail_crypto::public_key(&secret);

        let signer =
            self.mail_derive_key("identity-signing")?;

        crate::mail_keys::create_binding(
            &signer,
            identity,
            &public,
        ).map_err(WalletError::Internal)
    }
}


// ===================================================
// ZecMail encrypted outgoing mail archive
// ===================================================

impl Wallet {
    fn mail_outbox_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_os_string();
        name.push(".zecmail-outbox");

        PathBuf::from(name)
    }

    fn mail_outbox_read(
        &self,
    ) -> Result<Vec<crate::mail_outbox::OutboxRecord>> {
        self.require_spend(
            "Outbox requires an unlocked wallet"
        )?;

        let path = self.mail_outbox_path();

        if !path.try_exists()? {
            return Ok(Vec::new());
        }

        let key =
            self.mail_derive_key("outbox-storage")?;

        let password =
            Zeroizing::new(hex::encode(&key[..]));

        let (network, plaintext) =
            storage::read_encrypted(
                &path,
                &password
            )?;

        if network != self.data.network {
            return Err(WalletError::Internal(
                "Outbox network mismatch".into()
            ));
        }

        serde_json::from_slice(&plaintext)
            .map_err(|_| WalletError::Internal(
                "Invalid encrypted outbox".into()
            ))
    }

    fn mail_outbox_write(
        &self,
        records: &[crate::mail_outbox::OutboxRecord],
    ) -> Result<()> {
        let key =
            self.mail_derive_key("outbox-storage")?;

        let password =
            Zeroizing::new(hex::encode(&key[..]));

        let plaintext = Zeroizing::new(
            serde_json::to_vec(records)
                .map_err(|_| WalletError::Internal(
                    "Outbox encoding failed".into()
                ))?
        );

        storage::write_encrypted(
            &self.mail_outbox_path(),
            self.data.network,
            &password,
            &plaintext,
        )
    }

    pub fn mail_outbox_check_capacity(
        &self,
    ) -> Result<()> {
        if self.mail_outbox_read()?.len() >= 500 {
            return Err(WalletError::Internal(
                "Outbox storage limit reached".into()
            ));
        }

        Ok(())
    }

    pub fn mail_outbox_append(
        &self,
        txid: &str,
        message: crate::mail_message::SignedMail,
        amount: u64,
        fee: u64,
        expiry_height: u32,
    ) -> Result<()> {
        crate::mail_message::verify_mail(&message)
            .map_err(WalletError::Internal)?;

        let mut records =
            self.mail_outbox_read()?;

        if records.len() >= 500 {
            return Err(WalletError::Internal(
                "Outbox storage limit reached".into()
            ));
        }

        if records.iter().any(|r| {
            r.txid == txid
                || r.message.payload.id == message.payload.id
        }) {
            return Err(WalletError::Internal(
                "Mail already exists in outbox".into()
            ));
        }

        records.push(
            crate::mail_outbox::OutboxRecord {
                txid: txid.to_owned(),
                message,
                amount,
                fee,
                expiry_height,
                created: now(),
                state: "signed".into(),
            }
        );

        self.mail_outbox_write(&records)
    }

    pub fn mail_outbox_mark(
        &self,
        txid: &str,
        accepted: bool,
    ) -> Result<()> {
        let mut records =
            self.mail_outbox_read()?;

        let record = records.iter_mut()
            .find(|r| r.txid == txid)
            .ok_or_else(|| WalletError::Internal(
                "Outbox transaction not found".into()
            ))?;

        record.state = if accepted {
            "broadcast".into()
        } else {
            "check_history".into()
        };

        self.mail_outbox_write(&records)
    }

    pub fn mail_outbox_list(
        &self,
    ) -> Result<Vec<crate::mail_outbox::OutboxView>> {
        let records =
            self.mail_outbox_read()?;

        let history =
            self.local_history(usize::MAX);

        let tip = self.chain_tip();

        let mut rows = Vec::new();

        for record in records.into_iter().rev() {
            let tx = history.iter()
                .find(|h| h.txid == record.txid);

            let confirmations = tx
                .map(|h| h.confirmations)
                .unwrap_or(0);

            let height =
                tx.and_then(|h| h.height);

            let status = if confirmations > 0 {
                "confirmed"
            } else if tip > record.expiry_height {
                "expiry_check"
            } else if record.state == "broadcast" {
                "pending"
            } else {
                "check_history"
            };

            rows.push(
                crate::mail_outbox::OutboxView {
                    record,
                    confirmations,
                    height,
                    status: status.into(),
                }
            );
        }

        Ok(rows)
    }
}
