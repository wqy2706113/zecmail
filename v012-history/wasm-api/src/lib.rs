//! JSON API intended for a dedicated, local Web Worker. No RPC, web storage,
//! clipboard or DOM access. JavaScript encrypts save data before persistence.
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashSet},
};
use wasm_bindgen::prelude::*;
use zecnero_wallet::{
    format_zmr,
    keys::SeedPhrase,
    mail_identity::{self, IdentityCard},
    mail_message::{self, MailPayload, SignedMail},
    orchard_pool::{self, OrchardKeys, OrchardNoteRec},
    params, parse_zmr,
    reservations::Reservations,
    sapling::{self, SaplingKeys, SaplingState},
    shield::{self, Pool, Recipient, ShieldedPlan},
    tx,
    viewkey::ViewingKeys,
    Network,
};
use zeroize::{Zeroize, Zeroizing};

mod mail;
mod pay;
#[path = "../../zecnero-wallet-gui/src-tauri/src/mail/protocol.rs"]
mod protocol;
mod public;

type Result<T> = std::result::Result<T, String>;
const NET: Network = Network::Mainnet;

fn require(ok: bool, reason: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(reason.into())
    }
}
fn text<'a>(v: &'a Value, name: &str) -> Result<&'a str> {
    v[name]
        .as_str()
        .ok_or_else(|| format!("Missing string field {name}"))
}
fn height(v: &Value, name: &str) -> Result<u32> {
    v[name]
        .as_u64()
        .filter(|h| *h < 500_000_000)
        .map(|h| h as u32)
        .ok_or_else(|| "Invalid block height".into())
}
fn birthday(v: &Value) -> Result<u32> {
    let h = height(v, "birthday")?;
    require(h > 0, "Birthday must be at least 1")?;
    Ok(h)
}
fn hex_id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn nonce() -> Result<String> {
    let mut id = [0u8; 16];
    rand::rngs::OsRng
        .try_fill_bytes(&mut id)
        .map_err(|_| "Secure randomness unavailable")?;
    Ok(hex::encode(id))
}

#[derive(Serialize, Deserialize)]
struct Disk {
    version: u8,
    phrase: String,
    alias: Option<String>,
    scan: SaplingState,
    pending: Vec<pay::Pending>,
}

impl Drop for Disk {
    fn drop(&mut self) {
        self.phrase.zeroize();
    }
}

struct Session {
    disk: Disk,
    sk: SaplingKeys,
    ok: OrchardKeys,
    viewkeys: ViewingKeys,
    address: String,
    mailseed: Zeroizing<[u8; 32]>,
    preview: Option<pay::Preview>,
    // Never load protection state from a backup, forum cache or UI message.
    orders: Reservations,
    checked: bool,
}

impl Session {
    fn open(disk: Disk) -> Result<Self> {
        require(
            disk.version == 1 && disk.scan.birthday > 0 && disk.scan.birthday < 500_000_000,
            "Unsupported wallet format",
        )?;
        params::check_linked_constants().map_err(|_| "Wrong network constants")?;
        let seed = SeedPhrase::parse(&disk.phrase)
            .map_err(|_| "Invalid recovery phrase")?
            .to_seed();
        let sk = SaplingKeys::from_seed(NET, &seed[..]);
        let ok = OrchardKeys::from_seed(NET, &seed[..]).map_err(|_| "Cannot derive account")?;
        let address = orchard_pool::encode_unified(
            NET,
            &ok.address(0).map_err(|_| "Cannot derive address")?,
            None,
            None,
        )
        .map_err(|_| "Cannot encode address")?;
        let viewkeys = ViewingKeys::orchard_only(ok.fvk.clone());
        // Match the native wallet's mail_derive_key("identity-signing") exactly.
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &seed[..]);
        let mut mailseed = Zeroizing::new([0u8; 32]);
        mailseed.copy_from_slice(
            ring::hmac::sign(&key, b"ZecMail/v1/mainnet/identity-signing").as_ref(),
        );
        Ok(Self {
            disk,
            sk,
            ok,
            viewkeys,
            address,
            mailseed,
            preview: None,
            orders: Reservations::default(),
            checked: false,
        })
    }
    fn invalidate(&mut self) {
        self.checked = false;
        self.preview = None;
    }
    fn guarded(&self) -> bool {
        self.checked
            && self
                .disk
                .scan
                .tip
                .as_ref()
                .is_some_and(|t| self.orders.current(t.height, &t.block_hash))
    }
    fn guard_cursor(&self) -> Value {
        let (height, hash) = self.orders.cursor();
        json!({"height":height,"hash":hash,"ready":self.guarded()})
    }
    fn cursor(&self) -> Value {
        match &self.disk.scan.tip {
            Some(t) => json!({"height":t.height,"hash":t.block_hash}),
            None => json!({"height":null,"hash":null}),
        }
    }
    fn history(&self) -> Vec<Value> {
        let state = &self.disk.scan;
        let mut totals: BTreeMap<&str, (i64, String)> = BTreeMap::new();
        for n in state.orchard_notes() {
            let row = totals.entry(&n.txid).or_default();
            row.0 += n.value as i64;
            if !n.internal && row.1.is_empty() {
                if let Some(m) = sapling::memo_text(&n.memo).filter(|m| !m.starts_with("ZMAIL1:")) {
                    row.1 = m;
                }
            }
            if let Some(spent) = &n.spent_in {
                totals.entry(spent).or_default().0 -= n.value as i64;
            }
        }
        let mut rows = totals
            .into_iter()
            .filter_map(|(txid, (net, memo))| {
                let t = state.txs.get(txid)?;
                let signed = format!(
                    "{}{}",
                    if net < 0 { "-" } else { "" },
                    format_zmr(net.unsigned_abs())
                );
                Some(json!({"txid":txid,"height":t.height,"time":t.time,"net":signed,"memo":memo}))
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(|t| std::cmp::Reverse(t["height"].as_u64()));
        rows.truncate(300);
        rows
    }
    fn view(&self) -> Result<Value> {
        let state = &self.disk.scan;
        let cursor = self.cursor();
        let locked = self.locked();
        let mut balance = 0u64;
        let mut available = 0u64;
        let ready = self.guarded();
        let mut reserved = 0;
        let mut until = None::<u32>;
        for n in state
            .orchard_notes()
            .iter()
            .filter(|n| n.spent_in.is_none())
        {
            balance = balance.checked_add(n.value).ok_or("Invalid amount")?;
            if let Some(deadline) = self.orders.deadline(&n.nullifier) {
                reserved += n.value;
                until = Some(until.unwrap_or_default().max(deadline));
            } else if !locked.contains(n.nullifier.as_str()) {
                available += n.value;
            }
        }
        require(
            balance <= zcash_protocol::value::MAX_MONEY,
            "Invalid wallet balance",
        )?;
        let pending: Vec<_> = self
            .disk
            .pending
            .iter()
            .filter(|p| self.active(p))
            .map(|p| p.row())
            .collect();
        Ok(json!({"address":self.address,"balance":format_zmr(balance),
            "locked":format_zmr(balance-available),
            "spendable":format_zmr(if ready { available } else { 0 }),
            "protection":{"ready":ready,"height":self.orders.cursor().0,
                "reserved":format_zmr(reserved),"until":until},
            "birthday":state.birthday,"height":cursor["height"],"hash":cursor["hash"],
            "history":self.history(),"inbox":self.inbox(),"identity":self.identity()?,
            "pending":pending}))
    }

    fn command(&mut self, op: &str, r: &Value) -> Result<Value> {
        match op {
            "save" => serde_json::to_string(&self.disk)
                .map(Value::String)
                .map_err(|_| "Wallet serialization failed".into()),
            "view" => self.view(),
            "guard_begin" | "guard_reset" => {
                self.invalidate();
                if op == "guard_reset" {
                    self.orders = Reservations::default();
                }
                Ok(self.guard_cursor())
            }
            "guard_block" => {
                self.invalidate();
                let h = height(r, "height")?;
                require(
                    self.disk.scan.scanned_height().is_some_and(|n| h <= n),
                    "ZSYNC",
                )?;
                let raw = text(r, "raw")?;
                require(raw.len() <= 4_000_000, "ZSYNC")?;
                let bytes = hex::decode(raw).map_err(|_| "ZSYNC")?;
                self.orders.push(h, &bytes).map_err(|_| "ZSYNC")?;
                Ok(self.guard_cursor())
            }
            "guard_check" => {
                self.invalidate();
                let h = self.check_tip(r)?;
                require(self.orders.current(h, text(&r["tip"], "hash")?), "ZSYNC")?;
                // A restored note's claimed nullifier cannot be used to hide
                // a reservation, even temporarily when computing a quote.
                for n in self
                    .disk
                    .scan
                    .orchard_notes()
                    .iter()
                    .filter(|n| n.spent_in.is_none() && n.value != 0)
                {
                    let note = n.note().map_err(|_| "ZNOTE")?;
                    require(
                        hex::encode(note.nullifier(&self.ok.fvk).to_bytes()) == n.nullifier,
                        "ZNOTE",
                    )?;
                }
                self.checked = true;
                Ok(self.guard_cursor())
            }
            "init" => {
                require(self.disk.scan.tip.is_none(), "Scan already initialized")?;
                let h = self.disk.scan.birthday - 1;
                let hash = text(r, "hash")?;
                let tree = &r["tree"];
                require(
                    hex_id(hash)
                        && tree.is_object()
                        && tree
                            .get("height")
                            .is_none_or(|v| v.as_u64() == Some(h as u64))
                        && tree.get("hash").is_none_or(|v| v.as_str() == Some(hash)),
                    "Tree checkpoint does not match the requested block",
                )?;
                self.disk.scan =
                    sapling::web_init(h + 1, hash, tree).map_err(|_| "Invalid initial tree")?;
                self.invalidate();
                Ok(self.cursor())
            }
            "block" => {
                self.invalidate();
                let h = height(r, "height")?;
                require(
                    self.disk
                        .scan
                        .scanned_height()
                        .and_then(|v| v.checked_add(1))
                        == Some(h),
                    "Blocks must be applied in order",
                )?;
                let raw = text(r, "raw")?;
                require(raw.len() <= 8_000_000, "Block too large")?;
                let bytes = hex::decode(raw).map_err(|_| "Invalid block hex")?;
                sapling::web_apply(&mut self.disk.scan, &self.viewkeys, &bytes)
                    .map_err(|_| "Block validation failed. Check the previous hash or rewind.")?;
                self.disk
                    .pending
                    .retain(|p| h <= p.expiry.saturating_add(sapling::REORG_DEPTH));
                Ok(self.cursor())
            }
            "rewind" => {
                let scan = &mut self.disk.scan;
                if let Some(old) = scan.history.pop_back() {
                    scan.txs
                        .retain(|_, t| t.height.is_some_and(|h| h <= old.height));
                    scan.note_blocks.retain(|h, _| *h <= old.height);
                    scan.tip = Some(old);
                } else {
                    *scan = SaplingState::new(scan.birthday);
                }
                self.orders = Reservations::default();
                self.invalidate();
                Ok(self.cursor())
            }
            "rescan" => {
                self.disk.scan = SaplingState::new(birthday(r)?);
                self.orders = Reservations::default();
                self.invalidate();
                self.view()
            }
            "identity" => {
                require(
                    self.disk.alias.is_none(),
                    "This wallet already has a mail identity",
                )?;
                let alias = text(r, "alias")?.trim();
                require(mail_identity::validate_alias(alias), "Invalid mail alias")?;
                self.disk.alias = Some(alias.into());
                self.view()
            }
            "preview" | "mail_preview" => self.prepare(op, r),
            "confirm" => self.confirm(r),
            "rebroadcast" => self.rebroadcast(r),
            "cancel" => {
                self.preview = None;
                Ok(json!(true))
            }
            _ => Err("Unknown wallet operation".into()),
        }
    }
}

thread_local! { static SESSION:RefCell<Option<Session>>=const {RefCell::new(None)}; }

fn handle(r: &Value) -> Result<Value> {
    let op = text(r, "op")?;
    SESSION.with(|slot| {
        let mut session = slot.try_borrow_mut().map_err(|_| "Wallet busy")?;
        match op {
            "lock" => {
                *session = None;
                Ok(json!(true))
            }
            "create" | "restore" | "unlock" => {
                require(session.is_none(), "Lock the current wallet first")?;
                let disk = if op == "unlock" {
                    serde_json::from_str::<Disk>(text(r, "data")?)
                        .map_err(|_| "Invalid wallet data")?
                } else {
                    let birthday = birthday(r)?;
                    let phrase = if op == "create" {
                        SeedPhrase::generate()
                    } else {
                        SeedPhrase::parse(text(r, "phrase")?)
                            .map_err(|_| "Invalid recovery phrase")?
                    };
                    Disk {
                        version: 1,
                        phrase: phrase.phrase().into(),
                        alias: None,
                        scan: SaplingState::new(birthday),
                        pending: vec![],
                    }
                };
                let opened = Session::open(disk)?;
                let view = opened.view()?;
                let result = if op == "create" {
                    json!({"phrase":opened.disk.phrase,"view":view})
                } else {
                    view
                };
                *session = Some(opened);
                Ok(result)
            }
            _ => session.as_mut().ok_or("Wallet locked")?.command(op, r),
        }
    })
}

#[wasm_bindgen]
pub fn dispatch(request: &str) -> String {
    let result = serde_json::from_str::<Value>(request)
        .map_err(|_| "Invalid wallet request".to_string())
        .and_then(|mut r| {
            let out = handle(&r);
            for field in ["data", "phrase", "memo", "body", "subject"] {
                if let Some(Value::String(s)) = r.get_mut(field) {
                    s.zeroize();
                }
            }
            out
        });
    match result {
        Ok(v) => json!({"ok":true,"result":v}),
        Err(e) => json!({"ok":false,"error":e}),
    }
    .to_string()
}
