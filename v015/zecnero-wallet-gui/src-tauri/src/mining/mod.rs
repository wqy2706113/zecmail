//! Optional desktop-only mining. Nothing starts when the wallet is opened.
use super::{AppState, State};
use serde_json::Value;
#[cfg(desktop)]
mod config;
#[cfg(desktop)]
mod cpu;
#[cfg(desktop)]
mod engine;
#[cfg(desktop)]
mod package;

#[cfg(target_os = "macos")]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LastStop {
    pub reason: String,
    pub at: u64,
}
#[cfg(target_os = "macos")]
impl LastStop {
    fn new(reason: &str) -> Self {
        use std::time::{SystemTime, UNIX_EPOCH};
        Self {
            reason: reason.to_owned(),
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        }
    }
}

#[tauri::command]
pub async fn mining(
    app: State<'_, AppState>,
    window: tauri::WebviewWindow,
    req: Value,
) -> Result<Value, String> {
    #[cfg(mobile)]
    {
        let _ = (app, window, req);
        Err("platform".into())
    }
    #[cfg(desktop)]
    {
        let page = window.url().map_err(|_| "page")?;
        let control = matches!(req["op"].as_str(), Some("stop" | "heartbeat"));
        if window.label() != "main"
            || !matches!(page.host_str(), Some("tauri.localhost" | "localhost"))
            || !control && page.path() != "/mining.html"
        {
            return Err("page".into());
        }
        super::blocking(&app, move |app| desktop::handle(app, req)).await
    }
}
#[cfg(desktop)]
pub(crate) use desktop::{shutdown, Session};
#[cfg(desktop)]
mod desktop {
    #[cfg(target_os = "macos")]
    mod native;
    use super::super::{lock, status};
    use super::{config, cpu, engine, package, AppState};
    use serde::Deserialize;
    use serde_json::{json, Value};
    use std::{
        fs,
        sync::{atomic::Ordering, Arc},
        time::{Duration, Instant},
    };
    use zecnero_wallet::Network;

    #[derive(Default)]
    pub(crate) struct Session {
        engine: engine::Engine,
        pending: Option<Review>,
        live: Option<config::Plan>,
        heartbeat: Option<Instant>,
        generation: u64,
        #[cfg(target_os = "macos")]
        native: native::Supervisor,
    }
    struct Review {
        id: String,
        when: Instant,
        epoch: u64,
        plan: config::Plan,
    }
    impl Session {
        fn snapshot(&mut self) -> engine::Snapshot {
            let data = self.engine.snapshot();
            #[cfg(target_os = "macos")]
            let data = self.native.observe(data);
            data
        }
        fn stop(&mut self, _reason: &'static str) -> Result<(), String> {
            self.pending = None;
            self.engine.stop()?;
            #[cfg(target_os = "macos")]
            self.native
                .finish(self.engine.snapshot().last_stop, _reason);
            self.heartbeat = None;
            Ok(())
        }
        pub(crate) fn close(&mut self) {
            self.close_for("interrupted");
        }
        pub(crate) fn close_for(&mut self, reason: &'static str) {
            if self.stop(reason).is_ok() {
                self.live = None;
                self.heartbeat = None;
                self.generation = self.generation.wrapping_add(1);
                self.engine = engine::Engine::default();
            }
        }
        fn take(&mut self, id: &str, epoch: u64) -> Result<config::Plan, String> {
            let review = self.pending.take().ok_or("expired")?;
            if id != review.id
                || epoch != review.epoch
                || review.when.elapsed() > Duration::from_secs(90)
            {
                return Err("expired".into());
            }
            Ok(review.plan)
        }
    }
    pub(crate) fn shutdown(app: &AppState) {
        let mut m = lock(&app.mining);
        #[cfg(target_os = "macos")]
        {
            m.native.exiting = true;
        }
        m.close_for("app_exit");
    }

    #[derive(Deserialize)]
    #[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
    enum Request {
        Init,
        Status,
        Heartbeat,
        Stop,
        Cancel,
        Install { confirmed: bool },
        Review { input: config::Input },
        Start { id: String, confirmed: bool },
    }
    fn eligible(app: &AppState) -> Result<(), String> {
        let s = status(app);
        if !s.unlocked || s.needs_backup {
            return Err("locked".into());
        }
        if s.network != Network::Mainnet || lock(&app.view).network != Some(Network::Mainnet) {
            return Err("network".into());
        }
        Ok(())
    }
    // On Mac the main window owns the session, not its suspendable WebKit timers.
    // One native observer per generation. It can stop, but never start a child.
    fn monitor(app: &AppState, generation: u64) -> Result<(), String> {
        let weak = Arc::downgrade(app);
        #[cfg(target_os = "macos")]
        let epoch = app.mail_epoch.load(Ordering::SeqCst);
        std::thread::Builder::new()
            .name("mining-session".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(if cfg!(target_os = "macos") {
                    2
                } else {
                    10
                }));
                let Some(app) = weak.upgrade() else { break };
                let mut m = lock(&app.mining);
                if m.generation != generation || !m.snapshot().running {
                    break;
                }
                #[cfg(target_os = "macos")]
                if let Some(reason) = native::stop_reason(
                    m.native.exiting,
                    app.unlocked.load(Ordering::SeqCst),
                    app.mail_epoch.load(Ordering::SeqCst) == epoch,
                ) {
                    m.close_for(reason);
                }
                #[cfg(not(target_os = "macos"))]
                if m.heartbeat
                    .is_none_or(|t| t.elapsed() > Duration::from_secs(130))
                {
                    m.close();
                    break;
                }
            })
            .map_err(|_| "monitor")?;
        Ok(())
    }
    fn nonce() -> String {
        format!("{:032x}", rand::random::<u128>())
    }
    pub(super) fn handle(app: &AppState, req: Value) -> Result<Value, String> {
        let cmd = serde_json::from_value::<Request>(req).map_err(|_| "request")?;
        // Network I/O for this explicit download never holds a lock or starts a process.
        if let Request::Install { confirmed } = cmd {
            if !confirmed || cfg!(test) {
                return Err("denied".into());
            }
            eligible(app)?;
            package::install(&app.config_dir)?;
            return Ok(json!(true));
        }
        let mut m = lock(&app.mining);
        #[cfg(target_os = "macos")]
        if m.native.exiting && !matches!(cmd, Request::Stop) {
            return Err("locked".into());
        }
        match cmd {
            Request::Stop => {
                m.stop("manual")?;
                Ok(json!(m.snapshot()))
            }
            Request::Cancel => {
                m.pending = None;
                Ok(json!(true))
            }
            Request::Heartbeat => {
                let running = m.snapshot().running;
                #[cfg(not(target_os = "macos"))]
                if running {
                    m.heartbeat = Some(Instant::now());
                }
                Ok(json!(running))
            }
            Request::Init => {
                eligible(app)?;
                #[cfg(target_os = "macos")]
                m.native.load(&app.config_dir);
                let cpu_model = cpu::model();
                let component = package::locate(&app.config_dir).err();
                let v = lock(&app.view);
                let pools: Value = serde_json::from_str(config::CATALOG).map_err(|_| "catalog")?;
                let snapshot = m.snapshot();
                Ok(
                    json!({"ua":v.u_address,"ta":v.t_address,"cpu_model":cpu_model,"tiers":config::threads(),"pools":pools,
                    "package":package::package(),"component":component,"live":m.live,"snapshot":snapshot,
                    "native_session":cfg!(target_os = "macos")}),
                )
            }
            Request::Status => {
                if !app.unlocked.load(Ordering::SeqCst) {
                    return Err("locked".into());
                }
                let data = m.snapshot();
                #[cfg(not(target_os = "macos"))]
                if data.running {
                    m.heartbeat = Some(Instant::now());
                }
                let v = lock(&app.view);
                // Only direct coinbase credits are attributable to mining. A pool
                // payment is an ordinary transfer, so do not count it as a block.
                let rewards: Vec<_> = v
                    .history
                    .iter()
                    .filter(|h| h.is_coinbase && h.net > 0 && h.height.is_some())
                    .take(4)
                    .map(|h| json!([h.height, h.net.to_string(), h.confirmations]))
                    .collect();
                Ok(json!({"snapshot":data,"tip":v.node.tip,"peers":v.node.peers,"rewards":rewards}))
            }
            Request::Review { input } => {
                eligible(app)?;
                m.pending = None;
                if m.snapshot().running {
                    return Err("running".into());
                }
                let v = lock(&app.view);
                let plan = config::review(input, &v.u_address, &v.t_address)?;
                let id = nonce();
                let result = json!({"id":id,"plan":plan});
                m.pending = Some(Review {
                    id,
                    plan,
                    when: Instant::now(),
                    epoch: app.mail_epoch.load(Ordering::SeqCst),
                });
                Ok(result)
            }
            Request::Start { id, confirmed } => {
                eligible(app)?;
                let plan = m.take(&id, app.mail_epoch.load(Ordering::SeqCst))?;
                if !confirmed || cfg!(test) {
                    return Err("denied".into());
                }
                if m.snapshot().running {
                    return Err("running".into());
                }
                let (exe, _verified_file) = package::locate(&app.config_dir)?;
                {
                    let v = lock(&app.view);
                    let checked = config::review(plan.input.clone(), &v.u_address, &v.t_address)?;
                    if checked.threads != plan.threads {
                        return Err("changed".into());
                    }
                }
                let bytes = serde_json::to_vec(&config::as_json(&plan)).map_err(|_| "config")?;
                let dir = app.config_dir.join(format!("mining-session-{}", nonce()));
                package::private_dir(&dir)?;
                let file = dir.join("miner.json");
                if let Err(e) = package::write_new(&file, &bytes, false) {
                    let _ = fs::remove_dir(&dir);
                    return Err(e);
                }
                #[cfg(target_os = "macos")]
                m.native.load(&app.config_dir);
                if let Err(e) = m.engine.start(&exe, &file) {
                    #[cfg(target_os = "macos")]
                    m.native.record(super::LastStop::new("launch_failed"));
                    return Err(e.into());
                }
                m.generation = m.generation.wrapping_add(1);
                #[cfg(target_os = "macos")]
                {
                    m.native.active = true;
                }
                #[cfg(not(target_os = "macos"))]
                {
                    m.heartbeat = Some(Instant::now());
                }
                if let Err(e) = monitor(app, m.generation) {
                    m.close_for("launch_failed");
                    return Err(e);
                }
                m.live = Some(plan);
                Ok(json!(m.snapshot()))
            }
            Request::Install { .. } => Err("denied".into()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[cfg(target_os = "macos")]
        #[test]
        fn mac_native_child_survives_webview_silence_and_honors_stop_paths() {
            let root = std::env::temp_dir().join(nonce());
            package::private_dir(&root).unwrap();
            let app = crate::commands::App::with_wallet_dir(root.clone(), None);
            app.unlocked.store(true, Ordering::SeqCst);
            for reason in ["manual", "wallet_locked", "network_changed", "app_exit"] {
                let dir = root.join(nonce());
                package::private_dir(&dir).unwrap();
                let marker = dir.join("inert");
                fs::write(&marker, b"test").unwrap();
                {
                    let mut m = lock(&app.mining);
                    m.native.load(&root);
                    m.engine.inert_session(marker.clone());
                    m.native.active = true;
                    m.generation += 1;
                    assert!(m.heartbeat.is_none());
                    monitor(&app, m.generation).unwrap();
                }
                if reason == "manual" {
                    // No status, heartbeat, WebView or keyboard input for longer
                    // than the former 130 s limit plus a full monitor interval.
                    std::thread::sleep(Duration::from_secs(145));
                    assert!(lock(&app.mining).snapshot().running);
                    handle(&app, json!({"op":"stop"})).unwrap();
                } else if reason == "app_exit" {
                    shutdown(&app);
                } else {
                    app.set_wallet_for(None, reason).unwrap();
                    app.unlocked.store(true, Ordering::SeqCst);
                }
                let data = lock(&app.mining).snapshot();
                assert!(!data.running && !marker.exists());
                assert_eq!(data.last_stop.unwrap().reason, reason);
            }
            shutdown(&app);
            drop(app);
            fs::remove_file(root.join("mining-last-stop.json")).unwrap();
            let _ = fs::remove_dir(root);
        }
        fn pending() -> Session {
            let p = zecnero_wallet::keys::encode_p2pkh(Network::Mainnet, &[11; 20]);
            let plan = config::review(
                config::Input {
                    mode: "solo".into(),
                    server: "hashhaven.eu:6402".into(),
                    kind: "N1".into(),
                    worker: "node".into(),
                    payout: p.clone(),
                    manual: false,
                    tls: false,
                    tier: "balanced".into(),
                },
                "",
                &p,
            )
            .unwrap();
            Session {
                pending: Some(Review {
                    id: "token".into(),
                    when: Instant::now(),
                    epoch: 4,
                    plan,
                }),
                ..Default::default()
            }
        }
        #[test]
        fn single_use_review_cannot_change_pool_or_wallet() {
            assert!(serde_json::from_value::<Request>(
                json!({"op":"start","id":"x","confirmed":true,"server":"bad"})
            )
            .is_err());
            let mut m = pending();
            assert!(m.take("token", 4).is_ok());
            assert!(m.take("token", 4).is_err());
            assert!(pending().take("token", 5).is_err());
            assert!(pending().take("wrong", 4).is_err());
            let mut m = pending();
            m.close();
            assert!(m.take("token", 4).is_err());
            let mut m = pending();
            m.pending.as_mut().unwrap().when -= Duration::from_secs(100);
            assert!(m.take("token", 4).is_err());
        }
    }
}
