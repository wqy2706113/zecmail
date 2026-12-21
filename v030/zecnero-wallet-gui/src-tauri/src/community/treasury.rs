//! Single-device, opt-in mainnet treasury. Encrypted shares leave this process
//! only in response to Create. No seed, share, password or FVK is logged.
//! Never accept externally generated PCZT, signing nonces, alpha or digest.
use super::super::{lock_for, WALLET_WAIT};
use super::{lock, App, LOCKED};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use zecnero_wallet::{
    orchard_pool::encode_orchard_only,
    params::expiry_for,
    rpc::{Rpc, RpcConfig},
    shield::{orchard_receiver, zip317_fee, Shape},
};

const MAIN: Network = Network::Mainnet;
const FAIL: &str = "Treasury operation failed. Verify both shares and their passwords.";
const STALE: &str = "Treasury review expired or wallet not synchronized. Review again.";
const PREFIX: &str = "ZMT1-MAINNET-";
const LIFE: Duration = Duration::from_secs(180);
type R<T> = Result<T, String>;
fn err<T>(_: T) -> String {
    FAIL.into()
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Action {
    Create {
        passwords: [String; 3],
        approved: bool,
    },
    Restore {
        shares: [String; 2],
        passwords: [String; 2],
    },
    Receipts {
        address: String,
    },
    Review {
        shares: [String; 2],
        passwords: [String; 2],
        txid: String,
        height: u32,
        to: String,
    },
    Send {
        id: String,
        approved: bool,
        total: u64,
        to: String,
    },
    Cancel,
}
struct Pair {
    keys: Map<KeyPackage>,
    public: PublicKeyPackage,
    fvk: FullViewingKey,
    participants: [u16; 2],
}
impl Pair {
    fn address(&self) -> String {
        encode_orchard_only(MAIN, &self.fvk.address_at(0u32, Scope::External))
    }
}
fn derive(pass: &str, salt: &[u8]) -> R<Zeroizing<[u8; 32]>> {
    if pass.len() > 256 || pass.trim().chars().count() < 16 {
        return Err("Use 16 or more characters and at most 256 bytes per password".into());
    }
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(65536, 3, 1, Some(32)).map_err(err)?,
    )
    .hash_password_into(pass.as_bytes(), salt, &mut *key)
    .map_err(err)?;
    Ok(key)
}
fn seal(pass: &str, k: &KeyPackage, p: &PublicKeyPackage, f: &FullViewingKey) -> R<String> {
    let mut bytes = vec![0; 40];
    OsRng.fill_bytes(&mut bytes);
    let key = derive(pass, &bytes[..16])?;
    let body = Zeroizing::new(k.serialize().map_err(err)?);
    let mut doc = Zeroizing::new(Vec::with_capacity(2048));
    doc.extend_from_slice(&f.to_bytes());
    doc.extend_from_slice(&(body.len() as u32).to_le_bytes());
    doc.extend_from_slice(&body);
    doc.extend_from_slice(&p.serialize().map_err(err)?);
    let ct = XChaCha20Poly1305::new((&*key).into())
        .encrypt(
            XNonce::from_slice(&bytes[16..]),
            Payload {
                msg: &doc,
                aad: PREFIX.as_bytes(),
            },
        )
        .map_err(err)?;
    bytes.extend(ct);
    Ok(format!("{PREFIX}{}", hex::encode(bytes)))
}
fn open(pass: &str, s: &str) -> R<(KeyPackage, PublicKeyPackage, FullViewingKey)> {
    if s.len() > 8192 {
        return Err(FAIL.into());
    }
    let buf = hex::decode(s.trim().strip_prefix(PREFIX).ok_or(FAIL)?).map_err(err)?;
    if buf.len() < 157 {
        return Err(FAIL.into());
    }
    let key = derive(pass, &buf[..16])?;
    let d = Zeroizing::new(
        XChaCha20Poly1305::new((&*key).into())
            .decrypt(
                XNonce::from_slice(&buf[16..40]),
                Payload {
                    msg: &buf[40..],
                    aad: PREFIX.as_bytes(),
                },
            )
            .map_err(err)?,
    );
    let f = FullViewingKey::from_bytes(d[..96].try_into().map_err(err)?).ok_or(FAIL)?;
    let len = u32::from_le_bytes(d[96..100].try_into().map_err(err)?) as usize;
    if len >= d.len() - 100 {
        return Err(FAIL.into());
    }
    let k = KeyPackage::deserialize(&d[100..100 + len]).map_err(err)?;
    let p = PublicKeyPackage::deserialize(&d[100 + len..]).map_err(err)?;
    if k.min_signers() != &2
        || p.verifying_shares().len() != 3
        || k.verifying_key() != p.verifying_key()
        || !p.has_even_y()
        || p.verifying_key().serialize().map_err(err)? != f.to_bytes()[..32]
        || Some(k.verifying_share()) != p.verifying_shares().get(k.identifier())
        || reddsa::frost::redpallas::keys::VerifyingShare::from(*k.signing_share())
            != *k.verifying_share()
    {
        return Err(FAIL.into());
    }
    Ok((k, p, f))
}
fn restore(shares: [String; 2], passwords: [String; 2]) -> R<Pair> {
    let [a, b] = passwords.map(Zeroizing::new);
    let (one, public, fvk) = open(&a, &shares[0])?;
    let (two, p, f) = open(&b, &shares[1])?;
    if p != public || f.to_bytes() != fvk.to_bytes() || one.identifier() == two.identifier() {
        return Err(FAIL.into());
    }
    let keys = Map::from([(*one.identifier(), one), (*two.identifier(), two)]);
    let participants = (1..=3)
        .filter(|&n| keys.contains_key(&participant(n)))
        .collect::<Vec<_>>()
        .try_into()
        .map_err(err)?;
    Ok(Pair {
        keys,
        public,
        fvk,
        participants,
    })
}
fn create(passwords: [String; 3]) -> R<Vec<String>> {
    let pw = passwords.map(Zeroizing::new);
    for i in 0..3 {
        if pw[i].trim().chars().count() < 16
            || pw[i].len() > 256
            || pw[..i].iter().any(|p| p.trim() == pw[i].trim())
        {
            return Err("Three different passwords of 16 or more characters are required".into());
        }
    }
    let (keys, p, f) = ceremony()?;
    let mut result = Vec::new();
    for (i, pass) in pw.iter().enumerate() {
        let k = keys.get(&participant((i + 1) as u16)).ok_or(FAIL)?;
        let s = seal(pass, k, &p, &f)?;
        let (a, b, c) = open(pass, &s)?;
        if a != *k || b != p || c.to_bytes() != f.to_bytes() {
            return Err(FAIL.into());
        }
        result.push(s);
    }
    Ok(result)
}
use frost_rerandomized::RandomizedParams;

use orchard::{
    builder::{Builder, BundleType},
    bundle::EffectsOnly,
    circuit::{ProvingKey, VerifyingKey},
    keys::{FullViewingKey, Scope},
    primitives::redpallas::{Signature, SpendAuth},
    tree::MerklePath,
    value::NoteValue,
};
use rand::{rngs::OsRng, RngCore};
use reddsa::frost::redpallas::{
    keys::{dkg, EvenY, KeyPackage, PublicKeyPackage},
    round1, Identifier, SigningPackage,
};
use std::collections::BTreeMap;
use zcash_primitives::transaction::components::orchard::bundle_version_for_branch;
use zcash_primitives::transaction::{
    sighash::{signature_hash, SignableInput},
    txid::TxIdDigester,
    Authorization, Authorized, Transaction, TransactionData, Unauthorized,
};
use zcash_protocol::consensus::BranchId;
use zecnero_wallet::{
    params::{branch_id_for, TX_VERSION},
    Network,
};
use zeroize::Zeroizing;

type Map<T> = BTreeMap<Identifier, T>;
fn participant(n: u16) -> Identifier {
    Identifier::try_from(n).unwrap()
}

// Model the broadcast and recipient-only DKG inboxes, without a dealer.
// No participant's complete spending key is ever constructed.
fn ceremony() -> R<(Map<KeyPackage>, PublicKeyPackage, FullViewingKey)> {
    let mut secrets = Map::new();
    let mut broadcast = Map::new();
    for id in (1..=3).map(participant) {
        let (secret, package) = dkg::part1(id, 3, 2, OsRng).map_err(err)?;
        secrets.insert(id, secret);
        broadcast.insert(id, package);
    }
    let others = |id| {
        let mut packages = broadcast.clone();
        packages.remove(&id);
        packages
    };
    let mut round_two = Map::new();
    let mut inbox = Map::<Map<_>>::new();
    for (id, secret) in secrets {
        let (next, private) = dkg::part2(secret, &others(id)).map_err(err)?;
        round_two.insert(id, next);
        for (recipient, package) in private {
            inbox.entry(recipient).or_default().insert(id, package);
        }
    }
    let mut keys = Map::new();
    let mut common = None;
    for (id, secret) in round_two {
        let (key, public) =
            dkg::part3(&secret, &others(id), inbox.get(&id).ok_or(FAIL)?).map_err(err)?;
        if !public.has_even_y() {
            return Err(FAIL.into());
        }
        if common.as_ref().is_some_and(|previous| previous != &public) {
            return Err(FAIL.into());
        }
        common = Some(public);
        keys.insert(id, key);
    }
    let public = common.ok_or(FAIL)?;
    let ak = public.verifying_key().serialize().map_err(err)?;
    // Sample independent auxiliary viewing components. Keep only an FVK that
    // Orchard itself accepts. Seal it inside each participant backup.
    let mut bytes = Zeroizing::new([0u8; 96]);
    bytes[..32].copy_from_slice(&ak);
    for _ in 0..2048 {
        OsRng.fill_bytes(&mut bytes[32..]);
        if let Some(fvk) = FullViewingKey::from_bytes(&bytes) {
            return Ok((keys, public, fvk));
        }
    }
    Err(FAIL.into())
}

struct Effects;
impl Authorization for Effects {
    type TransparentAuth = <Unauthorized as Authorization>::TransparentAuth;
    type SaplingAuth = <Unauthorized as Authorization>::SaplingAuth;
    type OrchardAuth = EffectsOnly;
}

fn digest(bundle: &orchard::pczt::Bundle, expiry: u32) -> R<[u8; 32]> {
    let branch = branch_id_for(Network::Mainnet, 1);
    let tx = TransactionData::<Effects>::from_parts(
        TX_VERSION,
        branch,
        0,
        expiry.into(),
        None,
        None,
        None,
        bundle.extract_effects().map_err(err)?,
    );
    Ok(*signature_hash(&tx, &SignableInput::Shielded, &tx.digest(TxIdDigester)).as_ref())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Withdrawal {
    address: String,
    source: String,
    txid: String,
    expiry: u32,
}
fn check_source(rows: &[Withdrawal], address: &str, source: &str, tip: u32) -> R<()> {
    if rows
        .iter()
        .any(|r| r.source == source && r.address == address && tip <= r.expiry)
    {
        return Err(
            "A withdrawal was already authorized. Check the transaction and wait for expiry."
                .into(),
        );
    }
    Ok(())
}
struct Review {
    source: String,
    id: String,
    generation: u128,
    at: Instant,
    pair: Pair,
    note: orchard::Note,
    path: MerklePath,
    to: String,
    expiry: u32,
    fee: u64,
    tip: u32,
    hash: String,
}
#[derive(Default)]
pub(super) struct Session {
    quote: Arc<Mutex<Option<Review>>>,
    epoch: AtomicU64,
    busy: std::sync::atomic::AtomicBool,
}
impl Session {
    pub(super) fn clear(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        lock(&self.quote).take();
    }
    fn store(&self, epoch: u64, q: Review) -> R<()> {
        let mut g = lock(&self.quote);
        if self.epoch.load(Ordering::SeqCst) != epoch {
            return Err(STALE.into());
        }
        let weak = Arc::downgrade(&self.quote);
        let id = q.id.clone();
        std::thread::Builder::new()
            .spawn(move || {
                std::thread::sleep(LIFE);
                if let Some(arc) = weak.upgrade() {
                    let mut g = lock(&arc);
                    if g.as_ref().is_some_and(|q| q.id == id) {
                        g.take();
                    }
                }
            })
            .map_err(err)?;
        *g = Some(q);
        Ok(())
    }
}
fn tip_info(app: &App, g: u128) -> R<(RpcConfig, u32, String, [u8; 32])> {
    let guard = lock_for(&app.wallet, WALLET_WAIT)?;
    let w = guard
        .as_ref()
        .filter(|w| w.network() == MAIN)
        .ok_or(STALE)?;
    let s = w.sync_state();
    if !s.caught_up || !app.social.active(g) {
        return Err(STALE.into());
    }
    Ok((
        w.rpc_config().clone(),
        s.node_tip.ok_or(STALE)?,
        w.atomic_anchor().ok_or(STALE)?,
        w.synced_orchard_root().ok_or(STALE)?,
    ))
}
fn fee(target: u32) -> R<u64> {
    zip317_fee(
        MAIN,
        target,
        &Shape {
            orchard_spends: 1,
            orchard_outputs: 1,
            ..Shape::default()
        },
    )
    .map_err(err)
}
pub(super) fn run(app: &App, g: u128, a: Action) -> R<Value> {
    let s = &app.social.treasury;
    if matches!(a, Action::Cancel) {
        s.clear();
        return Ok(Value::Null);
    }
    if s.busy.swap(true, Ordering::SeqCst) {
        return Err("Treasury busy".into());
    }
    let _guard = super::Reset(&s.busy);
    let epoch = s.epoch.load(Ordering::SeqCst);
    let current = || {
        if app.social.active(g) && s.epoch.load(Ordering::SeqCst) == epoch {
            Ok(())
        } else {
            Err(LOCKED.to_string())
        }
    };
    current()?;
    if let Action::Receipts { address } = &a {
        if !super::promotion::canonical(MAIN, address) {
            return Err(FAIL.into());
        }
        let guard = lock(&app.social.vault);
        let v = guard
            .as_ref()
            .filter(|v| v.generation == g && v.network == "mainnet")
            .ok_or(LOCKED)?;
        let (ready, deposits) = super::promotion::receipts(v, address);
        let withdrawals: Vec<_> = v
            .data
            .treasury_log
            .iter()
            .filter(|r| r.address == *address)
            .rev()
            .map(|r| json!({"source":r.source,"txid":r.txid,"expiry":r.expiry}))
            .collect();
        return Ok(json!({"ready":ready,"deposits":deposits,"withdrawals":withdrawals}));
    }
    let old = lock(&s.quote).take();
    match a {
        Action::Create {
            passwords,
            approved: true,
        } => {
            let shares = create(passwords)?;
            current()?;
            Ok(json!({"shares":shares}))
        }
        Action::Restore { passwords, shares } => {
            let p = restore(shares, passwords)?;
            current()?;
            Ok(json!({"address":p.address(),"participants":p.participants}))
        }
        Action::Review {
            passwords,
            shares,
            txid,
            height,
            to,
        } => {
            let pair = restore(shares, passwords)?;
            let address = pair.address();
            if !super::promotion::canonical(MAIN, &to) || address == to || !zsocial::valid_id(&txid)
            {
                return Err("Check the Orchard address and deposit transaction ID".into());
            }
            let (cfg, tip, hash, root) = tip_info(app, g)?;
            {
                let guard = lock(&app.social.vault);
                let v = guard.as_ref().filter(|v| v.generation == g).ok_or(LOCKED)?;
                check_source(&v.data.treasury_log, &address, &txid, tip)?;
            }
            let target = tip
                .checked_add(1)
                .filter(|t| *t < 500_000_000)
                .ok_or(STALE)?;
            let expiry = expiry_for(MAIN, target, false).ok_or(STALE)?;
            let (note, path) =
                super::treasury_scan::scan(cfg, tip, &hash, &pair.fvk, height, &txid, current)?;
            if path.root(note.commitment().into()).to_bytes() != root
                || note.recipient() != pair.fvk.address_at(0u32, Scope::External)
            {
                return Err(STALE.into());
            }
            let total = note.value().inner();
            let fee = fee(target)?;
            let amount = total
                .checked_sub(fee)
                .filter(|x| *x >= zecnero_wallet::tx::DUST)
                .ok_or(FAIL)?;
            let mut nonce = [0; 32];
            OsRng.fill_bytes(&mut nonce);
            let id = hex::encode(nonce);
            let out = json!({"id":id,"address":address,"participants":pair.participants,"to":to,"txid":txid,"height":height,"amount":amount,"fee":fee,"total":total,"expiry":expiry});
            current()?;
            s.store(
                epoch,
                Review {
                    source: txid,
                    id,
                    generation: g,
                    at: Instant::now(),
                    pair,
                    note,
                    path,
                    to,
                    expiry,
                    fee,
                    tip,
                    hash,
                },
            )?;
            Ok(out)
        }
        Action::Send {
            id,
            approved: true,
            total,
            to,
        } => {
            let q = old.ok_or(STALE)?;
            if q.id != id
                || q.generation != g
                || q.at.elapsed() > LIFE
                || q.note.value().inner() != total
                || q.to != to
            {
                return Err(STALE.into());
            }
            let (cfg, tip, hash, root) = tip_info(app, g)?;
            if q.tip != tip
                || q.hash != hash
                || root != q.path.root(q.note.commitment().into()).to_bytes()
            {
                return Err(STALE.into());
            }
            let rpc = Rpc::new(cfg).map_err(err)?;
            let (address, source, expiry) = (q.pair.address(), q.source.clone(), q.expiry);
            let (bytes, txid) = build(q)?;
            let (_, best, anchor, _) = tip_info(app, g)?;
            if tip != best
                || hash != anchor
                || rpc.block_count().map_err(err)? != tip
                || rpc.block_hash(tip).map_err(err)? != hash
            {
                return Err(STALE.into());
            }
            current()?;
            // Persist manual authorization before the first possible network submission.
            // The receipt is not evidence that the node accepted it or it was mined.
            {
                let mut guard = lock(&app.social.vault);
                let v = guard
                    .as_mut()
                    .filter(|v| v.generation == g && v.network == "mainnet")
                    .ok_or(LOCKED)?;
                check_source(&v.data.treasury_log, &address, &source, tip)?;
                if s.epoch.load(Ordering::SeqCst) != epoch {
                    return Err(LOCKED.into());
                }
                let mut d = v.data.clone();
                d.treasury_log.push(Withdrawal {
                    address,
                    source,
                    txid: txid.clone(),
                    expiry,
                });
                v.save(&d)?;
                v.data = d;
            }
            current()?;
            if rpc
                .send_raw_transaction(&hex::encode(bytes), &txid)
                .as_ref()
                .ok()
                != Some(&txid)
            {
                return Err(format!(
                    "Broadcast unconfirmed. Check transaction {txid} before retrying"
                ));
            }
            app.worker.wake();
            Ok(json!({"txid":txid}))
        }
        _ => Err("Manual approval required".into()),
    }
}
// Build the entire transaction here. Commit both participants *before*
// selecting the spend randomizer. Rebind only the real PCZT action via the
// Orchard parser. The inputs and all outputs come from the local builder.
fn build(q: Review) -> R<(Vec<u8>, String)> {
    let branch = branch_id_for(MAIN, q.tip + 1);
    if branch != BranchId::Nu6_3
        || !TX_VERSION.valid_in_branch(branch)
        || q.fee != fee(q.tip + 1)?
        || expiry_for(MAIN, q.tip + 1, false) != Some(q.expiry)
    {
        return Err(STALE.into());
    }
    let version = bundle_version_for_branch(branch, orchard::ValuePool::Orchard).ok_or(FAIL)?;
    let total = q.note.value().inner();
    let amount = total.checked_sub(q.fee).ok_or(FAIL)?;
    let dest = orchard_receiver(MAIN, &q.to).map_err(err)?;
    let fvk = &q.pair.fvk;
    let mut builder = Builder::new(
        BundleType::DEFAULT,
        version,
        version.default_flags(),
        q.path.root(q.note.commitment().into()),
    )
    .map_err(err)?;
    builder
        .add_spend(fvk.clone(), q.note.clone(), q.path.clone())
        .map_err(err)?;
    let ovk = fvk.to_ovk(Scope::External);
    let mut memo = [0u8; 512];
    memo[0] = 0xf6;
    builder
        .add_output(Some(ovk.clone()), dest, NoteValue::from_raw(amount), memo)
        .map_err(err)?;
    let (mut b, meta) = builder.build_for_pczt(OsRng).map_err(err)?;
    let idx = meta.spend_action_index(0).ok_or(FAIL)?;
    let mut nonces = Map::new();
    let mut commitments = Map::new();
    for (id, k) in &q.pair.keys {
        let (nonce, c) = round1::commit(k.signing_share(), &mut OsRng);
        nonces.insert(*id, nonce);
        commitments.insert(*id, c);
    }
    let (params, seed) =
        RandomizedParams::new_from_commitments(q.pair.public.verifying_key(), &commitments, OsRng)
            .map_err(err)?;
    let a = &b.actions()[idx];
    let nf = *a.spend().nullifier();
    let spend = orchard::pczt::Spend::parse(
        nf.to_bytes(),
        params
            .randomized_verifying_key()
            .serialize()
            .map_err(err)?
            .try_into()
            .map_err(err)?,
        None,
        Some(q.note.recipient().to_raw_address_bytes()),
        Some(total),
        Some(q.note.rho().to_bytes()),
        Some(*q.note.rseed().as_bytes()),
        Some(fvk.to_bytes()),
        Some((q.path.position(), q.path.auth_path().map(|v| v.to_bytes()))),
        Some(params.randomizer().serialize().try_into().map_err(err)?),
        None,
        None,
        *a.spend().note_version(),
        BTreeMap::new(),
    )
    .map_err(err)?;
    let o = a.output();
    let encrypted = o.encrypted_note();
    let output = orchard::pczt::Output::parse(
        nf,
        o.cmx().to_bytes(),
        encrypted.epk_bytes,
        encrypted.enc_ciphertext.to_vec(),
        encrypted.out_ciphertext.to_vec(),
        o.recipient().as_ref().map(|r| r.to_raw_address_bytes()),
        o.value().as_ref().map(|n| n.inner()),
        o.rseed().as_ref().map(|r| *r.as_bytes()),
        None,
        None,
        None,
        *o.note_version(),
        BTreeMap::new(),
    )
    .map_err(err)?;
    let action = orchard::pczt::Action::parse(
        a.cv_net().to_bytes(),
        spend,
        output,
        a.rcv().as_ref().map(|x| x.to_bytes()),
    )
    .map_err(err)?;
    b.actions_mut()[idx] = action;
    b.verify_cross_address_restriction().map_err(err)?;
    for a in b.actions() {
        a.verify_cv_net().map_err(err)?;
        a.output().verify_note_commitment(a.spend()).map_err(err)?;
    }
    let spend = b.actions()[idx].spend();
    spend.verify_nullifier(Some(fvk)).map_err(err)?;
    spend.verify_rk(Some(fvk)).map_err(err)?;
    let h = digest(&b, q.expiry)?;
    b.finalize_io(h, OsRng).map_err(err)?;
    let package = SigningPackage::new(commitments, &h);
    let mut signatures = Map::new();
    for (id, k) in &q.pair.keys {
        let nonce = nonces.remove(id).ok_or(FAIL)?;
        let share = frost_rerandomized::sign_with_randomizer_seed(&package, &nonce, k, &seed)
            .map_err(err)?;
        signatures.insert(*id, share);
    }
    let sig = frost_rerandomized::aggregate(&package, &signatures, &q.pair.public, &params)
        .map_err(err)?;
    let bytes: [u8; 64] = sig.serialize().map_err(err)?.try_into().map_err(err)?;
    b.actions_mut()[idx]
        .apply_signature(h, Signature::<SpendAuth>::from(bytes))
        .map_err(err)?;
    let circuit = version.circuit_version();
    b.create_proof(&ProvingKey::build(circuit), OsRng)
        .map_err(err)?;
    let auth = b
        .extract::<zcash_protocol::value::ZatBalance>()
        .map_err(err)?
        .ok_or(FAIL)?
        .apply_binding_signature(h, OsRng)
        .ok_or(FAIL)?;
    auth.verify_proof(&VerifyingKey::build(circuit))
        .map_err(err)?;
    auth.binding_validating_key()
        .verify(&h, auth.authorization().binding_signature())
        .map_err(err)?;
    if i64::from(*auth.value_balance()) != q.fee as i64 {
        return Err(FAIL.into());
    }
    let tx = TransactionData::<Authorized>::from_parts(
        TX_VERSION,
        branch,
        0,
        q.expiry.into(),
        None,
        None,
        None,
        Some(auth),
    )
    .freeze()
    .map_err(err)?;
    let mut wire = Vec::new();
    tx.write(&mut wire).map_err(err)?;
    let check = Transaction::read(wire.as_slice(), branch).map_err(err)?;
    if check.txid() != tx.txid()
        || u32::from(check.expiry_height()) != q.expiry
        || check.consensus_branch_id() != branch
    {
        return Err(FAIL.into());
    }
    let bundle = check.orchard_bundle().ok_or(FAIL)?;
    for a in bundle.actions().iter() {
        a.rk().verify(&h, a.authorization()).map_err(err)?;
    }
    let outputs = bundle.recover_outputs_with_ovks(&[ovk]);
    let [(i, _, note, addr, text)] = outputs.as_slice() else {
        return Err(FAIL.into());
    };
    if *addr != dest
        || note.recipient() != dest
        || note.value().inner() != amount
        || *text != memo
        || orchard::note::ExtractedNoteCommitment::from(note.commitment())
            != *bundle.actions()[*i].cmx()
    {
        return Err(FAIL.into());
    }
    Ok((wire, tx.txid().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use incrementalmerkletree::Hashable;
    use orchard::tree::MerkleHashOrchard;
    #[test]
    fn prior_approval_blocks_the_same_deposit_through_expiry() {
        let rows = [Withdrawal {
            address: "treasury".into(),
            source: "source".into(),
            txid: "withdrawal".into(),
            expiry: 200,
        }];
        assert!(check_source(&rows, "treasury", "source", 200).is_err());
        assert!(check_source(&rows, "treasury", "source", 201).is_ok());
        assert!(check_source(&rows, "treasury", "other", 199).is_ok());
        assert!(check_source(&rows, "other", "source", 199).is_ok());
    }
    #[test]
    fn mainnet_ephemeral_share_restore_and_local_two_of_three_with_real_proof() {
        // No wallet, network, or file system. Synthetic input with a one-leaf witness.
        let pw: [String; 3] = std::array::from_fn(|i| format!("ephemeral test credentials {i}"));
        let shares = create(pw.clone()).unwrap();
        assert!(shares
            .iter()
            .all(|s| s.starts_with(PREFIX) && s.len() < 8192));
        let pair = |a: usize, b: usize| {
            restore(
                [shares[a].clone(), shares[b].clone()],
                [pw[a].clone(), pw[b].clone()],
            )
        };
        let p = pair(1, 2).unwrap();
        assert_eq!(p.address(), pair(0, 1).unwrap().address());
        assert_eq!(p.address(), pair(2, 0).unwrap().address());
        assert!(super::super::promotion::canonical(MAIN, &p.address()));
        assert!(pair(1, 1).is_err());
        assert!(restore(
            [shares[0].clone(), shares[1].clone()],
            [pw[1].clone(), pw[2].clone()]
        )
        .is_err());
        let mut bad = shares[1].clone();
        bad.replace_range(
            100..101,
            if &shares[1][100..101] == "1" {
                "2"
            } else {
                "1"
            },
        );
        assert!(open(&pw[1], &bad).is_err());
        assert!(create(std::array::from_fn(|_| pw[0].clone())).is_err());
        let f = &p.fvk;
        let branch = branch_id_for(MAIN, 9001);
        let version = bundle_version_for_branch(branch, orchard::ValuePool::Orchard).unwrap();
        let mut builder = Builder::new(
            BundleType::DEFAULT,
            version,
            version.default_flags(),
            orchard::Anchor::empty_tree(),
        )
        .unwrap();
        builder
            .add_output(
                None,
                f.address_at(0u32, Scope::External),
                NoteValue::from_raw(200_000),
                [0u8; 512],
            )
            .unwrap();
        let (payment, _) = builder.build_for_pczt(OsRng).unwrap();
        let effects = payment.extract_effects::<i64>().unwrap().unwrap();
        let (_, _, note, _, _) = effects
            .decrypt_outputs_with_keys(&[f.to_ivk(Scope::External)])
            .pop()
            .unwrap();
        let path = MerklePath::from_parts(
            0,
            std::array::from_fn(|i| MerkleHashOrchard::empty_root((i as u8).into())),
        );
        let dest = zecnero_wallet::orchard_pool::OrchardKeys::from_seed(MAIN, &[0x98; 64])
            .unwrap()
            .address(0)
            .unwrap();
        let to = encode_orchard_only(MAIN, &dest);
        let fee = fee(9001).unwrap();
        assert_eq!(fee, 10_000);
        let q = Review {
            source: "aa".repeat(32),
            id: "offline".into(),
            at: Instant::now(),
            generation: 0,
            note,
            path,
            tip: 9000,
            hash: String::new(),
            pair: p,
            fee,
            to,
            expiry: expiry_for(MAIN, 9001, false).unwrap(),
        };
        let (wire, id) = build(q).unwrap();
        let tx = Transaction::read(wire.as_slice(), branch).unwrap();
        assert_eq!(tx.txid().to_string(), id);
        assert_eq!(
            i64::from(*tx.orchard_bundle().unwrap().value_balance()),
            fee as i64
        );
    }
}
