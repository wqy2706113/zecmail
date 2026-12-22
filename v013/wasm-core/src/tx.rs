//! Fee computation, coin selection, v5 transaction construction and signing.

use secp256k1::SecretKey;
use serde::{Deserialize, Serialize};
use zcash_primitives::transaction::{
    sighash::{signature_hash, SignableInput},
    txid::TxIdDigester,
    Authorization, Authorized, Transaction, TransactionData,
};
use zcash_protocol::consensus::{BlockHeight, BranchId};
use zcash_protocol::value::Zatoshis as Zats;
use zcash_transparent::address::TransparentAddress;
use zcash_transparent::builder::{TransparentBuilder, TransparentSigningSet};
use zcash_transparent::bundle::{OutPoint, TxOut};

use crate::error::{Result, WalletError};
use crate::keys::{hash160, pubkey_of, Destination};
use crate::params::{branch_id_for, Network};

/// Hard safety cap on any fee this wallet will pay: 0.01 ZMR.
pub const FEE_CAP: u64 = 1_000_000;
/// Keeps the ZIP-317 fee (5000 per input) well under `FEE_CAP` and the tx small.
pub const MAX_INPUTS: usize = 150;
/// ZIP-317 constants (checked against zcash_primitives in tests).
pub const MARGINAL_FEE: u64 = 5_000;
pub const GRACE_ACTIONS: u64 = 2;
pub const P2PKH_INPUT_SIZE: u64 = 150;
pub const P2PKH_OUTPUT_SIZE: u64 = 34;

/// zecnerod's dust rule (zebra-chain `transparent::Output::is_dust`):
/// `value < 3 * (100 * (serialized_output_size + 148) / 1000)`. For a P2PKH output (34 bytes)
/// and a P2SH output (32 bytes) this is 54 zatoshis.
pub fn dust_threshold(output_size: u64) -> u64 {
    3 * (100 * (output_size + 148) / 1000)
}
pub const DUST: u64 = 54;

/// ZIP-317 conventional fee for a transaction with `n_in` P2PKH inputs and `n_out`
/// P2PKH/P2SH outputs (no shielded parts).
pub fn zip317_fee(n_in: usize, n_out: usize) -> u64 {
    let in_actions = (n_in as u64 * P2PKH_INPUT_SIZE).div_ceil(P2PKH_INPUT_SIZE);
    let out_actions = (n_out as u64 * P2PKH_OUTPUT_SIZE).div_ceil(P2PKH_OUTPUT_SIZE);
    MARGINAL_FEE * GRACE_ACTIONS.max(in_actions.max(out_actions))
}

/// A spendable coin owned by the wallet.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Coin {
    /// Display-order (RPC) txid hex.
    pub txid: String,
    pub vout: u32,
    pub value: u64,
    pub address: String,
    pub height: u32,
}

impl Coin {
    pub fn outpoint_key(&self) -> String {
        format!("{}:{}", self.txid, self.vout)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Plan {
    pub inputs: Vec<Coin>,
    pub amount: u64,
    pub fee: u64,
    pub change: u64,
    pub dust_added_to_fee: u64,
}

/// Largest-first selection. `coins` must be spendable. Change (if any) goes to a wallet
/// address chosen by the caller.
pub fn select(coins: &[Coin], amount: u64) -> Result<Plan> {
    select_at_most(coins, amount, MAX_INPUTS)
}

/// As [`select`], spending at most `max_inputs` coins (1 to `MAX_INPUTS`): the wallet's input
/// cap once a node refused a transaction as too large (API v4.5).
pub fn select_at_most(coins: &[Coin], amount: u64, max_inputs: usize) -> Result<Plan> {
    let max = max_inputs.clamp(1, MAX_INPUTS);
    // Above the supply no transaction can carry it, and adding the fee could overflow.
    if amount > zcash_protocol::value::MAX_MONEY {
        return Err(WalletError::InvalidAmount(format!("{amount} zats is more than the money supply")));
    }
    if amount < DUST {
        return Err(WalletError::AmountBelowDust { amount, dust: DUST });
    }
    let mut sorted = coins.to_vec();
    sorted.sort_by(|a, b| b.value.cmp(&a.value).then(a.outpoint_key().cmp(&b.outpoint_key())));
    let spendable: u64 = sorted.iter().take(max).map(|c| c.value).sum();
    let mut total = 0u64;
    let mut picked = Vec::new();
    for c in sorted.into_iter().take(max) {
        total = total.checked_add(c.value).ok_or_else(|| WalletError::Internal("overflow".into()))?;
        picked.push(c);
        let n = picked.len();
        let fee2 = zip317_fee(n, 2);
        if total >= amount + fee2 + DUST {
            let change = total - amount - fee2;
            return finish(Plan { inputs: picked, amount, fee: fee2, change, dust_added_to_fee: 0 });
        }
        let fee1 = zip317_fee(n, 1);
        if total == amount + fee1 {
            return finish(Plan { inputs: picked, amount, fee: fee1, change: 0, dust_added_to_fee: 0 });
        }
        // Change below dust would be refused by the node, and the fee is never more than
        // ZIP-317: take another coin.
    }
    let n = coins.len().clamp(1, max);
    if spendable > amount + zip317_fee(n, 1) {
        return Err(change_below_dust(
            spendable - amount - zip317_fee(n, 1),
            amount + zip317_fee(n, 2) + DUST - spendable,
        ));
    }
    if coins.len() > max {
        return Err(WalletError::TooManyInputs { max });
    }
    Err(WalletError::InsufficientFunds { needed: amount + zip317_fee(n, 2), spendable })
}

/// Everything worth spending (up to MAX_INPUTS coins, largest first) to one output: see
/// [`set_aside_uneconomic`].
pub fn select_sweep(coins: &[Coin]) -> Result<Plan> {
    select_sweep_at_most(coins, MAX_INPUTS).map(|(plan, _)| plan)
}

/// As [`select_sweep`], with at most `max_inputs` coins (1 to `MAX_INPUTS`). Also returns the
/// coins left out as worth less than their fee (API v4.6).
pub fn select_sweep_at_most(coins: &[Coin], max_inputs: usize) -> Result<(Plan, Vec<Coin>)> {
    let mut sorted = coins.to_vec();
    let skipped = set_aside_uneconomic(&mut sorted)?;
    sorted.sort_by(|a, b| b.value.cmp(&a.value).then(a.outpoint_key().cmp(&b.outpoint_key())));
    sorted.truncate(max_inputs.clamp(1, MAX_INPUTS));
    let total: u64 = sorted.iter().map(|c| c.value).sum();
    let fee = zip317_fee(sorted.len(), 1);
    if sorted.is_empty() || total < fee + DUST {
        return Err(WalletError::InsufficientFunds { needed: fee + DUST, spendable: total });
    }
    finish(Plan { amount: total - fee, inputs: sorted, fee, change: 0, dust_added_to_fee: 0 }).map(|p| (p, skipped))
}

/// Removes from `coins` the ones worth less than [`MARGINAL_FEE`], the ZIP-317 fee each
/// transparent input adds, and returns them (API v4.6). A sweep or a shield spends every coin
/// it is given, so such a coin would cost more in fee than it brings in; it stays in the
/// wallet. Called before the input cap, so the cap counts only coins worth spending. A second
/// input of a transparent sweep shares ZIP-317's two grace actions and adds no fee, but is left
/// out all the same: one rule for every path. Refused when every coin is worth less than its
/// fee.
pub fn set_aside_uneconomic(coins: &mut Vec<Coin>) -> Result<Vec<Coin>> {
    if !coins.is_empty() && coins.iter().all(|c| c.value < MARGINAL_FEE) {
        let total: u64 = coins.iter().map(|c| c.value).sum();
        return Err(WalletError::Refused(match coins.len() {
            1 => format!(
                "the only coin is worth less than the {MARGINAL_FEE}-zat fee it would add ({total} zats); it stays in \
                 the wallet"
            ),
            n => format!(
                "every coin is worth less than the {MARGINAL_FEE}-zat fee it would add ({n} coins worth {total} zats \
                 in total); they stay in the wallet"
            ),
        }));
    }
    let (kept, skipped) = std::mem::take(coins).into_iter().partition(|c| c.value >= MARGINAL_FEE);
    *coins = kept;
    Ok(skipped)
}

/// The refusal for a payment whose change would be below [`DUST`] when no other input can be
/// added: the wallet makes no dust change and never pays more than the ZIP-317 fee. Paying
/// `more` uses up the remainder with no change; paying `less` leaves change of at least `DUST`.
pub(crate) fn change_below_dust(more: u64, less: u64) -> WalletError {
    WalletError::Refused(format!(
        "the change would be below the dust limit of {DUST} zats and no other input can be added; \
         pay {more} zats more (no change) or at least {less} zats less"
    ))
}

/// As [`change_below_dust`], for a shielded payment whose remainder is more than the fee without
/// change but less than the fee with a change output. `less` leaves change of at least 1 zat.
pub(crate) fn change_unaffordable(more: u64, less: u64) -> WalletError {
    WalletError::Refused(format!(
        "the remainder does not pay the fee of a change output and no other input can be added; \
         pay {more} zats more (no change) or at least {less} zats less"
    ))
}

fn finish(p: Plan) -> Result<Plan> {
    check_plan(&p)?;
    Ok(p)
}

/// Invariants every plan must satisfy before it can be signed.
pub fn check_plan(p: &Plan) -> Result<()> {
    let total: u64 = p.inputs.iter().map(|c| c.value).sum();
    let n_out = if p.change > 0 { 2 } else { 1 };
    if p.inputs.is_empty() || p.inputs.len() > MAX_INPUTS {
        return Err(WalletError::Internal("bad input count".into()));
    }
    if total != p.amount + p.fee + p.change {
        return Err(WalletError::Internal("plan does not balance".into()));
    }
    if p.fee != zip317_fee(p.inputs.len(), n_out) {
        return Err(WalletError::Internal("fee is not the ZIP-317 fee".into()));
    }
    if p.fee > FEE_CAP {
        return Err(WalletError::FeeCapExceeded { fee: p.fee, cap: FEE_CAP });
    }
    if p.amount < DUST || (p.change > 0 && p.change < DUST) {
        return Err(WalletError::AmountBelowDust { amount: p.amount.min(p.change.max(p.amount)), dust: DUST });
    }
    let mut seen = std::collections::HashSet::new();
    if !p.inputs.iter().all(|c| seen.insert(c.outpoint_key())) {
        return Err(WalletError::Internal("duplicate input".into()));
    }
    Ok(())
}

pub fn p2pkh_script(hash: &[u8; 20]) -> Vec<u8> {
    let mut s = vec![0x76, 0xa9, 0x14];
    s.extend_from_slice(hash);
    s.extend_from_slice(&[0x88, 0xac]);
    s
}

pub fn txid_to_internal(hex_display: &str) -> Result<[u8; 32]> {
    let mut b: [u8; 32] = hex::decode(hex_display)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| WalletError::Internal(format!("bad txid {hex_display}")))?;
    b.reverse();
    Ok(b)
}

struct Unsigned;
impl Authorization for Unsigned {
    type TransparentAuth = zcash_transparent::builder::Unauthorized;
    type SaplingAuth = sapling::bundle::Authorized;
    type OrchardAuth = orchard::bundle::Authorized;
}

pub struct Signed {
    pub txid: String,
    pub raw: Vec<u8>,
}

/// Builds and signs a v5 transparent transaction for `plan`. `key_for(address)` must
/// return the secret key controlling a wallet address. `change_hash` is the P2PKH hash of
/// a wallet change address.
pub fn build_and_sign(
    network: Network,
    target_height: u32,
    expiry_height: u32,
    plan: &Plan,
    dest: &Destination,
    change_hash: Option<[u8; 20]>,
    key_for: &dyn Fn(&str) -> Option<SecretKey>,
) -> Result<Signed> {
    check_plan(plan)?;
    // Shielded-only payments: once active, transparent outputs exist only in coinbase, so
    // this builder (transparent in, transparent out) refuses any transaction that could be
    // mined at or after the activation height.
    if let Some(a) = network.shielded_only_height() {
        if target_height >= a || expiry_height >= a {
            return Err(WalletError::ShieldedOnly(format!(
                "transparent payments are not allowed on {network} from block {a}; pay a Sapling address"
            )));
        }
    }
    let branch = branch_id_for(network, target_height);
    if !crate::params::is_zecnero_branch(u32::from(branch)) || branch_id_for(network, expiry_height) != branch {
        return Err(WalletError::Internal(format!("unexpected branch id {:#x}", u32::from(branch))));
    }
    let zats = |v: u64| Zats::from_u64(v).map_err(|_| WalletError::Internal("amount out of range".into()));

    let mut tb = TransparentBuilder::empty();
    let mut signing = TransparentSigningSet::new();
    for c in &plan.inputs {
        let sk = key_for(&c.address)
            .ok_or_else(|| WalletError::Internal(format!("no key for {}", c.address)))?;
        let pk = pubkey_of(&sk);
        let h = hash160(&pk);
        signing.add_key(sk);
        let coin = TxOut::new(zats(c.value)?, TransparentAddress::PublicKeyHash(h).script().into());
        tb.add_p2pkh_input(pk, OutPoint::new(txid_to_internal(&c.txid)?, c.vout), coin)
            .map_err(|e| WalletError::Internal(format!("input: {e:?}")))?;
    }
    tb.add_output(&dest.to_transparent(), zats(plan.amount)?)
        .map_err(|e| WalletError::Internal(format!("output: {e:?}")))?;
    if plan.change > 0 {
        let ch = change_hash.ok_or_else(|| WalletError::Internal("change without change address".into()))?;
        tb.add_output(&TransparentAddress::PublicKeyHash(ch), zats(plan.change)?)
            .map_err(|e| WalletError::Internal(format!("change: {e:?}")))?;
    }
    let bundle = tb.build().ok_or_else(|| WalletError::Internal("empty bundle".into()))?;
    let expiry = BlockHeight::from_u32(expiry_height);

    let unsigned = TransactionData::<Unsigned>::from_parts(
        crate::params::TX_VERSION, branch, 0, expiry, Some(bundle), None, None, None,
    );
    let txid_parts = unsigned.digest(TxIdDigester);
    let tbundle = unsigned.transparent_bundle().expect("set above").clone();
    let signed_bundle = tbundle
        .apply_signatures(
            |input| *signature_hash(&unsigned, &SignableInput::Transparent(input), &txid_parts).as_ref(),
            &signing,
        )
        .map_err(|e| WalletError::Internal(format!("signing: {e:?}")))?;
    let authed = TransactionData::<Authorized>::from_parts(
        crate::params::TX_VERSION, branch, 0, expiry, Some(signed_bundle), None, None, None,
    );
    let tx = authed.freeze().map_err(|e| WalletError::Internal(e.to_string()))?;
    let mut raw = Vec::new();
    tx.write(&mut raw)?;
    let txid = tx.txid().to_string();

    verify_serialized(&raw, plan, dest, change_hash)?;
    Ok(Signed { txid, raw })
}

/// Re-parses the serialized transaction and checks it pays exactly what the plan says.
fn verify_serialized(raw: &[u8], plan: &Plan, dest: &Destination, change: Option<[u8; 20]>) -> Result<()> {
    let tx = Transaction::read(raw, BranchId::Nu6).map_err(|e| WalletError::Internal(format!("reparse: {e}")))?;
    if !crate::params::is_zecnero_branch(u32::from(tx.consensus_branch_id())) || tx.version() != crate::params::TX_VERSION {
        return Err(WalletError::Internal("reparsed tx has wrong version/branch".into()));
    }
    if tx.sapling_bundle().is_some() || tx.orchard_bundle().is_some() {
        return Err(WalletError::Internal("unexpected shielded data".into()));
    }
    let t = tx.transparent_bundle().ok_or_else(|| WalletError::Internal("no transparent bundle".into()))?;
    if t.vin.len() != plan.inputs.len() {
        return Err(WalletError::Internal("input count mismatch".into()));
    }
    let mut expected = vec![(dest.to_transparent().script(), plan.amount)];
    if plan.change > 0 {
        expected.push((TransparentAddress::PublicKeyHash(change.expect("checked")).script(), plan.change));
    }
    if t.vout.len() != expected.len() {
        return Err(WalletError::Internal("output count mismatch".into()));
    }
    let mut out_sum = 0u64;
    for (o, (script, value)) in t.vout.iter().zip(expected) {
        let want: zcash_transparent::address::Script = script.into();
        if o.value().into_u64() != value || *o.script_pubkey() != want {
            return Err(WalletError::Internal("output mismatch after signing".into()));
        }
        out_sum += value;
    }
    let in_sum: u64 = plan.inputs.iter().map(|c| c.value).sum();
    if in_sum - out_sum != plan.fee || plan.fee > FEE_CAP {
        return Err(WalletError::Internal("fee mismatch after signing".into()));
    }
    Ok(())
}

