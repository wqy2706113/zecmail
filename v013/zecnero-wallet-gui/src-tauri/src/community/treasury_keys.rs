// Shared by the administration UI and offline provisioner. No RPC or disk I/O.
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use orchard::keys::{FullViewingKey, Scope};
use rand::{rngs::OsRng, RngCore};
use reddsa::frost::redpallas::{
    keys::{dkg, EvenY, KeyPackage, PublicKeyPackage},
    Identifier,
};
use std::collections::BTreeMap;
use zecnero_wallet::{orchard_pool::encode_orchard_only, Network};
use zeroize::Zeroizing;
const MAIN: Network = Network::Mainnet;
const FAIL: &str = "Treasury operation failed. Verify both shares and their passwords.";
const PREFIX: &str = "ZMT1-MAINNET-";
type R<T> = Result<T, String>;
fn err<T>(_: T) -> String {
    FAIL.into()
}
struct Pair {
    keys: Map<KeyPackage>,
    public: PublicKeyPackage,
    fvk: FullViewingKey,
    participants: [u16; 2],
}
impl Pair {
    fn address(&self) -> String {
        encode_orchard_only(MAIN, &self.fvk.address_at(0u32, Scope::External))
    }
}
fn derive(pass: &str, salt: &[u8]) -> R<Zeroizing<[u8; 32]>> {
    if pass.len() > 256 || pass.trim().chars().count() < 16 {
        return Err("Use 16 or more characters and at most 256 bytes per password".into());
    }
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(65536, 3, 1, Some(32)).map_err(err)?,
    )
    .hash_password_into(pass.as_bytes(), salt, &mut *key)
    .map_err(err)?;
    Ok(key)
}
fn seal(pass: &str, k: &KeyPackage, p: &PublicKeyPackage, f: &FullViewingKey) -> R<String> {
    let mut bytes = vec![0; 40];
    OsRng.fill_bytes(&mut bytes);
    let key = derive(pass, &bytes[..16])?;
    let body = Zeroizing::new(k.serialize().map_err(err)?);
    let mut doc = Zeroizing::new(Vec::with_capacity(2048));
    doc.extend_from_slice(&f.to_bytes());
    doc.extend_from_slice(&(body.len() as u32).to_le_bytes());
    doc.extend_from_slice(&body);
    doc.extend_from_slice(&p.serialize().map_err(err)?);
    let ct = XChaCha20Poly1305::new((&*key).into())
        .encrypt(
            XNonce::from_slice(&bytes[16..]),
            Payload {
                msg: &doc,
                aad: PREFIX.as_bytes(),
            },
        )
        .map_err(err)?;
    bytes.extend(ct);
    Ok(format!("{PREFIX}{}", hex::encode(bytes)))
}
fn open(pass: &str, s: &str) -> R<(KeyPackage, PublicKeyPackage, FullViewingKey)> {
    if s.len() > 8192 {
        return Err(FAIL.into());
    }
    let buf = hex::decode(s.trim().strip_prefix(PREFIX).ok_or(FAIL)?).map_err(err)?;
    if buf.len() < 157 {
        return Err(FAIL.into());
    }
    let key = derive(pass, &buf[..16])?;
    let d = Zeroizing::new(
        XChaCha20Poly1305::new((&*key).into())
            .decrypt(
                XNonce::from_slice(&buf[16..40]),
                Payload {
                    msg: &buf[40..],
                    aad: PREFIX.as_bytes(),
                },
            )
            .map_err(err)?,
    );
    let f = FullViewingKey::from_bytes(d[..96].try_into().map_err(err)?).ok_or(FAIL)?;
    let len = u32::from_le_bytes(d[96..100].try_into().map_err(err)?) as usize;
    if len >= d.len() - 100 {
        return Err(FAIL.into());
    }
    let k = KeyPackage::deserialize(&d[100..100 + len]).map_err(err)?;
    let p = PublicKeyPackage::deserialize(&d[100 + len..]).map_err(err)?;
    if k.min_signers() != &2
        || p.verifying_shares().len() != 3
        || k.verifying_key() != p.verifying_key()
        || !p.has_even_y()
        || p.verifying_key().serialize().map_err(err)? != f.to_bytes()[..32]
        || Some(k.verifying_share()) != p.verifying_shares().get(k.identifier())
        || reddsa::frost::redpallas::keys::VerifyingShare::from(*k.signing_share())
            != *k.verifying_share()
    {
        return Err(FAIL.into());
    }
    Ok((k, p, f))
}
fn restore(shares: [String; 2], passwords: [String; 2]) -> R<Pair> {
    let [a, b] = passwords.map(Zeroizing::new);
    let (one, public, fvk) = open(&a, &shares[0])?;
    let (two, p, f) = open(&b, &shares[1])?;
    if p != public || f.to_bytes() != fvk.to_bytes() || one.identifier() == two.identifier() {
        return Err(FAIL.into());
    }
    let keys = Map::from([(*one.identifier(), one), (*two.identifier(), two)]);
    let participants = (1..=3)
        .filter(|&n| keys.contains_key(&participant(n)))
        .collect::<Vec<_>>()
        .try_into()
        .map_err(err)?;
    Ok(Pair {
        keys,
        public,
        fvk,
        participants,
    })
}
fn create(passwords: [String; 3]) -> R<Vec<String>> {
    let pw = passwords.map(Zeroizing::new);
    for i in 0..3 {
        if pw[i].trim().chars().count() < 16
            || pw[i].len() > 256
            || pw[..i].iter().any(|p| p.trim() == pw[i].trim())
        {
            return Err("Three different passwords of 16 or more characters are required".into());
        }
    }
    let (keys, p, f) = ceremony()?;
    let mut result = Vec::new();
    for (i, pass) in pw.iter().enumerate() {
        let k = keys.get(&participant((i + 1) as u16)).ok_or(FAIL)?;
        let s = seal(pass, k, &p, &f)?;
        let (a, b, c) = open(pass, &s)?;
        if a != *k || b != p || c.to_bytes() != f.to_bytes() {
            return Err(FAIL.into());
        }
        result.push(s);
    }
    Ok(result)
}
type Map<T> = BTreeMap<Identifier, T>;
fn participant(n: u16) -> Identifier {
    Identifier::try_from(n).unwrap()
}

// Model the broadcast and recipient-only DKG inboxes, without a dealer.
// No participant's complete spending key is ever constructed.
fn ceremony() -> R<(Map<KeyPackage>, PublicKeyPackage, FullViewingKey)> {
    let mut secrets = Map::new();
    let mut broadcast = Map::new();
    for id in (1..=3).map(participant) {
        let (secret, package) = dkg::part1(id, 3, 2, OsRng).map_err(err)?;
        secrets.insert(id, secret);
        broadcast.insert(id, package);
    }
    let others = |id| {
        let mut packages = broadcast.clone();
        packages.remove(&id);
        packages
    };
    let mut round_two = Map::new();
    let mut inbox = Map::<Map<_>>::new();
    for (id, secret) in secrets {
        let (next, private) = dkg::part2(secret, &others(id)).map_err(err)?;
        round_two.insert(id, next);
        for (recipient, package) in private {
            inbox.entry(recipient).or_default().insert(id, package);
        }
    }
    let mut keys = Map::new();
    let mut common = None;
    for (id, secret) in round_two {
        let (key, public) =
            dkg::part3(&secret, &others(id), inbox.get(&id).ok_or(FAIL)?).map_err(err)?;
        if !public.has_even_y() {
            return Err(FAIL.into());
        }
        if common.as_ref().is_some_and(|previous| previous != &public) {
            return Err(FAIL.into());
        }
        common = Some(public);
        keys.insert(id, key);
    }
    let public = common.ok_or(FAIL)?;
    let ak = public.verifying_key().serialize().map_err(err)?;
    // Sample independent auxiliary viewing components. Keep only an FVK that
    // Orchard itself accepts. Seal it inside each participant backup.
    let mut bytes = Zeroizing::new([0u8; 96]);
    bytes[..32].copy_from_slice(&ak);
    for _ in 0..2048 {
        OsRng.fill_bytes(&mut bytes[32..]);
        if let Some(fvk) = FullViewingKey::from_bytes(&bytes) {
            return Ok((keys, public, fvk));
        }
    }
    Err(FAIL.into())
}
