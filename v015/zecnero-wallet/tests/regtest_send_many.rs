//! `send-many` on a Regtest zecnerod that is Orchard only from block 1 (NU1 and NU2 from block 1,
//! as on Mainnet), through the CLI.
//!
//! One wallet's mined coins are shielded into one Orchard note. Files with a wrong line, a
//! transparent recipient, or more than the wallet holds are refused, and nothing is sent. Without
//! `--yes` and with no answer, every recipient is shown with its full address and amount, with
//! the total, the fee and the change, and nothing is sent. With `--yes` the wallet pays 19 other
//! wallets' unified addresses 10 ZMR each, two of them with a memo, in one transaction: one
//! Orchard spend and 20 outputs (19 and the change), so 20 actions and a ZIP-317 fee of 100,000
//! zats. Each recipient receives exactly its 10 ZMR, and the payer's balance falls by 190 ZMR and
//! the fee. Its history keeps the two memos it sent.
//!
//! Run: ZECNEROD_BIN=<zecnerod 1.0.0 or later> cargo test --release --test regtest_send_many -- --ignored --nocapture

mod common;
use common::{mine, start_node_with};

use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::json;
use zcash_primitives::transaction::Transaction;
use zcash_protocol::consensus::BranchId;
use zecnero_wallet::rpc::Rpc;
use zecnero_wallet::{Network, RpcConfig, Wallet};

const ELSEWHERE: &str = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";
const ORCHARD_ONLY: &str =
    "[network.testnet_parameters.activation_heights]\nNU6 = 1\n\"NU6.2\" = 1\n\"NU6.3\" = 1\n";
const ZMR: u64 = 100_000_000;
const RECIPIENTS: usize = 19;

fn cli(rpc: &RpcConfig, wallet: &Path, args: &[&str]) -> (bool, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_zecnero-wallet"));
    c.args(["--network", "regtest", "--wallet"]).arg(wallet);
    c.args(["--node", "own", "--rpc-url", &rpc.url, "--cookie"])
        .arg(rpc.cookie_path.as_ref().unwrap());
    c.args(args)
        .env("ZWALLET_PASSPHRASE", "pp")
        .env("ZWALLET_TEST_FAST_KDF", "1")
        .stdin(Stdio::null());
    let out = c.output().unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    );
    println!(
        "$ zecnero-wallet {} -> {}\n{stdout}{stderr}",
        args.join(" "),
        out.status
    );
    (out.status.success(), stdout, stderr)
}

fn mempool(rpc: &Rpc) -> Vec<serde_json::Value> {
    rpc.call("getrawmempool", json!([]))
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

#[test]
#[ignore = "needs a zecnerod binary with NU2"]
fn send_many_pays_nineteen_recipients_in_one_transaction() {
    std::env::set_var("ZWALLET_TEST_FAST_KDF", "1");
    let node = start_node_with(false, ORCHARD_ONLY, Some(42500..42999));
    let rpc = Rpc::new(node.rpc.clone()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();

    // The payer is driven through the CLI; the recipients through the library. A sync tells
    // each wallet that the node is Orchard only, so its unified address has an Orchard
    // receiver alone.
    let (payer, _) = Wallet::create(
        &d.join("p.wallet"),
        "pp",
        Network::Regtest,
        node.rpc.clone(),
    )
    .unwrap();
    let (p_path, p_mining) = (
        payer.path().to_path_buf(),
        payer.addresses()[0].address.clone(),
    );
    drop(payer);
    let mut recipients: Vec<Wallet> = (0..RECIPIENTS)
        .map(|i| {
            let path = d.join(format!("r{i}.wallet"));
            Wallet::create(&path, "pr", Network::Regtest, node.rpc.clone())
                .unwrap()
                .0
        })
        .collect();
    let mut uas = vec![];
    for r in &mut recipients {
        r.sync().unwrap();
        let ua = r.unified_address().unwrap().address;
        let rcv = zecnero_wallet::orchard_pool::decode_unified(Network::Regtest, &ua)
            .unwrap()
            .unwrap();
        assert!(rcv.orchard.is_some() && rcv.sapling.is_none(), "{ua}");
        uas.push(ua);
    }

    // 31 block rewards, mature, shielded into one Orchard note.
    mine(&rpc, 31, &p_mining);
    mine(&rpc, 100, ELSEWHERE);
    let (ok, _, _) = cli(&node.rpc, &p_path, &["shield", "--yes"]);
    assert!(ok, "shield");
    mine(&rpc, 1, ELSEWHERE);
    let mut payer = Wallet::open(&p_path, "pp").unwrap();
    let before = payer.balance().unwrap();
    drop(payer);
    assert!(
        before.orchard_spendable > RECIPIENTS as u64 * 10 * ZMR,
        "{before:?}"
    );
    assert_eq!(before.total, before.orchard_spendable);

    let file = d.join("winners.txt");
    let line = |i: usize, ua: &str, amount: &str| match i {
        0 => format!("{ua} {amount} \"Genesis draw, winner 1\"\n"),
        7 => format!("{ua}\t{amount}\t\"Genesis draw, winner 8: thank you\"\n"),
        _ => format!("{ua} {amount}\n"),
    };
    let winners = |amount: &str| -> String {
        let mut text = "# Genesis draw winners, 10 ZMR each\n\n".to_string();
        for (i, ua) in uas.iter().enumerate() {
            text += &line(i, ua, amount);
        }
        text
    };
    let send_many = |text: &str, args: &[&str]| {
        std::fs::write(&file, text).unwrap();
        let mut a = vec!["send-many", file.to_str().unwrap()];
        a.extend_from_slice(args);
        cli(&node.rpc, &p_path, &a)
    };

    // Refused whole: a wrong line, a transparent recipient, more than the wallet holds.
    let (ok, _, err) = send_many(&winners("10").replace(" 10\n", " 10 ZMR\n"), &["--yes"]);
    assert!(
        !ok && err.contains("winners.txt: line 4: after the amount"),
        "{err}"
    );
    let (ok, _, err) = send_many(&format!("{}{ELSEWHERE} 1\n", winners("10")), &["--yes"]);
    assert!(!ok, "a transparent recipient");
    assert!(
        err.contains(&format!("line 22: {ELSEWHERE}: a transparent address")),
        "{err}"
    );
    let (ok, _, err) = send_many(&winners("11"), &["--yes"]);
    assert!(!ok && err.contains("insufficient funds"), "{err}");
    assert!(mempool(&rpc).is_empty(), "nothing was sent");

    // Without --yes and no answer: every recipient in full, the total, the fee and the change.
    let (ok, out, _) = send_many(&winners("10"), &[]);
    assert!(ok && out.contains("Cancelled."), "{out}");
    assert!(
        out.contains(&format!("  To:          {RECIPIENTS} recipients")),
        "{out}"
    );
    for (i, ua) in uas.iter().enumerate() {
        assert!(
            out.contains(&format!("  {:>4}. 10.00000000 ZMR  {ua}\n", i + 1)),
            "recipient {i}: {out}"
        );
    }
    assert!(
        out.contains("        Memo: Genesis draw, winner 1\n"),
        "{out}"
    );
    assert!(out.contains("  Amount:      190.00000000 ZMR\n"), "{out}");
    assert!(
        out.contains("  Fee:         0.00100000 ZMR (ZIP-317)\n"),
        "{out}"
    );
    let change = before.orchard_spendable - 190 * ZMR - 100_000;
    assert!(
        out.contains(&format!(
            "  Change:      {} ZMR -> ",
            zecnero_wallet::format_zmr(change)
        )),
        "{out}"
    );
    assert!(out.contains("  Total spent: 190.00100000 ZMR\n"), "{out}");
    assert!(mempool(&rpc).is_empty(), "nothing was sent");

    // With --yes: one transaction.
    let (ok, out, _) = send_many(&winners("10"), &["--yes"]);
    assert!(ok, "send-many");
    let txid = out.split("Sent. txid ").nth(1).unwrap().trim().to_string();
    assert_eq!(mempool(&rpc), vec![json!(txid)]);
    mine(&rpc, 1, ELSEWHERE);
    assert!(mempool(&rpc).is_empty());

    let raw = rpc.call("getrawtransaction", json!([txid, 0])).unwrap();
    let tx = Transaction::read(
        &hex::decode(raw.as_str().unwrap()).unwrap()[..],
        BranchId::Nu6,
    )
    .unwrap();
    assert_eq!(u32::from(tx.consensus_branch_id()), 0x0352_4D5A);
    assert!(tx.sapling_bundle().is_none());
    assert!(tx.transparent_bundle().is_none());
    assert_eq!(tx.orchard_bundle().unwrap().actions().len(), RECIPIENTS + 1);

    for (i, r) in recipients.iter_mut().enumerate() {
        let b = r.balance().unwrap();
        assert_eq!(
            (b.orchard_spendable, b.total),
            (10 * ZMR, 10 * ZMR),
            "recipient {i}"
        );
        let h = r.history(10).unwrap();
        assert_eq!(h.len(), 1, "recipient {i}: {h:?}");
        assert_eq!(
            (h[0].txid.as_str(), h[0].net),
            (txid.as_str(), 10 * ZMR as i64)
        );
        let memos: &[&str] = match i {
            0 => &["Genesis draw, winner 1"],
            7 => &["Genesis draw, winner 8: thank you"],
            _ => &[],
        };
        assert_eq!(h[0].memos, memos, "recipient {i}");
        assert!(h[0].sent_memos.is_empty(), "recipient {i}");
    }
    let mut payer = Wallet::open(&p_path, "pp").unwrap();
    let after = payer.balance().unwrap();
    assert_eq!(after.orchard_spendable, change);
    assert_eq!(after.total, before.total - 190 * ZMR - 100_000);
    let sent: Vec<_> = payer
        .history(10)
        .unwrap()
        .into_iter()
        .filter(|h| h.net < 0 && h.txid == txid)
        .collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0].net, sent[0].fee),
        (-(190 * ZMR as i64) - 100_000, Some(100_000))
    );
    // The payer keeps the memos it sent; Orchard shuffles the order of its actions.
    let mut sent_memos = sent[0].sent_memos.clone();
    sent_memos.sort();
    assert_eq!(
        sent_memos,
        [
            "Genesis draw, winner 1",
            "Genesis draw, winner 8: thank you"
        ]
    );
    assert!(sent[0].memos.is_empty());
}
