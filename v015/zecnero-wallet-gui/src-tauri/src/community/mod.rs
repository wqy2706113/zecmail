//! Tauri boundary. Only opaque order identifiers, funding commitments
//! and deadlines enter the encrypted wallet for V2 protection. The only
//! permitted public link to mail is an explicitly selected signed public card.
#[cfg(all(windows, feature = "bundled-kubo"))]
mod autoshare;
mod chain;
mod circles;
mod history;
mod ipfs;
mod media;
mod peers;
mod promotion;
mod services;
mod sync;
mod treasury;
mod treasury_scan;
mod unread;
mod vault;
mod wire;
mod zid;
pub(crate) mod zmail;

use super::{blocking, lock, App, AppState, Network};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
use tauri::State;
pub(super) use vault::migration;
use vault::Vault;
use zeroize::Zeroizing;
use zsocial::{valid_id, Draft, Event, Media, Profile};

const LOCKED: &str = "Community locked";

#[derive(Default)]
pub(super) struct Session {
    vault: Mutex<Option<Vault>>,
    circle_dialog: circles::Dialog,
    circle_delivery: circles::delivery::Grant,
    circle_exchanging: AtomicBool,
    services: Mutex<services::Lab>,
    treasury: treasury::Session,
    syncing: AtomicBool,
    chain_rpc: Mutex<Option<chain::Reader>>,
    history: Mutex<history::Progress>,
    peer_hint: Mutex<Option<peers::Hint>>,
    ipfs: Mutex<Option<ipfs::Node>>,
    #[cfg(all(windows, feature = "bundled-kubo"))]
    share_worker: Mutex<std::sync::Weak<autoshare::Worker>>,
    #[cfg(all(test, windows, feature = "bundled-kubo"))]
    shared_pairs: std::sync::atomic::AtomicUsize,
    starting: AtomicBool,
    saving: AtomicBool,
}
impl Session {
    pub(super) fn clear(&self) {
        lock(&self.vault).take();
        self.clear_reader();
        self.circle_dialog.clear();
        self.treasury.clear();
        self.circle_delivery.revoke(None);
        *lock(&self.services) = services::Lab::default();
        lock(&self.peer_hint).take();
        self.stop_ipfs();
    }
    fn clear_reader(&self) {
        lock(&self.chain_rpc).take();
        *lock(&self.history) = history::Progress::default();
    }
    pub(crate) fn stop_ipfs(&self) {
        let node = lock(&self.ipfs).take();
        drop(node);
    }
    fn active(&self, generation: u128) -> bool {
        lock(&self.vault)
            .as_ref()
            .is_some_and(|v| v.generation == generation)
    }
    fn attachment_scope(
        &self,
        scope: PrivateScope,
        generation: u128,
        network: &str,
        token: Option<&str>,
    ) -> bool {
        match scope {
            PrivateScope::Mail => token.is_none(),
            PrivateScope::Group => self.circle_dialog.active(generation, network, token),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    #[serde(default)]
    treasury: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    treasury_log: Vec<treasury::Withdrawal>,
    events: Vec<Event>,
    saved: BTreeSet<String>,
    blocked: BTreeSet<String>,
    reports: HashMap<String, String>,
    filters: Vec<String>,
    relays: Vec<String>,
    kubo: String,
    gateway: String,
    personalized: bool,
    auto_media: bool,
    #[serde(default)]
    managed_ipfs: Option<bool>,
    cursors: HashMap<String, sync::Cursor>,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            treasury: String::new(),
            treasury_log: vec![],
            events: vec![],
            saved: BTreeSet::new(),
            blocked: BTreeSet::new(),
            reports: HashMap::new(),
            filters: vec![],
            relays: vec![],
            kubo: "http://127.0.0.1:5001".into(),
            gateway: "http://127.0.0.1:8080".into(),
            personalized: false,
            auto_media: true,
            managed_ipfs: None,
            cursors: HashMap::new(),
        }
    }
}

#[derive(Deserialize, Copy, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PrivateScope {
    Mail,
    Group,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Request {
    PinTreasury {
        address: String,
        approved: bool,
    },
    Treasury {
        action: treasury::Action,
    },
    PinSplitPreview,
    PinReserve {
        post: String,
        area: String,
        replace: String,
    },
    PinPayment {
        order: String,
    },
    PinConfirm {
        id: String,
        total: u64,
        network: String,
        approved: bool,
    },
    CircleOpen {
        network: String,
        approved: bool,
    },
    CircleDeliveryStart {
        network: String,
        group_session: Option<String>,
        origin: String,
        approved: bool,
        mainnet_ack: bool,
    },
    CircleDeliverySync {
        network: String,
        group_session: Option<String>,
        delivery_session: String,
    },
    Circle {
        action: circles::Action,
        network: String,
        #[serde(default)]
        approved: bool,
        group_session: Option<String>,
        delivery_session: Option<String>,
    },
    Status,
    Open {
        password: String,
    },
    Close,
    Snapshot,
    Unread,
    MarkRead {
        height: u32,
        me: String,
        network: String,
    },
    Service {
        action: services::Action,
    },
    ZPulse,
    ZCards,
    ZEnableAtomic {
        approved: bool,
    },
    ZMarker {
        asset: String,
        listing: String,
    },
    ZSplitPreview {
        asset: String,
        listing: String,
    },
    ZSplitConfirm {
        id: String,
        approved: bool,
    },
    ZSplitCancel {
        id: String,
    },
    ZHistory,
    ZPayPreview {
        asset: String,
        order: String,
    },
    ZPayConfirm {
        id: String,
        approved: bool,
    },
    ZPayCancel {
        id: String,
    },
    ZReceipt {
        asset: String,
        order: String,
    },
    Sync,
    ChainPreview {
        kind: String,
        #[serde(default)]
        target: String,
        #[serde(default)]
        text: String,
        #[serde(default)]
        media: Vec<Media>,
        profile: Option<Profile>,
    },
    ChainConfirm {
        id: String,
        approved: bool,
    },
    ChainCancel {
        id: String,
    },
    Upload {
        data: String,
        public: bool,
    },
    Load {
        cid: String,
    },
    PrivateInline {
        // text = true/false seals a UTF-8/image input. Absent opens an i1 reference.
        data: String,
        text: Option<bool>,
        approved: bool,
        network: String,
        scope: PrivateScope,
        mainnet_ack: bool,
        group_session: Option<String>,
    },
    PrivateUpload {
        data: String,
        text: bool,
        approved: bool,
        network: String,
        scope: PrivateScope,
        mainnet_ack: bool,
        group_session: Option<String>,
    },
    PrivateLoad {
        reference: String,
        approved: bool,
        network: String,
        scope: PrivateScope,
        mainnet_ack: bool,
        group_session: Option<String>,
    },
    IpfsStatus,
    IpfsAuto,
    IpfsStart {
        approved: bool,
    },
    IpfsStop,
    KeepImage {
        target: String,
        index: usize,
        approved: bool,
    },
    Publish {
        kind: String,
        #[serde(default)]
        target: String,
        #[serde(default)]
        text: String,
        #[serde(default)]
        media: Vec<Media>,
        profile: Option<Profile>,
    },
    Save {
        target: String,
        enabled: bool,
    },
    Block {
        target: String,
        enabled: bool,
    },
    Report {
        target: String,
        text: String,
    },
    Configure {
        #[serde(default)]
        chain: Option<bool>,
        filters: Vec<String>,
        relays: Vec<String>,
        kubo: String,
        gateway: String,
        personalized: bool,
        auto_media: bool,
        #[cfg(all(windows, feature = "bundled-kubo"))]
        auto_share_public: Option<bool>,
    },
}

fn valid_profile(e: &Event) -> bool {
    if e.kind == "zbind" {
        return zmail::valid(e);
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
            .is_some_and(|(_, to, _)| super::valid_tip_address(network, to));
    }
    let Some(p) = &e.profile else { return true };
    let network = match e.network.as_str() {
        "mainnet" => Network::Mainnet,
        "testnet" => Network::Testnet,
        "regtest" => Network::Regtest,
        _ => return false,
    };
    if !p.tip.is_empty() && !super::valid_tip_address(network, &p.tip) {
        return false;
    }
    if p.mail.is_empty() {
        return true;
    }
    serde_json::from_str::<zecnero_wallet::mail_identity::IdentityCard>(&p.mail).is_ok_and(|card| {
        card.payload.network == e.network
            && zecnero_wallet::mail_identity::verify_card(&card).is_ok()
    })
}

fn set_member(set: &mut BTreeSet<String>, target: String, enabled: bool) -> Result<(), String> {
    if !valid_id(&target) {
        return Err("Invalid target".into());
    }
    if enabled {
        set.insert(target);
    } else {
        set.remove(&target);
    }
    Ok(())
}

impl Vault {
    // Only share a signed, visible attachment by event and index. A WebView
    // request cannot make the managed node pin an arbitrary CID.
    fn attachment(&self, target: &str, index: usize, approved: bool) -> Result<Media, String> {
        if !approved {
            return Err("Public sharing consent is required.".into());
        }
        let missing = "This post image is no longer available.";
        let events = self.visible();
        let post = events.iter().find(|e| e.id == target).ok_or(missing)?;
        if !matches!(post.kind.as_str(), "post" | "reply" | "repost")
            || self.data.blocked.contains(&post.author)
            || self.data.reports.contains_key(target)
            || events
                .iter()
                .any(|e| e.kind == "delete" && e.author == post.author && e.target == target)
        {
            return Err(missing.into());
        }
        post.media.get(index).cloned().ok_or_else(|| missing.into())
    }

    // Never route mail, arbitrary CIDs or drafts through public gateways.
    fn public_image(&self, cid: &str) -> bool {
        if !zsocial::validate_cid(cid) {
            return false;
        }
        let events = self.visible();
        events.iter().any(|e| {
            (e.media.iter().any(|m| m.cid == cid || m.thumb == cid)
                || e.profile
                    .as_ref()
                    .is_some_and(|p| p.avatar == cid || p.banner == cid))
                && !self.data.blocked.contains(&e.author)
                && !self.data.reports.contains_key(&e.id)
                && !events
                    .iter()
                    .any(|d| d.kind == "delete" && d.author == e.author && d.target == e.id)
        })
    }

    fn set_managed_ipfs(&mut self, enabled: bool) -> Result<(), String> {
        if self.data.managed_ipfs != Some(enabled) {
            let mut data = self.data.clone();
            data.managed_ipfs = Some(enabled);
            self.save(&data)?;
            self.data = data;
        }
        Ok(())
    }

    fn visible(&self) -> Vec<&Event> {
        if self.chain.enabled {
            self.chain.entries.iter().map(|r| &r.event).collect()
        } else {
            self.data.events.iter().collect()
        }
    }

    fn snapshot(&self) -> Value {
        let d = &self.data;
        let mut events = self.visible();
        events.retain(|e| promotion::displayed(e));
        events.sort_unstable_by(|a, b| (a.created, a.seq, &a.id).cmp(&(b.created, b.seq, &b.id)));
        // Inclusion height is node metadata, separate from the signed event.
        let mut heights = std::collections::BTreeMap::new();
        if self.chain.enabled {
            for row in &self.chain.entries {
                if let Some(height) = row.height.filter(|_| promotion::displayed(&row.event)) {
                    heights.insert(row.event.id.as_str(), height);
                }
            }
        }
        #[cfg(all(windows, feature = "bundled-kubo"))]
        let sharing = Some(!self.chain.no_auto_share);
        #[cfg(not(all(windows, feature = "bundled-kubo")))]
        let sharing: Option<bool> = None;
        json!({"me":self.me,"network":self.network,"events":events,"saved":d.saved,"blocked":d.blocked,
               "auto_share_public":sharing,
               "chain_heights":heights,"promotions":promotion::summary(self),
               "community_unread":self.unread_count(),
               "treasury_admin":cfg!(feature = "treasury-admin"),
               "reports":d.reports.keys().collect::<Vec<_>>(),"filters":d.filters,"relays":d.relays,
               "kubo":d.kubo,"gateway":d.gateway,"auto_media":d.auto_media,"personalized":d.personalized,
               "chain":self.chain.enabled, "chain_height":self.chain.height(), "chain_tip":self.chain.tip,
               "chain_blocks":self.chain.blocks(), "chain_first":self.chain.first(),
               "chain_floor":self.chain.floor(), "chain_limited":self.chain.limited(),
               "chain_remaining": self.chain.remaining(), "chain_pending":self.chain.ids(false),
               "chain_ids":self.chain.ids(true), "zid":zid::summary(self),
               "pending":if self.chain.enabled {0} else {sync::pending(d,&self.me)}})
    }

    fn publish(&self, draft: Draft) -> Result<Event, String> {
        if draft.kind.starts_with('z') && !self.chain.enabled {
            return Err("Z identity needs on-chain mode".into());
        }
        let events = self.visible();
        let latest = self
            .data
            .events
            .iter()
            .chain(self.chain.entries.iter().map(|r| &r.event))
            .filter(|e| e.author == self.me)
            .max_by_key(|e| e.seq);
        let seq = latest.map_or(0, |e| e.seq).max(self.chain.reserved) + 1;
        let created = zsocial::now().max(latest.map_or(0, |e| e.created));
        let e = Event::sign(&self.seed, &self.network, created, seq, draft)?;
        if !valid_profile(&e) {
            return Err("Invalid public identity card or shielded address".into());
        }
        if events.len() >= zsocial::MAX_EVENTS
            || events.iter().map(|e| e.wire_len()).sum::<usize>() + e.wire_len()
                > zsocial::MAX_BYTES
        {
            return Err("Community log full".into());
        }
        let deleted = |t: &Event| {
            events
                .iter()
                .any(|v| v.kind == "delete" && v.author == t.author && v.target == t.id)
        };
        match e.kind.as_str() {
            "delete" | "reply" | "reaction" | "repost" => {
                if self.chain.enabled && !self.chain.confirmed(&e.target) {
                    return Err("Wait for the original event to be mined".into());
                }
                let parent = events
                    .iter()
                    .find(|v| v.id == e.target)
                    .ok_or("Unknown post")?;
                if deleted(parent) {
                    return Err("Target was deleted".into());
                }
                if e.kind == "delete" {
                    if parent.author != e.author
                        || !matches!(
                            parent.kind.as_str(),
                            "post" | "reply" | "reaction" | "repost" | "profile"
                        )
                    {
                        return Err("Cannot delete this event".into());
                    }
                } else if !matches!(parent.kind.as_str(), "post" | "reply" | "repost") {
                    return Err("Not a post".into());
                }
                if e.kind == "reaction"
                    && events
                        .iter()
                        .filter(|v| v.author == self.me)
                        .filter(|v| v.kind == "reaction" && v.target == e.target)
                        .max_by_key(|v| v.seq)
                        .is_some_and(|v| !deleted(v))
                {
                    return Err("Already liked".into());
                }
            }
            "follow" | "unfollow" => {
                let following = events
                    .iter()
                    .filter(|v| v.author == self.me)
                    .filter(|v| {
                        v.target == e.target && matches!(v.kind.as_str(), "follow" | "unfollow")
                    })
                    .max_by_key(|v| v.seq)
                    .is_some_and(|v| v.kind == "follow");
                if following == (e.kind == "follow") {
                    return Err("Unchanged follow state".into());
                }
            }
            _ => {}
        }
        Ok(e)
    }

    fn update(&mut self, req: Request) -> Result<(), String> {
        let mut d = self.data.clone();
        let mut change_mode = None;
        #[cfg(all(windows, feature = "bundled-kubo"))]
        let mut change_sharing = None;
        match req {
            Request::Publish {
                kind,
                target,
                text,
                media,
                profile,
            } if !self.chain.enabled => d.events.push(self.publish(Draft {
                kind,
                target,
                text,
                media,
                profile,
            })?),
            Request::Save { target, enabled } => {
                if enabled && !self.visible().iter().any(|e| e.id == target) {
                    return Err("Unknown post".into());
                }
                set_member(&mut d.saved, target, enabled)?;
            }
            Request::Block { target, enabled } => {
                if target == self.me {
                    return Err("Cannot block yourself".into());
                }
                set_member(&mut d.blocked, target, enabled)?;
            }
            Request::Report { target, text } => {
                if text.len() > 500 || !self.visible().iter().any(|e| e.id == target) {
                    return Err("Invalid report".into());
                }
                d.reports.insert(target, text);
            }
            Request::Configure {
                chain,
                filters,
                relays,
                kubo,
                gateway,
                personalized,
                auto_media,
                #[cfg(all(windows, feature = "bundled-kubo"))]
                auto_share_public,
            } => {
                if relays.len() > 6 || filters.len() > 32 || filters.iter().any(|v| v.len() > 96) {
                    return Err("Too many relays or filters".into());
                }
                media::validate_endpoints(&kubo, &gateway)?;
                let mut origins = Vec::new();
                for url in relays {
                    let base = sync::origin(&url)?;
                    if !origins.contains(&base) {
                        origins.push(base)
                    }
                }
                d.cursors.retain(|url, _| origins.contains(url));
                for url in &origins {
                    d.cursors.entry(url.clone()).or_default();
                }
                d.filters = filters;
                d.relays = origins;
                d.kubo = kubo;
                d.gateway = gateway;
                d.personalized = personalized;
                d.auto_media = auto_media;
                change_mode = chain.filter(|enabled| *enabled != self.chain.enabled);
                #[cfg(all(windows, feature = "bundled-kubo"))]
                {
                    change_sharing = auto_share_public.filter(|on| *on == self.chain.no_auto_share);
                }
                self.quote.take();
                self.generation = rand::random();
            }
            _ => return Err("Invalid community change".into()),
        }
        self.save(&d)?;
        self.data = d;
        #[cfg(not(all(windows, feature = "bundled-kubo")))]
        let change_sharing: Option<bool> = None;
        if change_mode.is_some() || change_sharing.is_some() {
            let previous = self.chain.enabled;
            self.chain.enabled = change_mode.unwrap_or(previous);
            #[cfg(all(windows, feature = "bundled-kubo"))]
            if let Some(enabled) = change_sharing {
                self.chain.no_auto_share = !enabled;
            }
            if let Err(e) = self.save_index(&self.chain) {
                self.chain.enabled = previous;
                #[cfg(all(windows, feature = "bundled-kubo"))]
                if let Some(enabled) = change_sharing {
                    self.chain.no_auto_share = enabled;
                }
                return Err(e);
            }
        }
        Ok(())
    }
}

struct Reset<'a>(&'a AtomicBool);
impl Drop for Reset<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release)
    }
}

// Always release the vault lock before waiting on a wallet operation.
fn discard(app: &App, quote: Option<chain::Quote>) {
    if let Some(q) = quote {
        if let Ok(mut wallet) = super::lock_for(&app.wallet, super::WALLET_WAIT) {
            if let Some(w) = wallet.as_mut() {
                w.mail_discard_preview(q.id());
            }
        }
    }
}

pub(super) fn run(app: &App, mut req: Request) -> Result<Value, String> {
    if !cfg!(feature = "treasury-admin") && matches!(&req, Request::Treasury { .. }) {
        return Err("Treasury administration is unavailable in this build".into());
    }
    if matches!(&req, Request::ChainPreview{kind,..}|Request::Publish{kind,..} if kind.starts_with("pin"))
    {
        return Err("Use the dedicated paid pin review".into());
    }
    let epoch = app.mail_epoch.load(Ordering::SeqCst);
    let hpke_epoch = app.mail_hpke_epoch.load(Ordering::SeqCst);
    let state = super::status(app);
    if state.network != Network::Regtest && matches!(&req, Request::PinTreasury { .. }) {
        return Err("The community treasury is fixed in this build".into());
    }
    if !state.unlocked || state.needs_backup {
        return Err("The wallet is locked.".into());
    }
    let network = match state.network {
        Network::Mainnet => "mainnet",
        Network::Testnet => "testnet",
        Network::Regtest => "regtest",
    };
    let session = &app.social;
    let dir = app.config_dir.join("community-v1");
    let path = dir.join(format!("{network}.vault"));
    // Never accept a private address book entry as a public profile.
    if let Request::Publish {
        profile: Some(p), ..
    }
    | Request::ChainPreview {
        profile: Some(p), ..
    } = &mut req
    {
        if !p.mail.is_empty() {
            let wallet = super::lock_for(&app.wallet, super::WALLET_WAIT)?;
            let own = wallet
                .as_ref()
                .ok_or(LOCKED)?
                .mail_identity_get()
                .map_err(|_| "Cannot read public card")?
                .ok_or("Create a ZecMail identity first")?;
            let requested: Value =
                serde_json::from_str(&p.mail).map_err(|_| "Invalid public card")?;
            if requested != serde_json::to_value(&own).map_err(|_| "Invalid public card")? {
                return Err("Only your own public identity card can be linked".into());
            }
            p.mail = serde_json::to_string(&own).map_err(|_| "Invalid public card")?;
        }
    }
    let mut guard = lock(&session.vault);
    if app.mail_epoch.load(Ordering::SeqCst) != epoch || !app.unlocked.load(Ordering::SeqCst) {
        return Err(LOCKED.into());
    }
    match req {
        Request::Status => {
            return Ok(
                json!({"exists":path.try_exists().map_err(|_|"Community storage unavailable")?,"network":network,
                    "supports_auto_share_public":cfg!(all(windows, feature="bundled-kubo"))}),
            )
        }
        Request::PrivateInline {
            data,
            text,
            approved,
            network: reviewed,
            scope,
            mainnet_ack,
            group_session,
        } => {
            let data = Zeroizing::new(data);
            ipfs::Backend::attachment_consent(network, &reviewed, approved, mainnet_ack)?;
            // Local mail needs no community account, vault, IPFS daemon or gateway.
            let generation = match scope {
                PrivateScope::Mail => {
                    if network == "mainnet" && hpke_epoch % 2 != 1 {
                        return Err("Enable HPKE for this Mainnet wallet session first.".into());
                    }
                    None
                }
                PrivateScope::Group => Some(
                    guard
                        .as_ref()
                        .filter(|v| v.network == network)
                        .ok_or(LOCKED)?
                        .generation,
                ),
            };
            drop(guard);
            let active = || {
                app.mail_epoch.load(Ordering::SeqCst) == epoch
                    && app.unlocked.load(Ordering::SeqCst)
                    && match generation {
                        None => {
                            group_session.is_none()
                                && app.mail_hpke_epoch.load(Ordering::SeqCst) == hpke_epoch
                        }
                        Some(g) => {
                            session.active(g)
                                && session.attachment_scope(
                                    scope,
                                    g,
                                    network,
                                    group_session.as_deref(),
                                )
                        }
                    }
            };
            if !active() {
                return Err(LOCKED.into());
            }
            let result = ipfs::Backend::private_inline(network, &data, text)?;
            return if active() {
                Ok(result)
            } else {
                Err(LOCKED.into())
            };
        }
        Request::Close => {
            session.clear_reader();
            session.circle_dialog.clear();
            session.treasury.clear();
            session.circle_delivery.revoke(None);
            let quote = guard.take().and_then(|v| v.quote);
            *lock(&session.services) = services::Lab::default();
            lock(&session.peer_hint).take();
            let node = lock(&session.ipfs).take();
            drop(guard);
            drop(node);
            discard(app, quote);
            return Ok(Value::Null);
        }
        Request::Open { password } => {
            let password = Zeroizing::new(password);
            if guard.is_some() {
                return Err("Community already open".into());
            }
            let v = Vault::open(&path, network, &password)?;
            // Reconcile existing orders on upgrade, before accepting any
            // community action. Keep the wallet -> vault lock order.
            drop(guard);
            let mut wallet = super::lock_for(&app.wallet, super::WALLET_WAIT)?;
            let mut guard = lock(&session.vault);
            if app.mail_epoch.load(Ordering::SeqCst) != epoch
                || !app.unlocked.load(Ordering::SeqCst)
                || guard.is_some()
            {
                return Err(LOCKED.into());
            }
            let w = wallet
                .as_mut()
                .filter(|w| w.network() == state.network)
                .ok_or(LOCKED)?;
            chain::reconcile(w, &v, &v.chain)?;
            super::fill_view(&mut lock(&app.view), w);
            let result = v.snapshot();
            *guard = Some(v);
            return Ok(result);
        }
        _ => {}
    }
    let v = guard
        .as_mut()
        .filter(|v| v.network == network)
        .ok_or(LOCKED)?;
    let generation = v.generation;
    match req {
        Request::Snapshot => Ok(v.snapshot()),
        Request::Unread => Ok(v.unread_status()),
        Request::MarkRead {
            height,
            me,
            network,
        } => v.mark_read(height, &me, &network),
        Request::PinTreasury {
            address,
            approved: true,
        } if state.network == Network::Regtest => {
            if !address.is_empty() && !promotion::canonical(state.network, &address) {
                return Err("Expected a canonical Orchard-only treasury".into());
            }
            let mut d = v.data.clone();
            d.treasury = address;
            v.save(&d)?;
            v.data = d;
            let out = v.snapshot();
            let old = v.quote.take();
            drop(guard);
            discard(app, old);
            Ok(out)
        }
        Request::Treasury { action }
            if cfg!(feature = "treasury-admin") && state.network == Network::Mainnet =>
        {
            drop(guard);
            treasury::run(app, generation, action)
        }
        Request::PinSplitPreview => {
            drop(guard);
            zid::split_preview(app, generation, "@pin", "@pin")
        }
        Request::PinReserve {
            post,
            area,
            replace,
        } => {
            drop(guard);
            promotion::reserve(app, generation, state.network, post, area, replace)
        }
        Request::PinPayment { order } => {
            let e = promotion::payment(v, &order)?;
            drop(guard);
            chain::preview(app, state.network, generation, e)
        }
        Request::PinConfirm {
            id,
            total,
            network: reviewed,
            approved: true,
        } if reviewed == network && v.chain.enabled => {
            drop(guard);
            chain::confirm(app, state.network, generation, &id, Some(total))
        }
        Request::CircleOpen {
            network: reviewed,
            approved,
        } => session
            .circle_dialog
            .open(generation, network, &reviewed, approved)
            .map(Value::String),
        Request::CircleDeliveryStart {
            network: reviewed,
            group_session,
            origin,
            approved,
            mainnet_ack,
        } => {
            let dialog = group_session.as_deref();
            if network != reviewed || !session.circle_dialog.active(generation, network, dialog) {
                return Err(LOCKED.into());
            }
            let origin = circles::delivery::configure(v, &origin, approved, mainnet_ack)?;
            let grant = session
                .circle_delivery
                .issue(generation, network, dialog, origin);
            if app.mail_epoch.load(Ordering::SeqCst) != epoch
                || !session.circle_dialog.active(generation, network, dialog)
            {
                session.circle_delivery.revoke(Some(&grant));
                return Err(LOCKED.into());
            }
            Ok(Value::String(grant))
        }
        Request::CircleDeliverySync {
            network: reviewed,
            group_session,
            delivery_session,
        } => {
            let dialog = group_session.as_deref();
            let permission = || {
                session
                    .circle_delivery
                    .check(generation, network, dialog, &delivery_session)
            };
            let allowed = || {
                app.mail_epoch.load(Ordering::SeqCst) == epoch
                    && app.unlocked.load(Ordering::SeqCst)
                    && session.circle_dialog.active(generation, network, dialog)
                    && permission().is_ok()
            };
            if network != reviewed || !allowed() {
                return Err(LOCKED.into());
            }
            if session.circle_exchanging.swap(true, Ordering::AcqRel) {
                return Err("Private group delivery in progress".into());
            }
            let _reset = Reset(&session.circle_exchanging);
            let mut round = circles::delivery::Round::plan(v, permission()?)?;
            drop(guard);
            round.exchange(|| allowed() && session.active(generation));
            let guard = lock(&session.vault);
            let current = guard
                .as_ref()
                .filter(|v| v.generation == generation)
                .ok_or(LOCKED)?;
            round.merge(current, allowed)
        }
        Request::Circle {
            action,
            network: reviewed,
            approved,
            group_session,
            delivery_session,
        } => {
            let delivery = || {
                delivery_session
                    .as_deref()
                    .map(|t| {
                        session.circle_delivery.check(
                            generation,
                            network,
                            group_session.as_deref(),
                            t,
                        )
                    })
                    .transpose()
            };
            let origin = delivery()?;
            circles::run_local(v, &reviewed, approved, action, origin.as_deref(), || {
                app.mail_epoch.load(Ordering::SeqCst) == epoch
                    && session
                        .circle_dialog
                        .active(generation, network, group_session.as_deref())
                    && delivery().is_ok()
            })
        }
        Request::Service { action } => lock(&session.services).run(generation, action),
        Request::ZCards => Ok(zid::mail_cards(v)),
        Request::ZEnableAtomic { approved } => {
            if approved && !v.chain.enabled {
                return Err("Z identity needs on-chain mode".into());
            }
            v.atomic_enabled = approved;
            if !approved {
                let pay = v.z_quote.take();
                let split = v.z_split.take();
                let quote = v.quote.take();
                drop(guard);
                discard(app, quote);
                if let Ok(mut guard) = super::lock_for(&app.wallet, super::WALLET_WAIT) {
                    if let Some(w) = guard.as_mut() {
                        if let Some(q) = pay {
                            w.mail_discard_preview(&q.preview.id);
                        }
                        if let Some(q) = split {
                            w.mail_discard_preview(&q.preview.id);
                        }
                    }
                }
            }
            Ok(json!({"enabled":approved}))
        }
        Request::ZMarker { asset, listing } => {
            drop(guard);
            zid::marker(app, generation, &asset, &listing)
        }
        Request::ZSplitPreview { asset, listing } => {
            drop(guard);
            zid::split_preview(app, generation, &asset, &listing)
        }
        Request::ZSplitConfirm { id, approved } => {
            if !approved {
                return Err("Payment approval required".into());
            }
            drop(guard);
            zid::split_confirm(app, generation, &id)
        }
        Request::ZSplitCancel { id } => {
            if v.z_split.as_ref().is_some_and(|q| q.preview.id == id) {
                v.z_split.take();
                drop(guard);
                if let Ok(mut wallet) = super::lock_for(&app.wallet, super::WALLET_WAIT) {
                    if let Some(w) = wallet.as_mut() {
                        w.mail_discard_preview(&id);
                    }
                }
            }
            Ok(Value::Null)
        }
        Request::ZPulse => {
            drop(guard);
            zid::pulse(app, generation)
        }
        Request::ZHistory => {
            let mut next = v.chain.clone();
            next.full_z_history = true;
            v.save_index(&next)?;
            v.chain = next;
            Ok(v.snapshot())
        }
        Request::ZPayPreview { asset, order } => {
            drop(guard);
            zid::pay_preview(app, generation, &asset, &order)
        }
        Request::ZPayConfirm { id, approved } => {
            if !approved {
                return Err("Payment approval required".into());
            }
            drop(guard);
            zid::pay_confirm(app, generation, &id)
        }
        Request::ZPayCancel { id } => {
            if v.z_quote.as_ref().is_some_and(|q| q.preview.id == id) {
                v.z_quote.take();
                drop(guard);
                if let Ok(mut wallet) = super::lock_for(&app.wallet, super::WALLET_WAIT) {
                    if let Some(w) = wallet.as_mut() {
                        w.mail_discard_preview(&id);
                    }
                }
            }
            Ok(Value::Null)
        }
        Request::ZReceipt { asset, order } => {
            drop(guard);
            zid::receipt(app, generation, &asset, &order)
        }
        Request::IpfsStatus => {
            let mut node = lock(&session.ipfs);
            let running = node.as_mut().is_some_and(ipfs::Node::running);
            let mut result = ipfs::status(running);
            result["stopped"] = json!(node.is_some() && !running);
            result["autostart"] = json!(ipfs::automatic(&v.data) && network != "regtest");
            result["starting"] = json!(session.starting.load(Ordering::Acquire));
            result["public_images"] = json!(ipfs::defaults(&v.data));
            Ok(result)
        }
        Request::IpfsStart { approved: false } => Err("Public sharing consent is required.".into()),
        Request::IpfsStart { approved: true } | Request::IpfsAuto => {
            let automatic = matches!(req, Request::IpfsAuto);
            if automatic && (!ipfs::automatic(&v.data) || network == "regtest") {
                return Err("Automatic IPFS is disabled.".into());
            }
            if session.starting.swap(true, Ordering::AcqRel) {
                return Err(ipfs::STARTING.into());
            }
            let _reset = Reset(&session.starting);
            let mut current = lock(&session.ipfs);
            if current.as_mut().is_some_and(ipfs::Node::running) {
                return Ok(ipfs::status(true));
            }
            let previous = current.take();
            drop(current);
            drop(guard);
            drop(previous);
            let node = ipfs::Node::start(&dir.join("ipfs-v1").join(network), || {
                app.mail_epoch.load(Ordering::SeqCst) == epoch && session.active(generation)
            })?;
            let mut active = lock(&session.vault);
            if !active.as_ref().is_some_and(|v| v.generation == generation)
                || app.mail_epoch.load(Ordering::SeqCst) != epoch
            {
                drop(active);
                return Err(LOCKED.into());
            }
            if !automatic {
                active.as_mut().ok_or(LOCKED)?.set_managed_ipfs(true)?;
            }
            *lock(&session.ipfs) = Some(node);
            Ok(ipfs::status(true))
        }
        Request::IpfsStop => {
            if session.starting.load(Ordering::Acquire) {
                return Err(ipfs::STARTING.into());
            }
            v.set_managed_ipfs(false)?;
            let node = lock(&session.ipfs).take();
            drop(guard);
            drop(node);
            Ok(ipfs::status(false))
        }
        Request::KeepImage {
            target,
            index,
            approved,
        } => {
            let media = v.attachment(&target, index, approved)?;
            if session.saving.swap(true, Ordering::AcqRel) {
                return Err("Image sharing is already in progress.".into());
            }
            let _reset = Reset(&session.saving);
            let backend = ipfs::backend(session, &v.data)?;
            drop(guard);
            let bytes = backend.keep(&dir.join("media").join(network), &media)?;
            Ok(json!({"bytes":bytes}))
        }
        Request::ChainPreview {
            kind,
            target,
            text,
            media,
            profile,
        } if v.chain.enabled => {
            if kind == "zsettle2" {
                return Err("A verified purchase transaction is required".into());
            }
            let event = v.publish(Draft {
                kind,
                target,
                text,
                media,
                profile,
            })?;
            drop(guard);
            chain::preview(app, state.network, generation, event)
        }
        Request::ChainCancel { id } => {
            if v.quote.as_ref().is_some_and(|q| q.id() == id) {
                let quote = v.quote.take();
                drop(guard);
                discard(app, quote);
            }
            Ok(Value::Null)
        }
        Request::ChainConfirm { id, approved } if v.chain.enabled => {
            if !approved {
                return Err("Explicit chain publication approval required".into());
            }
            drop(guard);
            chain::confirm(app, state.network, generation, &id, None)
        }
        Request::Upload { data, public } => {
            if !public {
                return Err("Public image consent is required".into());
            }
            let backend = ipfs::backend(session, &v.data)?;
            drop(guard);
            Ok(json!(backend.upload(&data)?))
        }
        Request::Load { cid } => {
            let public = network != "regtest" && ipfs::defaults(&v.data) && v.public_image(&cid);
            let backend = ipfs::backend(session, &v.data);
            drop(guard);
            let cache = dir.join("media").join(network);
            let result = if public {
                media::load_public(backend.ok().as_ref(), &cache, &cid)
            } else {
                backend?.load(&cache, &cid)
            };
            Ok(Value::String(result?))
        }
        Request::PrivateUpload {
            data,
            text,
            approved,
            network: reviewed,
            scope,
            mainnet_ack,
            group_session,
        } => {
            let data = Zeroizing::new(data);
            ipfs::Backend::attachment_consent(network, &reviewed, approved, mainnet_ack)?;
            let allowed =
                || session.attachment_scope(scope, generation, network, group_session.as_deref());
            if !allowed() {
                return Err(LOCKED.into());
            }
            let hpke = network == "mainnet" && scope == PrivateScope::Mail;
            if hpke && hpke_epoch % 2 != 1 {
                return Err("Enable HPKE for this Mainnet wallet session first.".into());
            }
            let backend = ipfs::backend(session, &v.data)?;
            drop(guard);
            let active = || {
                app.mail_epoch.load(Ordering::SeqCst) == epoch
                    && session.active(generation)
                    && (!hpke || app.mail_hpke_epoch.load(Ordering::SeqCst) == hpke_epoch)
                    && allowed()
            };
            let reference = backend.private_upload(network, &data, text, active)?;
            if !active() {
                return Err(LOCKED.into());
            }
            Ok(Value::String(reference))
        }
        Request::PrivateLoad {
            reference,
            approved,
            network: reviewed,
            scope,
            mainnet_ack,
            group_session,
        } => {
            let reference = Zeroizing::new(reference);
            ipfs::Backend::attachment_consent(network, &reviewed, approved, mainnet_ack)?;
            let allowed =
                || session.attachment_scope(scope, generation, network, group_session.as_deref());
            if !allowed() {
                return Err(LOCKED.into());
            }
            let hpke = network == "mainnet" && scope == PrivateScope::Mail;
            if hpke && hpke_epoch % 2 != 1 {
                return Err("Enable HPKE for this Mainnet wallet session first.".into());
            }
            let backend = ipfs::backend(session, &v.data)?;
            drop(guard);
            let active = || {
                app.mail_epoch.load(Ordering::SeqCst) == epoch
                    && session.active(generation)
                    && (!hpke || app.mail_hpke_epoch.load(Ordering::SeqCst) == hpke_epoch)
                    && allowed()
            };
            if !active() {
                return Err(LOCKED.into());
            }
            let content = backend.private_load(network, &reference)?;
            if !active() {
                return Err(LOCKED.into());
            }
            Ok(content)
        }
        Request::Sync => {
            if v.chain.enabled {
                if let Some(progress) = lock(&session.history).take(generation) {
                    return Ok(progress);
                }
            }
            if session.syncing.swap(true, Ordering::AcqRel) {
                return Err("Community sync in progress".into());
            }
            let _reset = Reset(&session.syncing);
            if v.chain.enabled {
                let cursor = v.chain.cursor.clone();
                drop(guard);
                return chain::scan(app, state.network, generation, cursor);
            }
            let mut round = sync::Round::plan(v);
            drop(guard);
            round.exchange(|| session.active(generation));
            let mut guard = lock(&session.vault);
            let current = guard
                .as_mut()
                .filter(|v| v.generation == generation)
                .ok_or(LOCKED)?;
            Ok(json!(round.merge(current)?))
        }
        _ => {
            let quote = if matches!(req, Request::Configure { .. }) {
                session.clear_reader();
                v.quote.take()
            } else {
                None
            };
            let result = v.update(req).map(|_| v.snapshot());
            if !v.chain.enabled {
                lock(&session.peer_hint).take();
            }
            drop(guard);
            discard(app, quote);
            result
        }
    }
}

// Keep existing encrypted archive support, but do not expose the withdrawn
// simulator or group operations to a WebView (including a stale one).
fn retired(req: &Request) -> bool {
    matches!(
        req,
        Request::Service { .. }
            | Request::CircleOpen { .. }
            | Request::CircleDeliveryStart { .. }
            | Request::CircleDeliverySync { .. }
            | Request::Circle { .. }
            | Request::PrivateInline {
                scope: PrivateScope::Group,
                ..
            }
            | Request::PrivateLoad {
                scope: PrivateScope::Group,
                ..
            }
            | Request::PrivateUpload {
                scope: PrivateScope::Group,
                ..
            }
    )
}

#[tauri::command]
pub(crate) async fn community(app: State<'_, AppState>, req: Request) -> Result<Value, String> {
    if retired(&req) {
        return Err("This feature is unavailable in this build.".into());
    }
    blocking(&app, move |app| {
        let check = matches!(
            &req,
            Request::Open { .. }
                | Request::Configure { .. }
                | Request::Snapshot
                | Request::Unread
                | Request::Sync
                | Request::ZHistory
        );
        #[cfg(all(windows, feature = "bundled-kubo"))]
        let share = check || matches!(&req, Request::IpfsStart {..} | Request::IpfsAuto);
        let result = run(app, req)?;
        if check {
            history::start(app);
        }
        #[cfg(all(windows, feature = "bundled-kubo"))]
        if share {
            autoshare::start(app);
        }
        Ok(result)
    })
    .await
}

#[cfg(test)]
mod tests;
