//! Portable data is a separate authenticated community ciphertext inside
//! the wallet archive. A device never imports another device's MLS state.
use super::super::{circles, lock, zid::Growth, App};
use super::*;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use zeroize::Zeroize;

const CONFLICT: &str =
    "Existing community or group files would be overwritten. Use a fresh profile.";
const FAILED: &str = "Check the community password, network and archive.";
const NO_VAULT: &str = "A community identity is required for a complete backup.";
const HISTORY: &str = "group-history";
type R<T> = Result<T, String>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Message {
    id: String,
    author: String,
    epoch: u64,
    body: String,
    reply: String,
}
impl Drop for Message {
    fn drop(&mut self) {
        self.body.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Room {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub device: String,
    pub messages: Vec<Message>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Portable {
    version: u8,
    seed: [u8; 32],
    data: Data,
    chain_enabled: bool,
    reserved: u64,
    growth: Growth,
    rooms: Vec<Room>,
}
impl Drop for Portable {
    fn drop(&mut self) {
        self.seed.zeroize();
    }
}

fn validate_history(rooms: &[Room]) -> R<()> {
    let mut seen = BTreeSet::new();
    if rooms.len() > 1024 {
        return Err(FAILED.into());
    }
    for room in rooms {
        if !zsocial::valid_id(&room.id)
            || !zsocial::valid_id(&room.owner)
            || !zsocial::valid_id(&room.device)
            || room.name.len() > 80
            || room.name.trim().is_empty()
            || room.name.chars().any(char::is_control)
            || !seen.insert((&room.device, &room.id))
            || room.messages.len() > 2000
        {
            return Err(FAILED.into());
        }
        let mut ids = BTreeSet::new();
        for m in &room.messages {
            if !zsocial::valid_id(&m.id)
                || !zsocial::valid_id(&m.author)
                || !ids.insert(&m.id)
                || (!m.reply.is_empty() && !zsocial::valid_id(&m.reply))
                || m.body.is_empty()
                || m.body.len() > 4096
            {
                return Err(FAILED.into());
            }
        }
    }
    Ok(())
}

fn local_only(data: &mut Data) {
    // A backup must not make the new installation contact a restored relay,
    // gateway or Kubo endpoint. Never resume external media downloads.
    let defaults = Data::default();
    data.treasury.clear();
    data.treasury_log.clear();
    data.relays.clear();
    data.cursors.clear();
    data.kubo = defaults.kubo;
    data.gateway = defaults.gateway;
    data.auto_media = false;
    data.managed_ipfs = Some(false);
}

fn private_path(dir: &Path, net: &str) -> R<PathBuf> {
    if !zsocial::valid_network(net) {
        return Err(FAILED.into());
    }
    let path = dir.join("community-v1");
    fs::create_dir_all(&path).map_err(|_| IO)?;
    if !fs::symlink_metadata(&path).map_err(|_| IO)?.is_dir() {
        return Err(IO.into());
    }
    Ok(path.join(format!("{net}.vault")))
}

// Include broken links in all conflict checks.
fn exists(path: &Path) -> R<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(CONFLICT.into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(IO.into()),
    }
}

fn check_password(password: &str) -> R<()> {
    if password.chars().count() < 10 || password.len() > 1024 || password.trim().is_empty() {
        return Err(FAILED.into());
    }
    Ok(())
}

fn seal(key: &[u8; 32], aad: &str, data: &[u8]) -> R<Vec<u8>> {
    if data.len() + 40 > FILE_LIMIT as usize {
        return Err(FAILED.into());
    }
    let mut nonce = [0u8; 24];
    OsRng.try_fill_bytes(&mut nonce).map_err(|_| IO)?;
    let mut bytes = nonce.to_vec();
    bytes.extend(
        XChaCha20Poly1305::new(key.into())
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: data,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| IO)?,
    );
    Ok(bytes)
}

fn unseal(key: &[u8; 32], aad: &str, bytes: &[u8]) -> R<Zeroizing<Vec<u8>>> {
    if bytes.len() < 41 || bytes.len() > FILE_LIMIT as usize {
        return Err(FAILED.into());
    }
    XChaCha20Poly1305::new(key.into())
        .decrypt(
            XNonce::from_slice(&bytes[..24]),
            Payload {
                msg: &bytes[24..],
                aad: aad.as_bytes(),
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| FAILED.into())
}

fn history_aad(v: &Vault) -> String {
    format!("ZecMail/read-only-rooms/v1/{}/{}", v.network, v.me)
}

fn archived(v: &Vault) -> R<Vec<Room>> {
    let path = v.path.with_extension(HISTORY);
    if !exists(&path)? {
        return Ok(Vec::new());
    }
    if fs::metadata(&path).map_err(|_| IO)?.len() > FILE_LIMIT {
        return Err(FAILED.into());
    }
    let blob = fs::read(&path).map_err(|_| IO)?;
    let clear = unseal(&v.key, &history_aad(v), &blob)?;
    let rooms: Vec<Room> = serde_json::from_slice(&clear).map_err(|_| FAILED)?;
    validate_history(&rooms)?;
    Ok(rooms)
}

fn with_source<T>(app: &App, net: &str, password: &str, task: impl FnOnce(&Vault) -> R<T>) -> R<T> {
    check_password(password)?;
    let path = private_path(&app.config_dir, net)?;
    let guard = lock(&app.social.vault);
    if !exists(&path)? {
        return Err(NO_VAULT.into());
    }
    for ext in ["chain", "circles", "lock", HISTORY] {
        exists(&path.with_extension(ext))?;
    }
    if let Some(v) = guard.as_ref() {
        if v.path != path || v.network != net {
            return Err(FAILED.into());
        }
        // Compare a fresh derivation with the open vault, using the
        // established constant-time verification API rather than JS state.
        let candidate = derive(password, &v.salt)?;
        use ring::hmac::{sign, verify, Key, HMAC_SHA256};
        let context = b"ZecMail/community-backup/reauth/v1";
        let tag = sign(&Key::new(HMAC_SHA256, &v.key[..]), context);
        verify(
            &Key::new(HMAC_SHA256, &candidate[..]),
            context,
            tag.as_ref(),
        )
        .map_err(|_| FAILED)?;
        task(v)
    } else {
        let v = Vault::open_inner(&path, net, password, false).map_err(|_| FAILED)?;
        task(&v)
    }
}

pub(crate) fn export(app: &App, net: &str, password: &str) -> R<String> {
    with_source(app, net, password, pack)
}

fn pack(v: &Vault) -> R<String> {
    let mut rooms = archived(v)?;
    rooms.extend(circles::export_history(v)?);
    validate_history(&rooms)?;
    let mut data = v.data.clone();
    local_only(&mut data);
    let packet = Portable {
        version: 1,
        seed: *v.seed,
        data,
        chain_enabled: v.chain.enabled,
        reserved: v.chain.reserved,
        growth: v.chain.growth.clone(),
        rooms,
    };
    let clear = Zeroizing::new(serde_json::to_vec(&packet).map_err(|_| FAILED)?);
    let mut body = v.salt.to_vec();
    body.extend(seal(
        &v.key,
        &format!("ZecMail/community-transfer/v1/{}", v.network),
        &clear,
    )?);
    Ok(B64.encode(body))
}

pub(crate) fn read_history(app: &App, net: &str, password: &str) -> R<Vec<Room>> {
    with_source(app, net, password, |v| {
        let mut rooms = archived(v)?;
        // The read-only viewer receives text, never attachment capabilities,
        // executable formatting, outbound packets, or MLS credentials.
        for message in rooms.iter_mut().flat_map(|r| &mut r.messages) {
            let raw = message.body.as_str();
            let text = raw.strip_prefix("ZATT1\n").map_or(raw, |rest| {
                rest.split_once('\n').map_or("", |(_, body)| body)
            });
            let text = text
                .strip_prefix("ZMD1\n")
                .or_else(|| text.strip_prefix("ZPL1\n"))
                .unwrap_or(text);
            let safe = text
                .chars()
                .filter(|c| !c.is_control() || matches!(*c, '\n' | '\t'))
                .collect();
            message.body.zeroize();
            message.body = safe;
        }
        Ok(rooms)
    })
}

// Guard held until the wallet and every encrypted sidecar have been
// published. Paths come exclusively from this installation.
pub(crate) struct Destination {
    path: PathBuf,
    net: String,
    guard: File,
}
impl Destination {
    pub(crate) fn new(dir: &Path, net: &str) -> R<Self> {
        let path = private_path(dir, net)?;
        let lock_path = path.with_extension("lock");
        exists(&lock_path)?;
        let guard = open_private(&lock_path, false)?;
        fs2::FileExt::try_lock_exclusive(&guard).map_err(|_| CONFLICT)?;
        let target = Self {
            path,
            net: net.into(),
            guard,
        };
        target.empty()?;
        Ok(target)
    }
    fn empty(&self) -> R<()> {
        for ext in ["vault", "chain", "circles", HISTORY] {
            if exists(&self.path.with_extension(ext))? {
                return Err(CONFLICT.into());
            }
        }
        Ok(())
    }
    pub(crate) fn prepare(&self, packet: &str, password: &str) -> R<Vec<(PathBuf, Vec<u8>)>> {
        check_password(password)?;
        self.empty()?;
        let blob = B64.decode(packet).map_err(|_| FAILED)?;
        if blob.len() < 57 || blob.len() > FILE_LIMIT as usize + 16 {
            return Err(FAILED.into());
        }
        let salt: [u8; 16] = blob[..16].try_into().map_err(|_| FAILED)?;
        let key = derive(password, &salt)?;
        let plain = unseal(
            &key,
            &format!("ZecMail/community-transfer/v1/{}", self.net),
            &blob[16..],
        )?;
        let mut p: Portable = serde_json::from_slice(&plain).map_err(|_| FAILED)?;
        if p.version != 1
            || p.data.events.len() > zsocial::MAX_EVENTS
            || p.data
                .events
                .iter()
                .any(|e| e.verify(&self.net, zsocial::now().max(e.created)).is_err())
        {
            return Err(FAILED.into());
        }
        validate_history(&p.rooms)?;
        local_only(&mut p.data);
        let mut chain = chain::Index::default();
        chain.enabled = p.chain_enabled;
        chain.reserved = p.reserved;
        chain.growth = std::mem::take(&mut p.growth);
        let mut salt = [0u8; 16];
        OsRng.try_fill_bytes(&mut salt).map_err(|_| IO)?;
        let v = Vault {
            path: self.path.clone(),
            _lock: self.guard.try_clone().map_err(|_| IO)?,
            salt,
            key: derive(password, &salt)?,
            seed: Zeroizing::new(p.seed),
            me: zsocial::author(&p.seed).map_err(|_| FAILED)?,
            network: self.net.clone(),
            data: std::mem::take(&mut p.data),
            chain,
            quote: None,
            generation: rand::random(),
            z_quote: None,
            z_split: None,
            atomic_enabled: false,
            z_last: None,
        };
        let mut files = vec![
            (v.path.clone(), v.sealed_identity(&v.data)?),
            (v.path.with_extension("chain"), v.sealed_index(&v.chain)?),
        ];
        if !p.rooms.is_empty() {
            let history = Zeroizing::new(serde_json::to_vec(&p.rooms).map_err(|_| FAILED)?);
            files.push((
                v.path.with_extension(HISTORY),
                seal(&v.key, &history_aad(&v), &history)?,
            ));
        }
        self.empty()?;
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zecnero_wallet::{Network, RpcConfig, SeedPhrase, Wallet, WalletError};

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn migration_v2_mainnet_community_history_rejoin_no_live_mls_or_implicit_trust() {
        // Only generated fixtures. No sync worker, transport, signing of a
        // transaction, public node or external file provider is started.
        let temp = Temp(
            std::env::temp_dir().join(format!("zecmail-transfer-{:032x}", rand::random::<u128>())),
        );
        fs::create_dir(&temp.0).unwrap();
        let old = temp.0.join("old");
        let new = temp.0.join("new");
        let source = App::with_wallet_dir(old.clone(), Some(old.join("wallets")));
        let target = App::with_wallet_dir(new.clone(), Some(new.join("wallets")));
        let net = "mainnet";
        let password = "temporary community passphrase";
        let wallet_pass = "fixture wallet password";
        assert!(export(&source, net, password).is_err());
        let path = private_path(&old, net).unwrap();
        assert!(!path.exists());
        let mut v = Vault::open(&path, net, password).unwrap();
        let me = v.me.clone();
        v.data.saved.insert("ac".repeat(32));
        v.data.treasury = "do-not-trust".into();
        v.data.relays.push("https://offline.invalid".into());
        v.data.auto_media = true;
        v.chain.reserved = 41;
        v.chain.growth = serde_json::from_value(serde_json::json!({
            "seconds": 3601, "day": 19750, "today": 301, "payments": {}
        })).unwrap();
        v.save(&v.data).unwrap();
        v.save_index(&v.chain).unwrap();
        let room = circles::run_authorized(
            &v,
            net,
            true,
            circles::Action::Create {
                name: "synthetic group".into(),
                about: String::new(),
                avatar: String::new(),
                invite_all: false,
                approved: true,
            },
            || true,
        )
        .unwrap();
        let device = room["me"].as_str().unwrap();
        let group = room["groups"][0]["id"].as_str().unwrap();
        let marker = "f".repeat(64);
        circles::run_authorized(
            &v,
            net,
            true,
            circles::Action::Send {
                group: group.into(),
                body: format!("ZATT1\n{marker}\nZMD1\narchived text"),
                reply: String::new(),
            },
            || true,
        )
        .unwrap();
        let active_blob = fs::read(path.with_extension("circles")).unwrap();
        *lock(&source.social.vault) = Some(v);
        assert!(export(&source, net, "incorrect source password").is_err());
        let packet = export(&source, net, password).unwrap();
        assert_eq!(
            fs::read(path.with_extension("circles")).unwrap(),
            active_blob
        );
        assert!(!packet.contains(&me) && !packet.contains("archived text"));
        lock(&source.social.vault).take();
        assert!(export(&source, net, "incorrect source password").is_err());
        let wallet_path = old.join("fixture.wallet");
        let rpc = || RpcConfig::custom("http://127.0.0.1:1").unwrap();
        let mut wallet = Wallet::restore_without_sync(
            &wallet_path,
            wallet_pass,
            SeedPhrase::generate().phrase(),
            Network::Mainnet,
            rpc(),
            Some(1),
        )
        .unwrap();
        wallet.set_auto_sync(false);
        let backup = temp.0.join("complete.zmb");
        wallet
            .write_migration(&backup, wallet_pass, "", &packet)
            .unwrap();
        let bytes = fs::read(&backup).unwrap();
        let dest = Destination::new(&new, net).unwrap();
        assert!(Destination::new(&new, net).is_err());
        assert!(dest
            .prepare(&packet, "incorrect destination password")
            .is_err());
        assert!(Destination::new(&new, "testnet")
            .unwrap()
            .prepare(&packet, password)
            .is_err());
        let mut damaged = B64.decode(&packet).unwrap();
        *damaged.last_mut().unwrap() ^= 1;
        assert!(dest.prepare(&B64.encode(&damaged), password).is_err());
        assert!(!dest.path.exists());
        let orphan = dest.path.with_extension("circles");
        fs::write(&orphan, b"existing group").unwrap();
        assert!(dest.prepare(&packet, password).is_err());
        assert_eq!(fs::read(&orphan).unwrap(), b"existing group");
        fs::remove_file(&orphan).unwrap();
        let mut restored = Wallet::restore_migration(
            &new.join("fixture.wallet"),
            wallet_pass,
            Network::Mainnet,
            rpc(),
            &bytes,
            "",
            |raw| dest.prepare(raw, password).map_err(WalletError::Refused),
        )
        .unwrap();
        restored.set_auto_sync(false);
        assert!(!restored.mail_hpke_enabled());
        let target_path = dest.path.clone();
        drop(dest);
        assert!(Destination::new(&new, net).is_err());
        assert!(!orphan.exists());
        let archived_blob = fs::read(target_path.with_extension(HISTORY)).unwrap();
        assert!(!String::from_utf8_lossy(&archived_blob).contains("archived text"));
        let history = read_history(&target, net, password).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].messages[0].body, "archived text");
        assert!(!serde_json::to_string(&history).unwrap().contains(&marker));
        assert!(!orphan.exists());
        let v = Vault::open(&target_path, net, password).unwrap();
        assert_eq!(v.me, me);
        assert_eq!(v.chain.reserved, 41);
        let growth = serde_json::to_value(&v.chain.growth).unwrap();
        assert_eq!(growth["seconds"], 3601);
        assert_eq!(growth["today"], 301);
        assert_eq!(growth["day"], 19750);
        assert!(v.data.saved.contains(&"ac".repeat(32)));
        assert!(v.data.treasury.is_empty() && !v.data.auto_media && v.data.relays.is_empty());
        assert!(v.chain.entries.is_empty() && !v.atomic_enabled);
        let fresh = circles::run_authorized(&v, net, true, circles::Action::List, || true).unwrap();
        assert_ne!(fresh["me"].as_str().unwrap(), device);
        assert!(fresh["groups"].as_array().unwrap().is_empty());
        assert!(circles::run_authorized(
            &v,
            net,
            true,
            circles::Action::Send {
                group: group.into(),
                body: "cannot send".into(),
                reply: String::new(),
            },
            || true
        )
        .is_err());
        assert!(pack(&v).is_ok());
        assert_eq!(archived(&v).unwrap().len(), 1);
    }
}
