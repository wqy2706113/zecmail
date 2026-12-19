use super::*;
use shield::{NoteRecKey, PlannedPayment};
use zcash_protocol::memo::MemoBytes;

pub(super) struct Preview {
    id: String,
    at_ms: f64,
    kind: String,
    plan: ShieldedPlan,
    target: u32,
    expiry: u32,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Pending {
    txid: String,
    kind: String,
    plan: ShieldedPlan,
    raw: String,
    target: u32,
    pub(super) expiry: u32,
}

fn address(plan: &ShieldedPlan) -> &str {
    match &plan.recipient {
        Some(Recipient::Orchard { address, .. }) => address,
        _ => "",
    }
}
fn cols(plan: &ShieldedPlan, kind: &str, expiry: u32) -> Value {
    json!({"kind":kind,"to":address(plan),"amount":format_zmr(plan.paid()),"expiry":expiry,
        "fee":format_zmr(plan.fee),"total":format_zmr(plan.paid()+plan.fee),
        "parts":1+plan.more.len()})
}
impl Pending {
    pub(super) fn row(&self) -> Value {
        let mut row = cols(&self.plan, &self.kind, self.expiry);
        row["txid"] = json!(self.txid);
        row
    }
    fn wire(&self) -> Value {
        json!({"raw":self.raw,"txid":self.txid,"expiry":self.expiry})
    }
}

fn payment(address: &str, amount: u64, memo: &str) -> Result<PlannedPayment> {
    require(amount >= tx::DUST, "Minimum payment is 0.00000054 ZMR")?;
    require(
        !memo.contains('\0') && memo.len() <= 512,
        "Memo must be at most 512 UTF-8 bytes without NUL",
    )?;
    let mb = if memo.is_empty() {
        MemoBytes::empty()
    } else {
        MemoBytes::from_bytes(memo.as_bytes()).map_err(|_| "Invalid memo")?
    };
    Ok(PlannedPayment {
        amount,
        recipient: Recipient::Orchard {
            address: address.into(),
            memo_hex: hex::encode(mb.as_array()),
        },
    })
}

impl Session {
    pub(super) fn active(&self, p: &Pending) -> bool {
        let scan = &self.disk.scan;
        scan.scanned_height().is_none_or(|h| h <= p.expiry)
            && !scan.txs.get(&p.txid).is_some_and(|t| t.height.is_some())
    }
    pub(super) fn locked(&self) -> HashSet<&str> {
        self.disk
            .pending
            .iter()
            .filter(|p| self.active(p))
            .flat_map(|p| p.plan.orchard_notes.iter().map(|n| n.nullifier.as_str()))
            .collect()
    }
    fn funds(&self) -> Vec<OrchardNoteRec> {
        let locked = self.locked();
        self.disk
            .scan
            .orchard_notes()
            .iter()
            .filter(|n| {
                n.value > 0
                    && n.spent_in.is_none()
                    && !locked.contains(n.nullifier.as_str())
                    && self.orders.deadline(&n.nullifier).is_none()
            })
            .cloned()
            .collect()
    }
    pub(super) fn check_tip(&self, r: &Value) -> Result<u32> {
        let tip = &r["tip"];
        require(tip["chain"] == NET.node_chain_name(), "Mainnet only")?;
        let h = height(tip, "blocks")?;
        let hash = text(tip, "hash")?;
        let scan = self.disk.scan.tip.as_ref().ok_or("Sync before sending")?;
        require(
            scan.height == h && hex_id(hash) && hash == scan.block_hash,
            "ZSYNC",
        )?;
        Ok(h)
    }
    fn target(&self, r: &Value) -> Result<u32> {
        let h = self.check_tip(r)?;
        require(self.guarded(), "ZSYNC")?;
        require(NET.orchard_at(h + 1), "Orchard is not active")?;
        Ok(h + 1)
    }
    fn fund(&self, target: u32, payments: Vec<PlannedPayment>) -> Result<ShieldedPlan> {
        let mut it = payments.into_iter();
        let first = it.next().ok_or("Missing payment")?;
        let mut plan = ShieldedPlan {
            recipient: Some(first.recipient),
            amount: first.amount,
            more: it.collect(),
            t_inputs: vec![],
            notes: vec![],
            orchard_notes: vec![],
            change: 0,
            fee: 0,
            own_pool: Pool::Orchard,
        };
        let amount = plan.paid();
        let mut notes = self.funds();
        notes.sort_by(|a, b| b.value.cmp(&a.value).then(a.nullifier.cmp(&b.nullifier)));
        let mut total = 0u64;
        for n in notes.into_iter().take(tx::MAX_INPUTS) {
            total = total.checked_add(n.value).ok_or("Invalid note value")?;
            plan.orchard_notes.push(NoteRecKey {
                value: n.value,
                nullifier: n.nullifier,
            });
            plan.change = 0;
            plan.fee =
                shield::zip317_fee(NET, target, &plan.shape()).map_err(|_| "Cannot quote fee")?;
            if amount + plan.fee != total {
                plan.change = 1;
                plan.fee = shield::zip317_fee(NET, target, &plan.shape())
                    .map_err(|_| "Cannot quote change fee")?;
                if amount + plan.fee >= total {
                    continue;
                }
                plan.change = total - amount - plan.fee;
            }
            require(plan.fee <= tx::FEE_CAP, "Fee exceeds wallet cap")?;
            return Ok(plan);
        }
        if self
            .disk
            .scan
            .orchard_notes()
            .iter()
            .any(|n| n.spent_in.is_none() && self.orders.deadline(&n.nullifier).is_some())
        {
            return Err("ZHELD".into());
        }
        Err("Insufficient spendable Orchard funds including fees".into())
    }

    pub(super) fn prepare(&mut self, op: &str, r: &Value) -> Result<Value> {
        self.preview = None;
        let target = self.target(r)?;
        let expiry =
            params::expiry_for(NET, target, false).ok_or("Cannot determine transaction expiry")?;
        let is_mail = op == "mail_preview";
        let kind = if is_mail { "mail" } else { "send" };
        let mut memo = "";
        let payments = if is_mail {
            let (to, frames) = self.compose(r)?;
            frames
                .iter()
                .map(|m| payment(&to, tx::DUST, m))
                .collect::<Result<Vec<_>>>()?
        } else {
            let to = text(r, "to")?.trim();
            shield::orchard_receiver(NET, to)
                .map_err(|_| "Enter a Mainnet address with an Orchard receiver")?;
            let amount = parse_zmr(text(r, "amount")?)
                .map_err(|_| "Invalid ZMR amount. Use up to eight decimal places")?;
            if !r["memo"].is_null() {
                memo = text(r, "memo")?;
            }
            vec![payment(to, amount, memo)?]
        };
        let plan = self.fund(target, payments)?;
        let mut row = cols(&plan, kind, expiry);
        let id = nonce()?;
        row["id"] = json!(id);
        row["memo"] = json!(memo);
        if is_mail {
            row["subject"] = r["subject"].clone();
            row["body"] = r["body"].clone();
        }
        self.preview = Some(Preview {
            id,
            at_ms: js_sys::Date::now(),
            kind: kind.into(),
            target,
            expiry,
            plan,
        });
        Ok(row)
    }

    pub(super) fn confirm(&mut self, r: &Value) -> Result<Value> {
        require(r["approved"] == true, "Explicit approval required")?;
        let target = self.target(r)?;
        let p = self.preview.take().ok_or("Request a new preview")?;
        require(
            p.id == text(r, "id")?
                && target == p.target
                && (0.0..=600_000.0).contains(&(js_sys::Date::now() - p.at_ms)),
            "Preview expired or changed",
        )?;
        let funds = self.funds();
        require(
            p.plan.orchard_notes.iter().all(|k| {
                funds
                    .iter()
                    .any(|n| n.nullifier == k.nullifier && n.value == k.value)
            }),
            "One or more notes are no longer spendable",
        )?;
        let scan = &self.disk.scan;
        // Uses the same Orchard builder, ZIP-317 check and signed-output
        // recovery checks as the native wallet. No transparent signing keys.
        let tx = shield::build(
            NET,
            target,
            p.expiry,
            false,
            &p.plan,
            &[],
            scan.anchor().map_err(|_| "Invalid anchor")?,
            &funds,
            scan.orchard_anchor()
                .map_err(|_| "Invalid Orchard anchor")?,
            &self.sk,
            &self.ok,
            &|_| None,
            None,
        )
        .map_err(|_| "Orchard proving or signature verification failed")?;
        let pending = Pending {
            txid: tx.txid,
            raw: hex::encode(tx.raw),
            target,
            expiry: p.expiry,
            kind: p.kind,
            plan: p.plan,
        };
        let wire = pending.wire();
        self.disk.pending.push(pending);
        Ok(wire)
    }
    pub(super) fn rebroadcast(&self, r: &Value) -> Result<Value> {
        require(r["approved"] == true, "Explicit approval required")?;
        let target = self.target(r)?;
        let id = text(r, "txid")?;
        let p = self
            .disk
            .pending
            .iter()
            .find(|p| p.txid == id && self.active(p))
            .ok_or("No pending transaction")?;
        require(
            p.target <= target && target <= p.expiry,
            "Pending transaction expired",
        )?;
        require(
            p.plan
                .orchard_notes
                .iter()
                .all(|k| self.orders.deadline(&k.nullifier).is_none()),
            "ZHELD",
        )?;
        require(
            p.plan.orchard_notes.iter().all(|k| {
                self.disk.scan.orchard_notes().iter().any(|n| {
                    n.spent_in.is_none() && n.nullifier == k.nullifier && n.value == k.value
                })
            }),
            "One or more pending inputs are unavailable",
        )?;
        let bytes = hex::decode(&p.raw).map_err(|_| "Invalid pending transaction")?;
        let (txid, expiry) = shield::web_verify(
            NET,
            p.target,
            &bytes,
            &p.plan,
            &self.sk,
            &self.ok,
            &self.orders,
        )
        .map_err(|_| "Pending transaction verification failed")?;
        require(
            txid == id && expiry == p.expiry,
            "Pending transaction mismatch",
        )?;
        Ok(p.wire())
    }
}
