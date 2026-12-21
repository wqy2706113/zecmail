//! Local export and restore. The wallet is restored last, while its lock is held.
//! No plaintext crosses the file boundary. RPC settings always come from this
//! installation and signed transactions in an archive are never re-broadcast.
use super::*;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};

const ARCHIVE: &str = "zecmail-backup";
const LIMIT: usize = 64 * 1024 * 1024;
const SIDECARS: &[&str] = &[
    ".zecmail-id",
    ".zecmail-contacts",
    ".zecmail-outbox",
    ".zecmail-keys-v2",
    ".zecmail-blocklist",
];

#[derive(Serialize)]
struct Export<'a> {
    wallet: &'a WalletData,
    mail: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    community: Option<&'a str>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    wallet: WalletData,
    mail: BTreeMap<String, String>,
    #[serde(default)]
    community: Option<String>,
}

type InstallCommunity<'a> = dyn FnMut(&str) -> Result<Vec<(PathBuf, Vec<u8>)>> + 'a;

fn bad() -> WalletError {
    WalletError::CorruptWalletFile("Invalid or unsupported backup".into())
}

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(suffix);
    p.into()
}

fn check_empty(path: &Path) -> Result<()> {
    for suffix in std::iter::once("").chain(SIDECARS.iter().copied()) {
        let p = sidecar(path, suffix);
        match fs::symlink_metadata(&p) {
            Ok(_) => return Err(WalletError::FileExists(p)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

// Publish only fully synced ciphertext. std::fs::rename would replace a
// destination that appeared after the initial check.
#[cfg(not(windows))]
fn publish_new(tmp: &Path, dest: &Path) -> std::io::Result<()> {
    fs::hard_link(tmp, dest)
}

#[cfg(windows)]
fn publish_new(tmp: &Path, dest: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    // Some Windows policies and removable filesystems deny hard links.
    // The source and destination are siblings. MoveFileExW without REPLACE
    // or COPY_ALLOWED fails if the destination exists or volumes differ.
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    let wide = |path: &Path| -> std::io::Result<Vec<u16>> {
        let mut units: Vec<_> = path.as_os_str().encode_wide().collect();
        if units.contains(&0) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        units.push(0);
        Ok(units)
    };
    let src = wide(tmp)?;
    let dst = wide(dest)?;
    // SAFETY: both NUL-terminated buffers are live and immutable for this call.
    if unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), 0) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

fn install_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = sidecar(path, &format!(".restore-{:032x}", rand::random::<u128>()));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        publish_new(&tmp, path)
    })();
    if !cfg!(windows) || result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result?;
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        if let Ok(f) = fs::File::open(dir) {
            let _ = f.sync_all();
        }
    }
    Ok(())
}

impl Wallet {
    /// Repeat authentication for every sensitive UI command. Run the existing
    /// file KDF even for failed attempts; also bind it to this unlocked wallet.
    pub fn reauthenticate(&self, passphrase: &str) -> Result<()> {
        let (network, _) = storage::read_encrypted(self.path(), passphrase)
            .map_err(|_| WalletError::WrongPassphrase)?;
        if network != self.network()
            || !subtle_eq::ct_eq(passphrase.as_bytes(), self.passphrase.as_bytes())
        {
            return Err(WalletError::WrongPassphrase);
        }
        Ok(())
    }

    /// Export one transparent key only. No raw Orchard or Sapling spending
    /// keys, and no key lookup by arbitrary index or derivation path.
    pub fn export_wif(&self, passphrase: &str, address: &str) -> Result<Zeroizing<String>> {
        self.reauthenticate(passphrase)?;
        self.require_spend("exporting a transparent spending key")?;
        let entry = self
            .keys
            .get(address)
            .ok_or_else(|| WalletError::InvalidKey("Unknown transparent address".into()))?;
        Ok(keys::encode_wif(self.network(), &entry.sk))
    }

    /// A self-contained wallet plus encrypted ZecMail files. The HPKE vault
    /// remains separately password-protected inside the archive.
    pub fn write_backup(&self, path: &Path, passphrase: &str) -> Result<()> {
        self.write_archive(path, passphrase, None)
    }

    /// Version 2 includes a community-password-encrypted transfer object.
    /// No new key is generated or activated for the mail transport.
    pub fn write_migration(
        &self,
        path: &Path,
        passphrase: &str,
        mail_password: &str,
        community: &str,
    ) -> Result<()> {
        if community.is_empty() || community.len() > LIMIT || self.is_watch_only() {
            return Err(bad());
        }
        self.write_archive(path, passphrase, Some((mail_password, community)))
    }

    // Authenticate the exact bytes being moved, not a later read of the files.
    // The independent vault plaintext is owner public key || X25519 secret.
    fn check_migration_mail(&self, mail: &BTreeMap<String, String>, password: &str) -> Result<()> {
        use ring::signature::{Ed25519KeyPair, KeyPair};
        let invalid =
            || WalletError::Refused("Check your independent mail password and mail files.".into());
        if self.is_watch_only() || (mail.contains_key(".zecmail-keys-v2") != !password.is_empty()) {
            return Err(invalid());
        }
        let signer = self.mail_derive_key("identity-signing")?;
        let pair = Ed25519KeyPair::from_seed_unchecked(&signer[..]).map_err(|_| invalid())?;
        for (suffix, body) in mail {
            let purpose = match suffix.as_str() {
                ".zecmail-id" => "identity-storage",
                ".zecmail-contacts" => "contacts-storage",
                ".zecmail-outbox" => "outbox-storage",
                ".zecmail-blocklist" => "mail-blocklist-storage-v1",
                ".zecmail-keys-v2" => {
                    crate::mail_keys::validate_password(password).map_err(|_| invalid())?;
                    let (network, _, raw, _) =
                        storage::decrypt_bytes(body.as_bytes(), password, storage::FORMAT, true)
                            .map_err(|_| invalid())?;
                    if network != self.network()
                        || raw.len() != 64
                        || !mail.contains_key(".zecmail-id")
                        || &raw[..32] != pair.public_key().as_ref()
                    {
                        return Err(invalid());
                    }
                    continue;
                }
                _ => return Err(invalid()),
            };
            let key = self.mail_derive_key(purpose)?;
            let pass = Zeroizing::new(hex::encode(&key[..]));
            let (network, _, raw, _) =
                storage::decrypt_bytes(body.as_bytes(), &pass, storage::FORMAT, true)
                    .map_err(|_| invalid())?;
            if network != self.network() {
                return Err(invalid());
            }
            if suffix == ".zecmail-id" {
                let card: crate::mail_identity::IdentityCard =
                    serde_json::from_slice(&raw).map_err(|_| invalid())?;
                self.mail_validate_contact(&card).map_err(|_| invalid())?;
                if card.payload.public_key != hex::encode(pair.public_key().as_ref()) {
                    return Err(invalid());
                }
            }
        }
        Ok(())
    }

    fn write_archive(
        &self,
        path: &Path,
        passphrase: &str,
        migration: Option<(&str, &str)>,
    ) -> Result<()> {
        self.reauthenticate(passphrase)?;
        let mut mail = BTreeMap::new();
        let mut budget = LIMIT;
        for suffix in SIDECARS {
            let source = sidecar(self.path(), suffix);
            match fs::symlink_metadata(&source) {
                Ok(meta) if !meta.is_file() || self.is_watch_only() => return Err(bad()),
                Ok(_) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            }
            let mut body = String::new();
            fs::File::open(&source)?
                .take(budget as u64 + 1)
                .read_to_string(&mut body)?;
            budget = budget.checked_sub(body.len()).ok_or_else(bad)?;
            if !storage::is_mail_envelope(body.as_bytes(), self.network()) {
                return Err(bad());
            }
            mail.insert(suffix.to_string(), body);
        }
        if let Some((password, _)) = migration {
            self.check_migration_mail(&mail, password)?;
        }
        let pt = Zeroizing::new(
            serde_json::to_vec(&Export {
                wallet: &self.data,
                mail,
                community: migration.map(|(_, data)| data),
            })
            .map_err(|_| bad())?,
        );
        let version = if migration.is_some() { 2 } else { 1 };
        let cipher = storage::encrypt_bytes(self.network(), passphrase, &pt, version, ARCHIVE)?;
        if cipher.len() > LIMIT {
            return Err(WalletError::Refused("Backup exceeds 64 MiB.".into()));
        }
        install_new(path, &cipher)
    }

    /// Accept the authenticated backup format and v1/v2 native .wallet files.
    /// Existing targets, including orphaned sidecar files, are never overwritten.
    pub fn restore_backup(
        path: &Path,
        passphrase: &str,
        network: Network,
        rpc: RpcConfig,
        bytes: &[u8],
    ) -> Result<Wallet> {
        Self::restore_archive(path, passphrase, network, rpc, bytes, "", None)
    }

    /// The native caller authenticates the nested payload and supplies only
    /// local, fixed destinations under an exclusive community lock. No filename
    /// or destination is read from the incoming archive.
    pub fn restore_migration(
        path: &Path,
        passphrase: &str,
        network: Network,
        rpc: RpcConfig,
        bytes: &[u8],
        mail_password: &str,
        mut prepare: impl FnMut(&str) -> Result<Vec<(PathBuf, Vec<u8>)>>,
    ) -> Result<Wallet> {
        Self::restore_archive(
            path,
            passphrase,
            network,
            rpc,
            bytes,
            mail_password,
            Some(&mut prepare),
        )
    }

    fn restore_archive(
        path: &Path,
        passphrase: &str,
        network: Network,
        rpc: RpcConfig,
        bytes: &[u8],
        mail_password: &str,
        prepare: Option<&mut InstallCommunity<'_>>,
    ) -> Result<Wallet> {
        check_linked_constants()?;
        rpc.validate()?;
        if bytes.len() > LIMIT || passphrase.is_empty() {
            return Err(bad());
        }
        check_empty(path)?;
        let lock = storage::lock_wallet(path)?;
        check_empty(path)?;
        #[derive(Deserialize)]
        struct Hint {
            format: String,
        }
        let format = serde_json::from_slice::<Hint>(bytes)
            .map_err(|_| bad())?
            .format;
        if format != ARCHIVE && format != storage::FORMAT {
            return Err(bad());
        }
        let (net, version, pt, _) = storage::decrypt_bytes(bytes, passphrase, &format, true)
            .map_err(|e| {
                if matches!(e, WalletError::WrongPassphrase) {
                    e
                } else {
                    bad()
                }
            })?;
        if net != network {
            return Err(WalletError::WrongNetwork {
                expected: network,
                found: net.to_string(),
            });
        }
        let Import {
            wallet: mut data,
            mail,
            community,
        } = if format == ARCHIVE {
            if version == 2 && prepare.is_none() {
                return Err(WalletError::Refused(
                    "Choose Restore complete backup for this file.".into(),
                ));
            }
            if version != if prepare.is_some() { 2 } else { 1 } {
                return Err(bad());
            }
            serde_json::from_slice(&pt).map_err(|_| bad())?
        } else {
            Import {
                wallet: serde_json::from_slice(&pt).map_err(|_| bad())?,
                mail: BTreeMap::new(),
                community: None,
            }
        };
        if data.network != network
            || data.next_external.saturating_add(data.next_internal) > 100_000
            || (data.watch_only.is_none() && data.next_external == 0)
            || (data.watch_only.is_some()
                && (!data.seed_phrase.is_empty()
                    || !data.imported.is_empty()
                    || !data.pending.is_empty()
                    || !mail.is_empty()))
        {
            return Err(bad());
        }
        for (suffix, body) in &mail {
            if !SIDECARS.contains(&suffix.as_str())
                || !storage::is_mail_envelope(body.as_bytes(), network)
            {
                return Err(bad());
            }
        }
        data.rpc = rpc;
        for pending in &mut data.pending {
            pending.raw_hex.zeroize();
        }
        if format == storage::FORMAT && version == 1 {
            if let Some(st) = &mut data.sapling {
                let (b, next, cur) = (st.birthday, st.next_diversifier, st.current_diversifier);
                *st = crate::sapling::SaplingState::new(b);
                st.next_diversifier = next;
                st.current_diversifier = cur;
            }
        }
        let file_key = storage::FileKey::new(passphrase)?;
        let w = Self::from_data(path, passphrase, file_key, data, lock).map_err(|_| bad())?;
        let extra = match (prepare, community) {
            (Some(prepare), Some(community)) if !community.is_empty() => {
                w.check_migration_mail(&mail, mail_password)?;
                let files = prepare(&community)?;
                if files.is_empty() {
                    return Err(bad());
                }
                files
            }
            (None, None) => vec![],
            _ => return Err(bad()),
        };
        let plain = Zeroizing::new(serde_json::to_vec(&w.data).map_err(|_| bad())?);
        let cipher = storage::encrypt_with_key_bytes(
            network,
            &w.file_key,
            &plain,
            storage::VERSION,
            storage::FORMAT,
        )?;
        let mut installed = vec![];
        let result = (|| {
            for (dest, body) in extra {
                install_new(&dest, &body)?;
                installed.push((dest, body));
            }
            for (suffix, body) in mail {
                let dest = sidecar(path, &suffix);
                install_new(&dest, body.as_bytes())?;
                installed.push((dest, body.into_bytes()));
            }
            install_new(path, &cipher)
        })();
        if let Err(e) = result {
            // Roll back only the exact new regular files published by this
            // attempt. Leave pre-existing or changed files untouched.
            for (dest, expected) in installed.into_iter().rev() {
                if fs::symlink_metadata(&dest)
                    .is_ok_and(|m| m.is_file() && m.len() == expected.len() as u64)
                    && fs::read(&dest).is_ok_and(|data| data == expected)
                {
                    let _ = fs::remove_file(dest);
                }
            }
            return Err(e);
        }
        Ok(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PASS: &str = "local test only";
    const NET: Network = Network::Regtest;
    fn rpc() -> RpcConfig {
        RpcConfig::default_for(NET)
    }

    #[test]
    fn migration_v2_mainnet_offline_verifies_keys_network_and_rolls_back_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let p = |s: &str| dir.path().join(s);
        let rpc = || RpcConfig::custom("http://127.0.0.1:1").unwrap();
        let mut a = Wallet::restore_without_sync(
            &p("source.wallet"),
            PASS,
            SeedPhrase::generate().phrase(),
            Network::Mainnet,
            rpc(),
            Some(1),
        )
        .unwrap();
        a.set_auto_sync(false);
        let local = a.mail_identity_create("migration").unwrap();
        let hpke = "synthetic mail password";
        a.mail_set_hpke_mainnet(true, true).unwrap();
        let key = a.mail_hpke_open(hpke, true).unwrap();
        let mut sender = Wallet::restore_without_sync(
            &p("sender.wallet"),
            PASS,
            SeedPhrase::generate().phrase(),
            Network::Mainnet,
            rpc(),
            Some(1),
        )
        .unwrap();
        sender.set_auto_sync(false);
        let other = sender.mail_identity_create("sender").unwrap();
        sender.mail_set_hpke_mainnet(true, true).unwrap();
        sender
            .mail_contact_import(
                &serde_json::to_string(key.public_card()).unwrap(),
                &a.mail_validate_contact(&local).unwrap(),
            )
            .unwrap();
        let id = "ed".repeat(16);
        let wire = sender
            .mail_prepare_delivery("migration", &id, "fixture", "recover my mail")
            .unwrap()
            .wire;
        a.mail_contact_import(&serde_json::to_string(&other).unwrap(), "")
            .unwrap();
        a.mail_block(&other.payload.public_key, "private filter")
            .unwrap();
        let path = p("transfer.zmb");
        let nested = "synthetic-encrypted-community";
        a.mail_set_hpke_mainnet(false, false).unwrap();
        assert!(a.write_migration(&path, PASS, "wrong", nested).is_err());
        assert!(!path.exists());
        a.write_migration(&path, PASS, hpke, nested).unwrap();
        assert!(!a.mail_hpke_enabled());
        let bytes = fs::read_to_string(&path).unwrap();
        for secret in [
            PASS,
            hpke,
            nested,
            "private filter",
            &other.payload.public_key,
        ] {
            assert!(!bytes.contains(secret));
        }
        let dest = p("destination.wallet");
        assert!(
            Wallet::restore_backup(&dest, PASS, Network::Mainnet, rpc(), bytes.as_bytes()).is_err()
        );
        let community = p("new.vault");
        let occupied = p("new.chain");
        let restore = |pass: &str, net, mail: &str| {
            Wallet::restore_migration(&dest, pass, net, rpc(), bytes.as_bytes(), mail, |raw| {
                assert_eq!(raw, nested);
                Ok(vec![
                    (community.clone(), vec![1, 2]),
                    (occupied.clone(), vec![3]),
                ])
            })
        };
        assert!(restore("wrong", Network::Mainnet, hpke).is_err());
        assert!(restore(PASS, Network::Testnet, hpke).is_err());
        assert!(restore(PASS, Network::Mainnet, "incorrect synthetic mail").is_err());
        assert!(!dest.exists() && !community.exists());
        fs::write(&occupied, b"untouched").unwrap();
        assert!(restore(PASS, Network::Mainnet, hpke).is_err());
        assert_eq!(fs::read(&occupied).unwrap(), b"untouched");
        assert!(!community.exists() && !dest.exists());
        fs::remove_file(&occupied).unwrap();
        let mut migrated = restore(PASS, Network::Mainnet, hpke).unwrap();
        migrated.set_auto_sync(false);
        assert!(!migrated.mail_hpke_enabled());
        assert_eq!(migrated.mail_contacts_records().unwrap().len(), 1);
        assert_eq!(migrated.mail_blocklist().unwrap()[0].note, "private filter");
        migrated.mail_set_hpke_mainnet(true, true).unwrap();
        let restored = migrated.mail_hpke_open(hpke, false).unwrap();
        assert_eq!(
            migrated
                .mail_open_delivery(Some(&restored), &id, &local.payload.reply_address, &wire)
                .unwrap()
                .0
                .payload
                .body,
            "recover my mail"
        );
        assert_eq!(
            migrated.mail_identity_get().unwrap().unwrap().signature,
            local.signature
        );
        assert!(restore(PASS, Network::Mainnet, hpke).is_err());
    }

    #[test]
    fn encrypted_backup_preserves_mail_and_wif_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let p = |s: &str| dir.path().join(s);
        let seed = SeedPhrase::generate();
        let mut w =
            Wallet::restore_without_sync(&p("old.wallet"), PASS, seed.phrase(), NET, rpc(), None)
                .unwrap();
        let wif = "cMahea7zqjxrtgAbB7LSGbcQUr1uX1ojuat9jZoforEvMaELZnkp";
        let addr = w.import_wif(wif, None).unwrap().address;
        assert!(w.export_wif("wrong", &addr).is_err());
        assert!(w.export_wif(PASS, "unknown").is_err());
        assert!(w.export_wif(PASS, &addr).unwrap().as_str() == wif);
        w.mail_identity_create("backup_test").unwrap();
        w.mail_block(&"aa".repeat(32), "private filter note")
            .unwrap();
        let mail_pass = "isolated mail credential";
        let card = w.mail_v2_create(mail_pass).unwrap();
        let backup = p("归档.zmb");
        assert!(w.write_backup(&backup, "wrong").is_err() && !backup.exists());
        w.write_backup(&backup, PASS).unwrap();
        assert!(w.write_backup(&backup, PASS).is_err());
        let raw = fs::read_to_string(&backup).unwrap();
        for secret in [
            wif,
            seed.phrase(),
            "backup_test",
            PASS,
            ".zecmail-id",
            mail_pass,
            "private filter note",
        ] {
            assert!(!raw.contains(secret));
        }
        let dest = p("new.wallet");
        let restore =
            |password, data: &[u8]| Wallet::restore_backup(&dest, password, NET, rpc(), data);
        assert!(restore("wrong", raw.as_bytes()).is_err());
        assert!(Wallet::restore_backup(
            &dest,
            PASS,
            Network::Testnet,
            RpcConfig::default_for(Network::Testnet),
            raw.as_bytes()
        )
        .is_err());
        let mut changed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        changed["ciphertext"] = "AAAA".into();
        assert!(restore(PASS, &serde_json::to_vec(&changed).unwrap()).is_err());
        changed["kdf"]["m_cost_kib"] = u32::MAX.into();
        assert!(restore(PASS, &serde_json::to_vec(&changed).unwrap()).is_err());
        assert!(!dest.exists());
        let restored = restore(PASS, raw.as_bytes()).unwrap();
        assert!(restored.verify_seed(seed.phrase()));
        assert!(restored.export_wif(PASS, &addr).unwrap().as_str() == wif);
        assert!(restored.mail_identity_get().unwrap().is_some());
        assert!(restored.mail_blocklist().unwrap()[0].note == "private filter note");
        assert!(restored.mail_v2_get(PASS).is_err());
        assert!(
            restored
                .mail_v2_get(mail_pass)
                .unwrap()
                .payload
                .encryption_key
                == card.payload.encryption_key
        );
        drop(restored);
        let bytes = fs::read(&dest).unwrap();
        assert!(restore(PASS, raw.as_bytes()).is_err());
        assert!(fs::read(&dest).unwrap() == bytes);
        assert!(Wallet::open(&dest, PASS)
            .unwrap()
            .verify_seed(seed.phrase()));
    }

    #[test]
    fn watch_only_backup_stays_watch_only_after_restore() {
        let dir = tempfile::tempdir().unwrap();
        let p = |s: &str| dir.path().join(s);
        let seed = SeedPhrase::generate();
        let w =
            Wallet::restore_without_sync(&p("full.wallet"), PASS, seed.phrase(), NET, rpc(), None)
                .unwrap();
        let v = w.export_viewing_keys(PASS).unwrap();
        let receive = w.unified_address().unwrap().address;
        assert!(
            Wallet::import_viewing_key(&p("invalid.wallet"), PASS, NET, rpc(), &receive, 1)
                .is_err()
        );
        for key in [v.ufvk.unwrap(), v.uivk] {
            let tmp = tempfile::tempdir().unwrap();
            let source = tmp.path().join("watch.wallet");
            let watch = Wallet::import_viewing_key(&source, PASS, NET, rpc(), &key, 1).unwrap();
            let native = fs::read(&source).unwrap();
            let restored = Wallet::restore_backup(
                &tmp.path().join("native.wallet"),
                PASS,
                NET,
                rpc(),
                &native,
            )
            .unwrap();
            assert!(restored.is_watch_only());
            assert_eq!(restored.view_scope(), watch.view_scope());
            assert!(restored.reveal_seed(PASS).is_err());
            assert!(restored.export_wif(PASS, &receive).is_err());
            assert!(restored.unified_address().unwrap().address == receive);
        }
    }
}
