//! Offline regression of the private projection. The optional directory
//! contains original public block bytes named by height, no wallet files.
use super::*;
use crate::{
    orchard_pool::{encode_unified, OrchardKeys},
    params::Network,
};
use zsocial::Draft;

const TIME: u64 = 1_641_600_100;
fn signed(key: u8, seq: u64, kind: &str, target: &str, text: &str) -> Event {
    let draft = Draft {
        kind: kind.into(),
        target: target.into(),
        text: text.into(),
        ..Default::default()
    };
    Event::sign(&[key; 32], "mainnet", TIME, seq, draft).unwrap()
}

fn apply(history: &mut Reservations, height: u32, events: &[&Event]) {
    let rows = events
        .iter()
        .filter(|e| e.verify("mainnet", TIME).is_ok())
        .map(|e| ("67".repeat(32), (*e).clone()))
        .collect();
    history.apply(height, TIME, rows);
}

#[test]
fn signed_pin_marker_expires_and_cannot_be_replayed() {
    let mut history = Reservations::default();
    let post = "d0".repeat(32);
    let nf = "34".repeat(32);
    let wire = json!({"post": post, "marker": atomic_marker_hash(&post, &nf)});
    let lock = signed(81, 1, "pinlock", &post, &wire.to_string());
    let mut forgery = lock.clone();
    forgery.signature = "00".repeat(64);
    apply(&mut history, 8400, &[&forgery]);
    assert_eq!(history.deadline(&nf), None);
    apply(&mut history, 8401, &[&lock]);
    assert_eq!(history.deadline(&nf), Some(8545));
    assert_eq!(history.deadline(&"01".repeat(32)), None);
    apply(&mut history, 8545, &[&lock]);
    assert_eq!(history.deadline(&nf), Some(8545));
    apply(&mut history, 8546, &[&lock]);
    assert_eq!(history.deadline(&nf), None);
}

#[test]
fn reservation_is_specific_inclusive_and_replay_safe() {
    let mut history = Reservations::default();
    let net = Network::Mainnet;
    let key = OrchardKeys::from_seed(net, &[81; 32]).unwrap();
    let address = encode_unified(net, &key.address(0).unwrap(), None, None).unwrap();
    let mint = signed(81, 1, "zmint", "", &"1234abcd".repeat(128));
    let id = &mint.id;
    let ask = signed(81, 2, "zask", id, &format!("100000|{address}"));
    let upgrade = signed(81, 3, "zupgrade", id, &ask.id);
    let nf = "ab".repeat(32);
    let marker = atomic_marker_hash(&upgrade.id, &nf);
    let hold = signed(82, 1, "zhold2", id, &format!("{}|{marker}", upgrade.id));
    let old = signed(82, 2, "zhold2", id, &format!("{}|{marker}", ask.id));
    let mut forged = hold.clone();
    forged.signature = "00".repeat(64);
    apply(&mut history, 8400, &[&mint]);
    apply(&mut history, 8401, &[&ask]);
    apply(&mut history, 8402, &[&upgrade]);
    apply(&mut history, 8403, &[&old, &forged]);
    assert!(history.deadline(&nf).is_none());
    apply(&mut history, 8404, &[&hold]);
    assert_eq!(history.deadline(&nf), Some(8548));
    assert!(history.deadline(&"cd".repeat(32)).is_none());
    let cancel = signed(82, 3, "zdrop", id, &hold.id);
    let seller = signed(81, 4, "zdrop", id, &upgrade.id);
    apply(&mut history, 8405, &[&cancel, &seller, &hold]);
    assert_eq!(history.deadline(&nf), Some(8548));
    apply(&mut history, 8548, &[]);
    assert_eq!(history.deadline(&nf), Some(8548));
    apply(&mut history, 8549, &[&upgrade, &hold]);
    assert!(history.deadline(&nf).is_none());
    assert!(history.registry.assets.get(id).unwrap().offer.is_none());
}

#[test]
#[ignore = "requires local historical mainnet blocks 8356 through 8575"]
fn mainnet_reservation_projection() {
    let dir = std::path::PathBuf::from(std::env::var_os("ZECMAIL_PUBLIC_BLOCKS").unwrap());
    let mut history = Reservations::default();
    for n in 8356..=8575 {
        let raw = std::fs::read(dir.join(n.to_string())).unwrap();
        if n == 8356 {
            assert!(history.push(n + 1, &raw).is_err());
            let mut corrupt = raw.clone();
            corrupt[36] ^= 1;
            assert!(history.push(n, &corrupt).is_err());
            assert_eq!(history.cursor(), (BASE, PARENT));
        }
        history.push(n, &raw).unwrap();
    }
    let holds: Vec<_> = history
        .registry
        .assets
        .values()
        .filter_map(|a| a.offer.as_ref())
        .filter(|o| o.atomic && !o.lock.is_empty())
        .collect();
    assert!(history.current(8575, history.cursor().1));
    assert!(!history.current(8574, history.cursor().1));
    assert_eq!(holds.len(), 1);
    let hold = holds[0];
    assert_eq!((hold.locked_at, hold.deadline), (8573, 8717));
    assert!(hold.id.starts_with("1115b9"));
    assert!(hold.lock.starts_with("01915a"));
}
