//! Offline projection tests. All signers, wallets and addresses are disposable.
//! No network calls, spending, or access to the installed application's profile.
use super::super::{tests::Scratch, valid_profile};
use super::*;
use zecnero_wallet::{
    orchard_pool::{encode_unified, OrchardKeys},
    RpcConfig, SeedPhrase,
};
use zsocial::Draft;

const RT: &str = "regtest";
const DAY: u64 = 86_400;
const T: u64 = DAY * 19_000 + 100;
const PASS: &str = "isolated test wallet only";
const SELLER: [u8; 32] = [41; 32];
const BUYER: [u8; 32] = [42; 32];
const OTHER: [u8; 32] = [43; 32];

fn draft(kind: &str, target: &str, text: &str) -> Draft {
    Draft {
        kind: kind.into(),
        target: target.into(),
        text: text.into(),
        ..Default::default()
    }
}

fn signed(seed: &[u8; 32], seq: u64, kind: &str, target: &str, text: &str) -> Event {
    Event::sign(seed, RT, T, seq, draft(kind, target, text)).unwrap()
}

fn mint(seed: &[u8; 32], seq: u64) -> Event {
    signed(seed, seq, "zmint", "", &"1234abcd".repeat(128))
}

// Construct the serialized index as the encrypted vault would contain it.
// Cursor and expiry are intentionally private to the block reader.
fn index(first: u32, tip: u32) -> Index {
    serde_json::from_value(json!({
        "enabled":true, "reserved":0, "entries":[], "tip":tip,
        "cursor":{"first":first,"last":tip,"floor":first,"before":"","hash":""}
    }))
    .unwrap()
}

fn include(i: &mut Index, event: &Event, height: u32) {
    i.entries.push(
        serde_json::from_value(json!({
            "event": event, "height":height, "included":T + u64::from(height), "expiry":null
        }))
        .unwrap(),
    );
}

fn offline(dir: &Scratch, network: Network) -> Wallet {
    // Explicit birthday prevents the tip probe performed by Wallet::create.
    Wallet::restore_without_sync(
        &dir.0.join("empty.wallet"),
        PASS,
        SeedPhrase::generate().phrase(),
        network,
        RpcConfig::own_node(network),
        Some(1),
    )
    .unwrap()
}

fn address(network: Network) -> String {
    address_from_seed(network, &rand::random::<[u8; 32]>())
}

fn address_from_seed(network: Network, seed: &[u8; 32]) -> String {
    let keys = OrchardKeys::from_seed(network, seed).unwrap();
    encode_unified(network, &keys.address(0).unwrap(), None, None).unwrap()
}

fn ask(asset: &str, seq: u64) -> Event {
    let e = signed(
        &SELLER,
        seq,
        "zask",
        asset,
        &format!("125000000|{}", address(Network::Regtest)),
    );
    assert!(valid_profile(&e));
    e
}

#[test]
fn published_progress_is_a_floor_for_the_same_account_only() {
    let dir = Scratch::new();
    let path = dir.0.join("social.vault");
    let app = App::new(dir.0.clone());
    let mut v = Vault::open(&path, RT, PASS).unwrap();
    let own = mint(&v.seed, 1);
    let other = mint(&OTHER, 1);
    let level = signed(&v.seed, 2, "zlevel", &own.id, "75");
    let outsider = signed(&OTHER, 2, "zlevel", &other.id, "180");
    let mut forged = signed(&v.seed, 3, "zlevel", &own.id, "76");
    forged.text = "180".to_string();
    v.chain = index(1, 8);
    v.chain.growth.seconds = 901;
    v.chain.growth.day = zsocial::now() / 86400;
    v.chain.growth.today = 99;
    include(&mut v.chain, &own, 1);
    include(&mut v.chain, &other, 2);
    include(&mut v.chain, &outsider, 3);
    include(&mut v.chain, &forged, 4);
    assert_eq!(summary(&v)["seconds"], 901);
    include(&mut v.chain, &level, 5);
    v.chain.entries.last_mut().unwrap().height = None;
    assert_eq!(summary(&v)["seconds"], 901);
    v.chain.entries.last_mut().unwrap().height = Some(5);
    v.chain.tip += 1;
    assert_eq!(summary(&v)["seconds"], 901);
    v.chain.tip -= 1;
    assert_eq!(summary(&v)["seconds"], 4500);
    let generation = v.generation;
    *lock(&app.social.vault) = Some(v);
    for _ in 0..2 {
        let state = pulse(&app, generation).unwrap();
        assert_eq!(state["seconds"], 4500);
        assert_eq!(state["today"], 99);
    }
    lock(&app.social.vault).take();
    let mut v = Vault::open(&path, RT, PASS).unwrap();
    assert_eq!(v.chain.growth.seconds, 4500);
    v.chain.growth.seconds = 4517;
    assert_eq!(summary(&v)["seconds"], 4517);
}

#[test]
fn real_mail_proof_requires_correct_owner_network_and_confirmed_history() {
    let dir = Scratch::new();
    let wallet = offline(&dir, Network::Regtest);
    let mut v = Vault::open(&dir.0.join("social.vault"), RT, PASS).unwrap();
    let m = mint(&v.seed, 1);
    assert_eq!(hex::decode(&m.text).unwrap().len(), 512);
    v.chain = index(1, 20);
    include(&mut v.chain, &m, 1);
    assert!(owns(&v, &m.id));
    v.chain.tip += 1;
    assert!(!owns(&v, &m.id));
    v.chain.tip -= 1;
    assert!(wallet.mail_z_proof(&v.me, &m.id).is_err());
    let card = wallet.mail_identity_create("test-mail").unwrap();
    let fp = zecnero_wallet::mail_identity::verify_card(&card).unwrap();
    let proof = wallet.mail_z_proof(&v.me, &m.id).unwrap();
    let body = serde_json::to_string(&proof).unwrap();
    assert!(!body.contains(&card.payload.reply_address));
    assert!(!body.contains(&card.payload.alias));
    let bind = signed(&v.seed, 2, "zbind", &m.id, &body);
    assert!(valid_profile(&bind));
    assert!(check(&v, &bind, &wallet).is_ok());
    include(&mut v.chain, &bind, 2);
    let mut state = Registry::load(&v.chain, RT);
    assert_eq!(state.assets[&m.id].mail, card.payload.public_key);
    assert_eq!(state.assets[&m.id].fingerprint, fp);
    let cards = mail_cards(&v);
    assert_eq!(cards.as_array().unwrap().len(), 1);
    assert_eq!(cards[0]["fingerprint"], fp);
    assert_eq!(cards[0]["key"], proof.key);
    assert_eq!(cards[0]["id"], m.id);
    assert_eq!(cards[0]["pixels"], m.text);
    v.chain.tip += 1;
    assert_eq!(mail_cards(&v), json!([]));
    v.chain.tip -= 1;

    let copied = signed(&BUYER, 1, "zbind", &m.id, &body);
    assert!(!valid_profile(&copied));
    let m2 = mint(&v.seed, 3);
    assert!(!valid_profile(&signed(&v.seed, 4, "zbind", &m2.id, &body)));
    assert!(state.apply(&m2, 3, T));
    let next = serde_json::to_string(&wallet.mail_z_proof(&v.me, &m2.id).unwrap()).unwrap();
    assert!(state.apply(&signed(&v.seed, 4, "zbind", &m2.id, &next), 4, T));
    assert!(state.assets[&m.id].mail.is_empty());
    assert_eq!(state.assets[&m2.id].fingerprint, fp);
    assert!(!state.apply(&signed(&BUYER, 2, "zunbind", &m2.id, ""), 5, T));
    assert!(state.apply(&signed(&v.seed, 5, "zunbind", &m2.id, ""), 5, T));
    assert!(state.assets[&m2.id].fingerprint.is_empty());

    v.chain.growth.seconds = 600;
    let level = signed(&v.seed, 3, "zlevel", &m.id, "10");
    assert!(check(&v, &level, &wallet).is_ok());
    let inflated = signed(&v.seed, 4, "zlevel", &m.id, "11");
    assert_eq!(check(&v, &inflated, &wallet).unwrap_err(), STALE);
    include(&mut v.chain, &level, 6);
    v.chain.entries.last_mut().unwrap().height = None;
    assert_eq!(check(&v, &level, &wallet).unwrap_err(), WAIT);
    assert!(Registry::load(&v.chain, RT).minutes.is_empty());
}

#[test]
fn forged_unconfirmed_and_replayed_records_do_not_gain_control() {
    let m = mint(&SELLER, 1);
    let mut i = index(1, 10);
    let mut forged = m.clone();
    forged.signature = "00".repeat(64);
    include(&mut i, &forged, 1);
    let future = Event::sign(
        &SELLER,
        RT,
        T + 600,
        4,
        draft("zmint", "", &"f0".repeat(512)),
    )
    .unwrap();
    include(&mut i, &future, 1);
    let other = mint(&OTHER, 1);
    include(&mut i, &other, 2);
    i.entries.last_mut().unwrap().height = None;
    assert!(Registry::load(&i, RT).assets.is_empty());
    assert!(Event::sign(&SELLER, RT, T, 1, draft("zmint", "", &"a".repeat(1023))).is_err());
    assert!(Event::sign(&SELLER, RT, T, 1, draft("zmint", "", &"AA".repeat(512))).is_err());
    let blank = signed(&SELLER, 2, "zmint", "", &"0".repeat(1024));
    include(&mut i, &blank, 3);
    include(&mut i, &m, 4);
    include(&mut i, &m, 5);
    let mut r = Registry::load(&i, RT);
    assert_eq!(r.assets.len(), 1);
    assert_eq!(r.assets[&m.id].height, 4);
    assert!(Registry::load(&i, "testnet").assets.is_empty());
    assert!(!r.apply(&signed(&OTHER, 2, "zpick", &m.id, ""), 6, T));
    assert!(!r.apply(&signed(&OTHER, 3, "zlevel", &m.id, "1"), 7, T));
    let publish = signed(&SELLER, 3, "zlevel", &m.id, "60");
    assert!(!r.apply(&publish, 4, T));
    assert!(r.apply(&publish, 6, T));
    assert!(!r.apply(&publish, 7, T));
    assert!(!r.apply(&signed(&SELLER, 4, "zlevel", &m.id, "59"), 8, T));
    assert_eq!(r.minutes[&m.author], 60);
    for value in ["0", "1.5", "0001", "192001", "-5"] {
        assert!(Event::sign(&SELLER, RT, T, 5, draft("zlevel", &m.id, value)).is_err());
    }
}

#[test]
fn listing_bid_and_lock_can_only_be_cancelled_by_the_authorized_party() {
    let mut r = Registry::default();
    let m = mint(&SELLER, 1);
    let id = &m.id;
    let first = ask(id, 2);
    let second = ask(id, 4);
    let bad = signed(
        &SELLER,
        7,
        "zask",
        id,
        &format!("125000000|{}", address(Network::Mainnet)),
    );
    assert!(!valid_profile(&bad));
    assert!(r.apply(&m, 1, T));
    assert!(!r.apply(&signed(&BUYER, 1, "zask", id, &first.text), 2, T));
    assert!(r.apply(&first, 2, T));
    assert!(!r.apply(&second, 3, T));
    assert!(!r.apply(&signed(&OTHER, 1, "zdrop", id, &first.id), 3, T));
    assert!(r.apply(&signed(&SELLER, 3, "zdrop", id, &first.id), 3, T));
    assert!(r.assets[id].offer.is_none());
    assert!(r.apply(&second, 4, T));
    assert!(!r.apply(&signed(&BUYER, 2, "zbid", id, &first.id), 5, T));
    assert!(!r.apply(&signed(&SELLER, 5, "zbid", id, &second.id), 5, T));
    let b = signed(&BUYER, 3, "zbid", id, &second.id);
    assert!(r.apply(&b, 5, T));
    assert!(!r.apply(&signed(&BUYER, 4, "zbid", id, &second.id), 6, T));
    assert!(!r.apply(&signed(&OTHER, 2, "zdrop", id, &b.id), 6, T));
    assert!(r.apply(&signed(&BUYER, 5, "zdrop", id, &b.id), 6, T));
    assert!(!r.apply(&signed(&SELLER, 6, "zlock", id, &b.id), 7, T));
    let b = signed(&BUYER, 6, "zbid", id, &second.id);
    assert!(r.apply(&b, 7, T));
    let lock = signed(&SELLER, 8, "zlock", id, &b.id);
    assert!(r.apply(&lock, 8, T));
    assert!(!r.apply(&signed(&OTHER, 3, "zbid", id, &second.id), 9, T));
    assert!(!r.apply(&signed(&SELLER, 9, "zdrop", id, &lock.id), 9, T));
    assert!(!r.apply(&signed(&OTHER, 4, "zdrop", id, &lock.id), 9, T));
    assert!(r.apply(&signed(&BUYER, 7, "zdrop", id, &lock.id), 9, T));
    assert!(r.assets[id].offer.is_none());
    assert_eq!(r.assets[id].owner, m.author);
    assert!(!r.apply(&signed(&SELLER, 10, "zfill", id, &lock.id), 12, T));
    assert!(r.trades.is_empty());
}

#[test]
fn confirmed_handoff_is_ordered_and_does_not_sell_account_history() {
    // Test the public signed ledger, not a claim that an Orchard payment occurred.
    let m = mint(&SELLER, 1);
    let id = &m.id;
    let dir = Scratch::new();
    let w = offline(&dir, Network::Regtest);
    w.mail_identity_create("seller").unwrap();
    let proof = serde_json::to_string(&w.mail_z_proof(&m.author, id).unwrap()).unwrap();
    let bind = signed(&SELLER, 2, "zbind", id, &proof);
    let level = signed(&SELLER, 3, "zlevel", id, "15");
    let ask = ask(id, 4);
    let bid = signed(&BUYER, 1, "zbid", id, &ask.id);
    let lock = signed(&SELLER, 5, "zlock", id, &bid.id);
    let fill = signed(&SELLER, 6, "zfill", id, &lock.id);
    let mut i = index(1, 10);
    for (h, e) in [
        (6, &lock),
        (5, &bid),
        (4, &ask),
        (3, &level),
        (2, &bind),
        (1, &m),
    ] {
        include(&mut i, e, h);
    }
    let mut r = Registry::load(&i, RT);
    assert!(!r.assets[id].mail.is_empty());
    let o = r.assets[id].offer.as_ref().unwrap();
    assert_eq!(o.lock, lock.id);
    assert_eq!(o.buyer, bid.author);
    assert!(o.bids.is_empty());
    assert!(!r.apply(&fill, 7, T));
    assert!(!r.apply(&signed(&BUYER, 2, "zfill", id, &lock.id), 8, T));
    assert!(!r.apply(&signed(&SELLER, 7, "zfill", id, &bid.id), 8, T));
    include(&mut i, &fill, 8);
    let mut r = Registry::load(&i, RT);
    let a = &r.assets[id];
    assert_eq!(a.owner, bid.author);
    assert_eq!(a.creator, m.author);
    assert_eq!(a.transfers, 1);
    assert!(a.offer.is_none() && a.mail.is_empty() && a.fingerprint.is_empty());
    assert_eq!(r.primary.get(&bid.author), Some(id));
    assert!(!r.primary.contains_key(&m.author));
    assert_eq!(r.minutes[&m.author], 15);
    assert!(!r.minutes.contains_key(&bid.author));
    assert_eq!(r.trades.len(), 1);
    assert_eq!(r.trades[0]["price"], "125000000");
    assert_eq!(r.trades[0]["time"], T + 8);
    assert!(!r.apply(&fill, 9, T));
    assert!(!r.apply(&bind, 10, T));
    assert_eq!(r.trades.len(), 1);
    i.entries.pop(); // the fill was disconnected
    assert_eq!(Registry::load(&i, RT).assets[id].owner, m.author);
}

#[test]
fn mainnet_atomic_is_off_until_opted_in_and_never_persists() {
    let dir = Scratch::new();
    let w = offline(&dir, Network::Mainnet);
    let file = dir.0.join("mainnet.vault");
    let mut v = Vault::open(&file, "mainnet", PASS).unwrap();
    v.chain = index(8356, 8400);
    assert_eq!(summary(&v)["atomic"]["enabled"], false);
    assert_eq!(
        atomic::require(&v, &w).unwrap_err(),
        "Enable atomic orders for this session first"
    );
    v.atomic_enabled = true;
    assert_eq!(atomic::require(&v, &w).unwrap_err(), HISTORY);
    v.save_index(&v.chain).unwrap();
    drop(v);
    let v = Vault::open(&file, "mainnet", PASS).unwrap();
    assert!(!v.atomic_enabled);
    assert_eq!(summary(&v)["atomic"]["depth"], 6);
    assert_eq!(summary(&v)["atomic"]["window"], 144);
}

#[test]
fn mainnet_cannot_submit_or_execute_a_test_trade() {
    let dir = Scratch::new();
    let w = offline(&dir, Network::Mainnet);
    let mut v = Vault::open(&dir.0.join("social.vault"), "mainnet", PASS).unwrap();
    let first = origin(Network::Mainnet);
    v.chain = index(first, first + 10);
    let m = Event::sign(
        &v.seed,
        "mainnet",
        T,
        1,
        draft("zmint", "", &"01".repeat(512)),
    )
    .unwrap();
    include(&mut v.chain, &m, first);
    assert!(owns(&v, &m.id));
    assert!(!ready(&index(first + 1, first + 10), "mainnet"));
    assert_eq!(require_test(&v, &w).unwrap_err(), TEST);
    let mut r = Registry::load(&v.chain, "mainnet");
    for kind in ["zbid", "zlock", "zfill"] {
        let e = Event::sign(
            &v.seed,
            "mainnet",
            T,
            2,
            draft(kind, &m.id, &"aa".repeat(32)),
        )
        .unwrap();
        assert!(test_trade(kind));
        assert_eq!(check(&v, &e, &w).unwrap_err(), TEST);
        assert!(!r.apply(&e, first + 1, T));
    }
    assert!(r.trades.is_empty());
    assert_eq!(r.assets[&m.id].owner, v.me);
}

// Synthetic mainnet events only. sale_tx stands in for the transaction ID
// supplied by the block reader after it checks the actual Orchard transaction.
fn main_event(seed: &[u8; 32], seq: u64, kind: &str, target: &str, text: &str) -> Event {
    Event::sign(seed, "mainnet", T, seq, draft(kind, target, text)).unwrap()
}

fn main_order() -> (Index, Event, Event, Event) {
    let first = origin(Network::Mainnet);
    let mut book = index(first, first + 4);
    let asset = main_event(&SELLER, 2, "zmint", "", &"1234abcd".repeat(128));
    let level = main_event(&SELLER, 3, "zlevel", &asset.id, "60");
    let terms = format!("125000000|{}", address_from_seed(Network::Mainnet, &SELLER));
    let listing = main_event(&SELLER, 4, "zlist2", &asset.id, &terms);
    assert!(valid_profile(&listing));
    let hold = main_event(
        &BUYER,
        1,
        "zhold2",
        &asset.id,
        &format!("{}|{}", listing.id, "ab".repeat(32)),
    );
    for (offset, e) in [(1, &asset), (2, &level), (3, &listing), (4, &hold)] {
        include(&mut book, e, first + offset);
    }
    (book, asset, listing, hold)
}

#[test]
fn seller_only_can_select_six_on_mainnet_and_signature_covers_depth() {
    let asset = "ab".repeat(32);
    let addr = address_from_seed(Network::Mainnet, &SELLER);
    let marked = format!("125000000|{addr}|6");
    let mut listing = main_event(&SELLER, 1, "zlist2", &asset, &marked);
    assert!(valid_profile(&listing));
    assert_eq!(
        listing.z_listing(),
        Some(("125000000", addr.as_str(), true))
    );
    listing.text.truncate(listing.text.len() - 2);
    assert!(listing.verify("mainnet", T).is_err());
    let id = "cd".repeat(32);
    for network in ["mainnet", "testnet", "regtest"] {
        for (kind, base) in [
            ("zlist2", format!("125000000|{addr}")),
            ("zask", format!("125000000|{addr}")),
            ("zupgrade", id.clone()),
            ("zhold2", format!("{id}|{asset}")),
        ] {
            for suffix in ["|6", "|06", "|6|6", "|6|", "|1", "|21", "|", "|6 "] {
                let event = Event::sign(
                    &SELLER,
                    network,
                    T,
                    1,
                    draft(kind, &asset, &format!("{base}{suffix}")),
                );
                assert_eq!(
                    event.is_ok(),
                    network == "mainnet" && matches!(kind, "zlist2" | "zupgrade") && suffix == "|6",
                    "{network} {kind} {suffix}"
                );
            }
        }
    }
}

#[test]
fn signed_depth_survives_replay_and_preserves_old_listing_and_payment_deadline() {
    for upgraded in [false, true] {
        for (suffix, depth) in [("", 21), ("|6", 6)] {
            let first = origin(Network::Mainnet);
            let asset = main_event(&SELLER, 1, "zmint", "", &"abcd1234".repeat(128));
            let id = &asset.id;
            let lock_height = first + 3;
            let mut book = index(first, lock_height);
            include(&mut book, &asset, first);
            let addr = address_from_seed(Network::Mainnet, &SELLER);
            let terms = format!("125000000|{addr}");
            let listing = if upgraded {
                let ask = main_event(&SELLER, 2, "zask", id, &terms);
                include(&mut book, &ask, first + 1);
                main_event(&SELLER, 3, "zupgrade", id, &format!("{}{suffix}", ask.id))
            } else {
                main_event(&SELLER, 3, "zlist2", id, &format!("{terms}{suffix}"))
            };
            include(&mut book, &listing, first + 2);
            let hold = main_event(
                &BUYER,
                1,
                "zhold2",
                id,
                &format!("{}|{}", listing.id, "cd".repeat(32)),
            );
            include(&mut book, &hold, lock_height);
            let mut saved: Index =
                serde_json::from_slice(&serde_json::to_vec(&book).unwrap()).unwrap();
            saved.entries.reverse();
            let mut r = Registry::load(&saved, "mainnet");
            let o = r.assets[id].offer.clone().unwrap();
            assert_eq!(o.depth, depth);
            assert_eq!(o.address, addr);
            assert_eq!(o.pay_from, lock_height + depth - 1);
            assert_eq!(o.deadline, lock_height + 144);
            assert_eq!(o.pay_until, lock_height + 138);
            assert!(active_holds(&saved, "mainnet").unwrap().contains(&hold.id));
            let sale = main_event(&BUYER, 2, "zsettle2", id, &o.settlement_text());
            let tx = "be".repeat(32);
            assert!(!r.apply_mined(&sale, o.pay_from, T, Some(&tx)));
            if depth == 21 {
                assert!(!r.apply_mined(&sale, lock_height + 6, T, Some(&tx)));
            }
            let mined = lock_height + depth;
            assert!(!r.apply_mined(&sale, mined, T, None));
            assert!(r.apply_mined(&sale, mined, T, Some(&tx)));
            assert_eq!(r.assets[id].owner, hold.author);
            assert_eq!(r.trades.len(), 1);
            assert!(!r.apply_mined(&sale, mined + 1, T, Some(&tx)));
            let mut paid = index(first, mined);
            paid.entries = saved.entries;
            include(&mut paid, &sale, mined);
            paid.entries.last_mut().unwrap().sale_tx = Some(tx);
            assert!(active_holds(&paid, "mainnet").unwrap().is_empty());
            paid.entries.pop();
            assert!(active_holds(&paid, "mainnet").unwrap().contains(&hold.id));
            assert_eq!(
                Registry::load(&paid, "mainnet").assets[id].owner,
                asset.author
            );
        }
    }
}

#[test]
fn atomic_same_block_race_is_deterministic_and_winner_cannot_be_displaced() {
    let (mut book, asset, listing, hold) = main_order();
    let id = &asset.id;
    let at = book.height();
    let other = main_event(
        &OTHER,
        1,
        "zhold2",
        id,
        &format!("{}|{}", listing.id, "cd".repeat(32)),
    );
    include(&mut book, &other, at);
    let winner = if hold.id < other.id { &hold } else { &other };
    let first = Registry::load(&book, "mainnet");
    book.entries.reverse();
    let mut r = Registry::load(&book, "mainnet");
    assert_eq!(json!(first), json!(r));
    let o = r.assets[id].offer.clone().unwrap();
    assert!(o.atomic);
    assert_eq!(o.id, listing.id);
    assert_eq!(o.buyer, winner.author);
    assert_eq!(o.lock, winner.id);
    assert_eq!(o.locked_at, at);
    assert_eq!(o.marker, winner.text.split_once('|').unwrap().1);
    assert!(at < o.pay_from && o.pay_from < o.pay_until);
    assert_eq!(o.pay_until + 6, o.deadline);
    for e in [
        main_event(&BUYER, 2, "zhold2", id, &hold.text),
        main_event(&OTHER, 2, "zhold2", id, &other.text),
        main_event(&SELLER, 5, "zdrop", id, &o.id),
        main_event(&SELLER, 6, "zdrop", id, &o.lock),
        main_event(&BUYER, 3, "zdrop", id, &o.lock),
        main_event(&OTHER, 3, "zdrop", id, &o.lock),
        main_event(&SELLER, 7, "zlist2", id, &listing.text),
        main_event(&SELLER, 8, "zfill", id, &o.lock),
        main_event(&SELLER, 9, "zlevel", id, "61"),
    ] {
        assert!(!r.apply(&e, o.pay_from + 1, T), "unexpected {}", e.kind);
    }
    assert_eq!(json!(r), json!(first));
}

#[test]
fn atomic_only_mined_payment_with_exact_signed_order_can_transfer_once() {
    let (book, asset, listing, hold) = main_order();
    let id = &asset.id;
    let mut r = Registry::load(&book, "mainnet");
    let o = r.assets[id].offer.clone().unwrap();
    let terms = o.settlement_text();
    assert_eq!(
        terms,
        format!(
            "{}|{}|{}|{}|{}",
            listing.id, hold.id, o.marker, listing.text, o.deadline
        )
    );
    let sale = main_event(&BUYER, 2, "zsettle2", id, &terms);
    let txid = "ef".repeat(32);
    let h = o.pay_from + 1;
    assert!(!r.apply_mined(&sale, o.pay_from, T, Some(&txid)));
    assert!(!r.apply_mined(&sale, h, T, None));
    assert!(!r.apply_mined(&sale, h, T, Some("invalid")));
    for signer in [&SELLER, &OTHER] {
        let impostor = main_event(signer, 9, "zsettle2", id, &terms);
        assert!(!r.apply_mined(&impostor, h, T, Some(&txid)));
    }
    // Each variant is well formed and signed by the rightful buyer.
    for (n, wrong) in [
        "01".repeat(32),
        "02".repeat(32),
        "03".repeat(32),
        "125000001".into(),
        address_from_seed(Network::Mainnet, &OTHER),
        (o.deadline - 1).to_string(),
    ]
    .into_iter()
    .enumerate()
    {
        let mut fields = terms.split('|').collect::<Vec<_>>();
        fields[n] = &wrong;
        let changed = main_event(&BUYER, 3 + n as u64, "zsettle2", id, &fields.join("|"));
        assert!(!r.apply_mined(&changed, h, T, Some(&txid)), "field {n}");
    }
    assert!(r.trades.is_empty());
    assert_eq!(r.assets[id].owner, asset.author);
    assert!(r.apply_mined(&sale, h, T, Some(&txid)));
    assert!(!r.apply_mined(&sale, h + 1, T, Some(&txid)));
    let a = &r.assets[id];
    assert_eq!(a.owner, hold.author);
    assert_eq!(a.creator, asset.author);
    assert_eq!(a.pixels, asset.text);
    assert_eq!(a.transfers, 1);
    assert!(a.offer.is_none());
    assert_eq!(r.primary.get(&hold.author), Some(id));
    assert!(!r.primary.contains_key(&asset.author));
    assert_eq!(r.minutes[&asset.author], 60);
    assert!(!r.minutes.contains_key(&hold.author));
    assert_eq!(r.trades.len(), 1);
    let t = &r.trades[0];
    assert_eq!(t["atomic"], true);
    assert_eq!(t["txid"], txid);
    assert_eq!(t["height"], h);
    assert_eq!(t["listing"], listing.id);
    assert_eq!(t["price"], "125000000");
    assert_eq!(t["seller"], asset.author);
    assert_eq!(t["buyer"], hold.author);
}

#[test]
fn atomic_last_block_payment_replays_and_reorg_restores_seller_primary() {
    let (mut book, asset, _, hold) = main_order();
    let first = origin(Network::Mainnet);
    let backup = main_event(&SELLER, 1, "zmint", "", &"abcd9876".repeat(128));
    include(&mut book, &backup, first);
    let id = &asset.id;
    let original = Registry::load(&book, "mainnet");
    assert_eq!(original.primary[&asset.author], *id);
    let o = original.assets[id].offer.as_ref().unwrap();
    let sale = main_event(&BUYER, 2, "zsettle2", id, &o.settlement_text());
    let mut replay = index(first, o.deadline);
    replay.entries = book.entries;
    include(&mut replay, &sale, o.deadline);
    assert!(Registry::load(&replay, "mainnet").trades.is_empty());
    let row = replay.entries.last_mut().unwrap();
    row.sale_tx = Some("ba".repeat(32));
    row.height = None;
    assert!(Registry::load(&replay, "mainnet").trades.is_empty());
    replay.entries.last_mut().unwrap().height = Some(o.deadline);
    let sold = Registry::load(&replay, "mainnet");
    assert_eq!(sold.assets[id].owner, hold.author);
    assert_eq!(sold.primary[&asset.author], backup.id);
    assert_eq!(sold.primary[&hold.author], *id);
    assert_eq!(sold.trades.len(), 1);
    let saved = serde_json::to_vec(&replay).unwrap();
    let mut reopened: Index = serde_json::from_slice(&saved).unwrap();
    reopened.entries.reverse();
    assert_eq!(json!(Registry::load(&reopened, "mainnet")), json!(sold));
    replay.entries.pop();
    assert_eq!(json!(Registry::load(&replay, "mainnet")), json!(original));
}

#[test]
fn atomic_unpaid_hold_expires_without_a_followup_event_and_cannot_be_reused() {
    let (book, asset, listing, hold) = main_order();
    let id = &asset.id;
    let mut r = Registry::load(&book, "mainnet");
    let o = r.assets[id].offer.clone().unwrap();
    let late = main_event(&BUYER, 2, "zsettle2", id, &o.settlement_text());
    let txid = "cd".repeat(32);
    r.expire(o.deadline);
    assert!(r.assets[id].offer.is_some());
    let next = o.deadline + 1;
    let mut after = index(origin(Network::Mainnet), next);
    after.entries = book.entries;
    let expired = Registry::load(&after, "mainnet");
    assert!(expired.assets[id].offer.is_none());
    assert!(!r.apply_mined(&late, next, T, Some(&txid)));
    assert_eq!(json!(r), json!(expired));
    let relist = main_event(&SELLER, 5, "zlist2", id, &listing.text);
    assert!(r.apply(&relist, next, T));
    assert!(!r.apply(&hold, next + 1, T));
    assert!(!r.apply_mined(&late, next + 1, T, Some(&txid)));
    assert!(!r.apply(&main_event(&OTHER, 1, "zdrop", id, &relist.id), next + 1, T));
    assert!(r.apply(
        &main_event(&SELLER, 6, "zdrop", id, &relist.id),
        next + 1,
        T
    ));
    assert!(r.assets[id].offer.is_none());
    assert_eq!(r.assets[id].owner, asset.author);
    assert!(r.trades.is_empty());
}

#[test]
fn atomic_upgrade_requires_idle_seller_listing_and_disables_manual_regtest_fill() {
    // Regtest intentionally supports V1. A V2 order must reject V1 operations
    // even on networks with no blanket ban on manually completed trades.
    let asset = mint(&SELLER, 1);
    let id = &asset.id;
    let old = ask(id, 2);
    let upgrade = signed(&SELLER, 3, "zupgrade", id, &old.id);
    let bid = signed(&BUYER, 1, "zbid", id, &old.id);
    let mut r = Registry::default();
    assert!(r.apply(&asset, 1, T));
    assert!(r.apply(&old, 2, T));
    assert!(!r.apply(&signed(&OTHER, 1, "zupgrade", id, &old.id), 3, T));
    assert!(r.apply(&bid, 3, T));
    assert!(!r.apply(&upgrade, 4, T));
    assert!(r.apply(&signed(&BUYER, 2, "zdrop", id, &bid.id), 4, T));
    assert!(r.apply(&upgrade, 5, T));
    let o = r.assets[id].offer.as_ref().unwrap();
    assert!(o.atomic);
    assert_eq!(o.id, upgrade.id);
    assert_eq!(format!("{}|{}", o.price, o.address), old.text);
    assert!(!r.apply(&signed(&BUYER, 3, "zbid", id, &upgrade.id), 6, T));
    let marker = "99".repeat(32);
    let stale = format!("{}|{marker}", old.id);
    let current = format!("{}|{marker}", upgrade.id);
    assert!(!r.apply(&signed(&BUYER, 4, "zhold2", id, &stale), 6, T));
    assert!(!r.apply(&signed(&SELLER, 4, "zhold2", id, &current), 6, T));
    let hold = signed(&BUYER, 5, "zhold2", id, &current);
    assert!(r.apply(&hold, 6, T));
    assert!(!r.apply(&signed(&SELLER, 5, "zlock", id, &hold.id), 8, T));
    assert!(!r.apply(&signed(&SELLER, 6, "zfill", id, &hold.id), 8, T));
    assert!(!r.apply(&signed(&BUYER, 6, "zdrop", id, &hold.id), 8, T));
    assert_eq!(r.assets[id].owner, asset.author);
    assert!(r.trades.is_empty());
    let bad = signed(
        &SELLER,
        7,
        "zlist2",
        id,
        &format!("125000000|{}", address(Network::Mainnet)),
    );
    assert!(!valid_profile(&bad));
}

#[test]
fn shielded_quote_is_bound_to_exact_address_amount_order_and_fee() {
    let m = mint(&SELLER, 1);
    let ask = ask(&m.id, 2);
    let bid = signed(&BUYER, 1, "zbid", &m.id, &ask.id);
    let lock = signed(&SELLER, 3, "zlock", &m.id, &bid.id);
    let mut r = Registry::default();
    for (h, e) in [(1, &m), (2, &ask), (3, &bid), (4, &lock)] {
        assert!(r.apply(e, h, T));
    }
    let o = r.assets[&m.id].offer.as_ref().unwrap();
    assert_eq!(memo(&o.lock), format!("ZID1:{}", lock.id));
    let base = json!({"id":"preview", "to":o.address, "amount":125000000,"fee":10000,
        "change":90000,"inputs":0,"total_in":125100000,"dust_added_to_fee":0,
        "is_sweep":false,"expiry_height":42,"kind":"shielded","memo":memo(&o.lock),
        "notes":1,"orchard_notes":1,"own_pool":"orchard","recipients":[]});
    let parse = |value| serde_json::from_value::<SendPreview>(value).unwrap();
    verify(&parse(base.clone()), o).unwrap();
    for (field, value) in [
        ("to", json!(address(Network::Regtest))),
        ("amount", json!(125000001)),
        ("memo", json!(memo(&ask.id))),
        ("inputs", json!(1)),
        ("notes", json!(0)),
        (
            "recipients",
            json!([{"to":o.address,"amount":125000000,"memo":null}]),
        ),
        ("fee", json!(0)),
        ("total_in", json!(125100001)),
        ("kind", json!("transparent")),
        ("is_sweep", json!(true)),
    ] {
        let mut altered = base.clone();
        altered[field] = value;
        assert!(verify(&parse(altered), o).is_err(), "{field}");
    }
    let mut invalid = parse(base);
    invalid.fee = u64::MAX;
    invalid.change = invalid.total_in + 1;
    assert!(verify(&invalid, o).is_err());
}

#[test]
fn scores_cap_daily_points_and_reverse_exact_likes_and_deletions() {
    let post = signed(&SELLER, 1, "post", "", "first");
    let second = signed(&SELLER, 2, "post", "", "second");
    let mut i = index(1, 100);
    include(&mut i, &post, 1);
    include(&mut i, &second, 2);
    let vote = signed(&BUYER, 1, "reaction", &post.id, "");
    include(&mut i, &vote, 3);
    include(&mut i, &signed(&BUYER, 2, "reaction", &post.id, ""), 4);
    include(&mut i, &signed(&BUYER, 3, "reaction", &second.id, ""), 5);
    include(&mut i, &signed(&SELLER, 3, "reaction", &second.id, ""), 6);
    include(&mut i, &signed(&OTHER, 1, "delete", &vote.id, ""), 7);
    let who = post.author.as_str();
    assert_eq!(scores(&i)[who].likes, 3);
    // A second distinct voter can add points and then withdraw exactly their vote.
    let vote = signed(&OTHER, 2, "reaction", &post.id, "");
    include(&mut i, &vote, 8);
    assert_eq!(scores(&i)[who].likes, 6);
    include(&mut i, &signed(&OTHER, 3, "delete", &vote.id, ""), 9);
    assert_eq!(scores(&i)[who].likes, 3);
    include(&mut i, &signed(&SELLER, 4, "delete", &post.id, ""), 10);
    assert_eq!(scores(&i)[who].posts, 2);
    assert_eq!(scores(&i)[who].likes, 3); // the other post still has one vote
    include(&mut i, &signed(&SELLER, 5, "delete", &second.id, ""), 11);
    assert!(!scores(&i).contains_key(who));

    let mut i = index(1, 110);
    include(&mut i, &post, 1);
    for n in 0u8..12 {
        let h = u32::from(n);
        include(
            &mut i,
            &signed(&SELLER, 2 + u64::from(n), "post", "", "another"),
            2 + h,
        );
        include(
            &mut i,
            &signed(&BUYER, 1 + u64::from(n), "reply", &post.id, "reply"),
            20 + h,
        );
        include(
            &mut i,
            &signed(&[100 + n; 32], 1, "reaction", &post.id, ""),
            40 + h,
        );
    }
    let buyer = zsocial::author(&BUYER).unwrap();
    let s = scores(&i);
    assert_eq!(
        (s[who].posts, s[who].likes, s[buyer.as_str()].activity),
        (10, 30, 10)
    );
    // Daily windows use inclusion time, not a user-controlled event timestamp.
    include(&mut i, &signed(&OTHER, 12, "reaction", &post.id, ""), 60);
    i.entries.last_mut().unwrap().included += DAY;
    assert_eq!(scores(&i)[who].likes, 33);
    i.entries.last_mut().unwrap().height = None;
    assert_eq!(scores(&i)[who].likes, 30);
}

#[test]
fn online_time_rejects_sleep_and_rollback_and_caps_day_and_lifetime() {
    let mut g = Growth::default();
    g.accrue(T, 91);
    assert_eq!(g.seconds, 0);
    g.accrue(T, 90);
    g.accrue(T - DAY, 90);
    g.accrue(T + 1, 0);
    assert_eq!((g.seconds, g.today), (90, 90));
    for k in 1..=330 {
        g.accrue(T + k * 90, 90);
    }
    assert_eq!((g.seconds, g.today), (28_800, 28_800));
    g.accrue(T + DAY, 31);
    assert_eq!((g.seconds, g.today), (28_831, 31));
    g.seconds = 3200 * 3600 - 1;
    g.accrue(T + DAY + 60, 60);
    assert_eq!(g.seconds, 3200 * 3600);
}

#[test]
fn pulse_needs_a_live_session_synced_history_peers_and_a_mined_identity() {
    use std::time::Duration;
    let dir = Scratch::new();
    let app = App::new(dir.0.clone());
    let mut v = Vault::open(&dir.0.join("social.vault"), RT, PASS).unwrap();
    let m = mint(&v.seed, 1);
    v.chain = index(1, 8);
    let generation = v.generation;
    *lock(&app.social.vault) = Some(v);
    {
        let mut view = lock(&app.view);
        view.network = Some(Network::Regtest);
        view.node.reachable = true;
        view.node.tip = Some(8);
        view.node.peers = Some(1);
    }
    assert_eq!(pulse(&app, generation ^ 1).unwrap_err(), LOCKED);
    assert_eq!(pulse(&app, generation).unwrap()["online"], false);
    {
        let mut session = lock(&app.social.vault);
        include(&mut session.as_mut().unwrap().chain, &m, 1);
    }
    let first = pulse(&app, generation).unwrap();
    assert_eq!(first["online"], true);
    assert_eq!(first["seconds"], 0);
    let backdate = |elapsed| {
        lock(&app.social.vault).as_mut().unwrap().z_last =
            Some(Instant::now() - Duration::from_secs(elapsed));
    };
    backdate(100);
    assert_eq!(pulse(&app, generation).unwrap()["seconds"], 0);
    backdate(15);
    let counted = pulse(&app, generation).unwrap()["seconds"]
        .as_u64()
        .unwrap();
    assert!((15..=90).contains(&counted));
    backdate(30);
    lock(&app.view).node.peers = Some(0);
    let offline = pulse(&app, generation).unwrap();
    assert_eq!(offline["online"], false);
    assert_eq!(offline["seconds"], counted);
    lock(&app.view).node.peers = Some(1);
    assert_eq!(pulse(&app, generation).unwrap()["seconds"], counted);
    lock(&app.social.vault).as_mut().unwrap().chain.tip += 1;
    assert_eq!(pulse(&app, generation).unwrap()["online"], false);
    lock(&app.social.vault).take();
    assert_eq!(pulse(&app, generation).unwrap_err(), LOCKED);
}
