//! Offline lifecycle experiments only. Prekey selection uses an in-memory
//! fixture, never a production directory, wallet format or network protocol.
//! These tests use the application's real HPKE and signature operations.
use super::*;
use crate::mail_identity::verify_card;
use crate::mail_message::{sign_mail, MailPayload};
use std::collections::BTreeSet;

struct Peer {
    identity: IdentityCard,
    signer: Zeroizing<[u8; 32]>,
}

impl Peer {
    fn from_wallet(w: &Wallet) -> Self {
        Self {
            identity: w.mail_identity_get().unwrap().unwrap(),
            signer: w.mail_derive_key("identity-signing").unwrap(),
        }
    }

    fn fingerprint(&self) -> String {
        verify_card(&self.identity).unwrap()
    }

    // The caller already knows the recipient signing fingerprint. Only the
    // public signed card is passed in, so the recipient can be offline.
    fn seal(&self, recipient: &str, card: &EncryptionCard, sequence: u8) -> Result<Packet> {
        mail_keys::verify_binding(card).map_err(WalletError::Refused)?;
        if verify_card(&card.payload.identity).map_err(WalletError::Refused)? != recipient {
            return Err(refused("Unexpected recipient identity"));
        }
        let binding = binding_id(card)?;
        let id = format!("{sequence:032x}");
        let payload = MailPayload {
            version: 2,
            id: id.clone(),
            sender: self.identity.clone(),
            recipient: card.payload.identity.payload.reply_address.clone(),
            subject: "isolated fixture".into(),
            body: format!("offline {sequence}"),
            hpke_recipient: Some(binding.clone()),
        };
        let message = sign_mail(&self.signer, payload).map_err(WalletError::Refused)?;
        let wire = MailDelivery::new(message, Some(card))?.wire;
        Ok(Packet { binding, id, wire })
    }
}

// The binding is a test routing hint, never trusted by itself. The real V2
// decryptor authenticates the binding and ID and verifies the inner signature.
struct Packet {
    binding: String,
    id: String,
    wire: String,
}

#[derive(Default)]
struct Device {
    generation: u32,
    slots: BTreeMap<String, (u32, MailSession)>,
    accepted: BTreeSet<(String, String)>,
}

impl Device {
    fn issue(&mut self, owner: &Peer) -> EncryptionCard {
        assert!(self.slots.len() < 8);
        let secret = mail_crypto::generate_secret().unwrap();
        let card = mail_keys::create_binding(
            &owner.signer,
            owner.identity.clone(),
            &mail_crypto::public_key(&secret),
        )
        .unwrap();
        let binding = binding_id(&card).unwrap();
        let key = MailSession {
            secret,
            card: card.clone(),
            binding: binding.clone(),
            mainnet_consent: None,
        };
        assert!(self.slots.insert(binding, (self.generation, key)).is_none());
        card
    }

    fn retire(&mut self, binding: &str) {
        let (_, mut key) = self.slots.remove(binding).unwrap();
        key.secret.zeroize();
        // Checks the owned buffer only. No claim about other copies, OS
        // paging, compiler temporaries or external backups.
        assert!(key.secret.iter().all(|&b| b == 0));
    }

    fn rotate(&mut self) {
        self.generation += 1;
        let expired: Vec<_> = self
            .slots
            .iter()
            .filter(|(_, (issued, _))| *issued + 1 < self.generation)
            .map(|(binding, _)| binding.clone())
            .collect();
        for binding in expired {
            self.retire(&binding);
        }
    }

    fn receive(&mut self, w: &Wallet, sender: &str, p: &Packet) -> Result<String> {
        let (_, slot) = self
            .slots
            .get(&p.binding)
            .ok_or_else(|| refused("Missing prekey"))?;
        let address = &slot.card.payload.identity.payload.reply_address;
        let (signed, actual) = w.mail_open_delivery(Some(slot), &p.id, address, &p.wire)?;
        if actual != sender || signed.payload.hpke_recipient.as_deref() != Some(p.binding.as_str())
        {
            return Err(refused("Unauthenticated prekey delivery"));
        }
        // A correctly authenticated duplicate under a different prekey is
        // still a use of that prekey. Never return the plaintext twice.
        self.retire(&p.binding);
        if !self.accepted.insert((actual, p.id.clone())) {
            return Err(refused("Duplicate message"));
        }
        Ok(signed.payload.body)
    }
}

#[test]
fn offline_order_authenticated_consumption_and_replay() {
    let dir = tempfile::tempdir().unwrap();
    let a = Peer::from_wallet(&tests::create(&dir, "alice", Network::Testnet));
    let b = Peer::from_wallet(&tests::create(&dir, "bob", Network::Testnet));
    let mut inbox = Device::default();
    let first = inbox.issue(&b);
    let second = inbox.issue(&b);
    let spare = inbox.issue(&b);
    let from = a.fingerprint();
    let to = b.fingerprint();
    let mut changed = first.clone();
    changed.payload.encryption_key = second.payload.encryption_key.clone();
    assert!(a.seal(&to, &changed, 1).is_err());
    assert!(a.seal(&from, &first, 1).is_err());
    let mut one = a.seal(&to, &first, 1).unwrap();
    let two = a.seal(&to, &second, 2).unwrap();
    let duplicate = a.seal(&to, &spare, 1).unwrap();
    let competing = a.seal(&to, &first, 3).unwrap();
    let wrong_sender = b.seal(&to, &first, 4).unwrap();

    // No receiver wallet was open while the sender sealed the messages.
    let w = Wallet::open(&dir.path().join("bob"), tests::WALLET).unwrap();
    assert_eq!(inbox.receive(&w, &from, &two).unwrap(), "offline 2");
    assert!(inbox.receive(&w, &from, &two).is_err());
    assert!(inbox.receive(&w, &from, &wrong_sender).is_err());
    let original_id = std::mem::replace(&mut one.id, "ff".repeat(16));
    assert!(inbox.receive(&w, &from, &one).is_err());
    one.id = original_id;
    assert_eq!(inbox.receive(&w, &from, &one).unwrap(), "offline 1");
    assert!(inbox.receive(&w, &from, &competing).is_err());
    assert!(inbox.receive(&w, &from, &duplicate).is_err());
    assert_eq!(inbox.accepted.len(), 2);
    assert!(inbox.slots.is_empty());
}

#[test]
fn device_isolation_rotation_and_bounded_late_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let a = Peer::from_wallet(&tests::create(&dir, "alice", Network::Testnet));
    let w = tests::create(&dir, "bob", Network::Testnet);
    let b = Peer::from_wallet(&w);
    let (from, to) = (a.fingerprint(), b.fingerprint());
    let (mut phone, mut desktop) = (Device::default(), Device::default());
    let old = phone.issue(&b);
    let other = desktop.issue(&b);
    assert_ne!(old.payload.encryption_key, other.payload.encryption_key);
    let stale = a.seal(&to, &old, 1).unwrap();
    let pc = a.seal(&to, &other, 2).unwrap();
    assert!(phone.receive(&w, &from, &pc).is_err());
    assert!(desktop.receive(&w, &from, &stale).is_err());
    phone.rotate();
    let queued = a.seal(&to, &phone.issue(&b), 3).unwrap();
    phone.rotate();
    let current = a.seal(&to, &phone.issue(&b), 4).unwrap();
    assert!(!phone.slots.contains_key(&stale.binding));
    assert!(phone.receive(&w, &from, &stale).is_err());
    assert_eq!(phone.receive(&w, &from, &current).unwrap(), "offline 4");
    assert_eq!(phone.receive(&w, &from, &queued).unwrap(), "offline 3");
    assert_eq!(desktop.receive(&w, &from, &pc).unwrap(), "offline 2");
    assert!(desktop.slots.is_empty() && phone.slots.is_empty());
}

#[test]
fn copied_prekey_and_static_vault_can_still_read_history() {
    let dir = tempfile::tempdir().unwrap();
    let a = Peer::from_wallet(&tests::create(&dir, "alice", Network::Testnet));
    let w = tests::create(&dir, "bob", Network::Testnet);
    let b = Peer::from_wallet(&w);
    let (from, to) = (a.fingerprint(), b.fingerprint());
    let addr = &b.identity.payload.reply_address;
    let mut device = Device::default();
    let recorded = a.seal(&to, &device.issue(&b), 1).unwrap();
    // Explicitly simulate an old backup of a synthetic fixture. Copies are
    // never written to the filesystem, logged, or used by the UI.
    let slot = &device.slots[&recorded.binding].1;
    let prior = MailSession {
        secret: slot.secret.clone(),
        binding: slot.binding.clone(),
        card: slot.card.clone(),
        mainnet_consent: None,
    };
    assert_eq!(device.receive(&w, &from, &recorded).unwrap(), "offline 1");
    assert!(device.slots.is_empty());
    device.rotate();
    let next = device.issue(&b);
    let fresh = &device.slots[&binding_id(&next).unwrap()].1;
    let read = |session: &MailSession| {
        w.mail_open_delivery(Some(session), &recorded.id, addr, &recorded.wire)
    };
    assert!(read(fresh).is_err());
    assert_eq!(read(&prior).unwrap().0.payload.body, "offline 1");

    // Production-style static vault, used here as a negative control for FS.
    let password = "independent fixture only";
    let session = w.mail_hpke_open(password, true).unwrap();
    let static_message = a.seal(&to, session.public_card(), 2).unwrap();
    drop(session);
    let restored = w.mail_hpke_open(password, false).unwrap();
    assert!(read(&restored).is_err());
    let old = w.mail_open_delivery(
        Some(&restored),
        &static_message.id,
        addr,
        &static_message.wire,
    );
    assert_eq!(old.unwrap().0.payload.body, "offline 2");
}
