//! The unlocked HPKE session stays in Rust, scoped to the currently open wallet.
//! Only verified, visible messages are released to the UI.
use super::{mail_protocol, msg, MailProbeRow, Wallet};
use std::collections::{BTreeMap, HashSet};
use zecnero_wallet::wallet::{InboxFilter, MailSession, HPKE_PREFIX};

#[derive(Default)]
pub(super) struct Vault {
    pub session: Option<MailSession>,
    pub failures: usize,
    pub filter: InboxFilter,
}

type Memo = (String, u32, u32, String, String);

pub(super) fn collect(
    w: &Wallet,
    vault: &mut Vault,
    memos: Vec<Memo>,
) -> Result<Vec<MailProbeRow>, String> {
    // Rebuild on every scan, in canonical ascending height/txid order. An
    // earlier valid copy wins even if the node returns the replay first.
    vault.filter.refresh(w).map_err(msg)?;
    let mut groups: BTreeMap<_, Vec<String>> = BTreeMap::new();
    for (txid, height, confirmations, address, memo) in memos {
        let Some(id) = memo
            .strip_prefix("ZMAIL1:")
            .and_then(|s| s.split_once(':'))
            .map(|(id, _)| id)
        else {
            continue;
        };
        if id.len() != 32 {
            continue;
        }
        let frames = groups
            .entry((height, txid, address, id.to_owned(), confirmations))
            .or_default();
        // The first excess item makes the group invalid, no further growth.
        if frames.len() <= mail_protocol::MAX_PARTS {
            frames.push(memo);
        }
    }

    let mut inbox = Vec::new();
    let mut seen = HashSet::new();
    vault.failures = 0;
    for ((height, txid, address, id, confirmations), frames) in groups {
        let Ok(wire) = mail_protocol::join_message(&frames) else {
            continue;
        };
        let hpke = wire.starts_with(HPKE_PREFIX);
        if hpke && (!w.mail_hpke_enabled() || vault.session.is_none()) {
            continue;
        }
        let Ok((mail, fingerprint)) =
            w.mail_open_delivery(vault.session.as_ref(), &id, &address, &wire)
        else {
            if hpke {
                vault.failures += 1;
            }
            continue;
        };
        // Reject forged IDs before entering this set. A replay of a hidden
        // message must not reveal it after the user unblocks the sender.
        if !seen.insert((fingerprint.clone(), id.clone()))
            || w.mail_hidden(&vault.filter, &mail.payload.sender, &fingerprint, height)
        {
            continue;
        }
        let sender = mail.payload.sender.payload;
        inbox.push(MailProbeRow {
            id,
            txid,
            height: Some(height),
            confirmations,
            time: None,
            subject: mail.payload.subject,
            sender: format!("{}@zecmail", sender.alias),
            public_key: sender.public_key,
            fingerprint,
            reply_address: sender.reply_address,
            body: mail.payload.body,
            fragments: frames.len(),
            verified: true,
            hpke,
        });
    }
    inbox.reverse();
    Ok(inbox)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use zecnero_wallet::{Network, RpcConfig};

    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn offline_hpke_and_legacy_inbox_hide_replays_and_blocked_rows() {
        offline_inbox(Network::Regtest);
    }

    #[test]
    fn mainnet_hpke_offline_inbox_preserves_legacy_rows_when_disabled() {
        offline_inbox(Network::Mainnet);
    }

    fn offline_inbox(net: Network) {
        const PASS: &str = "test-only independent password";
        let scratch = Scratch(
            std::env::temp_dir().join(format!("zmail-hpke-{:032x}", rand::random::<u128>())),
        );
        fs::create_dir(&scratch.0).unwrap();
        let new = |name: &str| {
            let mut w = Wallet::restore_without_sync(
                &scratch.0.join(name),
                "example",
                zecnero_wallet::SeedPhrase::generate().phrase(),
                net,
                RpcConfig::custom("http://127.0.0.1:1").unwrap(),
                Some(1),
            )
            .unwrap();
            w.set_auto_sync(false);
            let card = w.mail_identity_create(name).unwrap();
            (w, card)
        };
        let (mut a, alice) = new("alice");
        let (mut b, bob) = new("bob");
        let target = &bob.payload.reply_address;
        let bob_fp = b.mail_validate_contact(&bob).unwrap();
        let mut memos = Vec::new();
        let mut send = |height: u32, id: &str, wire: &str| {
            let mut frames = mail_protocol::split_message(id, wire).unwrap();
            frames.reverse();
            for part in frames {
                memos.push((
                    format!("{height:064x}"),
                    height,
                    10 - height,
                    target.clone(),
                    part,
                ));
            }
        };
        let mut strict: super::super::MailFeeRequest = serde_json::from_value(serde_json::json!({
            "to": target, "subject":"HPKE reply", "body":"test", "require_hpke": true,
            "reply_fingerprint": bob_fp
        }))
        .unwrap();
        assert!(strict.prepare(&a, &"ab".repeat(16)).is_err());
        let v1 = a
            .mail_prepare_delivery(target, &"11".repeat(16), "legacy", "still visible")
            .unwrap();
        send(1, &v1.message.payload.id, &v1.wire);
        if net == Network::Mainnet {
            a.mail_set_hpke_mainnet(true, true).unwrap();
            b.mail_set_hpke_mainnet(true, true).unwrap();
        }
        let session = b.mail_hpke_open(PASS, true).unwrap();
        let card = serde_json::to_string(session.public_card()).unwrap();
        a.mail_contact_import(&card, &bob_fp).unwrap();
        assert!(strict
            .prepare(&a, &"cd".repeat(16))
            .unwrap()
            .wire
            .starts_with(HPKE_PREFIX));
        strict.reply_fingerprint = Some(a.mail_validate_contact(&alice).unwrap());
        assert!(strict.prepare(&a, &"cd".repeat(16)).is_err());
        assert!(v1.verify_preview(&a, target, &v1.wire).is_err());
        let id = "22".repeat(16);
        let v2 = a
            .mail_prepare_delivery("bob@zecmail", &id, "private", &"测试".repeat(350))
            .unwrap();
        assert!(v2.wire.starts_with(HPKE_PREFIX));
        assert!(!v2.wire.contains("private"));
        send(2, &id, &v2.wire);
        send(4, &id, &v2.wire);
        send(5, &"33".repeat(16), &v2.wire); // authenticated frame ID mismatch
        let mut vault = Vault::default();
        assert_eq!(collect(&b, &mut vault, memos.clone()).unwrap().len(), 1);
        vault.session = Some(session);
        memos.reverse();
        let rows = collect(&b, &mut vault, memos.clone()).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0].hpke && rows[0].verified && !rows[1].hpke);
        assert_eq!(rows[0].height, Some(2));
        assert_eq!(rows[0].body, "测试".repeat(350));
        assert_eq!(vault.failures, 1);
        let fingerprint = rows[0].fingerprint.clone();
        assert_eq!(fingerprint, a.mail_validate_contact(&alice).unwrap());
        if net == Network::Mainnet {
            b.mail_set_hpke_mainnet(false, false).unwrap();
            let legacy = collect(&b, &mut vault, memos.clone()).unwrap();
            assert_eq!(legacy.len(), 1);
            assert!(!legacy[0].hpke && legacy[0].verified);
            assert_eq!(legacy[0].body, "still visible");
            assert_eq!(vault.failures, 0);
            b.mail_set_hpke_mainnet(true, true).unwrap();
            vault.session = Some(b.mail_hpke_open(PASS, false).unwrap());
            assert_eq!(collect(&b, &mut vault, memos.clone()).unwrap().len(), 2);
        }
        b.mail_block(&fingerprint, "local note").unwrap();
        assert!(collect(&b, &mut vault, memos.clone()).unwrap().is_empty());
        b.mail_unblock(&fingerprint, true).unwrap();
        assert_eq!(collect(&b, &mut vault, memos.clone()).unwrap().len(), 2);
        b.mail_block(&alice.payload.reply_address, "").unwrap();
        assert!(collect(&b, &mut vault, memos).unwrap().is_empty());
    }
}
