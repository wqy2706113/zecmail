//! Generated public chain reader, independent of the private wallet.
use crate::{params::Network, sapling::{parse_block, BlockHeader}, shield::MAX_TX_BYTES};
use zcash_primitives::transaction::Transaction;
use zsocial::{Event, Media, Profile, MAX_WIRE};
use crate::mail_identity::ZMailProof;
use orchard::{keys::IncomingViewingKey, note::ExtractedNoteCommitment, Address};
use ring::digest::{digest, SHA256, SHA512};
use std::collections::HashSet;
const PREFIX: &str = "ZSOCIAL1:";
const MAX_PARTS: usize = 40;
const BODY_BYTES: usize = 512 - PREFIX.len() - "00:01:".len();

fn name(network: Network) -> &'static str {
    match network {
        Network::Mainnet => "mainnet",
        Network::Testnet => "testnet",
        Network::Regtest => "regtest",
    }
}

fn channel(network: Network) -> Result<IncomingViewingKey, String> {
    let domain = format!("Zecnero/ZSOCIAL1/Orchard/incoming/{}", name(network));
    let mut bytes = [0; 64];
    bytes.copy_from_slice(digest(&SHA512, domain.as_bytes()).as_ref());
    // dk || little-endian ivk. Keep the latter below 2^254 and let Orchard
    // check the nonzero field encoding. This is a public constant per chain.
    bytes[63] &= 0x3f;
    Option::from(IncomingViewingKey::from_bytes(&bytes))
        .ok_or_else(|| "Invalid public channel".into())
}

// The transport drops object field names. Event::verify still uses the
// original canonical ZSOCIAL1 signing bytes, identical across transports.
fn encode(e: &Event) -> Result<String, String> {
    serde_json::to_string(&(
        e.version,
        &e.network,
        &e.author,
        e.created,
        e.seq,
        &e.kind,
        &e.target,
        &e.text,
        &e.media,
        &e.profile,
        &e.id,
        &e.signature,
    ))
    .map_err(|_| "Invalid community encoding".into())
}

fn decode(raw: &str) -> Option<Event> {
    type Fields = (
        u8,
        String,
        String,
        u64,
        u64,
        String,
        String,
        String,
        Vec<Media>,
        Option<Profile>,
        String,
        String,
    );
    let (version, network, author, created, seq, kind, target, text, media, profile, id, signature) =
        serde_json::from_str::<Fields>(raw).ok()?;
    Some(Event {
        version,
        network,
        author,
        created,
        seq,
        kind,
        target,
        text,
        media,
        profile,
        id,
        signature,
    })
}

fn fragments(mut raw: &str) -> Result<Vec<&str>, String> {
    if raw.is_empty() || raw.len() > MAX_WIRE {
        return Err("Invalid community event length".into());
    }
    let mut parts = Vec::new();
    while !raw.is_empty() {
        if parts.len() >= MAX_PARTS {
            return Err("Too many community outputs".into());
        }
        let mut end = raw.len().min(BODY_BYTES);
        while !raw.is_char_boundary(end) {
            end -= 1;
        }
        parts.push(&raw[..end]);
        raw = &raw[end..];
    }
    Ok(parts)
}

fn two_digits(s: &str) -> Option<usize> {
    (s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

// Orchard output order is randomized. A call covers exactly one transaction.
// Reject ambiguous, duplicate or partial sets, even if the remaining bytes
// would happen to reconstruct a signed event.
fn assemble(
    network: Network,
    public: &IncomingViewingKey,
    outputs: impl IntoIterator<Item = (Address, [u8; 512])>,
    at: u64,
) -> Option<Event> {
    let mut parts = Vec::<String>::new();
    let mut bytes = 0;
    for (receiver, memo) in outputs {
        let raw = std::str::from_utf8(&memo).ok()?.trim_end_matches('\0');
        let mut fields = raw.strip_prefix(PREFIX)?.splitn(3, ':');
        let index = two_digits(fields.next()?)?;
        let total = two_digits(fields.next()?)?;
        let body = fields.next()?;
        bytes += body.len();
        if index >= total || total > MAX_PARTS || body.is_empty() || bytes > MAX_WIRE {
            return None;
        }
        if parts.is_empty() {
            parts.resize(total, String::new());
        }
        if total != parts.len()
            || !parts[index].is_empty()
            || receiver != public.address_at(index as u32)
        {
            return None;
        }
        parts[index].push_str(body);
    }
    if parts.is_empty() || parts.iter().any(String::is_empty) {
        return None;
    }
    let text = parts.concat();
    if fragments(&text).ok()? != parts {
        return None;
    }
    let event = decode(&text)?;
    if encode(&event).ok()? != text {
        return None;
    }
    event.verify(name(network), at).ok()?;
    valid_profile(&event).then_some(event)
}

// Bind the transaction list to the header supplied by the node. The caller
// separately checks the chain and cursor. This does not validate proof of work.
fn merkle_root(mut layer: Vec<[u8; 32]>) -> Option<[u8; 32]> {
    while layer.len() > 1 {
        let n = layer.len();
        for i in (0..n).step_by(2) {
            let left = layer[i];
            let right = layer[(i + 1).min(n - 1)];
            if i + 1 < n && left == right {
                return None;
            }
            let mut pair = [0; 64];
            pair[..32].copy_from_slice(&left);
            pair[32..].copy_from_slice(&right);
            layer[i / 2].copy_from_slice(digest(&SHA256, digest(&SHA256, &pair).as_ref()).as_ref());
        }
        layer.truncate(n.div_ceil(2));
    }
    layer.pop()
}

pub fn read_block(
    height: u32,
    raw: &[u8],
) -> Result<(BlockHeader, usize, Vec<(String, Event)>), String> {
    let network = Network::Mainnet;
    // parse_block allocates the solution from its CompactSize. Only an empty
    // solution is legal here. Reject any other encoding before parsing.
    if raw.len() > MAX_TX_BYTES as usize || raw.get(140) != Some(&0) {
        return Err("Invalid Zecnero block size or solution".into());
    }
    let (header, txs) = parse_block(raw).map_err(|_| "Malformed Zecnero block")?;
    // Zecnero v5 coinbase expiry commits to its block height. Bind the
    // caller's height to the bytes before labeling any public event.
    let first = txs.first().ok_or("Missing coinbase")?;
    if height == 0 || u32::from(first.expiry_height()) != height
        || !first.transparent_bundle().is_some_and(|b| b.is_coinbase())
        || txs.iter().skip(1).any(|tx| tx.transparent_bundle().is_some_and(|b| b.is_coinbase()))
        || txs.iter().any(|tx| tx.version() != crate::params::TX_VERSION
            || tx.consensus_branch_id() != crate::params::branch_id_for(network, height)) {
        return Err("Invalid mainnet block height, branch or coinbase".into());
    }
    let tx_count = txs.len();
    let root = merkle_root(txs.iter().map(|tx| tx.txid().into()).collect())
        .ok_or("Invalid transaction tree")?;
    if root != raw[36..68] {
        return Err("Block transaction root mismatch".into());
    }
    let public = channel(network)?;
    let at = u64::from(header.time);
    let mut seen = HashSet::new();
    let mut events = Vec::new();
    for tx in txs {
        if let Some(event) = read_event(network, &public, &tx, at) {
            if seen.insert(event.id.clone()) {
                events.push((tx.txid().to_string(), event));
            }
        }
    }
    Ok((header, tx_count, events))
}

fn read_event(
    network: Network,
    public: &IncomingViewingKey,
    tx: &Transaction,
    at: u64,
) -> Option<Event> {
    let bundle = tx.orchard_bundle()?;
    let outputs = bundle
        .decrypt_outputs_with_keys(std::slice::from_ref(public))
        .into_iter()
        .filter_map(|(i, _, note, addr, memo)| {
            let action = bundle.actions().get(i)?;
            (note.value().inner() == 0
                && note.recipient() == addr
                && ExtractedNoteCommitment::from(note.commitment()) == *action.cmx())
            .then_some((addr, memo))
        });
    let event = assemble(network, public, outputs, at)?;
    if event.kind == "zsettle2" && !purchase_matches(network, tx, &event) {
        return None;
    }
    if event.kind == "pinpay" {
        return None;
    }
    Some(event)
}

// A signed text alone cannot convey ownership. The same transaction must
// consume the buyer's reserved note and pay the exact order in Orchard.
fn purchase_matches(network: Network, tx: &Transaction, e: &Event) -> bool {
    let fields: Vec<_> = e.text.split('|').collect();
    let [listing, order, marker, price, address, deadline] = fields.as_slice() else {
        return false;
    };
    let Ok(limit) = deadline.parse::<u32>() else {
        return false;
    };
    let expiry = u32::from(tx.expiry_height());
    if expiry == 0
        || expiry > limit
        || tx.transparent_bundle().is_some()
        || tx.sapling_bundle().is_some()
    {
        return false;
    }
    let Some(b) = tx.orchard_bundle() else {
        return false;
    };
    if !b
        .actions()
        .iter()
        .any(|a| atomic_marker_hash(listing, &hex::encode(a.nullifier().to_bytes())) == *marker)
    {
        return false;
    }
    let Ok(to) = crate::shield::orchard_receiver(network, address) else {
        return false;
    };
    let ovk = orchard::keys::OutgoingViewingKey::from(atomic_sale_key(order));
    let rows = b.recover_outputs_with_ovks(&[ovk]);
    let [(idx, _, note, recipient, memo)] = rows.as_slice() else {
        return false;
    };
    let mut tag = [0u8; 512];
    let text = format!("ZID2:{order}");
    if text.len() > tag.len() {
        return false;
    }
    tag[..text.len()].copy_from_slice(text.as_bytes());
    *recipient == to
        && note.recipient() == to
        && note.value().inner().to_string() == *price
        && *memo == tag
        && ExtractedNoteCommitment::from(note.commitment()) == *b.actions()[*idx].cmx()
}

fn valid_profile(e: &Event) -> bool {
    if e.kind == "zbind" {
        return valid_binding(e);
    }
    if matches!(e.kind.as_str(), "zask" | "zlist2") {
        let network = match e.network.as_str() {
            "mainnet" => Network::Mainnet,
            "testnet" => Network::Testnet,
            "regtest" => Network::Regtest,
            _ => return false,
        };
        return e
            .z_listing()
            .is_some_and(|(_, to, _)| valid_tip_address(network, to));
    }
    let Some(p) = &e.profile else { return true };
    let network = match e.network.as_str() {
        "mainnet" => Network::Mainnet,
        "testnet" => Network::Testnet,
        "regtest" => Network::Regtest,
        _ => return false,
    };
    if !p.tip.is_empty() && !valid_tip_address(network, &p.tip) {
        return false;
    }
    if p.mail.is_empty() {
        return true;
    }
    serde_json::from_str::<crate::mail_identity::IdentityCard>(&p.mail).is_ok_and(|card| {
        card.payload.network == e.network
            && crate::mail_identity::verify_card(&card).is_ok()
    })
}

pub(crate) fn valid_tip_address(network: Network, address: &str) -> bool {
    address.len() <= 1024
        && address == address.trim()
        && crate::orchard_pool::decode_unified(network, address)
            .is_ok_and(|ua| ua.is_some_and(|r| r.orchard.is_some()))
}

pub(crate) fn valid_binding(e: &Event) -> bool {
    if e.kind != "zbind" || e.profile.is_some() || !e.media.is_empty() || e.text.len() > 256 {
        return false;
    }
    let Ok(proof) = serde_json::from_str::<ZMailProof>(&e.text) else {
        return false;
    };
    serde_json::to_string(&proof).is_ok_and(|canonical| canonical == e.text)
        && proof.verify(&e.network, &e.author, &e.target)
}

mod recovery {
use sha2::{Digest, Sha256};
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

}
pub(crate) use recovery::{atomic_marker_hash, atomic_sale_key};
