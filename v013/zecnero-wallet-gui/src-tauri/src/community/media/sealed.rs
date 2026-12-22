//! One private attachment, encrypted locally before pinning. IPFS receives
//! only a fresh nonce and authenticated ciphertext. No filename, clear
//! thumbnail, message key, recipient or wallet identifier goes to the node.
use super::{origin, sanitize, validate_cid, Backend, Engine, BLOCK_MAX, STANDARD};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use serde_json::{json, Value};
use zeroize::Zeroizing;

const NONCE: usize = 24;
const TAG: usize = 16;
const IMAGE_MAX: usize = 4 << 20;
const TEXT_MAX: usize = 64 << 10;
// The inline reference belongs inside the signed HPKE or MLS body. Like an
// IPFS capability, anyone with this whole reference can read the attachment.
// Reserve room for the signed card, subject and caption in the 4096 B limit.
const INLINE_MAX: usize = 1536;
const INLINE_PACKED_MAX: usize = 32 + NONCE + TAG + 1 + INLINE_MAX;
const INLINE_PREFIX: &str = "i1.";
const INVALID: &str = "Invalid or unsupported private attachment";
const AUTH: &str = "Cannot authenticate private attachment";

fn domain(network: &str) -> Result<&'static [u8], String> {
    match network {
        "mainnet" => Ok(b"ZecMail/ZATT1/mainnet"),
        "regtest" => Ok(b"ZecMail/ZATT1/regtest"),
        "testnet" => Ok(b"ZecMail/ZATT1/testnet"),
        _ => Err("Unknown private attachment network".into()),
    }
}

fn utf8(bytes: &[u8]) -> Result<&str, String> {
    if bytes.is_empty() || bytes.len() > TEXT_MAX {
        return Err(INVALID.into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| INVALID)?;
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(INVALID.into());
    }
    Ok(text)
}

fn prepare(data: &str, text: bool) -> Result<Zeroizing<Vec<u8>>, String> {
    let max = if text { TEXT_MAX } else { IMAGE_MAX };
    if data.is_empty() || data.len() > max.div_ceil(3) * 4 {
        return Err(INVALID.into());
    }
    let input = Zeroizing::new(STANDARD.decode(data).map_err(|_| INVALID)?);
    if input.len() > max {
        return Err(INVALID.into());
    }
    let mut content = Zeroizing::new(vec![u8::from(text)]);
    if text {
        utf8(&input)?;
        content.extend_from_slice(&input);
    } else {
        let image = Zeroizing::new(sanitize(&input)?.full.bytes);
        content.extend_from_slice(&image);
    }
    if content.len() > BLOCK_MAX - NONCE - TAG {
        return Err(INVALID.into());
    }
    Ok(content)
}

fn seal(network: &str, content: &[u8]) -> Result<(Vec<u8>, Zeroizing<[u8; 32]>), String> {
    let aad = domain(network)?;
    let mut key = Zeroizing::new([0u8; 32]);
    let mut nonce = [0u8; NONCE];
    OsRng.try_fill_bytes(&mut *key).map_err(|_| AUTH)?;
    OsRng.try_fill_bytes(&mut nonce).map_err(|_| AUTH)?;
    let cipher = XChaCha20Poly1305::new_from_slice(&*key).map_err(|_| AUTH)?;
    let ciphertext = cipher
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: content, aad })
        .map_err(|_| AUTH)?;
    let mut block = nonce.to_vec();
    block.extend_from_slice(&ciphertext);
    Ok((block, key))
}

fn open(network: &str, block: &[u8], key: &[u8]) -> Result<Value, String> {
    open_bounded(network, block, key, false)
}

fn open_bounded(network: &str, block: &[u8], key: &[u8], inline: bool) -> Result<Value, String> {
    if !(NONCE + TAG + 2..=BLOCK_MAX).contains(&block.len()) {
        return Err(AUTH.into());
    }
    let (nonce, ciphertext) = block.split_at(NONCE);
    let cipher = XChaCha20Poly1305::new_from_slice(key).map_err(|_| AUTH)?;
    let plain = Zeroizing::new(
        cipher
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad: domain(network)?,
                },
            )
            .map_err(|_| AUTH)?,
    );
    let (kind, bytes) = plain.split_first().ok_or(AUTH)?;
    match kind {
        1 => Ok(json!({"text":utf8(bytes)?})),
        0 => {
            // Never trust a sender-supplied MIME, image size or active format.
            if inline {
                let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                    .with_guessed_format()
                    .map_err(|_| INVALID)?;
                if !matches!(reader.format(), Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)) {
                    return Err(INVALID.into());
                }
                let (width, height) = reader.into_dimensions().map_err(|_| INVALID)?;
                if width.max(height) > 128 {
                    return Err(INVALID.into());
                }
            }
            let image = sanitize(bytes)?.full;
            let raw = Zeroizing::new(image.bytes);
            Ok(json!({"image": format!("data:{};base64,{}", image.mime, STANDARD.encode(&*raw))}))
        }
        _ => Err(INVALID.into()),
    }
}

fn inline_content(data: &str, text: bool) -> Result<Zeroizing<Vec<u8>>, String> {
    if text {
        if data.len() > INLINE_MAX.div_ceil(3) * 4 {
            return Err(INVALID.into());
        }
        let prepared = prepare(data, true)?;
        if prepared.len() > INLINE_MAX + 1 {
            return Err(INVALID.into());
        }
        return Ok(prepared);
    }
    if data.is_empty() || data.len() > IMAGE_MAX.div_ceil(3) * 4 {
        return Err(INVALID.into());
    }
    let input = Zeroizing::new(STANDARD.decode(data).map_err(|_| INVALID)?);
    if input.len() > IMAGE_MAX {
        return Err(INVALID.into());
    }
    // Only decode an already sanitized, static, <=320 px preview here. The
    // normal bounded image pipeline handles GIF, orientation and metadata.
    let preview = Zeroizing::new(sanitize(&input)?.preview.bytes);
    let image = image::load_from_memory(&preview).map_err(|_| INVALID)?;
    for edge in [128, 96, 72, 56, 40, 32, 24, 16] {
        let bytes = Zeroizing::new(super::still(image.clone(), edge)?.bytes);
        if bytes.len() <= INLINE_MAX {
            let mut content = Zeroizing::new(vec![0u8]);
            content.extend_from_slice(&bytes);
            return Ok(content);
        }
    }
    Err(INVALID.into())
}

impl Backend {
    // Deliberately static: no configured node, remote fallback, network or pin.
    pub(crate) fn private_inline(network: &str, data: &str, text: Option<bool>) -> Result<Value, String> {
        domain(network)?;
        if let Some(text) = text {
            let content = inline_content(data, text)?;
            let (block, key) = seal(network, &content)?;
            let mut packed = Zeroizing::new(Vec::with_capacity(32 + block.len()));
            packed.extend_from_slice(&*key);
            packed.extend_from_slice(&block);
            let mut reference = String::with_capacity(INLINE_PREFIX.len() + packed.len().div_ceil(3) * 4);
            reference.push_str(INLINE_PREFIX);
            URL_SAFE_NO_PAD.encode_string(&*packed, &mut reference);
            Ok(Value::String(reference))
        } else {
            let encoded = data.strip_prefix(INLINE_PREFIX).ok_or(INVALID)?;
            if encoded.len() > (INLINE_PACKED_MAX * 4).div_ceil(3) {
                return Err(INVALID.into());
            }
            let packed = Zeroizing::new(URL_SAFE_NO_PAD.decode(encoded).map_err(|_| INVALID)?);
            if !(32 + NONCE + TAG + 2..=INLINE_PACKED_MAX).contains(&packed.len()) {
                return Err(INVALID.into());
            }
            let (key, block) = packed.split_at(32);
            open_bounded(network, block, key, true)
        }
    }

    // Check the network the user reviewed against the active native wallet.
    // A test-network approval must never survive a switch to mainnet.
    pub(crate) fn attachment_consent(
        network: &str,
        expected: &str,
        approved: bool,
        mainnet_ack: bool,
    ) -> Result<(), String> {
        domain(network)?;
        if network != expected || !approved || (network == "mainnet") != mainnet_ack {
            return Err("Private attachment approval is required for this network".into());
        }
        Ok(())
    }

    pub fn private_upload(
        &self,
        network: &str,
        data: &str,
        text: bool,
        active: impl Fn() -> bool,
    ) -> Result<String, String> {
        domain(network)?;
        origin(&self.kubo, true)?;
        let input = prepare(data, text)?;
        let (block, key) = seal(network, &input)?;
        drop(input);
        if !active() {
            return Err("Community locked".into());
        }
        let cid = self.pin(&block)?;
        let secret = Zeroizing::new(hex::encode(&*key));
        Ok(format!("{cid}.{}", secret.as_str()))
    }

    pub fn private_load(&self, network: &str, reference: &str) -> Result<Value, String> {
        domain(network)?;
        let (cid, secret) = reference.split_once('.').ok_or(INVALID)?;
        if !validate_cid(cid)
            || secret.len() != 64
            || !secret.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        {
            return Err(INVALID.into());
        }
        let mut key = Zeroizing::new([0u8; 32]);
        hex::decode_to_slice(secret, &mut *key).map_err(|_| INVALID)?;
        let block = self.fetch_raw(cid)?;
        open(network, &block, &*key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_is_local_authenticated_bounded_and_network_bound() {
        let text = "文".repeat(INLINE_MAX / 3);
        for network in ["mainnet", "regtest", "testnet"] {
            let create = || Backend::private_inline(network, &STANDARD.encode(&text), Some(true)).unwrap();
            let one = create();
            assert_ne!(one, create());
            let reference = one.as_str().unwrap();
            assert_eq!(reference.len(), 2149);
            let open = |net, data| Backend::private_inline(net, data, None);
            assert_eq!(open(network, reference).unwrap()["text"], text);
            let other = if network == "mainnet" { "testnet" } else { "mainnet" };
            assert!(open(other, reference).is_err());
            let bytes = URL_SAFE_NO_PAD.decode(reference.strip_prefix(INLINE_PREFIX).unwrap()).unwrap();
            for i in [0, 32, bytes.len() - 1] {
                let mut damaged = bytes.clone();
                damaged[i] ^= 1;
                let invalid = format!("{INLINE_PREFIX}{}", URL_SAFE_NO_PAD.encode(damaged));
                assert!(Backend::private_inline(network, &invalid, None).is_err());
            }
            for bad in ["", "i1.", "i1.not-a-reference", "i1.///", "i2.bad"] {
                assert!(open(network, bad).is_err());
            }
            assert!(Backend::private_inline(network, &format!("{reference}A"), None).is_err());
        }
        for bad in [vec![], vec![0], vec![0xff], vec![b'x'; INLINE_MAX + 1]] {
            assert!(Backend::private_inline("regtest", &STANDARD.encode(bad), Some(true)).is_err());
        }
        assert!(Backend::private_inline("regtest", &STANDARD.encode("<svg/>"), Some(false)).is_err());
    }

    #[test]
    fn inline_images_become_small_sanitized_stills() {
        let rgb = image::RgbImage::from_fn(260, 256, |x, y| {
            image::Rgb([(x * y) as u8, (x * 83) as u8, (y * 173) as u8])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        rgb.write_to(&mut png, image::ImageFormat::Png).unwrap();
        png.get_mut().extend_from_slice(b"private metadata");
        let encoded = STANDARD.encode(png.into_inner());
        let value = Backend::private_inline("mainnet", &encoded, Some(false)).unwrap();
        let reference = value.as_str().unwrap();
        assert!(reference.len() <= 2149);
        let opened = Backend::private_inline("mainnet", reference, None).unwrap();
        let image = opened["image"].as_str().unwrap().strip_prefix("data:image/jpeg;base64,").unwrap();
        let bytes = STANDARD.decode(image).unwrap();
        assert!(!bytes.windows(16).any(|p| p == b"private metadata"));
        let image = image::load_from_memory(&bytes).unwrap();
        assert!(image.height().max(image.width()) <= 128);
    }

    #[test]
    fn sealed_text_is_randomized_authenticated_and_network_bound() {
        let text = "私密附件 <script> inert text";
        let data = prepare(&STANDARD.encode(text), true).unwrap();
        let (mut block, key) = seal("regtest", &data).unwrap();
        let (other, wrong) = seal("regtest", &data).unwrap();
        assert!(block != other && *key != *wrong);
        assert!(!block
            .windows(text.len())
            .any(|part| part == text.as_bytes()));
        assert_eq!(open("regtest", &block, &*key).unwrap()["text"], text);
        assert!(open("regtest", &block, &*wrong).is_err());
        assert!(open("testnet", &block, &*key).is_err());
        assert!(seal("unknown", &data).is_err());
        assert!(open("mainnet", &block, &*key).is_err());
        assert!(open("regtest", &block[..10], &*key).is_err());
        block[NONCE] ^= 1;
        assert!(open("regtest", &block, &*key).is_err());
    }

    #[test]
    fn private_approval_is_explicit_and_only_valid_on_the_reviewed_network() {
        for current in ["mainnet", "testnet", "regtest", "unknown"] {
            for shown in ["mainnet", "testnet", "regtest", "unknown"] {
                for approved in [false, true] {
                    for acknowledged in [false, true] {
                        let allowed = match (current, shown) {
                            ("mainnet", "mainnet") => approved && acknowledged,
                            ("testnet", "testnet") | ("regtest", "regtest") => approved && !acknowledged,
                            _ => false,
                        };
                        assert_eq!(
                            Backend::attachment_consent(current, shown, approved, acknowledged).is_ok(),
                            allowed
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn mainnet_attachment_domain_round_trip_only_on_synthetic_loopback_node() {
        // Mainnet domain string only. No wallet, external network or transaction.
        let text = "private loopback fixture · 主网域隔离";
        let (node, worker) = local_node(1 + text.len(), 3, false);
        let reference = node
            .private_upload("mainnet", &STANDARD.encode(text), true, || true)
            .unwrap();
        let (cid, key) = reference.split_once('.').unwrap();
        assert_eq!(
            node.private_load("mainnet", &format!("{cid}.{}", "F".repeat(64))).unwrap_err(),
            INVALID
        );
        assert_eq!(node.private_load("mainnet", &reference).unwrap()["text"], text);
        for network in ["testnet", "regtest"] {
            assert_eq!(node.private_load(network, &reference).unwrap_err(), AUTH);
        }
        let requests = worker.join().unwrap();
        let raw = hex::decode(key).unwrap();
        for value in [text.as_bytes(), key.as_bytes(), raw.as_slice()] {
            assert!(!requests.windows(value.len()).any(|p| p == value));
        }
    }

    // A temporary loopback endpoint for the real HTTP backend. It implements
    // only block/put, pin/ls and the expected raw downloads. Every request is
    // recorded so that the tests also check the transport boundary.
    fn local_node(
        content_len: usize,
        downloads: usize,
        corrupt_last: bool,
    ) -> (Backend, std::thread::JoinHandle<Vec<u8>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        use std::time::Duration;

        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", server.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let mut block = Vec::new();
            let mut cid = String::new();
            let mut requests = Vec::new();
            for step in 0..2 + downloads {
                let (mut conn, _) = server.accept().unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut input = BufReader::new(&conn);
                let mut headers = String::new();
                while !headers.ends_with("\r\n\r\n") {
                    assert!(input.read_line(&mut headers).unwrap() > 0 && headers.len() < 8192);
                }
                let size = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                assert!(size <= BLOCK_MAX + 2048);
                let mut body = vec![0; size];
                input.read_exact(&mut body).unwrap();
                let reply = match step {
                    0 => {
                        assert!(headers.starts_with("POST /api/v0/block/put?"));
                        let start = body.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
                        let end = start + NONCE + TAG + content_len;
                        assert!(body[end..].starts_with(b"\r\n--"));
                        block = body[start..end].to_vec();
                        cid = super::super::raw_cid(&block);
                        json!({"Key":cid,"Size":block.len()})
                            .to_string()
                            .into_bytes()
                    }
                    1 => {
                        assert!(headers.starts_with(&format!(
                            "POST /api/v0/pin/ls?arg={cid}&type=recursive "
                        )));
                        json!({"Keys":{(cid.clone()):{"Type":"recursive"}}})
                            .to_string()
                            .into_bytes()
                    }
                    _ => {
                        assert!(headers.starts_with(&format!("GET /ipfs/{cid}?format=raw ")));
                        let mut bytes = block.clone();
                        if corrupt_last && step == 1 + downloads {
                            bytes[NONCE] ^= 1;
                        }
                        bytes
                    }
                };
                requests.extend_from_slice(headers.as_bytes());
                requests.extend_from_slice(&body);
                write!(
                    conn,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.len()
                )
                .unwrap();
                conn.write_all(&reply).unwrap();
            }
            requests
        });
        (Backend::manual(&origin, &origin), worker)
    }

    #[test]
    fn loopback_only_pin_and_fetch_transmit_no_plaintext_or_key() {
        const TEXT: &str = "offline attachment test fixture";
        let (client, worker) = local_node(1 + TEXT.len(), 1, false);
        let reference = client
            .private_upload("regtest", &STANDARD.encode(TEXT), true, || true)
            .unwrap();
        let message = client.private_load("regtest", &reference).unwrap();
        assert_eq!(message["text"], TEXT);
        let requests = worker.join().unwrap();
        let secret = reference.split_once('.').unwrap().1;
        let raw = hex::decode(secret).unwrap();
        for datum in [TEXT.as_bytes(), secret.as_bytes(), raw.as_slice()] {
            assert!(!requests.windows(datum.len()).any(|part| part == datum));
        }
    }

    #[test]
    fn hpke_attachment_round_trip_through_wallet_memos_inbox_and_local_node() {
        use crate::commands::{mail_privacy, mail_protocol, MailFeeRequest};
        use image::{DynamicImage, ImageFormat};
        use std::{fs, io::Cursor, path::PathBuf};
        use zecnero_wallet::{wallet::HPKE_PREFIX, Network, RpcConfig, SeedPhrase, Wallet};

        // Separate throwaway wallets, no sync or broadcast. Only the chain
        // transport and IPFS server are simulated. Signatures, HPKE, framing,
        // the inbox collector and the encrypted attachment backend are real.
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let path = std::env::temp_dir().join(format!("zatt-mail-{:032x}", rand::random::<u128>()));
        fs::create_dir(&path).unwrap();
        let scratch = Scratch(path);
        const PASS: &str = "independent fixture mail password";
        let create = |name: &str| {
            let mut wallet = Wallet::restore_without_sync(
                &scratch.0.join(name),
                "fixture-wallet",
                SeedPhrase::generate().phrase(),
                Network::Regtest,
                RpcConfig::custom("http://127.0.0.1:1").unwrap(),
                Some(1),
            )
            .unwrap();
            wallet.set_auto_sync(false);
            let identity = wallet.mail_identity_create(name).unwrap();
            let fp = wallet.mail_validate_contact(&identity).unwrap();
            let session = wallet.mail_hpke_open(PASS, true).unwrap();
            let card = serde_json::to_string(session.public_card()).unwrap();
            (wallet, identity.payload.reply_address, fp, card)
        };
        let a = create("alice");
        let b = create("bob");
        const TEXT: &str = "private attachment · 仅收件人可读\n두 번째 줄";
        let mut png = Cursor::new(Vec::new());
        DynamicImage::new_rgba8(24, 13)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        png.get_mut().extend_from_slice(b"private camera metadata");

        for (sender, receiver, text, data) in [
            (&a, &b, true, STANDARD.encode(TEXT)),
            (&b, &a, false, STANDARD.encode(png.into_inner())),
        ] {
            let (from, from_addr, from_fp, _) = sender;
            let (to, addr, fp, card) = receiver;
            let prepared = prepare(&data, text).unwrap();
            let (node, worker) = local_node(prepared.len(), 4, true);
            let reference = node
                .private_upload("regtest", &data, text, || true)
                .unwrap();
            let (cid, key) = reference.split_once('.').unwrap();
            let caption = "ZMD1\n**private caption**";
            let body = format!("ZATT1\n{reference}\n{caption}");
            let inline_data = if text { STANDARD.encode("x".repeat(INLINE_MAX)) } else { data.clone() };
            let inline = Backend::private_inline("regtest", &inline_data, Some(text)).unwrap();
            let inline = inline.as_str().unwrap();
            let inline_body = format!("ZATT1\n{inline}\n{caption}");
            let id = hex::encode(rand::random::<[u8; 16]>());

            // No signed plaintext fallback, even if the caller forgets
            // require_hpke. A verified recipient binding is mandatory.
            assert!(from
                .mail_prepare_delivery(addr, &id, "test", &body)
                .is_err());
            assert!(from.mail_prepare_delivery(addr, &id, "test", &inline_body).is_err());
            assert!(from.mail_contact_import(card, from_fp).is_err());
            from.mail_contact_import(card, fp).unwrap();
            let mut request: MailFeeRequest = serde_json::from_value(json!({
                "to":addr, "subject":"fixture", "body":body, "require_hpke":true,
                "reply_fingerprint":from_fp
            }))
            .unwrap();
            assert!(request.prepare(from, &id).is_err());
            request.reply_fingerprint = Some(fp.clone());
            let delivery = request.prepare(from, &id).unwrap();
            assert_eq!(delivery.message.payload.version, 2);
            assert!(delivery.wire.starts_with(HPKE_PREFIX));
            delivery.verify_preview(from, addr, &delivery.wire).unwrap();
            let mut frames = mail_protocol::split_message(&id, &delivery.wire).unwrap();
            assert!(frames.len() > 1);
            for frame in &frames {
                assert!(frame.len() <= 512);
                for private in [cid, key, caption, TEXT, addr.as_str()] {
                    assert!(!frame.contains(private));
                }
            }
            frames.reverse();
            let memos = |parts: &[String]| {
                parts
                    .iter()
                    .map(|f| ("ab".repeat(32), 17u32, 6u32, addr.clone(), f.clone()))
                    .collect::<Vec<_>>()
            };
            let mut vault = mail_privacy::Vault::default();
            let collect = |vault: &mut mail_privacy::Vault, parts: &[String]| {
                mail_privacy::collect(to, vault, memos(parts)).unwrap()
            };
            assert!(collect(&mut vault, &frames).is_empty());
            vault.session = Some(from.mail_hpke_open(PASS, false).unwrap());
            assert!(collect(&mut vault, &frames).is_empty());
            assert_eq!(vault.failures, 1);
            vault.session = Some(to.mail_hpke_open(PASS, false).unwrap());
            assert!(collect(&mut vault, &frames[1..]).is_empty());
            let mut damaged = frames.clone();
            let last = damaged.last_mut().unwrap();
            let i = mail_protocol::HEADER_SIZE + 80;
            let replacement = if last.as_bytes()[i] == b'A' { "B" } else { "A" };
            last.replace_range(i..i + 1, replacement);
            assert!(collect(&mut vault, &damaged).is_empty());
            assert_eq!(vault.failures, 1);

            let inbox = collect(&mut vault, &frames);
            assert_eq!(vault.failures, 0);
            assert_eq!(inbox.len(), 1);
            let row = &inbox[0];
            assert!(row.hpke && row.verified);
            assert_eq!(row.id, id);
            assert_eq!(row.fingerprint, *from_fp);
            assert_eq!(row.reply_address, *from_addr);
            assert_eq!(row.fragments, frames.len());
            // The same encrypted mail path carries a complete attachment.
            // No IPFS calls. The largest allowed text sample fits a short letter.
            let next = hex::encode(rand::random::<[u8; 16]>());
            let small = from.mail_prepare_delivery(addr, &next, "test", &inline_body).unwrap();
            assert!(small.wire.starts_with(HPKE_PREFIX));
            let packets = mail_protocol::split_message(&next, &small.wire).unwrap();
            assert!(packets.iter().all(|p| p.len() <= 512 && !p.contains(&inline[..40])));
            let local = collect(&mut vault, &packets);
            assert_eq!(local.len(), 1);
            assert!(local[0].hpke && local[0].verified);
            assert_eq!(local[0].body, inline_body);
            let received_inline = local[0].body.lines().nth(1).unwrap();
            let item = Backend::private_inline("regtest", received_inline, None).unwrap();
            if text {
                assert_eq!(item["text"], "x".repeat(INLINE_MAX));
            } else {
                assert!(item["image"].as_str().unwrap().starts_with("data:image/png;base64,"));
            }
            let over = format!("{inline_body}{}", "x".repeat(4096 - inline_body.len()));
            assert!(from.mail_prepare_delivery(addr, &next, "test", &over).is_err());
            let (received, markdown) = row
                .body
                .strip_prefix("ZATT1\n")
                .unwrap()
                .split_once('\n')
                .unwrap();
            assert!(received == reference);
            assert_eq!(markdown, caption);
            let fetched = node.private_load("regtest", received).unwrap();
            if text {
                assert_eq!(fetched["text"], TEXT);
            } else {
                let uri = fetched["image"].as_str().unwrap();
                let bytes = STANDARD
                    .decode(uri.strip_prefix("data:image/png;base64,").unwrap())
                    .unwrap();
                let image = image::load_from_memory(&bytes).unwrap();
                assert_eq!((image.width(), image.height()), (24, 13));
                assert!(!bytes.windows(23).any(|p| p == b"private camera metadata"));
            }
            let mut wrong = hex::decode(key).unwrap();
            wrong[0] ^= 1;
            let bad_reference = format!("{cid}.{}", hex::encode(&wrong));
            assert_eq!(
                node.private_load("regtest", &bad_reference).unwrap_err(),
                AUTH
            );
            assert_eq!(node.private_load("testnet", received).unwrap_err(), AUTH);
            // A corrupt final GET must fail CID verification before decrypting.
            assert!(node
                .private_load("regtest", received)
                .unwrap_err()
                .contains("CID"));
            let requests = worker.join().unwrap();
            let raw = hex::decode(key).unwrap();
            for datum in [
                key.as_bytes(),
                raw.as_slice(),
                caption.as_bytes(),
                TEXT.as_bytes(),
                b"private camera metadata".as_slice(),
                addr.as_bytes(),
                from_addr.as_bytes(),
                &prepared[1..],
            ] {
                assert!(!requests.windows(datum.len()).any(|p| p == datum));
            }
        }
    }

    #[test]
    fn private_images_require_real_decoding_and_bounded_plaintext() {
        use image::{DynamicImage, ImageFormat};
        use std::io::Cursor;
        let mut png = Cursor::new(Vec::<u8>::new());
        DynamicImage::new_rgb8(32, 32)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        png.get_mut().extend_from_slice(b"hidden marker");
        let data = prepare(&STANDARD.encode(png.into_inner()), false).unwrap();
        assert!(!data.windows(13).any(|s| s == b"hidden marker"));
        let (block, key) = seal("testnet", &data).unwrap();
        assert!(open("testnet", &block, &*key).unwrap()["image"]
            .as_str()
            .unwrap()
            .starts_with("data:image/"));
        assert!(prepare(&STANDARD.encode("<svg/>"), false).is_err());
        assert!(prepare(&STANDARD.encode([0xff]), true).is_err());
        assert!(prepare(&STANDARD.encode(vec![b'x'; TEXT_MAX + 1]), true).is_err());
        let backend = Backend::manual("http://127.0.0.1:5001", "http://127.0.0.1:8080");
        assert!(backend
            .private_upload("regtest", "SGk=", true, || false)
            .is_err());
        assert!(backend
            .private_load("regtest", "../escape.not-a-key")
            .is_err());
    }
}
