//! Manual by default. Sealed relay delivery has its own per-dialog grant.
//! No chain, wallet spending or shared MLS sending states.
//! Only authenticated MLS messages contribute incoming transcript entries.
//! Apply each packet to a disposable storage snapshot; publish it only after
//! every signature, membership check and the encrypted atomic write succeeds.
use super::Vault;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use openmls::prelude::{
    BasicCredential, Ciphersuite, ContentType, CredentialType, CredentialWithKey, GroupId,
    KeyPackage, KeyPackageIn, MlsGroup, MlsGroupCreateConfig, MlsGroupJoinConfig, MlsMessageBodyIn,
    MlsMessageIn, MlsMessageOut, OpenMlsProvider, ProcessedMessageContent, ProtocolVersion, Sender,
    StagedWelcome,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto as Provider;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
};
use tls_codec::{Deserialize as _, Serialize as _};
use zecnero_wallet::mail_crypto as hpke;
use zeroize::{Zeroize, Zeroizing};
pub(super) mod delivery;
const BAD: &str = "Invalid, stale or unauthorized group packet";
const LIMIT: &str = "Private group limit reached";
const FAIL: &str = "MLS operation failed. Check delivery order and group membership.";
const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519;
const CAP: usize = 256 * 1024;
type R<T> = Result<T, String>;
fn require(ok: bool) -> R<()> {
    if ok {
        Ok(())
    } else {
        Err(BAD.into())
    }
}
fn encode<T: Serialize>(v: &T) -> R<Vec<u8>> {
    serde_json::to_vec(v).map_err(|_| BAD.into())
}
fn decode<T: DeserializeOwned>(v: &[u8]) -> R<T> {
    serde_json::from_slice(v).map_err(|_| BAD.into())
}
fn un64(s: &str) -> R<Vec<u8>> {
    B64.decode(s).map_err(|_| BAD.into())
}
fn fresh() -> String {
    hex::encode(rand::random::<[u8; 32]>())
}

/// One live Mainnet dialog per open community. Never persisted or included
/// in packets. A separate lock lets dismissal revoke an in-flight operation
/// even while MLS is processing a disposable copy under the vault mutex.
#[derive(Default)]
pub(super) struct Dialog(Mutex<Option<(u128, Zeroizing<String>)>>);

impl Dialog {
    pub(super) fn open(
        &self,
        generation: u128,
        current: &str,
        reviewed: &str,
        approved: bool,
    ) -> R<String> {
        require(approved && current == "mainnet" && reviewed == current)?;
        let token = fresh();
        *super::lock(&self.0) = Some((generation, Zeroizing::new(token.clone())));
        Ok(token)
    }

    pub(super) fn active(&self, generation: u128, network: &str, token: Option<&str>) -> bool {
        match network {
            "mainnet" => super::lock(&self.0)
                .as_ref()
                .is_some_and(|(g, expected)| *g == generation && token == Some(expected.as_str())),
            "testnet" | "regtest" => token.is_none(),
            _ => false,
        }
    }

    pub(super) fn close(&self, token: &str) {
        let mut current = super::lock(&self.0);
        if current
            .as_ref()
            .is_some_and(|(_, active)| active.as_str() == token)
        {
            current.take();
        }
    }

    pub(super) fn clear(&self) {
        super::lock(&self.0).take();
    }
}

fn id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn clean(s: &str, n: usize) -> bool {
    s.len() <= n
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
fn packed<T: Serialize>(v: &T) -> R<String> {
    let packet = format!("ZMC1.{}", B64.encode(encode(v)?));
    require(packet.len() <= CAP)?;
    Ok(packet)
}
fn unpack<T: DeserializeOwned>(s: &str, max: usize) -> R<T> {
    require(s.len() <= max)?;
    decode(&un64(s.strip_prefix("ZMC1.").ok_or(BAD)?)?)
}
fn wire(m: &MlsMessageOut) -> R<String> {
    Ok(B64.encode(m.tls_serialize_detached().map_err(|_| FAIL)?))
}
fn msg(s: &str) -> R<MlsMessageIn> {
    MlsMessageIn::tls_deserialize_exact(un64(s)?).map_err(|_| BAD.into())
}
fn group_id(g: &MlsGroup) -> String {
    hex::encode(g.group_id().as_slice())
}
fn roster(g: &MlsGroup) -> R<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for m in g.members() {
        require(
            m.signature_key.len() == 32
                && m.credential.credential_type() == CredentialType::Basic
                && m.credential.serialized_content() == m.signature_key
                && out.insert(hex::encode(m.signature_key)),
        )?;
    }
    require(out.len() <= 24)?;
    Ok(out)
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Action {
    List,
    Last,
    Card,
    Create {
        name: String,
        about: String,
        avatar: String,
        invite_all: bool,
        approved: bool,
    },
    Invite {
        group: String,
        card: String,
    },
    Import {
        packet: String,
        #[serde(default)]
        approve_request: bool,
    },
    Answer {
        id: String,
        accept: bool,
    },
    Revoke {
        id: String,
    },
    Remove {
        group: String,
        member: String,
    },
    Role {
        group: String,
        member: String,
        admin: bool,
    },
    Send {
        group: String,
        body: String,
        reply: String,
    },
    Mute {
        group: String,
        value: bool,
    },
    Read {
        group: String,
    },
    Leave {
        group: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signed<T> {
    author: String,
    data: T,
    sig: String,
}
impl<T: Serialize> Signed<T> {
    fn check(&self, net: &str, domain: &str) -> R<()> {
        require(id(&self.author))?;
        UnparsedPublicKey::new(&ED25519, hex::decode(&self.author).map_err(|_| BAD)?)
            .verify(
                &encode(&("ZMC1", net, domain, &self.author, &self.data))?,
                &un64(&self.sig)?,
            )
            .map_err(|_| BAD.into())
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Card {
    hpke: [u8; 32],
    package: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Invitation {
    id: String,
    group: String,
    name: String,
    from: String,
    to: String,
    expires: u64,
    channel: [u8; 32],
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    id: String,
    group: String,
    who: String,
    expires: u64,
    card: String,
    // Local only. Old sidecars have no fingerprint for the outbound packet.
    #[serde(default)]
    output_hash: String,
}
fn output_hash(packet: &str) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, packet.as_bytes()).as_ref())
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Direct {
    Offer(Invitation),
    Answer {
        id: String,
        group: String,
        accept: bool,
    },
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Packet {
    Private {
        key: [u8; 32],
        data: String,
    },
    Mls {
        group: String,
        commit: String,
        welcome: String,
        content: String,
    },
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Info {
    name: String,
    about: String,
    avatar: String,
    invite_all: bool,
    owner: String,
    admins: BTreeSet<String>,
    revision: u64,
}
impl Info {
    fn check(&self) -> R<()> {
        require(
            clean(&self.name, 80)
                && !self.name.trim().is_empty()
                && clean(&self.about, 500)
                && clean(&self.avatar, 24)
                && id(&self.owner)
                && !self.admins.contains(&self.owner),
        )
    }
    fn inviter(&self, who: &str) -> bool {
        self.owner == who || self.invite_all || self.admins.contains(who)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Post {
    id: String,
    body: String,
    reply: String,
}
impl Post {
    fn check(&self) -> R<()> {
        require(
            id(&self.id)
                && (self.reply.is_empty() || id(&self.reply))
                && !self.body.trim().is_empty()
                && self.body.len() <= 4096,
        )
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Payload {
    Info(Info),
    Chat(Post),
    Request(String),
    Leave,
}
#[derive(Serialize, Deserialize)]
struct Group {
    info: Info,
    muted: bool,
    unread: u32,
    messages: Vec<Value>,
}
impl Group {
    fn new(info: Info) -> Self {
        Self {
            info,
            muted: false,
            unread: 0,
            messages: vec![],
        }
    }
    fn record(&mut self, author: &str, post: Post, epoch: u64, received: bool) -> R<()> {
        post.check()?;
        require(!self.messages.iter().any(|m| m["id"] == post.id))?;
        if self.messages.len() >= 2000 {
            return Err(LIMIT.into());
        }
        self.messages.push(
            json!({"id":post.id,"author":author,"epoch":epoch,"body":post.body,"reply":post.reply}),
        );
        if received {
            self.unread = self.unread.saturating_add(1);
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Store {
    version: u8,
    sign: [u8; 32],
    channel: [u8; 32],
    groups: BTreeMap<String, Group>,
    pending: BTreeMap<String, Pending>,
    incoming: BTreeMap<String, Invitation>,
    accepted: BTreeMap<String, Invitation>,
    seen: BTreeMap<String, u64>,
    // MLS consumes a joiner's KeyPackage when they process the Welcome.
    // Never add a phantom member by issuing a second Welcome with it.
    #[serde(default)]
    consumed_cards: BTreeMap<String, u64>,
    #[serde(default)]
    delivery: delivery::State,
    mls: Vec<(String, String)>,
    last: String,
}
impl Drop for Store {
    fn drop(&mut self) {
        self.sign.zeroize();
        self.channel.zeroize();
        for (_, v) in &mut self.mls {
            v.zeroize();
        }
    }
}
impl Store {
    fn new() -> Self {
        Self {
            version: 1,
            sign: rand::random(),
            channel: rand::random(),
            groups: BTreeMap::new(),
            pending: BTreeMap::new(),
            incoming: BTreeMap::new(),
            accepted: BTreeMap::new(),
            seen: BTreeMap::new(),
            consumed_cards: BTreeMap::new(),
            delivery: delivery::State::default(),
            mls: vec![],
            last: String::new(),
        }
    }
    fn finish_offer(&mut self, id: &str) -> R<Pending> {
        let pending = self.pending.remove(id).ok_or(BAD)?;
        // A later message or a membership update from another group must
        // remain recoverable. For legacy offers only clear a private packet.
        if pending.output_hash == output_hash(&self.last)
            || (pending.output_hash.is_empty()
                && matches!(
                    unpack::<Packet>(&self.last, CAP),
                    Ok(Packet::Private { .. })
                ))
        {
            self.last.clear();
        }
        Ok(pending)
    }
    fn open(&self) -> R<Provider> {
        require(self.version == 1)?;
        let p = Provider::default();
        {
            let mut map = p.storage().values.write().map_err(|_| FAIL)?;
            for (k, v) in &self.mls {
                require(map.insert(un64(k)?, un64(v)?).is_none())?;
            }
        }
        Ok(p)
    }
    fn persist(&mut self, p: &Provider) -> R<()> {
        let mut map = p.storage().values.write().map_err(|_| FAIL)?;
        if map.len() > 4096 {
            return Err(LIMIT.into());
        }
        for (_, v) in &mut self.mls {
            v.zeroize();
        }
        self.mls = map
            .drain()
            .map(|(k, mut v)| {
                let s = B64.encode(&v);
                v.zeroize();
                (B64.encode(k), s)
            })
            .collect();
        Ok(())
    }
}
struct Client<'a> {
    s: &'a mut Store,
    p: Provider,
    net: &'a str,
    me: String,
    sign: Ed25519KeyPair,
    key: SignatureKeyPair,
    destinations: Vec<(delivery::Mailbox, bool)>,
    online: bool,
    now: u64,
}
impl<'a> Client<'a> {
    fn open(s: &'a mut Store, net: &'a str, now: u64) -> R<Self> {
        let sign = Ed25519KeyPair::from_seed_unchecked(&s.sign).map_err(|_| FAIL)?;
        let me = hex::encode(sign.public_key());
        let key = SignatureKeyPair::from_raw(
            SUITE.signature_algorithm(),
            s.sign.to_vec(),
            sign.public_key().as_ref().to_vec(),
        );
        Ok(Self {
            p: s.open()?,
            s,
            net,
            me,
            sign,
            key,
            destinations: Vec::new(),
            online: false,
            now,
        })
    }
    fn cred(&self) -> CredentialWithKey {
        CredentialWithKey {
            credential: BasicCredential::new(self.key.to_public_vec()).into(),
            signature_key: self.key.public().into(),
        }
    }
    fn sign<T: Serialize>(&self, domain: &str, data: T) -> R<Signed<T>> {
        let sig = B64.encode(
            self.sign
                .sign(&encode(&("ZMC1", self.net, domain, &self.me, &data))?),
        );
        Ok(Signed {
            author: self.me.clone(),
            data,
            sig,
        })
    }
    fn card(&self) -> R<String> {
        let kp = KeyPackage::builder()
            .build(SUITE, &self.p, &self.key, self.cred())
            .map_err(|_| FAIL)?;
        packed(
            &self.sign(
                "card",
                Card {
                    hpke: hpke::public_key(&self.s.channel),
                    package: B64.encode(
                        kp.key_package()
                            .tls_serialize_detached()
                            .map_err(|_| FAIL)?,
                    ),
                },
            )?,
        )
    }
    fn verify_card(&self, card: &str) -> R<(Signed<Card>, KeyPackage)> {
        let c: Signed<Card> = unpack(card, 8192)?;
        c.check(self.net, "card")?;
        let kp = KeyPackageIn::tls_deserialize_exact(un64(&c.data.package)?)
            .map_err(|_| BAD)?
            .validate(self.p.crypto(), ProtocolVersion::Mls10)
            .map_err(|_| BAD)?;
        require(
            kp.ciphersuite() == SUITE
                && !kp.last_resort()
                && kp.life_time().has_acceptable_range()
                && kp.life_time().not_after() > self.now
                && !self.s.consumed_cards.contains_key(&self.card_ref(&kp)?)
                && kp.leaf_node().credential().credential_type() == CredentialType::Basic
                && hex::encode(kp.leaf_node().signature_key().as_slice()) == c.author
                && hex::encode(kp.leaf_node().credential().serialized_content()) == c.author,
        )?;
        Ok((c, kp))
    }
    fn card_ref(&self, kp: &KeyPackage) -> R<String> {
        Ok(hex::encode(
            kp.hash_ref(self.p.crypto()).map_err(|_| FAIL)?.as_slice(),
        ))
    }
    fn group(&self, k: &str) -> R<MlsGroup> {
        let room = self.s.groups.get(k).ok_or(BAD)?;
        require(id(k))?;
        let g = MlsGroup::load(
            self.p.storage(),
            &GroupId::from_slice(&hex::decode(k).map_err(|_| BAD)?),
        )
        .map_err(|_| FAIL)?
        .ok_or(FAIL)?;
        // Bind the local transcript and our signing key to the actual active
        // leaf. A different participant in this same group is not this client.
        let members = roster(&g)?;
        require(
            g.is_active()
                && g.ciphersuite() == SUITE
                && group_id(&g) == k
                && g.own_leaf_node()
                    .is_some_and(|leaf| leaf.signature_key().as_slice() == self.key.public())
                && members.contains(&room.info.owner)
                && room.info.admins.is_subset(&members),
        )?;
        Ok(g)
    }
    fn seal(&self, to: &[u8; 32], value: Direct) -> R<String> {
        let context = format!("ZMC1/{}/invite", self.net);
        let msg = Zeroizing::new(encode(&self.sign("invitation", value)?)?);
        let c = hpke::encrypt(to, &msg, context.as_bytes())?;
        packed(&Packet::Private {
            key: c.encapped_key,
            data: B64.encode(&c.ciphertext),
        })
    }
    fn invite(&mut self, k: &str, card: String) -> R<String> {
        let mut g = self.group(k)?;
        let info = &self.s.groups.get(k).ok_or(BAD)?.info;
        let (c, kp) = self.verify_card(&card)?;
        let card = packed(&c)?;
        let ids = roster(&g)?;
        require(info.inviter(&self.me) && ids.len() < 24 && !ids.contains(&c.author))?;
        if info.owner != self.me {
            return self.packet(&mut g, Payload::Request(card), None, None);
        }
        require(
            self.s.pending.len() < 128
                && !self
                    .s
                    .pending
                    .values()
                    .any(|p| p.card == card || (p.who == c.author && p.group == k)),
        )?;
        let token = fresh();
        let expires = self
            .now
            .saturating_add(86400)
            .min(kp.life_time().not_after());
        let out = self.seal(
            &c.data.hpke,
            Direct::Offer(Invitation {
                id: token.clone(),
                group: k.into(),
                name: info.name.clone(),
                from: self.me.clone(),
                to: c.author.clone(),
                expires,
                channel: hpke::public_key(&self.s.channel),
            }),
        )?;
        self.s.pending.insert(
            token.clone(),
            Pending {
                id: token,
                group: k.into(),
                who: c.author,
                expires,
                card,
                output_hash: output_hash(&out),
            },
        );
        Ok(out)
    }
    fn packet(
        &self,
        g: &mut MlsGroup,
        payload: Payload,
        commit: Option<MlsMessageOut>,
        welcome: Option<MlsMessageOut>,
    ) -> R<String> {
        let clear = Zeroizing::new(encode(&("ZMC1", self.net, payload))?);
        let content = g
            .create_message(&self.p, &self.key, &clear)
            .map_err(|_| FAIL)?;
        packed(&Packet::Mls {
            group: group_id(g),
            commit: commit.as_ref().map(wire).transpose()?.unwrap_or_default(),
            welcome: welcome.as_ref().map(wire).transpose()?.unwrap_or_default(),
            content: wire(&content)?,
        })
    }
    fn direct(&mut self, key: [u8; 32], data: String) -> R<String> {
        let aad = format!("ZMC1/{}/invite", self.net);
        let clear = hpke::decrypt(
            &self.s.channel,
            &hpke::SealedMail {
                encapped_key: key,
                ciphertext: un64(&data)?,
            },
            aad.as_bytes(),
        )
        .map_err(|_| BAD)?;
        let letter: Signed<Direct> = decode(&clear)?;
        letter.check(self.net, "invitation")?;
        match letter.data {
            Direct::Offer(inv) => {
                require(
                    inv.to == self.me
                        && letter.author == inv.from
                        && inv.from != self.me
                        && id(&inv.id)
                        && id(&inv.group)
                        && clean(&inv.name, 80)
                        && !inv.name.trim().is_empty()
                        && inv.expires > self.now
                        && inv.expires <= self.now.saturating_add(86400 + 300)
                        && !self.s.groups.contains_key(&inv.group)
                        && self.s.seen.len() < 1024
                        && self.s.seen.insert(inv.id.clone(), inv.expires).is_none(),
                )?;
                self.s.incoming.insert(inv.id.clone(), inv);
                Ok(String::new())
            }
            Direct::Answer { id, group, accept } => {
                let pending = self.s.finish_offer(&id)?;
                require(
                    pending.group == group
                        && pending.who == letter.author
                        && pending.expires > self.now,
                )?;
                if !accept {
                    return Ok(String::new());
                }
                let mut g = self.group(&group)?;
                let info = self.s.groups.get(&group).ok_or(BAD)?.info.clone();
                let (c, kp) = self.verify_card(&pending.card)?;
                let ids = roster(&g)?;
                require(
                    info.owner == self.me
                        && c.author == pending.who
                        && !ids.contains(&pending.who)
                        && ids.len() < 24,
                )?;
                if self.s.consumed_cards.len() >= 4096 {
                    return Err(LIMIT.into());
                }
                let reference = self.card_ref(&kp)?;
                if self.online {
                    self.destinations.push((delivery::Mailbox::epoch(&g,&self.p,self.net)?, true));
                    self.destinations.push((delivery::Mailbox::welcome(&group,&id,self.net)?, false));
                }
                self.s
                    .consumed_cards
                    .insert(reference, kp.life_time().not_after());
                let (commit, welcome, _) =
                    g.add_members(&self.p, &self.key, &[kp]).map_err(|_| FAIL)?;
                g.merge_pending_commit(&self.p).map_err(|_| FAIL)?;
                self.packet(&mut g, Payload::Info(info), Some(commit), Some(welcome))
            }
        }
    }

    fn remove(&mut self, k: &str, who: &str) -> R<String> {
        let mut g = self.group(k)?;
        if self.online {
            self.destinations.push((delivery::Mailbox::epoch(&g,&self.p,self.net)?, true));
        }
        let group = self.s.groups.get_mut(k).ok_or(BAD)?;
        require(group.info.owner == self.me && who != self.me)?;
        let index = g
            .members()
            .find(|m| hex::encode(&m.signature_key) == who)
            .ok_or(BAD)?
            .index;
        let (commit, _, _) = g
            .remove_members(&self.p, &self.key, &[index])
            .map_err(|_| FAIL)?;
        g.merge_pending_commit(&self.p).map_err(|_| FAIL)?;
        group.info.admins.remove(who);
        group.info.revision = group.info.revision.checked_add(1).ok_or(LIMIT)?;
        let info = group.info.clone();
        self.packet(&mut g, Payload::Info(info), Some(commit), None)
    }
    fn receive(
        &mut self,
        k: &str,
        commit: String,
        welcome: String,
        content: String,
        approve: bool,
    ) -> R<String> {
        require(id(k))?;
        let joining = !self.s.groups.contains_key(k);
        require(!commit.is_empty() || welcome.is_empty())?;
        let mut g = if joining {
            let a = self.s.accepted.get(k).ok_or(BAD)?;
            require(a.expires > self.now && !commit.is_empty() && self.s.groups.len() < 32)?;
            let MlsMessageBodyIn::Welcome(w) = msg(&welcome)?.extract() else {
                return Err(BAD.into());
            };
            // Joiners authenticate the new state via Welcome and owner Info.
            // The previous epoch's commit is for existing members, so only
            // its public framing can be checked by the joiner.
            let update = msg(&commit)?.try_into_protocol_message().map_err(|_| BAD)?;
            require(
                update.content_type() == ContentType::Commit
                    && hex::encode(update.group_id().as_slice()) == k,
            )?;
            let cfg = MlsGroupJoinConfig::builder()
                .use_ratchet_tree_extension(true)
                .max_past_epochs(0)
                .build();
            let staged =
                StagedWelcome::new_from_welcome(&self.p, &cfg, w, None).map_err(|_| FAIL)?;
            // Only the owner confirmed in the invitation may author Welcome.
            let inviter = staged.welcome_sender().map_err(|_| BAD)?;
            require(
                hex::encode(inviter.signature_key().as_slice()) == a.from
                    && hex::encode(staged.group_context().group_id().as_slice()) == k,
            )?;
            let g = staged.into_group(&self.p).map_err(|_| FAIL)?;
            require(
                group_id(&g) == k
                    && g.ciphersuite() == SUITE
                    && roster(&g)?.contains(&self.me)
                    && update.epoch().as_u64().checked_add(1) == Some(g.epoch().as_u64()),
            )?;
            g
        } else {
            self.group(k)?
        };
        let owner = if joining {
            self.s.accepted.get(k).ok_or(BAD)?.from.clone()
        } else {
            self.s.groups.get(k).ok_or(BAD)?.info.owner.clone()
        };
        if !joining && !commit.is_empty() {
            let before = roster(&g)?;
            // Only a successfully authenticated owner commit retires pending
            // messages for this epoch. A server's HTTP status is insufficient.
            let old_topic = delivery::Mailbox::epoch(&g, &self.p, self.net)?.topic;
            let cm = msg(&commit)?.try_into_protocol_message().map_err(|_| BAD)?;
            require(
                cm.content_type() == ContentType::Commit
                    && cm.group_id() == g.group_id()
                    && cm.epoch() == g.epoch(),
            )?;
            let verified = g.process_message(&self.p, cm).map_err(|_| FAIL)?;
            require(
                matches!(verified.sender(), Sender::Member(_))
                    && hex::encode(verified.credential().serialized_content()) == owner,
            )?;
            let ProcessedMessageContent::StagedCommitMessage(staged) = verified.into_content()
            else {
                return Err(BAD.into());
            };
            g.merge_staged_commit(&self.p, *staged).map_err(|_| FAIL)?;
            self.s.delivery.retire(&old_topic);
            if !g.is_active() {
                g.delete(self.p.storage()).map_err(|_| FAIL)?;
                self.s.groups.remove(k);
                if matches!(unpack::<Packet>(&self.s.last, CAP), Ok(Packet::Mls { group, .. }) if group == k)
                {
                    self.s.last.clear();
                }
                return Ok(String::new());
            }
            let after = roster(&g)?;
            require(
                after.contains(&owner)
                    && before.symmetric_difference(&after).count() == 1
                    && (after.len() > before.len()) == !welcome.is_empty(),
            )?;
        }
        let outer = msg(&content)?
            .try_into_protocol_message()
            .map_err(|_| BAD)?;
        require(
            outer.content_type() == ContentType::Application
                && outer.group_id() == g.group_id()
                && outer.epoch() == g.epoch(),
        )?;
        let verified = g.process_message(&self.p, outer).map_err(|_| FAIL)?;
        let author = hex::encode(verified.credential().serialized_content());
        let members = roster(&g)?;
        require(
            matches!(verified.sender(), Sender::Member(_))
                && author != self.me
                && members.contains(&author),
        )?;
        let ProcessedMessageContent::ApplicationMessage(clear) = verified.into_content() else {
            return Err(BAD.into());
        };
        let clear = Zeroizing::new(clear.into_bytes());
        let (version, net, payload): (String, String, Payload) = decode(&clear)?;
        require(version == "ZMC1" && net == self.net)?;
        if joining || !commit.is_empty() {
            require(matches!(payload, Payload::Info(_)))?;
        }
        match payload {
            Payload::Info(info) => {
                info.check()?;
                require(author == owner && info.owner == owner && info.admins.is_subset(&members))?;
                if joining {
                    let invitation = self.s.accepted.remove(k).ok_or(BAD)?;
                    require(invitation.name == info.name)?;
                    self.s.groups.insert(k.into(), Group::new(info));
                } else {
                    let old = &mut self.s.groups.get_mut(k).ok_or(BAD)?.info;
                    require(
                        info.revision > old.revision
                            || (!commit.is_empty() && info.revision == old.revision),
                    )?;
                    *old = info;
                }
            }
            Payload::Chat(post) => {
                self.s.groups.get_mut(k).ok_or(BAD)?.record(
                    &author,
                    post,
                    g.epoch().as_u64(),
                    true,
                )?;
            }
            Payload::Leave => {
                if self.me == owner {
                    return self.remove(k, &author);
                }
            }
            Payload::Request(card) => {
                require(
                    self.me == owner && self.s.groups.get(k).ok_or(BAD)?.info.inviter(&author),
                )?;
                let (c, _) = self.verify_card(&card)?;
                if !approve {
                    return Err(format!(
                        "Approve invitation request?\n{k}\n{author}\n{}",
                        c.author
                    ));
                }
                return self.invite(k, card);
            }
        }
        Ok(String::new())
    }
    fn apply(&mut self, a: Action) -> R<String> {
        let now = self.now;
        self.s.seen.retain(|_, exp| *exp > now);
        self.s.incoming.retain(|_, i| i.expires > now);
        self.s.accepted.retain(|_, i| i.expires > now);
        self.s.consumed_cards.retain(|_, exp| *exp > now);
        let expired: Vec<_> = self
            .s
            .pending
            .values()
            .filter(|p| p.expires <= now)
            .map(|p| p.id.clone())
            .collect();
        for id in expired {
            self.s.finish_offer(&id)?;
        }
        match a {
            Action::List => {}
            Action::Last => return Ok(self.s.last.clone()),
            Action::Card => return self.card(),
            Action::Create {
                name,
                about,
                avatar,
                invite_all,
                approved,
            } => {
                require(approved && self.s.groups.len() < 32)?;
                let info = Info {
                    name,
                    about,
                    avatar,
                    invite_all,
                    owner: self.me.clone(),
                    admins: BTreeSet::new(),
                    revision: 0,
                };
                info.check()?;
                let cfg = MlsGroupCreateConfig::builder()
                    .ciphersuite(SUITE)
                    .use_ratchet_tree_extension(true)
                    .max_past_epochs(0)
                    .build();
                let g = MlsGroup::new_with_group_id(
                    &self.p,
                    &self.key,
                    &cfg,
                    GroupId::from_slice(&rand::random::<[u8; 32]>()),
                    self.cred(),
                )
                .map_err(|_| FAIL)?;
                self.s.groups.insert(group_id(&g), Group::new(info));
            }
            Action::Invite { group, card } => return self.invite(&group, card),
            Action::Revoke { id } => {
                self.s.finish_offer(&id)?;
            }
            Action::Import {
                packet,
                approve_request,
            } => {
                return match unpack(&packet, CAP)? {
                    Packet::Private { key, data } => self.direct(key, data),
                    Packet::Mls {
                        group,
                        commit,
                        welcome,
                        content,
                    } => self.receive(&group, commit, welcome, content, approve_request),
                }
            }
            Action::Answer { id, accept } => {
                let inv = self.s.incoming.remove(&id).ok_or(BAD)?;
                if self.online {
                    self.destinations.push((delivery::Mailbox::answer(&id,self.net)?, false));
                }
                require(
                    !self.s.groups.contains_key(&inv.group)
                        && !self.s.accepted.contains_key(&inv.group),
                )?;
                let out = self.seal(
                    &inv.channel,
                    Direct::Answer {
                        id,
                        group: inv.group.clone(),
                        accept,
                    },
                )?;
                if accept {
                    self.s.accepted.insert(inv.group.clone(), inv);
                }
                return Ok(out);
            }
            Action::Role {
                group,
                member,
                admin,
            } => {
                let mut g = self.group(&group)?;
                if self.online {
                    self.destinations.push((delivery::Mailbox::epoch(&g,&self.p,self.net)?, false));
                }
                let info = &mut self.s.groups.get_mut(&group).ok_or(BAD)?.info;
                require(
                    info.owner == self.me && member != self.me && roster(&g)?.contains(&member),
                )?;
                require(if admin {
                    info.admins.insert(member)
                } else {
                    info.admins.remove(&member)
                })?;
                info.revision = info.revision.checked_add(1).ok_or(LIMIT)?;
                let update = info.clone();
                return self.packet(&mut g, Payload::Info(update), None, None);
            }
            Action::Remove { group, member } => return self.remove(&group, &member),
            Action::Send { group, body, reply } => {
                let mut g = self.group(&group)?;
                if self.online {
                    self.destinations.push((delivery::Mailbox::epoch(&g,&self.p,self.net)?, false));
                }
                let post = Post {
                    id: fresh(),
                    body,
                    reply,
                };
                let local = self.s.groups.get_mut(&group).ok_or(BAD)?;
                require(
                    post.reply.is_empty() || local.messages.iter().any(|m| m["id"] == post.reply),
                )?;
                local.record(&self.me, post, g.epoch().as_u64(), false)?;
                let m = local.messages.last().ok_or(BAD)?;
                let sent = Post {
                    id: m["id"].as_str().ok_or(BAD)?.into(),
                    body: m["body"].as_str().ok_or(BAD)?.into(),
                    reply: m["reply"].as_str().ok_or(BAD)?.into(),
                };
                return self.packet(&mut g, Payload::Chat(sent), None, None);
            }
            Action::Mute { group, value } => {
                self.s.groups.get_mut(&group).ok_or(BAD)?.muted = value
            }
            Action::Read { group } => self.s.groups.get_mut(&group).ok_or(BAD)?.unread = 0,
            Action::Leave { group } => {
                let mut g = self.group(&group)?;
                if self.online {
                    self.destinations.push((delivery::Mailbox::epoch(&g,&self.p,self.net)?, false));
                }
                require(self.s.groups.get(&group).ok_or(BAD)?.info.owner != self.me)?;
                return self.packet(&mut g, Payload::Leave, None, None);
            }
        }
        Ok(String::new())
    }
    fn view(&self, out: &str) -> R<Value> {
        let mut groups = vec![];
        for (k, room) in &self.s.groups {
            let g = self.group(k)?;
            let info = &room.info;
            let members=roster(&g)?.into_iter().map(|who|json!({"id":who,"role":
                if who==info.owner{"owner"}else if info.admins.contains(&who){"admin"}else{"member"}})).collect::<Vec<_>>();
            groups.push(json!({"id":k,"owner":info.owner,"name":info.name,"about":info.about,"avatar":info.avatar,
                "invite_all":info.invite_all,"epoch":g.epoch().as_u64(),"members":members,"muted":room.muted,
                "messages":room.messages,"unread":room.unread}));
        }
        let invites = self
            .s
            .incoming
            .values()
            .map(|i| {
                json!({"id":i.id,"name":i.name,"from":i.from,
            "expires":i.expires,"group":i.group})
            })
            .collect::<Vec<_>>();
        let pending = self
            .s
            .pending
            .values()
            .map(|i| json!({"id":i.id,"who":i.who,"expires":i.expires,"group":i.group}))
            .collect::<Vec<_>>();
        Ok(json!({"me":self.me,"groups":groups,"invites":invites,"pending":pending,"output":out,
            "delivery":self.s.delivery.summary()}))
    }
}
#[cfg(test)]
fn step(s: &mut Store, net: &str, now: u64, a: Action) -> R<Value> {
    process(s,net,now,a,false)
}
fn process(s: &mut Store, net: &str, now: u64, a: Action, online: bool) -> R<Value> {
    let mut c = Client::open(s, net, now)?;
    c.online = online;
    let imported = match &a {
        Action::Import { packet, .. } => Some(output_hash(packet)),
        _ => None,
    };
    let out = c.apply(a)?;
    let queued = !c.destinations.is_empty();
    for (dest,close) in c.destinations.drain(..) {
        c.s.delivery.enqueue(dest,close,&out)?;
    }
    if let Some(hash) = imported { c.s.delivery.remember(hash); }
    if !out.is_empty() {
        c.s.last = out.clone();
        if queued { c.s.delivery.remember(output_hash(&out)); }
    }
    let mut result = c.view(&out)?;
    if queued {result["queued"]=json!(true);}
    c.s.persist(&c.p)?;
    Ok(result)
}
#[cfg(test)]
pub(super) fn run_authorized(
    v: &Vault,
    network: &str,
    approved: bool,
    a: Action,
    active: impl Fn() -> bool,
) -> R<Value> {
    run_local(v,network,approved,a,None,active)
}
pub(super) fn run_local(
    v: &Vault,
    network: &str,
    approved: bool,
    a: Action,
    origin: Option<&str>,
    active: impl Fn() -> bool,
) -> R<Value> {
    // mod.rs already binds the unlocked vault to the active wallet network.
    // Reject a stale dialog or missing consent before reading or creating
    // any identity, even for List and Last. Never persist consent.
    if network != v.network || !matches!(network, "mainnet" | "testnet" | "regtest") {
        return Err("Private group network mismatch".into());
    }
    if network == "mainnet" && !approved {
        return Err("Confirm mainnet private group use first".into());
    }
    require(active())?;
    let existing = v.circle_state()?;
    let persist = existing.is_none() || !matches!(a, Action::Last | Action::List);
    let mut s = if let Some(raw) = existing {
        decode(&raw)?
    } else {
        Store::new()
    };
    if let Some(origin)=origin {s.delivery.check(origin)?;}
    let view = process(&mut s, network, zsocial::now(), a, origin.is_some())?;
    if persist {
        let data = Zeroizing::new(encode(&s)?);
        require(active())?;
        v.save_circles(&data)?;
    }
    require(active())?;
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(v: &Vault, network: &str, approved: bool, a: Action) -> R<Value> {
        run_authorized(v, network, approved, a, || true)
    }

    #[test]
    fn mainnet_dialog_tokens_are_ephemeral_and_scoped_to_one_vault_generation() {
        let permit = Dialog::default();
        assert!(!permit.active(1, "mainnet", None));
        assert!(permit.open(1, "mainnet", "testnet", true).is_err());
        assert!(permit.open(1, "mainnet", "mainnet", false).is_err());
        assert!(permit.open(1, "testnet", "testnet", true).is_err());
        let first = permit.open(1, "mainnet", "mainnet", true).unwrap();
        assert!(permit.active(1, "mainnet", Some(&first)));
        assert!(!permit.active(2, "mainnet", Some(&first)));
        assert!(!permit.active(1, "mainnet", None));
        assert!(!permit.active(1, "testnet", Some(&first)));
        assert!(permit.active(1, "regtest", None));
        let latest = permit.open(1, "mainnet", "mainnet", true).unwrap();
        assert!(!permit.active(1, "mainnet", Some(&first)));
        permit.close(&first);
        assert!(permit.active(1, "mainnet", Some(&latest)));
        permit.close(&latest);
        assert!(!permit.active(1, "mainnet", Some(&latest)));
        let next = permit.open(2, "mainnet", "mainnet", true).unwrap();
        permit.clear();
        assert!(!permit.active(2, "mainnet", Some(&next)));
    }

    #[test]
    fn mainnet_group_attachment_rechecks_dialog_before_pin() {
        use super::super::{ipfs::Backend, PrivateScope, Session};
        let session = Session::default();
        let token = session
            .circle_dialog
            .open(2, "mainnet", "mainnet", true)
            .unwrap();
        let active = || session.attachment_scope(PrivateScope::Group, 2, "mainnet", Some(&token));
        assert!(active());
        assert!(!session.attachment_scope(PrivateScope::Group, 2, "mainnet", None));
        assert!(!session.attachment_scope(PrivateScope::Mail, 2, "mainnet", Some(&token)));
        // Dismissal after encryption but before pinning. No HTTP request.
        let backend = Backend::manual("http://127.0.0.1:1", "http://127.0.0.1:1");
        let result = backend.private_upload("mainnet", "SGk=", true, || {
            session.circle_dialog.close(&token);
            active()
        });
        assert_eq!(result.unwrap_err(), "Community locked");
        assert!(!active());
    }
    // Serialize between requests like the disk path. Failed actions never
    // publish their modified storage, including MLS secret-tree writes.
    struct User {
        data: Vec<u8>,
        now: u64,
    }
    impl User {
        fn new() -> Self {
            Self {
                data: encode(&Store::new()).unwrap(),
                now: zsocial::now(),
            }
        }
        fn try_it(&mut self, a: Action) -> R<Value> {
            let mut s = decode(&self.data)?;
            let reply = step(&mut s, "regtest", self.now, a)?;
            self.data = encode(&s)?;
            Ok(reply)
        }
        fn do_it(&mut self, a: Action) -> Value {
            self.try_it(a).unwrap()
        }
        fn send(&mut self, a: Action) -> String {
            self.do_it(a)["output"].as_str().unwrap().into()
        }
        fn accept(&mut self, packet: &str) -> String {
            self.send(import(packet))
        }
        fn start(&mut self, all: bool) -> String {
            self.do_it(Action::Create {
                name: "Secret nebula".into(),
                about: "Stars".into(),
                avatar: "☀".into(),
                invite_all: all,
                approved: true,
            })["groups"][0]["id"]
                .as_str()
                .unwrap()
                .into()
        }
        fn invite(&mut self, k: &str, other: &mut Self) -> String {
            self.send(Action::Invite {
                group: k.into(),
                card: other.send(Action::Card),
            })
        }
        fn join(&mut self, k: &str, other: &mut Self) -> String {
            let packet = self.invite(k, other);
            let answer = other.answer(&packet);
            let bundle = self.accept(&answer);
            other.accept(&bundle);
            bundle
        }
        fn answer(&mut self, packet: &str) -> String {
            let v = self.do_it(import(packet));
            let id = v["invites"][0]["id"].as_str().unwrap().into();
            self.send(Action::Answer { id, accept: true })
        }
        fn post(&mut self, k: &str, text: &str) -> String {
            self.send(Action::Send {
                group: k.into(),
                body: text.into(),
                reply: String::new(),
            })
        }
        fn me(&mut self) -> String {
            self.do_it(Action::List)["me"].as_str().unwrap().into()
        }
    }
    fn import(s: &str) -> Action {
        Action::Import {
            packet: s.into(),
            approve_request: false,
        }
    }
    fn broken_content(packet: &str) -> String {
        let mut mls: Packet = unpack(packet, CAP).unwrap();
        let Packet::Mls { content, .. } = &mut mls else {
            panic!()
        };
        let mut bytes = un64(content).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        *content = B64.encode(bytes);
        packed(&mls).unwrap()
    }
    #[test]
    fn missing_or_invalid_updates_retry_then_rejoin_with_a_fresh_card() {
        let (mut owner, mut bob, mut carol) = (User::new(), User::new(), User::new());
        let k = owner.start(false);
        owner.join(&k, &mut carol);
        let old = carol.post(&k, "only before Bob joined");
        let card = bob.send(Action::Card);
        let offer = owner.send(Action::Invite {
            group: k.clone(),
            card: card.clone(),
        });
        let response = bob.answer(&offer);
        let add = owner.accept(&response);
        let mut invalid: Packet = unpack(&add, CAP).unwrap();
        if let Packet::Mls { commit, .. } = &mut invalid {
            let Packet::Mls { content, .. } = unpack(&old, CAP).unwrap() else {
                panic!()
            };
            *commit = content;
        }
        let future = owner.post(&k, "next epoch");
        let before = carol.data.clone();
        assert!(carol.try_it(import(&future)).is_err());
        assert!(carol.try_it(import(&broken_content(&add))).is_err());
        assert!(carol.data == before);
        assert!(bob.try_it(import(&packed(&invalid).unwrap())).is_err());
        bob.accept(&add);
        carol.accept(&add);
        bob.accept(&future);
        carol.accept(&future);
        let bob_key = bob.me();
        let promote = owner.send(Action::Role {
            group: k.clone(),
            member: bob_key.clone(),
            admin: true,
        });
        bob.accept(&promote);
        carol.accept(&promote);
        let old_epoch = owner.do_it(Action::List)["groups"][0]["epoch"]
            .as_u64()
            .unwrap();
        let remove = owner.send(Action::Remove {
            group: k.clone(),
            member: bob_key.clone(),
        });
        bob.accept(&remove);
        carol.accept(&remove);
        let absent = carol.post(&k, "Bob is no longer a member");
        owner.accept(&absent);
        assert!(owner
            .try_it(Action::Invite {
                group: k.clone(),
                card
            })
            .is_err());
        let rejoin = owner.join(&k, &mut bob);
        carol.accept(&rejoin);
        let state = bob.do_it(Action::List);
        let room = &state["groups"][0];
        assert_eq!(room["epoch"], old_epoch + 2);
        assert_eq!(room["messages"], json!([]));
        assert!(room["members"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == bob_key && m["role"] == "member"));
        for stale in [old, future, promote, remove, absent] {
            assert!(bob.try_it(import(&stale)).is_err());
        }
        let new = bob.post(&k, "back with a fresh card");
        owner.accept(&new);
        carol.accept(&new);
        assert_eq!(carol.do_it(Action::List)["groups"][0]["unread"], 2);
    }

    #[test]
    fn revocation_expiry_and_removal_preserve_unrelated_group_delivery() {
        let (mut owner, mut bob, mut carol) = (User::new(), User::new(), User::new());
        let one = owner.start(false);
        let two = bob.start(false);
        owner.join(&one, &mut bob);
        let offer = bob.invite(&two, &mut carol);
        let answer = carol.answer(&offer);
        let update = bob.accept(&answer);
        let remove = owner.send(Action::Remove {
            group: one.clone(),
            member: bob.me(),
        });
        bob.accept(&remove);
        assert_eq!(bob.send(Action::Last), update);
        carol.accept(&update);
        let unrelated = bob.invite(&two, &mut owner);
        let id = bob.do_it(Action::List)["pending"][0]["id"]
            .as_str()
            .unwrap()
            .into();
        let outgoing = bob.post(&two, "keep this packet");
        bob.do_it(Action::Revoke { id });
        assert_eq!(bob.send(Action::Last), outgoing);
        assert!(bob.try_it(import(&owner.answer(&unrelated))).is_err());
        carol.accept(&outgoing);
        let expiring = bob.invite(&two, &mut owner);
        assert_eq!(bob.send(Action::Last), expiring);
        bob.now += 86400;
        assert_eq!(bob.send(Action::Last), "");
        assert_eq!(bob.do_it(Action::List)["pending"], json!([]));
    }

    #[test]
    fn old_sidecar_works_and_pending_card_cannot_cross_groups_or_networks() {
        let (mut alice, mut bob) = (User::new(), User::new());
        let first = alice.start(false);
        let next = alice.do_it(Action::Create {
            name: "Other room".into(),
            about: String::new(),
            avatar: String::new(),
            invite_all: false,
            approved: true,
        });
        let other = next["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] != first)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let card = bob.send(Action::Card);
        let offer = alice.send(Action::Invite {
            group: first.clone(),
            card: card.clone(),
        });
        let mut legacy: Value = decode(&alice.data).unwrap();
        legacy.as_object_mut().unwrap().remove("consumed_cards");
        for pending in legacy["pending"].as_object_mut().unwrap().values_mut() {
            pending.as_object_mut().unwrap().remove("output_hash");
        }
        alice.data = encode(&legacy).unwrap();
        assert!(alice
            .try_it(Action::Invite {
                group: other.clone(),
                card
            })
            .is_err());
        let mut wrong_network: Store = decode(&bob.data).unwrap();
        assert!(step(&mut wrong_network, "testnet", bob.now, import(&offer)).is_err());
        let response = bob.answer(&offer);
        let add = alice.accept(&response);
        bob.accept(&add);
        alice.join(&other, &mut bob);
        let packet = bob.post(&other, "only in the other room");
        let mut rerouted: Packet = unpack(&packet, CAP).unwrap();
        if let Packet::Mls { group, .. } = &mut rerouted {
            *group = first.clone();
        }
        assert!(alice.try_it(import(&packed(&rerouted).unwrap())).is_err());
        alice.accept(&packet);
        let rooms = alice.do_it(Action::List);
        for room in rooms["groups"].as_array().unwrap() {
            let expected = if room["id"] == first { 0 } else { 1 };
            assert_eq!(room["unread"], expected);
            assert_eq!(room["messages"].as_array().unwrap().len(), expected);
        }
    }

    #[test]
    fn encrypted_restart_recovers_welcome_and_rejects_foreign_sidecar() {
        let tmp = std::env::temp_dir().join(format!("zecmail-mls-{}", fresh()));
        std::fs::create_dir(&tmp).unwrap();
        let pwd = "synthetic group recovery fixture";
        let a = tmp.join("owner.vault");
        let b = tmp.join("joiner.vault");
        let alice = Vault::open(&a, "regtest", pwd).unwrap();
        let bob = Vault::open(&b, "regtest", pwd).unwrap();
        let created = run(
            &alice,
            "regtest",
            false,
            Action::Create {
                name: "Restart test".into(),
                about: String::new(),
                avatar: String::new(),
                invite_all: false,
                approved: true,
            },
        )
        .unwrap();
        let k = created["groups"][0]["id"].as_str().unwrap().to_string();
        let send = |v: &Vault, a: Action| {
            run(v, "regtest", false, a).unwrap()["output"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let offer = send(
            &alice,
            Action::Invite {
                group: k.clone(),
                card: send(&bob, Action::Card),
            },
        );
        let inv = run(&bob, "regtest", false, import(&offer)).unwrap();
        let response = send(
            &bob,
            Action::Answer {
                id: inv["invites"][0]["id"].as_str().unwrap().into(),
                accept: true,
            },
        );
        let update = send(&alice, import(&response));
        let path = b.with_extension("circles");
        let accepted = std::fs::read(&path).unwrap();
        assert!(run(&bob, "regtest", false, import(&broken_content(&update))).is_err());
        assert!(std::fs::read(&path).unwrap() == accepted);
        drop(bob);
        drop(alice);
        let alice = Vault::open(&a, "regtest", pwd).unwrap();
        let bob = Vault::open(&b, "regtest", pwd).unwrap();
        assert_eq!(send(&alice, Action::Last), update);
        assert_eq!(send(&bob, Action::Last), response);
        run(&bob, "regtest", false, import(&update)).unwrap();
        let packet = send(
            &alice,
            Action::Send {
                group: k,
                body: "a private restart message".into(),
                reply: String::new(),
            },
        );
        let joined = std::fs::read(&path).unwrap();
        let foreign = std::fs::read(a.with_extension("circles")).unwrap();
        std::fs::write(&path, &foreign).unwrap();
        assert!(run(&bob, "regtest", false, import(&packet)).is_err());
        assert!(std::fs::read(&path).unwrap() == foreign);
        std::fs::write(&path, joined).unwrap();
        let state = run(&bob, "regtest", false, import(&packet)).unwrap();
        assert_eq!(
            state["groups"][0]["messages"][0]["body"],
            "a private restart message"
        );
        drop(bob);
        let bob = Vault::open(&b, "regtest", pwd).unwrap();
        assert!(run(&bob, "regtest", false, import(&packet)).is_err());
        assert_eq!(run(&bob, "regtest", false, Action::List).unwrap(), state);
        drop(bob);
        drop(alice);
        std::fs::remove_dir_all(tmp).unwrap();
    }
    #[test]
    fn invite_accept_out_of_order_replay_and_removal() {
        let (mut a, mut b, mut c) = (User::new(), User::new(), User::new());
        let k = a.start(false);
        let old = a.post(&k, "before acceptance");
        let commit = a.join(&k, &mut b);
        assert!(b.try_it(import(&old)).is_err());
        assert!(b.try_it(import(&commit)).is_err());
        let second = b.post(&k, "ZMD1\n# hello");
        let third = b.post(&k, "newest");
        assert!(c.try_it(import(&second)).is_err());
        a.accept(&third);
        a.accept(&second);
        assert!(a.try_it(import(&second)).is_err());
        let state = a.do_it(Action::List);
        assert_eq!(state["groups"][0]["messages"][2]["body"], "ZMD1\n# hello");
        assert_eq!(state["groups"][0]["unread"], 2);
        let add = a.join(&k, &mut c);
        b.accept(&add);
        assert!(c.try_it(import(&third)).is_err());
        assert_eq!(c.do_it(Action::List)["groups"][0]["messages"], json!([]));
        let mut offline_b = User {
            data: b.data.clone(),
            now: b.now,
        };
        let remove = a.send(Action::Remove {
            group: k.clone(),
            member: b.me(),
        });
        c.accept(&remove);
        b.accept(&remove);
        let new = a.post(&k, "after rotation");
        assert!(offline_b.try_it(import(&new)).is_err());
        assert!(b.try_it(import(&new)).is_err());
        assert_eq!(b.do_it(Action::List)["groups"], json!([]));
        c.accept(&new);
        let exit = c.send(Action::Leave { group: k.clone() });
        let update = a.accept(&exit);
        c.accept(&update);
        assert_eq!(c.do_it(Action::List)["groups"], json!([]));
    }
    #[test]
    fn card_binding_private_invites_revocation_and_timeout() {
        let (mut a, mut b, mut c) = (User::new(), User::new(), User::new());
        let k = a.start(false);
        let mut card: Signed<Card> = unpack(&b.send(Action::Card), 8192).unwrap();
        card.data.hpke = rand::random();
        assert!(a
            .try_it(Action::Invite {
                group: k.clone(),
                card: packed(&card).unwrap()
            })
            .is_err());
        let offer = a.invite(&k, &mut b);
        assert!(c.try_it(import(&offer)).is_err());
        let mut tampered: Packet = unpack(&offer, CAP).unwrap();
        if let Packet::Private { data, .. } = &mut tampered {
            let mut bytes = un64(data).unwrap();
            assert!(!String::from_utf8_lossy(&bytes).contains("Secret nebula"));
            bytes[0] ^= 1;
            *data = B64.encode(bytes);
        }
        assert!(b.try_it(import(&packed(&tampered).unwrap())).is_err());
        let answer = b.answer(&offer);
        assert!(b.try_it(import(&offer)).is_err());
        let id = a.do_it(Action::List)["pending"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        a.do_it(Action::Revoke { id });
        assert!(a.try_it(import(&answer)).is_err());
        let offer = a.invite(&k, &mut c);
        c.now += 86401;
        assert!(c.try_it(import(&offer)).is_err());
        a.now += 86401;
        assert_eq!(a.do_it(Action::List)["pending"], json!([]));
    }
    #[test]
    fn approval_roles_and_host_only_commits() {
        let (mut a, mut b, mut c) = (User::new(), User::new(), User::new());
        let k = a.start(false);
        a.join(&k, &mut b);
        assert!(b
            .try_it(Action::Invite {
                group: k.clone(),
                card: c.send(Action::Card)
            })
            .is_err());
        assert!(b
            .try_it(Action::Remove {
                group: k.clone(),
                member: a.me()
            })
            .is_err());
        let role = a.send(Action::Role {
            group: k.clone(),
            member: b.me(),
            admin: true,
        });
        b.accept(&role);
        let request = b.invite(&k, &mut c);
        assert!(a
            .try_it(import(&request))
            .unwrap_err()
            .starts_with("Approve invitation request?"));
        let out = a.send(Action::Import {
            packet: request,
            approve_request: true,
        });
        let answer = c.answer(&out);
        let join = a.accept(&answer);
        c.accept(&join);
        b.accept(&join);
        assert!(a.try_it(import(&answer)).is_err());
        let post = c.post(&k, "member 3");
        a.accept(&post);
        b.accept(&post);
    }
    #[test]
    fn mainnet_opt_in_is_per_request_and_network_bound_offline() {
        // "mainnet" selects only the local packet domain. No node, relay,
        // spending key, chain operation, or network client exists here.
        let tmp = std::env::temp_dir().join(format!("zecmail-circle-local-{}", fresh()));
        let password = "synthetic group consent fixture";
        let owner_file = tmp.join("owner.vault");
        let owner = Vault::open(&owner_file, "mainnet", password).unwrap();
        let guest = Vault::open(&tmp.join("guest.vault"), "mainnet", password).unwrap();
        let test = Vault::open(&tmp.join("test.vault"), "testnet", password).unwrap();
        for (requested, approved) in [
            ("mainnet", false),
            ("testnet", true),
            ("regtest", false),
            ("", true),
        ] {
            assert!(run(&owner, requested, approved, Action::List).is_err());
        }
        assert!(!owner_file.with_extension("circles").exists());
        let create = |approved| Action::Create {
            name: "Local only".into(),
            about: String::new(),
            avatar: String::new(),
            invite_all: false,
            approved,
        };
        let session = super::super::Session::default();
        let gen = owner.generation;
        let token = session
            .circle_dialog
            .open(gen, "mainnet", "mainnet", true)
            .unwrap();
        let checks = std::cell::Cell::new(0);
        let active = || session.circle_dialog.active(gen, "mainnet", Some(&token));
        assert!(run_authorized(&owner, "mainnet", true, create(true), || {
            checks.set(checks.get() + 1);
            if checks.get() == 2 {
                session.circle_dialog.close(&token);
            }
            active()
        })
        .is_err());
        assert_eq!(checks.get(), 2);
        assert!(!owner_file.with_extension("circles").exists());
        assert!(run_authorized(&owner, "mainnet", true, Action::List, active).is_err());
        let token = session
            .circle_dialog
            .open(gen, "mainnet", "mainnet", true)
            .unwrap();
        session.clear(); // same invalidation path as a wallet switch
        assert!(!session.circle_dialog.active(gen, "mainnet", Some(&token)));
        assert!(run(&owner, "mainnet", true, create(false)).is_err());
        let room = run(&owner, "mainnet", true, create(true)).unwrap();
        let group = room["groups"][0]["id"].as_str().unwrap();
        let output = |v: &Vault, a: Action| {
            run(v, "mainnet", true, a).unwrap()["output"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let invite = |card| Action::Invite {
            group: group.into(),
            card,
        };
        let wrong = run(&test, "testnet", false, Action::Card).unwrap();
        assert!(run(
            &owner,
            "mainnet",
            true,
            invite(wrong["output"].as_str().unwrap().into())
        )
        .is_err());
        let offer = output(&owner, invite(output(&guest, Action::Card)));
        assert!(run(&guest, "mainnet", false, import(&offer)).is_err());
        let incoming = run(&guest, "mainnet", true, import(&offer)).unwrap();
        let answer = output(
            &guest,
            Action::Answer {
                id: incoming["invites"][0]["id"].as_str().unwrap().into(),
                accept: true,
            },
        );
        let change = output(&owner, import(&answer));
        run(&guest, "mainnet", true, import(&change)).unwrap();
        let msg = output(
            &guest,
            Action::Send {
                group: group.into(),
                body: "synthetic mainnet domain".into(),
                reply: String::new(),
            },
        );
        let prior = std::fs::read(owner_file.with_extension("circles")).unwrap();
        assert!(run(&owner, "mainnet", false, import(&msg)).is_err());
        assert!(run(&owner, "testnet", true, import(&msg)).is_err());
        assert!(run(&test, "testnet", false, import(&msg)).is_err());
        assert!(std::fs::read(owner_file.with_extension("circles")).unwrap() == prior);
        let after = run(&owner, "mainnet", true, import(&msg)).unwrap();
        assert_eq!(
            after["groups"][0]["messages"][0]["body"],
            "synthetic mainnet domain"
        );
        assert!(run(&owner, "mainnet", false, Action::Last).is_err());
        drop(owner);
        let reopened = Vault::open(&owner_file, "mainnet", password).unwrap();
        assert!(run(&reopened, "mainnet", false, Action::List).is_err());
        assert_eq!(
            run(&reopened, "mainnet", true, Action::List).unwrap(),
            after
        );
        drop((guest, test, reopened));
        std::fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn welcome_owner_active_leaf_and_role_authority_must_match() {
        let (mut owner, mut guest) = (User::new(), User::new());
        let k = owner.start(false);
        let offer = owner.invite(&k, &mut guest);
        let update = owner.accept(&guest.answer(&offer));
        let mut wrong_owner: Store = decode(&guest.data).unwrap();
        wrong_owner.accepted.get_mut(&k).unwrap().from = fresh();
        assert!(step(&mut wrong_owner, "regtest", guest.now, import(&update)).is_err());
        guest.accept(&update);
        let mut wrong_leaf: Store = decode(&guest.data).unwrap();
        wrong_leaf.sign = decode::<Store>(&owner.data).unwrap().sign;
        assert!(step(&mut wrong_leaf, "regtest", guest.now, Action::List).is_err());
        // A genuine application message signed by an ordinary member still
        // has no authority to change roles, even with a higher revision.
        let mut scratch: Store = decode(&guest.data).unwrap();
        let client = Client::open(&mut scratch, "regtest", guest.now).unwrap();
        let mut mls = client.group(&k).unwrap();
        let mut info = client.s.groups[&k].info.clone();
        info.admins.insert(client.me.clone());
        info.revision += 1;
        let unauthorized = client
            .packet(&mut mls, Payload::Info(info), None, None)
            .unwrap();
        let before = owner.data.clone();
        assert!(owner.try_it(import(&unauthorized)).is_err());
        assert!(before == owner.data);
        owner.accept(&guest.post(&k, "normal post"));
    }

    #[test]
    fn sidecar_confidentiality_restart_corruption_and_mainnet_gate() {
        let tmp = std::env::temp_dir().join(format!("zecmail-mls-{}", fresh()));
        std::fs::create_dir(&tmp).unwrap();
        let file = tmp.join("test.vault");
        let pwd = "private disposable MLS fixture";
        let v = Vault::open(&file, "regtest", pwd).unwrap();
        let state = run(
            &v,
            "regtest",
            false,
            Action::Create {
                name: "Secret nebula".into(),
                about: "".into(),
                avatar: "".into(),
                invite_all: false,
                approved: true,
            },
        )
        .unwrap();
        drop(v);
        let path = file.with_extension("circles");
        let mut encrypted = std::fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&encrypted).contains("Secret nebula"));
        let v = Vault::open(&file, "regtest", pwd).unwrap();
        assert_eq!(run(&v, "regtest", false, Action::List).unwrap(), state);
        encrypted[30] ^= 128;
        std::fs::write(&path, encrypted).unwrap();
        assert!(run(&v, "regtest", false, Action::List).is_err());
        drop(v);
        let main = Vault::open(&tmp.join("main.vault"), "mainnet", pwd).unwrap();
        assert!(run(&main, "mainnet", false, Action::Card).is_err());
        assert!(!tmp.join("main.circles").exists());
        drop(main);
        std::fs::remove_dir_all(tmp).unwrap();
    }
}

/// Migration copies only the bounded transcript projection. Never serialize
/// Store or an MLS provider into the backup, including pending KeyPackages,
/// the last outbound packet and any device signing or channel secrets.
pub(super) fn export_history(v: &Vault) -> R<Vec<super::migration::Room>> {
    let Some(raw) = v.circle_state()? else { return Ok(Vec::new()); };
    let state: Store = decode(&raw)?;
    let signer = Ed25519KeyPair::from_seed_unchecked(&state.sign).map_err(|_| FAIL)?;
    let device = hex::encode(signer.public_key());
    state.groups.iter().map(|(group, room)| {
        let mut messages = Vec::with_capacity(room.messages.len());
        for message in &room.messages {
            messages.push(serde_json::from_value(message.clone()).map_err(|_| BAD)?);
        }
        Ok(super::migration::Room {
            id: group.clone(), name: room.info.name.clone(), owner: room.info.owner.clone(),
            device: device.clone(), messages,
        })
    }).collect()
}
