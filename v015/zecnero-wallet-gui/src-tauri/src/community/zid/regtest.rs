//! Explicit opt-in only. Use a disposable local Regtest node with Orchard
//! enabled at height 1, no other clients, and its own cookie. This test mines
//! blocks. All wallets and community vaults are created in temporary folders.
//! Run these tests individually, never concurrently on the same chain.
use super::super::{run, tests::Scratch};
use crate::commands::{self, lock, App, AppState};
use crate::settings::SettingsView;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tauri::{
    async_runtime::block_on,
    test::{mock_builder, mock_context, noop_assets, MockRuntime},
    Manager,
};
use zecnero_wallet::{
    params::REGTEST_GENESIS_HASH, rpc::Rpc, Network, NodeMode, RpcConfig, SeedPhrase,
};

const PORT: u16 = 29631;
const PRICE: &str = "10000000";
const WALLET_PASS: &str = "temporary test passphrase";
const SOCIAL_PASS: &str = "temporary community passphrase";
// Same Regtest mining sink as community_regtest_round_trip.
const ELSEWHERE: &str = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";
type Client = tauri::App<MockRuntime>;

fn isolated_node() -> (Rpc, PathBuf) {
    assert_eq!(std::env::var("ZID_REGTEST").as_deref(), Ok("1"));
    let cookie = PathBuf::from(std::env::var_os("ZSOCIAL_REGTEST_COOKIE").expect("Regtest cookie"));
    assert!(
        cookie.is_absolute()
            && cookie.is_file()
            && cookie
                .file_name()
                .is_some_and(|s| s == ".cookie" || s == "chain-regtest.cookie")
    );
    let rpc = Rpc::new(RpcConfig {
        url: format!("http://127.0.0.1:{PORT}"),
        mode: NodeMode::OwnNode,
        timeout_secs: 120,
        cookie_path: Some(cookie.clone()),
    })
    .unwrap();
    assert_eq!(rpc.block_hash(0).unwrap(), REGTEST_GENESIS_HASH);
    assert_eq!(rpc.blockchain_info().unwrap()["chain"], "test");
    assert!(rpc.block_count().unwrap() < 500);
    assert!(rpc.raw_mempool().unwrap().is_empty());
    (rpc, cookie)
}

fn invoke(t: &Client, request: Value) -> Result<Value, String> {
    run(
        &t.state::<AppState>(),
        serde_json::from_value(request).unwrap(),
    )
}

fn snapshot(t: &Client) -> Value {
    invoke(t, json!({"op":"snapshot"})).unwrap()
}

struct Account {
    app: Client,
    _dir: Scratch,
}

impl Drop for Account {
    fn drop(&mut self) {
        // Stop the sync worker even if a later assertion fails.
        let _ = self.app.state::<AppState>().set_wallet(None);
    }
}

fn account(cookie: &Path) -> Account {
    let dir = Scratch::new();
    fs::create_dir_all(dir.0.join("wallets")).unwrap();
    let state = App::with_wallet_dir(dir.0.join("config"), Some(dir.0.join("wallets")));
    let app = mock_builder()
        .manage(state)
        .build(mock_context(noop_assets()))
        .unwrap();
    let account = Account { app, _dir: dir };
    let t = &account.app;
    block_on(commands::settings_set(
        t.state(),
        SettingsView {
            managed:false, managed_available:false,
            network: Network::Regtest,
            node_mode: NodeMode::OwnNode,
            rpc_port: PORT,
            cookie_path: cookie.display().to_string(),
            custom_url: String::new(),
            allow_unshielded_coinbase: false,
            public_url: String::new(),
            networks: Vec::new(),
        },
    ))
    .unwrap();
    block_on(commands::restore_wallet(
        t.state(),
        SeedPhrase::generate().phrase().into(),
        WALLET_PASS.into(),
        WALLET_PASS.into(),
        None,
    ))
    .unwrap();
    invoke(t, json!({"op":"open","password":SOCIAL_PASS})).unwrap();
    // The configure request requires these two unused media URLs. No relay,
    // media fetch, upload, or node-start request is made.
    invoke(
        t,
        json!({"op":"configure","chain":true,"filters":[],"relays":[],
        "kubo":"http://127.0.0.1:5001","gateway":"http://127.0.0.1:8080",
        "personalized":false,"auto_media":false}),
    )
    .unwrap();
    let history = invoke(t, json!({"op":"z_history"})).unwrap();
    assert_eq!(history["network"], "regtest");
    account
}

fn mine(rpc: &Rpc, n: u32, to: &str) {
    rpc.call("generatetoaddress", json!([n, to])).unwrap();
}

fn wait_wallet(t: &Client, tip: u32) {
    let state = t.state::<AppState>();
    let start = Instant::now();
    loop {
        state.worker.fresh_round(Duration::from_secs(60));
        let sync = lock(&state.view).sync.clone();
        if sync.scanned_height == Some(tip) && sync.transparent_height == tip && sync.caught_up {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(300),
            "wallet sync timed out at tip {tip}"
        );
    }
}

fn sync_clients<const N: usize>(rpc: &Rpc, clients: [&Client; N]) {
    let tip = rpc.block_count().unwrap();
    for t in clients {
        wait_wallet(t, tip);
        for _ in 0..80 {
            invoke(t, json!({"op":"sync"})).unwrap();
            let s = snapshot(t);
            if s["chain_height"] == tip && s["zid"]["ready"] == true {
                break;
            }
        }
        let s = snapshot(t);
        assert_eq!(s["chain_height"], tip);
        assert_eq!(s["zid"]["ready"], true);
    }
}

fn fund_pair(rpc: &Rpc, clients: [&Client; 2]) {
    // Mature one coinbase per test wallet, then fund each Orchard account.
    for t in clients {
        mine(
            rpc,
            1,
            &block_on(commands::receive_address(t.state())).unwrap().addr,
        );
    }
    mine(rpc, 100, ELSEWHERE);
    for t in clients {
        wait_wallet(t, rpc.block_count().unwrap());
        let shield = block_on(commands::shield_preview(t.state())).unwrap();
        block_on(commands::send_confirm(t.state(), shield.id)).unwrap();
        mine(rpc, 1, ELSEWHERE);
    }
    sync_clients(rpc, clients);
}

fn publish(
    rpc: &Rpc,
    clients: [&Client; 2],
    author: &Client,
    kind: &str,
    asset: &str,
    text: &str,
) -> String {
    let q = invoke(
        author,
        json!({"op":"chain_preview","kind":kind,"target":asset,"text":text}),
    )
    .unwrap();
    assert_eq!(q["network"], "regtest");
    assert!(q["fee"].as_u64().unwrap() > 0);
    let id = &q["event"]["id"];
    let s = invoke(
        author,
        json!({"op":"chain_confirm","id":q["id"],"approved":true}),
    )
    .unwrap();
    assert!(s["chain_pending"].as_array().unwrap().contains(id));
    if kind == "zhold2" {
        assert!(
            protected(author) > 0,
            "protect before the first confirmation"
        );
    }
    assert_eq!(rpc.raw_mempool().unwrap().len(), 1);
    mine(rpc, 1, ELSEWHERE);
    sync_clients(rpc, clients);
    for t in clients {
        let s = snapshot(t);
        assert!(s["chain_ids"].as_array().unwrap().contains(id));
        assert_eq!(s["chain_pending"], json!([]));
    }
    eprintln!("Both Regtest clients indexed {kind}");
    id.as_str().unwrap().to_owned()
}

#[test]
#[ignore = "mines on isolated Regtest only with ZID_REGTEST=1 and ZSOCIAL_REGTEST_COOKIE"]
fn z_identity_regtest_round_trip() {
    let (rpc, cookie) = isolated_node();
    let first = account(&cookie);
    let second = account(&cookie);
    let (a, b) = (&first.app, &second.app);
    let clients = [a, b];
    let seller = snapshot(a)["me"].as_str().unwrap().to_owned();
    let buyer = snapshot(b)["me"].as_str().unwrap().to_owned();
    assert_ne!(seller, buyer);

    fund_pair(&rpc, clients);
    let address = block_on(commands::receive_unified_address(a.state()))
        .unwrap()
        .addr;
    assert!(address.starts_with("nuregtest1"));
    let pixels = "1234abcd".repeat(128);
    let asset = publish(&rpc, clients, a, "zmint", "", &pixels);
    let ask = publish(
        &rpc,
        clients,
        a,
        "zask",
        &asset,
        &format!("{PRICE}|{address}"),
    );
    let bid = publish(&rpc, clients, b, "zbid", &asset, &ask);
    let order = publish(&rpc, clients, a, "zlock", &asset, &bid);
    for t in clients {
        let s = snapshot(t);
        let item = &s["zid"]["registry"]["assets"][asset.as_str()];
        assert_eq!(item["owner"], seller);
        assert_eq!(item["offer"]["lock"], order);
        assert_eq!(item["offer"]["buyer"], buyer);
    }

    let preview = json!({"op":"z_pay_preview","asset":asset,"order":order});
    let receipt = json!({"op":"z_receipt","asset":asset,"order":order});
    let fill = json!({"op":"chain_preview","kind":"zfill","target":asset,"text":order});
    // A lock needs a second confirmation before it can be paid.
    assert!(invoke(b, preview.clone()).is_err());
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, clients);
    assert_eq!(invoke(a, receipt.clone()).unwrap()["received"], false);
    assert!(invoke(a, fill.clone()).is_err());
    assert!(invoke(a, preview.clone()).is_err());
    let q = invoke(b, preview.clone()).unwrap();
    assert_eq!(q["network"], "regtest");
    assert_eq!(q["asset"], asset);
    assert_eq!(q["order"], order);
    assert_eq!(q["address"], address);
    assert_eq!(q["price"], PRICE);
    assert!(q["fee"].as_str().unwrap().parse::<u64>().unwrap() > 0);
    assert!(invoke(
        b,
        json!({"op":"z_pay_confirm","id":q["id"],"approved":false})
    )
    .is_err());
    assert!(rpc.raw_mempool().unwrap().is_empty());
    let pay = json!({"op":"z_pay_confirm","id":q["id"],"approved":true});
    let tx = invoke(b, pay.clone()).unwrap();
    assert_eq!(tx["txid"].as_str().unwrap().len(), 64);
    assert!(invoke(b, pay).is_err());
    assert_eq!(rpc.raw_mempool().unwrap().len(), 1);

    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, clients);
    assert_eq!(invoke(a, receipt.clone()).unwrap()["received"], false);
    assert!(invoke(a, fill).is_err());
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, clients);
    assert_eq!(invoke(a, receipt).unwrap()["received"], true);
    assert!(invoke(b, preview).is_err());
    assert!(invoke(
        b,
        json!({"op":"chain_preview","kind":"zdrop","target":asset,"text":order})
    )
    .is_err());
    assert!(rpc.raw_mempool().unwrap().is_empty());
    eprintln!("Seller verified the two-confirmation Regtest payment");

    let settlement = publish(&rpc, clients, a, "zfill", &asset, &order);
    for t in clients {
        let s = snapshot(t);
        let registry = &s["zid"]["registry"];
        let item = &registry["assets"][asset.as_str()];
        assert_eq!(item["owner"], buyer);
        assert_eq!(item["creator"], seller);
        assert_eq!(item["pixels"], pixels);
        assert_eq!(item["transfers"], 1);
        assert!(item["offer"].is_null());
        assert_eq!(registry["primary"][buyer.as_str()], asset);
        assert!(registry["primary"][seller.as_str()].is_null());
        let trade = registry["trades"]
            .as_array()
            .unwrap()
            .iter()
            .find(|trade| trade["id"] == settlement)
            .expect("missing settlement");
        assert_eq!(trade["asset"], asset);
        assert_eq!(trade["seller"], seller);
        assert_eq!(trade["buyer"], buyer);
        assert_eq!(trade["price"], PRICE);
    }
}

fn spendable(t: &Client) -> u64 {
    let state = t.state::<AppState>();
    let wallet = lock(&state.wallet);
    wallet.as_ref().unwrap().local_balance().orchard_spendable
}

fn protected(t: &Client) -> u64 {
    let state = t.state::<AppState>();
    let wallet = lock(&state.wallet);
    let w = wallet.as_ref().unwrap();
    let b = w.local_balance();
    assert_eq!(w.atomic_protected_value(), b.atomic_protected);
    b.atomic_protected
}

fn self_split(rpc: &Rpc, buyer: &Client, observer: &Client, asset: &str, listing: &str) {
    let before = spendable(buyer);
    let preview = json!({"op":"z_split_preview","asset":asset,"listing":listing});
    let own = block_on(commands::receive_unified_address(buyer.state()))
        .unwrap()
        .addr;
    let cancelled = invoke(buyer, preview.clone()).unwrap();
    invoke(buyer, json!({"op":"z_split_cancel","id":cancelled["id"]})).unwrap();
    assert!(invoke(
        buyer,
        json!({"op":"z_split_confirm","id":cancelled["id"],"approved":true})
    )
    .is_err());
    assert!(rpc.raw_mempool().unwrap().is_empty());
    let q = invoke(buyer, preview).unwrap();
    assert_eq!(q["network"], "regtest");
    assert_eq!(q["asset"], asset);
    assert_eq!(q["listing"], listing);
    assert_eq!(q["address"], own);
    assert_eq!(q["price"], "100000");
    let fee = q["fee"].as_str().unwrap().parse::<u64>().unwrap();
    assert!(fee > 0);
    assert!(invoke(
        buyer,
        json!({"op":"z_split_confirm","id":q["id"],"approved":false})
    )
    .is_err());
    assert!(rpc.raw_mempool().unwrap().is_empty());
    let confirm = json!({"op":"z_split_confirm","id":q["id"],"approved":true});
    let tx = invoke(buyer, confirm.clone()).unwrap();
    assert!(invoke(buyer, confirm).is_err());
    assert_eq!(
        rpc.raw_mempool().unwrap(),
        [tx["txid"].as_str().unwrap().to_owned()]
    );
    mine(rpc, 1, ELSEWHERE);
    sync_clients(rpc, [buyer, observer]);
    assert_eq!(spendable(buyer) + fee, before);
    eprintln!("Self-split paid only its fee; cancelled and duplicate confirmations rejected");
}

fn hold(rpc: &Rpc, buyer: &Client, peer: &Client, asset: &str, listing: &str) -> String {
    let response = invoke(
        buyer,
        json!({"op":"z_marker","asset":asset,"listing":listing}),
    )
    .unwrap();
    assert_eq!(response["split"], false);
    let marker = response["marker"].as_str().unwrap();
    assert!(zsocial::valid_id(marker));
    let wrong = if marker.starts_with('0') {
        "1".repeat(64)
    } else {
        "0".repeat(64)
    };
    assert!(invoke(
        buyer,
        json!({"op":"chain_preview","kind":"zhold2","target":asset,
        "text":format!("{listing}|{wrong}")})
    )
    .is_err());
    publish(
        rpc,
        [buyer, peer],
        buyer,
        "zhold2",
        asset,
        &format!("{listing}|{marker}"),
    )
}

#[test]
#[ignore = "mines on isolated Regtest only with ZID_REGTEST=1 and ZSOCIAL_REGTEST_COOKIE"]
fn z_atomic_regtest_round_trip() {
    let (rpc, cookie) = isolated_node();
    let first = account(&cookie);
    let second = account(&cookie);
    let (a, b) = (&first.app, &second.app);
    fund_pair(&rpc, [a, b]);
    let seller = snapshot(a)["me"].as_str().unwrap().to_owned();
    let buyer = snapshot(b)["me"].as_str().unwrap().to_owned();
    assert_ne!(seller, buyer);
    let address = block_on(commands::receive_unified_address(a.state()))
        .unwrap()
        .addr;
    let pixels = "abcd1234".repeat(128);
    let asset = publish(&rpc, [a, b], a, "zmint", "", &pixels);
    let key = asset.as_str();
    let legacy = publish(&rpc, [a, b], a, "zask", key, &format!("{PRICE}|{address}"));
    // Opt-in never signs for an existing listing. Switching the session off
    // must also invalidate an already displayed upgrade quote.
    let toggle = |approved: bool| {
        assert_eq!(
            invoke(a, json!({"op":"z_enable_atomic","approved":approved})).unwrap()["enabled"],
            approved
        );
    };
    let upgrade = json!({"op":"chain_preview","kind":"zupgrade","target":key,"text":legacy});
    let pending_upgrade = invoke(a, upgrade.clone()).unwrap();
    toggle(false);
    assert!(invoke(a, upgrade.clone()).is_err());
    toggle(true);
    assert!(invoke(
        a,
        json!({"op":"chain_confirm","id":pending_upgrade["id"],"approved":true})
    )
    .is_err());
    let declined = invoke(a, upgrade).unwrap();
    assert!(invoke(
        a,
        json!({"op":"chain_confirm","id":declined["id"],"approved":false})
    )
    .is_err());
    invoke(a, json!({"op":"chain_cancel","id":declined["id"]})).unwrap();
    assert!(rpc.raw_mempool().unwrap().is_empty());
    assert_eq!(
        snapshot(a)["zid"]["registry"]["assets"][key]["offer"]["atomic"],
        false
    );
    eprintln!("Session changes and declined upgrade left the original listing unchanged");
    assert!(invoke(
        b,
        json!({"op":"chain_preview","kind":"zupgrade","target":key,"text":legacy})
    )
    .is_err());
    assert!(invoke(b, json!({"op":"z_marker","asset":key,"listing":legacy})).is_err());
    let listing = publish(&rpc, [a, b], a, "zupgrade", key, &legacy);
    assert_ne!(listing, legacy);
    let upgraded = snapshot(b);
    let offer = &upgraded["zid"]["registry"]["assets"][key]["offer"];
    assert_eq!(offer["atomic"], true);
    assert_eq!(offer["id"], listing);
    assert_eq!(offer["price"], PRICE);
    assert_eq!(offer["address"], address);
    assert!(invoke(b, json!({"op":"z_marker","asset":key,"listing":legacy})).is_err());

    // Stop the seller's wallet worker and drop its community vault *before*
    // the buyer reserves anything. Neither buyer nor observer has either key.
    let seller_before = spendable(a);
    block_on(commands::lock_wallet(a.state())).unwrap();
    assert!(lock(&a.state::<AppState>().wallet).is_none());
    let third = account(&cookie);
    let c = &third.app;
    let active = [b, c];
    sync_clients(&rpc, active);
    let witness = snapshot(c);
    assert_ne!(witness["me"], seller);
    assert_ne!(witness["me"], buyer);
    assert_eq!(witness["zid"]["registry"]["assets"][key]["offer"], *offer);
    let marker = json!({"op":"z_marker","asset":key,"listing":listing});
    assert_eq!(invoke(b, marker).unwrap()["split"], true);
    self_split(&rpc, b, c, key, &listing);
    let order = hold(&rpc, b, c, key, &listing);
    let reserved = snapshot(c);
    let o = &reserved["zid"]["registry"]["assets"][key]["offer"];
    assert_eq!(o["lock"], order);
    assert_eq!(o["buyer"], buyer);
    let at = rpc.block_count().unwrap();
    let deadline = o["deadline"].as_u64().unwrap();
    assert_eq!(o["locked_at"], at);
    assert_eq!(o["pay_from"], at + 1);
    assert_eq!(deadline, u64::from(at) + 60);
    assert_eq!(o["pay_until"], deadline - 6);
    let preview = json!({"op":"z_pay_preview","asset":key,"order":order});
    assert!(invoke(b, preview.clone()).is_err());
    let held = protected(b);
    assert!(held >= PRICE.parse::<u64>().unwrap());
    assert_eq!(protected(c), 0);
    block_on(commands::lock_wallet(b.state())).unwrap();
    assert!(!block_on(commands::unlock(b.state(), WALLET_PASS.into())).unwrap());
    wait_wallet(b, at);
    assert_eq!(protected(b), held, "survives restart with community closed");
    invoke(b, json!({"op":"open","password":SOCIAL_PASS})).unwrap();
    // Simulate the old release, which had a signed order but no wallet guard.
    invoke(b, json!({"op":"close"})).unwrap();
    lock(&b.state::<AppState>().wallet)
        .as_mut()
        .unwrap()
        .release_atomic_order(&order)
        .unwrap();
    assert_eq!(protected(b), 0);
    invoke(b, json!({"op":"open","password":SOCIAL_PASS})).unwrap();
    assert_eq!(
        protected(b),
        held,
        "reconstruct an existing order on upgrade"
    );
    assert!(invoke(
        b,
        json!({"op":"chain_preview","kind":"zdrop","target":key,"text":order})
    )
    .is_err());
    assert!(rpc.raw_mempool().unwrap().is_empty());
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, active);
    assert!(invoke(c, preview.clone()).is_err());
    assert!(invoke(b, json!({"op":"z_pay_preview","asset":key,"order":listing})).is_err());
    let free = spendable(b);
    publish(
        &rpc,
        active,
        b,
        "post",
        "",
        "Regtest post while a Z order is payable",
    );
    assert!(spendable(b) < free);
    assert_eq!(protected(b), held, "post used only other funds");
    let buyer_before = spendable(b) + held;
    eprintln!(
        "Pending hold, restart, migration and post while payable kept the funding note intact"
    );
    let signed_terms = format!(
        "{}|{}|{}|{}|{}|{}",
        listing,
        order,
        o["marker"].as_str().unwrap(),
        PRICE,
        address,
        deadline
    );
    assert!(invoke(
        b,
        json!({"op":"chain_preview","kind":"zsettle2","target":key,"text":signed_terms})
    )
    .is_err());
    let old_quote = invoke(b, preview.clone()).unwrap();
    for approved in [false, true] {
        invoke(b, json!({"op":"z_enable_atomic","approved":approved})).unwrap();
    }
    assert!(invoke(
        b,
        json!({"op":"z_pay_confirm","id":old_quote["id"],"approved":true})
    )
    .is_err());
    assert!(rpc.raw_mempool().unwrap().is_empty());
    let q = invoke(b, preview.clone()).unwrap();
    assert_eq!(q["network"], "regtest");
    assert_eq!(q["atomic"], true);
    assert_eq!(q["asset"], asset);
    assert_eq!(q["order"], order);
    assert_eq!(q["listing"], listing);
    assert_eq!(q["deadline"], deadline);
    let expiry = q["expiry"].as_u64().unwrap();
    assert!(expiry > u64::from(at + 1) && expiry <= deadline);
    assert_eq!(q["price"], PRICE);
    assert_eq!(q["address"], address);
    assert_eq!(q["memo"], format!("ZID2:{order}"));
    let fee = q["fee"].as_str().unwrap().parse::<u64>().unwrap();
    assert!(fee > 0);
    assert!(invoke(
        b,
        json!({"op":"z_pay_confirm","id":q["id"],"approved":false})
    )
    .is_err());
    assert!(rpc.raw_mempool().unwrap().is_empty());
    let pay = json!({"op":"z_pay_confirm","id":q["id"],"approved":true});
    let tx = invoke(b, pay.clone()).unwrap();
    let txid = tx["txid"].as_str().unwrap();
    assert!(zsocial::valid_id(txid));
    assert!(invoke(b, pay).is_err());
    assert_eq!(rpc.raw_mempool().unwrap(), [txid.to_owned()]);
    assert_eq!(
        snapshot(c)["zid"]["registry"]["assets"][key]["owner"],
        seller
    );
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, active);
    let price = PRICE.parse::<u64>().unwrap();
    assert_eq!(spendable(b) + price + fee, buyer_before);
    assert_eq!(protected(b), 0);
    assert!(rpc.raw_mempool().unwrap().is_empty());
    assert!(invoke(b, preview).is_err());
    assert!(lock(&a.state::<AppState>().wallet).is_none());
    assert_eq!(
        snapshot(c)["zid"]["registry"]["assets"][key]["owner"],
        buyer
    );
    eprintln!("Locked seller remained offline. Buyer and independent observer verified automatic transfer in the payment block");

    // The restored seller learns of delivery and payment by scanning only.
    assert!(!block_on(commands::unlock(a.state(), WALLET_PASS.into())).unwrap());
    invoke(a, json!({"op":"open","password":SOCIAL_PASS})).unwrap();
    sync_clients(&rpc, [a, b, c]);
    assert_eq!(spendable(a), seller_before + price);
    {
        let state = a.state::<AppState>();
        let wallet = lock(&state.wallet);
        let history = wallet.as_ref().unwrap().local_history(usize::MAX);
        let row = history
            .iter()
            .find(|row| row.txid == txid)
            .expect("seller receipt");
        assert!(row.orchard && !row.is_coinbase);
        assert_eq!(row.height, Some(at + 3));
        assert_eq!(row.net, price as i64);
        assert_eq!(row.memos, [format!("ZID2:{order}")]);
    }
    for t in [a, b, c] {
        let s = snapshot(t);
        let events = s["events"].as_array().unwrap();
        let settlements: Vec<_> = events
            .iter()
            .filter(|event| event["target"] == asset && event["kind"] == "zsettle2")
            .collect();
        assert_eq!(settlements.len(), 1);
        let settlement = settlements[0];
        assert_eq!(settlement["author"], buyer);
        assert!(s["chain_ids"]
            .as_array()
            .unwrap()
            .contains(&settlement["id"]));
        assert_eq!(s["chain_pending"], json!([]));
        assert!(!events
            .iter()
            .any(|event| event["target"] == asset && event["kind"] == "zfill"));
        let registry = &s["zid"]["registry"];
        let item = &registry["assets"][key];
        assert_eq!(item["owner"], buyer);
        assert_eq!(item["creator"], seller);
        assert_eq!(item["pixels"], pixels);
        assert_eq!(item["transfers"], 1);
        assert!(item["offer"].is_null());
        assert_eq!(registry["primary"][buyer.as_str()], asset);
        assert!(registry["primary"][seller.as_str()].is_null());
        let sales: Vec<_> = registry["trades"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["asset"] == asset)
            .collect();
        assert_eq!(sales.len(), 1);
        let trade = sales[0];
        assert_eq!(trade["txid"], txid);
        assert_eq!(trade["seller"], seller);
        assert_eq!(trade["buyer"], buyer);
        assert_eq!(trade["price"], PRICE);
    }
    assert!(rpc.raw_mempool().unwrap().is_empty());
    eprintln!("Seller receipt, buyer debit plus fee and all three clients agree on one sale and transaction ID");

    // Relist through native V2. No buyer/seller action can release a live
    // reservation early, and a quote still outstanding at expiry must fail.
    let resale_address = block_on(commands::receive_unified_address(b.state()))
        .unwrap()
        .addr;
    let resale = publish(
        &rpc,
        [a, b],
        b,
        "zlist2",
        key,
        &format!("{PRICE}|{resale_address}"),
    );
    let unpaid = hold(&rpc, a, b, key, &resale);
    let s = snapshot(b);
    let o = &s["zid"]["registry"]["assets"][key]["offer"];
    assert_eq!(o["buyer"], seller);
    assert_eq!(o["lock"], unpaid);
    let cutoff = u32::try_from(o["pay_until"].as_u64().unwrap()).unwrap();
    let end = u32::try_from(o["deadline"].as_u64().unwrap()).unwrap();
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, [a, b]);
    for (party, kind, text) in [
        (a, "zdrop", &unpaid),
        (b, "zdrop", &resale),
        (b, "zfill", &unpaid),
    ] {
        assert!(invoke(
            party,
            json!({"op":"chain_preview","kind":kind,"target":key,"text":text})
        )
        .is_err());
    }
    let payment = json!({"op":"z_pay_preview","asset":key,"order":unpaid});
    let outstanding = invoke(a, payment.clone()).unwrap();
    let reserved = protected(a);
    assert!(reserved > 0);
    let before = spendable(a) + reserved;
    let n = cutoff.checked_sub(rpc.block_count().unwrap()).unwrap() + 1;
    assert!(
        n <= 128 && end - cutoff == 6,
        "unexpected Regtest lock duration"
    );
    mine(&rpc, n, ELSEWHERE);
    sync_clients(&rpc, [a, b, c]);
    // A stale preview must be refused even while this buyer still has
    // exclusive rights to the listing, before the hold actually expires.
    assert_eq!(
        snapshot(c)["zid"]["registry"]["assets"][key]["offer"]["lock"],
        unpaid
    );
    assert!(invoke(
        a,
        json!({"op":"z_pay_confirm","id":outstanding["id"],"approved":true})
    )
    .is_err());
    assert!(invoke(a, payment.clone()).is_err());
    assert!(rpc.raw_mempool().unwrap().is_empty());
    mine(&rpc, end - cutoff - 1, ELSEWHERE);
    sync_clients(&rpc, [a, b, c]);
    assert_eq!(protected(a), reserved, "inclusive deadline");
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, [a, b, c]);
    assert!(invoke(a, payment).is_err());
    assert_eq!(protected(a), 0, "expired hold releases its funding note");
    assert_eq!(spendable(a), before);
    assert!(rpc.raw_mempool().unwrap().is_empty());
    for t in [a, b, c] {
        let s = snapshot(t);
        let item = &s["zid"]["registry"]["assets"][key];
        assert_eq!(item["owner"], buyer);
        assert_eq!(item["transfers"], 1);
        assert!(item["offer"].is_null());
    }
    eprintln!("Unpaid hold expired on all three clients. Stale payment rejected; no further transfer or debit");
}

#[test]
#[ignore = "isolated Regtest only with ZID_REGTEST=1 and ZSOCIAL_REGTEST_COOKIE"]
fn pin_atomic_regtest_round_trip() {
    let (rpc, cookie) = isolated_node();
    let a = account(&cookie);
    let b = account(&cookie);
    let (a, b) = (&a.app, &b.app);
    fund_pair(&rpc, [a, b]);
    let addr = block_on(commands::receive_unified_address(b.state()))
        .unwrap()
        .addr;
    let treasury = zecnero_wallet::orchard_pool::encode_orchard_only(
        Network::Regtest,
        &zecnero_wallet::shield::orchard_receiver(Network::Regtest, &addr).unwrap(),
    );
    let post = publish(&rpc, [a, b], a, "post", "", "#ZecMail/midnight\nPIN1");
    for t in [a, b] {
        invoke(
            t,
            json!({"op":"pin_treasury","address":treasury,"approved":true}),
        )
        .unwrap();
    }
    let q = invoke(a, json!({"op":"pin_split_preview"})).unwrap();
    invoke(
        a,
        json!({"op":"z_split_confirm","id":q["id"],"approved":true}),
    )
    .unwrap();
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, [a, b]);
    let req = json!({"op":"pin_reserve","post":post,"area":"midnight","replace":""});
    let q = invoke(a, req.clone()).unwrap();
    assert_eq!(q["terms"]["service"], 20000000);
    assert_eq!(q["total"], q["fee"]);
    let lockid = &q["event"]["id"];
    let approve = |q: &Value| json!({"op":"pin_confirm","approved":true,"id":q["id"],"network":"regtest","total":q["total"]});
    invoke(a, approve(&q)).unwrap();
    assert!(protected(a) > 0);
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, [a, b]);
    let pay = json!({"op":"pin_payment","order":lockid});
    assert!(invoke(a, pay.clone()).is_err());
    // Exercise fork handling against a copy of the actual mined index.
    // A rejected order stays protected until the decision is mature.
    let reconcile_fork = |mature: bool| {
        let state = a.state::<AppState>();
        let mut wallet = lock(&state.wallet);
        let w = wallet.as_mut().unwrap();
        let vault = lock(&state.social.vault);
        let v = vault.as_ref().unwrap();
        let mut fork = v.chain.clone();
        fork.entries.retain(|r| r.event.id != post);
        super::super::chain::reconcile(w, v, &fork).unwrap();
        assert_eq!(w.has_atomic_order(lockid.as_str().unwrap()), !mature);
        super::super::chain::reconcile(w, v, &v.chain).unwrap();
        assert!(w.has_atomic_order(lockid.as_str().unwrap()));
    };
    reconcile_fork(false);
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, [a, b]);
    reconcile_fork(true);
    let p = invoke(a, pay.clone()).unwrap();
    assert_eq!(
        p["total"].as_u64().unwrap(),
        20000000 + p["fee"].as_u64().unwrap()
    );
    assert!(invoke(
        a,
        json!({"op":"chain_confirm","id":p["id"],"approved":true})
    )
    .is_err());
    let mut changed = approve(&p);
    changed["total"] = json!(1);
    assert!(invoke(a, changed).is_err());
    assert!(rpc.raw_mempool().unwrap().is_empty());
    invoke(a, approve(&p)).unwrap();
    assert!(invoke(a, approve(&p)).is_err());
    assert_eq!(rpc.raw_mempool().unwrap().len(), 1);
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, [a, b]);
    for t in [a, b] {
        let snap = snapshot(t);
        assert_eq!(snap["promotions"]["seats"][0]["terms"]["post"], post);
        assert_eq!(snap["promotions"]["holds"], json!([]));
        assert!(invoke(t, pay.clone()).is_err());
    }
}

#[test]
#[ignore = "mines on isolated Regtest only with ZID_REGTEST=1 and ZSOCIAL_REGTEST_COOKIE"]
fn pin_bid_regtest_round_trip() {
    const BOARD_FEE: u64 = 20_000_000;
    let (rpc, cookie) = isolated_node();
    let incumbent = account(&cookie);
    let bidder = account(&cookie);
    let recipient = account(&cookie);
    let (a, b, c) = (&incumbent.app, &bidder.app, &recipient.app);
    let orchard = |t: &Client| {
        let addr = block_on(commands::receive_unified_address(t.state()))
            .unwrap()
            .addr;
        zecnero_wallet::orchard_pool::encode_orchard_only(
            Network::Regtest,
            &zecnero_wallet::shield::orchard_receiver(Network::Regtest, &addr).unwrap(),
        )
    };
    let (payout, buyer, treasury) = (orchard(a), orchard(b), orchard(c));
    assert_ne!(payout, buyer);
    assert_ne!(treasury, payout);
    assert_ne!(treasury, buyer);
    let select = json!({"op":"pin_treasury","address":treasury,"approved":true});
    for t in [a, b, c] {
        invoke(t, select.clone()).unwrap();
    }

    // More than one coinbase per writer covers all five board fees, the
    // replacement fee, compensation and the independently signed network fees.
    for (client, count) in [(a, 8), (b, 4)] {
        let addr = block_on(commands::receive_address(client.state()))
            .unwrap()
            .addr;
        mine(&rpc, count, &addr);
    }
    mine(&rpc, 100, ELSEWHERE);
    for t in [a, b] {
        wait_wallet(t, rpc.block_count().unwrap());
        let shield = block_on(commands::shield_preview(t.state())).unwrap();
        block_on(commands::send_confirm(t.state(), shield.id)).unwrap();
        mine(&rpc, 1, ELSEWHERE);
    }
    sync_clients(&rpc, [a, b, c]);
    assert!(spendable(a) > 5 * BOARD_FEE + 2_000_000);
    assert!(spendable(b) > 2 * BOARD_FEE + 2_000_000);
    assert_eq!(spendable(c), 0);

    let new_post = |who, n| {
        publish(
            &rpc,
            [a, b],
            who,
            "post",
            "",
            &format!("#ZecMail/midnight\nBid {n}"),
        )
    };
    let old: Vec<String> = (0..6).map(|i| new_post(a, i)).collect();
    let challenger = new_post(b, 6);
    let second = new_post(b, 7);
    mine(&rpc, 1, ELSEWHERE);
    sync_clients(&rpc, [a, b]);

    let reserve = |post: &str, replace: &str| json!({"op":"pin_reserve","area":"midnight","post":post,"replace":replace});
    let approve = |q: &Value| json!({"op":"pin_confirm","approved":true,"id":q["id"],"network":"regtest","total":q["total"]});
    let settle = |who: &Client, post: &str, replace: &str| -> String {
        let req = reserve(post, replace);
        let q = match invoke(who, req.clone()) {
            Ok(p) => p,
            Err(e) if e.contains("Split Orchard funds") => {
                let split = invoke(who, json!({"op":"pin_split_preview"})).unwrap();
                invoke(
                    who,
                    json!({"op":"z_split_confirm","id":split["id"],"approved":true}),
                )
                .unwrap();
                mine(&rpc, 1, ELSEWHERE);
                sync_clients(&rpc, [a, b]);
                invoke(who, req).unwrap()
            }
            Err(e) => panic!("Unexpected reservation failure: {e}"),
        };
        let refund = if replace.is_empty() { 0 } else { BOARD_FEE };
        assert_eq!(q["terms"]["treasury"], treasury);
        assert_eq!(q["terms"]["service"], BOARD_FEE);
        assert_eq!(q["terms"]["refund"], refund);
        assert_eq!(q["terms"]["replace"], replace);
        if refund > 0 {
            assert_eq!(q["terms"]["beneficiary"], payout);
        }
        let before = spendable(who);
        invoke(who, approve(&q)).unwrap();
        assert!(protected(who) > 0);
        mine(&rpc, 2, ELSEWHERE);
        sync_clients(&rpc, [a, b]);
        let pay = json!({"op":"pin_payment","order":q["event"]["id"]});
        let p = invoke(who, pay.clone()).unwrap();
        assert_eq!(p["terms"], q["terms"]);
        let total = BOARD_FEE + refund + p["fee"].as_u64().unwrap();
        assert_eq!(p["total"], total);
        invoke(who, approve(&p)).unwrap();
        assert!(invoke(who, approve(&p)).is_err());
        let pending = rpc.raw_mempool().unwrap();
        assert_eq!(pending.len(), 1, "one payment carries both outputs");
        mine(&rpc, 1, ELSEWHERE);
        sync_clients(&rpc, [a, b]);
        assert_eq!(spendable(who) + total + q["fee"].as_u64().unwrap(), before);
        assert!(invoke(who, pay).is_err());
        let s = snapshot(who);
        let seat = s["promotions"]["seats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["terms"]["post"] == post)
            .unwrap();
        assert_eq!(seat["id"], p["event"]["id"]);
        assert_eq!(seat["tx"], pending[0]);
        assert_eq!(seat["terms"], p["terms"]);
        seat["id"].as_str().unwrap().to_owned()
    };

    let mut seats = Vec::new();
    for post in &old[..5] {
        seats.push(settle(a, post, ""));
    }
    sync_clients(&rpc, [c]);
    assert_eq!(spendable(c), 5 * BOARD_FEE);
    assert!(invoke(b, reserve(&challenger, "")).is_err(), "board full");
    assert!(
        invoke(a, reserve(&old[5], &seats[0])).is_err(),
        "self-replacement"
    );
    let previous = spendable(a);
    let winning = settle(b, &challenger, &seats[0]);
    sync_clients(&rpc, [c]);
    assert_eq!(spendable(a), previous + BOARD_FEE, "exact compensation");
    assert_eq!(
        spendable(c),
        6 * BOARD_FEE,
        "treasury receives only service fees"
    );
    assert!(
        invoke(a, reserve(&old[5], &winning)).is_err(),
        "winning seat is protected"
    );
    assert!(
        invoke(b, reserve(&second, &seats[0])).is_err(),
        "old seat no longer exists"
    );
    assert!(
        invoke(b, reserve(&challenger, &seats[1])).is_err(),
        "duplicate post"
    );
    assert!(rpc.raw_mempool().unwrap().is_empty());

    // A newly installed observer with no participant's wallet or prior index
    // must recover the winning seat, both payments and the original post.
    let fresh = account(&cookie);
    let d = &fresh.app;
    invoke(d, select).unwrap();
    sync_clients(&rpc, [d]);
    let expected = snapshot(a)["promotions"]["seats"].clone();
    assert_eq!(expected.as_array().unwrap().len(), 5);
    assert!(expected
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["id"] != seats[0]));
    for t in [a, b, c, d] {
        let s = snapshot(t);
        assert_eq!(s["promotions"]["seats"], expected);
        assert_eq!(s["promotions"]["holds"], json!([]));
        assert!(s["chain_ids"].as_array().unwrap().contains(&json!(old[0])));
        let state = t.state::<AppState>();
        let vault = lock(&state.social.vault);
        let v = vault.as_ref().unwrap();
        let (ready, deposits) = super::super::promotion::receipts(v, &treasury);
        assert!(ready);
        assert_eq!(deposits.len(), 6, "retain the replaced seat's receipt");
        assert!(deposits.iter().all(|r| r["amount"] == BOARD_FEE));
        assert_eq!(
            deposits[0]["txid"],
            expected
                .as_array()
                .unwrap()
                .iter()
                .find(|seat| seat["id"] == winning)
                .unwrap()["tx"]
        );
        assert!(super::super::promotion::receipts(v, &payout).1.is_empty());
    }
}
