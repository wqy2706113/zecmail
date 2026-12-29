#![cfg(all(windows, feature = "bundled-kubo"))]

use super::super::{ipfs, lock, tests::Scratch, App, Data, Session, Vault};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    io::Cursor,
    path::Path,
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};
use zsocial::{Draft, Event, Media};

// In test builds managed Kubo disables discovery and bootstrap, and only
// listens on loopback. No wallet is opened and no chain RPC is made.
fn node(session: &Session, root: &Path) -> ipfs::Backend {
    *lock(&session.ipfs) = Some(ipfs::Node::start(root, || true).unwrap());
    let backend = ipfs::backend(session, &Data::default()).unwrap();
    assert!(backend.gateway.is_none());
    assert!(backend.kubo.starts_with("http://127.0.0.1:"));
    backend
}

fn pins(backend: &ipfs::Backend) -> Value {
    let client = ureq::AgentBuilder::new()
        .redirects(0)
        .try_proxy_from_env(false)
        .timeout(Duration::from_secs(5))
        .build();
    let url = format!("{}/api/v0/pin/ls?type=all&stream=false", backend.kubo);
    let mut response = backend
        .authorize(client.post(&url))
        .call()
        .unwrap()
        .into_json::<Value>()
        .unwrap();
    assert!(response["Keys"].is_object());
    response["Keys"].take()
}

fn picture(blue: u8) -> String {
    let mut output = Cursor::new(Vec::new());
    image::RgbImage::from_fn(540, 360, |x, y| image::Rgb([x as u8, y as u8, blue]))
        .write_to(&mut output, image::ImageFormat::Png)
        .unwrap();
    STANDARD.encode(output.into_inner())
}

fn sample(n: u8) -> Media {
    let mut bytes = [n; 36];
    bytes[..4].copy_from_slice(&[1, 0x55, 0x12, 32]);
    let cid = format!(
        "b{}",
        data_encoding::BASE32_NOPAD
            .encode(&bytes)
            .to_ascii_lowercase()
    );
    Media {
        thumb: cid.clone(),
        cid,
        width: 1,
        height: 1,
    }
}

fn push(v: &mut Vault, n: u8, height: Option<u32>, parent: &str) -> Event {
    let e = Event::sign(
        &[n; 32],
        "mainnet",
        zsocial::now(),
        u64::from(n),
        Draft {
            kind: if parent.is_empty() { "post" } else { "reply" }.into(),
            text: format!("photo {n}"),
            target: parent.into(),
            media: vec![sample(n)],
            ..Default::default()
        },
    )
    .unwrap();
    v.chain
        .entries
        .push(serde_json::from_value(json!({"event":e,"height":height,"expiry":null})).unwrap());
    e
}

fn vault(s: &Scratch) -> Vault {
    let mut v = Vault::open(&s.0.join("sample.vault"), "mainnet", "offline test only").unwrap();
    v.chain.cursor =
        serde_json::from_value(json!({"first":1,"before":"","last":100,"hash":"","floor":1}))
            .unwrap();
    v.chain.enabled = true;
    v
}

#[test]
fn only_confirmed_visible_posts_and_replies() {
    let scratch = Scratch::new();
    let mut v = vault(&scratch);
    let root = push(&mut v, 1, Some(1), "");
    let reply = push(&mut v, 2, Some(2), &root.id);
    push(&mut v, 3, None, "");
    push(&mut v, 4, Some(101), "");
    push(&mut v, 5, Some(3), &"f".repeat(64));
    let recent = super::recent(&v);
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].id, reply.id);
    v.data.filters.push("PHOTO 1".into());
    assert!(super::recent(&v).is_empty());
    v.data.filters.clear();
    v.data.blocked.insert(root.author.clone());
    assert!(super::recent(&v).is_empty());
    v.data.blocked.clear();
    v.data.reports.insert(root.id.clone(), "spam".into());
    assert!(super::recent(&v).is_empty());
    v.data.reports.clear();
    let deleted = Event::sign(
        &[1; 32],
        "mainnet",
        zsocial::now(),
        3,
        Draft {
            kind: "delete".into(),
            target: root.id,
            ..Default::default()
        },
    )
    .unwrap();
    v.chain
        .entries
        .push(serde_json::from_value(json!({"event":deleted,"height":4,"expiry":null})).unwrap());
    assert!(super::recent(&v).is_empty());
}

#[test]
fn newest_first_bounded_with_distinct_retry_and_success_delays() {
    let scratch = Scratch::new();
    let mut v = vault(&scratch);
    for i in (1..=70).rev() {
        push(&mut v, i, Some(i.into()), "");
    }
    let mut q = super::Schedule::default();
    let t = Instant::now();
    assert_eq!(super::recent(&v).len(), super::WINDOW);
    assert_eq!(q.next(super::recent(&v), t).unwrap().image, sample(70));
    q.finish(sample(70), false, t);
    assert_eq!(q.next(super::recent(&v), t).unwrap().image, sample(69));
    q.finish(sample(69), true, t);
    assert_eq!(q.next(super::recent(&v), t).unwrap().image, sample(68));
    assert_eq!(
        q.next(super::recent(&v), t + Duration::from_secs(31))
            .unwrap()
            .image,
        sample(70)
    );
    q.finish(sample(70), true, t);
    assert_eq!(
        q.next(super::recent(&v), t + Duration::from_secs(99))
            .unwrap()
            .image,
        sample(68)
    );
    assert_eq!(
        q.next(super::recent(&v), t + super::ANNOUNCE_AFTER)
            .unwrap()
            .image,
        sample(70)
    );
    assert!(q.next(vec![], t).is_none() && q.due.is_empty());
}

#[test]
fn respects_preferences_and_persists_opt_out() {
    let s = Scratch::new();
    let path = s.0.join("prefs.vault");
    let mut v = Vault::open(&path, "mainnet", "offline preference").unwrap();
    assert!(super::enabled(&v));
    v.data.auto_media = false;
    assert!(!super::enabled(&v));
    v.data.auto_media = true;
    v.data.managed_ipfs = Some(false);
    assert!(!super::enabled(&v));
    v.data.managed_ipfs = Some(true);
    v.data.gateway = "https://example.invalid".into();
    assert!(!super::enabled(&v));
    let mut config = json!({"op":"configure","chain":true,"filters":[],"relays":[],
        "kubo":"http://127.0.0.1:5001","gateway":"http://127.0.0.1:8080",
        "personalized":false,"auto_media":true,"auto_share_public":false});
    v.update(serde_json::from_value(config.clone()).unwrap())
        .unwrap();
    drop(v);
    let mut v = Vault::open(&path, "mainnet", "offline preference").unwrap();
    assert_eq!(v.snapshot()["auto_share_public"], false);
    assert!(!super::enabled(&v));
    config.as_object_mut().unwrap().remove("auto_share_public");
    v.update(serde_json::from_value(config.clone()).unwrap())
        .unwrap();
    assert!(!super::enabled(&v));
    config["auto_share_public"] = json!(true);
    v.update(serde_json::from_value(config).unwrap()).unwrap();
    assert!(super::enabled(&v));
    v.chain.enabled = false;
    assert!(!super::enabled(&v));
}

#[test]
#[ignore = "three isolated managed Kubo processes with synthetic confirmed community media"]
fn automatic_sharing_serves_unpinned_pair_after_publisher_leaves() {
    let scratch = Scratch::new();
    let publisher = Session::default();
    let a = node(&publisher, &scratch.0.join("a"));
    let app = App::with_wallet_dir(scratch.0.join("b"), Some(scratch.0.join("wallets")));
    let b = node(
        &app.social,
        &app.config_dir.join("community-v1/ipfs-v1/mainnet"),
    );
    app.social.test_ipfs_connect(&publisher);

    // Retained uploads must still be pinned after automatic sharing.
    let manual = b.upload(&picture(20)).unwrap();
    let before = pins(&b);
    assert_eq!(before[&manual.cid]["Type"], "recursive");
    assert_eq!(before[&manual.thumb]["Type"], "recursive");
    let media = a.upload(&picture(180)).unwrap();
    assert_ne!(media.cid, media.thumb);
    let pair = [&media.cid, &media.thumb];
    let cache = app.config_dir.join("community-v1/media/mainnet");
    for cid in pair {
        assert!(!cache.join(cid).exists());
        assert!(before.get(cid.as_str()).is_none());
    }

    let now = zsocial::now();
    let event = Event::sign(
        &[47; 32],
        "mainnet",
        now,
        1,
        Draft {
            kind: "post".into(),
            text: "Public attachment".into(),
            media: vec![media.clone()],
            ..Default::default()
        },
    )
    .unwrap();
    let mut v = Vault::open(
        &app.config_dir.join("community-v1/mainnet.vault"),
        "mainnet",
        "loopback only test",
    )
    .unwrap();
    assert_ne!(event.author, v.me);
    v.chain.enabled = true;
    v.chain.tip = 41;
    v.chain.cursor = serde_json::from_value(json!({
        "first":1, "before":"", "last":41, "hash":"", "floor":1, "blocks":[]
    }))
    .unwrap();
    v.chain.entries.push(
        serde_json::from_value(json!({
            "event":event, "height":35, "included":now, "expiry":null
        }))
        .unwrap(),
    );
    *lock(&app.social.vault) = Some(v);
    app.unlocked.store(true, Ordering::SeqCst);
    super::start(&app);
    let deadline = Instant::now() + Duration::from_secs(60);
    while app.social.shared_pairs.load(Ordering::Acquire) == 0 {
        assert!(Instant::now() < deadline, "automatic sharing timed out");
        thread::sleep(Duration::from_millis(100));
    }
    for cid in pair {
        assert!(cache.join(cid).is_file());
    }
    assert_eq!(pins(&b), before);
    drop(a);
    drop(publisher);

    // C has no cached copy, has never met A and has no HTTP gateway.
    let reader = Session::default();
    let c = node(&reader, &scratch.0.join("c"));
    reader.test_ipfs_connect(&app.social);
    let fresh = scratch.0.join("c-cache");
    assert!(!fresh.exists());
    for cid in pair {
        assert!(c.load(&fresh, cid).unwrap().starts_with("data:image/"));
        assert_eq!(
            std::fs::read(fresh.join(cid)).unwrap(),
            std::fs::read(cache.join(cid)).unwrap()
        );
    }
    assert_eq!(pins(&b), before);
    app.unlocked.store(false, Ordering::SeqCst);
    app.social.clear();
    super::start(&app);
    assert!(app.social.test_ipfs_idle());
}
