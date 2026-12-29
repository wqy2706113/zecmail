//! The managed IPFS node is limited to the unlocked session, and
//! completely separate from the user's external Kubo repository.
use super::{lock, Data, Session};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use zeroize::Zeroizing;

pub(super) const STARTING: &str = "IPFS is starting. Please wait.";
pub(super) fn status(running: bool) -> Value {
    json!({"supported":cfg!(feature="bundled-kubo"),"running":running})
}

#[derive(Clone)]
pub(super) struct Backend {
    pub(super) kubo: String,
    pub(super) gateway: Option<String>,
    authorization: Option<Zeroizing<String>>,
}

impl Backend {
    #[cfg(all(windows, feature = "bundled-kubo"))]
    pub(super) fn is_managed(&self) -> bool {
        self.gateway.is_none() && self.authorization.is_some()
    }
    #[cfg(all(windows, feature = "bundled-kubo"))]
    pub(super) fn same_managed_node(&self, other: &Self) -> bool {
        self.is_managed()
            && other.is_managed()
            && self.authorization == other.authorization
            && self.kubo == other.kubo
    }
    pub(super) fn manual(kubo: &str, gateway: &str) -> Self {
        Self {
            kubo: kubo.into(),
            gateway: Some(gateway.into()),
            authorization: None,
        }
    }
    pub(super) fn authorize(&self, req: ureq::Request) -> ureq::Request {
        if let Some(secret) = &self.authorization {
            req.set("Authorization", secret.as_str())
        } else {
            req
        }
    }
}

pub(super) fn defaults(data: &Data) -> bool {
    data.kubo == "http://127.0.0.1:5001" && data.gateway == "http://127.0.0.1:8080"
}

pub(super) fn automatic(data: &Data) -> bool {
    cfg!(feature = "bundled-kubo") && data.managed_ipfs.unwrap_or_else(|| defaults(data))
}

pub(super) fn backend(session: &Session, data: &Data) -> Result<Backend, String> {
    if session.starting.load(Ordering::Acquire) {
        return Err(STARTING.into());
    }
    let mut current = lock(&session.ipfs);
    if let Some(node) = current.as_mut() {
        if !node.running() {
            return Err("Built-in IPFS stopped. Start it again to continue.".into());
        }
        return Ok(node.backend.clone());
    }
    Ok(Backend::manual(&data.kubo, &data.gateway))
}

#[cfg(feature = "bundled-kubo")]
mod managed;
#[cfg(feature = "bundled-kubo")]
pub(super) use managed::Node;

#[cfg(not(feature = "bundled-kubo"))]
pub(super) struct Node {
    backend: Backend,
}

#[cfg(not(feature = "bundled-kubo"))]
impl Node {
    pub(super) fn start(_: &std::path::Path, _: impl Fn() -> bool) -> Result<Self, String> {
        Err("Built-in IPFS is not included in this build.".into())
    }
    pub(super) fn running(&mut self) -> bool {
        false
    }
}
