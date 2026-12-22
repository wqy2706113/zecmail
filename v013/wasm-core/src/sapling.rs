//! Sapling: ZIP-32 keys, full-node note scanning, witnesses, and Groth16 parameters.
//!
//! Scanning reads whole blocks from the node (`getblock <h> 0`), so there is no
//! light-wallet server and the node never learns which outputs are the wallet's: every
//! block from the wallet's birthday is downloaded, and trial decryption happens here.
//! For every Sapling output in chain order the note commitment is appended to the
//! wallet's copy of the Sapling commitment tree and to every witness the wallet holds;
//! outputs that decrypt with the wallet's external or internal IVK become notes with a
//! fresh witness. Spends are recognized by nullifier.
//!
//! Blocks are fetched in JSON-RPC batches by a prefetch thread while the previous batch
//! is decrypted. Each block's hash is computed from its header (SHA256d of the full
//! header, spec "Block ID") and its previous-block hash must match the block before it,
//! so no `getblockhash` call is needed per block.
//!
//! Reorgs: the state after each of the last `REORG_DEPTH + 1` blocks below the node's tip
//! is kept, with the block hash. If the node's hash at the scanned height differs, the
//! wallet rewinds to the newest checkpoint still on the node's chain (zecnerod refuses
//! reorgs deeper than 20 blocks, spec "Reorg limit"). Blocks deeper than that are final,
//! so a catch-up scan keeps no state for them.

use std::collections::{BTreeMap, VecDeque};
use std::io::Read;

use incrementalmerkletree::frontier::CommitmentTree;
use incrementalmerkletree::witness::IncrementalWitness;
use sapling::keys::{FullViewingKey, OutgoingViewingKey, PreparedIncomingViewingKey};
use sapling::note_encryption::{try_sapling_note_decryption, try_sapling_output_recovery, Zip212Enforcement};
use sapling::zip32::{DiversifiableFullViewingKey, ExtendedSpendingKey};
use sapling::{Node, Note, PaymentAddress, Rseed};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zcash_primitives::merkle_tree::{
    read_commitment_tree, read_incremental_witness, write_commitment_tree, write_incremental_witness,
};
use zcash_primitives::transaction::Transaction;
use zcash_protocol::consensus::{BranchId, NetworkConstants, Parameters};
use zip32::{AccountId, ChildIndex, Scope};

use crate::error::{Result, WalletError};
use crate::orchard_pool::{OrchardNoteRec, OrchardTree, OrchardWitness};
use crate::params::Network;
use crate::viewkey::ViewingKeys;
use orchard::tree::MerkleHashOrchard;

pub const REORG_DEPTH: u32 = 20;

/// Scan progress readable from another thread while `sync`/`rescan` runs (API v2.2).
#[derive(Debug, Default)]
pub struct ScanProgress {
    pub scanned: std::sync::atomic::AtomicU32,
    pub target: std::sync::atomic::AtomicU32,
}
pub type Tree = CommitmentTree<Node, 32>;
pub type Witness = IncrementalWitness<Node, 32>;

// ----------------------------------------------------------------------------- keys

pub struct SaplingKeys {
    pub xsk: ExtendedSpendingKey,
    pub xsk_internal: ExtendedSpendingKey,
    pub dfvk: DiversifiableFullViewingKey,
}

impl SaplingKeys {
    /// ZIP-32 `m_Sapling/32'/coin_type'/0'`.
    pub fn from_seed(network: Network, seed: &[u8]) -> SaplingKeys {
        let coin = network.coin_type();
        let master = ExtendedSpendingKey::master(seed);
        let xsk = ExtendedSpendingKey::from_path(
            &master,
            &[
                ChildIndex::hardened(32),
                ChildIndex::hardened(coin),
                ChildIndex::hardened(u32::from(AccountId::ZERO)),
            ],
        );
        let xsk_internal = xsk.derive_internal();
        let dfvk = xsk.to_diversifiable_full_viewing_key();
        SaplingKeys { xsk, xsk_internal, dfvk }
    }

    pub fn fvk(&self, scope: Scope) -> FullViewingKey {
        match scope {
            Scope::External => self.dfvk.fvk().clone(),
            Scope::Internal => self.dfvk.to_internal_fvk(),
        }
    }

    pub fn ivks(&self) -> [(Scope, PreparedIncomingViewingKey); 2] {
        [
            (Scope::External, PreparedIncomingViewingKey::new(&self.dfvk.to_ivk(Scope::External))),
            (Scope::Internal, PreparedIncomingViewingKey::new(&self.dfvk.to_ivk(Scope::Internal))),
        ]
    }

    pub fn ovk(&self, scope: Scope) -> OutgoingViewingKey {
        self.dfvk.to_ovk(scope)
    }

    /// The external address at the first valid diversifier index >= `j`.
    pub fn address_from(&self, j: u128) -> Result<(u128, PaymentAddress)> {
        let idx = zip32::DiversifierIndex::try_from(j).map_err(|_| WalletError::Internal("diversifier index".into()))?;
        let (i, a) = self
            .dfvk
            .find_address(idx)
            .ok_or_else(|| WalletError::Internal("no diversifier found".into()))?;
        Ok((u128::from(i), a))
    }

    pub fn change_address(&self) -> PaymentAddress {
        self.dfvk.change_address().1
    }
}

pub fn encode_address(network: Network, a: &PaymentAddress) -> String {
    use zcash_address::ToAddress;
    zcash_address::ZcashAddress::from_sapling(network.params().network_type(), a.to_bytes()).encode()
}

/// Parses a Sapling payment address for `network` (HRP from the vendored constants:
/// `ntestsapling` on Testnet, `nregtestsapling` on Regtest).
pub fn decode_address(network: Network, s: &str) -> Option<PaymentAddress> {
    let data = s.trim();
    let hrp = network.params().hrp_sapling_payment_address();
    let (h, bytes) = bech32::decode(data).ok()?;
    if h.as_str() != hrp || bytes.len() != 43 {
        return None;
    }
    let arr: [u8; 43] = bytes.try_into().ok()?;
    PaymentAddress::from_bytes(&arr)
}

// ----------------------------------------------------------------------------- state

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct NoteRec {
    pub txid: String,
    pub output_index: u32,
    pub height: u32,
    pub value: u64,
    pub internal: bool,
    /// `PaymentAddress::to_bytes`, hex.
    pub recipient: String,
    /// 1 byte (ZIP-212 flag: 2 = AfterZip212) + 32 bytes rseed, hex.
    pub rseed: String,
    pub nullifier: String,
    pub memo: String,
    /// Serialized incremental witness, hex.
    pub witness: String,
    pub spent_in: Option<String>,
    pub spent_height: Option<u32>,
}

impl NoteRec {
    pub fn note(&self) -> Result<Note> {
        let rb = hex::decode(&self.recipient).map_err(|_| corrupt("recipient"))?;
        let ra: [u8; 43] = rb.try_into().map_err(|_| corrupt("recipient"))?;
        let recipient = PaymentAddress::from_bytes(&ra).ok_or_else(|| corrupt("recipient"))?;
        let rs = hex::decode(&self.rseed).map_err(|_| corrupt("rseed"))?;
        if rs.len() != 33 {
            return Err(corrupt("rseed"));
        }
        let mut r = [0u8; 32];
        r.copy_from_slice(&rs[1..]);
        let rseed = match rs[0] {
            2 => Rseed::AfterZip212(r),
            1 => Rseed::BeforeZip212(
                Option::from(jubjub::Fr::from_bytes(&r)).ok_or_else(|| corrupt("rseed"))?,
            ),
            _ => return Err(corrupt("rseed")),
        };
        Ok(Note::from_parts(recipient, sapling::value::NoteValue::from_raw(self.value), rseed))
    }

    pub fn witness(&self) -> Result<Witness> {
        let b = hex::decode(&self.witness).map_err(|_| corrupt("witness"))?;
        read_incremental_witness::<Node, _, 32>(&b[..]).map_err(|_| corrupt("witness"))
    }
}

fn corrupt(what: &str) -> WalletError {
    WalletError::CorruptWalletFile(format!("sapling note {what}"))
}

fn rseed_hex(r: &Rseed) -> String {
    let mut v = Vec::with_capacity(33);
    match r {
        Rseed::AfterZip212(b) => {
            v.push(2);
            v.extend_from_slice(b);
        }
        Rseed::BeforeZip212(fr) => {
            v.push(1);
            v.extend_from_slice(&fr.to_bytes());
        }
    }
    hex::encode(v)
}

fn tree_hex(t: &Tree) -> String {
    let mut v = vec![];
    write_commitment_tree(t, &mut v).expect("vec write");
    hex::encode(v)
}

fn tree_from_hex(s: &str) -> Result<Tree> {
    let b = hex::decode(s).map_err(|_| corrupt("tree"))?;
    read_commitment_tree::<Node, _, 32>(&b[..]).map_err(|_| corrupt("tree"))
}

fn witness_hex(w: &Witness) -> String {
    let mut v = vec![];
    write_incremental_witness(w, &mut v).expect("vec write");
    hex::encode(v)
}

/// The scan cursor: everything the wallet knows after block `height`, for both shielded
/// pools, so a reorg rewinds Sapling and Orchard together.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ScanPoint {
    pub height: u32,
    pub block_hash: String,
    pub tree: String,
    pub notes: Vec<NoteRec>,
    /// Orchard note commitment tree after this block, hex (wallet file v2). Empty in points
    /// written by v0.2.x, which are never scanned from: opening such a file restarts the scan.
    #[serde(default)]
    pub orchard_tree: String,
    #[serde(default)]
    pub orchard_notes: Vec<OrchardNoteRec>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SaplingState {
    pub birthday: u32,
    pub next_diversifier: u128,
    /// Diversifier index of the most recently handed-out address (None: the default one).
    #[serde(default)]
    pub current_diversifier: Option<u128>,
    /// None until the first scan.
    pub tip: Option<ScanPoint>,
    /// States after the previous blocks, newest last, at most REORG_DEPTH + 1.
    pub history: VecDeque<ScanPoint>,
    /// Transactions that received or spent this wallet's notes, by txid (for history
    /// without asking the node about them).
    #[serde(default)]
    pub txs: BTreeMap<String, TxInfo>,
    /// Hash of every block in which the scan found a note of this wallet, by height (API
    /// v4.2): the exchange cursors name the block a deposit is in. Rewound with the scan.
    #[serde(default)]
    pub note_blocks: BTreeMap<u32, String>,
}

impl SaplingState {
    pub fn new(birthday: u32) -> SaplingState {
        SaplingState {
            birthday: birthday.max(1),
            next_diversifier: 0,
            current_diversifier: None,
            tip: None,
            history: VecDeque::new(),
            txs: BTreeMap::new(),
            note_blocks: BTreeMap::new(),
        }
    }

    pub fn notes(&self) -> &[NoteRec] {
        self.tip.as_ref().map(|t| &t.notes[..]).unwrap_or(&[])
    }

    pub fn orchard_notes(&self) -> &[OrchardNoteRec] {
        self.tip.as_ref().map(|t| &t.orchard_notes[..]).unwrap_or(&[])
    }

    /// Orchard anchor (tree root) at the scanned tip.
    pub fn orchard_anchor(&self) -> Result<orchard::Anchor> {
        let t = self.tip.as_ref().ok_or_else(|| WalletError::Internal("not scanned".into()))?;
        Ok(orchard::Anchor::from(crate::orchard_pool::tree_from_hex(&t.orchard_tree)?.root()))
    }

    pub fn scanned_height(&self) -> Option<u32> {
        self.tip.as_ref().map(|t| t.height)
    }

    /// Anchor (tree root) at the scanned tip.
    pub fn anchor(&self) -> Result<sapling::Anchor> {
        let t = self.tip.as_ref().ok_or_else(|| WalletError::Internal("not scanned".into()))?;
        Ok(sapling::Anchor::from(tree_from_hex(&t.tree)?.root()))
    }
}

/// A transaction as the wallet's history needs it. Built from the raw transaction, so a
/// scanned block and a `getrawtransaction` answer give the same record.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TxInfo {
    pub txid: String,
    /// None while unmined.
    pub height: Option<u32>,
    /// Block time, unix seconds.
    pub time: Option<i64>,
    pub coinbase: bool,
    /// Transparent inputs as (previous txid, output index).
    pub inputs: Vec<(String, u32)>,
    /// Transparent outputs by index: value and address (P2PKH/P2SH only).
    pub outputs: Vec<(u64, Option<String>)>,
    pub sapling_spends: u32,
    /// Sapling value balance (positive: value leaving the Sapling pool).
    pub sapling_value_balance: i64,
    /// Sapling and Orchard outputs to others, recovered with the wallet's outgoing viewing keys.
    pub sent_to: Vec<(String, u64)>,
    /// The text memos of the `sent_to` outputs that have one (API v4.8). Transactions on file
    /// from before have none until a rescan.
    #[serde(default)]
    pub sent_memos: Vec<String>,
    /// Orchard actions (each may hold a real or a dummy spend). Wallet file v2.
    #[serde(default)]
    pub orchard_actions: u32,
    /// Orchard value balance (positive: value leaving the Orchard pool). Wallet file v2.
    #[serde(default)]
    pub orchard_value_balance: i64,
}

/// The transparent address a standard output script pays, if it is P2PKH or P2SH.
pub fn script_address(network: Network, script: &[u8]) -> Option<String> {
    let p = network.params();
    let (prefix, hash) = match script {
        [0x76, 0xa9, 0x14, h @ .., 0x88, 0xac] if h.len() == 20 => (p.b58_pubkey_address_prefix(), h),
        [0xa9, 0x14, h @ .., 0x87] if h.len() == 20 => (p.b58_script_address_prefix(), h),
        _ => return None,
    };
    let mut v = prefix.to_vec();
    v.extend_from_slice(hash);
    Some(bs58::encode(v).with_check().into_string())
}

/// Builds the history record of `tx`. `dfvk` and `ofvk` recover the recipients of our own
/// shielded sends (outputs to our own addresses are left out).
pub fn tx_info(
    network: Network,
    tx: &Transaction,
    height: Option<u32>,
    time: Option<i64>,
    dfvk: &DiversifiableFullViewingKey,
    ofvk: &orchard::keys::FullViewingKey,
) -> TxInfo {
    tx_info_view(
        network,
        tx,
        height,
        time,
        &ViewingKeys::full(dfvk.clone(), ofvk.clone()),
    )
}

/// As [`tx_info`], with whatever viewing keys the wallet has (API v4.2): outgoing payments
/// are recovered only with full viewing keys.
pub fn tx_info_view(
    network: Network,
    tx: &Transaction,
    height: Option<u32>,
    time: Option<i64>,
    keys: &ViewingKeys,
) -> TxInfo {
    let (mut inputs, mut outputs, mut coinbase) = (vec![], vec![], false);
    if let Some(b) = tx.transparent_bundle() {
        coinbase = b.is_coinbase();
        if !coinbase {
            for i in &b.vin {
                let mut h = *i.prevout().hash();
                h.reverse();
                inputs.push((hex::encode(h), i.prevout().n()));
            }
        }
        for o in &b.vout {
            outputs.push((o.value().into_u64(), script_address(network, &o.script_pubkey().0 .0)));
        }
    }
    let (mut sapling_spends, mut sapling_value_balance, mut sent_to) = (0, 0, vec![]);
    let mut sent_memos = vec![];
    if let Some(b) = tx.sapling_bundle() {
        sapling_spends = b.shielded_spends().len() as u32;
        sapling_value_balance = i64::from(*b.value_balance());
        if let Some(ovk) = keys.sapling_ovk(Scope::External) {
            for (addr, v, memo) in recover_outputs(tx, &ovk).into_iter().flatten() {
                if v == 0 || keys.sapling_index_of(&addr).is_some() {
                    continue;
                }
                sent_to.push((encode_address(network, &addr), v));
                sent_memos.extend(memo_text(&hex::encode(memo)).filter(|m| !m.is_empty()));
            }
        }
    }
    let (mut orchard_actions, mut orchard_value_balance) = (0, 0);
    if let Some(b) = tx.orchard_bundle() {
        orchard_actions = b.actions().len() as u32;
        orchard_value_balance = i64::from(*b.value_balance());
        let ovks = keys.orchard_ovks();
        for (addr, v, memo) in crate::orchard_pool::recover_outputs(b, &ovks).into_iter().flatten() {
            if v == 0 || keys.orchard_index_of(&addr).is_some() {
                continue;
            }
            sent_to.push((crate::orchard_pool::encode_orchard_only(network, &addr), v));
            sent_memos.extend(memo_text(&hex::encode(memo)).filter(|m| !m.is_empty()));
        }
    }
    TxInfo {
        txid: tx.txid().to_string(),
        height,
        time,
        coinbase,
        inputs,
        outputs,
        sapling_spends,
        sapling_value_balance,
        sent_to,
        sent_memos,
        orchard_actions,
        orchard_value_balance,
    }
}

/// Outcome of a scan.
#[derive(Debug, Default)]
pub struct ScanReport {
    pub scanned_to: u32,
    pub rewound_from: Option<u32>,
    pub new_notes: u32,
    /// The scan reached the tip it was given.
    pub done: bool,
}

/// What the wallet reads from a block header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockHeader {
    /// Display (byte-reversed) hex, as zecnerod prints it.
    pub hash: String,
    pub prev_hash: String,
    pub time: u32,
}

/// Minimal Zecnero block parser: 140-byte header, the Equihash solution field (empty in
/// Zecnero: a single 0x00 compact size, spec "Header"), then the transactions. The block
/// hash is SHA256d of the header including the solution field (spec "Block ID").
pub fn parse_block(raw: &[u8]) -> Result<(BlockHeader, Vec<Transaction>)> {
    let mut r = raw;
    let mut hdr = [0u8; 140];
    r.read_exact(&mut hdr).map_err(|_| WalletError::Internal("short block".into()))?;

    if raw.len() > 2_000_000 || raw.get(140) != Some(&0) {
        return Err(WalletError::Internal("invalid block size or solution".into()));
    }
    let sol = read_compact(&mut r)?;
    let mut skip = vec![0u8; sol as usize];
    r.read_exact(&mut skip).map_err(|_| WalletError::Internal("short block".into()))?;
    let header_len = raw.len() - r.len();
    let mut hash: [u8; 32] = Sha256::digest(Sha256::digest(&raw[..header_len])).into();
    hash.reverse();
    let mut prev = [0u8; 32];
    prev.copy_from_slice(&hdr[4..36]);
    prev.reverse();
    let time = u32::from_le_bytes(hdr[100..104].try_into().expect("4 bytes"));
    let n = read_compact(&mut r)?;
    let mut txs = Vec::with_capacity(n.min(10_000) as usize);
    for _ in 0..n {
        txs.push(Transaction::read(&mut r, BranchId::Nu6).map_err(|e| WalletError::Internal(format!("tx parse: {e}")))?);
    }
    if !r.is_empty() {
        return Err(WalletError::Internal("trailing bytes in block".into()));
    }
    Ok((BlockHeader { hash: hex::encode(hash), prev_hash: hex::encode(prev), time }, txs))
}

/// The transactions of a raw block.
pub fn parse_block_txs(raw: &[u8]) -> Result<Vec<Transaction>> {
    parse_block(raw).map(|(_, t)| t)
}

fn read_compact(r: &mut &[u8]) -> Result<u64> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b).map_err(|_| WalletError::Internal("short block".into()))?;
    Ok(match b[0] {
        0xfd => {
            let mut x = [0u8; 2];
            r.read_exact(&mut x).map_err(|_| WalletError::Internal("short block".into()))?;
            u16::from_le_bytes(x) as u64
        }
        0xfe => {
            let mut x = [0u8; 4];
            r.read_exact(&mut x).map_err(|_| WalletError::Internal("short block".into()))?;
            u32::from_le_bytes(x) as u64
        }
        0xff => {
            let mut x = [0u8; 8];
            r.read_exact(&mut x).map_err(|_| WalletError::Internal("short block".into()))?;
            u64::from_le_bytes(x)
        }
        v => v as u64,
    })
}


/// Initialize at birthday - 1. The caller supplies the node's tree and block hash.
pub fn web_init(birthday:u32, hash:&str, v:&serde_json::Value) -> Result<SaplingState> {
    let h = birthday.checked_sub(1).ok_or_else(|| corrupt("birthday"))?;
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        || !v.is_object() || v.get("height").is_some_and(|n| n.as_u64() != Some(h as u64))
        || v.get("hash").is_some_and(|s| s.as_str() != Some(hash)) {
        return Err(corrupt("tree checkpoint"));
    }
    let state = v
        .pointer("/sapling/commitments/finalState")
        .and_then(|s| s.as_str())
        .unwrap_or("000000");
    let tree = tree_from_hex(state)?;
    // Cross-check the root the node reports.
    if let Some(root) = v.pointer("/sapling/commitments/finalRoot").and_then(|s| s.as_str()) {
        let mut ours = [0u8; 32];
        ours.copy_from_slice(&tree.root().to_bytes());
        ours.reverse();
        if hex::encode(ours) != root {
            return Err(WalletError::Internal(format!("tree root mismatch at {h}: node {root}")));
        }
    }
    // Orchard: zecnerod leaves `finalState` out while the tree is empty.
    let ostate = v.pointer("/orchard/commitments/finalState").and_then(|s| s.as_str()).unwrap_or("000000");
    let otree = crate::orchard_pool::tree_from_hex(ostate)?;
    if let Some(root) = v.pointer("/orchard/commitments/finalRoot").and_then(|s| s.as_str()) {
        if crate::orchard_pool::root_rpc_hex(&otree) != root {
            return Err(WalletError::Internal(format!("Orchard tree root mismatch at {h}: node {root}")));
        }
    }

    let mut state = SaplingState::new(birthday);
    state.tip = Some(ScanPoint {
        height: h, block_hash: hash.to_string(), tree: tree_hex(&tree), notes: vec![],
        orchard_tree: crate::orchard_pool::tree_hex(&otree), orchard_notes: vec![],
    });
    Ok(state)
}
use ring::digest::{digest, SHA256};
fn merkle_root(mut layer: Vec<[u8; 32]>) -> Option<[u8; 32]> {
    while layer.len() > 1 {
        let n = layer.len();
        for i in (0..n).step_by(2) {
            let left = layer[i];
            let right = layer[(i + 1).min(n - 1)];
            if i + 1 < n && left == right {
                return None;
            }
            let mut pair = [0; 64];
            pair[..32].copy_from_slice(&left);
            pair[32..].copy_from_slice(&right);
            layer[i / 2].copy_from_slice(digest(&SHA256, digest(&SHA256, &pair).as_ref()).as_ref());
        }
        layer.truncate(n.div_ceil(2));
    }
    layer.pop()
}


/// Check the block parent and transaction root, then commit the complete scan.
pub fn web_apply(state: &mut SaplingState, keys: &ViewingKeys, raw: &[u8]) -> Result<()> {
    let cur = state.tip.as_ref().ok_or_else(|| corrupt("missing checkpoint"))?;
    let h = cur.height.checked_add(1).ok_or_else(|| corrupt("height"))?;
    let (hdr, txs) = parse_block(raw)?;
    if hdr.prev_hash != cur.block_hash {
        return Err(WalletError::NotSynced("parent block mismatch; rewind before resuming".into()));
    }
    if merkle_root(txs.iter().map(|tx| tx.txid().into()).collect()).as_ref().map(|x| x.as_slice()) != raw.get(36..68) {
        return Err(corrupt("transaction root"));
    }
    let cur = cur.clone();
    let ivks = keys.sapling_ivks();
    let nks = [
        (Scope::External, keys.sapling_nk(Scope::External)),
        (Scope::Internal, keys.sapling_nk(Scope::Internal)),
    ];
    let oivks = keys.orchard_ivks();
    let mut scan = Scanning {
        tree: tree_from_hex(&cur.tree)?,
        witnesses: cur.notes.iter().map(|n| if n.spent_in.is_none() { n.witness().ok() } else { None }).collect(),
        notes: cur.notes,
        otree: crate::orchard_pool::tree_from_hex(&cur.orchard_tree)?,
        owitnesses: cur
            .orchard_notes
            .iter()
            .map(|n| if n.spent_in.is_none() { n.witness().map(Some) } else { Ok(None) })
            .collect::<Result<Vec<_>>>()?,
        onotes: cur.orchard_notes,
        new_txs: vec![],
        new_blocks: vec![],
        last: (cur.height, cur.block_hash),
        committed: cur.height,
    };


    scan.block(Network::Mainnet, keys, &ivks, &nks, &oivks, h, &hdr, &txs, &mut ScanReport::default())?;
    scan.commit(state);
    Ok(())
}
/// Scan state between checkpoints.
struct Scanning {
    tree: Tree,
    notes: Vec<NoteRec>,
    witnesses: Vec<Option<Witness>>,
    otree: OrchardTree,
    onotes: Vec<OrchardNoteRec>,
    owitnesses: Vec<Option<OrchardWitness>>,
    new_txs: Vec<TxInfo>,
    /// (height, hash) of blocks that brought new notes since the last commit.
    new_blocks: Vec<(u32, String)>,
    /// Height and hash of the last block processed.
    last: (u32, String),
    /// Height of the last block written into the state.
    committed: u32,
}

impl Scanning {
    #[allow(clippy::too_many_arguments)]
    fn block(
        &mut self,
        network: Network,
        keys: &ViewingKeys,
        ivks: &[(Scope, PreparedIncomingViewingKey)],
        nks: &[(Scope, Option<sapling::keys::NullifierDerivingKey>); 2],
        oivks: &[(orchard::keys::Scope, orchard::keys::IncomingViewingKey)],
        h: u32,
        hdr: &BlockHeader,
        txs: &[Transaction],
        report: &mut ScanReport,
    ) -> Result<()> {
        let notes_before = report.new_notes;
        for tx in txs {
            let mut ours = false;
            let mut txid = None;
            if let Some(bundle) = tx.orchard_bundle() {
                ours |= self.orchard_bundle(tx, bundle, keys, oivks, h, &mut txid, report)?;
            }
            let Some(bundle) = tx.sapling_bundle() else {
                if ours {
                    self.new_txs.push(tx_info_view(
                        network,
                        tx,
                        Some(h),
                        Some(i64::from(hdr.time)),
                        keys,
                    ));
                }
                continue;
            };
            for sp in bundle.shielded_spends() {
                let nf = hex::encode(sp.nullifier().0);
                for (i, n) in self.notes.iter_mut().enumerate() {
                    if n.nullifier == nf && n.spent_in.is_none() {
                        n.spent_in = Some(txid.get_or_insert_with(|| tx.txid().to_string()).clone());
                        n.spent_height = Some(h);
                        self.witnesses[i] = None;
                        ours = true;
                    }
                }
            }
            for (oi, out) in bundle.shielded_outputs().iter().enumerate() {
                let node = Node::from_cmu(out.cmu());
                self.tree.append(node).map_err(|_| WalletError::Internal("tree full".into()))?;
                for w in self.witnesses.iter_mut().flatten() {
                    w.append(node).map_err(|_| WalletError::Internal("witness full".into()))?;
                }
                for (scope, ivk) in ivks {
                    if let Some((note, _addr, memo)) = try_sapling_note_decryption(ivk, out, Zip212Enforcement::On) {
                        let w = Witness::from_tree(self.tree.clone()).ok_or_else(|| WalletError::Internal("witness".into()))?;
                        let pos = u64::from(w.witnessed_position());
                        let nk = &nks.iter().find(|(s, _)| s == scope).expect("both scopes").1;
                        // Without a full viewing key the nullifier is unknown (and spends unseen).
                        let nf = nk
                            .as_ref()
                            .map(|nk| hex::encode(note.nf(nk, pos).0))
                            .unwrap_or_default();
                        self.notes.push(NoteRec {
                            txid: txid.get_or_insert_with(|| tx.txid().to_string()).clone(),
                            output_index: oi as u32,
                            height: h,
                            value: note.value().inner(),
                            internal: *scope == Scope::Internal,
                            recipient: hex::encode(note.recipient().to_bytes()),
                            rseed: rseed_hex(note.rseed()),
                            nullifier: nf,
                            memo: hex::encode(memo),
                            witness: String::new(),
                            spent_in: None,
                            spent_height: None,
                        });
                        self.witnesses.push(Some(w));
                        report.new_notes += 1;
                        ours = true;
                        break;
                    }
                }
            }
            if ours {
                self.new_txs.push(tx_info_view(
                    network,
                    tx,
                    Some(h),
                    Some(i64::from(hdr.time)),
                    keys,
                ));
            }
        }
        if report.new_notes != notes_before {
            self.new_blocks.push((h, hdr.hash.clone()));
        }
        self.last = (h, hdr.hash.clone());
        Ok(())
    }

    /// One Orchard bundle: spends of our notes by nullifier, every commitment into the tree
    /// and the witnesses, and trial decryption with the external and internal IVKs.
    #[allow(clippy::too_many_arguments)]
    fn orchard_bundle<A: orchard::bundle::Authorization, V>(
        &mut self,
        tx: &Transaction,
        bundle: &orchard::Bundle<A, V>,
        keys: &ViewingKeys,
        oivks: &[(orchard::keys::Scope, orchard::keys::IncomingViewingKey)],
        h: u32,
        txid: &mut Option<String>,
        report: &mut ScanReport,
    ) -> Result<bool> {
        let mut ours = false;
        for action in bundle.actions() {
            let nf = hex::encode(action.nullifier().to_bytes());
            for (i, n) in self.onotes.iter_mut().enumerate() {
                if n.nullifier == nf && n.spent_in.is_none() {
                    n.spent_in = Some(txid.get_or_insert_with(|| tx.txid().to_string()).clone());
                    n.spent_height = Some(h);
                    self.owitnesses[i] = None;
                    ours = true;
                }
            }
        }
        if oivks.is_empty() {
            for action in bundle.actions() {
                let leaf = MerkleHashOrchard::from_cmx(action.cmx());
                self.otree
                    .append(leaf)
                    .map_err(|_| WalletError::Internal("orchard tree full".into()))?;
                for w in self.owitnesses.iter_mut().flatten() {
                    w.append(leaf)
                        .map_err(|_| WalletError::Internal("orchard witness full".into()))?;
                }
            }
            return Ok(ours);
        }
        let ivk_list: Vec<orchard::keys::IncomingViewingKey> =
            oivks.iter().map(|(_, k)| k.clone()).collect();
        let mut found: BTreeMap<usize, (orchard::Note, orchard::Address, [u8; 512])> = bundle
            .decrypt_outputs_with_keys(&ivk_list)
            .into_iter()
            .map(|(i, _, n, a, m)| (i, (n, a, m)))
            .collect();
        for (ai, action) in bundle.actions().iter().enumerate() {
            let leaf = MerkleHashOrchard::from_cmx(action.cmx());
            self.otree.append(leaf).map_err(|_| WalletError::Internal("orchard tree full".into()))?;
            for w in self.owitnesses.iter_mut().flatten() {
                w.append(leaf).map_err(|_| WalletError::Internal("orchard witness full".into()))?;
            }
            let Some((note, addr, memo)) = found.remove(&ai) else { continue };
            // The note must commit to exactly this action's cmx, or its witness would be wrong.
            if orchard::note::ExtractedNoteCommitment::from(note.commitment()) != *action.cmx() {
                continue;
            }
            let Some((_, scope)) = keys.orchard_index_of(&addr) else {
                continue;
            };
            let w = OrchardWitness::from_tree(self.otree.clone())
                .ok_or_else(|| WalletError::Internal("orchard witness".into()))?;
            let fvk = keys.orchard_fvk();
            let nf = fvk.map(|f| note.nullifier(f).to_bytes()).unwrap_or([0; 32]);
            let t = txid.get_or_insert_with(|| tx.txid().to_string()).clone();
            let mut rec = OrchardNoteRec::new(
                t,
                ai as u32,
                h,
                &note,
                scope == orchard::keys::Scope::Internal,
                nf,
                &memo,
            );
            if fvk.is_none() {
                // Without a full viewing key the nullifier is unknown (and spends unseen).
                rec.nullifier = String::new();
            }
            self.onotes.push(rec);
            self.owitnesses.push(Some(w));
            report.new_notes += 1;
            ours = true;
        }
        Ok(ours)
    }

    /// Writes the scan position into `state` as its new tip.
    fn commit(&mut self, state: &mut SaplingState) {
        for (n, w) in self.notes.iter_mut().zip(&self.witnesses) {
            if let Some(w) = w {
                n.witness = witness_hex(w);
            }
        }
        for (n, w) in self.onotes.iter_mut().zip(&self.owitnesses) {
            if let Some(w) = w {
                n.witness = crate::orchard_pool::witness_hex(w);
            }
        }
        let point = ScanPoint {
            height: self.last.0,
            block_hash: self.last.1.clone(),
            tree: tree_hex(&self.tree),
            notes: self.notes.clone(),
            orchard_tree: crate::orchard_pool::tree_hex(&self.otree),
            orchard_notes: self.onotes.clone(),
        };
        if let Some(old) = state.tip.replace(point) {
            state.history.push_back(old);
            while state.history.len() > REORG_DEPTH as usize + 1 {
                state.history.pop_front();
            }
        }
        for t in self.new_txs.drain(..) {
            state.txs.insert(t.txid.clone(), t);
        }
        for (h, hash) in self.new_blocks.drain(..) {
            state.note_blocks.insert(h, hash);
        }
        self.committed = self.last.0;
    }
}

/// Decodes a 512-byte memo into text if it is a text memo, without control characters
/// ([`crate::display_text`]): its sender chooses every byte.
pub fn memo_text(memo_hex: &str) -> Option<String> {
    let b = hex::decode(memo_hex).ok()?;
    let mb = zcash_protocol::memo::MemoBytes::from_bytes(&b).ok()?;
    match zcash_protocol::memo::Memo::try_from(mb).ok()? {
        zcash_protocol::memo::Memo::Text(t) => Some(crate::display_text(&t)),
        _ => None,
    }
}

/// Recovers `(recipient, value, memo)` of every Sapling output of `tx` with `ovk`.
pub fn recover_outputs(tx: &Transaction, ovk: &OutgoingViewingKey) -> Vec<Option<(PaymentAddress, u64, [u8; 512])>> {
    let Some(b) = tx.sapling_bundle() else { return vec![] };
    b.shielded_outputs()
        .iter()
        .map(|o| try_sapling_output_recovery(ovk, o, Zip212Enforcement::On).map(|(n, a, m)| (a, n.value().inner(), m)))
        .collect()
}

