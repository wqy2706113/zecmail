//! Read-only scanner for one known, confirmed Orchard treasury input.
//! The caller supplies a locally synced mainnet cursor. Recheck that cursor,
//! the wallet's Orchard root and the exact payment policy before authorizing.
//! No RPC method receives an address, key, nullifier, memo or target txid.
use orchard::{
    keys::FullViewingKey,
    note::ExtractedNoteCommitment,
    tree::{MerkleHashOrchard, MerklePath},
    Note,
};
use ring::digest::{digest, SHA256};
use serde_json::{json, Value};
use std::{sync::Mutex, time::Instant};
use zecnero_wallet::{
    orchard_pool::{self, OrchardTree, OrchardWitness},
    params::{branch_id_for, REGTEST_GENESIS_HASH, TX_VERSION},
    rpc::{Rpc, RpcConfig},
    sapling::parse_block,
    shield::{zip317_fee, Shape, MAX_TX_BYTES},
    Network, COINBASE_MATURITY,
};

type R<T> = Result<T, String>;
const NET: Network = Network::Mainnet;
const INVALID: &str = "Invalid treasury block or Orchard state";
const REORG: &str = "Mainnet tip changed. Sync again before preparing the treasury spend";
const UNAVAILABLE: &str = "Could not read the required treasury history";
const MISSING: &str = "No unique spendable treasury note at that transaction and height";
const BATCH: u32 = 16;

fn check(ok: bool, error: &str) -> R<()> {
    if ok {
        Ok(())
    } else {
        Err(error.into())
    }
}
fn span(tip: u32, height: u32) -> R<u32> {
    check(height > 0 && height <= tip && tip < u32::MAX, INVALID)?;
    let n = tip - height + 1;
    check(n >= 21, "Treasury inputs require 21 confirmations")?;
    Ok(n)
}

fn verify_tip(rpc: &Rpc, tip: u32, tip_hash: &str) -> R<()> {
    let info = rpc.blockchain_info().map_err(|_| UNAVAILABLE)?;
    check(
        info["chain"].as_str() == Some(NET.node_chain_name())
            && info["blocks"].as_u64() == Some(u64::from(tip))
            && info["bestblockhash"]
                .as_str()
                .is_none_or(|h| h.eq_ignore_ascii_case(tip_hash))
            && rpc
                .block_hash(tip)
                .map_err(|_| UNAVAILABLE)?
                .eq_ignore_ascii_case(tip_hash),
        REORG,
    )
}

// Accept only the wallet's canonical, bounded frontier representation.
// Validate the length and optional-node tags before calling the tree decoder.
fn frontier(state: &str) -> R<OrchardTree> {
    check(state.len() <= 2200, INVALID)?;
    let raw = hex::decode(state).map_err(|_| INVALID)?;
    let mut input = raw.as_slice();
    let node = |s: &mut &[u8]| -> R<bool> {
        let present = match s.first() {
            Some(0) => false,
            Some(1) => true,
            _ => return Err(INVALID.into()),
        };
        *s = s.get(if present { 33.. } else { 1.. }).ok_or(INVALID)?;
        Ok(present)
    };
    let left = node(&mut input)?;
    let right = node(&mut input)?;
    let (&depth, rest) = input.split_first().ok_or(INVALID)?;
    check(depth <= 31 && (left || (!right && depth == 0)), INVALID)?;
    input = rest;
    for _ in 0..depth {
        node(&mut input)?;
    }
    check(input.is_empty(), INVALID)?;
    let tree = orchard_pool::tree_from_hex(state).map_err(|_| INVALID)?;
    check(
        orchard_pool::tree_hex(&tree).eq_ignore_ascii_case(state),
        INVALID,
    )?;
    Ok(tree)
}

fn read_tree(v: &Value, h: u32, hash: &str) -> R<OrchardTree> {
    check(
        v["height"].as_u64() == Some(u64::from(h))
            && v["hash"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(hash)),
        REORG,
    )?;
    let c = &v["orchard"]["commitments"];
    let state = match &c["finalState"] {
        Value::Null => "000000",
        Value::String(s) => s.as_str(),
        _ => return Err(INVALID.into()),
    };
    let tree = frontier(state)?;
    if !(tree.size() == 0 && c["finalRoot"].is_null()) {
        check(
            c["finalRoot"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(&orchard_pool::root_rpc_hex(&tree))),
            INVALID,
        )?;
    }
    Ok(tree)
}
fn tree_at(rpc: &Rpc, h: u32, hash: &str) -> R<OrchardTree> {
    if h == 0 {
        return Ok(OrchardTree::empty());
    }
    let value = rpc
        .call("z_gettreestate", json!([h.to_string()]))
        .map_err(|_| UNAVAILABLE)?;
    read_tree(&value, h, hash)
}

// Txids are in internal byte order here. Reject a repeated actual pair,
// while duplicating the last odd leaf as required by the header Merkle tree.
fn merkle(mut layer: Vec<[u8; 32]>) -> R<[u8; 32]> {
    while layer.len() > 1 {
        let n = layer.len();
        for i in (0..n).step_by(2) {
            let left = layer[i];
            let right = layer[(i + 1).min(n - 1)];
            check(i + 1 == n || left != right, INVALID)?;
            let mut pair = [0; 64];
            pair[..32].copy_from_slice(&left);
            pair[32..].copy_from_slice(&right);
            layer[i / 2].copy_from_slice(digest(&SHA256, digest(&SHA256, &pair).as_ref()).as_ref());
        }
        layer.truncate(n.div_ceil(2));
    }
    layer.pop().ok_or_else(|| INVALID.into())
}

struct Found {
    note: Note,
    nf: [u8; 32],
    witness: OrchardWitness,
}

// One bounded, memory-only checkpoint. Keep only public tree nodes and a
// non-reversible lookup fingerprint. Re-decrypt the originating transaction
// on every call. A previous scan is reusable only if the funding block, note,
// frontier and independently anchored chain still match. No partial scan is
// trusted after interrupted network reads.
#[derive(Clone)]
struct Checkpoint {
    at: Instant,
    fingerprint: [u8; 32],
    height: u32,
    hash: String,
    witness: OrchardWitness,
    tree: OrchardTree,
}
static CHECKPOINT: Mutex<Option<Checkpoint>> = Mutex::new(None);

fn fingerprint(f: &Found, block: &str, tree: &OrchardTree) -> [u8; 32] {
    let mut hash = ring::digest::Context::new(&SHA256);
    hash.update(b"ZecMail/treasury/history/v1");
    hash.update(block.as_bytes());
    hash.update(&tree.root().to_bytes());
    hash.update(&tree.size().to_le_bytes());
    hash.update(&f.nf);
    let mut out = [0; 32];
    out.copy_from_slice(hash.finish().as_ref());
    out
}

fn cached(tag: [u8; 32], tip: u32) -> Option<Checkpoint> {
    let mut entry = CHECKPOINT.lock().ok()?;
    if entry
        .as_ref()
        .is_some_and(|c| c.at.elapsed().as_secs() > 900)
    {
        entry.take();
    }
    entry
        .as_ref()
        .filter(|c| c.fingerprint == tag && c.height <= tip)
        .cloned()
}
struct Scanner<'a> {
    fvk: &'a FullViewingKey,
    tree: OrchardTree,
    found: Option<Found>,
    fee: u64,
}
impl Scanner<'_> {
    fn check_nullifier(&self, nf: [u8; 32]) -> R<()> {
        check(
            !self.found.as_ref().is_some_and(|f| f.nf == nf),
            "Treasury input has already been spent",
        )
    }
    fn bundle<A: orchard::bundle::Authorization, V>(
        &mut self,
        b: &orchard::Bundle<A, V>,
        target: bool,
    ) -> R<()> {
        // Trial-decrypt exactly one transaction, locally. A single txid is
        // ambiguous if it has two positive treasury outputs. Never guess.
        let mut picked = None;
        if target {
            for (i, _, note, address, _) in
                b.decrypt_outputs_with_keys(&orchard_pool::ivks(self.fvk))
            {
                if note.value().inner() == 0 {
                    continue;
                }
                check(
                    self.fvk.scope_for_address(&address).is_some() && note.recipient() == address,
                    INVALID,
                )?;
                check(picked.is_none() && self.found.is_none(), MISSING)?;
                check(
                    note.value().inner() > self.fee
                        && note.value().inner() <= 21_000_000 * zecnero_wallet::ZATS_PER_ZMR,
                    "Treasury note cannot cover a payment and the ZIP-317 fee",
                )?;
                picked = Some((i, note));
            }
        }
        for (i, a) in b.actions().iter().enumerate() {
            let leaf = MerkleHashOrchard::from_cmx(a.cmx());
            self.tree.append(leaf).map_err(|_| INVALID)?;
            if let Some(f) = self.found.as_mut() {
                f.witness.append(leaf).map_err(|_| INVALID)?;
            }
            if picked.as_ref().is_some_and(|(idx, _)| *idx == i) {
                let (_, note) = picked.take().ok_or(INVALID)?;
                check(
                    ExtractedNoteCommitment::from(note.commitment()) == *a.cmx(),
                    INVALID,
                )?;
                let witness = OrchardWitness::from_tree(self.tree.clone()).ok_or(INVALID)?;
                let nf = note.nullifier(self.fvk).to_bytes();
                self.found = Some(Found { note, nf, witness });
            }
        }
        for a in b.actions() {
            self.check_nullifier(a.nullifier().to_bytes())?;
        }
        Ok(())
    }

    fn block(
        &mut self,
        raw: &[u8],
        prev: &str,
        h: u32,
        target_height: u32,
        txid: &str,
        depth: u32,
    ) -> R<String> {
        check(
            raw.len() <= MAX_TX_BYTES as usize && raw.get(140) == Some(&0),
            INVALID,
        )?;
        let (head, txs) = parse_block(raw).map_err(|_| INVALID)?;
        check(head.prev_hash.eq_ignore_ascii_case(prev), REORG)?;
        check(
            merkle(txs.iter().map(|tx| tx.txid().into()).collect())? == raw[36..68],
            INVALID,
        )?;
        for (i, tx) in txs.iter().enumerate() {
            let coinbase = tx.transparent_bundle().is_some_and(|b| b.is_coinbase());
            check(
                coinbase == (i == 0)
                    && tx.version() == TX_VERSION
                    && tx.consensus_branch_id() == branch_id_for(NET, h),
                INVALID,
            )?;
            let target = h == target_height && tx.txid().to_string().eq_ignore_ascii_case(txid);
            check(
                !target || !coinbase || depth >= COINBASE_MATURITY,
                "Coinbase treasury input needs 100 confirmations",
            )?;
            if let Some(bundle) = tx.orchard_bundle() {
                self.bundle(bundle, target)?;
            }
        }
        check(h != target_height || self.found.is_some(), MISSING)?;
        Ok(head.hash)
    }
    fn finish(self, expected: &OrchardTree) -> R<(Note, MerklePath)> {
        let f = self.found.ok_or(MISSING)?;
        check(
            self.tree.size() == expected.size() && self.tree.root() == expected.root(),
            INVALID,
        )?;
        let path: MerklePath = f.witness.path().ok_or(INVALID)?.into();
        check(
            path.root(f.note.commitment().into()).to_bytes() == expected.root().to_bytes(),
            INVALID,
        )?;
        Ok((f.note, path))
    }
}

pub(super) fn scan(
    config: RpcConfig,
    tip: u32,
    tip_hash: &str,
    fvk: &FullViewingKey,
    height: u32,
    txid: &str,
    active: impl Fn() -> R<()>,
) -> R<(Note, MerklePath)> {
    active()?;
    let depth = span(tip, height)?;
    check(
        [tip_hash, txid].iter().all(|s| {
            s.len() == 64
                && s.bytes().all(|c| c.is_ascii_hexdigit())
                && s.bytes().any(|b| b != b'0')
        }),
        INVALID,
    )?;
    let fee = zip317_fee(
        NET,
        tip + 1,
        &Shape {
            orchard_spends: 1,
            orchard_outputs: 1,
            ..Shape::default()
        },
    )
    .map_err(|_| INVALID)?;
    let mut rpc = Rpc::new(config).map_err(|_| UNAVAILABLE)?;
    rpc.set_retries(false);
    rpc.set_response_limit(8 * 1024 * 1024);
    verify_tip(&rpc, tip, tip_hash)?;
    check(
        !rpc.block_hash(0)
            .map_err(|_| UNAVAILABLE)?
            .eq_ignore_ascii_case(REGTEST_GENESIS_HASH),
        INVALID,
    )?;
    let mut prev = rpc.block_hash(height - 1).map_err(|_| UNAVAILABLE)?;
    let tree = tree_at(&rpc, height - 1, &prev)?;
    let mut reader = Scanner {
        fvk,
        tree,
        found: None,
        fee,
    };
    let funding = rpc
        .call("getblock", json!([height.to_string(), 0]))
        .map_err(|_| UNAVAILABLE)?;
    let raw = funding
        .as_str()
        .filter(|s| s.len() <= 2 * MAX_TX_BYTES as usize)
        .ok_or(INVALID)?;
    prev = reader.block(
        &hex::decode(raw).map_err(|_| INVALID)?,
        &prev,
        height,
        height,
        txid,
        depth,
    )?;
    drop(funding);
    let tag = fingerprint(reader.found.as_ref().ok_or(MISSING)?, &prev, &reader.tree);
    let mut start = height + 1;
    if let Some(last) = cached(tag, tip) {
        if last.height >= height
            && rpc
                .block_hash(last.height)
                .map_err(|_| UNAVAILABLE)?
                .eq_ignore_ascii_case(&last.hash)
        {
            start = last.height + 1;
            reader.tree = last.tree;
            reader.found.as_mut().ok_or(MISSING)?.witness = last.witness;
            prev = last.hash;
        }
    }
    // Bound the in-flight page and decoded response sizes, never the age of a
    // confirmed note. A batch error cannot silently skip a single block.
    let mut single = false;
    for first in (start..=tip).step_by(BATCH as usize) {
        let last = first.saturating_add(BATCH - 1).min(tip);
        let calls: Vec<_> = (first..=last)
            .map(|h| ("getblock", json!([h.to_string(), 0])))
            .collect();
        let batch = if !single {
            active()?;
            match rpc.batch(&calls) {
                Ok(values)
                    if values.len() == calls.len()
                        && values
                            .iter()
                            .all(|v| v.as_ref().is_ok_and(Value::is_string)) =>
                {
                    Some(values)
                }
                Err(
                    zecnero_wallet::WalletError::NodeBusy(_)
                    | zecnero_wallet::WalletError::CookieUnreadable(_),
                ) => return Err(UNAVAILABLE.into()),
                _ => None,
            }
        } else {
            None
        };
        single = batch.is_none();
        for (i, (method, params)) in calls.into_iter().enumerate() {
            active()?;
            let one;
            let value = match &batch {
                Some(results) => results[i].as_ref().map_err(|_| UNAVAILABLE)?,
                None => {
                    one = rpc.call(method, params).map_err(|_| UNAVAILABLE)?;
                    &one
                }
            };
            let raw = value
                .as_str()
                .filter(|s| s.len() <= 2 * MAX_TX_BYTES as usize)
                .ok_or(INVALID)?;
            let bytes = hex::decode(raw).map_err(|_| INVALID)?;
            prev = reader.block(&bytes, &prev, first + i as u32, height, txid, depth)?;
        }
    }
    // Hash continuity to the *local* tip authenticates all the transaction
    // roots in this interval, including the subsequent nullifier scan.
    check(prev.eq_ignore_ascii_case(tip_hash), REORG)?;
    let end = tree_at(&rpc, tip, tip_hash)?;
    let witness = reader.found.as_ref().ok_or(MISSING)?.witness.clone();
    let result = reader.finish(&end)?;
    // A long scan can outlast the block interval. Save only the completed
    // prefix proven against our original local tip, then require a fresh tip.
    // A retry after wallet sync scans only the tail since this checkpoint.
    if let Ok(mut entry) = CHECKPOINT.lock() {
        *entry = Some(Checkpoint {
            at: Instant::now(),
            fingerprint: tag,
            height: tip,
            hash: prev,
            witness,
            tree: end,
        });
    }
    verify_tip(&rpc, tip, tip_hash)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchard::{
        builder::{Builder, BundleType},
        bundle::EffectsOnly,
        keys::{Scope, SpendingKey},
        value::NoteValue,
        Anchor,
    };
    use rand::rngs::OsRng;
    use zcash_primitives::transaction::components::orchard::bundle_version_for_branch;

    fn owner(byte: u8) -> FullViewingKey {
        FullViewingKey::from(&SpendingKey::from_bytes([byte; 32]).unwrap())
    }
    fn incoming(fvk: &FullViewingKey, amounts: &[u64]) -> orchard::Bundle<EffectsOnly, i64> {
        let v =
            bundle_version_for_branch(branch_id_for(NET, 1), orchard::ValuePool::Orchard).unwrap();
        let mut b = Builder::new(
            BundleType::DEFAULT,
            v,
            v.default_flags(),
            Anchor::empty_tree(),
        )
        .unwrap();
        for value in amounts {
            b.add_output(
                None,
                fvk.address_at(0u32, Scope::External),
                NoteValue::from_raw(*value),
                [0; 512],
            )
            .unwrap();
        }
        b.build_for_pczt(OsRng)
            .unwrap()
            .0
            .extract_effects::<i64>()
            .unwrap()
            .unwrap()
    }
    fn reader(fvk: &FullViewingKey) -> Scanner<'_> {
        let fee = zip317_fee(
            NET,
            100,
            &Shape {
                orchard_spends: 1,
                orchard_outputs: 1,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(fee, 10_000);
        Scanner {
            fvk,
            fee,
            tree: OrchardTree::empty(),
            found: None,
        }
    }
    #[test]
    fn decrypt_only_the_selected_payment_and_witness_later_commitments() {
        let key = owner(23);
        let other = owner(24);
        let mut scan = reader(&key);
        let pay = incoming(&key, &[250_000]);
        scan.bundle(&pay, false).unwrap();
        assert!(scan.found.is_none());
        scan.bundle(&incoming(&other, &[120_000]), true).unwrap();
        assert!(scan.found.is_none());
        scan.bundle(&pay, true).unwrap();
        assert!(scan
            .check_nullifier(scan.found.as_ref().unwrap().nf)
            .is_err());
        scan.bundle(&incoming(&other, &[80_000]), false).unwrap();
        let last = scan.tree.clone();
        let (note, path) = scan.finish(&last).unwrap();
        assert_eq!(note.value().inner(), 250_000);
        assert_eq!(
            path.root(note.commitment().into()).to_bytes(),
            last.root().to_bytes()
        );
        let mut wrong = reader(&key);
        wrong.bundle(&pay, true).unwrap();
        assert!(wrong.finish(&last).is_err());
        assert!(reader(&key)
            .bundle(&incoming(&key, &[10_000]), true)
            .is_err());
        assert!(reader(&key)
            .bundle(&incoming(&key, &[200_000, 200_000]), true)
            .is_err());
    }
    #[test]
    fn cursor_bounds_are_per_batch_and_frontier_is_canonical() {
        assert_eq!(span(99_999, 1).unwrap(), 99_999);
        assert_eq!(span(21, 1).unwrap(), 21);
        assert!(span(20, 1).is_err());
        assert!(span(40, 0).is_err());
        assert!(span(15, 18).is_err());
        assert!(span(u32::MAX, 19).is_err());
        for state in ["", "000000ff", "00ff00", "0000ff", "000020", "0100"] {
            assert!(frontier(state).is_err());
        }
        let key = owner(23);
        let mut scanner = reader(&key);
        scanner.bundle(&incoming(&key, &[100_000]), true).unwrap();
        let hash = "ab".repeat(32);
        let mut reply = json!({"hash":hash,"height":35,"orchard":{"commitments":{
          "finalState":orchard_pool::tree_hex(&scanner.tree),"finalRoot":orchard_pool::root_rpc_hex(&scanner.tree)}}});
        assert!(read_tree(&reply, 35, &hash).is_ok());
        assert!(read_tree(&reply, 36, &hash).is_err());
        assert!(read_tree(&reply, 35, &"00".repeat(32)).is_err());
        reply["orchard"]["commitments"]["finalRoot"] = json!("00".repeat(32));
        assert!(read_tree(&reply, 35, &hash).is_err());
    }
    #[test]
    fn mainnet_domain_header_merkle_coinbase_and_maturity_checks() {
        let key = owner(23);
        let mut scan = reader(&key);
        assert!(merkle(vec![]).is_err());
        assert!(merkle(vec![[3; 32], [3; 32]]).is_err());
        assert!(merkle(vec![[3; 32], [4; 32], [5; 32]]).is_ok());
        let mut raw = vec![0; 141];
        raw.push(1); // synthetic v5 coinbase with no Orchard payment
        raw.extend(0x80000005u32.to_le_bytes());
        raw.extend(0x26a7270au32.to_le_bytes());
        raw.extend(u32::from(branch_id_for(NET, 1)).to_le_bytes());
        raw.extend([0u8; 8]); // lock, expiry
        raw.push(1);
        raw.extend([0u8; 32]);
        raw.extend(u32::MAX.to_le_bytes());
        raw.extend([2, 1, 1]);
        raw.extend(u32::MAX.to_le_bytes());
        raw.push(1);
        raw.extend(1u64.to_le_bytes());
        raw.extend([1, 0x51, 0, 0, 0]);
        let (_, txs) = parse_block(&raw).unwrap();
        let id = txs[0].txid();
        raw[36..68].copy_from_slice(id.as_ref());
        let prev = "00".repeat(32);
        assert!(scan
            .block(&raw, &prev, 1, 1, &id.to_string(), 99)
            .unwrap_err()
            .contains("100"));
        assert_eq!(
            scan.block(&raw, &prev, 1, 1, &id.to_string(), 100)
                .unwrap_err(),
            MISSING
        );
        assert!(scan.block(&raw, &prev, 2, 1, "", 101).is_ok());
        assert!(scan.block(&raw, &"ff".repeat(32), 2, 1, "", 101).is_err());
        raw[36] ^= 1;
        assert!(scan.block(&raw, &prev, 2, 1, "", 101).is_err());
        raw[140] = 255;
        assert!(scan.block(&raw, &prev, 2, 1, "", 101).is_err());
    }
}

#[test]
#[ignore = "live public mainnet, read only"]
fn public_mainnet_treasury_read_only() {
    let rpc = Rpc::new(crate::settings::public_config(NET).unwrap()).unwrap();
    let tip = rpc.block_count().unwrap();
    let hash = rpc.block_hash(tip).unwrap();
    verify_tip(&rpc, tip, &hash).unwrap();
    assert_ne!(rpc.block_hash(0).unwrap(), REGTEST_GENESIS_HASH);
    let tree = tree_at(&rpc, tip, &hash).unwrap();
    assert!(tree.size() > 0);
    println!("Treasury scanner matched live Orchard frontier and block hash at {tip}");
}
