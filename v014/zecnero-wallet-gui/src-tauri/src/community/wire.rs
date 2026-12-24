//! Public ZSOCIAL1 transport. No wallet key, spend authority or private mail
//! is used to address or read this channel. Never send value to its receivers.
use orchard::{keys::IncomingViewingKey, note::ExtractedNoteCommitment, Address};
use ring::digest::{digest, SHA256, SHA512};
use std::collections::HashSet;
use zecnero_wallet::{
    orchard_pool::encode_unified,
    params::Network,
    sapling::{parse_block, BlockHeader},
    shield::MAX_TX_BYTES,
    wallet::Payment,
};
use zsocial::{Event, Media, Profile, MAX_WIRE};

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

pub(super) fn payments(network: Network, event: &Event) -> Result<Vec<Payment>, String> {
    event.verify(name(network), zsocial::now())?;
    if !super::valid_profile(event) {
        return Err("Invalid public profile".into());
    }
    let public = channel(network)?;
    let text = encode(event)?;
    let parts = fragments(&text)?;
    let count = parts.len();
    parts
        .into_iter()
        .enumerate()
        .map(|(i, body)| {
            let to = encode_unified(network, &public.address_at(i as u32), None, None)
                .map_err(|_| "Invalid Orchard receiver")?;
            Ok(Payment {
                to,
                amount: 0,
                memo: Some(format!("{PREFIX}{i:02}:{count:02}:{body}")),
            })
        })
        .collect()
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
    super::valid_profile(&event).then_some(event)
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

pub(super) fn read_block(
    network: Network,
    raw: &[u8],
) -> Result<(BlockHeader, usize, Vec<(String, Event)>), String> {
    // parse_block allocates the solution from its CompactSize. Only an empty
    // solution is legal here. Reject any other encoding before parsing.
    if raw.len() > MAX_TX_BYTES as usize || raw.get(140) != Some(&0) {
        return Err("Invalid Zecnero block size or solution".into());
    }
    let (header, txs) = parse_block(raw).map_err(|_| "Malformed Zecnero block")?;
    let tx_count = txs.len();
    let root = merkle_root(txs.iter().map(|tx| tx.txid().into()).collect())
        .ok_or("Invalid transaction tree")?;
    if root != raw[36..68] {
        return Err("Block transaction root mismatch".into());
    }
    let public = channel(network)?;
    // Regtest's generatetoaddress advances median time from genesis even
    // when the host clock is months later. Only use wall time on that chain.
    let at = if network == Network::Regtest {
        zsocial::now()
    } else {
        u64::from(header.time)
    };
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
    tx: &zecnero_wallet::ReadTransaction,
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
    if event.kind == "pinpay" && !super::promotion::paid(network, tx, &event) {
        return None;
    }
    Some(event)
}

// A signed text alone cannot convey ownership. The same transaction must
// consume the buyer's reserved note and pay the exact order in Orchard.
fn purchase_matches(network: Network, tx: &zecnero_wallet::ReadTransaction, e: &Event) -> bool {
    use zecnero_wallet::wallet::{atomic_marker_hash, atomic_sale_key};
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
    let Ok(to) = zecnero_wallet::shield::orchard_receiver(network, address) else {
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

// Run the exact block-reader path against the final signed bytes before
// permitting a broadcast. No secret wallet key is needed by this verifier.
pub(super) fn verify_purchase(
    network: Network,
    signed: &zecnero_wallet::wallet::SignedTransaction,
    expected: &Event,
) -> bool {
    let Ok(raw) = hex::decode(&signed.raw_hex) else {
        return false;
    };
    let Some(tx) = zecnero_wallet::read_signed_v5(&raw) else {
        return false;
    };
    let Ok(public) = channel(network) else {
        return false;
    };
    matches!(expected.kind.as_str(), "zsettle2" | "pinpay")
        && signed.txid == tx.txid().to_string()
        && signed.expiry_height == u32::from(tx.expiry_height())
        && read_event(network, &public, &tx, zsocial::now()).as_ref() == Some(expected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zecnero_wallet::shield::orchard_receiver;
    use zsocial::Draft;

    const NET: Network = Network::Regtest;
    const TIME: u64 = 1_700_000_000;
    type Frame = (Address, [u8; 512]);

    fn sign(draft: Draft) -> Event {
        Event::sign(&[12; 32], name(NET), TIME, 1, draft).unwrap()
    }

    fn post(text: &str) -> Event {
        sign(Draft {
            kind: "post".into(),
            text: text.into(),
            ..Default::default()
        })
    }

    fn outputs(e: &Event) -> Vec<Frame> {
        let mut receivers = HashSet::new();
        payments(NET, e)
            .unwrap()
            .into_iter()
            .map(|p| {
                assert_eq!(p.amount, 0);
                assert!(receivers.insert(p.to.clone()));
                let text = p.memo.unwrap();
                assert!(text.len() <= 512);
                let mut bytes = [0; 512];
                bytes[..text.len()].copy_from_slice(text.as_bytes());
                (orchard_receiver(NET, &p.to).unwrap(), bytes)
            })
            .collect()
    }

    fn read(frames: Vec<Frame>) -> Option<Event> {
        assemble(NET, &channel(NET).unwrap(), frames, TIME)
    }

    #[test]
    fn stable_public_channels_are_separate() {
        let main = channel(Network::Mainnet).unwrap();
        assert_eq!(
            hex::encode(main.to_bytes()),
            concat!(
                "e5a148da731af29ab90af4a3e624ecbb8251d135938e7c085fad8d850eb0cfda",
                "ff96a668740822278dd33284692b7cd975f786cc14394f8bb68985fe63c8592f"
            )
        );
        let test = channel(Network::Testnet).unwrap();
        let reg = channel(NET).unwrap();
        assert_ne!(main.address_at(0u32), test.address_at(0u32));
        assert_ne!(reg.address_at(0u32), test.address_at(0u32));
        let e = post("#消息");
        assert!(payments(Network::Testnet, &e).is_err());
        assert!(assemble(NET, &test, outputs(&e), TIME).is_none());
        assert!(assemble(Network::Testnet, &reg, outputs(&e), TIME).is_none());
    }

    #[test]
    fn z_avatar_has_512_raw_bytes_and_reassembles_from_three_signed_frames() {
        let event = sign(Draft {
            kind: "zmint".into(),
            text: "0123456789abcdef".repeat(64),
            ..Default::default()
        });
        assert_eq!(hex::decode(&event.text).unwrap().len(), 512);
        let mut parts = outputs(&event);
        assert_eq!(parts.len(), 3);
        parts.reverse();
        assert_eq!(read(parts.clone()), Some(event.clone()));
        assert!(read(parts[..2].to_vec()).is_none());
        parts[1].1[60] ^= 1;
        assert!(read(parts).is_none());
        let mut edited = event.clone();
        edited.text.replace_range(0..2, "ff");
        assert!(payments(NET, &edited).is_err());
    }

    #[test]
    fn all_event_kinds_fit_and_reassemble() {
        let simple = post("你好 🌍\n한글: ZSOCIAL1:");
        let one = outputs(&simple);
        assert_eq!(one.len(), 1);
        assert!(one[0].1.starts_with(b"ZSOCIAL1:00:01:[1,"));
        assert_eq!(read(one), Some(simple.clone()));
        for kind in [
            "reaction", "follow", "unfollow", "reply", "repost", "delete",
        ] {
            let e = sign(Draft {
                kind: kind.into(),
                text: if kind == "reply" {
                    "reply".into()
                } else {
                    String::new()
                },
                target: simple.id.clone(),
                ..Default::default()
            });
            assert_eq!(read(outputs(&e)), Some(e));
        }
        let profile = sign(Draft {
            kind: "profile".into(),
            profile: Some(Profile {
                name: "name".into(),
                bio: "글".repeat(250),
                ..Default::default()
            }),
            ..Default::default()
        });
        assert_eq!(read(outputs(&profile)), Some(profile));
    }

    #[test]
    fn board_metadata_is_signed_and_round_trips_in_public_memos() {
        for board in [
            "frequency",
            "deep-web",
            "ghost-files",
            "cypherpunk",
            "midnight",
        ] {
            let mut event = post(&format!("#ZecMail/{board}\n一条公开动态"));
            assert_eq!(read(outputs(&event)).as_ref(), Some(&event));
            event.text = "#ZecMail/other\n一条公开动态".into();
            assert!(payments(NET, &event).is_err());
        }
    }

    #[test]
    fn mixed_utf8_and_nine_cids_survive_randomized_output_order() {
        let cid = format!(
            "b{}",
            data_encoding::BASE32_NOPAD
                .encode(&[&[1, 85, 18, 32][..], &[7; 32][..]].concat())
                .to_lowercase()
        );
        let e = sign(Draft {
            kind: "post".into(),
            text: "🦀中文한글:\n".repeat(222),
            media: vec![
                Media {
                    cid: cid.clone(),
                    thumb: cid,
                    width: 4,
                    height: 3
                };
                9
            ],
            ..Default::default()
        });
        let mut frames = outputs(&e);
        assert!((10..=MAX_PARTS).contains(&frames.len()));
        frames.reverse();
        assert_eq!(read(frames), Some(e));
        let exact = "a".repeat(BODY_BYTES);
        assert_eq!(fragments(&exact).unwrap().len(), 1);
        assert_eq!(fragments(&format!("{exact}b")).unwrap().len(), 2);
        assert!(fragments(&"x".repeat(MAX_WIRE + 1)).is_err());
        assert!(fragments(&"x".repeat(MAX_WIRE)).unwrap().len() <= MAX_PARTS);
    }

    #[test]
    fn incomplete_duplicate_foreign_or_inconsistent_fragments_are_rejected() {
        let e = post(&"a".repeat(900));
        let frames = outputs(&e);
        assert!(read(frames[..1].to_vec()).is_none());
        assert!(read(frames[1..].to_vec()).is_none());
        let mut duplicate = frames.clone();
        duplicate.push(frames[0]);
        assert!(read(duplicate).is_none());
        let mut mixed = frames.clone();
        mixed[1] = outputs(&post(&"b".repeat(900)))[1];
        assert!(read(mixed).is_none());
        let mut wrong_address = frames.clone();
        wrong_address[0].0 = frames[1].0;
        assert!(read(wrong_address).is_none());
        for header in [
            "ZSOCIAL1:00:00:",
            "ZSOCIAL1:00:41:",
            "ZSOCIAL1:00:02:",
            "ZSOCIAL1:+0:03:",
            "ZSOCIAL1:03:03:",
            "ZSOCIAL2:00:03:",
        ] {
            let mut bad = frames.clone();
            bad[0].1[..header.len()].copy_from_slice(header.as_bytes());
            assert!(read(bad).is_none(), "{header}");
        }
        let mut invalid_utf8 = frames;
        invalid_utf8[0].1[511] = 0xff;
        assert!(read(invalid_utf8).is_none());
    }

    #[test]
    fn signatures_time_profile_and_canonical_json_are_enforced() {
        let mut e = post("signed");
        let frames = outputs(&e);
        assert!(assemble(NET, &channel(NET).unwrap(), frames.clone(), TIME - 301).is_none());
        assert!(assemble(NET, &channel(NET).unwrap(), frames.clone(), TIME - 300).is_some());
        let mut altered = frames.clone();
        let end = altered[0].1.iter().position(|b| *b == 0).unwrap();
        altered[0].1[end] = b' ';
        assert!(read(altered).is_none());
        let mut forged = frames;
        forged[0].1[end - 3] ^= 1;
        assert!(read(forged).is_none());
        e.signature = "00".repeat(64);
        assert!(payments(NET, &e).is_err());
        let profile = sign(Draft {
            kind: "profile".into(),
            profile: Some(Profile {
                mail: "unsigned".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        assert!(payments(NET, &profile).is_err());
    }

    #[test]
    fn reject_oversized_blocks_inflated_solution_and_ambiguous_merkle_trees() {
        assert!(read_block(NET, &[]).is_err());
        let mut malicious = [0; 150];
        malicious[140..149].fill(0xff);
        assert!(read_block(NET, &malicious).is_err());
        assert!(read_block(NET, &vec![0; MAX_TX_BYTES as usize + 1]).is_err());
        assert!(read_block(NET, &[0; 142]).is_err());
        assert_eq!(merkle_root(vec![[7; 32]]), Some([7; 32]));
        let mut ids = vec![[0; 32], [1; 32], [2; 32]];
        assert_eq!(
            hex::encode(merkle_root(ids.clone()).unwrap()),
            "d6384640762f797ede7e7f13839222f9452272809932cc6089f701331df4552d"
        );
        ids.push([2; 32]);
        assert!(merkle_root(ids).is_none());
    }
}
