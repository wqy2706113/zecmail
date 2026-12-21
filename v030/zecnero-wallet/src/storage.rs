//! Encrypted wallet file: Argon2id (64 MiB, t=3, p=1) -> XChaCha20-Poly1305.
//!
//! On disk (JSON):
//! `{"format":"zecnero-wallet","version":2,"network":"Testnet","kdf":{...},"nonce":b64,"ciphertext":b64}`.
//! The header (everything but the ciphertext) is the AEAD associated data, so it cannot be
//! altered without detection. Its KDF cost is used before that check, so a cost above what a
//! release writes is refused first. Writes are atomic: temp file in the same directory, fsync,
//! rename, fsync of the directory. A fresh nonce is drawn for every write. An open wallet keeps
//! the key it derived ([`FileKey`]) and saves with it, so the salt and KDF cost stay those of the
//! file it opened, or of its last passphrase change; [`write_encrypted`] draws a fresh salt.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{Result, WalletError};
use crate::params::Network;

pub const FORMAT: &str = "zecnero-wallet";
/// Version written. 2 (API v4): the scan checkpoints carry the Orchard tree and notes.
/// Version 1 files (zecnero-wallet 0.2.x) are read and migrated by `Wallet::open`; a 0.2.x
/// wallet refuses a version 2 file (`UnsupportedWalletVersion`), so it can never rewrite one
/// without its Orchard state.
pub const VERSION: u32 = 2;
/// Oldest version read.
pub const MIN_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct KdfParams {
    pub alg: String,
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Header {
    format: String,
    version: u32,
    network: Network,
    kdf: KdfParams,
    nonce: String,
}

#[derive(Serialize, Deserialize)]
struct FileRepr {
    #[serde(flatten)]
    header: Header,
    ciphertext: String,
}

/// The KDF cost a release writes (memory in KiB, passes, lanes), and the most a wallet file may
/// ask for. The header is authenticated only by the key the KDF derives from it, so its cost is
/// checked against this before the KDF runs: a changed file could otherwise make the wallet
/// allocate or compute without bound before the change is detected.
const KDF_COST: (u32, u32, u32) = (64 * 1024, 3, 1);

pub(crate) fn is_mail_envelope(bytes: &[u8], network: Network) -> bool {
    serde_json::from_slice::<FileRepr>(bytes).is_ok_and(|r| {
        r.header.format == FORMAT && r.header.network == network
            && (MIN_VERSION..=VERSION).contains(&r.header.version)
            && r.header.kdf.alg == "argon2id"
            && (8 * 1024..=KDF_COST.0).contains(&r.header.kdf.m_cost_kib)
            && (1..=KDF_COST.1).contains(&r.header.kdf.t_cost) && r.header.kdf.p_cost == KDF_COST.2
            && r.header.kdf.salt.len() <= 128 && r.header.nonce.len() <= 64
            && B64.decode(&r.header.kdf.salt).is_ok_and(|bytes| bytes.len() == 16)
            && B64.decode(&r.header.nonce).is_ok_and(|bytes| bytes.len() == 24)
            && B64.decode(&r.ciphertext).is_ok_and(|bytes| bytes.len() >= 16)
    })
}

fn kdf_defaults() -> (u32, u32, u32) {
    // Tests may lower the cost; production files always record what was used. Only test and
    // debug builds read the variable, so a release build always writes the full cost.
    let fast_env = cfg!(debug_assertions) && std::env::var_os("ZWALLET_TEST_FAST_KDF").is_some();
    if cfg!(test) || fast_env {
        (8 * 1024, 1, 1)
    } else {
        KDF_COST
    }
}

fn derive_key(passphrase: &str, kdf: &KdfParams) -> Result<Zeroizing<[u8; 32]>> {
    if kdf.alg != "argon2id" {
        return Err(WalletError::CorruptWalletFile(format!("unknown kdf {}", kdf.alg)));
    }
    if kdf.m_cost_kib < 8 * 1024 || kdf.t_cost < 1 {
        return Err(WalletError::CorruptWalletFile("kdf parameters too weak".into()));
    }
    let (m_max, t_max, lanes) = KDF_COST;
    if kdf.m_cost_kib > m_max || kdf.t_cost > t_max || kdf.p_cost != lanes {
        return Err(WalletError::CorruptWalletFile("kdf parameters above what a wallet writes".into()));
    }
    let salt = B64
        .decode(&kdf.salt)
        .map_err(|_| WalletError::CorruptWalletFile("bad salt".into()))?;
    let params = Params::new(kdf.m_cost_kib, kdf.t_cost, kdf.p_cost, Some(32))
        .map_err(|e| WalletError::CorruptWalletFile(e.to_string()))?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), &salt, &mut key[..])
        .map_err(|e| WalletError::Internal(e.to_string()))?;
    Ok(key)
}

fn aad(h: &Header) -> Vec<u8> {
    serde_json::to_vec(h).expect("header serializes")
}

/// The key a wallet file is encrypted with, and the KDF parameters (salt included) it was
/// derived with. An open wallet derives it once and saves with it: an Argon2id derivation for
/// every save kept a scanning wallet busy for most of each sync round. The key is zeroized when
/// this is dropped.
pub(crate) struct FileKey {
    kdf: KdfParams,
    key: Zeroizing<[u8; 32]>,
}

impl FileKey {
    /// Derives a key from `passphrase` under a fresh salt, at the cost a release writes.
    pub(crate) fn new(passphrase: &str) -> Result<FileKey> {
        let mut salt = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut salt);
        let (m, t, p) = kdf_defaults();
        let kdf = KdfParams { alg: "argon2id".into(), m_cost_kib: m, t_cost: t, p_cost: p, salt: B64.encode(salt) };
        let key = derive_key(passphrase, &kdf)?;
        Ok(FileKey { kdf, key })
    }
}

/// Encrypts `plaintext` and atomically writes it to `path`.
pub fn write_encrypted(path: &Path, network: Network, passphrase: &str, plaintext: &[u8]) -> Result<()> {
    write_encrypted_as(path, network, passphrase, plaintext, VERSION)
}

/// As [`write_encrypted`], with `version` in the header: tests write older releases' files
/// with it.
pub(crate) fn write_encrypted_as(
    path: &Path,
    network: Network,
    passphrase: &str,
    plaintext: &[u8],
    version: u32,
) -> Result<()> {
    write_with_key_as(path, network, &FileKey::new(passphrase)?, plaintext, version)
}

/// As [`write_encrypted`], with a key already derived: no KDF runs, and the header records the
/// salt and cost `key` was derived with, so the file opens with the passphrase alone.
pub(crate) fn write_with_key(path: &Path, network: Network, key: &FileKey, plaintext: &[u8]) -> Result<()> {
    write_with_key_as(path, network, key, plaintext, VERSION)
}

fn write_with_key_as(path: &Path, network: Network, key: &FileKey, plaintext: &[u8], version: u32) -> Result<()> {
    let bytes = encrypt_with_key_bytes(network, key, plaintext, version, FORMAT)?;
    atomic_write(path, &bytes)
}

/// The archive uses a fresh key and its own authenticated format identifier.
pub(crate) fn encrypt_bytes(
    network: Network, passphrase: &str, plaintext: &[u8], version: u32, format: &str,
) -> Result<Vec<u8>> {
    encrypt_with_key_bytes(network, &FileKey::new(passphrase)?, plaintext, version, format)
}

/// Return ciphertext for the backup restore path, which must publish without overwrite.
pub(crate) fn encrypt_with_key_bytes(
    network: Network, key: &FileKey, plaintext: &[u8], version: u32, format: &str,
) -> Result<Vec<u8>> {
    // The key is used again for every save, so every save needs its own nonce. 24 random bytes
    // (XChaCha20) cannot repeat in practice.
    let mut nonce = [0u8; 24];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let header = Header { format: format.into(), version, network, kdf: key.kdf.clone(), nonce: B64.encode(nonce) };
    let cipher = XChaCha20Poly1305::new_from_slice(&key.key[..]).expect("32-byte key");
    let ct = cipher
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plaintext, aad: &aad(&header) })
        .map_err(|_| WalletError::Internal("encryption failed".into()))?;
    let repr = FileRepr { header, ciphertext: B64.encode(ct) };
    serde_json::to_vec_pretty(&repr).map_err(|_| WalletError::Internal("encryption failed".into()))
}

/// Reads and decrypts. Returns the network recorded in the header and the plaintext.
pub fn read_encrypted(path: &Path, passphrase: &str) -> Result<(Network, Zeroizing<Vec<u8>>)> {
    read_encrypted_versioned(path, passphrase).map(|(n, _, p)| (n, p))
}

/// As `read_encrypted`, also returning the file's format version.
pub fn read_encrypted_versioned(path: &Path, passphrase: &str) -> Result<(Network, u32, Zeroizing<Vec<u8>>)> {
    read_with_key(path, passphrase).map(|(n, v, p, _)| (n, v, p))
}

/// As [`read_encrypted_versioned`], also returning the key the file was decrypted with, for
/// [`write_with_key`].
pub(crate) fn read_with_key(path: &Path, passphrase: &str) -> Result<(Network, u32, Zeroizing<Vec<u8>>, FileKey)> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(WalletError::FileNotFound(path.to_path_buf()))
        }
        Err(e) => return Err(e.into()),
    };
    decrypt_bytes(&bytes, passphrase, FORMAT, false)
}

pub(crate) fn decrypt_bytes(
    bytes: &[u8], passphrase: &str, format: &str, imported: bool,
) -> Result<(Network, u32, Zeroizing<Vec<u8>>, FileKey)> {
    let repr: FileRepr = serde_json::from_slice(bytes)
        .map_err(|e| WalletError::CorruptWalletFile(e.to_string()))?;
    if repr.header.format != format {
        return Err(WalletError::CorruptWalletFile("not a zecnero-wallet file".into()));
    }
    if imported {
        let kdf = &repr.header.kdf;
        // An untrusted file cannot choose unbounded pre-authentication costs.
        if kdf.salt.len() > 128 || repr.header.nonce.len() > 64 {
            return Err(WalletError::CorruptWalletFile("unsupported backup parameters".into()));
        }
    }
    if !(MIN_VERSION..=VERSION).contains(&repr.header.version) {
        return Err(WalletError::UnsupportedWalletVersion(repr.header.version));
    }
    let nonce = B64
        .decode(&repr.header.nonce)
        .ok()
        .filter(|n| n.len() == 24)
        .ok_or_else(|| WalletError::CorruptWalletFile("bad nonce".into()))?;
    let ct = B64
        .decode(&repr.ciphertext)
        .map_err(|_| WalletError::CorruptWalletFile("bad ciphertext".into()))?;
    let key = derive_key(passphrase, &repr.header.kdf)?;
    let cipher = XChaCha20Poly1305::new_from_slice(&key[..]).expect("32-byte key");
    let pt = cipher
        .decrypt(XNonce::from_slice(&nonce), Payload { msg: &ct, aad: &aad(&repr.header) })
        .map_err(|_| WalletError::WrongPassphrase)?;
    let key = FileKey { kdf: repr.header.kdf, key };
    Ok((repr.header.network, repr.header.version, Zeroizing::new(pt), key))
}

/// Takes an exclusive, non-blocking lock on `<wallet>.lock` next to the wallet file. The lock
/// is released when the returned file is dropped (or the process dies). Only one Wallet (GUI,
/// CLI, any process) can have a given wallet file open at a time.
pub fn lock_wallet(path: &Path) -> Result<fs::File> {
    use fs2::FileExt;
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        }
    }
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".lock");
    let f = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path.with_file_name(name))?;
    f.try_lock_exclusive().map_err(|_| WalletError::WalletInUse(path.to_path_buf()))?;
    Ok(f)
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".tmp{}", std::process::id()));
    path.with_file_name(name)
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        }
    }
    let tmp = tmp_path(path);
    {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        let dir = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_is_exclusive_and_released_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("w.wallet");
        let l1 = lock_wallet(&p).unwrap();
        assert!(matches!(lock_wallet(&p), Err(WalletError::WalletInUse(_))));
        drop(l1);
        let _l2 = lock_wallet(&p).unwrap();
    }

    #[test]
    fn roundtrip_and_wrong_passphrase_and_tamper() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("w.wallet");
        write_encrypted(&p, Network::Regtest, "pw", b"secret data").unwrap();
        let (n, pt) = read_encrypted(&p, "pw").unwrap();
        assert_eq!(n, Network::Regtest);
        assert_eq!(&pt[..], b"secret data");
        assert!(matches!(read_encrypted(&p, "nope"), Err(WalletError::WrongPassphrase)));
        let raw = fs::read_to_string(&p).unwrap();
        assert!(!raw.contains("secret"));
        // Changing the header network must fail authentication.
        fs::write(&p, raw.replace("\"Regtest\"", "\"Testnet\"")).unwrap();
        assert!(matches!(read_encrypted(&p, "pw"), Err(WalletError::WrongPassphrase)));
    }

    /// A key kept from reading a file writes files that read as before: a file written with a
    /// fresh salt (as every release writes them) gives a key, and the files written with that key
    /// open with the passphrase alone. They keep the format, the salt and the cost of the file
    /// read; only the nonce and the ciphertext change, at every write. A wrong passphrase still
    /// opens neither.
    #[test]
    fn a_kept_key_writes_files_that_open_with_the_passphrase() {
        use serde_json::Value;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("w.wallet");
        let file = |p: &Path| serde_json::from_slice::<Value>(&fs::read(p).unwrap()).unwrap();
        let fields = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        write_encrypted(&p, Network::Testnet, "pw", b"first").unwrap();
        let first = file(&p);
        let (net, version, pt, key) = read_with_key(&p, "pw").unwrap();
        assert_eq!((net, version, &pt[..]), (Network::Testnet, VERSION, &b"first"[..]));

        let mut seen = vec![(first["nonce"].clone(), first["ciphertext"].clone())];
        for _ in 0..3 {
            write_with_key(&p, Network::Testnet, &key, b"saved").unwrap();
            let saved = file(&p);
            assert_eq!(fields(&saved), fields(&first));
            assert_eq!(
                (&saved["format"], &saved["version"], &saved["network"], &saved["kdf"]),
                (&first["format"], &first["version"], &first["network"], &first["kdf"])
            );
            let sealed = (saved["nonce"].clone(), saved["ciphertext"].clone());
            assert!(!seen.iter().any(|(n, c)| *n == sealed.0 || *c == sealed.1), "{saved}");
            seen.push(sealed);
            let (n, v, pt) = read_encrypted_versioned(&p, "pw").unwrap();
            assert_eq!((n, v, &pt[..]), (Network::Testnet, VERSION, &b"saved"[..]));
        }
        assert!(matches!(read_encrypted(&p, "nope"), Err(WalletError::WrongPassphrase)));
        assert!(matches!(read_with_key(&p, "nope"), Err(WalletError::WrongPassphrase)));

        // A key of its own draws a fresh salt.
        let other = FileKey::new("pw").unwrap();
        write_with_key(&p, Network::Testnet, &other, b"other").unwrap();
        assert_ne!(file(&p)["kdf"]["salt"], first["kdf"]["salt"]);
        assert_eq!(&read_encrypted(&p, "pw").unwrap().1[..], b"other");
    }

    /// A file this version cannot read is refused before any key is derived from it: another
    /// format, a version outside `MIN_VERSION..=VERSION`, an unknown or weakened KDF, a bad
    /// nonce or ciphertext. Header fields that pass those checks are authenticated.
    #[test]
    fn unreadable_files_are_refused() {
        use serde_json::Value;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("w.wallet");
        assert!(matches!(
            read_encrypted(&p, "pw"),
            Err(WalletError::FileNotFound(_))
        ));
        for v in [0, VERSION + 1] {
            write_encrypted_as(&p, Network::Regtest, "pw", b"x", v).unwrap();
            assert!(
                matches!(read_encrypted(&p, "pw"), Err(WalletError::UnsupportedWalletVersion(n)) if n == v),
                "version {v}"
            );
        }
        write_encrypted_as(&p, Network::Regtest, "pw", b"x", MIN_VERSION).unwrap();
        let (_, v, pt) = read_encrypted_versioned(&p, "pw").unwrap();
        assert_eq!((v, &pt[..]), (MIN_VERSION, &b"x"[..]));

        write_encrypted(&p, Network::Regtest, "pw", b"x").unwrap();
        let good: Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        type Edit = fn(&mut Value);
        let read_with = |f: Edit| {
            let mut v = good.clone();
            f(&mut v);
            fs::write(&p, serde_json::to_vec(&v).unwrap()).unwrap();
            read_encrypted(&p, "pw")
        };
        let corrupt: [(&str, Edit); 7] = [
            ("format", |v| v["format"] = "zcash-wallet".into()),
            ("kdf", |v| v["kdf"]["alg"] = "scrypt".into()),
            ("memory cost", |v| v["kdf"]["m_cost_kib"] = 1024.into()),
            ("time cost", |v| v["kdf"]["t_cost"] = 0.into()),
            ("salt", |v| v["kdf"]["salt"] = "not base64!".into()),
            ("nonce", |v| v["nonce"] = B64.encode([0u8; 12]).into()),
            ("ciphertext", |v| v["ciphertext"] = "not base64!".into()),
        ];
        for (what, f) in corrupt {
            assert!(
                matches!(read_with(f), Err(WalletError::CorruptWalletFile(_))),
                "{what}"
            );
        }
        let tampered: [(&str, Edit); 3] = [
            ("memory cost", |v| {
                v["kdf"]["m_cost_kib"] = (16 * 1024).into()
            }),
            ("salt", |v| v["kdf"]["salt"] = B64.encode([7u8; 16]).into()),
            ("nonce", |v| v["nonce"] = B64.encode([7u8; 24]).into()),
        ];
        for (what, f) in tampered {
            assert!(
                matches!(read_with(f), Err(WalletError::WrongPassphrase)),
                "{what}"
            );
        }
        fs::write(&p, b"not json").unwrap();
        assert!(matches!(
            read_encrypted(&p, "pw"),
            Err(WalletError::CorruptWalletFile(_))
        ));
    }

    /// A header asking the KDF for more memory, passes or lanes than a release writes is refused
    /// before the KDF runs. The header is authenticated only by the key the KDF derives, so a
    /// file changed to ask for 4 TiB of memory, or for 2^32 passes, would otherwise abort or
    /// hang the wallet before the change could be detected.
    #[test]
    fn a_kdf_cost_above_what_a_release_writes_is_refused_before_deriving() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("w.wallet");
        let costs: [(&str, u32, u32, u32); 5] = [
            ("4 TiB of memory", u32::MAX, 1, 1),
            ("2^32 passes", 8 * 1024, u32::MAX, 1),
            ("more memory than a release writes", 64 * 1024 + 1, 1, 1),
            ("more passes than a release writes", 8 * 1024, 4, 1),
            ("more lanes than a release writes", 8 * 1024, 1, 2),
        ];
        for (what, m, t, lanes) in costs {
            let file = serde_json::json!({
                "format": FORMAT, "version": VERSION, "network": "Testnet",
                "kdf": {
                    "alg": "argon2id", "m_cost_kib": m, "t_cost": t, "p_cost": lanes, "salt": B64.encode([0u8; 16]),
                },
                "nonce": B64.encode([0u8; 24]), "ciphertext": B64.encode([0u8; 32]),
            });
            fs::write(&p, file.to_string()).unwrap();
            // On a thread, so that a KDF that runs without bound fails the test instead of hanging it.
            let (tx, rx) = std::sync::mpsc::channel();
            let path = p.clone();
            std::thread::spawn(move || tx.send(read_encrypted(&path, "pw").map(|_| ())));
            let read = rx.recv_timeout(std::time::Duration::from_secs(30));
            assert!(matches!(read, Ok(Err(WalletError::CorruptWalletFile(_)))), "{what}: {read:?}");
        }
        // A release's own cost is within the bound.
        let (m, t, lanes) = KDF_COST;
        let salt = B64.encode([0u8; 16]);
        let kdf = KdfParams { alg: "argon2id".into(), m_cost_kib: m, t_cost: t, p_cost: lanes, salt };
        assert!(derive_key("pw", &kdf).is_ok());
    }

    /// A write replaces the whole file, leaves no temporary file next to it and, on Unix,
    /// gives the file to its owner only.
    #[test]
    fn atomic_write_replaces_the_file_and_leaves_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("new-dir").join("w.wallet");
        atomic_write(&p, b"the first, longer contents").unwrap();
        atomic_write(&p, b"second").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"second");
        let names: Vec<_> = fs::read_dir(p.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["w.wallet"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&p).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
}
