//! A separate passphrase and independent random Ed25519 key per network.
//! The encrypted file has no dependency on the wallet format or its keys.
use super::{chain, Data};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

#[path = "vault/migration.rs"]
pub(crate) mod migration;

const MAGIC: &[u8; 8] = b"ZSCVAU01";
const FILE_LIMIT: u64 = 48 * 1024 * 1024;
const INVALID: &str = "Wrong community password or damaged community vault";
const IO: &str = "Cannot access the community vault";
const HEADER: usize = 8 + 16 + 24;

pub(super) struct Vault {
    path: PathBuf,
    _lock: File,
    salt: [u8; 16],
    key: Zeroizing<[u8; 32]>,
    pub seed: Zeroizing<[u8; 32]>,
    pub network: String,
    pub me: String,
    pub data: Data,
    pub chain: chain::Index,
    pub quote: Option<chain::Quote>,
    pub generation: u128,
    pub z_quote: Option<super::zid::PaymentQuote>,
    pub z_split: Option<super::zid::SplitQuote>,
    pub atomic_enabled: bool,
    pub z_last: Option<std::time::Instant>,
}

fn derive(password: &str, salt: &[u8; 16]) -> Result<Zeroizing<[u8; 32]>, String> {
    let mut key = Zeroizing::new([0; 32]);
    let params = Params::new(65536, 3, 1, Some(32)).map_err(|_| INVALID)?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|_| INVALID)?;
    Ok(key)
}

fn open_private(path: &Path, new: bool) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).create_new(new);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(|_| IO.into())
}

impl Vault {
    pub fn open(path: &Path, network: &str, password: &str) -> Result<Self, String> {
        Self::open_inner(path, network, password, true)
    }

    fn open_inner(path: &Path, network: &str, password: &str, create: bool) -> Result<Self, String> {
        if password.chars().count() < 10 || password.len() > 1024 || password.trim().is_empty() {
            return Err("Use a separate community password of at least 10 characters".into());
        }
        let dir = path.parent().ok_or(IO)?;
        fs::create_dir_all(dir).map_err(|_| IO)?;
        let guard = open_private(&path.with_extension("lock"), false)?;
        fs2::FileExt::try_lock_exclusive(&guard)
            .map_err(|_| "Community vault is already in use")?;
        let mut seed = Zeroizing::new([0; 32]);
        let mut salt = [0; 16];
        let exists = path.try_exists().map_err(|_| IO)?;
        if !exists && !create {
            return Err("A community identity is required for a complete backup.".into());
        }
        let (key, data) = if exists {
            if fs::metadata(path).map_err(|_| IO)?.len() > FILE_LIMIT {
                return Err(INVALID.into());
            }
            let blob = fs::read(path).map_err(|_| IO)?;
            if blob.len() < HEADER + 16 + 32 || &blob[..8] != MAGIC {
                return Err(INVALID.into());
            }
            salt.copy_from_slice(&blob[8..24]);
            let key = derive(password, &salt)?;
            let dec = XChaCha20Poly1305::new((&*key).into());
            let bytes = Zeroizing::new(
                dec.decrypt(
                    XNonce::from_slice(&blob[24..HEADER]),
                    Payload {
                        msg: &blob[HEADER..],
                        aad: network.as_bytes(),
                    },
                )
                .map_err(|_| INVALID)?,
            );
            seed.copy_from_slice(&bytes[..32]);
            let data: Data = serde_json::from_slice(&bytes[32..]).map_err(|_| INVALID)?;
            (key, data)
        } else {
            OsRng.fill_bytes(&mut salt);
            OsRng.fill_bytes(&mut *seed);
            (derive(password, &salt)?, Data::default())
        };
        let me = zsocial::author(&seed)?;
        let mut v = Self {
            path: path.into(),
            _lock: guard,
            salt,
            key,
            seed,
            network: network.into(),
            me,
            data,
            chain: Default::default(),
            quote: None,
            generation: rand::random(),
            z_quote: None,
            z_split: None,
            atomic_enabled: network != "mainnet",
            z_last: None,
        };
        // A sidecar keeps the original encrypted vault readable by older clients.
        let index = path.with_extension("chain");
        if index.try_exists().map_err(|_| IO)? {
            if !exists || fs::metadata(&index).map_err(|_| IO)?.len() > FILE_LIMIT {
                return Err(INVALID.into());
            }
            let blob = fs::read(&index).map_err(|_| IO)?;
            if blob.len() < 24 + 16 {
                return Err(INVALID.into());
            }
            let bytes = Zeroizing::new(
                XChaCha20Poly1305::new((&*v.key).into())
                    .decrypt(
                        XNonce::from_slice(&blob[..24]),
                        Payload {
                            msg: &blob[24..],
                            aad: v.chain_aad().as_bytes(),
                        },
                    )
                    .map_err(|_| "Cannot decrypt community chain index")?,
            );
            v.chain =
                serde_json::from_slice(&bytes).map_err(|_| "Invalid community chain index")?;
        }
        v.chain.ensure_market_history();
        if !exists {
            // A brand-new community starts by reading public blocks from the
            // wallet node. Existing local/relay vaults (including those with
            // no .chain sidecar) keep their choice. Only the new public image defaults change.
            // Opening the vault itself neither uploads media nor signs anything.
            v.chain.enabled = true;
            v.save(&v.data)?;
            v.save_index(&v.chain)?;
        }
        Ok(v)
    }

    pub fn save(&self, data: &Data) -> Result<(), String> {
        let bytes = self.sealed_identity(data)?;
        write_private(&self.path, &[&bytes])
    }

    fn sealed_identity(&self, data: &Data) -> Result<Vec<u8>, String> {
        let mut nonce = [0; 24];
        OsRng.fill_bytes(&mut nonce);
        let json = serde_json::to_vec(data).map_err(|_| IO)?;
        let mut bytes = Zeroizing::new(Vec::with_capacity(32 + json.len()));
        bytes.extend_from_slice(&*self.seed);
        bytes.extend_from_slice(&json);
        let enc = XChaCha20Poly1305::new((&*self.key).into());
        let encrypted = enc
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &bytes,
                    aad: self.network.as_bytes(),
                },
            )
            .map_err(|_| IO)?;
        if encrypted.len() + HEADER > FILE_LIMIT as usize {
            return Err("Community vault full".into());
        }
        Ok([MAGIC.as_slice(), &self.salt, &nonce, &encrypted].concat())
    }

    fn chain_aad(&self) -> String {
        format!("ZSOCIAL1/index/v1/{}/{}", self.network, self.me)
    }

    // The MLS state belongs to this social identity and this network. A new
    // purpose-specific AAD and separate file keep the v1 vault unchanged.
    pub(super) fn circle_state(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        let path = self.path.with_extension("circles");
        if !path.try_exists().map_err(|_| IO)? { return Ok(None); }
        let meta = fs::symlink_metadata(&path).map_err(|_| IO)?;
        if !meta.is_file() || meta.len() > FILE_LIMIT || meta.len() < 41 { return Err(INVALID.into()); }
        let bytes = fs::read(path).map_err(|_| IO)?;
        if bytes.len() < 41 || bytes.len() > FILE_LIMIT as usize { return Err(INVALID.into()); }
        let aad = format!("ZMC1/MLS/v1/{}/{}", self.network, self.me);
        let plain = XChaCha20Poly1305::new((&*self.key).into())
            .decrypt(XNonce::from_slice(&bytes[..24]),Payload{msg:&bytes[24..],aad:aad.as_bytes()})
            .map_err(|_| "Cannot authenticate private group state")?;
        Ok(Some(Zeroizing::new(plain)))
    }

    pub(super) fn save_circles(&self, bytes:&[u8]) -> Result<(),String> {
        if bytes.len()+40 > FILE_LIMIT as usize {return Err("Private group storage limit reached".into());}
        let mut nonce=[0u8;24];
        OsRng.fill_bytes(&mut nonce);
        let aad = format!("ZMC1/MLS/v1/{}/{}", self.network, self.me);
        let sealed=XChaCha20Poly1305::new((&*self.key).into())
            .encrypt(XNonce::from_slice(&nonce),Payload{msg:bytes,aad:aad.as_bytes()})
            .map_err(|_| IO)?;
        write_private(&self.path.with_extension("circles"), &[&nonce,&sealed])
    }

    pub fn save_index(&self, index: &chain::Index) -> Result<(), String> {
        let blob = self.sealed_index(index)?;
        write_private(&self.path.with_extension("chain"), &[&blob])
    }

    fn sealed_index(&self, index: &chain::Index) -> Result<Vec<u8>, String> {
        let mut nonce = [0; 24];
        OsRng.fill_bytes(&mut nonce);
        let json = Zeroizing::new(serde_json::to_vec(index).map_err(|_| IO)?);
        if json.len() + 40 > FILE_LIMIT as usize {
            return Err("Community chain index full".into());
        }
        let mut blob = nonce.to_vec();
        blob.extend(
            XChaCha20Poly1305::new((&*self.key).into())
                .encrypt(
                    XNonce::from_slice(&nonce),
                    Payload {
                        msg: &json,
                        aad: self.chain_aad().as_bytes(),
                    },
                )
                .map_err(|_| IO)?,
        );
        Ok(blob)
    }
}

fn write_private(path: &Path, parts: &[&[u8]]) -> Result<(), String> {
    let tmp = path.with_extension(format!("{:032x}.tmp", rand::random::<u128>()));
    let mut f = open_private(&tmp, true)?;
    let result = (|| -> std::io::Result<()> {
        for part in parts {
            f.write_all(part)?;
        }
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
        return Err(IO.into());
    }
    Ok(())
}
