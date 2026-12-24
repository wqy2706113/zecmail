//! Local test fixtures only. Mainnet selects a packet domain. No chain or wallet.
use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use zsocial_relay::Relay;

struct Local {
    origin: String,
    running: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Local {
    fn serve(dir: std::path::PathBuf) -> Self {
        let mut relay = Relay::bind("127.0.0.1:0".parse().unwrap(), dir).unwrap();
        let origin = format!("http://{}", relay.address());
        let running = Arc::new(AtomicBool::new(true));
        let active = running.clone();
        let worker = Some(std::thread::spawn(move || {
            while active.load(Ordering::SeqCst) {
                relay.step(Duration::from_millis(20)).unwrap();
            }
        }));
        Self {
            origin,
            running,
            worker,
        }
    }
    fn round(&self, v: &Vault) -> Value {
        let mut r = Round::plan(v, self.origin.clone()).unwrap();
        r.exchange(|| true);
        let res = r.merge(v, || true).unwrap();
        assert_eq!(res["failed"], false);
        assert_eq!(res["blocked"], false);
        res
    }
    fn act(&self, v: &Vault, action: Action) -> Value {
        run_local(v, "mainnet", true, action, Some(&self.origin), || true).unwrap()
    }
    fn join(&self, owner: &Vault, other: &Vault, k: &str) {
        let card = self.act(other, Action::Card)["output"]
            .as_str()
            .unwrap()
            .to_owned();
        let offer = self.act(
            owner,
            Action::Invite {
                group: k.into(),
                card,
            },
        );
        assert!(offer.get("queued").is_none()); // Initial pairing stays private.
        let inv = self.act(
            other,
            Action::Import {
                packet: offer["output"].as_str().unwrap().into(),
                approve_request: false,
            },
        );
        let response = self.act(
            other,
            Action::Answer {
                id: inv["invites"][0]["id"].as_str().unwrap().into(),
                accept: true,
            },
        );
        assert_eq!(response["queued"], true);
        self.round(other); // answer
        assert_eq!(self.round(owner)["received"], 1);
        self.round(owner); // Welcome and membership update
        assert_eq!(self.round(other)["received"], 1);
        assert_eq!(self.act(other, Action::List)["groups"][0]["id"], k);
    }
}
impl Drop for Local {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        let _ = self.worker.take().unwrap().join();
    }
}

#[test]
fn consent_scope_replay_and_network_isolation() {
    let permission = Grant::default();
    let old = permission.issue(
        2,
        "mainnet",
        Some("session-a"),
        "https://relay.invalid".into(),
    );
    assert!(permission
        .check(2, "mainnet", Some("session-a"), &old)
        .is_ok());
    assert!(permission
        .check(3, "mainnet", Some("session-a"), &old)
        .is_err());
    assert!(permission.check(2, "testnet", None, &old).is_err());
    assert!(permission
        .check(2, "mainnet", Some("session-b"), &old)
        .is_err());
    permission.revoke(Some("session-a"));
    assert!(permission
        .check(2, "mainnet", Some("session-a"), &old)
        .is_err());
    let id = fresh();
    let a = Mailbox::answer(&id, "mainnet").unwrap();
    let body = a
        .seal(
            &packed(&Packet::Private {
                key: [1; 32],
                data: "opaque".into(),
            })
            .unwrap(),
        )
        .unwrap();
    assert!(a.open(&body).is_ok());
    assert!(Mailbox::answer(&id, "regtest")
        .unwrap()
        .open(&body)
        .is_err());
    assert!(Mailbox::welcome(&id, &id, "mainnet")
        .unwrap()
        .open(&body)
        .is_err());
    assert!(a.open(&(body + "x")).is_err());
}

#[test]
fn encrypted_loopback_offline_delivery_independent_devices_epochs_and_removal() {
    let home = std::env::temp_dir().join(format!("zecmail-delivery-fixture-{}", fresh()));
    let data = home.join("service");
    let server = Local::serve(data.clone());
    let open = |name: &str| {
        Vault::open(
            &home.join(name),
            "mainnet",
            "synthetic private delivery tests",
        )
        .unwrap()
    };
    let alice = open("alice.vault");
    let bob = open("bob.vault");
    let tablet = open("tablet.vault");
    for v in [&alice, &bob, &tablet] {
        run_authorized(v, "mainnet", true, Action::List, || true).unwrap();
        assert!(configure(v, &server.origin, false, true).is_err());
        assert!(configure(v, &server.origin, true, false).is_err());
        assert!(configure(v, "http://untrusted.invalid", true, true).is_err());
        configure(v, &server.origin, true, true).unwrap();
    }
    let initial = server.act(
        &alice,
        Action::Create {
            name: "classified room".into(),
            about: String::new(),
            avatar: String::new(),
            invite_all: false,
            approved: true,
        },
    );
    let k = initial["groups"][0]["id"].as_str().unwrap().to_owned();
    server.join(&alice, &bob, &k);
    let post = |body: &str| Action::Send {
        group: k.clone(),
        body: body.into(),
        reply: String::new(),
    };
    let sent = server.act(&alice, post("unavailable until reconnected"));
    assert_eq!(sent["delivery"]["pending"], 1);
    assert!(configure(&alice, "https://new.invalid", true, true).is_err());
    // A forged HTTP 410 is not a membership update. Noise posted to the
    // mailbox cannot make the client accept removal or lose its outbox.
    let mut fake = Round::plan(&alice, server.origin.clone()).unwrap();
    fake.closed = Some(fake.push[0].topic.clone());
    let result = fake.merge(&alice, || true).unwrap();
    assert_eq!(result["failed"], true);
    assert_eq!(result["delivery"]["pending"], 1);
    assert_eq!(result["delivery"]["stale"], 0);
    let mut canceled = Round::plan(&alice, server.origin.clone()).unwrap();
    canceled.exchange(|| false);
    assert!(canceled.merge(&alice, || false).is_err());
    assert_eq!(server.round(&bob)["received"], 0);
    let mut lost = Round::plan(&alice, server.origin.clone()).unwrap();
    lost.exchange(|| true);
    assert_eq!(lost.ack, vec![true]);
    drop(lost); // ACK lost, no local mutation
    drop(alice);
    let alice = open("alice.vault");
    assert_eq!(server.act(&alice, Action::List)["delivery"]["pending"], 1);
    assert_eq!(server.round(&alice)["delivery"]["pending"], 0);
    drop(bob); // recipient offline while delivery goes to the spool
    let bob = open("bob.vault");
    assert_eq!(server.round(&bob)["received"], 1);
    assert_eq!(server.round(&bob)["received"], 0);
    let b = server.act(&bob, Action::List);
    assert_eq!(
        b["groups"][0]["messages"][0]["body"],
        "unavailable until reconnected"
    );
    let device_id = b["me"].as_str().unwrap();
    server.join(&alice, &tablet, &k);
    let phone = server.act(&tablet, Action::List);
    assert_ne!(phone["me"], b["me"]);
    assert_eq!(phone["groups"][0]["messages"], json!([]));
    server.act(&tablet, post("after device admission"));
    server.round(&tablet);
    assert_eq!(server.round(&bob)["received"], 1); // applies the missing commit first
    assert_eq!(server.round(&bob)["received"], 1); // then new epoch content
    assert_eq!(server.round(&alice)["received"], 1);
    assert_eq!(
        server.act(&bob, Action::List)["groups"][0]["messages"][1]["body"],
        "after device admission"
    );
    server.act(&bob, post("stale offline send"));
    server.act(
        &alice,
        Action::Remove {
            group: k.clone(),
            member: device_id.into(),
        },
    );
    server.round(&alice);
    let denied = server.round(&bob);
    assert_eq!(denied["delivery"]["stale"], 1);
    assert_eq!(server.act(&bob, Action::List)["groups"], json!([]));
    assert_eq!(server.round(&tablet)["received"], 1);
    server.act(&alice, post("post removal text"));
    server.round(&alice);
    assert_eq!(server.round(&tablet)["received"], 1);
    assert_eq!(server.round(&bob)["received"], 0);
    for entry in std::fs::read_dir(data.join("sealed-v1")).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for secret in [
            "ZMC1.",
            "post removal text",
            "classified room",
            "after device admission",
            k.as_str(),
            device_id,
        ] {
            assert!(!text.contains(secret));
        }
    }
    drop((server, alice, bob, tablet));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn forged_receipts_and_rate_limits_never_acknowledge_ciphertext() {
    // Synthetic bounded HTTP responders. No group or wallet secrets are used.
    use std::io::{BufRead, BufReader, Write};
    for (code, body, expected_limited) in [
        (201, "0", false),
        (409, "9", false),
        (201, "wrong-index", false),
        (429, "", true),
    ] {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", server.local_addr().unwrap());
        let mut r = Round {
            origin,
            net: "mainnet".into(),
            pull: vec![],
            push: vec![Outbound {
                topic: fresh(),
                body: format!("ZME1.{}", fresh()),
                end: false,
            }],
            ack: vec![],
            fetched: 0,
            failed: false,
            limited: false,
            closed: None,
        };
        let worker = std::thread::spawn(move || {
            let mut replies = vec![(code, body)];
            if matches!(body, "0" | "9") {
                replies.push((200, "[\"wrong record\"]"));
            }
            server.set_nonblocking(true).unwrap();
            for (status, payload) in replies {
                let start = Instant::now();
                let mut stream = loop {
                    if let Ok((s, _)) = server.accept() {
                        break s;
                    }
                    assert!(start.elapsed() < Duration::from_secs(6));
                    std::thread::sleep(Duration::from_millis(5));
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut input = BufReader::new(&stream);
                let mut len = 0usize;
                loop {
                    let mut head = String::new();
                    assert!(input.read_line(&mut head).unwrap() > 0);
                    if head == "\r\n" {
                        break;
                    }
                    if let Some(n) = head.to_lowercase().strip_prefix("content-length:") {
                        len = n.trim().parse().unwrap();
                    }
                }
                assert!(len <= 1024);
                input.read_exact(&mut vec![0; len]).unwrap();
                write!(stream,"HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",payload.len()).unwrap();
            }
        });
        r.exchange(|| true);
        worker.join().unwrap();
        assert!(r.failed && r.ack.is_empty());
        assert_eq!(r.limited, expected_limited);
    }
}
