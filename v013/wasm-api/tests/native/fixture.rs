//! Standalone offline fixture generator, linked against the native wallet.
//! The common BIP-39 vector and the synthetic commitment are for tests only.
use orchard::{
    note::{NoteVersion, RandomSeed, Rho},
    tree::MerkleHashOrchard,
    value::NoteValue,
};
use zecnero_wallet::{
    keys::SeedPhrase,
    orchard_pool::{self, OrchardKeys, OrchardNoteRec, OrchardTree, OrchardWitness},
    sapling::{SaplingState, ScanPoint},
    Network,
};

fn main() {
    let words="abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    let seed = SeedPhrase::parse(words).unwrap().to_seed();
    let ok = OrchardKeys::from_seed(Network::Mainnet, &seed[..]).unwrap();
    let rho = Rho::from_bytes(&[1; 32]).unwrap();
    let random = (0u8..=255)
        .find_map(|i| RandomSeed::from_bytes([i; 32], &rho).into_option())
        .unwrap();
    let note = orchard::Note::from_parts(
        ok.address(0).unwrap(),
        NoteValue::from_raw(5_000_000),
        rho,
        random,
        NoteVersion::V2,
    )
    .unwrap();
    let mut t = OrchardTree::empty();
    t.append(MerkleHashOrchard::from_cmx(&note.commitment().into()))
        .unwrap();
    let mut record = OrchardNoteRec::new(
        "cd".repeat(32),
        0,
        200,
        &note,
        false,
        note.nullifier(&ok.fvk).to_bytes(),
        &[0; 512],
    );
    record.witness = orchard_pool::witness_hex(&OrchardWitness::from_tree(t.clone()).unwrap());
    let mut scan = SaplingState::new(200);
    scan.tip = Some(ScanPoint {
        height: 200,
        block_hash: "ab".repeat(32),
        tree: "000000".into(),
        notes: vec![],
        orchard_tree: orchard_pool::tree_hex(&t),
        orchard_notes: vec![record],
    });
    let disk = serde_json::json!({"version":1,"phrase":words,"alias":"test-only","scan":scan,"pending":[]});
    println!("{disk}");
}
