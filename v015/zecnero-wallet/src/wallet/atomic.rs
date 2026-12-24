//! Orchard-only market previews. The caller verifies the public order and its
//! ownership history. The wallet binds the selected input, sale and expiry to
//! one signed transaction. Previewing never reserves funds or broadcasts.
use super::*;
use crate::orchard_pool::OrchardNoteRec;
use crate::shield::{PlannedPayment, Pool, Recipient, ShieldedPlan};
use sha2::{Digest, Sha256};

/// Only the private PIN1 signing path creates this record. The binding
/// covers the original bytes, order memo, preview ID and all recipients.
/// It does not authorize the sync worker to rebroadcast anything.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct PinPending {
    binding: [u8; 32],
    pub(super) compensation: Option<(String, u64)>,
}

impl PinPending {
    fn binding(txid: &str, expiry: u32, raw: &[u8], preview: &SendPreview) -> Result<[u8; 32]> {
        let metadata = serde_json::to_vec(&(txid, expiry, preview))
            .map_err(|_| WalletError::Internal("Cannot record pin payment".into()))?;
        let mut hash = Sha256::new();
        hash.update(b"ZecMail/PIN1/unpublished");
        hash.update(Sha256::digest(raw));
        hash.update(metadata);
        Ok(hash.finalize().into())
    }

    pub(super) fn new(txid: &str, expiry: u32, raw: &[u8], preview: &SendPreview) -> Result<Self> {
        let compensation = preview.recipients.get(1)
            .filter(|p| p.amount > 0)
            .map(|p| (p.to.clone(), p.amount));
        Ok(Self {
            binding: Self::binding(txid, expiry, raw, preview)?,
            compensation,
        })
    }
}

impl Wallet {
    /// Caller has not submitted or authorized broadcast of these bytes.
    /// Never remove the underlying reservation, another order, or a record
    /// whose bytes have already been prepared for the network.
    pub fn discard_unpublished_pin(&mut self, signed: &SignedTransaction) -> Result<()> {
        let stale = || WalletError::PreviewStale("not an unpublished PIN1 payment".into());
        let i = self.data.pending.iter().position(|p| p.txid == signed.txid).ok_or_else(stale)?;
        let pending = &self.data.pending[i];
        let pin = pending.pin.as_ref().ok_or_else(stale)?;
        let preview = &signed.preview;
        if !pending.atomic_sale || !pending.raw_hex.is_empty() || preview.kind != "atomic"
            || signed.expiry_height != pending.expiry_height || preview.expiry_height != pending.expiry_height
            || preview.to != pending.to || preview.fee != pending.fee
            || pending.amount.checked_add(pin.compensation.as_ref().map_or(0, |(_, n)| *n)) != Some(preview.amount)
            || signed.raw_hex.is_empty()
        {
            return Err(stale());
        }
        let raw = hex::decode(&signed.raw_hex).map_err(|_| stale())?;
        if PinPending::binding(&signed.txid, signed.expiry_height, &raw, preview)? != pin.binding {
            return Err(stale());
        }
        let old = self.data.pending.remove(i);
        if let Err(e) = self.save() {
            self.data.pending.insert(i, old);
            return Err(e);
        }
        Ok(())
    }
}

/// Public commitment to one Orchard input, scoped to a listing. The nullifier
/// itself need not be published until this note is spent.
pub fn atomic_marker_hash(listing: &str, nullifier_hex: &str) -> String {
    let nf = nullifier_hex.to_ascii_lowercase();
    hex::encode(Sha256::digest(
        format!("ZECMAIL:MARKER:2:{listing}:{nf}").as_bytes(),
    ))
}

/// Public output-recovery key for the single, disclosed seller payment.
/// This key is independent of the wallet, its seed, and all other outputs.
pub fn atomic_sale_key(order: &str) -> [u8; 32] {
    Sha256::digest(format!("ZECMAIL:SALE:2:{order}").as_bytes()).into()
}

fn check_id(id: &str) -> Result<()> {
    if id.len() != 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(WalletError::Refused("Invalid atomic identifier".into()));
    }
    Ok(())
}

fn find_marker<'a>(notes: &'a [OrchardNoteRec], listing: &str, marker: &str) -> Result<&'a str> {
    check_id(listing)?;
    check_id(marker)?;
    notes
        .iter()
        .find(|n| n.value > 0 && atomic_marker_hash(listing, &n.nullifier) == marker)
        .map(|n| n.nullifier.as_str())
        .ok_or_else(|| WalletError::Refused("Atomic funding note unavailable".into()))
}

fn check_expiry(target: u32, expiry: u32) -> Result<()> {
    // target = tip + 1. Require five remaining candidate blocks, inclusive.
    if expiry.saturating_sub(target) < 4 {
        return Err(WalletError::Refused("Atomic order expires too soon".into()));
    }
    Ok(())
}

/// A signed hold binds the buyer to a single positive Orchard input. Store
/// its listing-scoped marker even when a rescan hasn't found the note yet.
/// Never infer a new binding from whichever input is largest after restart.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Protection {
    listing: String,
    marker: String,
    pub(super) until: u32,
}

impl Protection {
    fn matches(&self, nf: &str) -> bool {
        atomic_marker_hash(&self.listing, nf) == self.marker
    }
}

fn unavailable() -> WalletError {
    WalletError::Refused("Atomic funding note unavailable".into())
}

impl Wallet {
    // A remote tip advancing ahead of our local scan cannot unlock an input.
    fn protection_height(&self) -> u32 {
        self.data
            .sapling
            .as_ref()
            .and_then(|s| s.scanned_height())
            .unwrap_or(0)
            .min(self.chain_tip())
    }

    /// A hold can be active before its Orchard input has been rediscovered.
    pub fn has_atomic_order(&self, order: &str) -> bool {
        self.data
            .atomic_orders
            .get(order)
            .is_some_and(|p| p.until >= self.protection_height())
    }

    /// Identify an existing hold after restoring a spending wallet on another
    /// device. A pending send can still expire, so it does not erase ownership.
    /// No unconfirmed change, viewing-only accounts or spent inputs qualify.
    pub fn owns_atomic_marker(&self, listing: &str, marker: &str) -> bool {
        if self.is_watch_only() || check_id(listing).is_err() || check_id(marker).is_err() {
            return false;
        }
        let Some(s) = self.data.sapling.as_ref() else {
            return false;
        };
        let Some(scanned) = s.scanned_height() else {
            return false;
        };
        s.orchard_notes().iter().any(|n| {
            n.value > 0
                && n.height <= scanned
                && n.spent_in.is_none()
                && atomic_marker_hash(listing, &n.nullifier) == marker
        })
    }

    /// Called for an approved, locally signed hold before preparing broadcast,
    /// or when reconciling this buyer's verified V2 order in Community.
    /// The same order may receive a corrected mined deadline but can never
    /// change its listing or funding marker.
    pub fn protect_atomic_order(
        &mut self,
        order: &str,
        listing: &str,
        marker: &str,
        until: u32,
    ) -> Result<()> {
        if self.is_watch_only() {
            return Ok(());
        }
        check_id(order)?;
        check_id(listing)?;
        check_id(marker)?;
        if order == listing || until == 0 {
            return Err(unavailable());
        }
        if let Some(old) = self.data.atomic_orders.get(order) {
            if old.listing != listing || old.marker != marker {
                return Err(unavailable());
            }
            if old.until == until {
                return Ok(());
            }
        }
        let h = self.protection_height();
        if until < h {
            return self.release_atomic_order(order);
        }
        let record = Protection {
            listing: listing.into(),
            marker: marker.into(),
            until,
        };
        // Legacy orders can share an input. Keep every verified order so
        // retiring one cannot unlock another. New holds are selected only
        // from unprotected funds, including in the signing recheck.
        self.persist_protection(order, Some(record))
    }

    /// Only called on a verified terminal state or a definitive failure.
    /// Pending wallet spends retain their own independent input locks.
    pub fn release_atomic_order(&mut self, order: &str) -> Result<()> {
        check_id(order)?;
        self.persist_protection(order, None)
    }

    fn persist_protection(&mut self, order: &str, next: Option<Protection>) -> Result<()> {
        let old = self.data.atomic_orders.remove(order);
        if let Some(p) = next {
            self.data.atomic_orders.insert(order.into(), p);
        } else if old.is_none() {
            return Ok(());
        }
        if let Err(err) = self.save() {
            self.data.atomic_orders.remove(order);
            if let Some(p) = old {
                self.data.atomic_orders.insert(order.into(), p);
            }
            return Err(err);
        }
        Ok(())
    }

    /// Count a note at most once. Spent and pending inputs are removed before
    /// classification, so pending change never appears alongside its input.
    fn classify_orchard(&self, except: Option<&str>) -> (Vec<OrchardNoteRec>, u64) {
        let mut notes = self.unlocked_orchard_notes();
        let mut protected = 0;
        let height = self.protection_height();
        notes.retain(|n| {
            let held = self.data.atomic_orders.iter().any(|(id, hold)| {
                Some(id.as_str()) != except && height <= hold.until && hold.matches(&n.nullifier)
            });
            if held {
                protected += n.value;
            }
            !held
        });
        (notes, protected)
    }

    pub(super) fn orchard_funds(&self) -> (Vec<OrchardNoteRec>, u64) {
        self.classify_orchard(None)
    }

    pub fn atomic_protected_value(&self) -> u64 {
        self.orchard_funds().1
    }

    /// Old clients may have made a hold before local protection existed.
    /// Such a purchase may use ordinary unprotected funds but cannot bypass
    /// another hold by reusing its marker or presenting the same order ID.
    fn settlement_notes(
        &self,
        order: &str,
        listing: &str,
        marker: &str,
        deadline: u32,
    ) -> Result<(Vec<OrchardNoteRec>, bool)> {
        if let Some(hold) = self.data.atomic_orders.get(order) {
            if hold.listing != listing
                || hold.marker != marker
                || deadline > hold.until
                || self.protection_height() > hold.until
            {
                return Err(unavailable());
            }
            Ok((self.classify_orchard(Some(order)).0, true))
        } else {
            Ok((self.spendable_orchard_notes(), false))
        }
    }
}

/// This value can only be created by the dedicated purchase preview. It is
/// stored privately under the preview id and consumed once when signing.
pub(super) struct Sale {
    disclosure: String,
    refund: u64,
    order: String,
    listing: String,
    marker: String,
    protected: bool,
    required_nf: String,
    deadline: u32,
}

impl Sale {
    pub(super) fn notes_for_signing(&self, w: &Wallet) -> Result<Vec<OrchardNoteRec>> {
        let (notes, protected) =
            w.settlement_notes(&self.order, &self.listing, &self.marker, self.deadline)?;
        if (self.protected && !protected)
            || atomic_marker_hash(&self.listing, &self.required_nf) != self.marker
        {
            return Err(unavailable());
        }
        Ok(notes)
    }

    pub(super) fn authorize(
        &self,
        preview: &SendPreview,
        plan: &ShieldedPlan,
        target: u32,
        natural: u32,
    ) -> Result<(u32, Option<&str>)> {
        let expiry = preview.expiry_height;
        if preview.kind != "atomic"
            || expiry > natural.min(self.deadline)
            || plan.own_pool != Pool::Orchard
            || !plan.t_inputs.is_empty()
            || !plan.notes.is_empty()
            || !plan
                .orchard_notes
                .iter()
                .any(|n| n.nullifier == self.required_nf)
            || plan.amount < tx::DUST
            || !matches!(plan.recipient, Some(Recipient::Orchard { .. }))
            || !(1..=40).contains(&plan.more.len())
            || plan.more.iter().enumerate().any(|(i, p)| {
                p.amount != if i == 0 { self.refund } else { 0 }
                    || !matches!(p.recipient, Recipient::Orchard { .. })
            })
            || preview.memo != Some(format!("ZID2:{}", self.order))
        {
            return Err(WalletError::PreviewStale(
                "atomic payment does not match order".into(),
            ));
        }
        check_expiry(target, expiry)?;
        Ok((expiry, Some(&self.disclosure)))
    }
}

impl Wallet {
    /// Hash at the wallet's shielded scan cursor, in RPC display byte order.
    /// Never substitute a remote hash for a missing or stale local cursor.
    pub fn atomic_anchor(&self) -> Option<String> {
        self.check_send_gate().ok()?;
        let tip = self.data.sapling.as_ref()?.tip.as_ref()?;
        let node = self.node.as_ref()?;
        if tip.height != node.tip
            || check_id(&tip.block_hash).is_err()
            || node
                .best_block_hash
                .as_deref()
                .is_some_and(|h| !h.eq_ignore_ascii_case(&tip.block_hash))
        {
            return None;
        }
        Some(tip.block_hash.clone())
    }

    pub fn synced_orchard_root(&self) -> Option<[u8; 32]> {
        self.atomic_anchor()?;
        Some(
            self.data
                .sapling
                .as_ref()?
                .orchard_anchor()
                .ok()?
                .to_bytes(),
        )
    }
    fn check_atomic_wallet(&self) -> Result<()> {
        self.require_spend("atomic orders require a spending wallet")?;
        self.check_send_gate()?;
        if !self.orchard_active() {
            return Err(self.refuse_orchard_before_nu1("atomic orders"));
        }
        Ok(())
    }

    /// Select the largest unprotected positive Orchard note. Previewing
    /// does not reserve funds. The approved hold installs the protection.
    pub fn atomic_marker(&self, listing: &str) -> Result<String> {
        check_id(listing)?;
        self.check_atomic_wallet()?;
        self.orchard_notes_now()
            .iter()
            .filter(|n| n.value > 0)
            .max_by(|a, b| a.value.cmp(&b.value).then(b.nullifier.cmp(&a.nullifier)))
            .map(|n| atomic_marker_hash(listing, &n.nullifier))
            .ok_or_else(|| WalletError::Refused("Atomic funding note unavailable".into()))
    }

    /// A UI hint only. The exact fee depends on the eventual frame count.
    pub fn atomic_needs_split(&self, listing: &str, marker: &str) -> bool {
        let notes = self.orchard_notes_now();
        let Ok(nf) = find_marker(&notes, listing, marker) else {
            return true;
        };
        notes
            .iter()
            .filter(|n| n.nullifier != nf)
            .map(|n| n.value)
            .sum::<u64>()
            < 20_000
    }

    /// Prepare an ordinary private send to self with two spendable outputs.
    /// Signing and broadcasting still require the usual explicit confirmation.
    pub fn preview_atomic_split(&mut self) -> Result<SendPreview> {
        self.sync_if_auto()?;
        self.check_atomic_wallet()?;
        let to = self.unified_address()?.address;
        let recipient = self.parse_recipient(&to, None)?;
        if !matches!(recipient, Recipient::Orchard { .. }) {
            return Err(WalletError::InvalidAddress(
                "split requires own Orchard address".into(),
            ));
        }
        let payment = PlannedPayment {
            recipient,
            amount: 100_000,
        };
        let plan = self.fund_with_constraints(
            &[],
            &[],
            &self.orchard_notes_now(),
            vec![payment],
            None,
            50_000,
        )?;
        self.make_shielded_preview(&to, plan, "shielded", false)
    }

    /// Publish the hold without consuming the committed purchase input.
    pub fn preview_atomic_reservation(
        &mut self,
        payments: &[Payment],
        listing: &str,
        marker: &str,
    ) -> Result<SendPreview> {
        let planned = self.plan_social_frames(payments)?;
        self.sync_if_auto()?;
        self.check_atomic_wallet()?;
        let mut notes = self.orchard_notes_now();
        let required = find_marker(&notes, listing, marker)?.to_owned();
        notes.retain(|n| n.nullifier != required);
        let plan = self
            .fund_shielded_payments(&[], &[], &notes, planned)
            .map_err(|e| match e {
                WalletError::InsufficientFunds { .. } | WalletError::Refused(_) => {
                    WalletError::Refused("Split Orchard funds before reserving".into())
                }
                other => other,
            })?;
        let mut p = self.make_shielded_preview(&payments[0].to, plan, "shielded", false)?;
        p.recipients = payments.to_vec();
        let state = self.previews.get_mut(&p.id).expect("new preview");
        state.preview = p.clone();
        state.reserved_nf = Some(required);
        Ok(p)
    }

    /// Disclose exactly the positive seller output to public order verifiers.
    /// The buyer's other notes, frame OVKs and change remain private. The caller
    /// must validate the indexed order, seller and price before confirming.
    pub fn preview_atomic_purchase(
        &mut self,
        sale: &Payment,
        frames: &[Payment],
        listing: &str,
        marker: &str,
        order: &str,
        deadline: u32,
    ) -> Result<SendPreview> {
        self.preview_disclosed(sale, frames, listing, marker, order, deadline, None, false)
    }

    /// PIN1 discloses only the reviewed service and (if present) compensation.
    /// No other order type can request a second positive output.
    pub fn preview_pin_purchase(
        &mut self,
        sale: &Payment,
        frames: &[Payment],
        listing: &str,
        marker: &str,
        order: &str,
        deadline: u32,
        compensation: Option<&Payment>,
    ) -> Result<SendPreview> {
        self.preview_disclosed(
            sale,
            frames,
            listing,
            marker,
            order,
            deadline,
            compensation,
            true,
        )
    }

    fn preview_disclosed(
        &mut self,
        sale: &Payment,
        frames: &[Payment],
        listing: &str,
        marker: &str,
        order: &str,
        deadline: u32,
        compensation: Option<&Payment>,
        pin: bool,
    ) -> Result<SendPreview> {
        check_id(order)?;
        if sale.amount < tx::DUST {
            return Err(WalletError::AmountBelowDust {
                amount: sale.amount,
                dust: tx::DUST,
            });
        }
        if sale.memo != Some(format!("ZID2:{order}")) || sale.to.trim() != sale.to {
            return Err(WalletError::Refused("Invalid atomic sale".into()));
        }
        let to = crate::shield::orchard_receiver(self.data.network, &sale.to)?;
        if self.view.orchard_index_of(&to).is_some() {
            return Err(WalletError::Refused(
                "Cannot purchase from own wallet".into(),
            ));
        }
        let recipient = self.parse_recipient(&sale.to, sale.memo.as_deref())?;
        let mut planned = self.plan_social_frames(frames)?;
        if let Some(pay) = compensation {
            if !pin
                || pay.to == sale.to
                || pay.memo != sale.memo
                || pay.to.trim() != pay.to
                || pay.amount < tx::DUST
                || sale.amount.checked_add(pay.amount).is_none()
            {
                return Err(unavailable());
            }
            let r = crate::shield::orchard_receiver(self.data.network, &pay.to)?;
            if self.view.orchard_index_of(&r).is_some() {
                return Err(unavailable());
            }
            planned.insert(
                0,
                PlannedPayment {
                    recipient: self.parse_recipient(&pay.to, pay.memo.as_deref())?,
                    amount: pay.amount,
                },
            );
        }
        planned.insert(
            0,
            PlannedPayment {
                recipient,
                amount: sale.amount,
            },
        );
        self.sync_if_auto()?;
        self.check_atomic_wallet()?;
        let (notes, protected) = self.settlement_notes(order, listing, marker, deadline)?;
        let required = find_marker(&notes, listing, marker)?;
        let plan = self.fund_with_constraints(&[], &[], &notes, planned, Some(required), 0)?;
        let target = self.chain_tip() + 1;
        let expiry = self.shielded_expiry_for(target, &plan)?.min(deadline);
        check_expiry(target, expiry)?;
        let mut p = self.make_shielded_preview(&sale.to, plan, "atomic", false)?;
        p.expiry_height = expiry;
        p.recipients = std::iter::once(sale.clone())
            .chain(compensation.cloned())
            .chain(frames.iter().cloned())
            .collect();
        let state = self.previews.get_mut(&p.id).expect("new preview");
        state.preview = p.clone();
        state.atomic = Some(Sale {
            disclosure: if pin {
                format!("PIN1:{order}")
            } else {
                order.into()
            },
            refund: compensation.map_or(0, |p| p.amount),
            order: order.into(),
            listing: listing.into(),
            marker: marker.into(),
            protected,
            required_nf: required.into(),
            deadline,
        });
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchard_pool::{encode_orchard_only, OrchardKeys};
    use crate::wallet::tests::{orchard_note, social_test_wallet};
    use zcash_primitives::transaction::Transaction;
    use zcash_protocol::consensus::BranchId;

    fn payments(order: &str) -> (Payment, [Payment; 2]) {
        let receiver = |i| {
            let keys = OrchardKeys::from_seed(Network::Regtest, &[i; 64]).unwrap();
            encode_orchard_only(Network::Regtest, &keys.address(0).unwrap())
        };
        let sale = Payment {
            to: receiver(8),
            amount: 250_000,
            memo: Some(format!("ZID2:{order}")),
        };
        let to = receiver(9);
        let frames = ["ZSOCIAL1:1/2:one", "ZSOCIAL1:2/2:two"].map(|memo| Payment {
            to: to.clone(),
            amount: 0,
            memo: Some(memo.into()),
        });
        (sale, frames)
    }

    #[test]
    fn atomic_commitments_and_expiry() {
        assert_eq!(
            atomic_marker_hash(&"1".repeat(64), &"AB".repeat(32)),
            "f0d62e40b0c408bc24af30aab10edc35b95af435563b6b62e4846dea517acc3a"
        );
        assert_eq!(
            hex::encode(atomic_sale_key(&"2".repeat(64))),
            "ea0a07ef88a6dd64af643dca7d0d57da4b2288ee9811e2fadb76762f77135722"
        );
        assert!(check_id(&"A".repeat(64)).is_err());
        assert!(check_id(&"a".repeat(63)).is_err());
        assert!(check_expiry(201, 205).is_ok());
        assert!(check_expiry(202, 205).is_err());
        assert!(check_expiry(209, 205).is_err());
    }

    fn add_note(w: &mut Wallet, i: u8, value: u64) {
        w.data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .orchard_notes
            .push(orchard_note(i, value, 100));
    }

    #[test]
    fn atomic_protection_survives_encrypted_restart_and_expires_after_local_deadline() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let path = w.path.clone();
        let listing = "1".repeat(64);
        let order = "2".repeat(64);
        let marker = w.atomic_marker(&listing).unwrap();
        assert!(w
            .protect_atomic_order("bad", &listing, &marker, 220)
            .is_err());
        assert!(w
            .protect_atomic_order(&order, &listing, &marker, 0)
            .is_err());
        w.protect_atomic_order(&order, &listing, &marker, 300)
            .unwrap();
        let sealed = std::fs::read(&path).unwrap();
        for field in [&order, &listing, &marker] {
            assert!(!sealed.windows(field.len()).any(|v| v == field.as_bytes()));
        }
        w.protect_atomic_order(&order, &listing, &marker, 300)
            .unwrap();
        assert_eq!(sealed, std::fs::read(&path).unwrap());
        assert!(w
            .protect_atomic_order(&order, &listing, &"4".repeat(64), 220)
            .is_err());
        assert!(w
            .protect_atomic_order(&order, &"5".repeat(64), &marker, 220)
            .is_err());
        // Replace the initial worst-case hold with its actual mined deadline.
        w.protect_atomic_order(&order, &listing, &marker, 220)
            .unwrap();
        drop(w);
        let mut w = Wallet::open(&path, "pw").unwrap();
        assert!(w.has_atomic_order(&order));
        assert_eq!(w.atomic_protected_value(), 5_000_000);
        let b = w.local_balance();
        assert_eq!(
            (b.atomic_protected, b.orchard_spendable, b.total),
            (5_000_000, 0, 5_000_000)
        );
        w.data.transparent.height = 221;
        w.data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .height = 220;
        assert!(w.has_atomic_order(&order));
        assert_eq!(w.local_balance().orchard_spendable, 0);
        w.data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .height = 221;
        assert!(!w.has_atomic_order(&order));
        assert_eq!(w.atomic_protected_value(), 0);
        assert_eq!(w.local_balance().orchard_spendable, 5_000_000);
        // A short rollback across the deadline restores protection.
        w.data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .height = 220;
        assert_eq!(w.atomic_protected_value(), 5_000_000);
        w.release_atomic_order(&order).unwrap();
        w.release_atomic_order(&order).unwrap();
        drop(w);
        // Empty registries are omitted, mirroring an older wallet file.
        let w = Wallet::open(&path, "pw").unwrap();
        assert!(!w.has_atomic_order(&order));
        assert_eq!(w.local_balance().orchard_spendable, 5_000_000);
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    #[test]
    fn atomic_protection_blocks_ordinary_sends_and_preexisting_previews() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let listing = "1".repeat(64);
        let order = "2".repeat(64);
        let marker = w.atomic_marker(&listing).unwrap();
        let (sale, frames) = payments(&order);
        let mail = ["ZMAIL1:test".to_string()];
        let prior = [
            w.preview_social_memos(&frames).unwrap(),
            w.mail_preview_transaction(&sale.to, &mail).unwrap(),
            w.preview_send_shielded(&sale.to, sale.amount, None)
                .unwrap(),
            w.preview_send_many_shielded(std::slice::from_ref(&sale))
                .unwrap(),
            w.preview_atomic_split().unwrap(),
        ];
        w.protect_atomic_order(&order, &listing, &marker, 220)
            .unwrap();
        for p in prior {
            assert!(matches!(w.sign_send(&p), Err(WalletError::PreviewStale(_))));
        }
        assert!(w.data.pending.is_empty());
        assert!(w.preview_social_memos(&frames).is_err());
        assert!(w.mail_preview_transaction(&sale.to, &mail).is_err());
        assert!(w
            .preview_send_shielded(&sale.to, sale.amount, None)
            .is_err());
        assert!(w
            .preview_send_many_shielded(std::slice::from_ref(&sale))
            .is_err());
        assert!(w.preview_atomic_split().is_err());
        assert!(w.atomic_marker(&listing).is_err());
        assert!(w
            .preview_atomic_reservation(&frames, &listing, &marker)
            .is_err());
        // New receipts remain usable. No blanket ban on posts or payments.
        add_note(&mut w, 42, 700_000);
        let b = w.local_balance();
        assert_eq!(
            (b.orchard_spendable, b.atomic_protected, b.total),
            (700_000, 5_000_000, 5_700_000)
        );
        for p in [
            w.preview_social_memos(&frames).unwrap(),
            w.mail_preview_transaction(&sale.to, &mail).unwrap(),
            w.preview_send_shielded(&sale.to, sale.amount, None)
                .unwrap(),
            w.preview_send_many_shielded(std::slice::from_ref(&sale))
                .unwrap(),
            w.preview_atomic_split().unwrap(),
        ] {
            assert_eq!(p.total_in, 700_000);
        }
        assert_ne!(marker, w.atomic_marker(&listing).unwrap());
        assert!(w
            .preview_atomic_reservation(&frames, &listing, &marker)
            .is_err());
        let p = w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 220)
            .unwrap();
        assert_eq!(p.total_in, 5_000_000);
        w.release_atomic_order(&order).unwrap();
        assert!(w.sign_send(&p).is_err());
        assert!(w.data.pending.is_empty());
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    #[test]
    fn atomic_protection_binds_exact_order_and_prevents_cross_order_supplemental_spends() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let (listing, order) = ("1".repeat(64), "2".repeat(64));
        let (other_listing, other_order) = ("3".repeat(64), "4".repeat(64));
        let marker = w.atomic_marker(&listing).unwrap();
        let same_input = w.atomic_marker(&other_listing).unwrap();
        let (mut sale, frames) = payments(&order);
        let (other_sale, _) = payments(&other_order);
        let legacy = w
            .preview_atomic_purchase(
                &other_sale,
                &frames,
                &other_listing,
                &same_input,
                &other_order,
                220,
            )
            .unwrap();
        w.protect_atomic_order(&order, &listing, &marker, 220)
            .unwrap();
        assert!(w.sign_send(&legacy).is_err());
        assert!(w
            .preview_atomic_purchase(
                &other_sale,
                &frames,
                &other_listing,
                &same_input,
                &other_order,
                220
            )
            .is_err());
        assert!(w
            .preview_atomic_purchase(&other_sale, &frames, &listing, &marker, &other_order, 220)
            .is_err());
        assert!(w
            .preview_atomic_purchase(&sale, &frames, &other_listing, &same_input, &order, 220)
            .is_err());
        assert!(w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 221)
            .is_err());
        add_note(&mut w, 42, 6_000_000);
        let other_marker = w.atomic_marker(&other_listing).unwrap();
        let wrong = w.atomic_marker(&listing).unwrap();
        assert!(w
            .preview_atomic_purchase(&sale, &frames, &listing, &wrong, &order, 220)
            .is_err());
        sale.amount = 5_100_000;
        let old = w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 220)
            .unwrap();
        assert_eq!(old.total_in, 11_000_000);
        w.protect_atomic_order(&other_order, &other_listing, &other_marker, 220)
            .unwrap();
        assert!(w.sign_send(&old).is_err());
        assert!(w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 220)
            .is_err());
        add_note(&mut w, 43, 300_000);
        let p = w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 220)
            .unwrap();
        assert_eq!((p.orchard_notes, p.total_in), (2, 5_300_000));
        assert_eq!(w.atomic_protected_value(), 11_000_000);
        assert_eq!(w.local_balance().orchard_spendable, 300_000);
        assert!(w.data.pending.is_empty());
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    #[test]
    fn atomic_legacy_holds_sharing_one_note_do_not_double_count_or_unlock_each_other() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let (listing, order) = ("1".repeat(64), "2".repeat(64));
        let (other_listing, other_order) = ("3".repeat(64), "4".repeat(64));
        let marker = w.atomic_marker(&listing).unwrap();
        let same_input = w.atomic_marker(&other_listing).unwrap();
        assert!(w.owns_atomic_marker(&listing, &marker));
        assert!(!w.owns_atomic_marker(&other_listing, &marker));
        assert!(!w.owns_atomic_marker("bad", &marker));
        w.protect_atomic_order(&order, &listing, &marker, 220)
            .unwrap();
        w.protect_atomic_order(&other_order, &other_listing, &same_input, 230)
            .unwrap();
        assert!(w.has_atomic_order(&order) && w.has_atomic_order(&other_order));
        assert_eq!(w.local_balance().atomic_protected, 5_000_000);
        assert_eq!(w.local_balance().total, 5_000_000);
        assert!(w.atomic_marker(&listing).is_err());
        w.release_atomic_order(&order).unwrap();
        assert!(w.owns_atomic_marker(&other_listing, &same_input));
        assert_eq!(w.local_balance().orchard_spendable, 0);
        assert_eq!(w.atomic_protected_value(), 5_000_000);
        w.data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .orchard_notes[0]
            .spent_in = Some("ab".repeat(32));
        assert!(!w.owns_atomic_marker(&other_listing, &same_input));
        assert_eq!(w.atomic_protected_value(), 0);
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    #[test]
    fn atomic_protection_handles_missing_notes_and_write_failures() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let listing = "1".repeat(64);
        let order = "2".repeat(64);
        let marker = w.atomic_marker(&listing).unwrap();
        let path = w.path.clone();
        // Use a file as the would-be parent directory, forcing storage failure.
        w.path = path.join("impossible.wallet");
        assert!(w
            .protect_atomic_order(&order, &listing, &marker, 220)
            .is_err());
        assert!(!w.has_atomic_order(&order));
        w.path = path.clone();
        let original = w
            .data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .orchard_notes
            .pop()
            .unwrap();
        assert!(!w.owns_atomic_marker(&listing, &marker));
        w.protect_atomic_order(&order, &listing, &marker, 220)
            .unwrap();
        assert!(w.has_atomic_order(&order));
        assert_eq!(w.atomic_protected_value(), 0);
        add_note(&mut w, 42, 7_000_000);
        let (sale, frames) = payments(&order);
        assert!(w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 220)
            .is_err());
        w.data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .orchard_notes
            .push(original);
        assert_eq!(w.atomic_protected_value(), 5_000_000);
        assert_eq!(w.local_balance().orchard_spendable, 7_000_000);
        w.path = path.join("impossible.wallet");
        assert!(w.release_atomic_order(&order).is_err());
        assert_eq!(w.atomic_protected_value(), 5_000_000);
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    #[test]
    fn atomic_previews_enforce_split_marker_and_deadline() {
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        assert!(w.atomic_anchor().is_none());
        w.data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .block_hash = "ab".repeat(32);
        assert_eq!(w.atomic_anchor(), Some("ab".repeat(32)));
        w.node.as_mut().unwrap().best_block_hash = Some("ff".repeat(32));
        assert!(w.atomic_anchor().is_none());
        w.node.as_mut().unwrap().best_block_hash = None;
        let listing = "1".repeat(64);
        let order = "2".repeat(64);
        let (sale, frames) = payments(&order);
        let marker = w.atomic_marker(&listing).unwrap();
        assert!(w.atomic_needs_split(&listing, &marker));
        assert!(
            matches!(w.preview_atomic_reservation(&frames, &listing, &marker),
            Err(WalletError::Refused(ref s)) if s == "Split Orchard funds before reserving")
        );
        let split = w.preview_atomic_split().unwrap();
        assert_eq!(split.kind, "shielded");
        assert_eq!(split.to, w.unified_address().unwrap().address);
        assert_eq!(split.memo, None);
        assert_eq!(split.amount, 100_000);
        assert!(split.change >= 50_000);
        assert_eq!(split.total_in, split.amount + split.fee + split.change);
        assert!(w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 204)
            .is_err());
        assert!(w
            .preview_atomic_purchase(&sale, &[], &listing, &marker, &order, 220)
            .is_err());
        assert!(w
            .preview_atomic_purchase(&sale, &frames, &listing, &order, &order, 220)
            .is_err());
        assert!(w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &listing, 220)
            .is_err());
        let mut bad_frames = frames.clone();
        bad_frames[0].amount = tx::DUST;
        assert!(w
            .preview_atomic_purchase(&sale, &bad_frames, &listing, &marker, &order, 220)
            .is_err());
        let own = Payment {
            to: split.to,
            ..sale.clone()
        };
        assert!(w
            .preview_atomic_purchase(&own, &frames, &listing, &marker, &order, 220)
            .is_err());

        // Larger note received after making the marker: use it for the fee,
        // spend the original first on purchase, and add more only as needed.
        let nf = w.orchard_notes_now()[0].nullifier.clone();
        w.data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .orchard_notes
            .push(orchard_note(42, 7_000_000, 111));
        assert!(!w.atomic_needs_split(&listing, &marker));
        assert_ne!(marker, w.atomic_marker(&listing).unwrap());
        let reservation = w
            .preview_atomic_reservation(&frames, &listing, &marker)
            .unwrap();
        assert_eq!((reservation.total_in, reservation.amount), (7_000_000, 0));
        let mut p = w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 220)
            .unwrap();
        assert_eq!(p.total_in, 5_000_000);
        assert_eq!(p.expiry_height, 220);
        let state = &w.previews[&p.id];
        let PlanKind::Shielded(plan) = &state.kind else {
            panic!()
        };
        let permit = state.atomic.as_ref().unwrap();
        assert!(permit.authorize(&p, plan, 217, 245).is_err());
        assert!(permit.authorize(&p, plan, 201, 219).is_err());
        p.recipients[0].amount += 1;
        assert!(matches!(w.sign_send(&p), Err(WalletError::PreviewStale(_))));
        let expensive = Payment {
            amount: 5_100_000,
            ..sale.clone()
        };
        let p = w
            .preview_atomic_purchase(&expensive, &frames, &listing, &marker, &order, 999)
            .unwrap();
        assert_eq!((p.inputs, p.orchard_notes, p.total_in), (0, 2, 12_000_000));
        assert!(p.expiry_height < 999);
        assert!(w.data.pending.is_empty());
        let notes = &mut w
            .data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .orchard_notes;
        notes.retain(|n| n.nullifier != nf);
        assert!(
            matches!(w.sign_send(&reservation), Err(WalletError::Refused(ref s)) if s == "Atomic funding note unavailable")
        );
        assert!(matches!(w.sign_send(&p), Err(WalletError::PreviewStale(_))));
        assert!(w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 220)
            .is_err());
        let notes = &mut w
            .data
            .sapling
            .as_mut()
            .unwrap()
            .tip
            .as_mut()
            .unwrap()
            .orchard_notes;
        notes[0].value = 159_999;
        assert!(matches!(
            w.preview_atomic_split(),
            Err(WalletError::InsufficientFunds { .. })
        ));
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }

    /// Synthetic Regtest input only. Exercise the real Orchard prover, local
    /// signer and output recovery. Neither transaction is broadcast.
    #[test]
    fn pin_bid_discloses_only_the_two_immutable_outputs() {
        use orchard::keys::OutgoingViewingKey;
        let _guard = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let listing = "1".repeat(64);
        let order = "2".repeat(64);
        let (sale, frames) = payments(&order);
        let mut comp = sale.clone();
        comp.amount = 200_000;
        let marker = w.atomic_marker(&listing).unwrap();
        w.protect_atomic_order(&order, &listing, &marker, 220)
            .unwrap();
        assert!(w
            .preview_pin_purchase(&sale, &frames, &listing, &marker, &order, 220, Some(&comp))
            .is_err());
        comp.to = encode_orchard_only(
            Network::Regtest,
            &OrchardKeys::from_seed(Network::Regtest, &[66; 64])
                .unwrap()
                .address(1)
                .unwrap(),
        );
        let p = w
            .preview_pin_purchase(&sale, &frames, &listing, &marker, &order, 220, Some(&comp))
            .unwrap();
        assert_eq!(p.amount, sale.amount + comp.amount);
        assert_eq!(p.recipients[1], comp);
        let signed = w.sign_send(&p).unwrap();
        assert!(w.sign_send(&p).is_err());
        let row = w.local_history(10).into_iter().find(|r| r.txid == signed.txid).unwrap();
        assert_eq!(row.net, -((sale.amount + comp.amount + p.fee) as i64));
        assert_eq!(row.counterparties, [sale.to.clone(), comp.to.clone()]);
        let raw = hex::decode(&signed.raw_hex).unwrap();
        let tx = Transaction::read(&raw[..], BranchId::Nu6).unwrap();
        let b = tx.orchard_bundle().unwrap();
        assert!(b
            .recover_outputs_with_ovks(&[OutgoingViewingKey::from(atomic_sale_key(&order))])
            .is_empty());
        let disclosed = b.recover_outputs_with_ovks(&[OutgoingViewingKey::from(atomic_sale_key(
            &format!("PIN1:{order}"),
        ))]);
        assert_eq!(disclosed.len(), 2);
        for pay in [sale, comp] {
            let to = crate::shield::orchard_receiver(Network::Regtest, &pay.to).unwrap();
            assert!(disclosed.iter().any(|(_, _, n, a, m)| *a == to
                && n.value().inner() == pay.amount
                && crate::sapling::memo_text(&hex::encode(m)) == pay.memo));
        }
        assert_eq!(
            b.recover_outputs_with_ovks(&w.view.orchard_ovks()).len(),
            frames.len() + 1
        );
        let mut other = signed.clone();
        other.preview.memo = Some(format!("ZID2:{}", "3".repeat(64)));
        assert!(w.discard_unpublished_pin(&other).is_err());
        let mut altered = signed.clone();
        altered.raw_hex.push_str("00");
        assert!(w.discard_unpublished_pin(&altered).is_err());
        // Simulate a record already authorized for rebroadcast.
        let i = w.data.pending.iter().position(|p| p.txid == signed.txid).unwrap();
        w.data.pending[i].raw_hex = signed.raw_hex.clone();
        assert!(w.discard_unpublished_pin(&signed).is_err());
        w.data.pending[i].raw_hex.clear();
        w.discard_unpublished_pin(&signed).unwrap();
        assert!(w.discard_unpublished_pin(&signed).is_err());
        assert!(w.has_atomic_order(&order));
        assert!(w.atomic_protected_value() > 0);
    }

    #[test]
    fn atomic_sign_and_recover_sale_offline() {
        use orchard::keys::OutgoingViewingKey;
        let _g = crate::params::REGTEST_TEST_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let listing = "1".repeat(64);
        let order = "2".repeat(64);
        let (sale, frames) = payments(&order);
        let sale_key = OutgoingViewingKey::from(atomic_sale_key(&order));
        let dir = tempfile::tempdir().unwrap();
        let mut w = social_test_wallet(dir.path());
        let marker = w.atomic_marker(&listing).unwrap();
        w.protect_atomic_order(&order, &listing, &marker, 220)
            .unwrap();
        let p = w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 220)
            .unwrap();
        assert_eq!(p.kind, "atomic");
        assert_eq!(p.to, sale.to);
        assert_eq!(p.memo, sale.memo);
        assert_eq!(p.recipients[0], sale);
        assert_eq!(p.recipients[1..], frames);
        let signed = w.sign_send(&p).unwrap();
        let b = w.local_balance();
        assert_eq!((b.atomic_protected, b.orchard_spendable), (0, 0));
        assert_eq!((b.orchard_pending, b.total), (p.change, p.change));
        assert!(w.has_atomic_order(&order));
        assert!(w.sign_send(&p).is_err());
        assert!(w.discard_unpublished_social(&signed).is_err());
        assert!(w.discard_unpublished_pin(&signed).is_err());
        let raw = hex::decode(signed.raw_hex).unwrap();
        let tx = Transaction::read(&raw[..], BranchId::Nu6).unwrap();
        assert_eq!(u32::from(tx.expiry_height()), 220);
        assert!(tx.transparent_bundle().is_none() && tx.sapling_bundle().is_none());
        let bundle = tx.orchard_bundle().unwrap();
        assert!(bundle
            .actions()
            .iter()
            .any(
                |a| atomic_marker_hash(&listing, &hex::encode(a.nullifier().to_bytes())) == marker
            ));
        let exposed = bundle.recover_outputs_with_ovks(std::slice::from_ref(&sale_key));
        assert_eq!(exposed.len(), 1);
        let (_, _, note, address, memo) = &exposed[0];
        assert_eq!(note.value().inner(), sale.amount);
        assert_eq!(
            *address,
            crate::shield::orchard_receiver(Network::Regtest, &sale.to).unwrap()
        );
        assert_eq!(crate::sapling::memo_text(&hex::encode(memo)), sale.memo);
        let private = bundle.recover_outputs_with_ovks(&w.view.orchard_ovks());
        assert_eq!(private.len(), frames.len() + 1);
        assert_eq!(
            private.iter().filter(|o| o.2.value().inner() == 0).count(),
            frames.len()
        );
        assert_eq!(
            private
                .iter()
                .filter(|o| o.2.value().inner() == p.change)
                .count(),
            1
        );

        // Even an identical recipient, value and ZID2 memo stay private when
        // the user chooses an ordinary payment.
        let other = tempfile::tempdir().unwrap();
        let mut normal = social_test_wallet(other.path());
        let p = normal
            .preview_send_shielded(&sale.to, sale.amount, sale.memo.as_deref())
            .unwrap();
        let raw = hex::decode(normal.sign_send(&p).unwrap().raw_hex).unwrap();
        let tx = Transaction::read(&raw[..], BranchId::Nu6).unwrap();
        assert!(tx
            .orchard_bundle()
            .unwrap()
            .recover_outputs_with_ovks(&[sale_key])
            .is_empty());
        crate::params::set_regtest_nu1_height(None);
        crate::params::set_regtest_nu2_height(None);
    }
}
