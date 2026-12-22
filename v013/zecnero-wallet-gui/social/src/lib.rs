//! Wire format shared by the desktop/mobile client and the independent relay.
//! No wallet dependency, user settings, credentials or private fields.
use ring::{
    digest::{digest, SHA256},
    signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519},
};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_WIRE: usize = 16_384;
pub const PAGE: usize = 32;
pub const MAX_EVENTS: usize = 12_000;
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_INTEGER: u64 = 9_007_199_254_740_991;
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn valid_network(s: &str) -> bool {
    matches!(s, "mainnet" | "testnet" | "regtest")
}
pub fn valid_id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub fn validate_cid(s: &str) -> bool {
    s.len() == 59
        && s.starts_with('b')
        && s == s.to_ascii_lowercase()
        && data_encoding::BASE32_NOPAD
            .decode(s[1..].to_ascii_uppercase().as_bytes())
            .is_ok_and(|v| v.len() == 36 && v.starts_with(&[1, 0x55, 0x12, 32]))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Media {
    pub cid: String,
    pub thumb: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub bio: String,
    pub avatar: String,
    pub banner: String,
    pub mail: String,
    pub tip: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub version: u8,
    pub network: String,
    pub author: String,
    pub created: u64,
    pub seq: u64,
    pub kind: String,
    pub target: String,
    pub text: String,
    pub media: Vec<Media>,
    pub profile: Option<Profile>,
    pub id: String,
    pub signature: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub kind: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub media: Vec<Media>,
    pub profile: Option<Profile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub cursor: usize,
    pub events: Vec<Event>,
}

pub fn key(seed: &[u8; 32]) -> Result<Ed25519KeyPair, String> {
    Ed25519KeyPair::from_seed_unchecked(seed).map_err(|_| "Invalid social seed".into())
}
pub fn author(seed: &[u8; 32]) -> Result<String, String> {
    Ok(hex::encode(key(seed)?.public_key()))
}

fn safe(s: &str) -> bool {
    !s.chars().any(|c| {
        (c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    })
}

impl Event {
    // The seller signs the confirmation policy as part of the event text.
    // Unmarked offers retain their original terms across client upgrades.
    fn z_seller_terms(&self) -> (&str, bool) {
        if self.network == "mainnet" && matches!(self.kind.as_str(), "zlist2" | "zupgrade") {
            if let Some(body) = self.text.strip_suffix("|6") {
                return (body, true);
            }
        }
        (&self.text, false)
    }

    /// Listing price, unified address, and explicit six-confirmation opt-in.
    pub fn z_listing(&self) -> Option<(&str, &str, bool)> {
        if !matches!(self.kind.as_str(), "zask" | "zlist2") {
            return None;
        }
        let (body, six) = self.z_seller_terms();
        let (price, address) = body.split_once('|')?;
        let value = price.parse::<u64>().ok()?;
        ((54..=2_100_000_000_000_000).contains(&value)
            && value.to_string() == price
            && (20..=1024).contains(&address.len())
            && address.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some((price, address, six))
    }

    /// Display-only listing ID and the policy authorized by its seller.
    pub fn z_upgrade(&self) -> Option<(&str, bool)> {
        let (listing, six) = self.z_seller_terms();
        (self.kind == "zupgrade" && valid_id(listing)).then_some((listing, six))
    }

    fn canonical(&self) -> Vec<u8> {
        // An array fixes ordering even for encoders with unordered maps.
        let media: Vec<_> = self
            .media
            .iter()
            .map(|m| (&m.cid, &m.thumb, m.width, m.height))
            .collect();
        let profile = self
            .profile
            .as_ref()
            .map(|p| (&p.name, &p.bio, &p.avatar, &p.banner, &p.mail, &p.tip));
        serde_json::to_vec(&(
            "ZSOCIAL1",
            self.version,
            &self.network,
            &self.author,
            self.created,
            self.seq,
            &self.kind,
            &self.target,
            &self.text,
            media,
            profile,
        ))
        .expect("fixed tuple of JSON primitives")
    }
    fn hash(&self) -> ring::digest::Digest {
        digest(&SHA256, &self.canonical())
    }

    pub fn sign(
        seed: &[u8; 32],
        network: &str,
        created: u64,
        seq: u64,
        draft: Draft,
    ) -> Result<Self, String> {
        let signer = key(seed)?;
        let mut e = Self {
            version: 1,
            network: network.into(),
            author: hex::encode(signer.public_key()),
            created,
            seq,
            kind: draft.kind,
            target: draft.target,
            text: draft.text,
            media: draft.media,
            profile: draft.profile,
            id: String::new(),
            signature: String::new(),
        };
        let hash = e.hash();
        e.id = hex::encode(hash);
        e.signature = hex::encode(signer.sign(hash.as_ref()));
        e.verify(network, now())?;
        Ok(e)
    }
    pub fn verify(&self, network: &str, at: u64) -> Result<(), String> {
        if self.version != 1 || self.network != network || !valid_network(network) {
            return Err("Unsupported version or network".into());
        }
        if self.created == 0
            // A purchase is constrained by the mined reservation and the
            // consensus expiry height. Clock skew must not orphan its payment.
            || self.created > MAX_INTEGER
            || (!matches!(self.kind.as_str(),"zsettle2"|"pinpay") && self.created > at.saturating_add(300))
            || !(1..=MAX_INTEGER).contains(&self.seq)
        {
            return Err("Invalid event time or sequence".into());
        }
        if !valid_id(&self.author)
            || !valid_id(&self.id)
            || self.signature.len() != 128
            || self.signature != self.signature.to_ascii_lowercase()
            || self.wire_len() > MAX_WIRE
        {
            return Err("Malformed or oversized event".into());
        }
        let zid = self.kind.starts_with('z');
        let wants_target = match self.kind.as_str() {
            "post" | "profile" | "zmint" => false,
            "zbind" | "zunbind" | "zpick" | "zlevel" | "zask" | "zbid" | "zlock" | "zdrop"
            | "zfill" | "zlist2" | "zupgrade" | "zhold2" | "zsettle2" | "pinlock" | "pinpay" => {
                true
            }
            "reaction" | "reply" | "repost" | "delete" | "follow" | "unfollow" => true,
            _ => return Err("Unknown social event".into()),
        };
        if (wants_target && !valid_id(&self.target))
            || (!wants_target && !self.target.is_empty())
            || (matches!(self.kind.as_str(), "follow" | "unfollow") && self.author == self.target)
        {
            return Err("Invalid event target".into());
        }
        if self.text.len() > 4000
            || !safe(&self.text)
            || self.media.len() > 9
            || self.media.iter().any(|m| {
                !validate_cid(&m.cid)
                    || !validate_cid(&m.thumb)
                    || !(1..=6000).contains(&m.width)
                    || !(1..=6000).contains(&m.height)
                    || m.width * m.height > 24_000_000
            })
        {
            return Err("Invalid social text or image".into());
        }
        let body = matches!(self.kind.as_str(), "post" | "reply" | "repost");
        if zid {
            let hex = |s: &str| {
                s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            };
            let valid = match self.kind.as_str() {
                "zmint" => self.text.len() == 1024 && hex(&self.text),
                "zbind" => self.text.len() <= 256 && !self.text.is_empty(),
                "zpick" | "zunbind" => self.text.is_empty(),
                "zlevel" => self
                    .text
                    .parse::<u32>()
                    .is_ok_and(|m| (1..=192000).contains(&m) && m.to_string() == self.text),
                "zhold2" => self
                    .text
                    .split_once('|')
                    .is_some_and(|(listing, marker)| valid_id(listing) && valid_id(marker)),
                "zsettle2" => {
                    let parts: Vec<_> = self.text.split('|').collect();
                    matches!(parts.as_slice(), [listing, order, marker, price, address, deadline]
                        if valid_id(listing) && valid_id(order) && valid_id(marker)
                        && price.parse::<u64>().is_ok_and(|v| (54..=2_100_000_000_000_000).contains(&v) && v.to_string() == *price)
                        && (20..=1024).contains(&address.len()) && address.bytes().all(|c|c.is_ascii_alphanumeric())
                        && deadline.parse::<u32>().is_ok_and(|v|v>0 && v.to_string()==*deadline))
                }
                "zask" | "zlist2" => self.z_listing().is_some(),
                "zupgrade" => self.z_upgrade().is_some(),
                _ => valid_id(&self.text),
            };
            if !valid || !self.media.is_empty() || self.profile.is_some() {
                return Err("Invalid Z identity event".into());
            }
        }
        let pin = matches!(self.kind.as_str(), "pinlock" | "pinpay");
        if pin && (!self.media.is_empty() || self.text.is_empty() || self.text.len() > 2000) {
            return Err("Invalid pin".into());
        }
        if (!body && !zid && !pin && !(self.media.is_empty() && self.text.is_empty()))
            || (body
                && self.kind != "repost"
                && self.text.trim().is_empty()
                && self.media.is_empty())
            || (self.kind == "profile") != self.profile.is_some()
        {
            return Err("Invalid event body".into());
        }
        if let Some(p) = &self.profile {
            if p.name.len() > 96
                || p.bio.len() > 800
                || p.mail.len() > 4096
                || p.tip.len() > 1024
                || !safe(&p.name)
                || !safe(&p.bio)
                || !safe(&p.mail)
                || !p.tip.bytes().all(|b| b.is_ascii_alphanumeric())
                || [&p.avatar, &p.banner]
                    .iter()
                    .any(|s| !s.is_empty() && !validate_cid(s))
            {
                return Err("Invalid public profile".into());
            }
        }
        let hash = self.hash();
        if hex::encode(hash) != self.id {
            return Err("Invalid event hash".into());
        }
        let pk = hex::decode(&self.author).map_err(|_| "Invalid author")?;
        let encoded = curve25519_dalek::edwards::CompressedEdwardsY::from_slice(&pk)
            .map_err(|_| "Invalid author")?;
        let point = encoded.decompress().ok_or("Invalid author")?;
        if point.compress() != encoded || point.is_small_order() || !point.is_torsion_free() {
            return Err("Invalid author".into());
        }
        let sig = hex::decode(&self.signature).map_err(|_| "Invalid signature")?;
        UnparsedPublicKey::new(&ED25519, pk)
            .verify(hash.as_ref(), &sig)
            .map_err(|_| "Invalid signature".into())
    }
    pub fn wire_len(&self) -> usize {
        serde_json::to_vec(self).expect("event serialization").len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn post() -> Event {
        Event::sign(
            &[12; 32],
            "regtest",
            1700000000,
            1,
            Draft {
                kind: "post".into(),
                text: "#隐私\n한글".into(),
                ..Default::default()
            },
        )
        .unwrap()
    }
    #[test]
    fn domain_and_signature() {
        let e = post();
        // Independent Node crypto Ed25519 vector, documented in ZSOCIAL1.
        assert_eq!(
            e.id,
            "f44e16776f24b95239a1660026eeb1efae105acedc1d0bbc95573269b7e8cafe"
        );
        assert_eq!(e.signature, "dc12cff83da9568aae41cca11bec202911df5e8bf4914fec3584e840cd96fe136d603e38915135a3c815119c627b35c8e9aa901f6d912e0ebbdc77e1d9899e01");
        assert!(e.verify("regtest", e.created).is_ok());
        assert!(e.verify("mainnet", e.created).is_err());
        assert!(e.verify("regtest", e.created - 301).is_err());
        let mut bad = e.clone();
        bad.text.push('!');
        assert!(bad.verify("regtest", now()).is_err());
        bad = e.clone();
        bad.signature = "00".repeat(64);
        assert!(bad.verify("regtest", now()).is_err());
        bad = e.clone();
        bad.version = 2;
        assert!(bad.verify("regtest", now()).is_err());
        let mut value = serde_json::to_value(e).unwrap();
        value["extra"] = true.into();
        assert!(serde_json::from_value::<Event>(value).is_err());
    }
    #[test]
    fn bounds() {
        let mut e = post();
        e.text = "x".repeat(4001);
        assert!(e.verify("regtest", now()).is_err());
        let cid = format!(
            "b{}",
            data_encoding::BASE32_NOPAD
                .encode(&[&[1, 85, 18, 32][..], &[2; 32][..]].concat())
                .to_lowercase()
        );
        assert!(validate_cid(&cid));
        assert!(!validate_cid(&cid.to_uppercase()));
        let mut draft = Draft {
            kind: "post".into(),
            media: vec![
                Media {
                    cid: cid.clone(),
                    thumb: cid,
                    width: 1,
                    height: 2
                };
                9
            ],
            ..Default::default()
        };
        assert!(Event::sign(&[1; 32], "testnet", now(), 1, draft.clone()).is_ok());
        draft.media.push(draft.media[0].clone());
        assert!(Event::sign(&[1; 32], "testnet", now(), 2, draft).is_err());
    }
}
