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
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    wallet: WalletData,
    mail: BTreeMap<String, String>,
}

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
        let pt = Zeroizing::new(
            serde_json::to_vec(&Export {
                wallet: &self.data,
                mail,
            })
            .map_err(|_| bad())?,
        );
        let cipher = storage::encrypt_bytes(self.network(), passphrase, &pt, 1, ARCHIVE)?;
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
        let (net, version, pt, _) =
            storage::decrypt_bytes(bytes, passphrase, &format, true).map_err(|e| {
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
        } = if format == ARCHIVE {
            if version != 1 {
                return Err(bad());
            }
            serde_json::from_slice(&pt).map_err(|_| bad())?
        } else {
            Import {
                wallet: serde_json::from_slice(&pt).map_err(|_| bad())?,
                mail: BTreeMap::new(),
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
            for (suffix, body) in mail {
                let dest = sidecar(path, &suffix);
                install_new(&dest, body.as_bytes())?;
                installed.push(dest);
            }
            install_new(path, &cipher)
        })();
        if let Err(e) = result {
            for dest in installed {
                let _ = fs::remove_file(dest);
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
        w.mail_block(&"aa".repeat(32), "private filter note").unwrap();
        let mail_pass = "isolated mail credential";
        let card = w.mail_v2_create(mail_pass).unwrap();
        let backup = p("归档.zmb");
        assert!(w.write_backup(&backup, "wrong").is_err() && !backup.exists());
        w.write_backup(&backup, PASS).unwrap();
        assert!(w.write_backup(&backup, PASS).is_err());
        let raw = fs::read_to_string(&backup).unwrap();
        for secret in [wif, seed.phrase(), "backup_test", PASS, ".zecmail-id", mail_pass, "private filter note"] {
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
        assert!(restored.mail_v2_get(mail_pass).unwrap().payload.encryption_key == card.payload.encryption_key);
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
