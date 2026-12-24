//! Native wallet backups and narrowly scoped, interactive disclosures.
//! Do not log errors from deserializing an imported file or viewing key.
use super::*;
use zecnero_wallet::{AddressKind, ViewScope};
use zeroize::Zeroize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletCapabilities {
    watch_only: bool,
    incoming_only: bool,
    transparent: Vec<String>,
}

#[tauri::command]
pub async fn wallet_capabilities(app: State<'_, AppState>) -> Result<WalletCapabilities, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        let guard = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = guard.as_ref().ok_or("The wallet is locked.")?;
        Ok(WalletCapabilities {
            watch_only: w.is_watch_only(),
            incoming_only: w.view_scope() == ViewScope::Incoming,
            transparent: w
                .addresses()
                .into_iter()
                .filter(|a| matches!(a.kind, AddressKind::Receive | AddressKind::Imported))
                .map(|a| a.address)
                .collect(),
        })
    })
    .await
}

pub struct Disclosure(Zeroizing<String>);
impl Serialize for Disclosure {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0.as_str())
    }
}

#[tauri::command]
pub async fn wallet_secret(
    app: State<'_, AppState>,
    passphrase: String,
    kind: String,
    address: Option<String>,
) -> Result<Disclosure, String> {
    let passphrase = Zeroizing::new(passphrase);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let guard = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = guard.as_ref().ok_or("The wallet is locked.")?;
        let unavailable = "This key is unavailable in this wallet.";
        let value = match kind.as_str() {
            "wif" => {
                let addr = address.ok_or(unavailable)?;
                if !w.addresses().iter().any(|a| {
                    a.address == addr
                        && matches!(a.kind, AddressKind::Receive | AddressKind::Imported)
                }) {
                    return Err(unavailable.into());
                }
                w.export_wif(&passphrase, &addr).map_err(msg)?
            }
            "seed" => {
                w.reauthenticate(&passphrase).map_err(msg)?;
                Zeroizing::new(w.reveal_seed(&passphrase).map_err(msg)?.phrase().to_owned())
            }
            "ufvk" | "uivk" => {
                w.reauthenticate(&passphrase).map_err(msg)?;
                let mut v = w
                    .export_viewing_keys(&passphrase)
                    .map_err(|_| unavailable)?;
                let key = if kind == "ufvk" {
                    v.ufvk.take()
                } else {
                    Some(std::mem::take(&mut v.uivk))
                };
                v.uivk.zeroize();
                v.ufvk.zeroize();
                v.sapling_extfvk.zeroize();
                v.sapling_uivk.zeroize();
                v.sapling_ivk.zeroize();
                Zeroizing::new(key.ok_or(unavailable)?)
            }
            _ => return Err(unavailable.into()),
        };
        Ok(Disclosure(value))
    })
    .await
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn wallet_backup(
    app: State<'_, AppState>,
    passphrase: String,
    handle: tauri::AppHandle,
) -> Result<String, String> {
    let passphrase = Zeroizing::new(passphrase);
    let file = android_documents::Document::new(&handle, "zmb")?;
    let path = file.path.clone();
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let guard = lock_for(&app.wallet, WALLET_WAIT)?;
        let wallet = guard.as_ref().ok_or("The wallet is locked.")?;
        wallet
            .write_backup(&path, &passphrase)
            .map_err(backup_error)
    })
    .await?;
    // No wallet lock or passphrase is retained while the user chooses a destination.
    file.save(&handle).await
}

fn backup_error(err: WalletError) -> String {
    match err {
        WalletError::WrongPassphrase => msg(err),
        WalletError::Refused(why) => why,
        _ => "Backup failed. Check local storage and encrypted mail files.".into(),
    }
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn wallet_backup(app: State<'_, AppState>, passphrase: String) -> Result<String, String> {
    let passphrase = Zeroizing::new(passphrase);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let guard = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = guard.as_ref().ok_or("The wallet is locked.")?;
        // The existing private wallet directory has protected inheritance on Windows.
        // No caller-supplied path, overwrite, or world-readable Downloads copy.
        let target = w.path().with_file_name(format!(
            "ZecMail-{}-{:016x}.zmb",
            w.network(),
            rand::random::<u64>()
        ));
        w.write_backup(&target, &passphrase).map_err(backup_error)?;
        Ok(target.display().to_string())
    })
    .await
}

fn fresh_slot(app: &AppState) -> Result<(PathBuf, Network, RpcConfig), String> {
    let path = app.wallet_path();
    if app.unlocked.load(Ordering::SeqCst) || path.exists() {
        return Err("A wallet already exists for this network.".into());
    }
    let s = lock(&app.settings);
    Ok((path, s.network, s.rpc_config()))
}

fn activate(app: &AppState, mut wallet: Wallet) -> Result<(), String> {
    apply_network_flags(app, &mut wallet)?;
    {
        let mut settings = lock(&app.settings);
        if settings.network != wallet.network() {
            return Err("The network changed. Reopen the wallet on its original network.".into());
        }
        settings.set_verified(wallet.path(), true);
        settings.save(&app.config_dir)?;
    }
    app.set_wallet(Some(wallet))
}

#[tauri::command]
pub async fn restore_watch(
    app: State<'_, AppState>,
    viewing_key: String,
    passphrase: String,
    confirm: String,
    birthday: Option<String>,
) -> Result<(), String> {
    let key = Zeroizing::new(viewing_key);
    let passphrase = Zeroizing::new(passphrase);
    let confirm = Zeroizing::new(confirm);
    check_new_passphrase(&passphrase, &confirm)?;
    let start = parse_birthday(birthday.as_deref())?.unwrap_or(1);
    let invalid = "Enter a supported viewing key for the selected network. An address does not grant viewing or spending access.";
    if key.len() > 4096 || !key.is_ascii() {
        return Err(invalid.into());
    }
    blocking(&app, move |app| {
        let (path, net, rpc) = fresh_slot(app)?;
        let wallet = Wallet::import_viewing_key(&path, &passphrase, net, rpc, &key, start)
            .map_err(|_| invalid.to_string())?;
        activate(app, wallet)
    })
    .await
}

#[tauri::command]
pub async fn restore_backup(
    app: State<'_, AppState>,
    passphrase: String,
    archive: String,
) -> Result<(), String> {
    let passphrase = Zeroizing::new(passphrase);
    let archive = Zeroizing::new(archive);
    blocking(&app, move |app| {
        let (path, net, rpc) = fresh_slot(app)?;
        let wallet = Wallet::restore_backup(&path, &passphrase, net, rpc, archive.as_bytes())
            .map_err(|err| match err {
                WalletError::FileExists(_) => "Existing wallet or mail files would be overwritten. Restore into a fresh profile.",
                WalletError::WrongNetwork { .. } => "Select the same network as the backup.",
                WalletError::Refused(ref why) if why == "Choose Restore complete backup for this file." => "Choose Restore complete backup for this file.",
                _ => "Cannot restore. Check the backup file, password and available storage.",
            })?;
        activate(app, wallet)
    }).await
}

// Complete backup is a distinct, opt-in operation. Legacy .zmb and .wallet
// restoration must not silently skip the community part of a v2 archive.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MigrationRequest {
    passphrase: String,
    community_password: String,
    #[serde(default)]
    mail_password: String,
    network: String,
    approved: bool,
}

impl Drop for MigrationRequest {
    fn drop(&mut self) {
        self.passphrase.zeroize();
        self.community_password.zeroize();
        self.mail_password.zeroize();
    }
}

impl MigrationRequest {
    fn check(&self, net: Network) -> Result<(), String> {
        if !self.approved || self.network != net.to_string().to_ascii_lowercase() {
            return Err("Confirm this operation on the current network.".into());
        }
        if self.passphrase.is_empty() || self.community_password.is_empty() {
            return Err("Enter the wallet and community passwords.".into());
        }
        Ok(())
    }
}

fn make_migration_backup(
    app: &AppState,
    req: &MigrationRequest,
    path: Option<PathBuf>,
) -> Result<String, String> {
    refuse_during_setup(app)?;
    let guard = lock_for(&app.wallet, WALLET_WAIT)?;
    let w = guard.as_ref().ok_or("The wallet is locked.")?;
    req.check(w.network())?;
    if w.is_watch_only() {
        return Err("This key is unavailable in this wallet.".into());
    }
    w.reauthenticate(&req.passphrase).map_err(msg)?;
    let target = path.unwrap_or_else(|| {
        w.path().with_file_name(format!(
            "ZecMail-complete-{}-{:032x}.zmb",
            w.network(),
            rand::random::<u128>()
        ))
    });
    let community = community::migration::export(app, &req.network, &req.community_password)?;
    w.write_migration(&target, &req.passphrase, &req.mail_password, &community)
        .map_err(backup_error)?;
    Ok(target.display().to_string())
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn migration_backup(
    app: State<'_, AppState>,
    req: MigrationRequest,
) -> Result<String, String> {
    blocking(&app, move |app| make_migration_backup(app, &req, None)).await
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn migration_backup(
    app: State<'_, AppState>,
    req: MigrationRequest,
    handle: tauri::AppHandle,
) -> Result<String, String> {
    let file = android_documents::Document::new(&handle, "zmb")?;
    let path = file.path.clone();
    blocking(&app, move |app| {
        make_migration_backup(app, &req, Some(path))
    })
    .await?;
    file.save(&handle).await
}

fn restore_migration_files(
    app: &AppState,
    req: &MigrationRequest,
    archive: &[u8],
) -> Result<Wallet, String> {
    refuse_during_setup(app)?;
    let (path, net, rpc) = fresh_slot(app)?;
    req.check(net)?;
    let slot = community::migration::Destination::new(&app.config_dir, &req.network)?;
    Wallet::restore_migration(
        &path,
        &req.passphrase,
        net,
        rpc,
        archive,
        &req.mail_password,
        |packet| {
            slot.prepare(packet, &req.community_password)
                .map_err(WalletError::Refused)
        },
    )
    .map_err(|e| match e {
        WalletError::Refused(why) => why,
        WalletError::FileExists(_) => {
            "Existing wallet or mail files would be overwritten. Restore into a fresh profile."
                .into()
        }
        WalletError::WrongNetwork { .. } => "Select the same network as the backup.".into(),
        _ => "Cannot restore. Check the backup file, password and available storage.".into(),
    })
}

#[tauri::command]
pub async fn migration_restore(
    app: State<'_, AppState>,
    req: MigrationRequest,
    archive: String,
) -> Result<(), String> {
    let archive = Zeroizing::new(archive);
    blocking(&app, move |app| {
        let wallet = restore_migration_files(app, &req, archive.as_bytes())?;
        activate(app, wallet).map_err(|_| {
            "Encrypted files restored. Reopen the wallet on the selected network.".to_string()
        })
    })
    .await
}

#[tauri::command]
pub async fn migration_history(
    app: State<'_, AppState>,
    req: MigrationRequest,
) -> Result<Vec<community::migration::Room>, String> {
    let epoch = app.mail_epoch.load(Ordering::SeqCst);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let guard = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = guard.as_ref().ok_or("The wallet is locked.")?;
        if w.is_watch_only() || epoch != app.mail_epoch.load(Ordering::SeqCst) {
            return Err("The wallet changed. Try again.".into());
        }
        req.check(w.network())?;
        w.reauthenticate(&req.passphrase).map_err(msg)?;
        community::migration::read_history(app, &req.network, &req.community_password)
    })
    .await
}
