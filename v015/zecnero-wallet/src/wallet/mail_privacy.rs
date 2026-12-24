//! Local visibility and authenticated mail. These routines never access RPC.
//! For V2, the sender pins a recipient Ed25519 fingerprint and verifies the
//! signed X25519 capability. SHA-256 of the serialized EncryptionPayload is
//! included in the signed message and in the HPKE associated data. The outer
//! frame ID is also covered. The suite is RFC 9180 Base using DHKEM(X25519,
//! HKDF-SHA256), HKDF-SHA256 and ChaCha20Poly1305. Sender authentication is
//! provided by the enclosed domain-separated Ed25519 signature.
//!
//! Each envelope uses a fresh encapsulation. A restored recipient vault can
//! decrypt old mail (RFC 9180 §9.7.4). A forward-secure protocol needs a
//! separate negotiated version, device-bound one-time prekeys, transactional
//! ratchet persistence, bounded skipped keys, and erasure across backups.
//! No forward-secrecy status is emitted here. The contacts file is local;
//! each device must import a verified capability before sending HPKE mail.
use super::{now, MailContactRecord, Wallet};
use crate::{
    error::{Result, WalletError},
    mail_crypto::{self, SealedMail},
    mail_identity::IdentityCard,
    mail_keys::{self, EncryptionCard},
    mail_message::{verify_mail, SignedMail},
    orchard_pool::{decode_unified, encode_orchard_only},
    storage, Network,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ring::digest::{digest, SHA256};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};
use zeroize::{Zeroize, Zeroizing};

const MAX_BLOCKS: usize = 2048;
const MAX_INTERVALS: usize = 8192;
const MAX_NOTE_BYTES: usize = 512;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BlockedSender {
    pub target: String,
    pub blocked_at: u64,
    pub note: String,
    #[serde(default)]
    after_height: u32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InboxFilter {
    #[serde(skip)]
    cache_tag: Option<ring::hmac::Tag>,
    active: BTreeMap<String, BlockedSender>,
    // When the user opts out of restoring mail received during a block,
    // suppress these inclusive chain intervals even if the vault was locked
    // or the inbox had not yet read those messages at the time of unblocking.
    hidden: BTreeMap<String, Vec<(u32, u32)>>,
}

fn refused(reason: &str) -> WalletError {
    WalletError::Refused(reason.into())
}

impl InboxFilter {
    /// The GUI probes the inbox every few seconds. Bind the cached rules to
    /// both the unlocked wallet and exact file content, so an unchanged file
    /// doesn't require another Argon2 run. Drop private notes from this cache.
    pub fn refresh(&mut self, wallet: &Wallet) -> Result<()> {
        self.load(wallet, false)
    }

    fn load(&mut self, wallet: &Wallet, keep_notes: bool) -> Result<()> {
        use ring::hmac;
        use std::io::Read;
        let path = wallet.mail_blocklist_path();
        let invalid = || refused("Cannot unlock the local blocklist. Inbox display paused.");
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && self.cache_tag.is_none() => {
                return Ok(())
            }
            Err(_) => return Err(invalid()),
        };
        const LIMIT: u64 = 16 * 1024 * 1024;
        let mut bytes = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(invalid());
        }
        let key = wallet.mail_filter_key()?;
        let mac = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
        if self
            .cache_tag
            .as_ref()
            .is_some_and(|tag| hmac::verify(&mac, &bytes, tag.as_ref()).is_ok())
        {
            return Ok(());
        }
        let (network, _, data, _) =
            storage::decrypt_bytes(&bytes, &key, storage::FORMAT, true).map_err(|_| invalid())?;
        if network != wallet.network() {
            return Err(refused("Mail blocklist network mismatch"));
        }
        let mut filter: Self = serde_json::from_slice(&data)
            .map_err(|_| refused("Invalid local blocklist. Inbox display paused."))?;
        if !keep_notes {
            for row in filter.active.values_mut() {
                row.note.zeroize();
            }
            filter.cache_tag = Some(hmac::sign(&mac, &bytes));
        }
        *self = filter;
        Ok(())
    }

    fn matches(&self, target: &str, height: u32) -> bool {
        self.active.contains_key(target)
            || self.hidden.get(target).is_some_and(|intervals| {
                intervals
                    .iter()
                    .any(|&(lo, hi)| lo <= height && height <= hi)
            })
    }
    pub fn hides(&self, sender: &IdentityCard, fingerprint: &str, height: u32) -> bool {
        self.matches(fingerprint, height)
            || self.matches(&sender.payload.public_key, height)
            || self.matches(&sender.payload.reply_address.to_ascii_lowercase(), height)
    }

    fn unblock(&mut self, target: &str, restore: bool, height: u32) -> Result<()> {
        let row = self
            .active
            .remove(target)
            .ok_or_else(|| refused("Sender is not currently blocked"))?;
        if !restore {
            if height < row.after_height {
                return Err(refused(
                    "Sync the wallet before hiding the blocked interval",
                ));
            }
            if height > row.after_height {
                let ranges = self.hidden.entry(row.target).or_default();
                ranges.push((row.after_height + 1, height));
                ranges.sort_unstable();
                let mut merged: Vec<(u32, u32)> = Vec::new();
                for &(lo, hi) in ranges.iter() {
                    if let Some(last) = merged.last_mut() {
                        if lo <= last.1.saturating_add(1) {
                            last.1 = last.1.max(hi);
                            continue;
                        }
                    }
                    merged.push((lo, hi));
                }
                *ranges = merged;
            }
        }
        Ok(())
    }
}

impl Wallet {
    fn mail_blocklist_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_os_string();
        name.push(".zecmail-blocklist");
        PathBuf::from(name)
    }

    fn mail_filter_key(&self) -> Result<Zeroizing<String>> {
        self.require_spend("Mail filtering requires an unlocked wallet")?;
        let key = self.mail_derive_key("mail-blocklist-storage-v1")?;
        Ok(Zeroizing::new(hex::encode(&key[..])))
    }

    fn mail_target(&self, target: &str) -> Result<String> {
        let target = target.trim();
        if target.len() == 64 && target.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(target.to_ascii_lowercase());
        }
        if target.len() <= 1024 {
            if let Some(receivers) = decode_unified(self.network(), target)? {
                if let Some(address) = receivers.orchard {
                    return Ok(encode_orchard_only(self.network(), &address).to_ascii_lowercase());
                }
            }
        }
        Err(refused(
            "Enter a full identity fingerprint, public key or compatible Orchard address",
        ))
    }

    /// Legacy signed cards can carry a valid Orchard receiver in different
    /// equivalent unified encodings. Compare the receiver, not the spelling.
    pub fn mail_hidden(
        &self,
        filter: &InboxFilter,
        sender: &IdentityCard,
        fingerprint: &str,
        height: u32,
    ) -> bool {
        if filter.active.is_empty() && filter.hidden.is_empty() {
            return false;
        }
        filter.hides(sender, fingerprint, height)
            || self
                .mail_target(&sender.payload.reply_address)
                .is_ok_and(|target| filter.matches(&target, height))
    }

    fn mail_scan_height(&self) -> u32 {
        self.data
            .sapling
            .as_ref()
            .and_then(|s| s.tip.as_ref())
            .map_or(0, |tip| tip.height)
    }

    pub fn mail_filter(&self) -> Result<InboxFilter> {
        let mut filter = InboxFilter::default();
        filter.load(self, true)?;
        Ok(filter)
    }

    fn save_mail_filter(&self, filter: &InboxFilter) -> Result<()> {
        if filter.active.len() > MAX_BLOCKS
            || filter.hidden.values().map(Vec::len).sum::<usize>() > MAX_INTERVALS
        {
            return Err(refused("Mail blocklist storage limit reached"));
        }
        let encoded = Zeroizing::new(
            serde_json::to_vec(filter).map_err(|_| refused("Mail blocklist encoding failed"))?,
        );
        let key = self.mail_filter_key()?;
        storage::write_encrypted(&self.mail_blocklist_path(), self.network(), &key, &encoded)
    }

    pub fn mail_blocklist(&self) -> Result<Vec<BlockedSender>> {
        let mut result: Vec<_> = self.mail_filter()?.active.into_values().collect();
        result.sort_by_key(|row| std::cmp::Reverse(row.blocked_at));
        Ok(result)
    }

    pub fn mail_block(&self, target: &str, note: &str) -> Result<()> {
        if note.len() > MAX_NOTE_BYTES || note.chars().any(|c| c.is_control() && c != '\n') {
            return Err(refused("Invalid private note (512 UTF-8 bytes maximum)"));
        }
        let target = self.mail_target(target)?;
        let mut filter = self.mail_filter()?;
        let row = filter
            .active
            .entry(target.clone())
            .or_insert_with(|| BlockedSender {
                target,
                blocked_at: now(),
                note: String::new(),
                after_height: self.mail_scan_height(),
            });
        row.note = note.trim().to_owned();
        self.save_mail_filter(&filter)
    }

    pub fn mail_unblock(&self, target: &str, restore: bool) -> Result<()> {
        let mut filter = self.mail_filter()?;
        filter.unblock(&self.mail_target(target)?, restore, self.mail_scan_height())?;
        self.save_mail_filter(&filter)
    }
}

// The existing text-framing layer remains ZMAIL1. Its payload is either v1
// SignedMail JSON or "HPKE2." + unpadded base64url(encapped_key || ciphertext).
pub const HPKE_PREFIX: &str = "HPKE2.";
pub const HPKE_WIRE_LIMIT: usize = HPKE_PREFIX.len() + ((32 + 4096 + 16) * 4 + 2) / 3;
const DOMAIN: &[u8] = b"ZecMail/Masquerade/HPKE2\0";

// The authenticated binding includes the recipient's signed identity, network,
// exact reply address and independent X25519 key. Do not depend on JSON whitespace.
pub(super) fn binding_id(card: &EncryptionCard) -> Result<String> {
    let bytes =
        serde_json::to_vec(&card.payload).map_err(|_| refused("Cannot encode HPKE binding"))?;
    Ok(hex::encode(digest(&SHA256, &bytes)))
}

fn context(id: &str, binding: &str) -> Vec<u8> {
    [DOMAIN, id.as_bytes(), binding.as_bytes()].concat()
}

pub struct MailDelivery {
    pub message: SignedMail,
    pub wire: String,
    /// Identity pinned by the exact encryption card used to seal this message.
    pub hpke_fingerprint: Option<String>,
    mainnet_consent: Option<Arc<()>>,
}

impl MailDelivery {
    pub(super) fn new(message: SignedMail, card: Option<&EncryptionCard>) -> Result<Self> {
        let json = Zeroizing::new(
            serde_json::to_vec(&message).map_err(|_| refused("Signed mail encoding failed"))?,
        );
        if json.len() > 4096 {
            return Err(refused(
                "The encoded signed message exceeds 4096 bytes. Shorten the message.",
            ));
        }
        let wire = match card {
            None => {
                if message.payload.version != 1 {
                    return Err(refused("HPKE contact binding required"));
                }
                String::from_utf8(json.to_vec()).map_err(|_| refused("Invalid signed mail"))?
            }
            Some(card) => {
                let pk = mail_keys::verify_binding(card).map_err(WalletError::Refused)?;
                let binding = binding_id(card)?;
                if message.payload.version != 2
                    || message.payload.hpke_recipient.as_deref() != Some(binding.as_str())
                    || message.payload.recipient != card.payload.identity.payload.reply_address
                {
                    return Err(refused("HPKE recipient mismatch"));
                }
                let sealed =
                    mail_crypto::encrypt(&pk, &json, &context(&message.payload.id, &binding))
                        .map_err(WalletError::Refused)?;
                let bytes = [&sealed.encapped_key[..], sealed.ciphertext.as_slice()].concat();
                format!("{HPKE_PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
            }
        };
        let hpke_fingerprint = card
            .map(|c| crate::mail_identity::verify_card(&c.payload.identity))
            .transpose()
            .map_err(WalletError::Refused)?;
        Ok(Self {
            message,
            wire,
            hpke_fingerprint,
            mainnet_consent: None,
        })
    }

    pub(super) fn prepare(
        w: &Wallet,
        message: SignedMail,
        card: Option<&EncryptionCard>,
    ) -> Result<Self> {
        let mut delivery = Self::new(message, card)?;
        if card.is_some() {
            delivery.mainnet_consent = w.mail_hpke_mainnet.clone();
        }
        Ok(delivery)
    }

    // Sender archives the signed plaintext in the encrypted local outbox.
    // Keep the exact wire and message together in Rust until confirmation.
    pub fn verify_preview(&self, w: &Wallet, recipient: &str, wire: &str) -> Result<()> {
        verify_mail(&self.message).map_err(WalletError::Refused)?;
        w.mail_validate_contact(&self.message.payload.sender)?;
        if self.message.payload.version == 2 {
            w.mail_check_consent(&self.mainnet_consent)?;
        }
        let pin = w.mail_recipient_capability(recipient)?;
        let p = &self.message.payload;
        if wire != self.wire
            || recipient != p.recipient
            || pin.is_some() != wire.starts_with(HPKE_PREFIX)
            || pin.as_ref().map(binding_id).transpose()? != p.hpke_recipient
        {
            return Err(refused(
                "Recipient or encryption changed. Preview the message again.",
            ));
        }
        Ok(())
    }
}

pub struct MailSession {
    secret: Zeroizing<[u8; 32]>,
    card: EncryptionCard,
    binding: String,
    mainnet_consent: Option<Arc<()>>,
}

impl MailSession {
    pub fn public_card(&self) -> &EncryptionCard {
        &self.card
    }

    fn decrypt(&self, id: &str, wire: &str) -> Result<SignedMail> {
        if wire.len() > HPKE_WIRE_LIMIT {
            return Err(refused("Oversized HPKE envelope"));
        }
        let encoded = wire
            .strip_prefix(HPKE_PREFIX)
            .ok_or_else(|| refused("Missing HPKE envelope"))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| refused("Malformed HPKE envelope"))?;
        if bytes.len() <= 48 {
            return Err(refused("Truncated HPKE envelope"));
        }
        let sealed = SealedMail {
            encapped_key: bytes[..32]
                .try_into()
                .map_err(|_| refused("Invalid HPKE encapsulation"))?,
            ciphertext: bytes[32..].to_vec(),
        };
        let clear = mail_crypto::decrypt(&self.secret, &sealed, &context(id, &self.binding))
            .map_err(WalletError::Refused)?;
        let mail: SignedMail =
            serde_json::from_slice(&clear).map_err(|_| refused("Invalid HPKE message"))?;
        if mail.payload.version != 2
            || mail.payload.hpke_recipient.as_deref() != Some(self.binding.as_str())
            || mail.payload.recipient != self.card.payload.identity.payload.reply_address
        {
            return Err(refused("Invalid HPKE signed recipient"));
        }
        Ok(mail)
    }
}

impl Wallet {
    pub fn mail_hpke_enabled(&self) -> bool {
        self.network() != Network::Mainnet || self.mail_hpke_mainnet.is_some()
    }

    /// A fresh token on every activation prevents an old session or preview
    /// from becoming usable again when re-enabled or on a different wallet.
    pub fn mail_set_hpke_mainnet(&mut self, enabled: bool, acknowledged: bool) -> Result<()> {
        self.require_spend("Mail encryption requires an unlocked wallet")?;
        if self.network() != Network::Mainnet {
            return Err(refused("This HPKE setting is only for Mainnet."));
        }
        if enabled && !acknowledged {
            return Err(refused("Mainnet HPKE requires explicit approval."));
        }
        if enabled != self.mail_hpke_enabled() {
            self.mail_hpke_mainnet = enabled.then(|| Arc::new(()));
            // Never preserve a pending mail payment across a policy change.
            self.previews.retain(|_, state| {
                !state
                    .preview
                    .recipients
                    .iter()
                    .any(|p| p.memo.as_deref().is_some_and(|m| m.starts_with("ZMAIL1:")))
            });
        }
        Ok(())
    }

    pub(super) fn mail_hpke_guard(&self) -> Result<()> {
        if !self.mail_hpke_enabled() {
            return Err(refused(
                "Enable HPKE for this Mainnet wallet session first.",
            ));
        }
        Ok(())
    }

    fn mail_check_consent(&self, token: &Option<Arc<()>>) -> Result<()> {
        self.mail_hpke_guard()?;
        match (&self.mail_hpke_mainnet, token) {
            (None, None) => Ok(()),
            (Some(active), Some(given)) if Arc::ptr_eq(active, given) => Ok(()),
            _ => Err(refused(
                "HPKE wallet session changed. Unlock or preview again.",
            )),
        }
    }

    /// Raw memo callers must respect the same Mainnet policy, even before
    /// syncing or selecting notes. Canonical ZMAIL1 output always has a
    /// single part 00 starting with the entire HPKE marker or signed JSON.
    pub(super) fn mail_check_mainnet_frames(&self, to: &str, memos: &[String]) -> Result<()> {
        if self.network() != Network::Mainnet {
            return Ok(());
        }
        let mut first = memos.iter().filter_map(|memo| {
            let mut fields = memo.splitn(5, ':');
            if fields.next()? != "ZMAIL1" || fields.next()?.len() != 32 || fields.next()? != "00" {
                return None;
            }
            fields.nth(1)
        });
        let payload = first
            .next()
            .ok_or_else(|| refused("Invalid initial mail fragment"))?;
        let hpke = payload.starts_with(HPKE_PREFIX);
        if first.next().is_some() || (!hpke && !payload.starts_with('{')) {
            return Err(refused("Invalid initial mail fragment"));
        }
        if hpke {
            self.mail_hpke_guard()?;
        }
        if hpke
            != self
                .mail_recipient_capability(&self.mail_target(to)?)?
                .is_some()
        {
            return Err(refused(
                "Recipient or encryption changed. Preview the message again.",
            ));
        }
        Ok(())
    }

    pub fn mail_hpke_open(&self, password: &str, create: bool) -> Result<MailSession> {
        self.mail_hpke_guard()?;
        mail_keys::validate_password(password).map_err(WalletError::Refused)?;
        if create {
            self.mail_v2_create(password)?;
        }
        let identity = self
            .mail_identity_get()?
            .ok_or_else(|| refused("Create your ZecMail identity first"))?;
        let secret = mail_keys::load_secret(
            &self.mail_v2_vault_path(),
            self.network(),
            password,
            &self.mail_v2_owner(&identity)?,
        )
        .map_err(WalletError::Refused)?;
        let signer = self.mail_derive_key("identity-signing")?;
        let card = mail_keys::create_binding(&signer, identity, &mail_crypto::public_key(&secret))
            .map_err(WalletError::Refused)?;
        let binding = binding_id(&card)?;
        Ok(MailSession {
            secret,
            card,
            binding,
            mainnet_consent: self.mail_hpke_mainnet.clone(),
        })
    }

    pub(super) fn mail_verify_capability(&self, card: &EncryptionCard) -> Result<()> {
        // Existing pins must remain readable while disabled. Otherwise a
        // caller could confuse a disabled capability with a legacy contact.
        mail_keys::verify_binding(card).map_err(WalletError::Refused)?;
        let address = &card.payload.identity.payload.reply_address;
        self.mail_validate_contact(&card.payload.identity)?;
        if self.mail_target(address)? != *address {
            return Err(refused("Noncanonical HPKE reply address"));
        }
        Ok(())
    }

    pub fn mail_inspect_record(&self, json: &str) -> Result<MailContactRecord> {
        self.require_spend("Mail contact inspection needs a wallet")?;
        if json.len() > 8192 {
            return Err(refused("Identity card is too large"));
        }
        if let Ok(bound) = serde_json::from_str::<EncryptionCard>(json) {
            self.mail_hpke_guard()?;
            self.mail_verify_capability(&bound)?;
            return Ok(MailContactRecord {
                card: bound.payload.identity.clone(),
                encryption: Some(bound),
                fingerprint_checked: false,
            });
        }
        let card: IdentityCard =
            serde_json::from_str(json).map_err(|_| refused("Invalid identity card JSON"))?;
        self.mail_validate_contact(&card)?;
        Ok(MailContactRecord {
            card,
            fingerprint_checked: false,
            encryption: None,
        })
    }

    pub(super) fn mail_recipient_capability(
        &self,
        recipient: &str,
    ) -> Result<Option<EncryptionCard>> {
        let mut matched = None;
        for record in self.mail_contacts_records()? {
            if record
                .card
                .payload
                .reply_address
                .eq_ignore_ascii_case(recipient)
            {
                if let Some(card) = record.encryption {
                    self.mail_hpke_guard()?;
                    if matched.replace(card).is_some() {
                        return Err(refused("Conflicting HPKE recipient bindings"));
                    }
                }
            }
        }
        Ok(matched)
    }

    pub fn mail_open_delivery(
        &self,
        session: Option<&MailSession>,
        id: &str,
        address: &str,
        wire: &str,
    ) -> Result<(SignedMail, String)> {
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(refused("Invalid mail ID"));
        }
        let mail = if wire.starts_with(HPKE_PREFIX) {
            self.mail_hpke_guard()?;
            let session = session.ok_or_else(|| refused("Unlock the independent HPKE vault"))?;
            self.mail_check_consent(&session.mainnet_consent)?;
            self.mail_validate_contact(&session.card.payload.identity)?;
            session.decrypt(id, wire)?
        } else {
            if wire.len() > 4096 {
                return Err(refused("Invalid signed message size"));
            }
            let mail: SignedMail =
                serde_json::from_str(wire).map_err(|_| refused("Invalid signed message"))?;
            if mail.payload.version != 1 {
                return Err(refused("Unencrypted HPKE message rejected"));
            }
            mail
        };
        if mail.payload.id != id || mail.payload.recipient != address {
            return Err(refused("Wrong mail recipient or message ID"));
        }
        let fingerprint = verify_mail(&mail).map_err(WalletError::Refused)?;
        self.mail_validate_contact(&mail.payload.sender)?;
        Ok((mail, fingerprint))
    }
}

#[cfg(test)]
#[path = "mail_prekey_tests.rs"]
mod prekey_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RpcConfig;
    use std::fs;
    use tempfile::TempDir;

    const PASS: &str = "fixture-only HPKE password";
    pub(super) const WALLET: &str = "local fixture passphrase";

    pub(super) fn create(temp: &TempDir, name: &str, net: Network) -> Wallet {
        let mut w = Wallet::restore_without_sync(
            &temp.path().join(name),
            WALLET,
            crate::SeedPhrase::generate().phrase(),
            net,
            RpcConfig::custom("http://127.0.0.1:1").unwrap(),
            Some(1),
        )
        .unwrap();
        w.set_auto_sync(false);
        w.mail_identity_create(name).unwrap();
        w
    }

    #[test]
    fn local_blocklist_encrypted_reopened_bounded_and_fail_closed() {
        let temp = tempfile::tempdir().unwrap();
        let w = create(&temp, "alice", Network::Mainnet);
        let sender = w.mail_identity_get().unwrap().unwrap();
        let fingerprint = w.mail_validate_contact(&sender).unwrap();
        assert!(w.mail_blocklist().unwrap().is_empty());
        assert!(w.mail_block("alice", "x").is_err());
        assert!(w.mail_block(&fingerprint, &"界".repeat(171)).is_err());
        assert!(w.mail_block(&fingerprint, "bad\0note").is_err());
        assert!(!w.mail_blocklist_path().exists());
        w.mail_block(&fingerprint.to_uppercase(), "local note")
            .unwrap();
        let old = w.mail_blocklist().unwrap().pop().unwrap().blocked_at;
        w.mail_block(&fingerprint, "仅保存在此设备").unwrap();
        let path = w.mail_blocklist_path();
        let data = fs::read_to_string(&path).unwrap();
        assert!(!data.contains(&fingerprint) && !data.contains("仅保存在此设备"));
        drop(w);
        let w = Wallet::open(&temp.path().join("alice"), WALLET).unwrap();
        let items = w.mail_blocklist().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].note, "仅保存在此设备");
        assert_eq!(items[0].blocked_at, old);
        let filter = w.mail_filter().unwrap();
        assert!(filter.hides(&sender, &fingerprint, 1));
        assert!(filter.hides(&sender, &fingerprint, u32::MAX));
        let mut cached = InboxFilter::default();
        cached.refresh(&w).unwrap();
        cached.refresh(&w).unwrap();
        assert!(cached.active[&fingerprint].note.is_empty());
        assert!(cached.hides(&sender, &fingerprint, 1));
        w.mail_unblock(&fingerprint, true).unwrap();
        cached.refresh(&w).unwrap();
        assert!(!cached.hides(&sender, &fingerprint, 1));
        assert!(!w.mail_filter().unwrap().hides(&sender, &fingerprint, 20));
        w.mail_block(&sender.payload.public_key, "").unwrap();
        assert!(w.mail_filter().unwrap().hides(&sender, &fingerprint, 20));
        fs::write(&path, b"truncated").unwrap();
        assert!(cached.refresh(&w).is_err());
        assert!(w.mail_filter().is_err());
        assert!(w.mail_block(&fingerprint, "replacement").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"truncated");
    }

    #[test]
    fn preserve_only_opted_out_intervals_when_unblocking() {
        let mut filter = InboxFilter::default();
        let target = "aa".repeat(32);
        let row = |after_height| BlockedSender {
            target: target.clone(),
            blocked_at: 1,
            note: String::new(),
            after_height,
        };
        filter.active.insert(target.clone(), row(10));
        filter.unblock(&target, false, 20).unwrap();
        filter.active.insert(target.clone(), row(20));
        filter.unblock(&target, false, 25).unwrap();
        filter.active.insert(target.clone(), row(28));
        filter.unblock(&target, true, 34).unwrap();
        let data = serde_json::to_vec(&filter).unwrap();
        let filter: InboxFilter = serde_json::from_slice(&data).unwrap();
        assert_eq!(filter.hidden[&target], vec![(11, 25)]);
        for height in 1..=40 {
            assert_eq!(filter.matches(&target, height), (11..=25).contains(&height));
            assert!(!filter.matches("other", height));
        }
    }

    #[test]
    fn signed_upgrade_requires_matching_fingerprint_and_prevents_downgrade() {
        let temp = tempfile::tempdir().unwrap();
        let a = create(&temp, "alice", Network::Testnet);
        let b = create(&temp, "bob", Network::Testnet);
        let identity = b.mail_identity_get().unwrap().unwrap();
        let fp = b.mail_validate_contact(&identity).unwrap();
        let original = serde_json::to_string(&identity).unwrap();
        let old = a.mail_contact_import(&original, "").unwrap();
        assert!(old.encryption.is_none());
        let id = "99".repeat(16);
        let plain = a.mail_prepare_delivery("bob", &id, "A", "legacy").unwrap();
        assert!(a
            .mail_prepare_delivery("bob", &id, "A", "ZATT1\nprivate")
            .is_err());
        assert!(!plain.wire.contains("hpke_recipient"));
        assert!(plain
            .verify_preview(&a, &identity.payload.reply_address, &plain.wire)
            .is_ok());
        assert!(b.mail_hpke_open(WALLET, true).is_err());
        let session = b.mail_hpke_open(PASS, true).unwrap();
        let card = serde_json::to_string(session.public_card()).unwrap();
        assert!(a.mail_contact_import(&card, "").is_err());
        assert!(a.mail_contact_import(&card, &"00".repeat(32)).is_err());
        let mut modified = session.public_card().clone();
        modified.payload.encryption_key = "a1".repeat(32);
        assert!(a
            .mail_inspect_record(&serde_json::to_string(&modified).unwrap())
            .is_err());
        let accepted = a.mail_contact_import(&card, &fp).unwrap();
        assert!(accepted.fingerprint_checked && accepted.encryption.is_some());
        assert!(a.mail_contact_import(&original, &fp).is_err());
        assert_eq!(a.mail_contacts_records().unwrap().len(), 1);
        drop(a);
        let a = Wallet::open(&temp.path().join("alice"), WALLET).unwrap();
        let addr = &identity.payload.reply_address;
        assert!(plain.verify_preview(&a, addr, &plain.wire).is_err());
        let v2 = a
            .mail_prepare_delivery(addr, &id, "subject", "body")
            .unwrap();
        assert!(v2.wire.starts_with(HPKE_PREFIX));
        v2.verify_preview(&a, addr, &v2.wire).unwrap();
        assert!(v2.verify_preview(&a, addr, &plain.wire).is_err());
        assert!(v2.verify_preview(&a, "different", &v2.wire).is_err());
        assert!(b.mail_open_delivery(None, &id, addr, &v2.wire).is_err());
        // Removing the transport wrapper or changing the signed version must fail.
        assert!(b
            .mail_open_delivery(
                Some(&session),
                &id,
                addr,
                &serde_json::to_string(&v2.message).unwrap()
            )
            .is_err());
        let mut forged = v2.message.clone();
        forged.payload.version = 1;
        forged.payload.hpke_recipient = None;
        assert!(verify_mail(&forged).is_err());
        let (legacy, _) = b
            .mail_open_delivery(Some(&session), &id, addr, &plain.wire)
            .unwrap();
        assert_eq!(legacy.payload.version, 1);
    }

    #[test]
    fn independent_vault_offline_delivery_tampering_and_multiple_devices() {
        let temp = tempfile::tempdir().unwrap();
        let a = create(&temp, "alice", Network::Testnet);
        let b = create(&temp, "bob", Network::Testnet);
        let me = b.mail_hpke_open(PASS, true).unwrap();
        let card = me.public_card();
        let fp = b.mail_validate_contact(&card.payload.identity).unwrap();
        a.mail_contact_import(&serde_json::to_string(card).unwrap(), &fp)
            .unwrap();
        let addr = card.payload.identity.payload.reply_address.clone();
        let key = me.public_card().payload.encryption_key.clone();
        let second = a.mail_hpke_open(PASS, true).unwrap();
        assert_ne!(
            second.public_card().payload.encryption_key,
            card.payload.encryption_key
        );
        drop(me);
        drop(b);
        let id = "ab".repeat(16);
        let first = a
            .mail_prepare_delivery("bob@zecmail", &id, "private", "离线投递")
            .unwrap();
        let again = a
            .mail_prepare_delivery(&addr, &id, "private", "离线投递")
            .unwrap();
        assert_ne!(first.wire, again.wire);
        let b = Wallet::open(&temp.path().join("bob"), WALLET).unwrap();
        assert!(b.mail_hpke_open("incorrect password 1234", false).is_err());
        let unlocked = b.mail_hpke_open(PASS, false).unwrap();
        assert_eq!(key, unlocked.public_card().payload.encryption_key);
        let open = |s: &MailSession, wire: &str| b.mail_open_delivery(Some(s), &id, &addr, wire);
        assert!(open(&second, &first.wire).is_err());
        let mut altered = first.wire.clone();
        altered.replace_range(80..81, if &first.wire[80..81] == "A" { "B" } else { "A" });
        assert!(open(&unlocked, &altered).is_err());
        assert!(b
            .mail_open_delivery(Some(&unlocked), &"aa".repeat(16), &addr, &first.wire)
            .is_err());
        assert!(b
            .mail_open_delivery(Some(&unlocked), &id, "wrong address", &first.wire)
            .is_err());
        let mut forged = first.message.clone();
        forged.payload.body.push('!');
        let forged = MailDelivery::new(forged, Some(unlocked.public_card())).unwrap();
        assert!(open(&unlocked, &forged.wire).is_err());
        // A legitimate vault recovered later CAN read history. This positive
        // compatibility assertion also prevents claiming forward secrecy.
        assert_eq!(
            open(&unlocked, &first.wire).unwrap().0.payload.body,
            "离线投递"
        );
        a.mail_outbox_append(&"ad".repeat(32), first.message, 1000, 100, 100)
            .unwrap();
        assert_eq!(
            a.mail_outbox_list().unwrap()[0]
                .record
                .message
                .payload
                .version,
            2
        );
    }

    #[test]
    fn synthetic_orchard_quote_preview_and_v2_order_protection() {
        let _guard = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let temp = tempfile::tempdir().unwrap();
        let mut a = crate::wallet::tests::social_test_wallet(temp.path());
        a.mail_identity_create("alice").unwrap();
        let b = create(&temp, "bob", Network::Regtest);
        let session = b.mail_hpke_open(PASS, true).unwrap();
        let card = session.public_card();
        let fp = b.mail_validate_contact(&card.payload.identity).unwrap();
        a.mail_contact_import(&serde_json::to_string(card).unwrap(), &fp)
            .unwrap();
        let id = "23".repeat(16);
        let addr = &card.payload.identity.payload.reply_address;
        let d = a
            .mail_prepare_delivery("bob", &id, "private", "regtest preview only")
            .unwrap();
        let chunks = d.wire.as_bytes().chunks(466);
        let count = chunks.len();
        let frames: Vec<String> = chunks
            .enumerate()
            .map(|(i, bytes)| {
                format!(
                    "ZMAIL1:{id}:{i:02x}:{count:02x}:{}",
                    std::str::from_utf8(bytes).unwrap()
                )
            })
            .collect();
        let quote = a.mail_fee_quote(addr, &frames).unwrap();
        let pv = a.mail_preview_transaction(addr, &frames).unwrap();
        assert_eq!(quote, (pv.amount, pv.fee));
        assert_eq!(pv.amount, count as u64 * crate::tx::DUST);
        assert_eq!(pv.inputs, 0);
        assert_eq!(pv.orchard_notes, 1);
        assert!(pv.recipients.iter().all(|p| p.to == *addr));
        let wire = pv
            .recipients
            .iter()
            .map(|p| &p.memo.as_deref().unwrap()[46..])
            .collect::<String>();
        d.verify_preview(&a, &pv.to, &wire).unwrap();
        assert_eq!(
            b.mail_open_delivery(Some(&session), &id, addr, &wire)
                .unwrap()
                .0
                .payload
                .body,
            "regtest preview only"
        );
        let listing = "11".repeat(32);
        let marker = a.atomic_marker(&listing).unwrap();
        a.protect_atomic_order(&"22".repeat(32), &listing, &marker, 220)
            .unwrap();
        assert!(a.mail_fee_quote(addr, &frames).is_err());
        assert!(a.mail_preview_transaction(addr, &frames).is_err());
        assert!(matches!(
            a.sign_send(&pv),
            Err(WalletError::PreviewStale(_))
        ));
        assert!(a.data.pending.is_empty());
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    #[test]
    fn mainnet_hpke_offline_opt_in_pins_revocation_and_reopen() {
        // Mainnet address encoding only. Synthetic wallets have sync disabled
        // and never sign a payment, contact an RPC, or broadcast anything.
        let temp = tempfile::tempdir().unwrap();
        let mut a = create(&temp, "alice", Network::Mainnet);
        let mut b = create(&temp, "bob", Network::Mainnet);
        let identity = b.mail_identity_get().unwrap().unwrap();
        let addr = &identity.payload.reply_address;
        let fp = b.mail_validate_contact(&identity).unwrap();
        let id = "21".repeat(16);
        let old_id = "32".repeat(16);
        let legacy = a
            .mail_prepare_delivery(addr, &old_id, "legacy", "signed")
            .unwrap();
        assert_eq!(legacy.message.payload.version, 1);
        assert!(!b.mail_hpke_enabled());
        assert!(b.mail_set_hpke_mainnet(true, false).is_err());
        assert!(b.mail_hpke_open(PASS, true).is_err());
        assert!(b.mail_v2_create(PASS).is_err());
        assert!(!b.mail_v2_exists().unwrap());
        b.mail_set_hpke_mainnet(true, true).unwrap();
        let session = b.mail_hpke_open(PASS, true).unwrap();
        let card = serde_json::to_string(session.public_card()).unwrap();
        assert!(a.mail_contact_import(&card, &fp).is_err());
        assert!(a.mail_contacts_records().unwrap().is_empty());
        a.mail_set_hpke_mainnet(true, true).unwrap();
        assert!(a.mail_contact_import(&card, "").is_err());
        assert!(a.mail_contact_import(&card, &"ff".repeat(32)).is_err());
        a.mail_contact_import(&card, &fp).unwrap();
        assert!(legacy.verify_preview(&a, addr, &legacy.wire).is_err());

        let body = "ZATT1\nsynthetic private reference";
        let d = a
            .mail_prepare_delivery("bob@zecmail", &id, "secret", body)
            .unwrap();
        assert_eq!(d.hpke_fingerprint.as_ref(), Some(&fp));
        assert!(d.wire.starts_with(HPKE_PREFIX) && !d.wire.contains(body));
        d.verify_preview(&a, addr, &d.wire).unwrap();
        let open = |w: &Wallet, k: &MailSession| w.mail_open_delivery(Some(k), &id, addr, &d.wire);
        assert_eq!(open(&b, &session).unwrap().0.payload.body, body);
        assert!(open(&a, &session).is_err());
        let frames = d.wire.as_bytes().chunks(466);
        let count = frames.len();
        let mut frames: Vec<_> = frames
            .enumerate()
            .map(|(n, data)| {
                format!(
                    "ZMAIL1:{id}:{n:02x}:{count:02x}:{}",
                    std::str::from_utf8(data).unwrap()
                )
            })
            .collect();
        frames.reverse();
        a.mail_check_mainnet_frames(addr, &frames).unwrap();
        let stale = [format!("ZMAIL1:{old_id}:00:01:{}", legacy.wire)];
        assert!(a.mail_check_mainnet_frames(addr, &stale).is_err());
        a.mail_set_hpke_mainnet(false, false).unwrap();
        assert!(a.mail_check_mainnet_frames(addr, &frames).is_err());
        assert!(a.mail_check_mainnet_frames(addr, &stale).is_err());
        assert!(d.verify_preview(&a, addr, &d.wire).is_err());
        assert!(a
            .mail_prepare_delivery(addr, &id, "blocked", "no fallback")
            .is_err());
        assert!(a
            .mail_prepare_delivery("bob", &id, "blocked", body)
            .is_err());
        assert!(a.mail_contacts_records().unwrap()[0].encryption.is_some());
        let own = a.mail_identity_get().unwrap().unwrap();
        let unpinned = &own.payload.reply_address;
        assert_eq!(
            a.mail_prepare_delivery(unpinned, &id, "old", "ok")
                .unwrap()
                .message
                .payload
                .version,
            1
        );
        assert!(a
            .mail_prepare_delivery(unpinned, &id, "private", body)
            .is_err());
        a.mail_set_hpke_mainnet(true, true).unwrap();
        assert!(d.verify_preview(&a, addr, &d.wire).is_err());
        drop(a);
        let mut a = Wallet::open(&temp.path().join("alice"), WALLET).unwrap();
        a.set_auto_sync(false);
        assert!(!a.mail_hpke_enabled());
        assert!(a
            .mail_prepare_delivery("bob", &id, "blocked", "no fallback")
            .is_err());
        a.mail_set_hpke_mainnet(true, true).unwrap();
        assert!(a
            .mail_prepare_delivery("bob", &id, "ok", "private")
            .unwrap()
            .wire
            .starts_with(HPKE_PREFIX));
        b.mail_set_hpke_mainnet(false, false).unwrap();
        assert!(b.mail_v2_get(PASS).is_err());
        assert!(open(&b, &session).is_err());
        assert_eq!(
            b.mail_open_delivery(None, &old_id, addr, &legacy.wire)
                .unwrap()
                .0
                .payload
                .body,
            "signed"
        );
        b.mail_set_hpke_mainnet(true, true).unwrap();
        assert!(open(&b, &session).is_err());
        // A fresh unlock of the static vault can still read historical mail.
        assert_eq!(
            open(&b, &b.mail_hpke_open(PASS, false).unwrap())
                .unwrap()
                .0
                .payload
                .body,
            body
        );
        assert!(a.data.pending.is_empty() && b.data.pending.is_empty());
    }

    #[test]
    fn mainnet_hpke_rejects_foreign_network_cards_and_sessions_offline() {
        let temp = tempfile::tempdir().unwrap();
        let mut main = create(&temp, "alice", Network::Mainnet);
        main.mail_set_hpke_mainnet(true, true).unwrap();
        let m = main.mail_hpke_open(PASS, true).unwrap();
        let m_card = serde_json::to_string(m.public_card()).unwrap();
        for (name, net) in [("test", Network::Testnet), ("reg", Network::Regtest)] {
            let mut w = create(&temp, name, net);
            assert!(w.mail_hpke_enabled());
            assert!(w.mail_set_hpke_mainnet(true, true).is_err());
            assert!(w.mail_set_hpke_mainnet(false, false).is_err());
            assert!(w.mail_inspect_record(&m_card).is_err());
            let other = w.mail_hpke_open(PASS, true).unwrap();
            let card = serde_json::to_string(other.public_card()).unwrap();
            assert!(main.mail_inspect_record(&card).is_err());
            assert!(main.mail_check_consent(&other.mainnet_consent).is_err());
            assert!(w.mail_check_consent(&m.mainnet_consent).is_err());
            assert!(w.mail_contacts_records().unwrap().is_empty());
        }
        assert!(main.mail_contacts_records().unwrap().is_empty());
    }
}
