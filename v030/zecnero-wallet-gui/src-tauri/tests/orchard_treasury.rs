//! Offline-only Orchard treasury exercise. No key files or network access.
//! All three participants run in one process for interoperability tests only.

use frost_rerandomized::{RandomizedParams, Randomizer};
use incrementalmerkletree::Hashable;
use orchard::{
    builder::{Builder, BundleType},
    bundle::{BundleVersion, EffectsOnly},
    circuit::{ProvingKey, VerifyingKey},
    keys::{FullViewingKey, Scope},
    primitives::redpallas::{Signature, SpendAuth},
    tree::{MerkleHashOrchard, MerklePath},
    value::NoteValue,
    Anchor,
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
fn ceremony() -> (Map<KeyPackage>, PublicKeyPackage, FullViewingKey) {
    let mut secrets = Map::new();
    let mut broadcast = Map::new();
    for id in (1..=3).map(participant) {
        let (secret, package) = dkg::part1(id, 3, 2, OsRng).unwrap();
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
        let (next, private) = dkg::part2(secret, &others(id)).unwrap();
        round_two.insert(id, next);
        for (recipient, package) in private {
            inbox.entry(recipient).or_default().insert(id, package);
        }
    }
    let mut keys = Map::new();
    let mut common = None;
    for (id, secret) in round_two {
        let (key, public) = dkg::part3(&secret, &others(id), &inbox[&id]).unwrap();
        assert!(public.has_even_y());
        assert!(common.as_ref().is_none_or(|previous| previous == &public));
        common = Some(public);
        keys.insert(id, key);
    }
    let public = common.unwrap();
    let ak = public.verifying_key().serialize().unwrap();
    // Sample disposable auxiliary viewing components. Keep only an FVK that
    // Orchard itself accepts. Never encode a network address or save this FVK.
    let mut bytes = Zeroizing::new([0u8; 96]);
    bytes[..32].copy_from_slice(&ak);
    for _ in 0..2048 {
        OsRng.fill_bytes(&mut bytes[32..]);
        if let Some(fvk) = FullViewingKey::from_bytes(&bytes) {
            return (keys, public, fvk);
        }
    }
    panic!("failed to sample disposable viewing components")
}

struct Effects;
impl Authorization for Effects {
    type TransparentAuth = <Unauthorized as Authorization>::TransparentAuth;
    type SaplingAuth = <Unauthorized as Authorization>::SaplingAuth;
    type OrchardAuth = EffectsOnly;
}

// Match Zecnero's patched consensus parameters and the wallet's v5 envelope.
// The upstream chain's suggested transaction version is different.
fn version() -> BundleVersion {
    let branch = branch_id_for(Network::Mainnet, 1);
    assert_eq!(branch, BranchId::Nu6_3);
    assert!(TX_VERSION.valid_in_branch(branch));
    bundle_version_for_branch(branch, orchard::ValuePool::Orchard).unwrap()
}

fn digest(bundle: &orchard::pczt::Bundle, expiry: u32) -> [u8; 32] {
    let branch = branch_id_for(Network::Mainnet, 1);
    let tx = TransactionData::<Effects>::from_parts(
        TX_VERSION,
        branch,
        0,
        expiry.into(),
        None,
        None,
        None,
        bundle.extract_effects().unwrap(),
    );
    *signature_hash(&tx, &SignableInput::Shielded, &tx.digest(TxIdDigester)).as_ref()
}

fn fixture(fvk: &FullViewingKey) -> (orchard::pczt::Bundle, usize) {
    let addr = fvk.address_at(0u32, Scope::External);
    // The incoming output is synthetic. Scan its real Orchard ciphertext
    // with the group IVK before constructing the spending witness.
    let v = version();
    let mut incoming = Builder::new(
        BundleType::DEFAULT,
        v,
        v.default_flags(),
        Anchor::empty_tree(),
    )
    .unwrap();
    incoming
        .add_output(None, addr, NoteValue::from_raw(200_000), [0u8; 512])
        .unwrap();
    let (payment, meta) = incoming.build_for_pczt(OsRng).unwrap();
    let effects = payment.extract_effects::<i64>().unwrap().unwrap();
    let mut found = effects.decrypt_outputs_with_keys(&[fvk.to_ivk(Scope::External)]);
    assert_eq!(found.len(), 1);
    let (output_index, _, note, recipient, _) = found.pop().unwrap();
    assert_eq!(Some(output_index), meta.output_action_index(0));
    assert!(addr == recipient);
    assert_eq!(note.value().inner(), 200_000);
    assert!(effects
        .decrypt_outputs_with_keys(&[fvk.to_ivk(Scope::Internal)])
        .is_empty());
    // A one-leaf fixture tree is deliberately unrelated to any live chain.
    let path = MerklePath::from_parts(
        0,
        std::array::from_fn(|i| MerkleHashOrchard::empty_root((i as u8).into())),
    );
    let anchor = path.root(note.commitment().into());
    let version = version();
    let mut builder = Builder::new(
        BundleType::DEFAULT,
        version,
        version.default_flags(),
        anchor,
    )
    .unwrap();
    builder.add_spend(fvk.clone(), note, path).unwrap();
    builder
        .add_output(
            None,
            fvk.address_at(1u32, Scope::Internal),
            NoteValue::from_raw(180_000),
            [0u8; 512],
        )
        .unwrap();
    let (mut bundle, meta) = builder.build_for_pczt(OsRng).unwrap();
    let index = meta.spend_action_index(0).unwrap();
    bundle.verify_cross_address_restriction().unwrap();
    for action in bundle.actions() {
        action.verify_cv_net().unwrap();
        action
            .output()
            .verify_note_commitment(action.spend())
            .unwrap();
    }
    let spend = bundle.actions()[index].spend();
    spend.verify_nullifier(Some(fvk)).unwrap();
    spend.verify_rk(Some(fvk)).unwrap();
    let h = digest(&bundle, 100);
    bundle.finalize_io(h, OsRng).unwrap();
    (bundle, index)
}

// Orchard has already sampled alpha with OsRng for this exact PCZT action.
// The seed-based API would pick a different rk. Use the library's compatibility
// API for this offline check only. Do not accept externally chosen randomizers.
#[allow(deprecated)]
fn authorize(
    keys: &Map<KeyPackage>,
    public: &PublicKeyPackage,
    pair: [u16; 2],
    bundle: &orchard::pczt::Bundle,
    index: usize,
) -> Signature<SpendAuth> {
    let id = pair.map(participant);
    assert_ne!(id[0], id[1]);
    let h = digest(bundle, 100);
    let alpha = bundle.actions()[index].spend().alpha().unwrap();
    let randomizer = Randomizer::from_scalar(alpha);
    let params = RandomizedParams::from_randomizer(public.verifying_key(), randomizer);
    let mut nonces = Map::new();
    let mut commitments = Map::new();
    for who in id {
        let (secret, commitment) = round1::commit(keys[&who].signing_share(), &mut OsRng);
        nonces.insert(who, secret);
        commitments.insert(who, commitment);
    }
    let request = SigningPackage::new(commitments, &h);
    let mut shares = Map::new();
    for who in id {
        let nonce = nonces.remove(&who).unwrap();
        let share = frost_rerandomized::sign(&request, &nonce, &keys[&who], randomizer).unwrap();
        shares.insert(who, share);
        if shares.len() == 1 {
            assert!(frost_rerandomized::aggregate(&request, &shares, public, &params).is_err());
        }
    }
    let duplicate = Map::from([(id[0], shares[&id[0]]), (id[1], shares[&id[0]])]);
    assert!(frost_rerandomized::aggregate(&request, &duplicate, public, &params).is_err());
    let signed = frost_rerandomized::aggregate(&request, &shares, public, &params).unwrap();
    let bytes: [u8; 64] = signed.serialize().unwrap().try_into().unwrap();
    Signature::from(bytes)
}

#[test]
fn any_two_authorize_but_one_duplicate_changed_expiry_and_replay_fail() {
    let (keys, public, fvk) = ceremony();
    for pair in [[1, 2], [1, 3], [2, 3]] {
        let (mut bundle, index) = fixture(&fvk);
        let h = digest(&bundle, 100);
        let changed = digest(&bundle, 101);
        assert_ne!(h, changed);
        let sig = authorize(&keys, &public, pair, &bundle, index);
        let (mut other, other_index) = fixture(&fvk);
        assert!(other.actions_mut()[other_index]
            .apply_signature(h, sig.clone())
            .is_err());
        let action = &mut bundle.actions_mut()[index];
        assert!(action.apply_signature(changed, sig.clone()).is_err());
        assert!(action.spend().spend_auth_sig().is_none());
        action.apply_signature(h, sig).unwrap();
    }
}

#[test]
fn threshold_spend_completes_an_offline_orchard_proof_and_binding_signature() {
    let (keys, public, fvk) = ceremony();
    let (mut bundle, index) = fixture(&fvk);
    let h = digest(&bundle, 100);
    let sig = authorize(&keys, &public, [1, 3], &bundle, index);
    bundle.actions_mut()[index].apply_signature(h, sig).unwrap();
    let circuit = version().circuit_version();
    bundle
        .create_proof(&ProvingKey::build(circuit), OsRng)
        .unwrap();
    let authorized = bundle
        .extract::<zcash_protocol::value::ZatBalance>()
        .unwrap()
        .unwrap()
        .apply_binding_signature(h, OsRng)
        .unwrap();
    authorized
        .verify_proof(&VerifyingKey::build(circuit))
        .unwrap();
    assert_eq!(i64::from(*authorized.value_balance()), 20_000);
    authorized
        .binding_validating_key()
        .verify(&h, authorized.authorization().binding_signature())
        .unwrap();
    let branch = branch_id_for(Network::Mainnet, 1);
    let tx = TransactionData::<Authorized>::from_parts(
        TX_VERSION,
        branch,
        0,
        100u32.into(),
        None,
        None,
        None,
        Some(authorized),
    )
    .freeze()
    .unwrap();
    let mut wire = Vec::new();
    tx.write(&mut wire).unwrap();
    let read = Transaction::read(wire.as_slice(), branch).unwrap();
    assert_eq!(read.txid(), tx.txid());
    assert_eq!(read.consensus_branch_id(), branch);
    let parsed = read.orchard_bundle().unwrap();
    for a in parsed.actions().iter() {
        a.rk().verify(&h, a.authorization()).unwrap();
    }
    let change = parsed.decrypt_outputs_with_keys(&[fvk.to_ivk(Scope::Internal)]);
    assert_eq!(change.len(), 1);
    assert_eq!(change[0].2.value().inner(), 180_000);
}
