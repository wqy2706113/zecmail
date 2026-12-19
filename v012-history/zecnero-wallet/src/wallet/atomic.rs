//! Orchard-only market previews. The caller verifies the public order and its
//! ownership history. The wallet binds the selected input, sale and expiry to
//! one signed transaction. Previewing never reserves funds or broadcasts.
use super::*;
use crate::orchard_pool::OrchardNoteRec;
use crate::shield::{PlannedPayment, Pool, Recipient, ShieldedPlan};
use sha2::{Digest, Sha256};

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

/// This value can only be created by the dedicated purchase preview. It is
/// stored privately under the preview id and consumed once when signing.
pub(super) struct Sale {
    order: String,
    required_nf: String,
    deadline: u32,
}

impl Sale {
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
            || plan
                .more
                .iter()
                .any(|p| p.amount != 0 || !matches!(p.recipient, Recipient::Orchard { .. }))
            || preview.memo != Some(format!("ZID2:{}", self.order))
        {
            return Err(WalletError::PreviewStale(
                "atomic payment does not match order".into(),
            ));
        }
        check_expiry(target, expiry)?;
        Ok((expiry, Some(&self.order)))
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

    fn check_atomic_wallet(&self) -> Result<()> {
        self.require_spend("atomic orders require a spending wallet")?;
        self.check_send_gate()?;
        if !self.orchard_active() {
            return Err(self.refuse_orchard_before_nu1("atomic orders"));
        }
        Ok(())
    }

    /// Select the largest currently spendable positive Orchard note. This
    /// commitment does not lock it. A spend elsewhere invalidates the marker.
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
        planned.insert(
            0,
            PlannedPayment {
                recipient,
                amount: sale.amount,
            },
        );
        self.sync_if_auto()?;
        self.check_atomic_wallet()?;
        let notes = self.orchard_notes_now();
        let required = find_marker(&notes, listing, marker)?;
        let plan = self.fund_with_constraints(&[], &[], &notes, planned, Some(required), 0)?;
        let target = self.chain_tip() + 1;
        let expiry = self.shielded_expiry_for(target, &plan)?.min(deadline);
        check_expiry(target, expiry)?;
        let mut p = self.make_shielded_preview(&sale.to, plan, "atomic", false)?;
        p.expiry_height = expiry;
        p.recipients = std::iter::once(sale.clone())
            .chain(frames.iter().cloned())
            .collect();
        let state = self.previews.get_mut(&p.id).expect("new preview");
        state.preview = p.clone();
        state.atomic = Some(Sale {
            order: order.into(),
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
        let p = w
            .preview_atomic_purchase(&sale, &frames, &listing, &marker, &order, 220)
            .unwrap();
        assert_eq!(p.kind, "atomic");
        assert_eq!(p.to, sale.to);
        assert_eq!(p.memo, sale.memo);
        assert_eq!(p.recipients[0], sale);
        assert_eq!(p.recipients[1..], frames);
        let signed = w.sign_send(&p).unwrap();
        assert!(w.sign_send(&p).is_err());
        assert!(w.discard_unpublished_social(&signed).is_err());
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
