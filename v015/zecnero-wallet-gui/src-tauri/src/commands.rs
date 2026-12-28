//! Tauri commands. Each one is a thin call into `zecnero_wallet`; nothing
//! here derives keys, selects coins, computes fees or signs.
//!
//! Threads and locks. Every command is `async`, so none runs on the main
//! (UI) thread: Tauri runs a plain `fn` command there, and one that waited
//! for the wallet froze the window blank ("Not responding", 0.2.0). Wallet
//! work runs on the blocking pool. The wallet itself sits behind one mutex
//! that is only ever held for local work (at most seconds, while signing a
//! shielded transaction), never across network I/O, and commands wait for it
//! with a timeout. All network I/O happens in the sync worker (`worker.rs`)
//! or, for a broadcast, after the lock is released. Pages read a snapshot
//! (`View`) that the worker refreshes, so balance, history and the receive
//! addresses show at once from local data, with or without a node.
//!
//! Secret inputs are wrapped in `Zeroizing` and never logged. Secrets
//! disclosed by the vault require fresh authentication for each request.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use tauri::State;
use zecnero_wallet::{
    default_wallet_path, format_zmr, parse_zmr, Balance, HistoryEntry, Network, NodeMode, RpcConfig, SendPreview,
    Wallet, WalletError, WalletSyncState,
};
use zeroize::Zeroizing;

use crate::onboarding::{Answer, Onboarding, Question};
use crate::qr;
use crate::settings::{Settings, SettingsView};
use crate::status::{group, sync_view, NodeState, SyncView};
use crate::worker::Worker;

#[cfg(target_os = "android")]
pub(crate) mod android_documents;

#[path = "community/mod.rs"]
pub(crate) mod community;
#[path = "vault.rs"]
pub(crate) mod vault;
#[path = "mining/mod.rs"]
pub(crate) mod mining;

/// Passphrases shorter than this are refused. The wallet file is only as
/// safe as its passphrase once someone has a copy of it.
const MIN_PASSPHRASE: usize = 10;
pub const HISTORY_LIMIT: usize = 500;
const RECENT: usize = 5;
/// Longest wait for the wallet lock (held for signing a shielded send).
const WALLET_WAIT: Duration = Duration::from_secs(20);
/// Longest wait for a fresh sync round before a preview.
const ROUND_WAIT: Duration = Duration::from_secs(45);
const BUSY: &str = "The wallet is busy signing or saving. Try again in a moment.";

/// Everything the pages show, refreshed after each sync round and each local
/// change. Its lock is only held to copy.
#[derive(Clone, Default)]
pub struct View {
    pub watch_only: bool,
    pub incoming_only: bool,
    pub network: Option<Network>,
    pub rpc: Option<RpcConfig>,
    pub balance: Option<Balance>,
    pub history: Vec<HistoryEntry>,
    pub t_address: String,
    /// The Sapling address; empty where the network is Orchard only.
    pub z_address: String,
    /// The unified address, the default receive address (library API v4): Orchard and,
    /// before NU2, Sapling receivers (library API v4.4).
    pub u_address: String,
    /// Payments are shielded-only now (library API v3.2): transparent addresses only
    /// receive mined coins.
    pub shielded_only: bool,
    /// A payment built now may use Sapling (library API v4.4): on the Testnet, before NU2.
    /// From NU2 nobody can pay a Sapling address and Sapling notes cannot be spent.
    pub sapling_allowed: bool,
    /// The first block with no Sapling (NU2 on the Testnet), where known.
    pub orchard_only_height: Option<u32>,
    pub sync: WalletSyncState,
    pub node: NodeState,
}

pub struct App {
    #[cfg(any(desktop, target_os = "android"))]
    pub(crate) mining: Mutex<mining::Session>,
    pub(crate) full_node: crate::fullnode::Service,
    social: community::Session,
    config_dir: PathBuf,
    /// Where the wallet files are, if not the library's default folder.
    wallet_dir: Option<PathBuf>,
    settings: Mutex<Settings>,
    pub(crate) wallet: Mutex<Option<Wallet>>,
    onboarding: Mutex<Option<Onboarding>>,
    /// Previews shown on the confirm screen, by id. The page only ever sends
    /// an id back, so what gets signed is exactly what the library previewed.
    previews: Mutex<HashMap<String, SendPreview>>,
    mail_preview: Mutex<Option<(SendPreview, zecnero_wallet::wallet::MailDelivery)>>,
    mail_hpke: Mutex<mail_privacy::Vault>,
    mail_epoch: std::sync::atomic::AtomicU64,
    // Odd only during a Mainnet HPKE grant. Attachment jobs can recheck
    // their grant without taking the wallet lock inside the community lock.
    mail_hpke_epoch: std::sync::atomic::AtomicU64,

    /// The open wallet's scan progress handle, read without the wallet lock.
    pub(crate) progress: Mutex<Option<Arc<zecnero_wallet::sapling::ScanProgress>>>,
    /// Mirrors `wallet.is_some()`, so `app_state` never waits for the wallet.
    unlocked: AtomicBool,
    pub(crate) view: Mutex<View>,
    pub(crate) worker: Worker,
}

pub type AppState = Arc<App>;

impl App {
    pub(crate) fn stop_ipfs(&self) {
        self.social.stop_ipfs();
    }

    pub fn new(config_dir: PathBuf) -> AppState {
        // For testing a packaged build without the user's wallet files.
        let wallet_dir =
            std::env::var_os("ZECNERO_GUI_WALLET_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| config_dir.join("wallets"));

        let app = Self::with_wallet_dir(config_dir, Some(wallet_dir));
        let (net, cfg) = { let s = lock(&app.settings); (s.network, s.rpc_config()) };
        app.full_node.select(net, &cfg);
        app
    }

    fn with_wallet_dir(config_dir: PathBuf, wallet_dir: Option<PathBuf>) -> AppState {
        let settings = Settings::load(&config_dir);
        Arc::new(App {
            #[cfg(any(desktop, target_os = "android"))]
            mining: Default::default(),
            full_node: Default::default(),
            social: community::Session::default(),
            config_dir,
            wallet_dir,
            settings: Mutex::new(settings),
            wallet: Mutex::new(None),
            onboarding: Mutex::new(None),
            previews: Mutex::new(HashMap::new()),
            mail_preview: Mutex::new(None),
            mail_hpke: Mutex::new(mail_privacy::Vault::default()),
            mail_epoch: std::sync::atomic::AtomicU64::new(0),
            mail_hpke_epoch: std::sync::atomic::AtomicU64::new(0),

            progress: Mutex::new(None),
            unlocked: AtomicBool::new(false),
            view: Mutex::new(View::default()),
            worker: Worker::default(),
        })
    }

    /// Opens (`Some`) or closes (`None`) the wallet. Opening shows its local
    /// state at once and starts the sync worker; closing stops the worker
    /// and drops the wallet, which zeroizes its secrets.
    fn set_wallet(self: &Arc<Self>, w: Option<Wallet>) -> Result<(), String> {
        // Revoke the Android session before waiting on sync or the wallet
        // mutex. The second close below also invalidates any intervening review.
        #[cfg(target_os = "android")]
        mining::shutdown(self);
        self.worker.stop();
        let mut guard = lock_for(&self.wallet, Duration::from_secs(60))?;
        #[cfg(any(desktop, target_os = "android"))]
        let mut mining_session = lock(&self.mining);
        #[cfg(any(desktop, target_os = "android"))]
        mining_session.close();
        self.mail_epoch.fetch_add(1, Ordering::SeqCst);
        self.reset_hpke_grant();
        self.social.clear();
        lock(&self.mail_preview).take();
        *lock(&self.mail_hpke) = mail_privacy::Vault::default();

        self.unlocked.store(w.is_some(), Ordering::SeqCst);
        *guard = w;
        match guard.as_mut() {
            Some(w) => {
                if w.network() == Network::Mainnet && w.mail_hpke_enabled() {
                    w.mail_set_hpke_mainnet(false, false).map_err(msg)?;
                }
                w.set_auto_sync(false);
                *lock(&self.progress) = Some(w.scan_progress());
                let mut v = View { node: NodeState { pending: true, ..Default::default() }, ..Default::default() };
                fill_view(&mut v, w);
                let pair = (w.network(), w.rpc_config().clone());
                *lock(&self.view) = v;
                drop(guard);
                self.full_node.select(pair.0, &pair.1);
                self.worker.start(Arc::clone(self));
            }
            None => {
                *lock(&self.progress) = None;
                *lock(&self.view) = View::default();
            }
        }
        Ok(())
    }

    fn wallet_path(&self) -> PathBuf {
        let p = default_wallet_path(lock(&self.settings).network);
        match (&self.wallet_dir, p.file_name()) {
            (Some(dir), Some(name)) => dir.join(name),
            _ => p,
        }
    }

    // Only called with the wallet mutex held. Advancing even when already
    // disabled also invalidates a pending approval during a wallet switch.
    fn reset_hpke_grant(&self) {
        let current = self.mail_hpke_epoch.load(Ordering::SeqCst);
        self.mail_hpke_epoch.store((current | 1).wrapping_add(1), Ordering::SeqCst);
    }

    // Check after entering the wallet mutex, including after a sync wait.
    fn check_mail_session(&self, epoch: u64) -> Result<(), WalletError> {
        if self.mail_hpke_epoch.load(Ordering::SeqCst) != epoch {
            return Err(WalletError::Refused("HPKE wallet session changed. Unlock or preview again.".into()));
        }
        Ok(())
    }
}

/// Copies the wallet's local state into the view. Local and quick.
pub(crate) fn fill_view(v: &mut View, w: &Wallet) {
    v.watch_only = w.is_watch_only();
    v.incoming_only = w.view_scope() == zecnero_wallet::ViewScope::Incoming;
    v.network = Some(w.network());
    v.rpc = Some(w.rpc_config().clone());
    v.balance = Some(w.local_balance());
    v.history = w.local_history(HISTORY_LIMIT);
    v.sapling_allowed = w.sapling_allowed();
    v.orchard_only_height = w.network().orchard_only_height();
    if v.watch_only {
        v.t_address.clear();
        v.z_address = if v.sapling_allowed {
            w.sapling_address().map(|a| a.address).unwrap_or_default()
        } else { String::new() };
    } else if let Ok((t, z)) = w.current_addresses() {
        v.t_address = t.address;
        // Where Sapling is not allowed the second address is the unified one (library API v4.3).
        v.z_address = if v.sapling_allowed { z.address } else { String::new() };
    }
    if let Ok(u) = w.unified_address() {
        v.u_address = u.address;
    }
    v.sync = w.sync_state();
    v.shielded_only = w.shielded_only();
}

/// For locks that are only ever held for a moment.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding a lock must not wedge the app; the data behind
    // these locks stays consistent because every update is a single assignment.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// For the wallet: waits at most `wait`, then gives up with a message.
pub(crate) fn lock_for<T>(m: &Mutex<T>, wait: Duration) -> Result<MutexGuard<'_, T>, String> {
    let t = Instant::now();
    loop {
        match m.try_lock() {
            Ok(g) => return Ok(g),
            Err(TryLockError::Poisoned(p)) => return Ok(p.into_inner()),
            Err(TryLockError::WouldBlock) if t.elapsed() < wait => std::thread::sleep(Duration::from_millis(10)),
            Err(TryLockError::WouldBlock) => return Err(BUSY.into()),
        }
    }
}

/// Runs blocking wallet work off the main thread, as API.md requires.
async fn blocking<T, F>(app: &State<'_, AppState>, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> Result<T, String> + Send + 'static,
{
    let app = Arc::clone(app);
    tauri::async_runtime::spawn_blocking(move || f(&app))
        .await
        .map_err(|_| "Internal error.".to_string())?
}

/// Runs `f` on the open wallet (local work only), then refreshes the view.
fn with_wallet<T>(app: &App, f: impl FnOnce(&mut Wallet) -> Result<T, WalletError>) -> Result<T, String> {
    let mut guard = lock_for(&app.wallet, WALLET_WAIT)?;
    let w = guard.as_mut().ok_or_else(|| "The wallet is locked.".to_string())?;
    let r = f(w).map_err(msg);
    fill_view(&mut lock(&app.view), w);
    r
}

/// As `with_wallet`, for a send/shield/sweep stage, recorded in gui.log: the
/// stage, the outcome and, on failure, the error kind and message. Amounts
/// and fees are logged; addresses only as their first 6 characters, and
/// never in the same line as an amount. No memo, key or seed ever reaches here.
fn with_wallet_act<T>(app: &App, action: &str, f: impl FnOnce(&mut Wallet) -> Result<T, WalletError>) -> Result<T, String> {
    let mut guard = lock_for(&app.wallet, WALLET_WAIT).inspect_err(|m| {
        crate::crashlog::error(&format!("{action}: refused, {m}"));
    })?;
    let w = guard.as_mut().ok_or_else(|| {
        crate::crashlog::error(&format!("{action}: refused, wallet locked"));
        "The wallet is locked.".to_string()
    })?;
    let r = f(w).map_err(|e| {
        let kind = e.kind();
        let m = msg(e);
        crate::crashlog::error(&format!("{action}: failed, {kind}"));
        m
    });
    fill_view(&mut lock(&app.view), w);
    r
}

fn log_preview(action: &str, _pv: &SendPreview) {
    crate::crashlog::info(&format!("{action}: preview ok"));
}

/// Cuts anything that looks like an address (or key) to its first 6 characters.
#[cfg(test)]
fn scrub(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let core = w.trim_matches(|c: char| !c.is_ascii_alphanumeric());
            if core.len() >= 25 && core.chars().all(|c| c.is_ascii_alphanumeric()) {
                w.replace(core, &format!("{}…", &core[..6]))
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Serialize, PartialEq, Debug)]
pub struct Progress {
    scanned: u32,
    target: u32,
}

/// Polled by the page while a scan runs.
#[tauri::command]
pub async fn scan_progress(app: State<'_, AppState>) -> Result<Option<Progress>, String> {
    Ok(lock(&app.progress).as_ref().map(|p| Progress {
        scanned: p.scanned.load(Ordering::Relaxed),
        target: p.target.load(Ordering::Relaxed),
    }))
}

/// User-facing text for a library error, with amounts in ZMR.
pub(crate) fn msg(e: WalletError) -> String {
    let s = match &e {
        WalletError::InsufficientFunds { needed, spendable } => format!(
            "Not enough spendable funds: this needs {} ZMR including the fee, {} ZMR is spendable.",
            format_zmr(*needed),
            format_zmr(*spendable)
        ),
        WalletError::AmountBelowDust { dust, .. } => {
            format!("Amount is too small to send; the minimum is {} ZMR.", format_zmr(*dust))
        }
        WalletError::FeeCapExceeded { fee, cap } => format!(
            "The fee would be {} ZMR, above the {} ZMR safety cap. Nothing was sent.",
            format_zmr(*fee),
            format_zmr(*cap)
        ),
        WalletError::InvalidSeedPhrase(_) => {
            // The library's detail may quote a word; keep it off screen and out of IPC.
            "That is not a valid recovery phrase. Check the words and their order.".into()
        }
        WalletError::ParamsDownload(_) => "Could not download the Sapling parameters (about 50 MB, \
             needed once to sign shielded transactions). Check the internet connection and try \
             again. Nothing was sent."
            .into(),
        WalletError::WalletInUse(_) => "This wallet is open in another program (another Zecnero Wallet \
             window or the zecnero-wallet command line). Close it there, then try again."
            .into(),
        WalletError::NotSynced(why) => format!(
            "Not ready to send yet: {why}. Sending opens once the wallet has caught up with the node; \
             the status at the bottom left shows how far it is."
        ),
        WalletError::NodeBusy(_) => "The public node is busy right now (it limits how often one computer may \
             ask). The wallet retries by itself; try again in a minute."
            .into(),
        WalletError::NodeUnreachable(_) => format!("Could not reach the node. {e}"),
        // The library's reason says what to do instead.
        WalletError::Refused(why) => why.clone(),
        _ => e.to_string(),
    };
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => s,
    }
}

/// Hands the debug coinbase option to the library. It is session-only there
/// (API v2.0), so this runs on every unlock, create, restore and settings save.
fn apply_network_flags(app: &App, w: &mut Wallet) -> Result<(), String> {
    let on = {
        let s = lock(&app.settings);
        s.network == w.network() && s.allow_unshielded_coinbase
    };
    w.set_allow_unshielded_coinbase(on).map_err(msg)
}

fn zmr(z: u64) -> String {
    format!("{} ZMR", format_zmr(z))
}

fn check_new_passphrase(p: &str, confirm: &str) -> Result<(), String> {
    if p.chars().count() < MIN_PASSPHRASE {
        return Err(format!("Use a passphrase of at least {MIN_PASSPHRASE} characters."));
    }
    if p != confirm {
        return Err("The two passphrases don\u{2019}t match.".into());
    }
    Ok(())
}

// ---------------------------------------------------------------- app state

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    node_runtime: crate::fullnode::Status,
    android: bool,
    watch_only: bool,
    has_wallet: bool,
    unlocked: bool,
    needs_backup: bool,
    network: zecnero_wallet::Network,
}

#[tauri::command]
pub async fn app_state(app: State<'_, AppState>) -> Result<AppStatus, String> {
    Ok(status(&app))
}

/// Never takes the wallet lock (see `App::unlocked`).
fn status(app: &App) -> AppStatus {
    let path = app.wallet_path();
    let watch_only = lock(&app.view).watch_only;
    let settings = lock(&app.settings);
    AppStatus {
        node_runtime: app.full_node.status(),
        android: cfg!(target_os = "android"),
        watch_only,
        has_wallet: path.exists(),
        unlocked: app.unlocked.load(Ordering::SeqCst),
        needs_backup: lock(&app.onboarding).is_some() || (path.exists() && !settings.is_verified(&path)),
        network: settings.network,
    }
}

#[tauri::command]
pub async fn unlock(app: State<'_, AppState>, passphrase: String) -> Result<bool, String> {
    let passphrase = Zeroizing::new(passphrase);
    blocking(&app, move |app| {
        let path = app.wallet_path();
        let mut wallet = Wallet::open(&path, &passphrase).map_err(msg)?;
        apply_network_flags(app, &mut wallet)?;
        if wallet.is_watch_only() {
            // An imported view has no phrase. It cannot be verified by a seed
            // quiz, even if this installation's settings were lost.
            lock(&app.settings).set_verified(&path, true);
        }
        let needs_backup = !lock(&app.settings).is_verified(&path);
        if needs_backup {
            // Setup was interrupted before the phrase check. Show the phrase
            // again (one more time) and run the check before the wallet is usable.
            let seed = wallet.reveal_seed(&passphrase).map_err(msg)?;
            *lock(&app.onboarding) = Some(Onboarding::new(seed.words(), false));
        }
        app.set_wallet(Some(wallet))?;
        Ok(needs_backup)
    })
    .await
}

#[tauri::command]
pub async fn lock_wallet(app: State<'_, AppState>) -> Result<(), String> {
    blocking(&app, |app| {
        lock(&app.previews).clear();
        *lock(&app.onboarding) = None;
        app.set_wallet(None)
    })
    .await
}

// ---------------------------------------------------------------- onboarding

#[tauri::command]
pub async fn onboard_new(app: State<'_, AppState>, passphrase: String, confirm: String, from_block_1: bool) -> Result<(), String> {
    let passphrase = Zeroizing::new(passphrase);
    let confirm = Zeroizing::new(confirm);
    check_new_passphrase(&passphrase, &confirm)?;
    blocking(&app, move |app| {
        let path = app.wallet_path();
        if path.exists() {
            return Err("A wallet already exists for this network.".into());
        }
        let (network, rpc) = {
            let s = lock(&app.settings);
            (s.network, s.rpc_config())
        };
        // Full history is a deliberate choice, never a silent fallback on an RPC error.
        let (mut wallet, seed) = if from_block_1 {
            Wallet::create_with_birthday(&path, &passphrase, network, rpc, 1)
        } else {
            Wallet::create(&path, &passphrase, network, rpc)
        }.map_err(|e| match e {
            WalletError::NodeUnreachable(_) | WalletError::NodeBusy(_) | WalletError::CookieUnreadable(_) | WalletError::Rpc { .. } =>
                "No wallet created. Check your node and retry, or choose to scan from block 1.".to_owned(),
            other => msg(other),
        })?;
        apply_network_flags(app, &mut wallet)?;
        let onboarding = Onboarding::new(seed.words(), true);
        drop(seed);
        // Belt and braces: the words about to be shown must be this wallet's.
        if !onboarding.phrase_matches(|p| wallet.verify_seed(p)) {
            drop(wallet);
            let _ = fs::remove_file(&path);
            return Err("Internal error: the new wallet did not match its phrase. Nothing was kept.".into());
        }
        lock(&app.settings).set_verified(&path, false);
        *lock(&app.onboarding) = Some(onboarding);
        app.set_wallet(Some(wallet))
    })
    .await
}

#[tauri::command]
pub async fn onboard_reveal(app: State<'_, AppState>, passphrase: String) -> Result<Vec<String>, String> {
    let passphrase = Zeroizing::new(passphrase);
    blocking(&app, move |app| {
        let wallet = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = wallet.as_ref().ok_or("The wallet is locked.")?;
        w.reauthenticate(&passphrase).map_err(msg)?;
        let mut guard = lock(&app.onboarding);
        let o = guard.as_mut().ok_or("There is no wallet setup in progress.")?;
        if !o.phrase_matches(|p| w.verify_seed(p)) {
            return Err("The wallet is locked.".into());
        }
        o.reveal().ok_or_else(|| "This recovery phrase was already shown once. Start over to create a new wallet.".into())
    }).await
}

#[tauri::command]
pub async fn onboard_challenge(app: State<'_, AppState>) -> Result<Vec<Question>, String> {
    let mut guard = lock(&app.onboarding);
    let o = guard.as_mut().ok_or("There is no wallet setup in progress.")?;
    o.challenge(&mut OsRng)
}

#[tauri::command]
pub async fn onboard_verify(app: State<'_, AppState>, answers: Vec<Answer>) -> Result<bool, String> {
    let mut guard = lock(&app.onboarding);
    let o = guard.as_mut().ok_or("There is no wallet setup in progress.")?;
    if !o.check(&answers) {
        return Ok(false);
    }
    *guard = None;
    drop(guard);
    let path = app.wallet_path();
    let mut s = lock(&app.settings);
    s.set_verified(&path, true);
    s.save(&app.config_dir)?;
    Ok(true)
}

/// Abandons setup. A wallet file created in this run, whose phrase check
/// never passed and from which no address was ever shown, is deleted: no
/// coins can have been sent to it. An older unverified file is only locked.
#[tauri::command]
pub async fn onboard_discard(app: State<'_, AppState>) -> Result<(), String> {
    blocking(&app, |app| {
        let Some(o) = lock(&app.onboarding).take() else {
            return Ok(());
        };
        app.set_wallet(None)?;
        if o.created_here {
            let path = app.wallet_path();
            if !lock(&app.settings).is_verified(&path) {
                fs::remove_file(&path).map_err(|e| format!("Could not remove the unfinished wallet file: {e}"))?;
            }
        }
        Ok(())
    })
    .await
}

/// Creates the wallet from the phrase and opens it at once; the scan for its
/// coins runs in the background with progress in the status.
#[tauri::command]
pub async fn restore_wallet(
    app: State<'_, AppState>,
    phrase: String,
    passphrase: String,
    confirm: String,
    birthday: Option<String>,
) -> Result<(), String> {
    let phrase = Zeroizing::new(phrase);
    let passphrase = Zeroizing::new(passphrase);
    let confirm = Zeroizing::new(confirm);
    Wallet::validate_seed_phrase(&phrase).map_err(msg)?;
    check_new_passphrase(&passphrase, &confirm)?;
    let birthday = parse_birthday(birthday.as_deref())?;
    blocking(&app, move |app| {
        let path = app.wallet_path();
        if path.exists() {
            return Err("A wallet already exists for this network.".into());
        }
        let (network, rpc) = {
            let s = lock(&app.settings);
            (s.network, s.rpc_config())
        };
        let mut wallet =
            Wallet::restore_without_sync(&path, &passphrase, &phrase, network, rpc, birthday).map_err(msg)?;
        apply_network_flags(app, &mut wallet)?;
        {
            let mut s = lock(&app.settings);
            s.set_verified(&path, true);
            s.save(&app.config_dir)?;
        }
        app.set_wallet(Some(wallet))
    })
    .await
}

/// Checks the birthday field before the page gives up the phrase fields,
/// so a bad height does not make the user retype the phrase.
#[tauri::command]
pub async fn restore_check_birthday(birthday: Option<String>) -> Result<(), String> {
    parse_birthday(birthday.as_deref()).map(|_| ())
}

/// The optional birthday field: empty means "scan from height 1".
fn parse_birthday(s: Option<&str>) -> Result<Option<u32>, String> {
    let s = s.unwrap_or("").trim();
    if s.is_empty() {
        return Ok(None);
    }
    let digits = s.replace(',', "");
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("The birthday height must be a block number, like 12000.".into());
    }
    match digits.parse::<u32>() {
        Ok(0) => Err("The birthday height starts at 1.".into()),
        Ok(h) => Ok(Some(h)),
        Err(_) => Err("That birthday height is too large.".into()),
    }
}

// ---------------------------------------------------------------- settings

/// With a wallet open, the page shows that wallet's node (from its file);
/// otherwise the settings for the next wallet. When the page picks another
/// network, `network` asks for that network's own node settings.
#[tauri::command]
pub async fn settings_get(app: State<'_, AppState>, network: Option<Network>) -> Result<SettingsView, String> {
    let (open, rpc) = {
        let v = lock(&app.view);
        (v.network, v.rpc.clone())
    };
    let s = lock(&app.settings);
    let network = network.unwrap_or(s.network);
    Ok(match (open, rpc) {
        (Some(n), Some(rpc)) if n == network && app.unlocked.load(Ordering::SeqCst) => {
            crate::settings::view_of(n, &rpc, s.allow_unshielded_coinbase, s.custom_url.as_deref())
        }
        _ => s.view_for(network),
    })
}

#[tauri::command]
pub async fn settings_set(app: State<'_, AppState>, settings: SettingsView) -> Result<(), String> {
    blocking(&app, move |app| {
        let network = settings.network;
        let (changed_network, rpc) = {
            let mut s = lock(&app.settings);
            let before = s.network;
            let rpc = s.apply(settings)?;
            s.save(&app.config_dir)?;
            (before != s.network, rpc)
        };
        if changed_network {
            app.full_node.select(network, &rpc);
            // A wallet belongs to one network; switching closes it.
            lock(&app.previews).clear();
            *lock(&app.onboarding) = None;
            return app.set_wallet(None);
        }
        if app.unlocked.load(Ordering::SeqCst) {
            with_wallet(app, |w| {
                w.set_rpc_config(rpc.clone())?;
                Ok(())
            })?;
            with_wallet(app, |w| apply_network_flags(app, w).map_err(WalletError::Internal))?;
            lock(&app.view).node = NodeState { pending: true, ..Default::default() };
            app.worker.wake();
        }
        app.full_node.select(network, &rpc);
        Ok(())
    })
    .await
}

/// Asks the node chosen on the settings page (or the open wallet's) for its
/// status. Network I/O without any wallet lock.
#[tauri::command]
pub async fn node_test(app: State<'_, AppState>) -> Result<String, String> {
    blocking(&app, |app| {
        let (network, rpc) = {
            let v = lock(&app.view);
            match (v.network, v.rpc.clone()) {
                (Some(n), Some(r)) => (n, r),
                _ => {
                    let s = lock(&app.settings);
                    (s.network, s.rpc_config())
                }
            }
        };
        let st = zecnero_wallet::node_status(&rpc, network);
        let node = NodeState {
            reachable: st.reachable,
            rate_limited: st.rate_limited,
            wrong_network: (st.reachable && !st.network_matches).then(|| st.chain.clone().unwrap_or_default()),
            tip: st.blocks,
            peers: st.peers,
            health: st.health.clone(),
            ..Default::default()
        };
        let full = WalletSyncState { scanned_height: st.blocks, transparent_height: st.blocks.unwrap_or(0), ..Default::default() };
        let s = sync_view(rpc.mode, network, &node, &full, None);
        if st.reachable && st.network_matches && !st.rate_limited {
            let label = s.label.replace("Synced \u{b7} ", "");
            Ok(format!("Connected to {}. {}{}.", rpc.describe(), label, if s.detail.is_empty() { String::new() } else { format!(", {}", s.detail) }))
        } else {
            Err(format!("{}: {}", s.label, st.error.unwrap_or(s.detail)))
        }
    })
    .await
}

// ---------------------------------------------------------------- overview

#[derive(Serialize)]
pub struct SubBalance {
    label: String,
    value: String,
}

#[derive(Serialize)]
pub struct Row {
    dir: &'static str,
    label: String,
    tag: String,
    amt: String,
    /// Unix seconds; the page formats it in the user's locale.
    time: Option<i64>,
    height: Option<u32>,
    confirmations: u32,
    txid: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    watch_only: bool,
    incoming_only: bool,
    has_unified: bool,
    has_sapling: bool,
    /// Everything: transparent plus shielded.
    total: String,
    transparent: String,
    spendable: String,
    available_now: String,
    /// Transparent breakdown: spendable, coinbase immature/mature, pending.
    sub: Vec<SubBalance>,
    shielded: String,
    /// Shielded change of our own unconfirmed sends, if any.
    shielded_note: String,
    /// Orchard spendable, and its pending change (library API v4).
    orchard: String,
    atomic_protected: String,
    orchard_note: String,
    /// Sapling plus Orchard spendable: what "Pay from: Shielded" can spend.
    shielded_total: String,
    /// Transparent funds a Shield action would move.
    shieldable: bool,
    /// Payments are shielded-only: the transparent balance is shown as "to shield", the
    /// receive screen leads with the Sapling address and the send form takes Sapling only.
    shielded_only: bool,
    /// Sapling can still be paid and spent (on the Testnet, before NU2). From NU2 the receive
    /// screen shows no Sapling address, the send form takes unified addresses only, and the
    /// Sapling line is hidden: Sapling notes are frozen and left out of the balance (library
    /// API v4.4), and `sapling_note` says how much.
    sapling_allowed: bool,
    /// "Move Sapling to Orchard" is offered (before NU2, with spendable Sapling funds).
    move_sapling: bool,
    /// Before NU2 the blocks left to move Sapling funds; from NU2, that Sapling funds left
    /// behind cannot be spent.
    sapling_note: String,
    network: Option<zecnero_wallet::Network>,
    activity: Vec<Row>,
    sync: SyncView,
    /// Set while the wallet has not caught up: what the figures cover.
    scan_note: String,
    mode: Option<NodeMode>,
    /// Set while the node can't be reached (`offline_note`).
    offline_title: String,
    offline_text: String,
}

fn short(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= 10 {
        return s.to_string();
    }
    format!("{}\u{2026}{}", c[..4].iter().collect::<String>(), c[c.len() - 4..].iter().collect::<String>())
}

fn row(h: &HistoryEntry) -> Row {
    let abs = h.net.unsigned_abs();
    let (dir, label, tag) = if h.is_coinbase {
        let at = h.height.map(|x| format!(", #{}", group(x as u64))).unwrap_or_default();
        ("coinbase", format!("Block reward{at}"), "Coinbase")
    } else if h.net > 0 {
        ("in", "Received".to_string(), "Transparent")
    } else if h.counterparties.is_empty() {
        ("self", "Moved between your addresses".to_string(), "Transparent")
    } else {
        let to: Vec<String> = h.counterparties.iter().map(|a| short(a)).collect();
        ("out", format!("Sent to {}", to.join(", ")), "Transparent")
    };
    let sign = match h.net.signum() {
        1 => "+",
        -1 => "\u{2212}",
        _ => "",
    };
    Row {
        dir,
        label,
        tag: if h.height.is_none() {
            "Pending".into()
        } else if h.orchard && !h.is_coinbase {
            "Orchard".into()
        } else if h.shielded && !h.is_coinbase {
            // Partly shielded reads as shielded (IMPLEMENTATION.md).
            "Shielded".into()
        } else {
            tag.into()
        },
        amt: format!("{sign}{}", format_zmr(abs)),
        time: h.time,
        height: h.height,
        confirmations: h.confirmations,
        txid: h.txid.clone(),
    }
}

/// About how long `blocks` Testnet blocks take, at 75 s each.
fn about(blocks: u32) -> String {
    let mins = u64::from(blocks) * 75 / 60;
    match mins {
        0..=1 => "about a minute".into(),
        2..=89 => format!("about {mins} minutes"),
        90..=2879 => format!("about {} hours", (mins + 30) / 60),
        _ => format!("about {} days", (mins + 720) / 1440),
    }
}

/// Whether "Move Sapling to Orchard" is offered, and the note under the Sapling balance: before
/// NU2, while Sapling funds are left, the blocks left to move them; from NU2, that the Sapling
/// funds left behind (`sapling_frozen`) can no longer be spent (library API v4.4).
fn sapling_move(v: &View, b: &Balance) -> (bool, String) {
    let sapling = b.shielded_spendable + b.shielded_pending;
    match v.orchard_only_height {
        Some(h) if !v.sapling_allowed && b.sapling_frozen > 0 => (
            false,
            format!(
                "{} of Sapling funds cannot be spent: from NU2 (block {}) the network is Orchard only.",
                zmr(b.sapling_frozen),
                group(h.into())
            ),
        ),
        _ if sapling == 0 || !v.sapling_allowed => (false, String::new()),
        Some(h) => {
            let left = h.saturating_sub(b.tip_height.saturating_add(1));
            (
                b.shielded_spendable > 0,
                format!(
                    "Move your Sapling funds to Orchard before NU2 (block {}): from then on Sapling funds \
                     cannot be spent. {} {} left, {}.",
                    group(h.into()),
                    group(left.into()),
                    if left == 1 { "block" } else { "blocks" },
                    about(left)
                ),
            )
        }
        None => (b.shielded_spendable > 0, String::new()),
    }
}

// The wallet already separates protected notes from orchard_spendable.
fn available_now(b: &Balance, shielded_only: bool) -> u64 {
    let shielded = b.shielded_spendable.saturating_add(b.orchard_spendable);
    if shielded_only { shielded } else { shielded.saturating_add(b.spendable) }
}

fn transparent_total(b: &Balance) -> u64 {
    b.total
        .saturating_sub(b.shielded_spendable)
        .saturating_sub(b.shielded_pending)
        .saturating_sub(b.orchard_spendable)
        .saturating_sub(b.atomic_protected)
        .saturating_sub(b.orchard_pending)
}

fn sub_balances(b: &Balance) -> Vec<SubBalance> {
    vec![
        SubBalance { label: "Spendable".into(), value: zmr(b.spendable) },
        SubBalance { label: "Coinbase, immature (under 100 blocks)".into(), value: zmr(b.immature) },
        SubBalance { label: "Coinbase, mature (shield before spending)".into(), value: zmr(b.coinbase_shield_only) },
        SubBalance { label: "Pending".into(), value: zmr(b.pending_incoming) },
    ]
}

/// What the figures cover while the wallet is catching up, or "".
fn scan_note(v: &View, live: Option<u32>) -> String {
    let Some(tip) = v.node.tip else { return String::new() };
    let scanned = v.sync.scanned_height.max(live.filter(|s| *s <= tip));
    match scanned {
        Some(s) if s >= tip && v.sync.transparent_height >= tip => String::new(),
        Some(s) => format!(
            "Still scanning: shown as of block {} of {}. Newer transactions appear as the scan reaches them.",
            group(s.into()),
            group(tip.into())
        ),
        None => format!("Still scanning (node at block {}). Shown: what the wallet knows so far.", group(tip.into())),
    }
}

fn live_scanned(app: &App) -> Option<u32> {
    lock(&app.progress).as_ref().map(|p| p.scanned.load(Ordering::Relaxed)).filter(|s| *s > 0)
}

/// The overview's notice while the node can't be reached, as Mainnet's public server is before
/// the network starts: what does not answer, and that nothing is lost while the wallet keeps
/// trying. Empty while the node answers, and until the first round since opening has ended.
fn offline_note(v: &View) -> (String, String) {
    let Some(rpc) = v.rpc.as_ref().filter(|_| !v.node.pending && !v.node.reachable) else {
        return Default::default();
    };
    let host = rpc.url.trim_start_matches("https://").trim_start_matches("http://");
    let (title, what) = match rpc.mode {
        NodeMode::OwnNode => (
            "Can't reach your node",
            format!("zecnerod at {host} does not answer. Start it, or choose another node."),
        ),
        _ => ("Can't reach the server", format!("{host} does not answer.")),
    };
    let calm = "The wallet keeps trying by itself. Your keys and addresses stay on this computer, so nothing is \
                lost while it waits.";
    (title.into(), format!("{what} {calm}"))
}

pub(crate) fn current_sync_view(app: &App, v: &View) -> SyncView {
    let mode = v.rpc.as_ref().map(|r| r.mode).unwrap_or(NodeMode::OwnNode);
    let network = v.network.unwrap_or(Network::Testnet);
    sync_view(mode, network, &v.node, &v.sync, live_scanned(app))
}

/// The overview, from the view. Never waits for the wallet or the node.
#[tauri::command]
pub async fn wallet_overview(app: State<'_, AppState>) -> Result<Overview, String> {
    if !app.unlocked.load(Ordering::SeqCst) {
        return Err("The wallet is locked.".into());
    }
    let v = lock(&app.view).clone();
    let sync = current_sync_view(&app, &v);
    let dash = || "\u{2014}".to_string();
    let known = v.sync.transparent_height > 0 || v.sync.scanned_height.is_some();
    let note = scan_note(&v, live_scanned(&app));
    let (move_sapling, sapling_note) =
        v.balance.as_ref().filter(|_| known).map(|b| sapling_move(&v, b)).unwrap_or_default();
    let (offline_title, offline_text) = offline_note(&v);
    Ok(match v.balance.as_ref().filter(|_| known) {
        Some(b) => Overview {
            watch_only: v.watch_only,
            incoming_only: v.incoming_only,
            has_unified: !v.u_address.is_empty(),
            has_sapling: !v.z_address.is_empty(),
            total: zmr(b.total),
            transparent: zmr(transparent_total(b)),
            spendable: zmr(b.spendable),
            available_now: zmr(available_now(b, v.shielded_only)),
            sub: sub_balances(b),
            shielded: zmr(b.shielded_spendable),
            shielded_note: if b.shielded_pending > 0 { format!("{} pending", zmr(b.shielded_pending)) } else { String::new() },
            orchard: zmr(b.orchard_spendable),
            atomic_protected: zmr(b.atomic_protected),
            orchard_note: if b.orchard_pending > 0 { format!("{} pending", zmr(b.orchard_pending)) } else { String::new() },
            shielded_total: zmr(b.shielded_spendable + b.orchard_spendable),
            shieldable: b.spendable > 0 || b.coinbase_shield_only > 0,
            shielded_only: v.shielded_only,
            sapling_allowed: v.sapling_allowed,
            move_sapling,
            sapling_note,
            network: v.network,
            activity: v.history.iter().take(RECENT).map(row).collect(),
            sync,
            scan_note: note,
            mode: v.rpc.as_ref().map(|r| r.mode),
            offline_title,
            offline_text,
        },
        None => Overview {
            watch_only: v.watch_only,
            incoming_only: v.incoming_only,
            has_unified: !v.u_address.is_empty(),
            has_sapling: !v.z_address.is_empty(),
            total: dash(),
            transparent: dash(),
            spendable: dash(),
            available_now: dash(),
            sub: Vec::new(),
            shielded: dash(),
            shielded_note: String::new(),
            orchard: dash(),
            atomic_protected: dash(),
            orchard_note: String::new(),
            shielded_total: dash(),
            shieldable: false,
            shielded_only: v.shielded_only,
            sapling_allowed: v.sapling_allowed,
            move_sapling: false,
            sapling_note: String::new(),
            network: v.network,
            activity: v.history.iter().take(RECENT).map(row).collect(),
            sync,
            scan_note: note,
            mode: v.rpc.as_ref().map(|r| r.mode),
            offline_title,
            offline_text,
        },
    })
}

#[derive(Serialize)]
pub struct History {
    rows: Vec<Row>,
    note: String,
}

/// History as far as the wallet has scanned, from the view.
#[tauri::command]
pub async fn wallet_history(app: State<'_, AppState>) -> Result<History, String> {
    if !app.unlocked.load(Ordering::SeqCst) {
        return Err("The wallet is locked.".into());
    }
    let v = lock(&app.view).clone();
    Ok(History { rows: v.history.iter().map(row).collect(), note: scan_note(&v, live_scanned(&app)) })
}

/// Retry on the overview's notice that the node can't be reached: the next
/// sync round starts now, and the status says so until it ends.
#[tauri::command]
pub async fn node_retry(app: State<'_, AppState>) -> Result<(), String> {
    if !app.unlocked.load(Ordering::SeqCst) {
        return Err("The wallet is locked.".into());
    }
    lock(&app.view).node = NodeState { pending: true, ..Default::default() };
    app.worker.wake();
    Ok(())
}

// ---------------------------------------------------------------- receive

#[derive(Serialize)]
pub struct Receive {
    addr: String,
    size: usize,
    qr: String,
}

fn receive_view(addr: String) -> Result<Receive, String> {
    let q = qr::encode(&addr)?;
    Ok(Receive { addr, size: q.size, qr: q.modules })
}

/// The first unused transparent address, from local keys and data.
#[tauri::command]
pub async fn receive_address(app: State<'_, AppState>) -> Result<Receive, String> {
    refuse_during_setup(&app)?;
    let a = lock(&app.view).t_address.clone();
    if a.is_empty() {
        return Err("The wallet is locked.".into());
    }
    receive_view(a)
}

#[tauri::command]
pub async fn receive_new_address(app: State<'_, AppState>) -> Result<Receive, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        let a = with_wallet(app, |w| w.new_receive_address())?.address;
        lock(&app.view).t_address = a.clone();
        // The worker watches the new address from its next round.
        app.worker.wake();
        receive_view(a)
    })
    .await
}

/// No address is shown and nothing is sent until the phrase check passes;
/// that is what makes deleting an abandoned new wallet safe.
fn refuse_during_setup(app: &App) -> Result<(), String> {
    if lock(&app.onboarding).is_some() {
        return Err("Finish checking your recovery phrase first.".into());
    }
    Ok(())
}

// ---------------------------------------------------------------- send

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendRequest {
    to: String,
    amount: Option<String>,
    max: bool,
    /// Text memo; only a Sapling destination can carry one (the library checks).
    #[serde(default)]
    memo: Option<String>,
    /// Pay from Sapling notes instead of transparent coins.
    #[serde(default)]
    from_shielded: bool,
    /// Community tips restrict both the source and destination. Ordinary
    /// wallet sends keep their existing policy and wire format.
    #[serde(default)]
    tip: bool,
}

pub(crate) fn valid_tip_address(network: Network, address: &str) -> bool {
    address.len() <= 1024
        && address == address.trim()
        && zecnero_wallet::orchard_pool::decode_unified(network, address)
            .is_ok_and(|ua| ua.is_some_and(|r| r.orchard.is_some()))
}

impl SendRequest {
    fn validate_tip(&self, network: Network) -> Result<(), WalletError> {
        // Shielded *inputs* alone do not prevent transparent outputs on all
        // networks. Require a real Orchard receiver before coin selection.
        if self.max || !self.from_shielded || self.memo.is_some() || self.amount.is_none() {
            return Err(WalletError::Refused("Tips require a shielded payment without a memo.".into()));
        }
        if !valid_tip_address(network, &self.to) {
            return Err(WalletError::Refused(
                "Tips require a unified address with an Orchard receiver on this network.".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub struct PreviewView {
    id: String,
    to: String,
    amount: String,
    fee: String,
    total: String,
    change: String,
    inputs: String,
    dust: String,
    sweep: bool,
    kind: String,
    memo: String,
    notes: String,
    /// Of `notes`, Orchard notes; and where the shielded amount or change goes ("sapling" |
    /// "orchard" | "").
    orchard_notes: String,
    own_pool: String,
}

#[tauri::command]
pub async fn send_preview(app: State<'_, AppState>, req: SendRequest) -> Result<PreviewView, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let to = req.to.trim().to_string();
        let memo = req.memo.as_deref().filter(|m| !m.is_empty());
        if req.max && (memo.is_some() || req.from_shielded) {
            return Err("MAX only sweeps the transparent balance without a memo. Enter an amount.".into());
        }
        let action = if req.max {
            "sweep"
        } else if req.from_shielded {
            "send (shielded)"
        } else {
            "send"
        };
        crate::crashlog::info(&format!("{action}: preview requested"));
        // A preview uses the latest state: wait for a sync round that
        // started after this request (the gate then checks it is at the tip).
        app.worker.fresh_round(ROUND_WAIT);
        let pv = with_wallet_act(app, action, |w| {
            if req.tip {
                req.validate_tip(w.network())?;
            }
            if req.max {
                return w.preview_sweep(&to);
            }
            let amount = parse_zmr(req.amount.as_deref().unwrap_or("").trim())?;
            if req.from_shielded {
                w.preview_send_shielded(&to, amount, memo)
            } else if memo.is_some() {
                w.preview_send_memo(&to, amount, memo)
            } else {
                w.preview_send(&to, amount)
            }
        })?;
        log_preview(action, &pv);
        keep_preview(app, pv)
    })
    .await
}

fn preview_view(pv: &SendPreview) -> Result<PreviewView, String> {
    let total = pv.amount.checked_add(pv.fee).ok_or("Internal error: amount plus fee overflows.")?;
    Ok(PreviewView {
        id: pv.id.clone(),
        to: pv.to.clone(),
        amount: zmr(pv.amount),
        fee: zmr(pv.fee),
        total: zmr(total),
        change: if pv.change == 0 { "None".into() } else { zmr(pv.change) },
        inputs: pv.inputs.to_string(),
        dust: if pv.dust_added_to_fee == 0 { String::new() } else { zmr(pv.dust_added_to_fee) },
        sweep: pv.is_sweep,
        kind: pv.kind.clone(),
        memo: pv.memo.clone().unwrap_or_default(),
        notes: pv.notes.to_string(),
        orchard_notes: pv.orchard_notes.to_string(),
        own_pool: pv.own_pool.clone(),
    })
}

#[tauri::command]
pub async fn send_cancel(app: State<'_, AppState>, id: String) -> Result<(), String> {
    lock(&app.previews).remove(&id);
    Ok(())
}

/// Signs under the wallet lock (local work), broadcasts without it, then
/// records the outcome. The transaction is on file as pending before it is
/// broadcast, so a crash or a lost answer never leads to a double spend.
#[tauri::command]
pub async fn send_confirm(app: State<'_, AppState>, id: String) -> Result<String, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        // Taken out before signing: a preview can be confirmed at most once,
        // so a double click cannot broadcast twice.
        let pv = lock(&app.previews).remove(&id).ok_or_else(|| {
            crate::crashlog::error("confirm: refused, preview no longer valid");
            "This preview is no longer valid. Review the send again.".to_string()
        })?;
        let action = format!("confirm {}", pv.kind);
        crate::crashlog::info(
            &format!("{action}: signing and broadcasting")
        );
        app.worker.fresh_round(ROUND_WAIT);

        let (signed, rpc) = with_wallet_act(app, &action, |w| {
            let signed = w.sign_send(&pv)?;
            w.prepare_broadcast(&signed)?;
            Ok((signed, w.rpc_config().clone()))
        })?;

        let result = signed.send(&rpc);

        // The original wallet already has the authorized transaction.
        // Never write this outcome into a newly opened wallet.
        app.worker.wake();

        match result {
            Ok(txid) => {
                crate::crashlog::info(&format!("{action}: broadcast ok"));
                Ok(txid)
            }
            Err(e) => {
                let kind = e.kind();
                let m = format!(
                    "Broadcast requires verification. TXID: {}. Do not resend before checking wallet history. Expiry height: {}.",
                    signed.txid,
                    signed.expiry_height
                );
                crate::crashlog::error(&format!("{action}: failed, {kind}"));
                Err(m)
            }
        }
    })
    .await
}

/// User-facing text for a failed broadcast. Only a refusal by the node, or a transaction too
/// large to send, drops it (`Wallet::record_broadcast`). After any other failure it stays
/// pending and a later sync broadcasts it again, so sending it again could pay twice.
#[cfg(test)]
fn broadcast_msg(e: WalletError, expiry_height: u32) -> String {
    let why = match &e {
        WalletError::Rpc { .. } | WalletError::TooLarge(_) => return msg(e),
        // `msg` tells a busy node's user to try again; here that could pay twice.
        WalletError::NodeBusy(_) => "The node is busy and did not confirm the payment.".to_string(),
        _ => format!("The node did not confirm the payment. {}", msg(e)),
    };
    format!(
        "{why} It is saved as pending, and the wallet sends it again by itself, so it may still be paid. Don't \
         send it again. If it isn't mined by block {}, it expires and its funds can be spent again.",
        group(expiry_height.into())
    )
}

// ---------------------------------------------------------------- import key

/// Imports a zecnero-keygen WIF key and returns its (public) address. The
/// page then offers a sweep and, for mined coins, a shield of that key only.
#[tauri::command]
pub async fn import_key(app: State<'_, AppState>, wif: String, passphrase: String) -> Result<String, String> {
    let wif = Zeroizing::new(wif);
    let passphrase = Zeroizing::new(passphrase);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let info = with_wallet(app, |w| {
            w.reauthenticate(&passphrase)?;
            if wif.len() > 128 { return Err(WalletError::InvalidKey("Invalid WIF length".into())); }
            w.import_wif(&wif, Some("Imported key".into()))
        })?;
        app.worker.wake();
        Ok(info.address)
    })
    .await
}

fn keep_preview(app: &App, pv: SendPreview) -> Result<PreviewView, String> {
    let view = preview_view(&pv)?;
    let mut previews = lock(&app.previews);
    // Only the preview on screen can be confirmed.
    previews.clear();
    previews.insert(pv.id.clone(), pv);
    Ok(view)
}

/// Sweeps only `from`'s spendable coins to this wallet's own receive
/// address, so the recovery phrase backs them up.
#[tauri::command]
pub async fn import_sweep_preview(app: State<'_, AppState>, from: String) -> Result<PreviewView, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        app.worker.fresh_round(ROUND_WAIT);
        let pv = with_wallet_act(app, "import sweep", |w| {
            // Shielded-only payments: a sweep may not pay a transparent address, so it goes
            // to this wallet's unified address instead, through its Orchard receiver: Sapling
            // funds would have to be moved again before NU2 (library API v4.4).
            let to = if w.shielded_only() { w.unified_address()?.address } else { w.receive_address()?.address };
            w.preview_sweep_from(&from, &to)
        })?;
        log_preview("import sweep", &pv);
        keep_preview(app, pv)
    })
    .await
}

/// Shields only `from`'s coins, mature coinbase included.
#[tauri::command]
pub async fn import_shield_preview(app: State<'_, AppState>, from: String) -> Result<PreviewView, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        app.worker.fresh_round(ROUND_WAIT);
        let pv = with_wallet_act(app, "import shield", |w| w.preview_shield_from(&from))?;
        log_preview("import shield", &pv);
        keep_preview(app, pv)
    })
    .await
}

// ---------------------------------------------------------------- rescan

/// Starts the shielded scan over from the wallet's birthday; the worker does
/// the scanning, with progress in the status.
#[tauri::command]
pub async fn wallet_rescan(app: State<'_, AppState>) -> Result<String, String> {
    blocking(&app, |app| {
        let b = with_wallet(app, |w| w.reset_scan(None))?;
        app.worker.wake();
        Ok(format!("Rescanning from block {}. The status at the bottom left shows the progress.", group(b.into())))
    })
    .await
}

// ---------------------------------------------------------------- shielded

/// Shown in place of the Sapling address: on Mainnet, where no payment ever goes to Sapling, and
/// on the Testnet from NU2 (library API v4.4).
fn orchard_only_receive(v: &View) -> String {
    if v.network == Some(Network::Mainnet) {
        return "Mainnet is Orchard only: every payment goes to your unified (nu\u{2026}) address above.".into();
    }
    let at = v.orchard_only_height.map(|h| format!(" (block {})", group(h.into()))).unwrap_or_default();
    format!(
        "Sapling addresses can no longer be paid: from NU2{at} every payment goes to Orchard. Give payers \
         your unified (nu\u{2026}) address above."
    )
}

/// The Sapling receive address, or why there is none.
fn sapling_receive(v: &View) -> Result<String, String> {
    if v.u_address.is_empty() && !v.watch_only {
        return Err("The wallet is locked.".into());
    }
    if !v.sapling_allowed {
        return Err(orchard_only_receive(v));
    }
    if v.z_address.is_empty() {
        return Err("The wallet is locked.".into());
    }
    Ok(v.z_address.clone())
}

#[tauri::command]
pub async fn receive_shielded_address(app: State<'_, AppState>) -> Result<Receive, String> {
    refuse_during_setup(&app)?;
    let a = sapling_receive(&lock(&app.view))?;
    receive_view(a)
}

#[tauri::command]
pub async fn receive_new_shielded_address(app: State<'_, AppState>) -> Result<Receive, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        {
            let v = lock(&app.view);
            if !v.sapling_allowed {
                return Err(orchard_only_receive(&v));
            }
        }
        let a = with_wallet(app, |w| w.new_sapling_address())?.address;
        lock(&app.view).z_address = a.clone();
        receive_view(a)
    })
    .await
}

/// The unified address (the default receive address), from local keys.
#[tauri::command]
pub async fn receive_unified_address(app: State<'_, AppState>) -> Result<Receive, String> {
    refuse_during_setup(&app)?;
    let a = lock(&app.view).u_address.clone();
    if a.is_empty() {
        return Err("The wallet is locked.".into());
    }
    receive_view(a)
}

/// Fresh shielded receivers: a new unified address and, with it before NU2, a new Sapling
/// address.
#[tauri::command]
pub async fn receive_new_unified_address(app: State<'_, AppState>) -> Result<Receive, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        let (u, z) = with_wallet(app, |w| {
            let u = w.new_unified_address()?.address;
            // From NU2 the wallet has no Sapling address (library API v4.4).
            let z = if w.sapling_allowed() { w.sapling_address()?.address } else { String::new() };
            Ok((u, z))
        })?;
        let mut v = lock(&app.view);
        v.u_address = u.clone();
        v.z_address = z;
        drop(v);
        receive_view(u)
    })
    .await
}

/// The move's own cases in plain words: nothing left to move, or Sapling notes worth less than
/// the fee (library API v4.4). A `Refused` (before NU1) is shown as its reason.
fn move_error(e: WalletError) -> WalletError {
    match e {
        WalletError::InsufficientFunds { spendable: 0, .. } => {
            WalletError::Refused("There are no spendable Sapling funds to move.".into())
        }
        WalletError::InsufficientFunds { spendable, .. } => WalletError::Refused(format!(
            "The Sapling funds left ({}) are worth less than the fee to move them, and stay in Sapling.",
            zmr(spendable)
        )),
        e => e,
    }
}

/// Previews moving every Sapling note to this wallet's Orchard address, before NU2 freezes
/// them (library API v4.4, the `move-to-orchard` command). Confirmed through `send_confirm`.
#[tauri::command]
pub async fn move_to_orchard_preview(app: State<'_, AppState>) -> Result<PreviewView, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        app.worker.fresh_round(ROUND_WAIT);
        let pv = with_wallet_act(app, "move to Orchard", |w| w.preview_move_to_orchard().map_err(move_error))?;
        log_preview("move to Orchard", &pv);
        keep_preview(app, pv)
    })
    .await
}

/// Previews shielding mature coinbase and spendable transparent coins into
/// this wallet's Orchard address (the pool of its unified address).
/// Confirmed through `send_confirm`.
#[tauri::command]
pub async fn shield_preview(app: State<'_, AppState>) -> Result<PreviewView, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        app.worker.fresh_round(ROUND_WAIT);
        let pv = with_wallet_act(app, "shield", |w| w.preview_shield_to(zecnero_wallet::Pool::Orchard))?;
        log_preview("shield", &pv);
        keep_preview(app, pv)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::{BufRead, BufReader, Read, Write};
    use std::path::Path;

    use tauri::async_runtime::block_on;
    use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};
    use tauri::Manager;
    use zecnero_wallet::SeedPhrase;

    const PASS: &str = "a test passphrase";

    include!("acceptance.rs");

    /// The app with its settings and wallet files in a fresh folder, held by
    /// Tauri as in the real app, so that tests call the commands themselves.
    fn test_app(name: &str) -> (tauri::App<MockRuntime>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("zmr-gui-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("wallets")).unwrap();
        let app = App::with_wallet_dir(dir.join("config"), Some(dir.join("wallets")));
        (mock_builder().manage(app).build(mock_context(noop_assets())).unwrap(), dir)
    }

    #[test]
    fn mainnet_hpke_commands_are_session_scoped_offline() {
        const SECRET: &str = "synthetic independent passphrase";
        let (t, dir) = test_app(&format!("hpke-{:032x}", rand::random::<u128>()));
        let state = t.state::<AppState>();
        let path = dir.join("wallets").join("fixture");
        let mut w = Wallet::restore_without_sync(
            &path, PASS, SeedPhrase::generate().phrase(), Network::Mainnet,
            RpcConfig::custom("http://127.0.0.1:1").unwrap(), Some(1),
        ).unwrap();
        w.set_auto_sync(false);
        w.mail_identity_create("fixture").unwrap();
        // Install directly without starting a sync worker or making an RPC.
        *lock(&state.wallet) = Some(w);
        let status = || block_on(mail_hpke_status(t.state())).unwrap();
        let toggle = |enabled, ack| block_on(mail_hpke_mainnet(t.state(), enabled, ack));
        let grant = || state.mail_hpke_epoch.load(Ordering::SeqCst);
        let initial = status();
        assert!(initial["mainnet"] == true && initial["enabled"] == false);
        assert!(initial["available"] == false && initial["exists"] == false);
        assert!(toggle(true, false).is_err());
        assert!(block_on(mail_hpke_unlock(t.state(), SECRET.into(), true)).is_err());
        assert_eq!(grant() % 2, 0);
        toggle(true, true).unwrap();
        let first = grant();
        assert_eq!(first % 2, 1);
        assert!(status()["enabled"] == true && status()["unlocked"] == false);
        block_on(mail_hpke_unlock(t.state(), SECRET.into(), true)).unwrap();
        assert!(status()["unlocked"] == true);
        toggle(true, true).unwrap();
        assert_eq!(grant(), first);
        assert!(status()["unlocked"] == true);
        toggle(false, false).unwrap();
        assert_eq!(grant() % 2, 0);
        assert!(state.check_mail_session(first).is_err());
        let off = status();
        assert!(off["enabled"] == false && off["exists"] == true && off["unlocked"] == false);
        assert!(block_on(mail_hpke_unlock(t.state(), SECRET.into(), false)).is_err());
        toggle(true, true).unwrap();
        assert_ne!(grant(), first);
        assert!(state.check_mail_session(first).is_err());
        let before_lock = grant();
        block_on(mail_hpke_unlock(t.state(), SECRET.into(), false)).unwrap();
        block_on(mail_hpke_lock(t.state())).unwrap();
        assert!(state.check_mail_session(before_lock).is_err());
        assert_eq!(grant() % 2, 1);
        assert!(status()["enabled"] == true && status()["unlocked"] == false);
        state.set_wallet(None).unwrap();
        assert_eq!(grant() % 2, 0);
        assert!(toggle(true, true).is_err());
        let mut w = Wallet::open(&path, PASS).unwrap();
        w.set_auto_sync(false);
        *lock(&state.wallet) = Some(w);
        assert!(status()["enabled"] == false && status()["exists"] == true);
        state.set_wallet(None).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Your own node at `port`, with a cookie file that does not exist: the
    /// wallet stops at the cookie and never connects.
    fn own_node(network: Network, port: u16, dir: &Path) -> SettingsView {
        SettingsView {
            managed:false, managed_available:false,
            network,
            node_mode: NodeMode::OwnNode,
            rpc_port: port,
            cookie_path: dir.join("no.cookie").display().to_string(),
            custom_url: String::new(),
            allow_unshielded_coinbase: false,
            public_url: String::new(),
            networks: Vec::new(),
        }
    }

    fn restore(t: &tauri::App<MockRuntime>, phrase: &str) {
        block_on(restore_wallet(t.state(), phrase.into(), PASS.into(), PASS.into(), None)).unwrap();
    }

    fn view(t: &tauri::App<MockRuntime>) -> View {
        lock(&t.state::<AppState>().view).clone()
    }

    fn custom_node(network: Network, url: &str) -> SettingsView {
        SettingsView { node_mode: NodeMode::Custom, custom_url: url.into(), ..own_node(network, 1, Path::new("")) }
    }

    /// A server that answers every request with Cloudflare's 530 page, as
    /// rpc.zecnero.org does before the Mainnet node behind it is up.
    fn cloudflare_530(port: u16) -> String {
        let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let _ = r.read_exact(&mut vec![0; len]);
                let body = "error code: 1033";
                let _ = write!(
                    s,
                    "HTTP/1.1 530 \r\ncontent-type: text/plain\r\ncontent-length: {}\r\n\
                     connection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    /// Explicit full-history creation must still work when the selected node is offline.
    fn mainnet_without_a_server(name: &str, node: SettingsView) {
        let (t, dir) = test_app(name);
        block_on(settings_set(t.state(), node)).unwrap();
        block_on(onboard_new(t.state(), PASS.into(), PASS.into(), true)).unwrap();
        let v = view(&t);
        assert_eq!((v.network, v.sync.birthday), (Some(Network::Mainnet), 1));
        assert!(v.u_address.starts_with("nu1") && v.t_address.starts_with("N1"), "{} {}", v.u_address, v.t_address);
        let start = Instant::now();
        while view(&t).node.pending {
            assert!(start.elapsed() < Duration::from_secs(120), "no sync round ended");
            std::thread::sleep(Duration::from_millis(200));
        }
        let ov = block_on(wallet_overview(t.state())).unwrap();
        assert_eq!(ov.offline_title, "Can't reach the server");
        assert!(!ov.sync.ok && ov.sync.label.contains("unreachable"), "{:?}", ov.sync);
        // Retry runs a round at once; the server still does not answer.
        block_on(node_retry(t.state())).unwrap();
        t.state::<AppState>().worker.fresh_round(Duration::from_secs(120));
        assert_eq!(block_on(wallet_overview(t.state())).unwrap().offline_title, "Can't reach the server");
        block_on(lock_wallet(t.state())).unwrap();
        // The phrase check never ran, so unlocking asks for it again.
        assert!(block_on(unlock(t.state(), PASS.into())).unwrap());
        assert_eq!((view(&t).u_address, view(&t).t_address), (v.u_address, v.t_address));
        block_on(lock_wallet(t.state())).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mainnet_server_name_that_does_not_resolve() {
        mainnet_without_a_server("no-name", custom_node(Network::Mainnet, "https://rpc.zecnero.invalid"));
    }

    #[test]
    fn mainnet_server_on_a_closed_port() {
        mainnet_without_a_server("closed", custom_node(Network::Mainnet, "http://127.0.0.1:28624"));
    }

    #[test]
    fn mainnet_server_answering_530() {
        let url = cloudflare_530(28625);
        mainnet_without_a_server("530", custom_node(Network::Mainnet, &url));
    }

    #[test]
    fn mainnet_restore_without_a_server() {
        let (t, dir) = test_app("restore-offline");
        block_on(settings_set(t.state(), custom_node(Network::Mainnet, "https://rpc.zecnero.invalid"))).unwrap();
        restore(&t, SeedPhrase::generate().phrase());
        let v = view(&t);
        assert_eq!((v.network, v.sync.birthday), (Some(Network::Mainnet), 1));
        assert!(v.u_address.starts_with("nu1") && v.t_address.starts_with("N1"), "{} {}", v.u_address, v.t_address);
        block_on(lock_wallet(t.state())).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn offline_note_names_the_server() {
        let public = crate::settings::public_config(Network::Mainnet).unwrap();
        let mut v = View { network: Some(Network::Mainnet), rpc: Some(public), ..Default::default() };
        v.node = NodeState { pending: true, ..Default::default() };
        assert_eq!(offline_note(&v), Default::default());
        v.node.pending = false;
        let (title, text) = offline_note(&v);
        assert_eq!(title, "Can't reach the server");
        assert!(text.starts_with("rpc.zecnero.org does not answer."), "{text}");
        assert!(text.ends_with("so nothing is lost while it waits."), "{text}");
        v.node.reachable = true;
        assert_eq!(offline_note(&v), Default::default());
        v.node.reachable = false;
        v.rpc = Some(RpcConfig::default_for(Network::Mainnet));
        let (title, text) = offline_note(&v);
        assert_eq!(title, "Can't reach your node");
        assert!(text.starts_with("zecnerod at 127.0.0.1:8732 does not answer."), "{text}");
    }

    #[test]
    fn switching_networks_keeps_each_wallet_and_its_node() {
        let (t, dir) = test_app("switch");
        let seed = SeedPhrase::generate();
        block_on(settings_set(t.state(), own_node(Network::Testnet, 28621, &dir))).unwrap();
        restore(&t, seed.phrase());
        // A second unified address, so the Testnet file holds state of its own.
        let testnet = block_on(receive_new_unified_address(t.state())).unwrap().addr;
        let testnet_t = view(&t).t_address;
        assert!(testnet.starts_with("nutest1") && testnet_t.starts_with("nm"), "{testnet} {testnet_t}");

        // Mainnet starts from its own node, not the Testnet's; switching closes the Testnet wallet.
        let v = block_on(settings_get(t.state(), Some(Network::Mainnet))).unwrap();
        assert_eq!((v.node_mode, v.custom_url.as_str()), (NodeMode::OwnNode, ""));
        block_on(settings_set(t.state(), own_node(Network::Mainnet, 28622, &dir))).unwrap();
        let s = status(&t.state::<AppState>());
        assert_eq!((s.network, s.has_wallet, s.unlocked), (Network::Mainnet, false, false));
        restore(&t, seed.phrase());
        let (mainnet, mainnet_t) = (view(&t).u_address, view(&t).t_address);
        assert!(mainnet.starts_with("nu1") && mainnet_t.starts_with("N1"), "{mainnet} {mainnet_t}");

        // Back to the Testnet with what the page shows for it: its node, and its wallet as it was left.
        let v = block_on(settings_get(t.state(), Some(Network::Testnet))).unwrap();
        assert_eq!((v.node_mode, v.rpc_port), (NodeMode::OwnNode, 28621));
        block_on(settings_set(t.state(), v)).unwrap();
        assert!(status(&t.state::<AppState>()).has_wallet);
        assert!(!block_on(unlock(t.state(), PASS.into())).unwrap());
        let v = view(&t);
        assert_eq!((v.network, v.u_address, v.t_address), (Some(Network::Testnet), testnet, testnet_t));
        assert_eq!(v.rpc.unwrap().url, "http://127.0.0.1:28621");

        // And Mainnet again.
        let v = block_on(settings_get(t.state(), Some(Network::Mainnet))).unwrap();
        assert_eq!((v.node_mode, v.rpc_port), (NodeMode::OwnNode, 28622));
        block_on(settings_set(t.state(), v)).unwrap();
        assert!(!block_on(unlock(t.state(), PASS.into())).unwrap());
        let v = view(&t);
        assert_eq!((v.network, v.u_address, v.t_address), (Some(Network::Mainnet), mainnet, mainnet_t));
        assert_eq!(v.rpc.unwrap().url, "http://127.0.0.1:28622");
        block_on(lock_wallet(t.state())).unwrap();
        let files: Vec<PathBuf> = [Network::Mainnet, Network::Testnet]
            .iter()
            .map(|n| dir.join("wallets").join(default_wallet_path(*n).file_name().unwrap()))
            .collect();
        assert!(files.iter().all(|f| f.is_file()), "{files:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// For checking that one recovery phrase gives the same addresses in every Zecnero wallet:
    /// prints the receive addresses this app shows on Mainnet and on the Testnet for the phrase
    /// in the file named by `ZECNERO_GUI_PHRASE_FILE`, restored through the Restore page's
    /// command, with no node. Run: `ZECNERO_GUI_PHRASE_FILE=<file> cargo test
    /// receive_addresses_for_a_phrase -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads a recovery phrase from the file in ZECNERO_GUI_PHRASE_FILE"]
    fn receive_addresses_for_a_phrase() {
        let file = std::env::var_os("ZECNERO_GUI_PHRASE_FILE").expect("ZECNERO_GUI_PHRASE_FILE");
        let phrase = Zeroizing::new(fs::read_to_string(file).unwrap());
        let (t, dir) = test_app("phrase");
        for network in [Network::Mainnet, Network::Testnet] {
            block_on(settings_set(t.state(), own_node(network, 1, &dir))).unwrap();
            restore(&t, phrase.trim());
            let unified = block_on(receive_unified_address(t.state())).unwrap().addr;
            let mining = block_on(receive_address(t.state())).unwrap().addr;
            println!("{network} unified: {unified}\n{network} transparent (mining): {mining}");
            block_on(lock_wallet(t.state())).unwrap();
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_scrub_cuts_addresses() {
        assert_eq!(scrub("Invalid address: nmUkT1TkuSptYqBceab4Ws9vnoSN5Q6Sddo."), "Invalid address: nmUkT1….",);
        assert_eq!(scrub("fee 0.0001 ZMR"), "fee 0.0001 ZMR");
    }

    /// Stand-in for signing a shielded send: another thread holds the wallet.
    fn hold_wallet(app: &AppState, secs: u64) -> (std::thread::JoinHandle<()>, std::sync::mpsc::Sender<()>) {
        let busy = Arc::clone(app);
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let h = std::thread::spawn(move || {
            let _g = lock(&busy.wallet);
            held_tx.send(()).unwrap();
            let _ = done_rx.recv_timeout(Duration::from_secs(secs));
        });
        held_rx.recv().unwrap();
        (h, done_tx)
    }

    #[test]
    fn reads_never_wait_for_a_busy_wallet() {
        let dir = std::env::temp_dir().join(format!("zmr-gui-status-{}", std::process::id()));
        let app = App::new(dir);
        app.unlocked.store(true, Ordering::SeqCst);
        {
            let mut v = lock(&app.view);
            v.t_address = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND".into();
            v.network = Some(Network::Testnet);
        }
        let (h, done) = hold_wallet(&app, 10);
        let (tx, rx) = std::sync::mpsc::channel();
        let a = Arc::clone(&app);
        std::thread::spawn(move || {
            let t = Instant::now();
            let s = status(&a);
            let v = lock(&a.view).clone();
            let _ = current_sync_view(&a, &v);
            let _ = receive_view(v.t_address.clone()).unwrap();
            tx.send((s.unlocked, t.elapsed())).unwrap();
        });
        let got = rx.recv_timeout(Duration::from_secs(2));
        done.send(()).unwrap();
        h.join().unwrap();
        let (unlocked, took) = got.expect("a read waited for the wallet lock");
        assert!(unlocked);
        assert!(took < Duration::from_millis(500), "{took:?}");
    }

    #[test]
    fn wallet_waits_are_bounded() {
        let dir = std::env::temp_dir().join(format!("zmr-gui-wait-{}", std::process::id()));
        let app = App::new(dir);
        let (h, done) = hold_wallet(&app, 10);
        let t = Instant::now();
        let r = lock_for(&app.wallet, Duration::from_millis(300));
        assert_eq!(r.err().as_deref(), Some(BUSY));
        assert!(t.elapsed() < Duration::from_secs(2));
        done.send(()).unwrap();
        h.join().unwrap();
        assert!(lock_for(&app.wallet, Duration::from_millis(300)).is_ok());
    }

    #[test]
    fn scan_note_only_while_behind() {
        let mut v = View::default();
        v.node.tip = Some(2134);
        v.sync = WalletSyncState { birthday: 1, scanned_height: Some(2050), transparent_height: 2134, node_tip: Some(2134), caught_up: false };
        assert!(scan_note(&v, None).contains("block 2,050 of 2,134"));
        v.sync.scanned_height = Some(2134);
        assert_eq!(scan_note(&v, None), "");
    }

    #[test]
    fn shortens_with_one_ellipsis_char() {
        assert_eq!(short("nmAbcdefghijklmnopqrWxyz"), "nmAb\u{2026}Wxyz");
        assert_eq!(short("short"), "short");
    }

    #[test]
    fn passphrase_rules() {
        assert!(check_new_passphrase("short", "short").is_err());
        assert!(check_new_passphrase("long enough pass", "long enough pasz").is_err());
        assert!(check_new_passphrase("long enough pass", "long enough pass").is_ok());
    }

    #[test]
    fn birthday_field() {
        assert_eq!(parse_birthday(None), Ok(None));
        assert_eq!(parse_birthday(Some("  ")), Ok(None));
        assert_eq!(parse_birthday(Some("12000")), Ok(Some(12000)));
        assert_eq!(parse_birthday(Some("1,234,567")), Ok(Some(1_234_567)));
        assert!(parse_birthday(Some("-5")).is_err());
        assert!(parse_birthday(Some("0")).is_err());
        assert!(parse_birthday(Some("12k")).is_err());
        assert!(parse_birthday(Some("99999999999")).is_err());
    }

    #[test]
    fn params_download_is_not_a_node_error() {
        let m = msg(WalletError::ParamsDownload("tls".into()));
        assert!(m.contains("Sapling parameters") && !m.contains("node"), "{m}");
    }

    #[test]
    fn wallet_in_use_is_explained() {
        let m = msg(WalletError::WalletInUse(PathBuf::from("w.dat")));
        assert!(m.contains("open in another program"), "{m}");
    }

    #[test]
    fn a_kept_send_is_not_sent_again() {
        let kept = [
            WalletError::NodeBusy("public node is rate-limiting requests (HTTP 429)".into()),
            WalletError::NodeUnreachable("node at http://127.0.0.1:28212/: Connection refused".into()),
        ];
        for e in kept {
            let m = broadcast_msg(e, 85_620);
            assert!(m.contains("Don't send it again") && m.contains("block 85,620"), "{m}");
            assert!(!m.to_lowercase().contains("try again"), "{m}");
        }
        let dropped = [
            WalletError::Rpc { code: -26, message: "bad-txns-orchard-duplicate-nullifier".into() },
            WalletError::TooLarge("HTTP 413".into()),
        ];
        for e in dropped {
            let m = broadcast_msg(e, 85_620);
            assert!(!m.contains("pending") && !m.contains("send it again"), "{m}");
        }
    }

    #[test]
    fn busy_and_not_synced_are_plain() {
        let m = msg(WalletError::NodeBusy("public node is rate-limiting requests (HTTP 429)".into()));
        assert!(m.starts_with("The public node is busy") && !m.contains("HTTP"), "{m}");
        let m = msg(WalletError::NotSynced("the wallet has scanned to block 2050 of 2134".into()));
        assert!(m.starts_with("Not ready to send yet: the wallet has scanned to block 2050 of 2134."), "{m}");
    }

    #[test]
    fn receive_is_unified_only_from_nu2() {
        let mut v = View {
            u_address: "nutest1example".into(),
            z_address: "ntestsapling1example".into(),
            sapling_allowed: true,
            orchard_only_height: Some(44_842),
            ..Default::default()
        };
        assert_eq!(sapling_receive(&v).as_deref(), Ok("ntestsapling1example"));
        v.sapling_allowed = false;
        v.z_address.clear();
        let e = sapling_receive(&v).unwrap_err();
        assert!(e.contains("from NU2 (block 44,842)") && e.contains("unified (nu\u{2026}) address"), "{e}");
        assert_eq!(receive_view(v.u_address.clone()).unwrap().addr, "nutest1example");
        let mainnet = View { network: Some(Network::Mainnet), orchard_only_height: Some(1), ..v.clone() };
        let e = sapling_receive(&mainnet).unwrap_err();
        assert!(e.starts_with("Mainnet is Orchard only") && !e.contains("NU2"), "{e}");
        v.u_address.clear();
        assert_eq!(sapling_receive(&v).unwrap_err(), "The wallet is locked.");
    }

    #[test]
    fn move_to_orchard_is_offered_before_nu2_only() {
        let before = View { sapling_allowed: true, orchard_only_height: Some(1_100), ..Default::default() };
        let after = View { sapling_allowed: false, ..before.clone() };
        let b = Balance { tip_height: 1_000, shielded_spendable: 5, orchard_spendable: 7, ..Default::default() };
        let (offered, note) = sapling_move(&before, &b);
        assert!(offered, "{note}");
        assert!(note.contains("before NU2 (block 1,100)") && note.ends_with("99 blocks left, about 2 hours."), "{note}");
        // From NU2 the library reports Sapling notes as frozen, never spendable.
        let frozen = Balance { tip_height: 1_100, shielded_spendable: 0, sapling_frozen: 500_000_000, ..b };
        let (offered, note) = sapling_move(&after, &frozen);
        assert!(!offered, "{note}");
        assert_eq!(note, "5.00000000 ZMR of Sapling funds cannot be spent: from NU2 (block 1,100) the network is Orchard only.");
        // Only unconfirmed Sapling change: the countdown, but nothing to move yet.
        let pending = Balance { shielded_spendable: 0, shielded_pending: 3, ..b };
        let (offered, note) = sapling_move(&before, &pending);
        assert!(!offered && note.contains("99 blocks left"), "{note}");
        let none = Balance { shielded_spendable: 0, ..b };
        assert_eq!(sapling_move(&before, &none), (false, String::new()));
        assert_eq!(sapling_move(&after, &none), (false, String::new()));
        // A Regtest node without NU2: the move without a countdown.
        let no_nu2 = View { orchard_only_height: None, ..before.clone() };
        assert_eq!(sapling_move(&no_nu2, &b), (true, String::new()));
        let last = Balance { tip_height: 1_098, ..b };
        assert!(sapling_move(&before, &last).1.ends_with("1 block left, about a minute."));
        assert_eq!((about(60), about(2_000), about(5_000)), ("about 75 minutes".into(), "about 42 hours".into(), "about 4 days".into()));
    }

    #[test]
    fn move_errors_are_plain() {
        let m = |e| msg(move_error(e));
        assert_eq!(m(WalletError::InsufficientFunds { needed: 10_000, spendable: 0 }), "There are no spendable Sapling funds to move.");
        assert_eq!(
            m(WalletError::InsufficientFunds { needed: 10_000, spendable: 4_000 }),
            "The Sapling funds left (0.00004000 ZMR) are worth less than the fee to move them, and stay in Sapling."
        );
        // Too late, and too early: the library's reason, without a "refused:" prefix.
        let late = "Zecnero Testnet is Orchard only from block 1100 (NU2): Sapling notes can no longer be spent";
        assert_eq!(m(WalletError::OrchardOnly(late.into())), late);
        assert_eq!(m(WalletError::Refused("orchard starts at NU1.".into())), "Orchard starts at NU1.");
        assert!(m(WalletError::NotSynced("the wallet has scanned to block 5 of 9".into())).starts_with("Not ready to send yet"));
    }

    #[test]
    fn tips_require_shielded_funds_and_a_matching_unified_receiver() {
        let (t, dir) = test_app("offline-tip");
        block_on(settings_set(t.state(), own_node(Network::Mainnet, 28623, &dir))).unwrap();
        restore(&t, SeedPhrase::generate().phrase());
        let v = view(&t);
        let mut req: SendRequest = serde_json::from_value(serde_json::json!({
            "to": v.u_address, "amount": "0.01", "max": false, "fromShielded": true
        })).unwrap();
        assert!(!req.tip);
        req.tip = true;
        assert!(req.validate_tip(Network::Mainnet).is_ok());
        assert!(req.validate_tip(Network::Testnet).is_err());
        req.from_shielded = false;
        assert!(req.validate_tip(Network::Mainnet).is_err());
        req.from_shielded = true;
        req.max = true;
        assert!(req.validate_tip(Network::Mainnet).is_err());
        req.max = false;
        req.memo = Some("no metadata".into());
        assert!(req.validate_tip(Network::Mainnet).is_err());
        req.memo = None;
        req.to = v.t_address;
        assert!(block_on(send_preview(t.state(), req)).err().is_some_and(|s| s.contains("Orchard receiver")));
        assert!(lock(&t.state::<AppState>().previews).is_empty());
        block_on(lock_wallet(t.state())).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancelled_tip_preview_cannot_be_confirmed() {
        // Display and cancellation only. There is no wallet, signing state,
        // node, or balance associated with this synthetic preview.
        let (t, dir) = test_app("cancel-tip");
        let pv: SendPreview = serde_json::from_value(serde_json::json!({
            "id": "cancel-test", "to": "test", "amount": 1_000_000, "fee": 10_000,
            "change": 0, "inputs": 0, "total_in": 1_010_000, "dust_added_to_fee": 0,
            "is_sweep": false, "expiry_height": 100, "kind": "shielded", "notes": 1,
            "orchard_notes": 1, "own_pool": "orchard"
        })).unwrap();
        let quote = keep_preview(&t.state::<AppState>(), pv).unwrap();
        assert_eq!(quote.amount, "0.01000000 ZMR");
        assert_eq!(quote.fee, "0.00010000 ZMR");
        assert_eq!(quote.total, "0.01010000 ZMR");
        assert_eq!(quote.inputs, "0");
        block_on(send_cancel(t.state(), quote.id.clone())).unwrap();
        let result = block_on(send_confirm(t.state(), quote.id));
        assert!(result.is_err_and(|m| m.contains("preview is no longer valid")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn transparent_part_excludes_shielded() {
        let b = Balance { spendable: 5, immature: 7, shielded_spendable: 100, shielded_pending: 10, total: 122, ..Default::default() };
        assert_eq!(transparent_total(&b), 12);
    }

    #[test]
    fn transparent_part_excludes_orchard() {
        let b = Balance { spendable: 5, orchard_spendable: 300, atomic_protected: 100, orchard_pending: 20, shielded_spendable: 1, total: 426, ..Default::default() };
        assert_eq!(transparent_total(&b), 5);
        assert_eq!(available_now(&b, false), 306);
        assert_eq!(available_now(&b, true), 301);
        let held = Balance { spendable: 7, atomic_protected: 100, orchard_pending: 8, immature: 9, ..Default::default() };
        assert_eq!(available_now(&held, true), 0);
        assert_eq!(available_now(&held, false), 7);
    }

    #[test]
    fn seed_error_detail_is_hidden() {
        let m = msg(WalletError::InvalidSeedPhrase("word 'secretword' not in list".into()));
        assert!(!m.contains("secretword"));
    }

    /// The pages' flows end to end on a Regtest zecnerod (`ZECNEROD_BIN`) with NU1 and NU2 from
    /// block 1, so Orchard only like Mainnet: create with the phrase check, restore, receive,
    /// shield mined coins, send, and a send whose broadcast fails but is kept, which goes out
    /// once with a later sync and is never sent twice. Ports 28630 to 28632 on loopback. Run:
    /// `ZECNEROD_BIN=<zecnerod> cargo test regtest -- --ignored --nocapture`, best inside
    /// `unshare -rn` so the node binds nothing outside.
    mod regtest {
        use super::*;

        use serde_json::json;
        use zecnero_wallet::rpc::Rpc;

        /// Not this app's: blocks mined to it only move the chain on.
        const ELSEWHERE: &str = "nmFjRjhupgdgVhG9GW8USBQyWhoJ84tLMND";
        const RPC_PORT: u16 = 28631;
        const PROXY_PORT: u16 = 28632;

        struct Node(std::process::Child);

        impl Drop for Node {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        fn start_node(dir: &Path) -> (Node, RpcConfig) {
            let bin = std::env::var_os("ZECNEROD_BIN").expect("ZECNEROD_BIN: a zecnerod binary");
            let d = dir.display();
            let cfg = format!(
                "[network]\nnetwork = \"Regtest\"\nlisten_addr = \"127.0.0.1:28630\"\ninitial_mainnet_peers = []\n\
                 initial_testnet_peers = []\ncache_dir = false\n\n[network.testnet_parameters]\n\
                 should_allow_unshielded_coinbase_spends = false\n\n\
                 [network.testnet_parameters.activation_heights]\nNU6 = 1\n\"NU6.2\" = 1\n\"NU6.3\" = 1\n\n\
                 [rpc]\nlisten_addr = \"127.0.0.1:{RPC_PORT}\"\nenable_cookie_auth = true\ncookie_dir = \"{d}\"\n\n\
                 [state]\ncache_dir = \"{d}/state\"\n\n[mining]\ninternal_miner = false\n\n\
                 [tracing]\nfilter = \"warn\"\n"
            );
            fs::write(dir.join("zecnerod.toml"), cfg).unwrap();
            let log = fs::File::create(dir.join("node.log")).unwrap();
            let child = std::process::Command::new(bin)
                .arg("-c")
                .arg(dir.join("zecnerod.toml"))
                .arg("start")
                .stdout(log.try_clone().unwrap())
                .stderr(log)
                .spawn()
                .unwrap();
            let node = Node(child);
            let rpc = RpcConfig {
                url: format!("http://127.0.0.1:{RPC_PORT}"),
                cookie_path: Some(dir.join(".cookie")),
                timeout_secs: 300,
                mode: NodeMode::OwnNode,
            };
            let start = Instant::now();
            while Rpc::new(rpc.clone()).unwrap().block_count().is_err() {
                assert!(start.elapsed() < Duration::from_secs(90), "zecnerod did not answer; see node.log");
                std::thread::sleep(Duration::from_millis(500));
            }
            (node, rpc)
        }

        fn mine(rpc: &Rpc, n: u32, to: &str) {
            rpc.call("generatetoaddress", json!([n, to])).unwrap();
        }

        fn node_view(network: Network, port: u16, cookie: &Path) -> SettingsView {
            SettingsView { cookie_path: cookie.display().to_string(), ..own_node(network, port, Path::new("")) }
        }

        /// Waits until the app's wallet has caught up with the node's tip.
        fn synced(t: &tauri::App<MockRuntime>, rpc: &Rpc) {
            let tip = rpc.block_count().unwrap();
            let start = Instant::now();
            loop {
                t.state::<AppState>().worker.fresh_round(Duration::from_secs(60));
                let s = view(t).sync;
                if s.scanned_height == Some(tip) && s.transparent_height == tip {
                    return;
                }
                assert!(start.elapsed() < Duration::from_secs(300), "not synced to {tip}: {s:?}");
            }
        }

        fn orchard(t: &tauri::App<MockRuntime>) -> String {
            block_on(wallet_overview(t.state())).unwrap().orchard
        }

        fn send(t: &tauri::App<MockRuntime>, to: &str, amount: &str) -> Result<String, String> {
            let req =
                SendRequest { to: to.into(), amount: Some(amount.into()), max: false, memo: None, from_shielded: true, tip: false };
            let pv = block_on(send_preview(t.state(), req))?;
            block_on(send_confirm(t.state(), pv.id))
        }

        // Two independent spending wallets. Exercise the real preview, signature,
        // broadcast, scan and inbox paths with an initially offline recipient.
        #[test]
        #[ignore = "requires a fresh isolated Regtest node and ZSOCIAL_REGTEST_COOKIE"]
        fn hpke_mail_regtest_round_trip() {
            const PORT: u16 = 29631;
            const SECRET: &str = "test receiver vault only, independent of wallet";
            let cookie = PathBuf::from(std::env::var_os("ZSOCIAL_REGTEST_COOKIE").unwrap());
            let rpc = Rpc::new(RpcConfig {
                url: format!("http://127.0.0.1:{PORT}"),
                mode: NodeMode::OwnNode,
                timeout_secs: 120,
                cookie_path: Some(cookie.clone()),
            }).unwrap();
            assert_eq!(rpc.block_hash(0).unwrap(), zecnero_wallet::params::REGTEST_GENESIS_HASH);
            assert_eq!(rpc.blockchain_info().unwrap()["chain"], "test");
            assert_eq!(rpc.block_count().unwrap(), 0);
            let direct = node_view(Network::Regtest, PORT, &cookie);
            let (a, adir) = test_app("hpke-rt-a");
            let (b, bdir) = test_app("hpke-rt-b");
            for t in [&a, &b] {
                block_on(settings_set(t.state(), direct.clone())).unwrap();
                restore(t, SeedPhrase::generate().phrase());
            }
            let alice = block_on(mail_identity_create(a.state(), "alice".into())).unwrap();
            let bob = block_on(mail_identity_create(b.state(), "bob".into())).unwrap();
            let card = block_on(mail_hpke_unlock(b.state(), SECRET.into(), true)).unwrap();
            let card = serde_json::to_string(&card).unwrap();
            let fp = bob["fingerprint"].as_str().unwrap();
            let subject = "隔离链 · private test";
            let caption = "ZMD1\n**offline delivery** 你好 테스트";
            let request = |body: &str| MailFeeRequest {
                to: bob["address"].as_str().unwrap().into(),
                subject: subject.into(),
                body: body.into(),
                require_hpke: true,
                reply_fingerprint: Some(fp.into()),
            };
            // With no contact binding an HPKE-only draft must not become plaintext.
            assert!(block_on(mail_fee_probe(a.state(), request(caption))).err().unwrap().contains("HPKE"));
            let imported = block_on(mail_contact_import(a.state(), card, fp.into())).unwrap();
            assert_eq!(imported["hpke"], true);
            assert_eq!(imported["fingerprint_checked"], true);
            block_on(lock_wallet(b.state())).unwrap();
            #[cfg(all(windows, feature = "bundled-kubo"))]
            let ipc = |t: &tauri::App<MockRuntime>, v: serde_json::Value| {
                community::run(&t.state::<AppState>(), serde_json::from_value(v).unwrap())
            };
            #[cfg(all(windows, feature = "bundled-kubo"))]
            let start_local_node = |t: &tauri::App<MockRuntime>| {
                ipc(t, json!({"op":"open","password":"test community vault only"})).unwrap();
                ipc(t, json!({"op":"configure","chain":true,"filters":[],"relays":[],
                    "kubo":"http://127.0.0.1:1","gateway":"http://127.0.0.1:1",
                    "personalized":false,"auto_media":false})).unwrap();
                assert_eq!(ipc(t, json!({"op":"ipfs_start","approved":true})).unwrap()["running"], true);
            };
            #[cfg(all(windows, feature = "bundled-kubo"))]
            const PRIVATE: &str = "Encrypted across two temporary local nodes · 附件 테스트";
            #[cfg(all(windows, feature = "bundled-kubo"))]
            let body = {
                use base64::{engine::general_purpose::STANDARD, Engine};
                start_local_node(&a);
                let upload = |approved: bool| ipc(&a, json!({"op":"private_upload",
                    "network":"regtest","scope":"mail","mainnet_ack":false,
                    "text":true,"data":STANDARD.encode(PRIVATE),"approved":approved}));
                assert!(upload(false).is_err());
                let reference = upload(true).unwrap();
                format!("ZATT1\n{}\n{caption}", reference.as_str().unwrap())
            };
            #[cfg(not(all(windows, feature = "bundled-kubo")))]
            let body = caption.to_owned();
            let request = || request(&body);
            let funding = block_on(receive_address(a.state())).unwrap().addr;
            mine(&rpc, 1, &funding);
            mine(&rpc, 100, ELSEWHERE);
            synced(&a, &rpc);
            let shield = block_on(shield_preview(a.state())).unwrap();
            block_on(send_confirm(a.state(), shield.id)).unwrap();
            mine(&rpc, 1, ELSEWHERE);
            synced(&a, &rpc);
            let quote = block_on(mail_fee_probe(a.state(), request())).unwrap();
            assert!(quote.hpke && quote.fragments > 1);
            let draft = block_on(mail_send_preview(a.state(), request())).unwrap();
            let canceled = draft["id"].as_str().unwrap().to_owned();
            block_on(mail_send_cancel(a.state(), canceled.clone())).unwrap();
            assert!(block_on(mail_send_confirm(a.state(), canceled, false)).is_err());
            assert!(rpc.raw_mempool().unwrap().is_empty());
            let pv = block_on(mail_send_preview(a.state(), request())).unwrap();
            assert_eq!(pv["hpke"], true);
            assert_eq!(pv["fragments"], quote.fragments);
            assert_eq!(pv["bytes"], quote.bytes);
            assert_eq!(pv["network"], "Regtest");
            let id = pv["id"].as_str().unwrap().to_owned();
            let receipt = block_on(mail_send_confirm(a.state(), id.clone(), false)).unwrap();
            assert_eq!(receipt["status"], "broadcast");
            assert_eq!(receipt["recorded"], true);
            assert!(block_on(mail_send_confirm(a.state(), id, false)).is_err());
            assert_eq!(rpc.raw_mempool().unwrap().len(), 1);
            mine(&rpc, 1, ELSEWHERE);
            assert!(!block_on(unlock(b.state(), PASS.into())).unwrap());
            synced(&b, &rpc);
            let inbox = || block_on(mail_inbox_probe(b.state())).unwrap();
            assert!(inbox().is_empty());
            assert!(block_on(mail_hpke_unlock(b.state(), "wrong unlock password".into(), false)).is_err());
            assert!(inbox().is_empty());
            block_on(mail_hpke_unlock(b.state(), SECRET.into(), false)).unwrap();
            let rows = inbox();
            assert_eq!(rows.len(), 1);
            let row = &rows[0];
            assert!(row.verified && row.hpke && row.confirmations > 0);
            assert_eq!(row.txid, receipt["txid"]);
            assert_eq!(row.id, pv["message_id"]);
            assert_eq!(row.fragments, quote.fragments);
            assert_eq!(row.subject, subject);
            // Never include the secret attachment reference in diagnostic output.
            assert!(row.body == body);
            assert_eq!(row.fingerprint, alice["fingerprint"]);
            #[cfg(all(windows, feature = "bundled-kubo"))]
            {
                start_local_node(&b);
                b.state::<AppState>().social.test_ipfs_connect(&a.state::<AppState>().social);
                let reference = row.body.lines().nth(1).unwrap();
                let download = |approved: bool| ipc(&b, json!({"op":"private_load",
                    "network":"regtest","scope":"mail","mainnet_ack":false,
                    "reference":reference,"approved":approved}));
                assert!(download(false).is_err());
                assert_eq!(download(true).unwrap()["text"], PRIVATE);
            }
            block_on(mail_block(b.state(), row.fingerprint.clone(), "test only".into())).unwrap();
            assert!(inbox().is_empty());
            block_on(mail_unblock(b.state(), row.fingerprint.clone(), true)).unwrap();
            assert_eq!(inbox().len(), 1);
            block_on(mail_hpke_lock(b.state())).unwrap();
            assert!(inbox().is_empty());
            for (t, dir) in [(&a, adir), (&b, bdir)] {
                block_on(lock_wallet(t.state())).unwrap();
                let _ = fs::remove_dir_all(dir);
            }
        }

        /// Opt-in only. Refuse anything except an isolated loopback Regtest.
        #[test]
        #[ignore = "requires an isolated Regtest node and ZSOCIAL_REGTEST_COOKIE"]
        fn community_regtest_round_trip() {
            const PORT: u16 = 29631;
            let cookie = PathBuf::from(std::env::var_os("ZSOCIAL_REGTEST_COOKIE").unwrap());
            let rpc = Rpc::new(RpcConfig {
                url: format!("http://127.0.0.1:{PORT}"),
                mode: NodeMode::OwnNode,
                timeout_secs: 120,
                cookie_path: Some(cookie.clone()),
            })
            .unwrap();
            assert_eq!(
                rpc.block_hash(0).unwrap(),
                zecnero_wallet::params::REGTEST_GENESIS_HASH
            );
            assert_eq!(rpc.blockchain_info().unwrap()["chain"], "test");
            assert!(rpc.block_count().unwrap() < 500);
            let direct = node_view(Network::Regtest, PORT, &cookie);
            let (a, adir) = test_app("social-rt-a");
            let (b, bdir) = test_app("social-rt-b");
            let invoke = |t: &tauri::App<MockRuntime>, v: serde_json::Value| {
                community::run(&t.state::<AppState>(), serde_json::from_value(v).unwrap())
            };
            for t in [&a, &b] {
                block_on(settings_set(t.state(), direct.clone())).unwrap();
                restore(t, SeedPhrase::generate().phrase());
                invoke(
                    t,
                    json!({"op":"open","password":"test only community password"}),
                )
                .unwrap();
                invoke(
                    t,
                    json!({"op":"configure","chain":true,"filters":[],"relays":[],
                    "kubo":"http://127.0.0.1:5001","gateway":"http://127.0.0.1:8080",
                    "personalized":false,"auto_media":false}),
                )
                .unwrap();
            }
            let address = block_on(receive_address(a.state())).unwrap().addr;
            let second = block_on(receive_address(b.state())).unwrap().addr;
            mine(&rpc, 1, &address);
            mine(&rpc, 1, &second);
            mine(&rpc, 100, ELSEWHERE);
            synced(&a, &rpc);
            let shield = block_on(shield_preview(a.state())).unwrap();
            block_on(send_confirm(a.state(), shield.id)).unwrap();
            mine(&rpc, 1, ELSEWHERE);
            synced(&a, &rpc);
            synced(&b, &rpc);
            let draft =
                json!({"op":"chain_preview","kind":"post","text":"Zecnero 链上社区 테스트 ".repeat(12)});
            assert!(invoke(&b, draft.clone()).is_err());
            let pv = invoke(&a, draft.clone()).unwrap();
            assert!(invoke(
                &a,
                json!({"op":"chain_confirm","id":pv["id"],"approved":false})
            )
            .is_err());
            invoke(&a, json!({"op":"chain_cancel","id":pv["id"]})).unwrap();
            assert!(invoke(
                &a,
                json!({"op":"chain_confirm","id":pv["id"],"approved":true})
            )
            .is_err());
            assert!(rpc.raw_mempool().unwrap().is_empty());
            let pv = invoke(&a, draft.clone()).unwrap();
            assert!(pv["parts"].as_u64().unwrap() > 1 && pv["fee"].as_u64().unwrap() > 0);
            let confirm = json!({"op":"chain_confirm","id":pv["id"],"approved":true});
            let snap = invoke(&a, confirm.clone()).unwrap();
            assert_eq!(snap["chain_pending"][0], pv["event"]["id"]);
            assert!(invoke(&a, confirm).is_err());
            assert_eq!(rpc.raw_mempool().unwrap().len(), 1);
            mine(&rpc, 1, ELSEWHERE);
            for t in [&a, &b] {
                synced(t, &rpc);
                invoke(t, json!({"op":"sync"})).unwrap();
                let snap = invoke(t, json!({"op":"snapshot"})).unwrap();
                assert!(snap["chain_ids"]
                    .as_array()
                    .unwrap()
                    .contains(&pv["event"]["id"]));
                assert!(snap["events"].as_array().unwrap().contains(&pv["event"]));
                assert_eq!(snap["chain_pending"], json!([]));
                while invoke(t, json!({"op":"snapshot"})).unwrap()["chain_remaining"] != 0 {
                    invoke(t, json!({"op":"sync"})).unwrap();
                }
                assert_eq!(invoke(t, json!({"op":"sync"})).unwrap()["received"], 0);
            }
            let shield = block_on(shield_preview(b.state())).unwrap();
            block_on(send_confirm(b.state(), shield.id)).unwrap();
            mine(&rpc, 1, ELSEWHERE);
            synced(&b, &rpc);
            let mut reaction = serde_json::Value::Null;
            for kind in [
                "reaction", "delete", "follow", "unfollow", "reply", "repost",
            ] {
                let target = match kind {
                    "delete" => &reaction,
                    "follow" | "unfollow" => &pv["event"]["author"],
                    _ => &pv["event"]["id"],
                };
                let body = if kind == "reply" { "收到 답글" } else { "" };
                let request = json!({"op":"chain_preview","kind":kind,"target":target,"text":body});
                let q = invoke(&b, request.clone()).unwrap();
                invoke(
                    &b,
                    json!({"op":"chain_confirm","id":q["id"],"approved":true}),
                )
                .unwrap();
                mine(&rpc, 1, ELSEWHERE);
                for t in [&a, &b] {
                    synced(t, &rpc);
                    invoke(t, json!({"op":"sync"})).unwrap();
                    let state = invoke(t, json!({"op":"snapshot"})).unwrap();
                    assert!(state["chain_ids"]
                        .as_array()
                        .unwrap()
                        .contains(&q["event"]["id"]));
                    assert_eq!(state["chain_pending"], json!([]));
                }
                if kind == "reaction" {
                    reaction = q["event"]["id"].clone();
                    assert!(invoke(&b, request).is_err());
                }
            }
            for (t, dir) in [(&a, adir), (&b, bdir)] {
                block_on(lock_wallet(t.state())).unwrap();
                let _ = fs::remove_dir_all(dir);
            }
        }

        /// Forwards each request to the node, except sendrawtransaction, which gets the 429 of
        /// a rate-limiting public node: the transaction never reaches the node.
        fn refusing_proxy(node: &str) {
            let listener = std::net::TcpListener::bind(("127.0.0.1", PROXY_PORT)).unwrap();
            let node = node.to_string();
            std::thread::spawn(move || {
                for mut s in listener.incoming().flatten() {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let (mut len, mut auth) = (0, String::new());
                    loop {
                        let mut line = String::new();
                        if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        let (k, v) = line.split_once(':').unwrap_or((&line, ""));
                        match k.to_ascii_lowercase().as_str() {
                            "content-length" => len = v.trim().parse().unwrap_or(0),
                            "authorization" => auth = v.trim().to_string(),
                            _ => {}
                        }
                    }
                    let mut body = vec![0u8; len];
                    let _ = r.read_exact(&mut body);
                    let (code, reply) = if body.windows(20).any(|w| w == b"\"sendrawtransaction\"") {
                        let busy = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32005,"message":"rate limited"}}"#;
                        (429, busy.to_string())
                    } else {
                        forward(&node, &auth, &body)
                    };
                    let _ = write!(
                        s,
                        "HTTP/1.1 {code} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                         connection: close\r\n\r\n{reply}",
                        reply.len()
                    );
                }
            });
        }

        fn forward(node: &str, auth: &str, body: &[u8]) -> (u16, String) {
            let addr = node.trim_start_matches("http://");
            let mut c = std::net::TcpStream::connect(addr).unwrap();
            let _ = write!(
                c,
                "POST / HTTP/1.0\r\nhost: {addr}\r\nauthorization: {auth}\r\ncontent-type: application/json\r\n\
                 content-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            c.write_all(body).unwrap();
            let mut answer = String::new();
            c.read_to_string(&mut answer).unwrap();
            let (head, reply) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
            let code = head.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(500);
            (code, reply.to_string())
        }

        #[test]
        #[ignore = "needs a zecnerod binary (ZECNEROD_BIN)"]
        fn create_restore_receive_send_and_a_kept_send() {
            let dir = std::env::temp_dir().join(format!("zmr-gui-regtest-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            let (node, cfg) = start_node(&dir);
            let rpc = Rpc::new(cfg.clone()).unwrap();
            let cookie = dir.join(".cookie");
            let direct = node_view(Network::Regtest, RPC_PORT, &cookie);

            // A: created through the pages' commands, with the phrase check.
            let (a, adir) = test_app("rt-a");
            block_on(settings_set(a.state(), direct.clone())).unwrap();
            block_on(onboard_new(a.state(), PASS.into(), PASS.into(), false)).unwrap();
            let words = Zeroizing::new(block_on(onboard_reveal(a.state(), PASS.into())).unwrap());
            assert_eq!(words.len(), 24);
            assert!(block_on(receive_unified_address(a.state())).is_err(), "an address before the phrase check");
            let qs = block_on(onboard_challenge(a.state())).unwrap();
            let answers = qs.iter().map(|q| Answer { n: q.n, w: words[q.n - 1].clone() }).collect();
            assert!(block_on(onboard_verify(a.state(), answers)).unwrap());

            // Receive: the mining address takes a block reward; once mature, Shield moves it to Orchard.
            let a_t = block_on(receive_address(a.state())).unwrap().addr;
            let a_u = block_on(receive_unified_address(a.state())).unwrap().addr;
            assert!(a_t.starts_with("nm") && a_u.starts_with("nuregtest1"), "{a_t} {a_u}");
            mine(&rpc, 1, &a_t);
            mine(&rpc, 100, ELSEWHERE);
            synced(&a, &rpc);
            let pv = block_on(shield_preview(a.state())).unwrap();
            block_on(send_confirm(a.state(), pv.id)).unwrap();
            mine(&rpc, 1, ELSEWHERE);
            synced(&a, &rpc);
            let funded = orchard(&a);
            assert_ne!(funded, "0.00000000 ZMR");

            // Restore: the same phrase in another app gives the same address and finds the funds.
            let (r, rdir) = test_app("rt-r");
            block_on(settings_set(r.state(), direct.clone())).unwrap();
            block_on(restore_wallet(r.state(), words.join(" "), PASS.into(), PASS.into(), None)).unwrap();
            synced(&r, &rpc);
            // Both synced, so both know this chain is Orchard only and show the same Orchard-only address.
            let a_u = block_on(receive_unified_address(a.state())).unwrap().addr;
            assert_eq!(block_on(receive_unified_address(r.state())).unwrap().addr, a_u);
            assert_eq!(orchard(&r), funded);
            block_on(lock_wallet(r.state())).unwrap();

            // Send: A pays B's unified address from Orchard.
            let (b, bdir) = test_app("rt-b");
            block_on(settings_set(b.state(), direct.clone())).unwrap();
            restore(&b, SeedPhrase::generate().phrase());
            let b_u = block_on(receive_unified_address(b.state())).unwrap().addr;
            send(&a, &b_u, "1").unwrap();
            mine(&rpc, 1, ELSEWHERE);
            synced(&b, &rpc);
            assert_eq!(orchard(&b), "1.00000000 ZMR");

            // A kept send: the node never got it, so the page says it is pending and not to send it again.
            refusing_proxy(&cfg.url);
            block_on(settings_set(a.state(), node_view(Network::Regtest, PROXY_PORT, &cookie))).unwrap();
            let e = send(&a, &b_u, "1").unwrap_err();
            assert!(e.contains("saved as pending") && e.contains("Don't send it again"), "{e}");
            assert!(!e.to_lowercase().contains("try again"), "{e}");
            assert!(rpc.raw_mempool().unwrap().is_empty());
            // Straight to the node again: the next sync broadcasts it, once; mined, B is paid once.
            block_on(settings_set(a.state(), direct)).unwrap();
            let start = Instant::now();
            while rpc.raw_mempool().unwrap().is_empty() {
                assert!(start.elapsed() < Duration::from_secs(120), "the kept send never went out");
                a.state::<AppState>().worker.fresh_round(Duration::from_secs(30));
            }
            assert_eq!(rpc.raw_mempool().unwrap().len(), 1);
            mine(&rpc, 1, ELSEWHERE);
            synced(&a, &rpc);
            synced(&b, &rpc);
            assert_eq!(orchard(&b), "2.00000000 ZMR");
            assert!(rpc.raw_mempool().unwrap().is_empty());

            for (t, d) in [(&a, adir), (&b, bdir)] {
                block_on(lock_wallet(t.state())).unwrap();
                let _ = fs::remove_dir_all(d);
            }
            let _ = fs::remove_dir_all(rdir);
            drop(node);
            let _ = fs::remove_dir_all(&dir);
        }
    }
}


// ===================================================
// ZecMail v0.1.0 - experimental inbox reader
// ===================================================

#[path = "mail/protocol.rs"]
mod mail_protocol;

#[path = "mail/privacy.rs"]
mod mail_privacy;

#[tauri::command]
pub async fn mail_blocklist(
    app: State<'_, AppState>,
) -> Result<Vec<zecnero_wallet::wallet::BlockedSender>, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        with_wallet(app, |w| w.mail_blocklist())
    }).await
}

#[tauri::command]
pub async fn mail_block(
    app: State<'_, AppState>, target: String, note: String,
) -> Result<(), String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        with_wallet(app, |w| w.mail_block(&target, &note))
    }).await
}

#[tauri::command]
pub async fn mail_unblock(
    app: State<'_, AppState>, target: String, restore: bool,
) -> Result<(), String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        with_wallet(app, |w| w.mail_unblock(&target, restore))
    }).await
}

#[tauri::command]
pub async fn mail_hpke_mainnet(
    app: State<'_, AppState>, enabled: bool, acknowledged: bool,
) -> Result<(), String> {
    let epoch = app.mail_epoch.load(Ordering::SeqCst);
    let grant = app.mail_hpke_epoch.load(Ordering::SeqCst);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let mut guard = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = guard.as_mut().ok_or("The wallet is locked.")?;
        if epoch != app.mail_epoch.load(Ordering::SeqCst) {
            return Err("The wallet changed. Try again.".into());
        }
        if enabled {
            app.check_mail_session(grant).map_err(msg)?;
        }
        let previous = w.mail_hpke_enabled();
        w.mail_set_hpke_mainnet(enabled, acknowledged).map_err(msg)?;
        if !enabled {
            app.reset_hpke_grant();
        }
        if previous != enabled {
            if enabled {
                app.mail_hpke_epoch.fetch_add(1, Ordering::SeqCst);
            }
            if let Some((preview, _)) = lock(&app.mail_preview).take() {
                w.mail_discard_preview(&preview.id);
            }
            *lock(&app.mail_hpke) = mail_privacy::Vault::default();
        }
        Ok(())
    }).await
}

#[tauri::command]
pub async fn mail_hpke_unlock(
    app: State<'_, AppState>, password: String, create: bool,
) -> Result<zecnero_wallet::mail_keys::EncryptionCard, String> {
    let password = Zeroizing::new(password);
    let grant = app.mail_hpke_epoch.load(Ordering::SeqCst);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        with_wallet(app, |w| {
            app.check_mail_session(grant)?;
            let session = w.mail_hpke_open(&password, create)?;
            let card = session.public_card().clone();
            *lock(&app.mail_hpke) = mail_privacy::Vault {
                session: Some(session),
                ..Default::default()
            };
            Ok(card)
        })
    }).await
}

#[tauri::command]
pub async fn mail_hpke_status(app: State<'_, AppState>) -> Result<serde_json::Value, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let guard = lock_for(&app.wallet, WALLET_WAIT)?;
        let w = guard.as_ref().ok_or("The wallet is locked.")?;
        let vault = lock(&app.mail_hpke);
        Ok(serde_json::json!({
            "mainnet": w.network() == Network::Mainnet,
            "enabled": w.mail_hpke_enabled(),
            "available": w.mail_hpke_enabled(),
            "exists": w.mail_v2_exists().map_err(msg)?,
            "unlocked": vault.session.is_some(),
            "failures": vault.failures,
        }))
    }).await
}

#[tauri::command]
pub async fn mail_hpke_lock(app: State<'_, AppState>) -> Result<(), String> {
    blocking(&app, move |app| {
        let _wallet = lock_for(&app.wallet, WALLET_WAIT)?;
        // Cancel queued unlocks without changing the Mainnet opt-in bit.
        app.mail_hpke_epoch.fetch_add(2, Ordering::SeqCst);
        *lock(&app.mail_hpke) = mail_privacy::Vault::default();
        Ok(())
    }).await
}

#[derive(Serialize)]
pub struct MailProbeRow {
    id: String,
    txid: String,
    height: Option<u32>,
    confirmations: u32,
    time: Option<i64>,
    subject: String,
    sender: String,
    public_key: String,
    fingerprint: String,
    reply_address: String,
    body: String,
    fragments: usize,
    verified: bool,
    hpke: bool,
}

#[tauri::command]
pub async fn mail_inbox_probe(
    app: State<'_, AppState>,
) -> Result<Vec<MailProbeRow>, String> {
    let grant = app.mail_hpke_epoch.load(Ordering::SeqCst);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        let guard =
            lock_for(&app.wallet, WALLET_WAIT)?;

        let w = guard.as_ref()
            .ok_or("The wallet is locked.")?;

        app.check_mail_session(grant).map_err(msg)?;
        mail_privacy::collect(w, &mut lock(&app.mail_hpke), w.mail_raw_memos().map_err(msg)?)
    }).await
}


// ===================================================
// ZecMail experimental fee preview
// ===================================================

#[derive(Deserialize)]
pub struct MailFeeRequest {
    to: String,
    subject: String,
    body: String,
    #[serde(default)]
    require_hpke: bool,
    #[serde(default)]
    reply_fingerprint: Option<String>,
}

impl MailFeeRequest {
    fn prepare(&self, w: &Wallet, id: &str) -> Result<zecnero_wallet::wallet::MailDelivery, WalletError> {
        let delivery = w.mail_prepare_delivery(self.to.trim(), id, &self.subject, &self.body)?;
        if self.require_hpke && delivery.message.payload.version != 2 {
            return Err(WalletError::Refused(
                "HPKE required. Import the recipient’s signed HPKE card and verify their fingerprint first.".into()
            ));
        }
        // A signed reply address alone does not prove control of its recipient key.
        if let (Some(expected), Some(pinned)) = (&self.reply_fingerprint, &delivery.hpke_fingerprint) {
            if expected != pinned {
                return Err(WalletError::Refused(
                    "The HPKE contact does not match this sender’s identity. Check their fingerprint.".into()
                ));
            }
        }
        Ok(delivery)
    }
}

#[derive(Serialize)]
pub struct MailFeeView {
    hpke: bool,
    recipient: String,
    fragment_amount: String,
    fragments: usize,
    bytes: usize,
    amount: String,
    fee: String,
    total: String,
}

#[tauri::command]
pub async fn mail_fee_probe(
    app: State<'_, AppState>,
    req: MailFeeRequest,
) -> Result<MailFeeView, String> {
    let grant = app.mail_hpke_epoch.load(Ordering::SeqCst);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        if req.subject.trim().is_empty()
            || req.subject.len() > 256
            || req.body.trim().is_empty()
            || req.body.len() > 4096
            || req.to.trim().is_empty()
            || req.to.len() > 1024
        {
            return Err("Invalid mail fields".into());
        }

        let id = format!(
            "{:032x}",
            rand::random::<u128>()
        );

        app.worker.fresh_round(ROUND_WAIT);

        let (amount, fee, fragments, bytes, hpke, recipient) =
            with_wallet(app, |w| {
                app.check_mail_session(grant)?;
                let delivery = req.prepare(w, &id)?;
                let recipient = delivery.message.payload.recipient;
                let message = delivery.wire;

                let frames =
                    mail_protocol::split_message(
                        &id,
                        &message,
                    ).map_err(WalletError::Internal)?;

                let (amount, fee) =
                    w.mail_fee_quote(
                        &recipient,
                        &frames,
                    )?;

                Ok((
                    amount,
                    fee,
                    frames.len(),
                    message.len(),
                    message.starts_with(zecnero_wallet::wallet::HPKE_PREFIX),
                    recipient,
                ))
            })?;

        let total = amount.checked_add(fee)
            .ok_or("Mail fee overflow")?;

        Ok(MailFeeView {
            hpke,
            recipient,
            fragment_amount: zmr(zecnero_wallet::tx::DUST),
            fragments,
            bytes,
            amount: zmr(amount),
            fee: zmr(fee),
            total: zmr(total),
        })
    }).await
}




// ===================================================
// ZecMail ID commands
// ===================================================

fn mail_card_view(
    card: zecnero_wallet::mail_identity::IdentityCard,
) -> Result<serde_json::Value, String> {
    let fingerprint =
        zecnero_wallet::mail_identity::verify_card(
            &card
        )?;

    Ok(serde_json::json!({
        "alias": card.payload.alias,
        "network": card.payload.network,
        "address": card.payload.reply_address,
        "public_key": card.payload.public_key,
        "fingerprint": fingerprint,
        "hpke": false,
        "card": card
    }))
}

#[tauri::command]
pub async fn mail_identity_get(
    app: State<'_, AppState>,
) -> Result<Option<serde_json::Value>, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        let card = with_wallet(app, |w| {
            w.mail_identity_get()
        })?;

        card.map(mail_card_view).transpose()
    }).await
}

#[tauri::command]
pub async fn mail_identity_create(
    app: State<'_, AppState>,
    alias: String,
) -> Result<serde_json::Value, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        let card = with_wallet(app, |w| {
            w.mail_identity_create(&alias)
        })?;

        mail_card_view(card)
    }).await
}


// ===================================================
// ZecMail contact commands
// ===================================================

#[tauri::command]
pub async fn mail_contacts_get(
    app: State<'_, AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        let cards = with_wallet(app, |w| {
            w.mail_contacts_records()
        })?;

        cards.into_iter()
            .map(mail_contact_record_view)
            .collect()
    }).await
}

#[tauri::command]
pub async fn mail_contact_import(
    app: State<'_, AppState>,
    card: String,
    fingerprint: String,
) -> Result<serde_json::Value, String> {
    let grant = app.mail_hpke_epoch.load(Ordering::SeqCst);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        let card = with_wallet(app, |w| {
            app.check_mail_session(grant)?;
            w.mail_contact_import(
                &card,
                &fingerprint
            )
        })?;

        mail_contact_record_view(card)
    }).await
}


fn mail_contact_record_view(
    record: zecnero_wallet::wallet::MailContactRecord,
) -> Result<serde_json::Value, String> {
    let checked = record.fingerprint_checked;
    let mut view = mail_card_view(record.card)?;
    if let Some(bound) = record.encryption {
        view["hpke"] = serde_json::json!(true);
        view["card"] = serde_json::json!(bound);
    }

    view["fingerprint_checked"] =
        serde_json::Value::Bool(checked);

    Ok(view)
}

#[tauri::command]
pub async fn mail_contact_inspect(
    app: State<'_, AppState>,
    card: String,
) -> Result<serde_json::Value, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        let record = with_wallet(app, |w| {
            w.mail_inspect_record(&card)
        })?;

        if record.encryption.is_none() {
            mail_card_view(record.card)
        } else {
            mail_contact_record_view(record)
        }
    }).await
}

#[tauri::command]
pub async fn mail_identity_qr(
    app: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        let card = with_wallet(app, |w| {
            w.mail_identity_get()
        })?.ok_or("Create a ZecMail identity first")?;

        let data = serde_json::to_vec(&card)
            .map_err(|_| "Identity encoding failed")?;

        let qr = qrcode::QrCode::new(&data)
            .map_err(|_| "QR encoding failed")?;

        let width = qr.width();
        let colors = qr.to_colors();

        let rows = colors.chunks(width).map(|row| {
            row.iter().map(|color| {
                if *color == qrcode::Color::Dark {
                    '1'
                } else {
                    '0'
                }
            }).collect::<String>()
        }).collect();

        Ok(rows)
    }).await
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn mail_identity_export(
    app: State<'_, AppState>,
) -> Result<String, String> {
    blocking(&app, move |app| {
        let directory = dirs::download_dir().ok_or("Downloads folder not found")?;
        export_identity_to(app, &directory)
    }).await
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn mail_identity_export(
    app: State<'_, AppState>,
    handle: tauri::AppHandle,
) -> Result<String, String> {
    let file = android_documents::Document::new(&handle, "json")?;
    let path = file.path.clone();
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let card = with_wallet(app, |w| w.mail_identity_get())?
            .ok_or("Create a ZecMail identity first")?;
        let data = serde_json::to_vec_pretty(&card).map_err(|_| "Identity encoding failed")?;
        write_card(&path, &data)
    }).await?;
    file.save(&handle).await
}

// The IPC caller cannot choose a path. Tests use a private scratch directory.
#[cfg(not(target_os = "android"))]
fn export_identity_to(app: &AppState, directory: &std::path::Path) -> Result<String, String> {
    refuse_during_setup(app)?;

    let card = with_wallet(app, |w| {
        w.mail_identity_get()
    })?.ok_or("Create a ZecMail identity first")?;

    let name = format!(
        "zecmail-{}-{:016x}.json",
        card.payload.alias,
        rand::random::<u64>()
    );

    let path = directory.join(name);

    let data = serde_json::to_vec_pretty(&card)
        .map_err(|_| "Identity encoding failed")?;

    write_card(&path, &data)?;
    Ok(path.to_string_lossy().into_owned())
}

fn write_card(path: &std::path::Path, data: &[u8]) -> Result<(), String> {
    use std::io::Write;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);

    #[cfg(unix)]
    options.mode(0o600);

    let mut file = options.open(path).map_err(|_| "Cannot create the public card file.")?;
    file.write_all(data).and_then(|_| file.sync_all())
        .map_err(|_| "Cannot save the public card file.".to_string())
}


// ===================================================
// ZecMail real transaction commands
// ===================================================

#[tauri::command]
pub async fn mail_send_preview(
    app: State<'_, AppState>,
    req: MailFeeRequest,
) -> Result<serde_json::Value, String> {
    let grant = app.mail_hpke_epoch.load(Ordering::SeqCst);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        app.worker.fresh_round(ROUND_WAIT);

        let mut guard =
            lock_for(&app.wallet, WALLET_WAIT)?;

        let w = guard.as_mut()
            .ok_or("The wallet is locked.")?;


        app.check_mail_session(grant).map_err(msg)?;
        if let Some((old, _)) =
            lock(&app.mail_preview).take()
        {
            w.mail_discard_preview(&old.id);
        }

        let id = format!(
            "{:032x}",
            rand::random::<u128>()
        );

        let delivery = req.prepare(w, &id).map_err(msg)?;

        let recipient = &delivery.message.payload.recipient;
        let frames =
            mail_protocol::split_message(
                &id,
                &delivery.wire,
            )?;

        let pv =
            w.mail_preview_transaction(
                recipient,
                &frames,
            ).map_err(msg)?;

        // The fee disclosure promises exactly one recipient and no app payment.
        // Reject any change to the output plan that would invalidate that claim.
        let fragment_amount = zecnero_wallet::tx::DUST;
        let Some(total) = pv.amount.checked_add(pv.fee) else {
            w.mail_discard_preview(&pv.id);
            return Err("Mail total overflow".into());
        };
        if pv.total_in.checked_sub(pv.change) != Some(total)
            || pv.amount != fragment_amount * frames.len() as u64
            || pv.recipients.len() != frames.len()
            || pv.recipients.iter().zip(&frames).any(|(p, frame)| {
                &p.to != recipient || p.amount != fragment_amount || p.memo.as_ref() != Some(frame)
            })
        {
            w.mail_discard_preview(&pv.id);
            return Err("Invalid mail fee preview".into());
        }

        let view = serde_json::json!({
            "id": &pv.id,
            "message_id": &id,
            "network": match w.network() {
                Network::Mainnet => "Mainnet",
                Network::Testnet => "Testnet",
                Network::Regtest => "Regtest",
            },
            "recipient": &recipient,
            "fragment_amount": format_zmr(fragment_amount),
            "subject": &req.subject,
            "fragments": frames.len(),
            "bytes": delivery.wire.len(),
            "hpke": delivery.message.payload.version == 2,
            "amount": format_zmr(pv.amount),
            "fee": format_zmr(pv.fee),
            "total": format_zmr(total),
            "expiry_height": pv.expiry_height
        });

        *lock(&app.mail_preview) = Some((pv, delivery));

        Ok(view)
    }).await
}

#[tauri::command]
pub async fn mail_send_cancel(
    app: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    blocking(&app, move |app| {
        let mut guard =
            lock_for(&app.wallet, WALLET_WAIT)?;

        let w = guard.as_mut()
            .ok_or("The wallet is locked.")?;

        let mut cache =
            lock(&app.mail_preview);

        if cache.as_ref().is_some_and(
            |(p, _)| p.id == id
        ) {
            cache.take();
            w.mail_discard_preview(&id);
        }

        Ok(())
    }).await
}

#[tauri::command]
pub async fn mail_send_confirm(
    app: State<'_, AppState>,
    id: String,
    mainnet_ack: bool,
) -> Result<serde_json::Value, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        let (signed, rpc, epoch) = {
            let mut guard =
                lock_for(&app.wallet, WALLET_WAIT)?;

            let w = guard.as_mut()
                .ok_or("The wallet is locked.")?;

            if matches!(w.network(), Network::Mainnet)
                && !mainnet_ack
            {
                return Err(
                    "Please confirm the real funds being spent on Mainnet.".into()
                );
            }

            let (pv, delivery) = {
                let mut cache =
                    lock(&app.mail_preview);

                if !cache.as_ref().is_some_and(
                    |(p, _)| p.id == id
                ) {
                    return Err(
                        "Mail preview expired or already used".into()
                    );
                }

                cache.take().unwrap()
            };

            w.mail_outbox_check_capacity()
                .map_err(msg)?;

            let frames: Vec<String> = pv.recipients
                .iter()
                .map(|payment| {
                    payment.memo.clone().ok_or(
                        "Missing mail fragment"
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;

            let wire =
                mail_protocol::join_message(&frames)?;
            delivery.verify_preview(w, &pv.to, &wire).map_err(msg)?;
            let message = delivery.message;

            let signed =
                w.sign_send(&pv).map_err(msg)?;

            // Persist before attempting the broadcast.
            // If the archive fails, do not broadcast.
            w.mail_outbox_append(
                &signed.txid,
                message,
                pv.amount,
                pv.fee,
                signed.expiry_height,
            ).map_err(|e| {
                format!(
                    "Transaction signed but not broadcast.                      Outbox save failed: {}. TXID: {}",
                    msg(e),
                    signed.txid
                )
            })?;

            // The encrypted outbox must exist before broadcast authorization.
            w.prepare_broadcast(&signed).map_err(msg)?;

            let rpc =
                w.rpc_config().clone();

            let epoch =
                app.mail_epoch.load(Ordering::SeqCst);

            fill_view(
                &mut lock(&app.view),
                w
            );

            (signed, rpc, epoch)
        };

        // Broadcast without holding the wallet mutex.
        let result = signed.send(&rpc);

        let recorded = match lock_for(
            &app.wallet,
            WALLET_WAIT
        ) {
            Ok(mut guard) => {
                if app.mail_epoch.load(Ordering::SeqCst)
                    == epoch
                {
                    match guard.as_mut() {
                        Some(w) => {
                            let archive_recorded =
                                w.mail_outbox_mark(
                                    &signed.txid,
                                    result.is_ok(),
                                ).is_ok();

                            archive_recorded
                        },
                        None => false,
                    }
                } else {
                    false
                }
            }
            Err(_) => false,
        };

        app.worker.wake();

        match result {
            Ok(txid) => Ok(serde_json::json!({
                "status": "broadcast",
                "txid": txid,
                "recorded": recorded
            })),

            Err(_) => Ok(serde_json::json!({
                "status": "check_history",
                "txid": &signed.txid,
                "message": format!(
                    "Broadcast outcome requires verification. Do not resend.Transaction expiry height:{}",
                    signed.expiry_height
                ),
                "recorded": recorded
            })),
        }
    }).await
}


#[tauri::command]
pub async fn mail_outbox_list(
    app: State<'_, AppState>,
) -> Result<Vec<zecnero_wallet::mail_outbox::OutboxView>, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;

        let guard =
            lock_for(&app.wallet, WALLET_WAIT)?;

        let w = guard.as_ref()
            .ok_or("The wallet is locked.")?;

        w.mail_outbox_list().map_err(msg)
    }).await
}


#[tauri::command]
pub async fn mail_network_status(
    app: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let view = lock(&app.view);
    Ok(network_status(&view, app.unlocked.load(Ordering::SeqCst), &app.social))
}

/// A read-only projection of the last worker round. IPC polling never calls the node.
fn network_status(view: &View, unlocked: bool, social: &community::Session) -> serde_json::Value {
    let node = &view.node;
    let available = unlocked && node.available();
    let network = view.network.filter(|_| unlocked).map(|n| match n {
        Network::Mainnet => "mainnet",
        Network::Testnet => "testnet",
        Network::Regtest => "regtest",
    });
    let health = node.health.as_ref().filter(|_| available);
    let peers = if available {
        node.connected_peers().or_else(|| social.cached_peers(view))
    } else {
        None
    };
    serde_json::json!({
        "available": available,
        "network": network,
        "height": if available { node.tip } else { None },
        "peers": peers,
        "synced": health.and_then(|h| h.synced),
        "network_height": health.and_then(|h| h.network_height),
    })
}
