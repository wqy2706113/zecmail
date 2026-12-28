//! Android owns the visible foreground service. Only a reviewed wallet action
//! followed by a separate native confirmation can start the bundled engine.
use super::super::{lock, status, AppState};
use super::{config, engine, foreground::Ticket};
use ring::digest::{digest, SHA256};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Arc},
    thread,
    time::{Duration, Instant},
};
use tauri::{
    plugin::{Builder, PluginHandle, TauriPlugin},
    AppHandle, Manager, Wry,
};
use zecnero_wallet::Network;

struct Safety(PluginHandle<Wry>);
pub(crate) fn android_plugin() -> TauriPlugin<Wry> {
    Builder::new("zecmail-mining-safety")
        .setup(|app, api| {
            let plugin =
                api.register_android_plugin("app.zecmail.masquerade", "MiningSafetyPlugin")?;
            app.manage(Safety(plugin));
            Ok(())
        })
        .build()
}
#[derive(Deserialize)]
struct Answer {
    cpu: String,
    path: PathBuf,
    error: String,
    epoch: String,
}
fn native(handle: &AppHandle, command: &str, data: Value) -> Result<Answer, String> {
    let result: Answer = handle
        .state::<Safety>()
        .inner()
        .0
        .run_mobile_plugin(command, data)
        .map_err(|_| "unavailable")?;
    match result.error.as_str() {
        "" => Ok(result),
        "memory" | "hot" | "notifications" | "denied" | "background" => Err(result.error),
        _ => Err("unavailable".into()),
    }
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Init,
    Status,
    Heartbeat,
    Stop,
    Cancel,
    Review {
        input: config::Input,
    },
    Start {
        id: String,
        confirmed: bool,
        #[serde(default)]
        locale: String,
    },
}
struct Review {
    id: String,
    epoch: u64,
    when: Instant,
    plan: config::Plan,
}
#[derive(Default)]
pub(crate) struct Session {
    engine: engine::Engine,
    review: Option<Review>,
    live: Option<config::Plan>,
    generation: u64,
    ticket: Option<Ticket>,
    reason: Option<&'static str>,
}
impl Session {
    fn end(&mut self, reason: Option<&'static str>) {
        self.review = None;
        self.generation = self.generation.wrapping_add(1);
        self.ticket = None;
        self.live = None;
        self.reason = reason;
        // Engine::drop also reaps the child if the explicit stop raced with exit.
        let _ = self.engine.stop();
        self.engine = engine::Engine::default();
    }
    pub(crate) fn close(&mut self) {
        self.end(None);
    }
    fn snapshot(&mut self) -> Value {
        let mut snap = json!(self.engine.snapshot());
        if let Some(reason) = self.reason {
            snap["phase"] = json!("error");
            snap["reason"] = json!(reason);
        }
        snap
    }
}
pub(crate) fn shutdown(app: &AppState) {
    lock(&app.mining).close();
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
fn verify(path: &Path) -> Result<(), String> {
    // Only the OS-installed APK's extracted, signed native executable.
    let expected = option_env!("ZECMAIL_ANDROID_MINER_SHA256").ok_or("unavailable")?;
    if !path.is_absolute()
        || path.file_name().and_then(|n| n.to_str()) != Some("libzecmailminer.so")
        || !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && (100000..=48 * 1024 * 1024).contains(&m.len()))
    {
        return Err("unavailable".into());
    }
    let bytes = fs::read(path).map_err(|_| "unavailable")?;
    if hex::encode(digest(&SHA256, &bytes)) != expected {
        return Err("unavailable".into());
    }
    Ok(())
}
fn monitor(app: &AppState, generation: u64) -> Result<(), String> {
    let weak = Arc::downgrade(app);
    thread::Builder::new()
        .name("android-mining-guard".into())
        .spawn(move || loop {
            thread::sleep(Duration::from_millis(250));
            let Some(app) = weak.upgrade() else { break };
            let mut m = lock(&app.mining);
            if m.generation != generation {
                break;
            }
            let health = m
                .ticket
                .as_ref()
                .ok_or("unavailable")
                .and_then(Ticket::ready);
            if health != Ok(true)
                || !app.unlocked.load(Ordering::SeqCst)
                || !m.engine.snapshot().running
            {
                let reason = match health {
                    Err("stopped") => None,
                    Err(other) => Some(other),
                    _ => Some("unavailable"),
                };
                m.end(reason);
                break;
            }
        })
        .map_err(|_| "unavailable")?;
    Ok(())
}
fn start(app: &AppState, handle: &AppHandle, id: String, locale: String) -> Result<Value, String> {
    eligible(app)?;
    let key = rand::random::<u128>();
    let (review, generation, ticket) = {
        let mut m = lock(&app.mining);
        let r = m.review.take().ok_or("expired")?;
        if r.id != id
            || r.when.elapsed() > Duration::from_secs(90)
            || r.epoch != app.mail_epoch.load(Ordering::SeqCst)
        {
            return Err("expired".into());
        }
        if m.ticket.is_some() || m.engine.snapshot().running {
            return Err("running".into());
        }
        // Another request can be waiting for native consent with its ticket
        // held locally. A rejected duplicate must not invalidate that request.
        let ticket = Ticket::new(key)?;
        m.generation = m.generation.wrapping_add(1);
        (r, m.generation, ticket)
    };
    let plan = review.plan;
    let token = format!("{key:032x}");
    let input = &plan.input;
    // Never hold an application or session lock across the OS prompt.
    let answer = native(
        handle,
        "authorize",
        json!({
            "server":input.server,"payout":input.payout,"login":plan.login,
            "worker":input.worker,"mode":input.mode,"tls":input.tls,"threads":plan.threads,
            "locale":locale.chars().take(10).collect::<String>(),"token":token
        }),
    )?;
    if answer.epoch != token {
        return Err("denied".into());
    }
    verify(&answer.path)?;
    let until = Instant::now() + Duration::from_secs(8);
    while !ticket.ready()? {
        if Instant::now() >= until {
            return Err("notifications".into());
        }
        thread::sleep(Duration::from_millis(80));
    }
    eligible(app)?;
    let mut m = lock(&app.mining);
    if m.generation != generation
        || review.epoch != app.mail_epoch.load(Ordering::SeqCst)
        || !app.unlocked.load(Ordering::SeqCst)
    {
        return Err("expired".into());
    }
    {
        let view = lock(&app.view);
        let checked = config::review(plan.input.clone(), &view.u_address, &view.t_address)?;
        if checked.threads != plan.threads
            || checked.login != plan.login
            || view.network != Some(Network::Mainnet)
        {
            return Err("changed".into());
        }
    }
    let bytes = serde_json::to_vec(&config::as_json(&plan)).map_err(|_| "config")?;
    let dir = app
        .config_dir
        .join(format!("mining-session-{:032x}", rand::random::<u128>()));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(|_| "config")?;
    let file = dir.join("miner.json");
    let write = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .and_then(|mut f| f.write_all(&bytes));
    if write.is_err() || ticket.ready() != Ok(true) || cfg!(test) {
        let _ = fs::remove_file(&file);
        let _ = fs::remove_dir(&dir);
        return Err("denied".into());
    }
    m.reason = None;
    m.engine.start(&answer.path, &file)?;
    m.ticket = Some(ticket);
    m.live = Some(plan);
    if let Err(err) = monitor(app, generation) {
        m.close();
        return Err(err);
    }
    Ok(m.snapshot())
}
pub(super) fn handle(app: &AppState, handle: &AppHandle, req: Value) -> Result<Value, String> {
    let cmd = serde_json::from_value::<Request>(req).map_err(|_| "request")?;
    match cmd {
        Request::Start {
            id,
            confirmed,
            locale,
        } => {
            if !confirmed {
                lock(&app.mining).review = None;
                return Err("denied".into());
            }
            start(app, handle, id, locale)
        }
        Request::Stop => {
            let mut m = lock(&app.mining);
            m.close();
            Ok(m.snapshot())
        }
        Request::Heartbeat => Ok(json!(lock(&app.mining).engine.snapshot().running)),
        Request::Cancel => {
            lock(&app.mining).review = None;
            Ok(json!(true))
        }
        Request::Init => {
            eligible(app)?;
            let result = native(handle, "info", json!({}))?;
            let mut m = lock(&app.mining);
            if !app.unlocked.load(Ordering::SeqCst) {
                return Err("locked".into());
            }
            let v = lock(&app.view);
            let pools: Value = serde_json::from_str(config::CATALOG).map_err(|_| "catalog")?;
            let snapshot = m.snapshot();
            Ok(
                json!({"android":true,"ua":v.u_address,"ta":v.t_address,"cpu_model":result.cpu,
                "tiers":config::threads(),"pools":pools,"component":null,
                "package":{"name":"xmrig-zecnero","version":"rx/zecnero2","sha256":option_env!("ZECMAIL_ANDROID_MINER_SHA256")},
                "live":m.live,"snapshot":snapshot}),
            )
        }
        Request::Status => {
            if !app.unlocked.load(Ordering::SeqCst) {
                return Err("locked".into());
            }
            let snapshot = lock(&app.mining).snapshot();
            let v = lock(&app.view);
            let rewards: Vec<_> = v
                .history
                .iter()
                .filter(|h| h.is_coinbase && h.net > 0 && h.height.is_some())
                .take(4)
                .map(|h| json!([h.height, h.net.to_string(), h.confirmations]))
                .collect();
            Ok(json!({"snapshot":snapshot,"tip":v.node.tip,"peers":v.node.peers,"rewards":rewards}))
        }
        Request::Review { input } => {
            eligible(app)?;
            let mut m = lock(&app.mining);
            m.review = None;
            if m.ticket.is_some() || m.engine.snapshot().running {
                return Err("running".into());
            }
            let v = lock(&app.view);
            let plan = config::review(input, &v.u_address, &v.t_address)?;
            let id = format!("{:032x}", rand::random::<u128>());
            let result = json!({"id":id,"plan":plan});
            m.review = Some(Review {
                id,
                epoch: app.mail_epoch.load(Ordering::SeqCst),
                when: Instant::now(),
                plan,
            });
            Ok(result)
        }
    }
}
