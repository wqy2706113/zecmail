// ZecMail v2 independent encryption identity.


use ring::signature::{
    Ed25519KeyPair, KeyPair,
    UnparsedPublicKey, ED25519,
};

use serde::{Deserialize, Serialize};

use crate::{
    mail_identity::{IdentityCard, verify_card},
};

const DOMAIN: &[u8] =
    b"ZecMail Encryption Identity v2\0";

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncryptionPayload {
    pub version: u8,
    pub identity: IdentityCard,
    pub encryption_key: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncryptionCard {
    pub payload: EncryptionPayload,
    pub signature: String,
}

fn signing_bytes(
    payload: &EncryptionPayload,
) -> Result<Vec<u8>, String> {
    let mut bytes = DOMAIN.to_vec();

    bytes.extend(
        serde_json::to_vec(payload)
            .map_err(|_| "Identity encoding failed")?
    );

    Ok(bytes)
}

pub fn create_binding(
    signing_seed: &[u8; 32],
    identity: IdentityCard,
    encryption_key: &[u8; 32],
) -> Result<EncryptionCard, String> {
    verify_card(&identity)?;

    let key = Ed25519KeyPair::from_seed_unchecked(
        signing_seed
    ).map_err(|_| "Invalid signing key")?;

    if hex::encode(key.public_key().as_ref())
        != identity.payload.public_key
    {
        return Err("Identity signing key mismatch".into());
    }

    let payload = EncryptionPayload {
        version: 2,
        identity,
        encryption_key: hex::encode(encryption_key),
    };

    let signature =
        key.sign(&signing_bytes(&payload)?);

    let card = EncryptionCard {
        payload,
        signature: hex::encode(signature.as_ref()),
    };

    verify_binding(&card)?;

    Ok(card)
}

pub fn verify_binding(
    card: &EncryptionCard,
) -> Result<[u8; 32], String> {
    if card.payload.version != 2 {
        return Err("Unsupported encryption identity".into());
    }

    verify_card(&card.payload.identity)?;

    let public = hex::decode(
        &card.payload.encryption_key
    ).map_err(|_| "Invalid encryption key")?;

    let public: [u8; 32] = public
        .try_into()
        .map_err(|_| "Invalid encryption key length")?;

    if public == [0u8; 32]
        || hex::encode(public)
            != card.payload.encryption_key
    {
        return Err("Invalid encryption key".into());
    }

    if card.signature.len() != 128 {
        return Err("Invalid binding signature".into());
    }

    let signer = hex::decode(
        &card.payload.identity.payload.public_key
    ).map_err(|_| "Invalid identity key")?;

    let signature = hex::decode(
        &card.signature
    ).map_err(|_| "Invalid binding signature")?;

    UnparsedPublicKey::new(
        &ED25519,
        &signer,
    ).verify(
        &signing_bytes(&card.payload)?,
        &signature,
    ).map_err(|_| "Encryption key binding failed")?;

    Ok(public)
}

