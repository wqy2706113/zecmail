use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};
use zsocial_relay::Relay;

pub(super) struct Scratch(pub(super) PathBuf);
impl Scratch {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("社区-{:032x}", rand::random::<u128>()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn request(v: Value) -> Request {
    serde_json::from_value(v).unwrap()
}
fn configure(v: &mut Vault, urls: &[String]) {
    v.update(request(
        json!({"op":"configure","chain":false,"filters":["never-send-this-filter"],"relays":urls,
            "kubo":"http://127.0.0.1:5001","gateway":"http://127.0.0.1:8080",
            "personalized":false,"auto_media":false}),
    ))
    .unwrap();
}
fn exchange(v: &mut Vault) -> Value {
    let mut r = sync::Round::plan(v);
    r.exchange(|| true);
    let out = json!(r.merge(v).unwrap());
    assert_eq!(out["errors"], json!([]));
    out
}
fn post(text: &str) -> Request {
    request(json!({"op":"publish","kind":"post","text":text}))
}
fn interact(kind: &str, target: &str) -> Request {
    request(json!({"op":"publish","kind":kind,"target":target}))
}
const PASS: &str = "a separate test-only secret";
#[test]
fn encrypted_storage_and_authentication() {
    let dir = Scratch::new();
    let path = dir.0.join("one");
    let mut v = Vault::open(&path, "regtest", PASS).unwrap();
    assert!(Vault::open(&path, "regtest", PASS).is_err());
    let original = v.me.clone();
    configure(&mut v, &[]);
    v.update(post("encrypted at rest")).unwrap();
    let id = v.data.events[0].id.clone();
    v.update(request(json!({"op":"save","target":id,"enabled":true})))
        .unwrap();
    let blob = fs::read(&path).unwrap();
    for secret in [
        id.as_bytes(),
        original.as_bytes(),
        &*v.seed,
        b"encrypted at rest",
        PASS.as_bytes(),
    ] {
        assert!(!blob.windows(secret.len()).any(|w| w == secret));
    }
    drop(v);
    assert!(Vault::open(&path, "regtest", "incorrect password").is_err());
    assert!(Vault::open(&path, "mainnet", PASS).is_err());
    assert_eq!(blob, fs::read(&path).unwrap());
    let mut v = Vault::open(&path, "regtest", PASS).unwrap();
    assert_eq!(original, v.me);
    assert!(v.data.saved.contains(&id));
    v.update(request(json!({"op":"save","target":id,"enabled":false})))
        .unwrap();
    assert!(v.data.saved.is_empty());
}

#[test]
fn public_ipfs_requires_an_available_signed_event() {
    let dir = Scratch::new();
    let mut v = Vault::open(&dir.0.join("media"), "regtest", PASS).unwrap();
    configure(&mut v, &[]);
    let cid = "bafkreifbrodjwlubydcssvjkhrh2lsjo2cfzrjhbi2xno6gxdutvc74dvq";
    let thumb = "bafkreiea6ypzmgcfes5fjw3wp3kjjbzzeqyk2jv7ltzo62ezaxzuaazf24";
    let unrelated = "bafkreigzfgfbbunqonmdpxcl3bo2yza3b46o6j5epzovhjkpf47vwl6p7i";
    assert!(!v.public_image(cid));
    v.update(request(json!({
        "op":"publish","kind":"post","text":"public image",
        "media":[{"cid":cid,"thumb":thumb,"width":640,"height":480}]
    })))
    .unwrap();
    assert!(v.public_image(cid));
    assert!(v.public_image(thumb));
    assert!(!v.public_image(unrelated));
    assert!(!v.public_image("../arbitrary-path"));
    let id = v.data.events[0].id.clone();
    v.data.blocked.insert(v.me.clone());
    assert!(!v.public_image(cid));
    v.data.blocked.clear();
    v.data.reports.insert(id.clone(), "reported".into());
    assert!(!v.public_image(thumb));
    v.data.reports.clear();
    v.update(interact("delete", &id)).unwrap();
    assert!(!v.public_image(cid));
    assert!(!v.public_image(thumb));
}

#[test]
fn ipfs_startup_follows_saved_choice_and_custom_endpoints() {
    let dir = Scratch::new();
    let path = dir.0.join("autostart");
    let mut v = Vault::open(&path, "regtest", PASS).unwrap();
    assert_eq!(ipfs::automatic(&v.data), cfg!(feature = "bundled-kubo"));
    assert!(v.data.auto_media);
    let mut custom = v.data.clone();
    custom.gateway = "https://gateway.example".into();
    assert!(!ipfs::defaults(&custom));
    assert!(!ipfs::automatic(&custom));
    v.set_managed_ipfs(false).unwrap();
    drop(v);
    let mut v = Vault::open(&path, "regtest", PASS).unwrap();
    assert_eq!(v.data.managed_ipfs, Some(false));
    assert!(!ipfs::automatic(&v.data));
    v.set_managed_ipfs(true).unwrap();
    drop(v);
    let v = Vault::open(&path, "regtest", PASS).unwrap();
    assert_eq!(v.data.managed_ipfs, Some(true));
    assert_eq!(ipfs::automatic(&v.data), cfg!(feature = "bundled-kubo"));
}

#[test]
fn reject_unsafe_routes_and_payloads() {
    for bad in [
        "http://example.org",
        "file:///test",
        "https://user:pw@example.com",
        "https://example.org/api",
        "https://example.org?q=key",
        "http://127.0.0.1.evil.test",
        "https://example.org#x",
    ] {
        assert!(sync::origin(bad).is_err());
    }
    assert_eq!(
        sync::origin("http://localhost:8791/").unwrap(),
        "http://127.0.0.1:8791"
    );
    assert!(serde_json::from_value::<Request>(
        json!({"op":"publish","kind":"post","text":"hi","secret":"unexpected"})
    )
    .is_err());
}

#[test]
fn paged_history_reconnect_and_lost_receipt() {
    let root = Scratch::new();
    let mut v = Vault::open(&root.0.join("history"), "testnet", PASS).unwrap();
    let mut relay = Relay::bind("127.0.0.1:0".parse().unwrap(), root.0.join("log")).unwrap();
    let base = format!("http://{}", relay.address());
    configure(&mut v, std::slice::from_ref(&base));
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let done = stop.clone();
    let server = thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            relay.step(Duration::from_millis(50)).unwrap();
        }
    });
    // Fill more than one page without relying on timestamp ordering.
    for i in 1..=35 {
        let event = Event::sign(
            &[3; 32],
            "testnet",
            zsocial::now() - i,
            i,
            Draft {
                kind: "post".into(),
                text: format!("old post {i}"),
                ..Default::default()
            },
        )
        .unwrap();
        let r = ureq::post(&format!("{base}/zsocial/v1/testnet/events"))
            .send_bytes(&serde_json::to_vec(&event).unwrap())
            .unwrap();
        assert_eq!(r.status(), 201);
    }
    assert_eq!(exchange(&mut v)["received"], 35);
    v.update(post("local before disconnect")).unwrap();
    let mut retry = sync::Round::plan(&v);
    retry.exchange(|| false);
    retry.merge(&mut v).unwrap();
    assert_eq!(v.snapshot()["pending"], 1);
    let mut lost = sync::Round::plan(&v);
    lost.exchange(|| true);
    drop(lost);
    assert_eq!(exchange(&mut v)["sent"], 1);
    assert_eq!(v.snapshot()["pending"], 0);
    assert_eq!(v.data.events.len(), 36);
    assert_eq!(v.data.cursors[&base].after, 36);
    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
}

#[test]
fn relay_checks_network_signature_sequence_and_restart() {
    let root = Scratch::new();
    let signed = |text: &str| {
        Event::sign(
            &[1; 32],
            "regtest",
            zsocial::now(),
            1,
            Draft {
                kind: "post".into(),
                text: text.into(),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let e = signed("valid");
    let mut bad = e.clone();
    bad.signature = "00".repeat(64);
    let endpoint = |r: &Relay| format!("http://{}/zsocial/v1", r.address());
    let mut r = Relay::bind("127.0.0.1:0".parse().unwrap(), root.0.clone()).unwrap();
    let url = endpoint(&r);
    let server = thread::spawn(move || {
        for _ in 0..5 {
            r.step(Duration::from_secs(10)).unwrap()
        }
    });
    let send = |e: &Event, network: &str| match ureq::post(&format!("{url}/{network}/events"))
        .send_bytes(&serde_json::to_vec(e).unwrap())
    {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r.status(),
        Err(err) => panic!("{err}"),
    };
    assert_eq!(send(&bad, "regtest"), 422);
    assert_eq!(send(&e, "mainnet"), 422);
    assert_eq!(send(&e, "regtest"), 201);
    assert_eq!(send(&e, "regtest"), 409);
    assert_eq!(send(&signed("conflict"), "regtest"), 422);
    server.join().unwrap();
    let mut reopened = Relay::bind("127.0.0.1:0".parse().unwrap(), root.0.clone()).unwrap();
    let url = endpoint(&reopened);
    let server = thread::spawn(move || reopened.step(Duration::from_secs(5)).unwrap());
    let body = ureq::get(&format!("{url}/regtest/0"))
        .call()
        .unwrap()
        .into_string()
        .unwrap();
    let p: zsocial::Page = serde_json::from_str(&body).unwrap();
    assert_eq!(p.cursor, 1);
    assert_eq!(p.events, vec![e]);
    server.join().unwrap();
}

fn client_flow(path: &Path, phase: &str, urls: &[String]) {
    let mut v = Vault::open(path, "regtest", PASS).unwrap();
    configure(&mut v, urls);
    match phase {
        "A1" => {
            v.update(post("first #社区")).unwrap();
            let id = v.data.events[0].id.clone();
            v.update(request(json!({"op":"save","target":id,"enabled":true})))
                .unwrap();
            assert_eq!(exchange(&mut v)["sent"], 2);
            assert_eq!(v.snapshot()["pending"], 0);
        }
        "B1" => {
            assert_eq!(exchange(&mut v)["received"], 1);
            assert!(v.data.saved.is_empty());
            let e = v.data.events[0].clone();
            assert_ne!(e.author, v.me);
            assert!(v.update(interact("delete", &e.id)).is_err());
            v.update(interact("reaction", &e.id)).unwrap();
            assert!(v.update(interact("reaction", &e.id)).is_err());
            v.update(interact("follow", &e.author)).unwrap();
            assert!(v.update(interact("follow", &e.author)).is_err());
            v.update(request(
                json!({"op":"publish","kind":"reply","target":e.id,"text":"hello"}),
            ))
            .unwrap();
            assert_eq!(exchange(&mut v)["sent"], 6);
        }
        "A2" => {
            assert_eq!(exchange(&mut v)["received"], 3);
            assert_eq!(v.data.saved.len(), 1);
            let reply = v
                .data
                .events
                .iter()
                .find(|e| e.kind == "reply")
                .unwrap()
                .clone();
            v.update(request(
                json!({"op":"publish","kind":"reply","target":reply.id,"text":"nested"}),
            ))
            .unwrap();
            v.update(request(
                json!({"op":"publish","kind":"repost","target":reply.id,"text":"quote"}),
            ))
            .unwrap();
            assert_eq!(exchange(&mut v)["sent"], 4);
        }
        "B2" => {
            assert_eq!(exchange(&mut v)["received"], 2);
            let id = v.data.events[1].id.clone();
            let a = v.data.events[0].author.clone();
            v.update(interact("delete", &id)).unwrap();
            v.update(interact("unfollow", &a)).unwrap();
            assert!(v.update(interact("unfollow", &a)).is_err());
            assert_eq!(exchange(&mut v)["sent"], 4);
        }
        "A3" => {
            assert_eq!(exchange(&mut v)["received"], 2);
            assert_eq!(exchange(&mut v)["received"], 0);
            assert_eq!(v.data.events.len(), 8);
            assert_eq!(v.data.events[6].target, v.data.events[1].id);
            assert_eq!(v.data.events[7].kind, "unfollow");
        }
        _ => panic!("unexpected test phase"),
    }
}

// Two independent client processes, distinct encrypted vaults, no shared
// client state. Every phase exits before the next client starts.
#[test]
fn two_clients_two_relays() {
    if let Ok(phase) = std::env::var("ZSOCIAL_TEST_PHASE") {
        let root = PathBuf::from(std::env::var_os("ZSOCIAL_TEST_ROOT").unwrap());
        let urls = std::env::var("ZSOCIAL_TEST_URLS")
            .unwrap()
            .split(',')
            .map(str::to_owned)
            .collect::<Vec<_>>();
        for base in &urls {
            assert!(base.starts_with("http://127.0.0.1:"));
            assert!(base[17..].parse::<u16>().is_ok())
        }
        client_flow(&root.join(&phase[..1]), &phase, &urls);
        return;
    }
    let root = Scratch::new();
    let mut servers = vec![];
    let mut urls = vec![];
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    for n in 0..2 {
        let mut r =
            Relay::bind("127.0.0.1:0".parse().unwrap(), root.0.join(n.to_string())).unwrap();
        urls.push(format!("http://{}", r.address()));
        let done = stop.clone();
        servers.push(thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                r.step(Duration::from_millis(50)).unwrap()
            }
        }));
    }
    for phase in ["A1", "B1", "A2", "B2", "A3"] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "commands::community::tests::two_clients_two_relays",
                "--nocapture",
            ])
            .env("ZSOCIAL_TEST_PHASE", phase)
            .env("ZSOCIAL_TEST_ROOT", &root.0)
            .env("ZSOCIAL_TEST_URLS", urls.join(","))
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "Client {phase}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    stop.store(true, Ordering::Relaxed);
    for server in servers {
        server.join().unwrap()
    }
    for n in 0..2 {
        let log = root.0.join(n.to_string()).join("regtest");
        assert_eq!(fs::read_dir(&log).unwrap().count(), 8);
        for i in 0..8 {
            let text = fs::read_to_string(log.join(format!("{i}.json"))).unwrap();
            assert!(
                !text.contains("never-send-this-filter")
                    && !text.contains(PASS)
                    && !text.contains("saved")
            );
        }
    }
}
