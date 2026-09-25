//! Tauri commands. Each one is a thin call into `zecnero_wallet`; nothing
//! here derives keys, selects coins, computes fees or signs.
//!
//! Secrets crossing IPC: the passphrase (typed by the user) and the
//! recovery phrase (typed on restore, or shown once after create). They are
//! wrapped in `Zeroizing` as soon as they arrive and never logged. Nothing
//! in this crate logs at all.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use tauri::State;
use zecnero_wallet::{
    default_wallet_path, format_zmr, parse_zmr, Balance, HistoryEntry, NodeStatus, SendPreview,
    Wallet, WalletError,
};
use zeroize::Zeroizing;

use crate::onboarding::{Answer, Onboarding, Question};
use crate::qr;
use crate::settings::{Settings, SettingsView};

/// Passphrases shorter than this are refused. The wallet file is only as
/// safe as its passphrase once someone has a copy of it.
const MIN_PASSPHRASE: usize = 10;
const HISTORY_LIMIT: usize = 500;
const RECENT: usize = 5;

pub struct App {
    config_dir: PathBuf,
    settings: Mutex<Settings>,
    wallet: Mutex<Option<Wallet>>,
    onboarding: Mutex<Option<Onboarding>>,
    /// Previews shown on the confirm screen, by id. The page only ever sends
    /// an id back, so what gets signed is exactly what the library previewed.
    previews: Mutex<HashMap<String, SendPreview>>,
    /// The open wallet's scan progress handle, read without the wallet lock.
    progress: Mutex<Option<Arc<zecnero_wallet::sapling::ScanProgress>>>,
    /// Mirrors `wallet.is_some()`, so `app_state` never waits for the wallet
    /// lock. A sync or scan can hold that lock for a long time; `app_state`
    /// runs on the main thread, and blocking there froze the window blank
    /// (the grey screen after "Back" from Settings).
    unlocked: AtomicBool,
}

pub type AppState = Arc<App>;

impl App {
    pub fn new(config_dir: PathBuf) -> AppState {
        let settings = Settings::load(&config_dir);
        Arc::new(App {
            config_dir,
            settings: Mutex::new(settings),
            wallet: Mutex::new(None),
            onboarding: Mutex::new(None),
            previews: Mutex::new(HashMap::new()),
            progress: Mutex::new(None),
            unlocked: AtomicBool::new(false),
        })
    }

    /// Every change to the open wallet goes through here.
    fn set_wallet(&self, w: Option<Wallet>) {
        let mut guard = lock(&self.wallet);
        self.unlocked.store(w.is_some(), Ordering::SeqCst);
        *guard = w;
    }

    fn wallet_path(&self) -> PathBuf {
        let p = default_wallet_path(lock(&self.settings).network);
        // For testing a packaged build without the user's wallet files.
        match (std::env::var_os("ZECNERO_GUI_WALLET_DIR"), p.file_name()) {
            (Some(dir), Some(name)) => PathBuf::from(dir).join(name),
            _ => p,
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding a lock must not wedge the app; the data behind
    // these locks stays consistent because every update is a single assignment.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Runs blocking wallet work off the main thread, as API.md requires.
async fn blocking<T, F>(app: &State<'_, AppState>, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&App) -> Result<T, String> + Send + 'static,
{
    let app = Arc::clone(app);
    tauri::async_runtime::spawn_blocking(move || f(&app))
        .await
        .map_err(|_| "Internal error.".to_string())?
}

fn with_wallet<T>(
    app: &App,
    f: impl FnOnce(&mut Wallet) -> Result<T, WalletError>,
) -> Result<T, String> {
    let mut guard = lock(&app.wallet);
    let w = guard
        .as_mut()
        .ok_or_else(|| "The wallet is locked.".to_string())?;
    // Taken before any call that may scan, so the page can poll it meanwhile.
    *lock(&app.progress) = Some(w.scan_progress());
    f(w).map_err(msg)
}

/// Runs a send/shield/sweep stage and records it in gui.log: the stage, the
/// outcome and, on failure, the error kind and message. Amounts and fees
/// are logged; addresses only as their first 6 characters, and never in
/// the same line as an amount. No memo, key or seed ever reaches here.
fn with_wallet_act<T>(
    app: &App,
    action: &str,
    f: impl FnOnce(&mut Wallet) -> Result<T, WalletError>,
) -> Result<T, String> {
    let mut guard = lock(&app.wallet);
    let w = guard.as_mut().ok_or_else(|| {
        crate::crashlog::error(&format!("{action}: refused, wallet locked"));
        "The wallet is locked.".to_string()
    })?;
    *lock(&app.progress) = Some(w.scan_progress());
    f(w).map_err(|e| {
        let kind = e.kind();
        let m = msg(e);
        crate::crashlog::error(&format!("{action}: failed, {kind}: {}", scrub(&m)));
        m
    })
}

fn log_preview(action: &str, pv: &SendPreview) {
    crate::crashlog::info(&format!(
        "{action}: preview ok, kind {}, amount {}, fee {}, {} inputs, {} notes",
        pv.kind,
        format_zmr(pv.amount),
        format_zmr(pv.fee),
        pv.inputs,
        pv.notes
    ));
}

/// Cuts anything that looks like an address (or key) to its first 6 characters.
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
    percent: Option<u32>,
}

fn progress_view(scanned: u32, target: u32) -> Progress {
    let percent = (target > 0).then(|| {
        let p = u64::from(scanned.min(target)) * 100 / u64::from(target);
        p as u32
    });
    Progress {
        scanned,
        target,
        percent,
    }
}

/// Polled by the page while a rescan or balance call scans.
#[tauri::command]
pub fn scan_progress(app: State<'_, AppState>) -> Option<Progress> {
    lock(&app.progress).as_ref().map(|p| {
        progress_view(
            p.scanned.load(Ordering::Relaxed),
            p.target.load(Ordering::Relaxed),
        )
    })
}

/// User-facing text for a library error, with amounts in ZMR.
fn msg(e: WalletError) -> String {
    let s = match &e {
        WalletError::InsufficientFunds { needed, spendable } => format!(
            "Not enough spendable funds: this needs {} ZMR including the fee, {} ZMR is spendable.",
            format_zmr(*needed),
            format_zmr(*spendable)
        ),
        WalletError::AmountBelowDust { dust, .. } => {
            format!(
                "Amount is too small to send; the minimum is {} ZMR.",
                format_zmr(*dust)
            )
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
        WalletError::ParamsDownload(_) => {
            "Could not download the Sapling parameters (about 50 MB, \
             needed once to sign shielded transactions). Check the internet connection and try \
             again. Nothing was sent."
                .into()
        }
        WalletError::WalletInUse(_) => {
            "This wallet is open in another program (another Zecnero Wallet \
             window or the zecnero-wallet command line). Close it there, then try again."
                .into()
        }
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
        return Err(format!(
            "Use a passphrase of at least {MIN_PASSPHRASE} characters."
        ));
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
    has_wallet: bool,
    unlocked: bool,
    needs_backup: bool,
    network: zecnero_wallet::Network,
}

#[tauri::command]
pub fn app_state(app: State<'_, AppState>) -> AppStatus {
    status(&app)
}

/// Never takes the wallet lock (see `App::unlocked`).
fn status(app: &App) -> AppStatus {
    let path = app.wallet_path();
    let settings = lock(&app.settings);
    AppStatus {
        has_wallet: path.exists(),
        unlocked: app.unlocked.load(Ordering::SeqCst),
        needs_backup: lock(&app.onboarding).is_some()
            || (path.exists() && !settings.is_verified(&path)),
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
        let needs_backup = !lock(&app.settings).is_verified(&path);
        if needs_backup {
            // Setup was interrupted before the phrase check. Show the phrase
            // again (one more time) and run the check before the wallet is usable.
            let seed = wallet.reveal_seed(&passphrase).map_err(msg)?;
            *lock(&app.onboarding) = Some(Onboarding::new(seed.words(), false));
        }
        app.set_wallet(Some(wallet));
        Ok(needs_backup)
    })
    .await
}

#[tauri::command]
pub async fn lock_wallet(app: State<'_, AppState>) -> Result<(), String> {
    // Off the main thread: it waits for any sync that holds the wallet.
    blocking(&app, |app| {
        lock(&app.previews).clear();
        *lock(&app.onboarding) = None;
        *lock(&app.progress) = None;
        // Dropping the wallet zeroizes its secrets.
        app.set_wallet(None);
        Ok(())
    })
    .await
}

// ---------------------------------------------------------------- onboarding

#[tauri::command]
pub async fn onboard_new(
    app: State<'_, AppState>,
    passphrase: String,
    confirm: String,
) -> Result<(), String> {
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
        let (mut wallet, seed) = Wallet::create(&path, &passphrase, network, rpc).map_err(msg)?;
        apply_network_flags(app, &mut wallet)?;
        let onboarding = Onboarding::new(seed.words(), true);
        drop(seed);
        // Belt and braces: the words about to be shown must be this wallet's.
        if !onboarding.phrase_matches(|p| wallet.verify_seed(p)) {
            drop(wallet);
            let _ = fs::remove_file(&path);
            return Err(
                "Internal error: the new wallet did not match its phrase. Nothing was kept.".into(),
            );
        }
        lock(&app.settings).set_verified(&path, false);
        *lock(&app.onboarding) = Some(onboarding);
        app.set_wallet(Some(wallet));
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn onboard_reveal(app: State<'_, AppState>) -> Result<Vec<String>, String> {
    let mut guard = lock(&app.onboarding);
    let o = guard
        .as_mut()
        .ok_or("There is no wallet setup in progress.")?;
    o.reveal().ok_or_else(|| {
        "This recovery phrase was already shown once. Start over to create a new wallet.".into()
    })
}

#[tauri::command]
pub fn onboard_challenge(app: State<'_, AppState>) -> Result<Vec<Question>, String> {
    let mut guard = lock(&app.onboarding);
    let o = guard
        .as_mut()
        .ok_or("There is no wallet setup in progress.")?;
    o.challenge(&mut OsRng)
}

#[tauri::command]
pub fn onboard_verify(app: State<'_, AppState>, answers: Vec<Answer>) -> Result<bool, String> {
    let mut guard = lock(&app.onboarding);
    let o = guard
        .as_mut()
        .ok_or("There is no wallet setup in progress.")?;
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
        app.set_wallet(None);
        if o.created_here {
            let path = app.wallet_path();
            if !lock(&app.settings).is_verified(&path) {
                fs::remove_file(&path)
                    .map_err(|e| format!("Could not remove the unfinished wallet file: {e}"))?;
            }
        }
        Ok(())
    })
    .await
}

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
        let mut wallet = match birthday {
            Some(h) => Wallet::restore_with_birthday(&path, &passphrase, &phrase, network, rpc, h),
            None => Wallet::restore(&path, &passphrase, &phrase, network, rpc),
        }
        .map_err(msg)?;
        apply_network_flags(app, &mut wallet)?;
        {
            let mut s = lock(&app.settings);
            s.set_verified(&path, true);
            s.save(&app.config_dir)?;
        }
        app.set_wallet(Some(wallet));
        Ok(())
    })
    .await
}

/// Checks the birthday field before the page gives up the phrase fields,
/// so a bad height does not make the user retype the phrase.
#[tauri::command]
pub fn restore_check_birthday(birthday: Option<String>) -> Result<(), String> {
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

#[tauri::command]
pub fn settings_get(app: State<'_, AppState>) -> SettingsView {
    lock(&app.settings).view()
}

#[tauri::command]
pub async fn settings_set(app: State<'_, AppState>, settings: SettingsView) -> Result<(), String> {
    blocking(&app, move |app| {
        let (changed_network, rpc) = {
            let mut s = lock(&app.settings);
            let before = s.network;
            s.apply(settings)?;
            s.save(&app.config_dir)?;
            (before != s.network, s.rpc_config())
        };
        if changed_network {
            // A wallet belongs to one network; switching closes it.
            lock(&app.previews).clear();
            *lock(&app.onboarding) = None;
            app.set_wallet(None);
            return Ok(());
        }
        let mut guard = lock(&app.wallet);
        if let Some(w) = guard.as_mut() {
            w.set_rpc_config(rpc).map_err(msg)?;
            apply_network_flags(app, w)?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn node_test(app: State<'_, AppState>) -> Result<String, String> {
    blocking(&app, |app| {
        let guard = lock(&app.wallet);
        let Some(w) = guard.as_ref() else {
            return Ok("Saved. The connection is checked when a wallet is open.".into());
        };
        let st = w.node_status();
        let sync = sync_view(&st);
        if sync.ok {
            Ok(format!("Connected. {}.", sync.detail))
        } else {
            Err(format!("{}: {}", sync.label, sync.detail))
        }
    })
    .await
}

// ---------------------------------------------------------------- overview

#[derive(Serialize)]
pub struct SyncView {
    ok: bool,
    label: String,
    detail: String,
}

fn sync_view(st: &NodeStatus) -> SyncView {
    let blocks = st
        .blocks
        .map(|b| format!("Block {}", group(b as u64)))
        .unwrap_or_default();
    if !st.reachable {
        return SyncView {
            ok: false,
            label: "No node".into(),
            detail: st
                .error
                .clone()
                .unwrap_or_else(|| "zecnerod is not reachable".into()),
        };
    }
    if !st.network_matches {
        return SyncView {
            ok: false,
            label: "Wrong network".into(),
            detail: format!(
                "Node is on {}",
                st.chain.as_deref().unwrap_or("an unknown chain")
            ),
        };
    }
    // Gate on the node's tip and peers, never on its time-based
    // verificationprogress (it stays under 100% while blocks are slower
    // than 75 s, which showed "syncing 99.9%" forever).
    let peers = match st.peers {
        Some(1) => ", 1 peer".to_string(),
        Some(n) => format!(", {n} peers"),
        None => String::new(),
    };
    if !st.synced {
        return SyncView {
            ok: false,
            label: "Node has no peers".into(),
            detail: format!("{blocks}{peers}"),
        };
    }
    SyncView {
        ok: true,
        label: "Synced".into(),
        detail: format!("{blocks}{peers}"),
    }
}

fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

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
    /// Everything: transparent plus shielded.
    total: String,
    transparent: String,
    spendable: String,
    /// Transparent breakdown: spendable, coinbase immature/mature, pending.
    sub: Vec<SubBalance>,
    shielded: String,
    /// Shielded change of our own unconfirmed sends, if any.
    shielded_note: String,
    /// Transparent funds a Shield action would move.
    shieldable: bool,
    network: zecnero_wallet::Network,
    activity: Vec<Row>,
    sync: SyncView,
}

fn short(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= 10 {
        return s.to_string();
    }
    format!(
        "{}\u{2026}{}",
        c[..4].iter().collect::<String>(),
        c[c.len() - 4..].iter().collect::<String>()
    )
}

fn row(h: &HistoryEntry) -> Row {
    let abs = h.net.unsigned_abs();
    let (dir, label, tag) = if h.is_coinbase {
        let at = h
            .height
            .map(|x| format!(", #{}", group(x as u64)))
            .unwrap_or_default();
        ("coinbase", format!("Block reward{at}"), "Coinbase")
    } else if h.net > 0 {
        ("in", "Received".to_string(), "Transparent")
    } else if h.counterparties.is_empty() {
        (
            "self",
            "Moved between your addresses".to_string(),
            "Transparent",
        )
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

fn transparent_total(b: &Balance) -> u64 {
    b.total
        .saturating_sub(b.shielded_spendable)
        .saturating_sub(b.shielded_pending)
}

fn sub_balances(b: &Balance) -> Vec<SubBalance> {
    vec![
        SubBalance {
            label: "Spendable".into(),
            value: zmr(b.spendable),
        },
        SubBalance {
            label: "Coinbase, immature (under 100 blocks)".into(),
            value: zmr(b.immature),
        },
        SubBalance {
            label: "Coinbase, mature (shield before spending)".into(),
            value: zmr(b.coinbase_shield_only),
        },
        SubBalance {
            label: "Pending".into(),
            value: zmr(b.pending_incoming),
        },
    ]
}

#[tauri::command]
pub async fn wallet_overview(app: State<'_, AppState>) -> Result<Overview, String> {
    blocking(&app, |app| {
        let mut guard = lock(&app.wallet);
        let w = guard.as_mut().ok_or("The wallet is locked.")?;
        *lock(&app.progress) = Some(w.scan_progress());
        let st = w.node_status();
        let sync = sync_view(&st);
        let network = w.network();
        if !st.reachable || !st.network_matches {
            return Ok(Overview {
                total: "\u{2014}".into(),
                transparent: "\u{2014}".into(),
                spendable: "\u{2014}".into(),
                sub: Vec::new(),
                shielded: "\u{2014}".into(),
                shielded_note: String::new(),
                shieldable: false,
                network,
                activity: Vec::new(),
                sync,
            });
        }
        let b = w.balance().map_err(msg)?;
        let recent = w.history(RECENT).map_err(msg)?;
        Ok(Overview {
            total: zmr(b.total),
            transparent: zmr(transparent_total(&b)),
            spendable: zmr(b.spendable),
            sub: sub_balances(&b),
            shielded: zmr(b.shielded_spendable),
            shielded_note: if b.shielded_pending > 0 {
                format!("{} pending", zmr(b.shielded_pending))
            } else {
                String::new()
            },
            shieldable: b.spendable > 0 || b.coinbase_shield_only > 0,
            network,
            activity: recent.iter().map(row).collect(),
            sync,
        })
    })
    .await
}

#[tauri::command]
pub async fn wallet_history(app: State<'_, AppState>) -> Result<Vec<Row>, String> {
    blocking(&app, |app| {
        with_wallet(app, |w| w.history(HISTORY_LIMIT)).map(|h| h.iter().map(row).collect())
    })
    .await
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
    Ok(Receive {
        addr,
        size: q.size,
        qr: q.modules,
    })
}

#[tauri::command]
pub async fn receive_address(app: State<'_, AppState>) -> Result<Receive, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        receive_view(with_wallet(app, |w| w.receive_address())?.address)
    })
    .await
}

#[tauri::command]
pub async fn receive_new_address(app: State<'_, AppState>) -> Result<Receive, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        receive_view(with_wallet(app, |w| w.new_receive_address())?.address)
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
}

#[tauri::command]
pub async fn send_preview(
    app: State<'_, AppState>,
    req: SendRequest,
) -> Result<PreviewView, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let to = req.to.trim().to_string();
        let memo = req.memo.as_deref().filter(|m| !m.is_empty());
        if req.max && (memo.is_some() || req.from_shielded) {
            return Err(
                "MAX only sweeps the transparent balance without a memo. Enter an amount.".into(),
            );
        }
        let action = if req.max {
            "sweep"
        } else if req.from_shielded {
            "send (shielded)"
        } else {
            "send"
        };
        crate::crashlog::info(&format!("{action}: preview requested, to {}", scrub(&to)));
        let pv = with_wallet_act(app, action, |w| {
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
        let view = preview_view(&pv)?;
        let mut previews = lock(&app.previews);
        // Only the preview on screen can be confirmed.
        previews.clear();
        previews.insert(pv.id.clone(), pv);
        Ok(view)
    })
    .await
}

fn preview_view(pv: &SendPreview) -> Result<PreviewView, String> {
    let total = pv
        .amount
        .checked_add(pv.fee)
        .ok_or("Internal error: amount plus fee overflows.")?;
    Ok(PreviewView {
        id: pv.id.clone(),
        to: pv.to.clone(),
        amount: zmr(pv.amount),
        fee: zmr(pv.fee),
        total: zmr(total),
        change: if pv.change == 0 {
            "None".into()
        } else {
            zmr(pv.change)
        },
        inputs: pv.inputs.to_string(),
        dust: if pv.dust_added_to_fee == 0 {
            String::new()
        } else {
            zmr(pv.dust_added_to_fee)
        },
        sweep: pv.is_sweep,
        kind: pv.kind.clone(),
        memo: pv.memo.clone().unwrap_or_default(),
        notes: pv.notes.to_string(),
    })
}

#[tauri::command]
pub fn send_cancel(app: State<'_, AppState>, id: String) {
    lock(&app.previews).remove(&id);
}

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
        crate::crashlog::info(&format!(
            "{action}: signing and broadcasting, amount {}, fee {}",
            format_zmr(pv.amount),
            format_zmr(pv.fee)
        ));
        let txid = with_wallet_act(app, &action, |w| w.confirm_send(&pv)).map(|sent| sent.txid)?;
        crate::crashlog::info(&format!("{action}: broadcast ok, txid {txid}"));
        Ok(txid)
    })
    .await
}

// ---------------------------------------------------------------- import key

/// Imports a zecnero-keygen WIF key and returns its (public) address. The
/// page then offers a sweep and, for mined coins, a shield of that key only.
#[tauri::command]
pub async fn import_key(app: State<'_, AppState>, wif: String) -> Result<String, String> {
    let wif = Zeroizing::new(wif);
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let info = with_wallet(app, |w| w.import_wif(&wif, Some("Imported key".into())))?;
        Ok(info.address)
    })
    .await
}

fn keep_preview(app: &App, pv: SendPreview) -> Result<PreviewView, String> {
    let view = preview_view(&pv)?;
    let mut previews = lock(&app.previews);
    previews.clear();
    previews.insert(pv.id.clone(), pv);
    Ok(view)
}

/// Sweeps only `from`'s spendable coins to this wallet's own receive
/// address, so the recovery phrase backs them up.
#[tauri::command]
pub async fn import_sweep_preview(
    app: State<'_, AppState>,
    from: String,
) -> Result<PreviewView, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let pv = with_wallet_act(app, "import sweep", |w| {
            let to = w.receive_address()?.address;
            w.preview_sweep_from(&from, &to)
        })?;
        log_preview("import sweep", &pv);
        keep_preview(app, pv)
    })
    .await
}

/// Shields only `from`'s coins, mature coinbase included.
#[tauri::command]
pub async fn import_shield_preview(
    app: State<'_, AppState>,
    from: String,
) -> Result<PreviewView, String> {
    blocking(&app, move |app| {
        refuse_during_setup(app)?;
        let pv = with_wallet_act(app, "import shield", |w| w.preview_shield_from(&from))?;
        log_preview("import shield", &pv);
        keep_preview(app, pv)
    })
    .await
}

// ---------------------------------------------------------------- rescan

#[tauri::command]
pub async fn wallet_rescan(app: State<'_, AppState>) -> Result<String, String> {
    blocking(&app, |app| {
        let r = with_wallet(app, |w| w.rescan(None))?;
        Ok(format!(
            "Rescanned to block {}: {} new {} found, {} unspent {}.",
            group(r.tip_height as u64),
            r.new_addresses,
            if r.new_addresses == 1 {
                "address"
            } else {
                "addresses"
            },
            r.utxos,
            if r.utxos == 1 { "output" } else { "outputs" },
        ))
    })
    .await
}

// ---------------------------------------------------------------- shielded

#[tauri::command]
pub async fn receive_shielded_address(app: State<'_, AppState>) -> Result<Receive, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        receive_view(with_wallet(app, |w| w.sapling_address())?.address)
    })
    .await
}

#[tauri::command]
pub async fn receive_new_shielded_address(app: State<'_, AppState>) -> Result<Receive, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        receive_view(with_wallet(app, |w| w.new_sapling_address())?.address)
    })
    .await
}

/// Previews shielding mature coinbase and spendable transparent coins into
/// this wallet's Sapling address. Confirmed through `send_confirm`.
#[tauri::command]
pub async fn shield_preview(app: State<'_, AppState>) -> Result<PreviewView, String> {
    blocking(&app, |app| {
        refuse_during_setup(app)?;
        let pv = with_wallet_act(app, "shield", |w| w.preview_shield())?;
        log_preview("shield", &pv);
        keep_preview(app, pv)
    })
    .await
}

#[cfg(test)]
mod tests {
    #[test]
    fn log_scrub_cuts_addresses() {
        assert_eq!(
            super::scrub("Invalid address: nmUkT1TkuSptYqBceab4Ws9vnoSN5Q6Sddo."),
            "Invalid address: nmUkT1….",
        );
        assert_eq!(super::scrub("fee 0.0001 ZMR"), "fee 0.0001 ZMR");
    }

    #[test]
    fn app_state_does_not_wait_for_a_busy_wallet() {
        let dir = std::env::temp_dir().join(format!("zmr-gui-status-{}", std::process::id()));
        let app = super::App::new(dir);
        // Stand-in for a long sync: hold the wallet lock on another thread.
        let busy = std::sync::Arc::clone(&app);
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let holder = std::thread::spawn(move || {
            let _g = super::lock(&busy.wallet);
            held_tx.send(()).unwrap();
            let _ = done_rx.recv_timeout(std::time::Duration::from_secs(10));
        });
        held_rx.recv().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let a = std::sync::Arc::clone(&app);
        std::thread::spawn(move || tx.send(super::status(&a).unlocked).unwrap());
        let got = rx.recv_timeout(std::time::Duration::from_secs(2));
        done_tx.send(()).unwrap();
        holder.join().unwrap();
        assert_eq!(got, Ok(false), "app_state blocked on the wallet lock");
    }

    use super::*;

    #[test]
    fn groups_thousands() {
        assert_eq!(group(0), "0");
        assert_eq!(group(999), "999");
        assert_eq!(group(4812), "4,812");
        assert_eq!(group(1_234_567), "1,234,567");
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
    fn progress_percent() {
        assert_eq!(progress_view(0, 0).percent, None);
        assert_eq!(progress_view(50, 200).percent, Some(25));
        assert_eq!(progress_view(300, 200).percent, Some(100));
    }

    #[test]
    fn params_download_is_not_a_node_error() {
        let m = msg(WalletError::ParamsDownload("tls".into()));
        assert!(
            m.contains("Sapling parameters") && !m.contains("node"),
            "{m}"
        );
    }

    #[test]
    fn wallet_in_use_is_explained() {
        let m = msg(WalletError::WalletInUse(PathBuf::from("w.dat")));
        assert!(m.contains("open in another program"), "{m}");
    }

    #[test]
    fn transparent_part_excludes_shielded() {
        let b = Balance {
            spendable: 5,
            immature: 7,
            shielded_spendable: 100,
            shielded_pending: 10,
            total: 122,
            ..Default::default()
        };
        assert_eq!(transparent_total(&b), 12);
    }

    #[test]
    fn seed_error_detail_is_hidden() {
        let m = msg(WalletError::InvalidSeedPhrase(
            "word 'secretword' not in list".into(),
        ));
        assert!(!m.contains("secretword"));
    }
}
