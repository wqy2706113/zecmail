// Included inside commands::tests. All state and exports stay under a unique
// temporary root. The absent RPC cookie stops requests before a connection.
mod acceptance {
    use super::*;
    use serde_json::Value;
    use zecnero_wallet::mail_message::{verify_mail, SignedMail};

    // Do not let panic output include wallet data, messages or error payloads.
    #[track_caller]
    fn checked<T, E>(result: Result<T, E>) -> T {
        result.ok().expect("offline acceptance step failed")
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("ZecMail 离线 测试 {:032x}", rand::random::<u128>()));
            // Use the same protected test root as the standalone Windows app.
            // CI temp roots can otherwise allow accounts other than the fixture owner.
            #[cfg(windows)]
            checked(crate::private_storage::prepare_alpha_root(&path));
            #[cfg(not(windows))]
            checked(fs::create_dir(&path));
            Self(path)
        }

        fn app(&self, name: &str) -> tauri::App<MockRuntime> {
            let dir = self.0.join(name);
            let wallets = dir.join("测试 钱包");
            checked(fs::create_dir_all(&wallets));
            #[cfg(windows)]
            checked(crate::private_storage::prepare(&dir.join("配置"), &wallets));
            let state = App::with_wallet_dir(dir.join("配置"), Some(wallets));
            let t = checked(
                mock_builder()
                    .manage(state)
                    .build(mock_context(noop_assets())),
            );
            if !status(&t.state::<AppState>()).has_wallet {
                checked(block_on(settings_set(
                    t.state(),
                    own_node(Network::Mainnet, 28623, &dir),
                )));
            }
            let cfg = checked(block_on(settings_get(t.state(), None)));
            assert!(cfg.node_mode == NodeMode::OwnNode);
            assert!(Path::new(&cfg.cookie_path) == dir.join("no.cookie"));
            assert!(!Path::new(&cfg.cookie_path).exists());
            t
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn password() -> Zeroizing<String> {
        Zeroizing::new(format!("{:032x}", rand::random::<u128>()))
    }

    fn check_envelope(wallet: &Path, suffix: &str, marker: &str) {
        let mut path = wallet.as_os_str().to_owned();
        path.push(suffix);
        let data = checked(fs::read_to_string(PathBuf::from(path)));
        assert!(!data.contains(marker));
        let v: Value = checked(serde_json::from_str(&data));
        assert!(v["format"] == "zecnero-wallet" && v["version"] == 2);
        assert!(v["kdf"]["alg"] == "argon2id");
        assert!(v["nonce"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(v["ciphertext"].as_str().is_some_and(|s| !s.is_empty()));
    }

    #[test]
    fn vault_rejects_stale_auth_and_restores_watch_and_spending_wallets() {
        let scratch = Scratch::new();
        let t = scratch.app("vault");
        let phrase = SeedPhrase::generate();
        restore(&t, phrase.phrase());
        checked(block_on(vault::wallet_capabilities(t.state())));
        for kind in ["seed", "ufvk", "uivk"] {
            assert!(block_on(vault::wallet_secret(t.state(), "wrong".into(), kind.into(), None)).is_err());
        }
        let addr = checked(block_on(receive_unified_address(t.state()))).addr;
        let key = {
            let state = t.state::<AppState>();
            let guard = lock(&state.wallet);
            checked(checked(guard.as_ref().ok_or(())).export_viewing_keys(PASS)).uivk
        };
        let backup = checked(block_on(vault::wallet_backup(t.state(), PASS.into())));
        let bytes = checked(fs::read_to_string(backup));
        assert!(!bytes.contains(phrase.phrase()) && !bytes.contains(&key));
        assert!(block_on(vault::restore_backup(t.state(), PASS.into(), bytes.clone())).is_err());
        let copy = scratch.app("recovered");
        checked(block_on(vault::restore_backup(copy.state(), PASS.into(), bytes)));
        assert!(checked(block_on(receive_unified_address(copy.state()))).addr == addr);
        checked(block_on(lock_wallet(copy.state())));
        assert!(block_on(vault::wallet_secret(copy.state(), PASS.into(), "seed".into(), None)).is_err());
        let viewer = scratch.app("watch");
        assert!(block_on(vault::restore_watch(viewer.state(), addr, PASS.into(), PASS.into(), None)).is_err());
        checked(block_on(vault::restore_watch(viewer.state(), key, PASS.into(), PASS.into(), None)));
        let summary = checked(block_on(wallet_overview(viewer.state())));
        assert!(summary.watch_only && summary.incoming_only && summary.has_unified);
        assert!(block_on(vault::wallet_secret(viewer.state(), PASS.into(), "seed".into(), None)).is_err());
        assert!(block_on(vault::wallet_secret(viewer.state(), PASS.into(), "ufvk".into(), None)).is_err());
        checked(block_on(lock_wallet(viewer.state())));
        assert!(!checked(block_on(unlock(viewer.state(), PASS.into()))));
        assert!(status(&viewer.state::<AppState>()).watch_only);
        checked(block_on(lock_wallet(viewer.state())));
        checked(block_on(lock_wallet(t.state())));
    }

    #[test]
    fn offline_backup_lock_and_restore_in_unicode_paths() {
        let scratch = Scratch::new();
        let t = scratch.app("新建");
        let pass = password();
        checked(block_on(onboard_new(
            t.state(),
            pass.to_string(),
            pass.to_string(),
            true,
        )));
        assert!(status(&t.state::<AppState>()).needs_backup);
        assert!(block_on(mail_identity_create(t.state(), "blocked".into())).is_err());
        assert!(block_on(onboard_reveal(t.state(), "wrong".into())).is_err());
        let words = Zeroizing::new(checked(block_on(onboard_reveal(t.state(), pass.to_string()))));
        assert!(words.len() == 24);
        assert!(block_on(onboard_reveal(t.state(), pass.to_string())).is_err());
        let questions = checked(block_on(onboard_challenge(t.state())));
        assert!(questions.len() == crate::onboarding::CHECKED);
        let answers = questions
            .iter()
            .map(|q| Answer {
                n: q.n,
                w: words[q.n - 1].clone(),
            })
            .collect();
        assert!(checked(block_on(onboard_verify(t.state(), answers))));
        assert!(!status(&t.state::<AppState>()).needs_backup);
        let address = view(&t).u_address;
        assert!(address.starts_with("nu1"));
        let overview = checked(block_on(wallet_overview(t.state())));
        assert!(!overview.sync.ok && overview.total == "—");
        let phrase = Zeroizing::new(words.join(" "));
        checked(block_on(lock_wallet(t.state())));
        check_envelope(&t.state::<AppState>().wallet_path(), "", &phrase);
        assert!(block_on(unlock(t.state(), password().to_string())).is_err());
        assert!(!status(&t.state::<AppState>()).unlocked);
        assert!(block_on(wallet_overview(t.state())).is_err());
        assert!(!checked(block_on(unlock(t.state(), pass.to_string()))));
        assert!(view(&t).u_address == address);
        checked(block_on(lock_wallet(t.state())));

        let restored = scratch.app("恢复");
        let other_pass = password();
        checked(block_on(restore_wallet(
            restored.state(),
            phrase.to_string(),
            other_pass.to_string(),
            other_pass.to_string(),
            None,
        )));
        assert!(view(&restored).u_address == address);
        assert!(!status(&restored.state::<AppState>()).needs_backup);
        checked(block_on(lock_wallet(restored.state())));
    }

    #[test]
    fn community_ipc_separates_keys_and_locks_with_wallet() {
        let scratch = Scratch::new();
        let t = scratch.app("社区");
        let call = |req| {
            block_on(community::community(t.state(), checked(serde_json::from_value(req))))
        };
        assert!(call(serde_json::json!({"op":"status"})).is_err());
        let pass = password();
        checked(block_on(restore_wallet(
            t.state(), SeedPhrase::generate().phrase().into(),
            pass.to_string(), pass.to_string(), None,
        )));
        let identity = checked(block_on(mail_identity_create(t.state(), "social-peer".into())));
        let status = checked(call(serde_json::json!({"op":"status"})));
        assert_eq!(status["exists"], false);
        let social = password();
        let open = serde_json::json!({"op":"open","password":social.as_str()});
        let snapshot = checked(call(open.clone()));
        assert_eq!(snapshot["chain"], true);
        // The following offline assertions cover the explicitly selected local mode.
        checked(call(serde_json::json!({"op":"configure","chain":false,"filters":[],
            "relays":[],"kubo":"http://127.0.0.1:5001","gateway":"http://127.0.0.1:8080",
            "personalized":false,"auto_media":false})));
        assert_ne!(snapshot["me"], identity["public_key"]);
        assert!(snapshot["relays"].as_array().unwrap().is_empty());
        assert_eq!(snapshot["auto_media"], true); // New profile before opt-out.
        let configured = checked(call(serde_json::json!({"op":"snapshot"})));
        assert_eq!(configured["auto_media"], false);
        assert_eq!(checked(call(serde_json::json!({"op":"ipfs_status"})))["running"], false);
        assert!(call(serde_json::json!({"op":"ipfs_start","approved":false})).is_err());
        assert!(call(serde_json::json!({"op":"keep_image","approved":true,
            "target":"unknown","index":0})).is_err());
        assert!(serde_json::from_value::<community::Request>(serde_json::json!({
            "op":"keep_image","approved":true,"target":"post","index":0,"cid":"unexpected"
        })).is_err());
        let mut profile = serde_json::json!({"op":"publish","kind":"profile","profile":{
            "name":"local","bio":"","avatar":"","banner":"","tip":"","mail":"not a card"
        }});
        assert!(call(profile.clone()).is_err());
        let other = checked(zecnero_wallet::mail_identity::create_card(
            &[42; 32], "unrelated", "mainnet", identity["address"].as_str().unwrap(),
        ));
        profile["profile"]["mail"] = checked(serde_json::to_string(&other)).into();
        assert!(call(profile.clone()).is_err());
        profile["profile"]["mail"] = identity["card"].to_string().into();
        let published = checked(call(profile));
        assert_eq!(published["pending"], 1);
        let card = published["events"][0]["profile"]["mail"].as_str().unwrap();
        assert_eq!(checked(serde_json::from_str::<Value>(card)), identity["card"]);
        assert!(call(serde_json::json!({"op":"upload","public":false,"data":""})).is_err());
        checked(block_on(lock_wallet(t.state())));
        assert!(call(serde_json::json!({"op":"snapshot"})).is_err());
        checked(block_on(unlock(t.state(), pass.to_string())));
        assert!(call(serde_json::json!({"op":"snapshot"})).is_err());
        assert_eq!(checked(call(open))["me"], snapshot["me"]);
        checked(block_on(lock_wallet(t.state())));
    }

    // The app states have separate keys, signed event logs, image caches and Kubo
    // repositories. The relay carries descriptors only. All transports are loopback.
    #[cfg(feature = "bundled-kubo")]
    #[test]
    #[ignore = "isolated app-level IPFS transfer using three temporary wallets"]
    fn image_sharing_ipc() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use serde_json::json;
        use std::time::Duration;
        let root = Scratch::new();
        let mut relay = checked(zsocial_relay::Relay::bind(
            "127.0.0.1:0".parse().unwrap(),
            root.0.join("relay"),
        ));
        let url = format!("http://{}", relay.address());
        let (stop, done) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            while let Err(std::sync::mpsc::TryRecvError::Empty) = done.try_recv() {
                checked(relay.step(Duration::from_millis(40)));
            }
        });
        let ipc = |t: &tauri::App<MockRuntime>, request: Value| {
            block_on(community::community(
                t.state(),
                checked(serde_json::from_value(request)),
            ))
        };
        let start = |name: &str| {
            let t = root.app(name);
            let pass = password();
            checked(block_on(restore_wallet(
                t.state(),
                SeedPhrase::generate().phrase().into(),
                pass.to_string(),
                pass.to_string(),
                None,
            )));
            checked(ipc(&t, json!({"op":"open","password":password().as_str()})));
            checked(ipc(
                &t,
                json!({"op":"configure","chain":false,"filters":[],"relays":[url],
                "kubo":"http://127.0.0.1:1","gateway":"http://127.0.0.1:1","personalized":false,"auto_media":false}),
            ));
            let status = checked(ipc(&t, json!({"op":"ipfs_start","approved":true})));
            assert_eq!(status["running"], true);
            t
        };
        let a = start("producer");
        let b = start("keeper");
        b.state::<AppState>()
            .social
            .test_ipfs_connect(&a.state::<AppState>().social);
        let mut png = std::io::Cursor::new(Vec::new());
        checked(
            image::RgbImage::from_fn(440, 368, |x, y| image::Rgb([234, (x / 4) as u8, y as u8]))
                .write_to(&mut png, image::ImageFormat::Png),
        );
        let media = checked(ipc(
            &a,
            json!({"op":"upload","data":STANDARD.encode(png.into_inner()),"public":true}),
        ));
        assert_ne!(media["cid"], media["thumb"]);
        let caption = "#ZecMail/ghost-files\n遗失的照片 · 사진";
        let post = checked(ipc(
            &a,
            json!({"op":"publish","kind":"post","media":[media],"text":caption}),
        ));
        let id = &post["events"][0]["id"];
        assert_eq!(checked(ipc(&a, json!({"op":"sync"})))["sent"], 1);
        assert_eq!(checked(ipc(&b, json!({"op":"sync"})))["received"], 1);
        let keep = |index: usize, approved: bool| {
            ipc(
                &b,
                json!({"op":"keep_image","target":id,"index":index,"approved":approved}),
            )
        };
        assert!(keep(0, false).is_err());
        assert!(keep(1, true).is_err());
        let bytes = checked(keep(0, true));
        assert!(bytes["bytes"].as_u64().unwrap() > 0);
        assert_eq!(checked(keep(0, true)), bytes);
        checked(block_on(lock_wallet(a.state())));
        assert!(a.state::<AppState>().social.test_ipfs_idle());
        checked(ipc(&b, json!({"op":"ipfs_stop"})));
        assert!(b.state::<AppState>().social.test_ipfs_idle());
        checked(ipc(&b, json!({"op":"ipfs_start","approved":true})));
        let c = start("reader");
        checked(ipc(&c, json!({"op":"sync"})));
        let snapshot = checked(ipc(&c, json!({"op":"snapshot"})));
        assert_eq!(snapshot["events"][0]["text"], caption);
        assert_eq!(&snapshot["events"][0]["id"], id);
        assert_eq!(snapshot["events"][0]["media"][0], media);
        drop(stop);
        server.join().unwrap();
        c.state::<AppState>()
            .social
            .test_ipfs_connect(&b.state::<AppState>().social);
        for key in ["cid", "thumb"] {
            let image = checked(ipc(&c, json!({"op":"load","cid":media[key]})));
            assert!(image.as_str().unwrap().starts_with("data:image/"));
        }
        for t in [&b, &c] {
            checked(ipc(t, json!({"op":"close"})));
            assert!(t.state::<AppState>().social.test_ipfs_idle());
            checked(block_on(lock_wallet(t.state())));
        }
    }

    #[test]
    fn offline_card_contact_signed_mail_and_outbox_reopen() {
        let scratch = Scratch::new();
        let receiver = scratch.app("收件人");
        let receiver_pass = password();
        checked(block_on(restore_wallet(
            receiver.state(),
            SeedPhrase::generate().phrase().into(),
            receiver_pass.to_string(),
            receiver_pass.to_string(),
            None,
        )));
        let peer = checked(block_on(mail_identity_create(
            receiver.state(),
            "local-peer".into(),
        )));
        let rows = checked(block_on(mail_identity_qr(receiver.state())));
        assert!(!rows.is_empty() && rows.iter().all(|row| row.len() == rows.len()));
        let exported = PathBuf::from(checked(export_identity_to(
            &receiver.state::<AppState>(),
            &scratch.0,
        )));
        assert!(exported.parent() == Some(scratch.0.as_path()));
        let card = checked(fs::read_to_string(&exported));
        assert!(checked(serde_json::from_str::<Value>(&card)) == peer["card"]);
        checked(block_on(lock_wallet(receiver.state())));

        let sender = scratch.app("发件人");
        let pass = password();
        checked(block_on(restore_wallet(
            sender.state(),
            SeedPhrase::generate().phrase().into(),
            pass.to_string(),
            pass.to_string(),
            None,
        )));
        let own = checked(block_on(mail_identity_create(
            sender.state(),
            "local-sender".into(),
        )));
        assert!(own["fingerprint"] != peer["fingerprint"]);
        assert!(checked(block_on(mail_inbox_probe(sender.state()))).is_empty());
        assert!(checked(block_on(mail_contact_inspect(sender.state(), card.clone()))) == peer);
        let modified = card.replace("local-peer", "different-peer");
        assert!(block_on(mail_contact_inspect(sender.state(), modified)).is_err());
        let fp = peer["fingerprint"].as_str().unwrap();
        assert!(block_on(mail_contact_import(
            sender.state(),
            card.clone(),
            "bad".into()
        ))
        .is_err());
        assert!(checked(block_on(mail_contacts_get(sender.state()))).is_empty());
        let contact = checked(block_on(mail_contact_import(
            sender.state(),
            card.clone(),
            fp.into(),
        )));
        assert!(contact["fingerprint_checked"] == true && contact["fingerprint"] == fp);
        assert!(block_on(mail_contact_import(sender.state(), card, fp.into())).is_err());

        // Exercise the signed payload and archive only. No transaction is
        // constructed, signed, previewed or broadcast. The id is synthetic.
        let id = format!("{:032x}", rand::random::<u128>());
        let body = Zeroizing::new("离线 한국어 English ".repeat(32));
        let (recipient, signed) = checked(with_wallet(&sender.state::<AppState>(), |w| {
            w.mail_prepare_signed("local-peer@zecmail", &id, "offline", &body)
        }));
        assert!(peer["address"] == recipient);
        let mut frames = checked(mail_protocol::split_message(&id, &signed));
        assert!(frames.len() > 1 && frames.iter().all(|f| f.len() <= 512));
        frames.reverse();
        let mail: SignedMail = checked(serde_json::from_str(&checked(
            mail_protocol::join_message(&frames),
        )));
        assert!(mail.payload.body == body.as_str());
        assert!(own["fingerprint"] == checked(verify_mail(&mail)));
        let mut tampered = mail.clone();
        tampered.payload.body.push('!');
        assert!(verify_mail(&tampered).is_err());
        let txid = "00".repeat(32);
        checked(with_wallet(&sender.state::<AppState>(), |w| {
            w.mail_outbox_append(&txid, mail, 0, 0, 1)
        }));
        let wallet = sender.state::<AppState>().wallet_path();
        checked(block_on(lock_wallet(sender.state())));
        assert!(block_on(mail_identity_get(sender.state())).is_err());
        assert!(block_on(mail_contacts_get(sender.state())).is_err());
        assert!(block_on(mail_outbox_list(sender.state())).is_err());
        drop(sender);
        check_envelope(&wallet, ".zecmail-id", "local-sender");
        check_envelope(&wallet, ".zecmail-contacts", "local-peer");
        check_envelope(&wallet, ".zecmail-outbox", &body);

        let reopened = scratch.app("发件人");
        assert!(!status(&reopened.state::<AppState>()).unlocked);
        assert!(!checked(block_on(unlock(
            reopened.state(),
            pass.to_string()
        ))));
        assert!(checked(block_on(mail_identity_get(reopened.state()))) == Some(own));
        let contacts = checked(block_on(mail_contacts_get(reopened.state())));
        assert!(contacts.len() == 1 && contacts[0] == contact);
        let outbox = checked(block_on(mail_outbox_list(reopened.state())));
        assert!(outbox.len() == 1 && outbox[0].confirmations == 0);
        let row = &outbox[0];
        assert!(row.status == "check_history" && row.record.txid == txid);
        assert!(row.record.message.payload.body == body.as_str());
        assert!(verify_mail(&row.record.message).is_ok());
        checked(block_on(lock_wallet(reopened.state())));
    }
}
