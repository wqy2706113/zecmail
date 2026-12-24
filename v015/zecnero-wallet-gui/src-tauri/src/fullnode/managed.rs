use super::{selected, Network, RpcConfig, Status, PORT};
use fs2::FileExt;
use ring::digest::{digest, SHA256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

const BIN: &[u8] = include_bytes!(env!("ZECMAIL_NODE_BIN"));
const SHA: &str = env!("ZECMAIL_NODE_SHA256");
const SCRIPT: &str = include_str!("launch.sh");
type Outcome<T> = Result<T, &'static str>;
type Report = Arc<Mutex<Status>>;

#[derive(Default)]
pub struct Service {
    report: Report,
    worker: Mutex<Option<(mpsc::Sender<()>, thread::JoinHandle<()>)>>,
}
fn set(report: &Report, phase: &'static str, blocks: Option<u32>, peers: Option<u32>) {
    *report.lock().unwrap_or_else(|e| e.into_inner()) = Status {
        phase,
        blocks,
        peers,
        wsl: cfg!(windows),
    };
}
impl Service {
    pub fn status(&self) -> Status {
        self.report
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn select(&self, net: Network, cfg: &RpcConfig) {
        // Unit tests use synthetic wallets, never start a real mainnet node.
        if cfg!(test) {
            return;
        }
        if !selected(net, cfg) {
            self.shutdown();
            return;
        }
        let mut worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if worker.as_ref().is_some_and(|(_, t)| !t.is_finished()) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let mut rpc = cfg.clone();
        rpc.timeout_secs = 3;
        let report = self.report.clone();
        set(&report, "starting", None, None);
        let handle = thread::spawn(move || {
            let result = serve("main", rpc, &report, rx);
            set(&report, result.err().unwrap_or("off"), None, None);
        });
        *worker = Some((tx, handle));
    }
    pub fn shutdown(&self) {
        let mut worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((sender, handle)) = worker.take() {
            let _ = sender.send(());
            // Closing the pipe lets the private supervisor flush the database, even if the GUI exits.
            let deadline = Instant::now() + Duration::from_secs(8);
            while !handle.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(80));
            }
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn launcher(operation: &str, profile: &str) -> Command {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut c = Command::new(PathBuf::from(system).join("System32/wsl.exe"));
        c.creation_flags(0x08000000)
            .args(["--cd", "/", "--exec", "/bin/sh"]);
        c
    };
    #[cfg(unix)]
    let mut cmd = Command::new("/bin/sh");
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if [
            "ZECNERO",
            "ZEBRA",
            "SENTRY",
            "ZECMAIL",
            "RUST_LOG",
            "RUST_BACKTRACE",
            "BASH_ENV",
            "WSLENV",
            "ENV",
        ]
        .iter()
        .any(|s| name.starts_with(s))
        {
            cmd.env_remove(key);
        }
    }
    cmd.args(["-c", SCRIPT, "zecmail", SHA, operation, profile])
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    cmd
}
fn failure(code: Option<i32>) -> &'static str {
    match code {
        Some(40) => "nonRoot",
        Some(41) => "storage",
        Some(42) => "space",
        Some(43) => "digest",
        Some(44) => "incompatible",
        Some(45) => "config",
        Some(46) => "locked",
        Some(47) => "exited",
        _ if cfg!(windows) => "wsl",
        _ => "exited",
    }
}
fn install(profile: &str) -> Outcome<()> {
    if hex::encode(digest(&SHA256, BIN)) != SHA {
        return Err("digest");
    }
    let mut proc = launcher("install", profile)
        .spawn()
        .map_err(|_| failure(None))?;
    let mut pipe = proc.stdin.take().ok_or("pipe")?;
    // An existing, verified executable makes the installer close stdin early.
    let writer = thread::spawn(move || {
        let _ = pipe.write_all(BIN);
    });
    let until = Instant::now() + Duration::from_secs(100);
    loop {
        match proc.try_wait().map_err(|_| "pipe")? {
            Some(s) => {
                let _ = writer.join();
                return if s.success() {
                    Ok(())
                } else {
                    Err(failure(s.code()))
                };
            }
            None if Instant::now() > until => {
                let _ = proc.kill();
                let _ = proc.wait();
                return Err("timeout");
            }
            None => thread::sleep(Duration::from_millis(100)),
        }
    }
}
fn private_dir(root: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        crate::private_storage::create_private_root(root)?;
        crate::private_storage::check(root, true)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        if !root.exists() {
            fs::DirBuilder::new()
                .mode(0o700)
                .recursive(true)
                .create(root)?;
        }
        let m = root.symlink_metadata()?;
        if !m.is_dir() || m.permissions().mode() & 0o077 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    Ok(())
}
fn clean_file(path: &Path) -> io::Result<()> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => Err(io::ErrorKind::PermissionDenied.into()),
    }
}
struct Owned {
    child: Child,
    cookie: PathBuf,
    _lock: File,
}
impl Drop for Owned {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = clean_file(&self.cookie);
        let _ = self.child.wait();
    }
}
fn serve(profile: &str, cfg: RpcConfig, report: &Report, stop: mpsc::Receiver<()>) -> Outcome<()> {
    let main = profile == "main";
    let network = if main {
        Network::Mainnet
    } else {
        Network::Regtest
    };
    let port = if main { PORT } else { 39732 };
    let cookie = cfg.cookie_path.clone().ok_or("storage")?;
    let root = cookie.parent().ok_or("storage")?;
    private_dir(root).map_err(|_| "storage")?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("launcher.lock"))
        .map_err(|_| "storage")?;
    FileExt::try_lock_exclusive(&lock).map_err(|_| "locked")?;
    let notice = root.join("ZECNEROD-NOTICE.txt");
    clean_file(&notice).map_err(|_| "storage")?;
    OpenOptions::new().create_new(true).write(true).open(notice)
        .and_then(|mut f|f.write_all(include_bytes!("../../../../release-desktop/node/NOTICE.txt")))
        .map_err(|_| "storage")?;
    clean_file(&cookie).map_err(|_| "storage")?;
    for p in [port, port + 1] {
        drop(TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, p)).map_err(|_| "port")?);
    }
    install(profile)?;
    if !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        return Ok(());
    }
    let child = launcher("start", profile)
        .spawn()
        .map_err(|_| failure(None))?;
    let mut running = Owned {
        child,
        cookie,
        _lock: lock,
    };
    let pipe = running.child.stdout.take().ok_or("pipe")?;
    let (send, recv) = mpsc::channel();
    thread::spawn(move || {
        let mut line = zeroize::Zeroizing::new(String::new());
        if BufReader::new(pipe.take(1024)).read_line(&mut line).is_ok() {
            let _ = send.send(line);
        }
    });
    let start = Instant::now();
    let mut authenticated = false;
    let mut next = Instant::now();
    loop {
        if let Some(s) = running.child.try_wait().map_err(|_| "pipe")? {
            return Err(failure(s.code()));
        }
        if running
            .child
            .stdin
            .as_mut()
            .ok_or("pipe")?
            .write_all(b"check\n")
            .is_err()
        {
            return Err(failure(running.child.wait().ok().and_then(|s| s.code())));
        }
        if !authenticated {
            if start.elapsed() > Duration::from_secs(180) {
                return Err("timeout");
            }
            if let Ok(line) = recv.try_recv() {
                let data = line
                    .trim()
                    .strip_prefix("cookie ")
                    .filter(|s| {
                        s.len() < 512 && s.contains(':') && s.bytes().all(|b| b.is_ascii_graphic())
                    })
                    .ok_or("cookie")?;
                let mut options = OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                options
                    .open(&running.cookie)
                    .and_then(|mut f| f.write_all(data.as_bytes()))
                    .map_err(|_| "storage")?;
                authenticated = true;
            }
        }
        if authenticated && Instant::now() >= next {
            let s = zecnero_wallet::node_status(&cfg, network);
            if s.reachable && s.network_matches {
                set(report, "running", s.blocks, s.peers);
                next = Instant::now() + Duration::from_secs(15);
            } else {
                set(
                    report,
                    if start.elapsed() > Duration::from_secs(60) {
                        "offline"
                    } else {
                        "starting"
                    },
                    None,
                    None,
                );
                next = Instant::now() + Duration::from_secs(3);
            }
        }
        if !matches!(
            stop.recv_timeout(Duration::from_secs(1)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the pinned executable and a supported host"]
    fn managed_full_node_roundtrip() {
        let profile = format!("check-{:016x}", rand::random::<u64>());
        let root = std::env::temp_dir().join(format!("zecmail-{profile}"));
        let mut cfg = RpcConfig::default_for(Network::Regtest);
        cfg.cookie_path = Some(root.join("session.cookie"));
        cfg.url = "http://127.0.0.1:39732".into();
        cfg.timeout_secs = 3;
        let report = Report::default();
        let rep = report.clone();
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || serve(&profile, cfg, &rep, rx));
        for _ in 0..150 {
            if handle.is_finished() || report.lock().unwrap().phase == "running" {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
        let _ = tx.send(());
        assert_eq!(handle.join().unwrap(), Ok(()));
        assert_eq!(report.lock().unwrap().phase, "running");
        assert!(!root.join("session.cookie").exists());
        assert!(TcpListener::bind("127.0.0.1:39732").is_ok());
    }
}
