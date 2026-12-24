//! Explicit proof of control of a ZecMail identity. The outer ZSOCIAL1
//! signature authenticates the author; the inner signature binds their
//! current mint to a mail key without publishing the underlying mail card.
use super::super::{blocking, lock, lock_for, msg, status, AppState, WALLET_WAIT};
use super::{zid, LOCKED};
use std::sync::atomic::Ordering;
use tauri::State;
use zecnero_wallet::mail_identity::ZMailProof;
use zsocial::Event;

/// Caller also verifies the social envelope and ordered ownership history.
pub(super) fn valid(e: &Event) -> bool {
    if e.kind != "zbind" || e.profile.is_some() || !e.media.is_empty() || e.text.len() > 256 {
        return false;
    }
    let Ok(proof) = serde_json::from_str::<ZMailProof>(&e.text) else {
        return false;
    };
    serde_json::to_string(&proof).is_ok_and(|canonical| canonical == e.text)
        && proof.verify(&e.network, &e.author, &e.target)
}

/// The caller can select a mint, never a network, social author, mail key,
/// or arbitrary data to sign. No send or event publication occurs here.
#[tauri::command]
pub(crate) async fn z_mail_proof(
    app: State<'_, AppState>,
    asset: String,
) -> Result<ZMailProof, String> {
    blocking(&app, move |app| {
        if !zsocial::valid_id(&asset) {
            return Err("Invalid Z identity".into());
        }
        let epoch = app.mail_epoch.load(Ordering::SeqCst);
        let state = status(app);
        if !state.unlocked || state.needs_backup {
            return Err("The wallet is locked.".into());
        }
        let network = match state.network {
            zecnero_wallet::Network::Mainnet => "mainnet",
            zecnero_wallet::Network::Testnet => "testnet",
            zecnero_wallet::Network::Regtest => "regtest",
        };
        // Use the same lock ordering as wallet switching and chain previews.
        let wallet = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = wallet
            .as_ref()
            .filter(|w| {
                w.network() == state.network && app.mail_epoch.load(Ordering::SeqCst) == epoch
            })
            .ok_or(LOCKED)?;
        let (author, generation) = {
            let session = lock(&app.social.vault);
            let v = session
                .as_ref()
                .filter(|v| v.network == network)
                .ok_or(LOCKED)?;
            if !v.chain.enabled || !zid::owns(v, &asset) {
                return Err("A confirmed Z identity you own is required".into());
            }
            (v.me.clone(), v.generation)
        };
        let proof = w.mail_z_proof(&author, &asset).map_err(msg)?;
        let session = lock(&app.social.vault);
        let v = session
            .as_ref()
            .filter(|v| v.generation == generation)
            .ok_or(LOCKED)?;
        if !v.chain.enabled || !zid::owns(v, &asset) {
            return Err("A confirmed Z identity you own is required".into());
        }
        Ok(proof)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn only_an_exact_mail_proof_for_this_social_identity_is_valid() {
        let signer = Ed25519KeyPair::from_seed_unchecked(&[31; 32]).unwrap();
        let author = "1a".repeat(32);
        let asset = "8b".repeat(32);
        let msg = format!("ZecMail Z Identity Binding v1\0regtest\0{author}\0{asset}");
        let key = hex::encode(signer.public_key().as_ref());
        let sig = hex::encode(signer.sign(msg.as_bytes()).as_ref());
        let mut e = Event {
            version: 1,
            network: "regtest".into(),
            author,
            created: 1,
            seq: 1,
            kind: "zbind".into(),
            target: asset,
            text: format!(r#"{{"key":"{key}","sig":"{sig}"}}"#),
            media: vec![],
            profile: None,
            id: String::new(),
            signature: String::new(),
        };
        assert!(valid(&e));
        let original = e.clone();
        e.network = "mainnet".into();
        assert!(!valid(&e));
        e = original.clone();
        e.author = "2a".repeat(32);
        assert!(!valid(&e));
        e = original.clone();
        e.target = "4b".repeat(32);
        assert!(!valid(&e));
        e = original.clone();
        e.kind = "post".into();
        assert!(!valid(&e));
        for malformed in [
            original.text.replace(&key, &key.to_uppercase()),
            original.text.replace(&sig, &"00".repeat(64)),
            format!(r#"{{"key":"{key}","sig":"{sig}","other":true}}"#),
            format!(r#"{{"key":"{key}","sig":"{sig}","key":"{key}"}}"#),
            format!("{} ", original.text),
        ] {
            e = original.clone();
            e.text = malformed;
            assert!(!valid(&e));
        }
    }
}
