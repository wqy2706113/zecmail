//! V2 offers are a seller's standing, signed authorization to transfer
//! one avatar on a verified payment. No asset moves on a hold or local send.
use super::super::{chain, wire};
use super::*;
use zecnero_wallet::wallet::Payment;
use zsocial::Draft;

pub(super) fn depth(net: &str, six: bool) -> u32 {
    match net {
        "regtest" => 2,
        "mainnet" if six => 6,
        _ => 21,
    }
}
pub(super) fn window(net: &str) -> u32 {
    if net == "regtest" {
        60
    } else {
        144
    }
}

pub(super) fn require(v: &Vault, w: &Wallet) -> Result<(), String> {
    if !v.atomic_enabled {
        return Err("Enable atomic orders for this session first".into());
    }
    let state = w.sync_state();
    if !matches!(
        (v.network.as_str(), w.network()),
        ("mainnet", Network::Mainnet)
            | ("testnet", Network::Testnet)
            | ("regtest", Network::Regtest)
    ) || !ready(&v.chain, &v.network)
        || v.chain.tip < origin(w.network())
        || !state.caught_up
        || state.node_tip != Some(v.chain.tip)
        || w.atomic_anchor().as_deref() != Some(v.chain.anchor())
    {
        return Err(HISTORY.into());
    }
    if pending(v) {
        return Err(WAIT.into());
    }
    Ok(())
}

pub(super) fn listing(v: &Vault, w: &Wallet, asset: &str, listing: &str) -> Result<(), String> {
    require(v, w)?;
    let r = Registry::load(&v.chain, &v.network);
    let a = r.assets.get(asset).ok_or(STALE)?;
    let o = a
        .offer
        .as_ref()
        .filter(|o| o.atomic && o.id == listing && o.lock.is_empty())
        .ok_or(STALE)?;
    if a.owner == v.me
        || o.address == w.unified_address().map_err(msg)?.address
        || r.assets.values().any(|x| {
            x.offer
                .as_ref()
                .is_some_and(|active| active.atomic && active.buyer == v.me)
        })
    {
        return Err(STALE.into());
    }
    Ok(())
}

pub fn marker(app: &App, g: u128, asset: &str, id: &str) -> Result<Value, String> {
    refuse_during_setup(app)?;
    app.worker.fresh_round(ROUND_WAIT);
    let wallet = lock_for(&app.wallet, WALLET_WAIT)?;
    let w = wallet.as_ref().ok_or(LOCKED)?;
    let session = lock(&app.social.vault);
    let v = session
        .as_ref()
        .filter(|v| v.generation == g)
        .ok_or(LOCKED)?;
    listing(v, w, asset, id)?;
    let marker = w.atomic_marker(id).map_err(msg)?;
    Ok(json!({"marker":marker,"split":w.atomic_needs_split(id,&marker)}))
}

pub struct SplitQuote {
    pub preview: SendPreview,
    asset: String,
    listing: String,
}

fn validate_split(v: &Vault, w: &Wallet, q: &SplitQuote) -> Result<(), String> {
    split_context(v, w, &q.asset, &q.listing)?;
    let p = &q.preview;
    if p.to != w.unified_address().map_err(msg)?.address
        || p.kind != "shielded"
        || p.amount != 100_000
        || p.change < 50_000
        || p.fee == 0
        || p.inputs != 0
        || p.notes != p.orchard_notes
        || p.orchard_notes == 0
        || !p.recipients.is_empty()
        || p.memo.is_some()
        || p.is_sweep
        || p.total_in.checked_sub(p.change) != p.amount.checked_add(p.fee)
    {
        return Err(STALE.into());
    }
    Ok(())
}
fn split_context(v: &Vault, w: &Wallet, asset: &str, id: &str) -> Result<(), String> {
    if asset == "@pin" && id == "@pin" {
        super::super::promotion::check_sync(v, w)
    } else {
        listing(v, w, asset, id)
    }
}
pub fn split_preview(app: &App, g: u128, asset: &str, id: &str) -> Result<Value, String> {
    refuse_during_setup(app)?;
    app.worker.fresh_round(ROUND_WAIT);
    let mut wallet = lock_for(&app.wallet, WALLET_WAIT)?;
    let w = wallet.as_mut().ok_or(LOCKED)?;
    let mut session = lock(&app.social.vault);
    let v = session
        .as_mut()
        .filter(|v| v.generation == g)
        .ok_or(LOCKED)?;
    split_context(v, w, asset, id)?;
    if let Some(old) = v.z_split.take() {
        w.mail_discard_preview(&old.preview.id);
    }
    let q = SplitQuote {
        preview: w.preview_atomic_split().map_err(msg)?,
        asset: asset.into(),
        listing: id.into(),
    };
    if let Err(e) = validate_split(v, w, &q) {
        w.mail_discard_preview(&q.preview.id);
        return Err(e);
    }
    let p = &q.preview;
    let result = json!({"id":p.id,"asset":asset,"listing":id,"network":v.network,
        "address":p.to,"price":p.amount.to_string(),"fee":p.fee.to_string()});
    v.z_split = Some(q);
    Ok(result)
}
pub fn split_confirm(app: &App, g: u128, id: &str) -> Result<Value, String> {
    refuse_during_setup(app)?;
    app.worker.fresh_round(ROUND_WAIT);
    let (signed, rpc) = {
        let mut wallet = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = wallet.as_mut().ok_or(LOCKED)?;
        let mut session = lock(&app.social.vault);
        let v = session
            .as_mut()
            .filter(|v| v.generation == g)
            .ok_or(LOCKED)?;
        if !v.z_split.as_ref().is_some_and(|q| q.preview.id == id) {
            return Err(STALE.into());
        }
        let q = v.z_split.take().ok_or(STALE)?;
        if let Err(e) = validate_split(v, w, &q) {
            w.mail_discard_preview(id);
            return Err(e);
        }
        let signed = w.sign_send(&q.preview).map_err(msg)?;
        fill_view(&mut lock(&app.view), w);
        w.prepare_broadcast(&signed).map_err(msg)?;
        (signed, w.rpc_config().clone())
    };
    let result = signed.send(&rpc);
    app.worker.wake();
    if result.as_ref().ok() != Some(&signed.txid) {
        return Err("Check wallet history before another split".into());
    }
    Ok(json!({"txid":signed.txid}))
}
fn active(v: &Vault, w: &Wallet, asset: &str, order: &str) -> Result<Offer, String> {
    require(v, w)?;
    if v.chain.growth.payments.contains_key(order) {
        return Err(PAID.into());
    }
    let r = Registry::load(&v.chain, &v.network);
    let a = r.assets.get(asset).ok_or(STALE)?;
    let o = a
        .offer
        .as_ref()
        .filter(|o| {
            o.atomic
                && o.lock == order
                && !order.is_empty()
                && o.buyer == v.me
                && a.owner != v.me
                && (o.pay_from..=o.pay_until).contains(&v.chain.tip)
        })
        .ok_or(STALE)?;
    Ok(o.clone())
}
fn payment(o: &Offer) -> Result<Payment, String> {
    Ok(Payment {
        to: o.address.clone(),
        amount: o.price.parse().map_err(|_| STALE)?,
        memo: Some(format!("ZID2:{}", o.lock)),
    })
}
pub(super) fn verify(
    v: &Vault,
    w: &Wallet,
    asset: &str,
    order: &str,
    e: &Event,
    p: &SendPreview,
) -> Result<(), String> {
    let o = active(v, w, asset, order)?;
    chain::check(v, e)?;
    let sale = payment(&o)?;
    if e.kind != "zsettle2"
        || e.target != asset
        || e.text != o.settlement_text()
        || e.verify(&v.network, zsocial::now()).is_err()
        || p.kind != "atomic"
        || p.memo != sale.memo
        || p.to != sale.to
        || p.amount != sale.amount
        || p.fee == 0
        || p.is_sweep
        || p.inputs != 0
        || p.notes != p.orchard_notes
        || p.orchard_notes == 0
        || p.total_in.checked_sub(p.change) != Some(p.amount.checked_add(p.fee).ok_or(STALE)?)
        || p.expiry_height > o.deadline
        || p.expiry_height < v.chain.tip.saturating_add(5)
        || p.recipients.first() != Some(&sale)
        || p.recipients[1..] != wire::payments(w.network(), e)?
    {
        return Err(STALE.into());
    }
    Ok(())
}
pub(super) fn preview(
    v: &mut Vault,
    w: &mut Wallet,
    asset: &str,
    order: &str,
) -> Result<Value, String> {
    let o = active(v, w, asset, order)?;
    let e = v.publish(Draft {
        kind: "zsettle2".into(),
        target: asset.into(),
        text: o.settlement_text(),
        ..Default::default()
    })?;
    chain::check(v, &e)?;
    let frames = wire::payments(w.network(), &e)?;
    if let Some(old) = v.z_quote.take() {
        w.mail_discard_preview(&old.preview.id);
    }
    let p = w
        .preview_atomic_purchase(&payment(&o)?, &frames, &o.id, &o.marker, order, o.deadline)
        .map_err(msg)?;
    if let Err(err) = verify(v, w, asset, order, &e, &p) {
        w.mail_discard_preview(&p.id);
        return Err(err);
    }
    let out = json!({"atomic":true,"id":p.id,"network":v.network,"order":order,"asset":asset,
        "address":p.to,"price":o.price,"fee":p.fee.to_string(),"listing":o.id,
        "deadline":o.deadline,"expiry":p.expiry_height,"memo":p.memo,"depth":o.depth});
    v.z_quote = Some(PaymentQuote {
        preview: p,
        asset: asset.into(),
        order: order.into(),
        settlement: Some(e),
    });
    Ok(out)
}
