//! Optional mining. Nothing starts when the wallet is opened.
use super::{AppState, State};
use serde_json::Value;
#[cfg(any(desktop, target_os = "android"))]
mod config;
#[cfg(desktop)]
mod cpu;
#[cfg(any(desktop, target_os = "android"))]
mod engine;
#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
mod foreground;
#[cfg(target_os = "android")]
pub(crate) use android::{android_plugin, shutdown, Session};
#[cfg(desktop)]
mod package;

#[tauri::command]
pub async fn mining(
    app: State<'_, AppState>,
    window: tauri::WebviewWindow,
    req: Value,
) -> Result<Value, String> {
    #[cfg(all(mobile, not(target_os = "android")))]
    {
        let _ = (app, window, req);
        Err("platform".into())
    }
    #[cfg(any(desktop, target_os = "android"))]
    {
        let page = window.url().map_err(|_| "page")?;
        let control = matches!(req["op"].as_str(), Some("stop" | "heartbeat"));
        if window.label() != "main"
            || !matches!(page.host_str(), Some("tauri.localhost" | "localhost"))
            || !control && page.path() != "/mining.html"
        {
            return Err("page".into());
        }
        #[cfg(desktop)]
        return super::blocking(&app, move |app| desktop::handle(app, req)).await;
        #[cfg(target_os = "android")]
        {
            use tauri::Manager;
            if !matches!(page.scheme(), "https" | "http") || page.port().is_some() {
                return Err("page".into());
            }
            let handle = window.app_handle().clone();
            super::blocking(&app, move |app| android::handle(app, &handle, req)).await
        }
    }
}
#[cfg(desktop)]
pub(crate) use desktop::{shutdown, Session};
#[cfg(desktop)]
mod desktop {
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
    }
    struct Review {
        id: String,
        when: Instant,
        epoch: u64,
        plan: config::Plan,
    }
    impl Session {
        pub(crate) fn close(&mut self) {
            self.pending = None;
            if self.engine.stop().is_ok() {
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
        lock(&app.mining).close();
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
    // Stop if the UI disappears or stalls even if a process retains the wallet.
    fn monitor(app: &AppState, generation: u64) -> Result<(), String> {
        let weak = Arc::downgrade(app);
        std::thread::Builder::new()
            .name("mining-session".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(10));
                let Some(app) = weak.upgrade() else { break };
                let mut m = lock(&app.mining);
                if m.generation != generation || !m.engine.snapshot().running {
                    break;
                }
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
        match cmd {
            Request::Stop => {
                m.pending = None;
                m.engine.stop()?;
                m.heartbeat = None;
                Ok(json!(m.engine.snapshot()))
            }
            Request::Cancel => {
                m.pending = None;
                Ok(json!(true))
            }
            Request::Heartbeat => {
                let running = m.engine.snapshot().running;
                if running {
                    m.heartbeat = Some(Instant::now());
                }
                Ok(json!(running))
            }
            Request::Init => {
                eligible(app)?;
                let cpu_model = cpu::model();
                let component = package::locate(&app.config_dir).err();
                let v = lock(&app.view);
                let pools: Value = serde_json::from_str(config::CATALOG).map_err(|_| "catalog")?;
                Ok(
                    json!({"ua":v.u_address,"ta":v.t_address,"cpu_model":cpu_model,"tiers":config::threads(),"pools":pools,
                    "package":package::package(),"component":component,"live":m.live,"snapshot":m.engine.snapshot()}),
                )
            }
            Request::Status => {
                if !app.unlocked.load(Ordering::SeqCst) {
                    return Err("locked".into());
                }
                let data = m.engine.snapshot();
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
                if m.engine.snapshot().running {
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
                if m.engine.snapshot().running {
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
                m.engine.start(&exe, &file)?;
                m.generation = m.generation.wrapping_add(1);
                m.heartbeat = Some(Instant::now());
                if let Err(e) = monitor(app, m.generation) {
                    m.close();
                    return Err(e);
                }
                m.live = Some(plan);
                Ok(json!(m.engine.snapshot()))
            }
            Request::Install { .. } => Err("denied".into()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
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
