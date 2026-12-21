//! Tauri boundary. Only opaque order identifiers, funding commitments
//! and deadlines enter the encrypted wallet for V2 protection. The only
//! permitted public link to mail is an explicitly selected signed public card.
mod chain;
mod circles;
mod ipfs;
mod media;
mod peers;
mod services;
mod sync;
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
use vault::Vault;
use zeroize::Zeroizing;
use zsocial::{valid_id, Draft, Event, Media, Profile};

const LOCKED: &str = "Community locked";

#[derive(Default)]
pub(super) struct Session {
    vault: Mutex<Option<Vault>>,
    circle_dialog: circles::Dialog,
    services: Mutex<services::Lab>,
    syncing: AtomicBool,
    peer_hint: Mutex<Option<peers::Hint>>,
    ipfs: Mutex<Option<ipfs::Node>>,
    starting: AtomicBool,
    saving: AtomicBool,
}
impl Session {
    pub(super) fn clear(&self) {
        lock(&self.vault).take();
        self.circle_dialog.clear();
        *lock(&self.services) = services::Lab::default();
        lock(&self.peer_hint).take();
        self.stop_ipfs();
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
    fn attachment_scope(&self, scope: PrivateScope, generation: u128, network: &str, token: Option<&str>) -> bool {
        match scope {
            PrivateScope::Mail => token.is_none(),
            PrivateScope::Group => self.circle_dialog.active(generation, network, token),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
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
    cursors: HashMap<String, sync::Cursor>,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            events: vec![],
            saved: BTreeSet::new(),
            blocked: BTreeSet::new(),
            reports: HashMap::new(),
            filters: vec![],
            relays: vec![],
            kubo: "http://127.0.0.1:5001".into(),
            gateway: "http://127.0.0.1:8080".into(),
            personalized: false,
            auto_media: false,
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
    CircleOpen {
        network: String,
        approved: bool,
    },
    CircleClose {
        group_session: String,
    },
    Circle {
        action: circles::Action,
        network: String,
        #[serde(default)]
        approved: bool,
        group_session: Option<String>,
    },
    Status,
    Open {
        password: String,
    },
    Close,
    Snapshot,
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
            .text
            .split_once('|')
            .is_some_and(|(_, to)| super::valid_tip_address(network, to));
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
        events.sort_unstable_by(|a, b| (a.created, a.seq, &a.id).cmp(&(b.created, b.seq, &b.id)));
        // Inclusion height is node metadata, separate from the signed event.
        let mut heights = std::collections::BTreeMap::new();
        if self.chain.enabled {
            for row in &self.chain.entries {
                if let Some(height) = row.height {
                    heights.insert(row.event.id.as_str(), height);
                }
            }
        }
        json!({"me":self.me,"network":self.network,"events":events,"saved":d.saved,"blocked":d.blocked,
               "chain_heights":heights,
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
                self.quote.take();
                self.generation = rand::random();
            }
            _ => return Err("Invalid community change".into()),
        }
        self.save(&d)?;
        self.data = d;
        if let Some(enabled) = change_mode {
            self.chain.enabled = enabled;
            if let Err(e) = self.save_index(&self.chain) {
                self.chain.enabled = !enabled;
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
    let epoch = app.mail_epoch.load(Ordering::SeqCst);
    let hpke_epoch = app.mail_hpke_epoch.load(Ordering::SeqCst);
    let state = super::status(app);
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
                json!({"exists":path.try_exists().map_err(|_|"Community storage unavailable")?,"network":network}),
            )
        }
        Request::Close => {
            session.circle_dialog.clear();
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
                || !app.unlocked.load(Ordering::SeqCst) || guard.is_some()
            {
                return Err(LOCKED.into());
            }
            let w = wallet.as_mut().filter(|w| w.network() == state.network).ok_or(LOCKED)?;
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
        Request::CircleOpen { network: reviewed, approved } => {
            session.circle_dialog.open(generation, network, &reviewed, approved).map(Value::String)
        }
        Request::Circle { action, network: reviewed, approved, group_session } => {
            circles::run_authorized(v, &reviewed, approved, action, || {
                app.mail_epoch.load(Ordering::SeqCst) == epoch
                    && session.circle_dialog.active(generation, network, group_session.as_deref())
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
            Ok(result)
        }
        Request::IpfsStart { approved } => {
            if !approved {
                return Err("Public sharing consent is required.".into());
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
            let active = lock(&session.vault);
            if !active.as_ref().is_some_and(|v| v.generation == generation)
                || app.mail_epoch.load(Ordering::SeqCst) != epoch
            {
                drop(active);
                return Err(LOCKED.into());
            }
            *lock(&session.ipfs) = Some(node);
            Ok(ipfs::status(true))
        }
        Request::IpfsStop => {
            if session.starting.load(Ordering::Acquire) {
                return Err(ipfs::STARTING.into());
            }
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
            chain::confirm(app, state.network, generation, &id)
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
            let backend = ipfs::backend(session, &v.data)?;
            drop(guard);
            Ok(Value::String(
                backend.load(&dir.join("media").join(network), &cid)?,
            ))
        }
        Request::PrivateUpload { data, text, approved, network: reviewed, scope, mainnet_ack, group_session } => {
            let data = Zeroizing::new(data);
            ipfs::Backend::attachment_consent(network, &reviewed, approved, mainnet_ack)?;
            let allowed = || session.attachment_scope(scope, generation, network, group_session.as_deref());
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
                app.mail_epoch.load(Ordering::SeqCst) == epoch && session.active(generation)
                    && (!hpke || app.mail_hpke_epoch.load(Ordering::SeqCst) == hpke_epoch)
                    && allowed()
            };
            let reference = backend.private_upload(network, &data, text, active)?;
            if !active() {
                return Err(LOCKED.into());
            }
            Ok(Value::String(reference))
        }
        Request::PrivateLoad { reference, approved, network: reviewed, scope, mainnet_ack, group_session } => {
            let reference = Zeroizing::new(reference);
            ipfs::Backend::attachment_consent(network, &reviewed, approved, mainnet_ack)?;
            let allowed = || session.attachment_scope(scope, generation, network, group_session.as_deref());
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
                app.mail_epoch.load(Ordering::SeqCst) == epoch && session.active(generation)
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

#[tauri::command]
pub(crate) async fn community(app: State<'_, AppState>, req: Request) -> Result<Value, String> {
    // Closing only takes the short-lived grant lock, never the MLS vault or
    // a worker slot. An old dialog cannot revoke a newly granted token.
    if let Request::CircleClose { group_session } = &req {
        app.social.circle_dialog.close(group_session);
        return Ok(Value::Null);
    }
    let epoch = app.mail_epoch.load(Ordering::SeqCst);
    blocking(&app, move |app| {
        if matches!(&req, Request::CircleOpen { .. }) && app.mail_epoch.load(Ordering::SeqCst) != epoch {
            return Err(LOCKED.into());
        }
        run(app, req)
    }).await
}

#[cfg(test)]
mod tests;
