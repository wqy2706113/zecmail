use super::*;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    thread,
};
use zsocial::Draft;

/// Exercise the same public-node selection and block validation as the UI.
/// No wallet, login, file-backed cursor, queued events or broadcast.
#[test]
#[ignore = "live public mainnet, read only"]
fn public_mainnet_read_only() {
    let cfg = crate::settings::public_config(Network::Mainnet).unwrap();
    assert_eq!(cfg.mode, zecnero_wallet::NodeMode::Public);
    assert_eq!(cfg.url, "https://rpc.zecnero.org");
    assert!(cfg.cookie_path.is_none());
    let status = zecnero_wallet::node_status(&cfg, Network::Mainnet);
    assert!(status.reachable && status.network_matches && !status.rate_limited);
    println!(
        "public height={:?} health={:?}",
        status.blocks, status.health
    );
    let mut rpc = Reader::new(cfg, 1).unwrap();
    let mut cursor = Cursor::default();
    for round in 1..=3 {
        let start = std::time::Instant::now();
        let batch = fetch(&mut rpc, Network::Mainnet, cursor, || true).unwrap();
        cursor = batch.cursor;
        assert!(cursor.last >= cursor.first && cursor.first > 0);
        println!(
            "round={round} checked={}..{} single_reads={} events={} elapsed={:?}",
            cursor.first,
            cursor.last,
            cursor.single_reads,
            batch.events.len(),
            start.elapsed()
        );
    }
}

/// Read-only interoperability check against an explicitly selected RPC.
/// Never log the endpoint, addresses, transaction IDs or event contents.
#[test]
#[ignore = "requires a ZSOCIAL_READ_ONLY_NODE endpoint"]
fn inspect_public_blocks() {
    let url = std::env::var("ZSOCIAL_READ_ONLY_NODE").unwrap();
    let cfg = RpcConfig::custom(&url).unwrap_or_else(|_| panic!("Invalid endpoint"));
    let mut rpc = Reader::new(cfg, 1).unwrap_or_else(|_| panic!("Cannot configure RPC"));
    let mut c = Cursor::default();
    let expected = std::env::var("ZSOCIAL_EXPECT_TEXT").ok();
    let mut matches = 0;
    for round in 0..3 {
        let batch = fetch(&mut rpc, Network::Mainnet, c, || true).unwrap();
        println!(
            "round={round} blocks={}..{} verified events={}",
            batch.cursor.first,
            batch.cursor.last,
            batch.events.len()
        );
        for (h, e) in batch.events {
            println!("block={h} kind={} media={}", e.kind, e.media.len());
            if expected.as_ref() == Some(&e.text) && e.kind == "post" && e.media.is_empty() {
                matches += 1;
                println!("verified exact text at height {h}");
            }
        }
        c = batch.cursor;
    }
    if expected.is_some() {
        assert!(matches > 0, "No matching post in the scanned range")
    }
}

fn post(text: &str) -> Draft {
    Draft {
        kind: "post".into(),
        text: text.into(),
        ..Default::default()
    }
}
fn signed(seq: u64, text: &str) -> Event {
    Event::sign(&[88; 32], "regtest", zsocial::now(), seq, post(text)).unwrap()
}

#[test]
fn unread_counts_visible_new_posts_and_replies_across_restarts() {
    let temp = Scratch::new();
    let file = temp.0.join("regtest.vault");
    let mut v = Vault::open(&file, "regtest", PASS).unwrap();
    let root = signed(1, "first");
    v.chain
        .apply(batch(50, false, vec![root.clone()]), &v.me)
        .unwrap();
    assert_eq!(v.unread_count(), 0);
    let event = |who: u8, seq, kind: &str, target: &str, text: &str| {
        let draft = Draft {
            kind: kind.into(),
            target: target.into(),
            text: text.into(),
            ..Draft::default()
        };
        Event::sign(&[who; 32], "regtest", zsocial::now(), seq, draft).unwrap()
    };
    let mine = Event::sign(&v.seed, "regtest", zsocial::now(), 1, post("own")).unwrap();
    let blocked = event(77, 1, "post", "", "blocked");
    v.data.blocked.insert(blocked.author.clone());
    let reported = signed(3, "reported");
    v.data.reports.insert(reported.id.clone(), "hidden".into());
    v.data.filters.push("mute".into());
    let removed = signed(5, "deleted");
    let mut rows = batch(
        51,
        false,
        vec![
            mine,
            blocked,
            reported,
            signed(4, "MUTE me"),
            removed.clone(),
            event(88, 6, "delete", &removed.id, ""),
            event(88, 7, "reply", &root.id, "new reply"),
            event(88, 8, "repost", &root.id, ""),
            signed(9, "#ZecMail/frequency\nreal post"),
        ],
    );
    rows.events.push((25, signed(2, "backfilled")));
    v.chain.apply(rows, &v.me).unwrap();
    assert_eq!(v.snapshot()["community_unread"], 2);
    v.chain
        .apply(batch(52, false, vec![signed(10, "later")]), &v.me)
        .unwrap();
    let me = v.me.clone();
    assert!(v.mark_read(52, &me, "mainnet").is_err());
    assert!(v.mark_read(52, "wrong", "regtest").is_err());
    assert!(v.mark_read(55, &me, "regtest").is_err());
    assert_eq!(v.unread_count(), 3);
    assert_eq!(v.mark_read(51, &me, "regtest").unwrap()["count"], 1);
    assert_eq!(v.mark_read(50, &me, "regtest").unwrap()["count"], 1);
    drop(v);
    let mut v = Vault::open(&file, "regtest", PASS).unwrap();
    assert_eq!(v.unread_count(), 1);
    assert_eq!(v.mark_read(52, &me, "regtest").unwrap()["count"], 0);
    let many = (11..=120).map(|s| signed(s, "hello")).collect();
    v.chain.apply(batch(53, false, many), &v.me).unwrap();
    assert_eq!(v.unread_count(), 99);
    v.chain
        .apply(batch(53, true, vec![signed(121, "only one")]), &v.me)
        .unwrap();
    assert_eq!(v.unread_count(), 1);
}

#[test]
fn v3_rechecks_only_new_market_suffix_after_verifying_anchor() {
    let mut i = Index {
        enabled: true,
        market_version: 3,
        ..Default::default()
    };
    let old = signed(1, "keep");
    let recent = signed(2, "recheck");
    let pending = signed(3, "pending");
    i.apply(batch(11540, false, vec![old.clone()]), "").unwrap();
    i.apply(batch(11541, false, vec![recent.clone()]), "")
        .unwrap();
    i.cursor.first = 1;
    i.cursor.hash = "aa".repeat(32);
    i.read_through = None;
    i.reserve(pending.clone(), 11570);
    i.ensure_market_history();
    assert_eq!(i.read_through, Some(11541));
    assert_eq!(i.height(), 11540);
    assert_eq!(i.first(), 1);
    assert_eq!(i.tip, 11541);
    assert!(i.confirmed(&old.id) && !i.confirmed(&recent.id));
    assert_eq!(i.ids(false), [pending.id.as_str()]);
    assert_eq!(i.cursor.recheck, Some((11541, "aa".repeat(32))));
    assert!(super::super::zid::active_holds(&i, "mainnet").is_none());
    let mut restored: Index = serde_json::from_slice(&serde_json::to_vec(&i).unwrap()).unwrap();
    restored.ensure_market_history();
    assert!(restored.cursor == i.cursor);
}
fn batch(tip: u32, reset: bool, events: Vec<Event>) -> Batch {
    Batch {
        tip,
        reset,
        cursor: Cursor {
            last: tip,
            ..Default::default()
        },
        events: events.into_iter().map(|event| (tip, event)).collect(),
        times: HashMap::new(),
        sales: HashMap::new(),
    }
}

#[test]
fn mined_replayed_expired_and_disconnected() {
    let mut index = Index::default();
    let a = signed(1, "a");
    let b = signed(2, "b");
    let conflict = signed(1, "conflict");
    let me = a.author.clone();
    index.reserve(a.clone(), 10);
    assert_eq!(index.ids(false), [a.id.as_str()]);
    assert_eq!(
        index
            .apply(batch(5, false, vec![a.clone(), a.clone(), b.clone()]), &me)
            .unwrap(),
        2
    );
    assert!(index.ids(false).is_empty());
    assert_eq!(index.ids(true).len(), 2);
    index.apply(batch(6, false, vec![conflict]), &me).unwrap();
    assert!(index.confirmed(&a.id));
    assert_eq!(
        index.apply(batch(6, false, vec![a.clone()]), &me).unwrap(),
        0
    );
    index.apply(batch(7, true, vec![]), &me).unwrap();
    assert!(index.ids(true).is_empty());
    assert_eq!(index.ids(false), [a.id.as_str()]);
    index.apply(batch(11, false, vec![]), &me).unwrap();
    assert!(index.entries.is_empty());
    assert_eq!(index.reserved, 2);
}

#[test]
fn identity_history_is_independent_of_pruned_post_sequences_and_replays() {
    let post = signed(1, "a");
    let mint = Event::sign(
        &[88; 32],
        "regtest",
        zsocial::now(),
        1,
        Draft {
            kind: "zmint".into(),
            text: "abcd".repeat(256),
            ..Default::default()
        },
    )
    .unwrap();
    for mut events in [
        vec![(3, post.clone()), (6, mint.clone()), (8, mint.clone())],
        vec![(8, mint.clone()), (6, mint.clone()), (3, post.clone())],
        vec![(6, mint.clone()), (8, mint.clone())],
    ] {
        let mut i = Index::default();
        for (height, event) in events.drain(..) {
            i.apply(batch(height, false, vec![event]), "").unwrap();
        }
        let z: Vec<_> = i.entries.iter().filter(|x| x.event.id == mint.id).collect();
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].height, Some(6));
    }
}

#[test]
fn pre_v2_cursor_cannot_skip_market_history_on_upgrade() {
    let mut i = Index {
        enabled: true,
        full_z_history: true,
        ..Default::default()
    };
    let post = signed(1, "mined");
    let waiting = signed(2, "not mined");
    i.apply(batch(8, false, vec![post.clone()]), &post.author)
        .unwrap();
    i.cursor.floor = 1;
    i.reserve(waiting.clone(), 12);
    i.ensure_market_history();
    assert_eq!(
        (i.height(), i.tip, i.cursor.floor, i.reserved),
        (0, 0, 1, 2)
    );
    assert!(i.full_z_history && i.ids(true).is_empty());
    assert_eq!(i.ids(false), [waiting.id.as_str()]);
    i.apply(batch(8, false, vec![post.clone()]), &post.author)
        .unwrap();
    let mut restored: Index = serde_json::from_slice(&serde_json::to_vec(&i).unwrap()).unwrap();
    restored.ensure_market_history();
    assert!(restored.confirmed(&post.id));
}

#[test]
fn conflict_resolution_is_independent_of_scan_direction() {
    let a = signed(1, "a");
    let b = signed(1, "b");
    for (h, expected) in [(4, a.id.clone()), (5, a.id.clone().min(b.id.clone()))] {
        for order in [
            vec![(h, a.clone()), (5, b.clone())],
            vec![(5, b.clone()), (h, a.clone())],
        ] {
            let mut state = Index::default();
            state
                .apply(
                    Batch {
                        events: order,
                        ..batch(6, false, vec![])
                    },
                    "",
                )
                .unwrap();
            assert_eq!(state.ids(true), [expected.as_str()]);
        }
    }
}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("chain-{:032x}", rand::random::<u128>()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
const PASS: &str = "disposable community pass";

#[test]
fn fresh_public_reader_preserves_explicit_local_and_relay_choices() {
    let temp = Scratch::new();
    let file = temp.0.join("mainnet.vault");
    let mut v = Vault::open(&file, "mainnet", PASS).unwrap();
    let s = v.snapshot();
    assert_eq!(s["chain"], true);
    assert_eq!(s["chain_first"], 0);
    assert_eq!(s["chain_floor"], 1);
    assert_eq!(s["chain_limited"], false);
    assert_eq!(s["chain_pending"], json!([]));
    assert_eq!(s["relays"], json!([]));
    assert_eq!(s["auto_media"], true);
    assert!(!v.atomic_enabled);
    let publish =
        serde_json::from_value(json!({"op":"publish","kind":"post","text":"private"})).unwrap();
    assert!(v.update(publish).is_err());
    drop(v);
    let mut v = Vault::open(&file, "mainnet", PASS).unwrap();
    assert!(v.chain.enabled);
    let configure = serde_json::from_value(json!({"op":"configure","chain":false,
        "filters":[],"relays":["https://relay.example"],"kubo":"http://127.0.0.1:5001",
        "gateway":"http://127.0.0.1:8080","personalized":false,"auto_media":false}))
    .unwrap();
    v.update(configure).unwrap();
    drop(v);
    // Existing relay-only versions could have no chain sidecar at all.
    let old = temp.0.join("older.vault");
    fs::copy(&file, &old).unwrap();
    for path in [file, old] {
        let v = Vault::open(&path, "mainnet", PASS).unwrap();
        assert!(!v.chain.enabled);
        assert_eq!(v.data.relays.len(), 1);
        assert!(!v.data.auto_media);
    }
}

#[test]
fn finished_recent_history_resumes_at_the_previous_boundary_and_survives_restart() {
    let temp = Scratch::new();
    let file = temp.0.join("mainnet.vault");
    let mut v = Vault::open(&file, "mainnet", PASS).unwrap();
    let event =
        |seq, text| Event::sign(&v.seed, "mainnet", zsocial::now(), seq, post(text)).unwrap();
    let (old, recent, pending) = (event(1, "old"), event(2, "recent"), event(3, "pending"));
    v.chain
        .apply(batch(8561, false, vec![recent.clone()]), &v.me)
        .unwrap();
    v.chain.reserve(pending.clone(), 8600);
    v.chain.cursor = Cursor {
        first: 7122,
        floor: 7122,
        before: "aa".repeat(32),
        last: 8561,
        hash: "bb".repeat(32),
        single_reads: true,
        blocks: vec![Block {
            height: 8561,
            time: 1,
            txs: 1,
            hash: "bb".repeat(32),
        }],
        ..Default::default()
    };
    v.save_index(&v.chain).unwrap();
    drop(v);
    let v = Vault::open(&file, "mainnet", PASS).unwrap();
    let s = v.snapshot();
    assert_eq!(s["chain_first"], 7122);
    assert_eq!(s["chain_floor"], 1);
    assert_eq!(s["chain_remaining"], 7121);
    assert_eq!(s["zid"]["ready"], true);
    assert!(!v.atomic_enabled && v.chain.cursor.single_reads);
    assert_eq!(v.chain.cursor.before, "aa".repeat(32));
    assert_eq!(v.chain.cursor.floor, 1);
    assert_eq!(span(&v.chain.cursor, 8561), Some((7110, 7121, true)));
    let mut older = batch(8561, false, vec![]);
    older.cursor = v.chain.cursor.clone();
    older.cursor.first = 7110;
    older.cursor.before = "cc".repeat(32);
    older.events.push((7110, old.clone()));
    let (next, n) = v.chain.advance(older, &v.me).unwrap();
    assert_eq!(n, 1);
    v.save_index(&next).unwrap();
    drop(v);
    let v = Vault::open(&file, "mainnet", PASS).unwrap();
    assert_eq!(v.chain.anchor(), "bb".repeat(32));
    assert_eq!(v.chain.cursor.before, "cc".repeat(32));
    assert_eq!(
        (v.chain.first(), v.chain.height(), v.chain.remaining()),
        (7110, 8561, 7109)
    );
    assert!(v.chain.confirmed(&recent.id) && v.chain.confirmed(&old.id));
    assert_eq!(v.chain.ids(false), [pending.id.as_str()]);
    assert_eq!(v.chain.reserved, 3);
}

#[test]
fn fresh_history_prioritizes_new_blocks_and_reaches_block_one_without_gaps() {
    let mut c = Cursor::default();
    assert_eq!(span(&c, 0), None);
    assert_eq!(span(&c, 2), Some((1, 2, false)));
    let (first, last, backfill) = span(&c, 8561).unwrap();
    assert!(!backfill);
    assert_eq!((first, last), (8550, 8561));
    c.first = first;
    c.last = last;
    c.blocks.push(Block {
        height: last,
        time: 1,
        txs: 1,
        hash: "aa".repeat(32),
    });
    assert_eq!(span(&c, 8562), Some((8562, 8562, false)));
    c.last = 8562;
    while let Some((start, end, backfill)) = span(&c, 8562) {
        assert!(backfill && start > 0 && start <= end && end - start < BATCH);
        assert_eq!(end + 1, c.first);
        c.first = start;
    }
    assert_eq!(c.first, 1);
    assert_eq!(span(&c, 8563), Some((8563, 8563, false)));
}

#[test]
fn pending_attempts_settle_without_waiting_for_unrelated_history() {
    let mut i = Index::default();
    let pending = signed(1, "pending");
    let confirmed = signed(2, "confirmed");
    i.reserve(pending.clone(), 8600);
    i.reserve(confirmed.clone(), 8600);
    let mut page = batch(8601, false, vec![]);
    page.cursor.first = 8590;
    page.events.push((8599, confirmed.clone()));
    i.apply(page, "").unwrap();
    assert!(i.confirmed(&confirmed.id));
    assert_eq!(i.ids(false), [pending.id.as_str()]);
    let mut older = batch(8601, false, vec![]);
    older.cursor.first = 8600 - EXPIRY_DELTA;
    i.apply(older, "").unwrap();
    assert!(i.remaining() > 0);
    assert!(i.ids(false).is_empty());
    assert!(i.confirmed(&confirmed.id));
}

#[test]
fn at_capacity_neither_posts_nor_unchecked_blocks_are_lost() {
    let mut i = Index::default();
    let post = signed(1, "cached post");
    i.apply(batch(8561, false, vec![post.clone()]), "").unwrap();
    i.cursor.first = 7122;
    // Bulk-fill only the previously checked in-memory fixture. The block
    // under test contains a distinct, freshly signed earlier publication.
    let template = i.entries[0].clone();
    for n in 2..=MAX_EVENTS {
        let mut entry = template.clone();
        entry.event.seq = n as u64;
        entry.event.id = format!("{n:064x}");
        i.entries.push(entry);
    }
    let mut older = batch(8561, false, vec![]);
    older.cursor.first = 7110;
    older
        .events
        .push((7111, signed(MAX_EVENTS as u64 + 1, "earlier post")));
    let (paused, received) = i.advance(older, "").unwrap();
    assert_eq!(received, 0);
    assert_eq!(paused.entries.len(), MAX_EVENTS);
    assert!(paused.confirmed(&post.id));
    assert!(paused.limited());
    assert_eq!(paused.first(), 7122);
    assert_eq!(span(&paused.cursor, 8561), None);
}

#[test]
fn separate_encrypted_histories_and_no_publish_bypass() {
    let temp = Scratch::new();
    let file = temp.0.join("regtest.vault");
    let mut v = Vault::open(&file, "regtest", PASS).unwrap();
    let publish = || {
        serde_json::from_value(json!({"op":"publish","kind":"post","text":"stay offline"})).unwrap()
    };
    let configure = |enabled: bool| {
        serde_json::from_value(json!({"op":"configure","chain":enabled,"filters":[],"relays":[],
        "kubo":"http://127.0.0.1:5001","gateway":"http://127.0.0.1:8080","personalized":false,"auto_media":false})).unwrap()
    };
    v.update(configure(false)).unwrap();
    v.update(publish()).unwrap();
    let local = v.data.events[0].id.clone();
    v.update(configure(true)).unwrap();
    assert!(v.update(publish()).is_err());
    assert!(v.visible().is_empty());
    assert!(v
        .publish(Draft {
            kind: "reaction".into(),
            target: local,
            ..Default::default()
        })
        .is_err());
    let event = v.publish(post("public but encrypted locally")).unwrap();
    assert_eq!(event.seq, 2);
    check(&v, &event).unwrap();
    v.chain.reserve(event.clone(), 30);
    assert!(check(&v, &event).is_err());
    v.save_index(&v.chain).unwrap();
    let raw = fs::read(file.with_extension("chain")).unwrap();
    assert!(!raw
        .windows(event.text.len())
        .any(|w| w == event.text.as_bytes()));
    drop(v);
    let mut v = Vault::open(&file, "regtest", PASS).unwrap();
    assert_eq!(v.visible(), vec![&event]);
    let like = Draft {
        kind: "reaction".into(),
        target: event.id.clone(),
        ..Default::default()
    };
    assert!(v.publish(like.clone()).is_err());
    v.chain.apply(batch(7, false, vec![event]), &v.me).unwrap();
    assert!(v.publish(like).is_ok());
    v.update(configure(false)).unwrap();
    assert_eq!(v.visible().len(), 1);
    assert_eq!(v.visible()[0].text, "stay offline");
    assert_eq!(v.publish(post("new")).unwrap().seq, 3);
    assert_eq!(super::super::sync::pending(&v.data, &v.me), 1);
}

// One HTTP connection per request, bound strictly to loopback. No spend RPC.
fn loopback(
    calls: usize,
    mut reply: impl FnMut(usize, Value, TcpStream) + Send + 'static,
) -> (Reader, thread::JoinHandle<()>) {
    serve(move |i, request, socket| {
        reply(i, request, socket);
        i + 1 == calls
    })
}

fn serve(
    mut reply: impl FnMut(usize, Value, TcpStream) -> bool + Send + 'static,
) -> (Reader, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut cfg = RpcConfig::custom(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    cfg.timeout_secs = 5;
    let rpc = Reader::new(cfg, 1).unwrap();
    let join = thread::spawn(move || {
        for i in 0.. {
            let (socket, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&socket);
            let mut len = 0usize;
            loop {
                let mut line = String::new();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                if line.trim().is_empty() {
                    break;
                }
                if let Some(s) = line.to_lowercase().strip_prefix("content-length:") {
                    len = s.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            if reply(i, serde_json::from_slice(&body).unwrap(), socket) {
                break;
            }
        }
    });
    (rpc, join)
}

fn respond(mut socket: TcpStream, status: u16, payload: Value) {
    let response = payload.to_string();
    write!(socket,"HTTP/1.1 {status} Reply\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",response.len(),response).unwrap();
}

fn node(block: Vec<u8>, block_hash: String, calls: usize) -> (Reader, thread::JoinHandle<()>) {
    loopback(calls, move |_, req, socket| {
        let result = match req["method"].as_str().unwrap() {
            "getblockchaininfo" => json!({"blocks":1,"chain":"test"}),
            "getblockhash" if req["params"] == json!([0]) => json!(REGTEST_GENESIS_HASH),
            "getblockhash" if req["params"] == json!([1]) => json!(block_hash),
            "getblock" if req["params"] == json!(["1", 0]) => json!(hex::encode(&block)),
            _ => panic!("unexpected method"),
        };
        respond(
            socket,
            200,
            json!({"id":req["id"],"jsonrpc":"2.0","result":result}),
        );
    })
}
#[test]
fn node_network_and_corrupt_block_fail_closed() {
    for (network, n, err) in [
        (Network::Mainnet, 1, WRONG),
        (Network::Testnet, 2, WRONG),
        (Network::Regtest, 4, INVALID),
    ] {
        let (mut rpc, join) = node(vec![0; 142], "00".repeat(32), n);
        assert_eq!(
            fetch(&mut rpc, network, Cursor::default(), || true)
                .err()
                .as_deref(),
            Some(err)
        );
        join.join().unwrap();
    }
}

// A transaction with an empty input/output vector is enough to check the
// parser and Merkle binding. No note material or spending keys are used.
fn synthetic_tip() -> (Vec<u8>, String) {
    let mut block = vec![0u8; 142];
    let mut previous = hex::decode(REGTEST_GENESIS_HASH).unwrap();
    previous.reverse();
    block[4..36].copy_from_slice(&previous);
    block[100..104].copy_from_slice(&1000u32.to_le_bytes());
    block[141] = 1;
    block.extend([1u8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let txs = zecnero_wallet::sapling::parse_block_txs(&block).unwrap();
    let root: [u8; 32] = txs[0].txid().into();
    block[36..68].copy_from_slice(&root);
    let (hdr, _) = zecnero_wallet::sapling::parse_block(&block).unwrap();
    (block, hdr.hash)
}

#[test]
fn community_request_budget_includes_cold_idle_and_incremental_reads() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering::SeqCst},
        Arc,
    };
    // First scan 25 blocks (12 + 12 + 1), poll the unchanged tip, then
    // serve one new block. Count actual HTTP envelopes and JSON-RPC methods.
    let (mut block, mut last) = synthetic_tip();
    let mut hashes = vec![REGTEST_GENESIS_HASH.to_string(), last.clone()];
    let mut blocks = vec![String::new(), hex::encode(&block)];
    for _ in 2..=26 {
        let mut prev = hex::decode(&last).unwrap();
        prev.reverse();
        block[4..36].copy_from_slice(&prev);
        last = zecnero_wallet::sapling::parse_block(&block).unwrap().0.hash;
        blocks.push(hex::encode(&block));
        hashes.push(last.clone());
    }
    let http = Arc::new(AtomicUsize::new(0));
    let methods = Arc::new(AtomicUsize::new(0));
    let tip = Arc::new(AtomicUsize::new(25));
    let (num, count, height) = (http.clone(), methods.clone(), tip.clone());
    let mut seen = std::collections::HashSet::new();
    let (mut reader, join) = serve(move |i, request, socket| {
        num.store(i + 1, SeqCst);
        let mut reply = |r: &Value| {
            count.fetch_add(1, SeqCst);
            let result = match r["method"].as_str().unwrap() {
                "getblockchaininfo" => json!({"chain":"test","blocks":height.load(SeqCst)}),
                "getblockhash" => json!(hashes[r["params"][0].as_u64().unwrap() as usize]),
                "getblock" => {
                    let h = r["params"][0].as_str().unwrap().parse::<usize>().unwrap();
                    assert!((1..=26).contains(&h) && seen.insert(h));
                    json!(blocks[h])
                }
                _ => panic!("unexpected method"),
            };
            json!({"id":r["id"],"result":result})
        };
        let response = match request.as_array() {
            Some(batch) => Value::Array(batch.iter().map(reply).collect()),
            None => reply(&request),
        };
        respond(socket, 200, response);
        i + 1 == 17
    });
    let totals = || (http.load(SeqCst), methods.load(SeqCst));
    let mut c = fetch(&mut reader, Network::Regtest, Cursor::default(), || true).unwrap().cursor;
    assert_eq!((c.first, c.last), (14, 25));
    assert_eq!(totals(), (5, 16));
    let mut groups = 0;
    while c.first > 1 {
        c = fetch(&mut reader, Network::Regtest, c, || true).unwrap().cursor;
        groups += 1;
        assert!(groups <= 2);
    }
    let cold = 25 + 4 + 2 + 3 * groups;
    assert_eq!(totals(), (9, cold));
    c = fetch(&mut reader, Network::Regtest, c, || true).unwrap().cursor;
    assert_eq!(totals(), (12, cold + 3));
    tip.store(26, SeqCst);
    c = fetch(&mut reader, Network::Regtest, c, || true).unwrap().cursor;
    assert_eq!((c.first, c.last), (1, 26));
    assert_eq!(totals(), (17, cold + 8));
    join.join().unwrap();
}

#[test]
fn public_reader_paces_rejected_arrays_and_single_requests() {
    let (mut reader, join) = loopback(4, |i, request, socket| {
        if i == 0 {
            assert_eq!(request.as_array().unwrap().len(), 3);
            respond(socket, 400, json!({"error":"array refused"}));
        } else {
            assert_eq!(request["params"][0], json!(i));
            respond(socket, 200, json!({"id":request["id"],"result":i}));
        }
    });
    // Exercise the public scheduling path using the loopback transport only.
    reader.public_next = Some(Instant::now());
    let started = Instant::now();
    let calls: Vec<_> = (1..=3).map(|h| ("getblockhash", json!([h]))).collect();
    assert_eq!(reader.read(&calls, &|| true).unwrap(), vec![json!(1), json!(2), json!(3)]);
    assert!(started.elapsed() >= PUBLIC_SPACING * 3);
    join.join().unwrap();
}

#[test]
fn a_full_page_needs_two_http_requests_and_still_checks_both_anchors() {
    // The upper block was verified previously, even if the old client had
    // persisted a transient switch to single requests. Return all IDs in
    // reverse order to exercise the wallet's batch decoder.
    for corrupt in [None, Some("lower"), Some("upper")] {
        let (mut block, mut last) = synthetic_tip();
        let mut blocks = vec![hex::encode(&block)];
        for _ in 1..BATCH {
            let mut prev = hex::decode(&last).unwrap();
            prev.reverse();
            block[4..36].copy_from_slice(&prev);
            last = zecnero_wallet::sapling::parse_block(&block).unwrap().0.hash;
            blocks.push(hex::encode(&block));
        }
        let tip = BATCH + 1;
        let anchor = "ee".repeat(32);
        let c = Cursor {
            first: tip,
            last: tip,
            hash: anchor.clone(),
            before: if corrupt == Some("upper") {
                "ab".repeat(32)
            } else {
                last
            },
            single_reads: true,
            blocks: vec![Block {
                height: tip,
                time: 1001,
                txs: 1,
                hash: anchor.clone(),
            }],
            ..Default::default()
        };
        let (mut reader, join) = loopback(2, move |round, req, socket| {
            let requests = req.as_array().unwrap();
            assert_eq!(requests.len(), if round == 0 { 4 } else { BATCH as usize });
            let replies: Vec<_> = requests
                .iter()
                .enumerate()
                .rev()
                .map(|(i, r)| {
                    let result = match r["method"].as_str().unwrap() {
                        "getblockchaininfo" => json!({"blocks":tip,"chain":"test"}),
                        "getblockhash" if r["params"] == json!([tip]) => json!(anchor),
                        "getblockhash" if r["params"] == json!([0]) => {
                            if i == 3 && corrupt == Some("lower") {
                                json!("ff".repeat(32))
                            } else {
                                json!(REGTEST_GENESIS_HASH)
                            }
                        }
                        "getblock" => {
                            assert_eq!(r["params"], json!([(i + 1).to_string(), 0]));
                            json!(blocks[i])
                        }
                        _ => panic!("unexpected method"),
                    };
                    json!({"jsonrpc":"2.0","id":r["id"],"result":result})
                })
                .collect();
            respond(socket, 200, Value::Array(replies));
        });
        let result = fetch(&mut reader, Network::Regtest, c.clone(), || true);
        if corrupt.is_some() {
            assert_eq!(result.err().as_deref(), Some(CHANGED));
        } else {
            let batch = result.unwrap();
            assert_eq!(batch.cursor.first, 1);
            assert_eq!(batch.cursor.before, REGTEST_GENESIS_HASH);
            assert_eq!(batch.cursor.hash, c.hash);
            assert!(!batch.cursor.single_reads);
        }
        join.join().unwrap();
    }
}

#[test]
fn rejected_arrays_use_bounded_parallel_singles_then_reprobe() {
    let mut pending = Vec::new();
    let (mut reader, join) = loopback(9, move |i, req, socket| {
        let reply = |r: &Value| json!({"id":r["id"],"result":r["params"][0]});
        match i {
            0 | 1 => {
                assert_eq!(req.as_array().unwrap().len(), if i == 0 { 6 } else { 4 });
                respond(socket, 400, json!({"error":"array refused"}));
            }
            2..=7 => {
                // No single call can finish until all three are in flight.
                assert!(req.is_object());
                pending.push((socket, reply(&req)));
                if pending.len() == SINGLE_CONCURRENCY {
                    for (s, v) in pending.drain(..).rev() {
                        respond(s, 200, v);
                    }
                }
            }
            _ => {
                let batch = req.as_array().unwrap();
                assert_eq!(batch.len(), 6);
                respond(socket, 200, Value::Array(batch.iter().map(reply).collect()));
            }
        }
    });
    let calls: Vec<_> = (1..=6).map(|h| ("getblockhash", json!([h]))).collect();
    let expected: Vec<_> = (1..=6).map(Value::from).collect();
    assert_eq!(reader.read(&calls, &|| true).unwrap(), expected);
    assert_eq!(reader.width, 1);
    reader.retry = Some(Instant::now());
    assert_eq!(reader.read(&calls, &|| true).unwrap(), expected);
    assert_eq!(reader.width, BATCH as usize);
    join.join().unwrap();
}

#[test]
fn rate_limit_and_cancellation_do_not_trigger_fallback_requests() {
    let calls: Vec<_> = (1..=6).map(|h| ("getblockhash", json!([h]))).collect();
    let (mut reader, join) = loopback(1, |_, req, socket| {
        assert_eq!(req.as_array().unwrap().len(), 6);
        respond(socket, 429, json!({"error":"busy"}));
    });
    assert_eq!(reader.read(&calls, &|| false).unwrap_err(), LOCKED);
    assert_eq!(reader.read(&calls, &|| true).unwrap_err(), BUSY);
    assert_eq!(reader.width, BATCH as usize);
    join.join().unwrap();
}

#[test]
fn read_backoff_counts_actual_failures_and_resets_on_success() {
    let mut failures = ReadFailures::default();
    let interrupted = rpc_error(
        "getblock",
        WalletError::NodeUnreachable("internal URL".into()),
    );
    assert_eq!(interrupted, READ_FAILED);
    assert_eq!(failures.observe(Some(&interrupted)), Some(2));
    assert_eq!(failures.observe(Some(BUSY)), Some(4));
    assert_eq!(failures.observe(Some(BUSY)), None);
    assert_eq!(failures.observe(Some(READ_FAILED)), None);
    assert_eq!(failures.observe(None), None);
    assert_eq!(failures.observe(Some(BUSY)), Some(2));
    let auth = rpc_error(
        "getblockhash",
        WalletError::CookieUnreadable("local path".into()),
    );
    assert_eq!(auth, AUTH_FAILED);
    for err in [
        WRONG,
        INVALID,
        LOCKED,
        AUTH_FAILED,
        OFFLINE,
        RPC_FAILED,
        CHANGED,
    ] {
        assert_eq!(failures.observe(Some(err)), None);
        assert_eq!(failures.observe(Some(BUSY)), Some(2));
    }
}

#[test]
#[ignore = "requires archived raw public blocks 1..8575, served on loopback only"]
fn offline_archive_from_empty_to_block_one() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    const GENESIS: &str = "a958c0b223f80f8569abce5693a21f5c38ab5143bc49e169c8a1443ed6ee0195";
    const FIRST: &str = "baa54897c2b6affedc33f4d503be506db6c9c448f85d8e6870837333f4bdb3fc";
    let early = PathBuf::from(std::env::var_os("ZECMAIL_EARLY_BLOCKS").unwrap());
    let recent = PathBuf::from(std::env::var_os("ZECMAIL_RECENT_BLOCKS").unwrap());
    let raw = move |h: u32| {
        assert!((1..=8575).contains(&h));
        let root = if h < 6900 { &early } else { &recent };
        fs::read(root.join(h.to_string())).unwrap()
    };
    let requests = Arc::new(AtomicUsize::new(0));
    let counter = requests.clone();
    let mut seen = std::collections::HashSet::new();
    let (mut reader, join) = serve(move |round, request, socket| {
        counter.store(round + 1, Ordering::Relaxed);
        let mut reply = |r: &Value| {
            let result = match r["method"].as_str().unwrap() {
                "getblockchaininfo" => json!({"chain":"main","blocks":8575}),
                "getblockhash" => {
                    let h = r["params"][0].as_u64().unwrap() as u32;
                    if h == 0 {
                        json!(GENESIS)
                    } else {
                        json!(
                            zecnero_wallet::sapling::parse_block(&raw(h))
                                .unwrap()
                                .0
                                .hash
                        )
                    }
                }
                "getblock" => {
                    let h: u32 = r["params"][0].as_str().unwrap().parse().unwrap();
                    assert!(seen.insert(h), "duplicate block {h}");
                    json!(hex::encode(raw(h)))
                }
                _ => panic!("unexpected method"),
            };
            json!({"id":r["id"],"jsonrpc":"2.0","result":result})
        };
        let response = match request.as_array() {
            Some(batch) => {
                assert!(batch.len() <= BATCH as usize);
                Value::Array(batch.iter().map(reply).collect())
            }
            None => reply(&request),
        };
        respond(socket, 200, response);
        seen.len() == 8575
    });
    let started = Instant::now();
    let mut index = Index {
        enabled: true,
        ..Default::default()
    };
    index.ensure_market_history();
    let mut rounds = 0;
    let mut restarted = false;
    while index.first() != FIRST_BLOCK {
        let first = index.first();
        let batch = fetch(&mut reader, Network::Mainnet, index.cursor.clone(), || true).unwrap();
        index = index.advance(batch, "").unwrap().0;
        assert!(!index.limited() && index.height() == 8575 && index.first() > 0);
        assert!(first == 0 || index.first() < first);
        if !restarted && index.first() < 7160 {
            assert!(!index.confirmed(FIRST));
            index = serde_json::from_slice(&serde_json::to_vec(&index).unwrap()).unwrap();
            index.ensure_market_history();
            restarted = true;
        }
        if index.first() <= 6210 {
            assert!(index.confirmed(FIRST));
        }
        rounds += 1;
    }
    join.join().unwrap();
    assert!(restarted && index.remaining() == 0 && index.cursor.before == GENESIS);
    let posts: Vec<_> = index
        .entries
        .iter()
        .filter(|r| r.event.kind == "post")
        .collect();
    let first = posts.iter().min_by_key(|r| r.height).unwrap();
    assert_eq!(first.height, Some(6210));
    assert_eq!(first.event.id, FIRST);
    assert_eq!(posts.len(), 9);
    println!(
        "Archive 1..8575: {} events, {} posts, {rounds} rounds, {} HTTP requests in {:?}",
        index.entries.len(),
        posts.len(),
        requests.load(Ordering::Relaxed),
        started.elapsed()
    );
}

#[test]
fn upgrades_old_cursor_once_and_preserves_pending() {
    let (block, hash) = synthetic_tip();
    let old = json!({"last":1,"first":1,"floor":1,"before":REGTEST_GENESIS_HASH,"hash":hash,"single_reads":true});
    let cursor: Cursor = serde_json::from_value(old).unwrap();
    assert!(cursor.blocks.is_empty());
    let (mut rpc, join) = node(block, hash.clone(), 9);
    let mut index = Index {
        enabled: true,
        cursor: cursor.clone(),
        ..Default::default()
    };
    let waiting = signed(9, "not mined");
    index.reserve(waiting.clone(), 10);
    let batch = fetch(&mut rpc, Network::Regtest, cursor, || true).unwrap();
    assert!(!batch.reset);
    assert_eq!(index.apply(batch, &waiting.author).unwrap(), 0);
    assert_eq!(index.ids(false), [waiting.id.as_str()]);
    assert_eq!(
        json!(index.blocks()),
        json!([{"height":1,"time":1000,"txs":1,"hash":hash}])
    );
    let restored: Index = serde_json::from_slice(&serde_json::to_vec(&index).unwrap()).unwrap();
    // The next sync only checks chain/network and the tip hash. No getblock.
    let second = fetch(&mut rpc, Network::Regtest, restored.cursor, || true).unwrap();
    assert!(second.cursor == index.cursor);
    index.enabled = false;
    assert!(index.blocks().is_empty());
    join.join().unwrap();
}

#[test]
fn reorg_replaces_cached_block_details() {
    let (block, hash) = synthetic_tip();
    let (mut rpc, join) = node(block, hash.clone(), 6);
    let stale = "ab".repeat(32);
    let cursor = Cursor {
        last: 1,
        first: 1,
        floor: 1,
        before: REGTEST_GENESIS_HASH.into(),
        hash: stale.clone(),
        blocks: vec![Block {
            height: 1,
            time: 999,
            txs: 3,
            hash: stale,
        }],
        ..Default::default()
    };
    let batch = fetch(&mut rpc, Network::Regtest, cursor, || true).unwrap();
    assert!(batch.reset);
    assert_eq!(
        json!(batch.cursor.blocks),
        json!([{"height":1,"time":1000,"txs":1,"hash":hash}])
    );
    join.join().unwrap();
}

#[test]
#[ignore = "stage 1 of the offline wallet integration test"]
fn social_fixture_create() {
    let text = "#ZecMail/cypherpunk\n".to_owned() + &"中文长帖 · 커뮤니티 · hello ".repeat(10);
    let event = signed(1, &text);
    let payments = wire::payments(Network::Regtest, &event).unwrap();
    assert!(payments.len() > 1);
    let path = std::env::var_os("ZSOCIAL_TEST_PAYMENTS").unwrap();
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .unwrap();
    serde_json::to_writer(file, &payments).unwrap();
}

#[test]
#[ignore = "stage 3 of the offline wallet integration test"]
fn social_fixture_read() {
    let tx = fs::read_to_string(std::env::var_os("ZSOCIAL_TEST_TX").unwrap()).unwrap();
    let mut block = vec![0u8; 142];
    let mut genesis = hex::decode(REGTEST_GENESIS_HASH).unwrap();
    genesis.reverse();
    block[4..36].copy_from_slice(&genesis);
    block[100..104].copy_from_slice(&(zsocial::now() as u32).to_le_bytes());
    block[141] = 1;
    block.extend(hex::decode(tx).unwrap());
    let txs = zecnero_wallet::sapling::parse_block_txs(&block).unwrap();
    let root: [u8; 32] = txs[0].txid().into();
    block[36..68].copy_from_slice(&root);
    let (hdr, _) = zecnero_wallet::sapling::parse_block(&block).unwrap();
    let (mut rpc, join) = node(block.clone(), hdr.hash, 10);
    let temp = Scratch::new();
    let mut ids = vec![];
    for name in ["reader-a", "reader-b"] {
        let mut v = Vault::open(&temp.0.join(name), "regtest", PASS).unwrap();
        let result = fetch(&mut rpc, Network::Regtest, Cursor::default(), || true).unwrap();
        assert_eq!(v.chain.apply(result, &v.me).unwrap(), 1);
        let event = &v.chain.entries[0].event;
        assert_eq!(
            event.text,
            "#ZecMail/cypherpunk\n".to_owned() + &"中文长帖 · 커뮤니티 · hello ".repeat(10)
        );
        assert_eq!(event.author, zsocial::author(&[88; 32]).unwrap());
        assert!(v.chain.confirmed(&event.id));
        ids.push(event.id.clone());
        v.save_index(&v.chain).unwrap();
    }
    join.join().unwrap();
    assert_eq!(ids[0], ids[1]);
    block[36] ^= 1;
    assert!(wire::read_block(Network::Regtest, &block).is_err());
}
