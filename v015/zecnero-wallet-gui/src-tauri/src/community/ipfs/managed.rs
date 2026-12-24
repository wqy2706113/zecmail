//! Desktop standalone Kubo. The executable is part of the build,
//! never fetched at runtime. No shell, PATH lookup, user's IPFS_PATH, RPC
//! credentials or external gateway is used for this node.
use super::Backend;
use fs2::FileExt;
use ring::digest::{Context, SHA256};
use serde_json::{json, Value};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
#[cfg(windows)]
use std::os::windows::{
    fs::OpenOptionsExt,
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::CommandExt,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
#[cfg(windows)]
use windows_sys::Win32::{
    Storage::FileSystem::FILE_SHARE_READ,
    System::{JobObjects::*, Threading::CREATE_NO_WINDOW},
};
use zeroize::Zeroizing;

#[cfg(unix)]
const KUBO: &[u8] = include_bytes!(concat!(env!("ZECMAIL_KUBO_DIR"), "/ipfs"));
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const DIGEST: &str = "4e79a1df3798e0685b7cdd22e9c22c2cf8a820306196e9a9046c625db8aa0f94";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const DIGEST: &str = "3800b067c1d79cdaaa532b73ee7ff1ec6cc29040f0613b1865a338a3e02aeea5";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const DIGEST: &str = "1cdd3f5b915bdef2682aae49a14a15ee042c758d57b4d291758f269888c37941";
#[cfg(windows)]
const KUBO: &[u8] = include_bytes!(concat!(env!("ZECMAIL_KUBO_DIR"), "/ipfs.exe"));
#[cfg(windows)]
const DIGEST: &str = "5e58e80850d09a2574291d9b8760f5a841b87c5f0bffebe9f0b146ebf8b6f636";
const ERROR: &str = "Could not start built-in IPFS. Check disk space and restart ZecMail.";

#[cfg(windows)]
type Job = OwnedHandle;
#[cfg(unix)]
type Job = ();

pub(in super::super) struct Node {
    pub(super) backend: Backend,
    child: Child,
    _job: Job,
    _image: File,
    _lease: File,
}

fn checked_image(root: &Path) -> io::Result<(PathBuf, File)> {
    let exe = root.join(if cfg!(windows) {
        "kubo-0.43.2.exe"
    } else {
        "kubo-0.43.2"
    });
    if !exe.try_exists()? {
        let tmp = root.join(format!("{:032x}.tmp", rand::random::<u128>()));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        opts.mode(0o600);
        let mut out = opts.open(&tmp)?;
        out.write_all(KUBO)?;
        out.sync_all()?;
        drop(out);
        fs::rename(tmp, &exe)?;
    }
    if !exe.symlink_metadata()?.is_file() {
        return Err(io::Error::other("invalid executable"));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    options.share_mode(FILE_SHARE_READ);
    let mut image = options.open(&exe)?;
    if image.metadata()?.len() != KUBO.len() as u64 {
        return Err(io::Error::other("wrong length"));
    }
    let mut context = Context::new(&SHA256);
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = image.read(&mut buf)?;
        if n == 0 {
            break;
        }
        context.update(&buf[..n]);
    }
    if hex::encode(context.finish().as_ref()) != DIGEST {
        return Err(io::Error::other("unexpected Kubo image"));
    }
    #[cfg(unix)]
    image.set_permissions(fs::Permissions::from_mode(0o700))?;
    for (name, text) in [
        (
            "LICENSE",
            include_bytes!(concat!(env!("ZECMAIL_KUBO_DIR"), "/LICENSE")).as_slice(),
        ),
        (
            "LICENSE-MIT",
            include_bytes!(concat!(env!("ZECMAIL_KUBO_DIR"), "/LICENSE-MIT")).as_slice(),
        ),
        (
            "LICENSE-APACHE",
            include_bytes!(concat!(env!("ZECMAIL_KUBO_DIR"), "/LICENSE-APACHE")).as_slice(),
        ),
    ] {
        let path = root.join(name);
        if !path.try_exists()? {
            File::create_new(path)?.write_all(text)?;
        }
    }
    Ok((exe, image))
}

fn run(path: &Path, root: &Path, args: &[&str]) -> io::Result<(Child, Job)> {
    // KILL_ON_JOB_CLOSE also handles the WebView host exiting without destructors.
    // SAFETY: the job is unnamed, non-inheritable and owned by a single handle.
    #[cfg(windows)]
    let job = unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        job
    };
    #[cfg(unix)]
    let job = ();
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.current_dir(root)
        .env_clear()
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    for name in [
        "SystemRoot",
        "WINDIR",
        "NUMBER_OF_PROCESSORS",
        "PROCESSOR_ARCHITECTURE",
    ] {
        if let Some(v) = std::env::var_os(name) {
            cmd.env(name, v);
        }
    }
    for key in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "TMPDIR",
        "TMP",
        "TEMP",
    ] {
        cmd.env(key, root);
    }
    cmd.env("IPFS_PATH", root.join("repo"));
    #[cfg(unix)]
    let child = cmd.spawn()?;
    #[cfg(windows)]
    let mut child = cmd.spawn()?;
    // SAFETY: both handles remain valid through the call.
    #[cfg(windows)]
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
        let err = io::Error::last_os_error();
        let _ = child.kill();
        let _ = child.wait();
        return Err(err);
    }
    Ok((child, job))
}

fn wait(child: &mut Child, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if let Ok(Some(status)) = child.try_wait() {
            return status.success();
        }
        sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

fn configure(c: &mut Value, port: u16, secret: &str) {
    c["Addresses"]["API"] = json!(format!("/ip4/127.0.0.1/tcp/{port}"));
    c["Addresses"]["Gateway"] = json!([]);
    c["Gateway"]["NoFetch"] = json!(true);
    let mut allowed = vec![
        "/api/v0/id",
        "/api/v0/block/get",
        "/api/v0/block/put",
        "/api/v0/pin/ls",
        "/api/v0/provide/once",
        "/api/v0/shutdown",
    ];
    if cfg!(test) {
        // Test binaries never join the public swarm. No path or flag from IPC
        // can enable test-only peer control on a shipped build.
        allowed.extend(["/api/v0/swarm/connect", "/api/v0/repo/gc"]);
        c["Addresses"]["Swarm"] = json!(["/ip4/127.0.0.1/tcp/0"]);
        c["Bootstrap"] = json!([]);
        c["AutoConf"]["Enabled"] = json!(false);
        c["Discovery"]["MDNS"]["Enabled"] = json!(false);
        c["Swarm"]["DisableNatPortMap"] = json!(true);
        c["Swarm"]["RelayClient"]["Enabled"] = json!(false);
    } else {
        c["Addresses"]["Swarm"] = json!([
            "/ip4/0.0.0.0/tcp/0",
            "/ip4/0.0.0.0/udp/0/quic-v1",
            "/ip6/::/tcp/0",
            "/ip6/::/udp/0/quic-v1"
        ]);
    }
    c["Routing"]["Type"] = json!("dhtclient");
    c["Routing"]["DelegatedRouters"] = json!([]);
    c["API"] = json!({"HTTPHeaders":{},"Authorizations":{"zecmail":{
        "AuthSecret":format!("bearer:{secret}"),"AllowedPaths":allowed}}});
    c["Datastore"]["StorageMax"] = json!("1GB");
    c["Provide"]["Strategy"] = json!("pinned");
    c["Import"]["FastProvideRoot"] = json!(true);
    c["Swarm"]["RelayService"]["Enabled"] = json!(false);
}

impl Node {
    pub(in super::super) fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub(in super::super) fn start(root: &Path, active: impl Fn() -> bool) -> Result<Self, String> {
        Self::spawn(root, active).map_err(|_| ERROR.to_string())
    }

    fn spawn(root: &Path, active: impl Fn() -> bool) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let root = std::path::absolute(root)?;
        if !root.symlink_metadata()?.is_dir() {
            return Err(io::Error::other("invalid Kubo directory"));
        }
        #[cfg(unix)]
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
        let lease = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("owned.lock"))?;
        lease.try_lock_exclusive()?;
        let (path, image) = checked_image(&root)?;
        let cfg = root.join("repo/config");
        if !cfg.try_exists()? {
            let (mut init, _job) = run(&path, &root, &["init", "--offline", "--empty-repo"])?;
            if !wait(&mut init, Duration::from_secs(20)) {
                return Err(io::Error::other("init failed"));
            }
        }
        let mut c: Value = serde_json::from_slice(&fs::read(&cfg)?)?;
        let peer = c["Identity"]["PeerID"]
            .as_str()
            .ok_or(io::Error::other("missing id"))?
            .to_string();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let token = Zeroizing::new(hex::encode(rand::random::<[u8; 32]>()));
        configure(&mut c, port, &token);
        let tmp = root.join(format!("config-{:032x}", rand::random::<u128>()));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        opts.mode(0o600);
        let mut out = opts.open(&tmp)?;
        serde_json::to_writer(&mut out, &c)?;
        out.sync_all()?;
        drop(out);
        fs::rename(tmp, cfg)?;
        let backend = Backend {
            kubo: format!("http://127.0.0.1:{port}"),
            gateway: None,
            authorization: Some(Zeroizing::new(format!("Bearer {}", token.as_str()))),
        };
        // A lock during offline initialization cancels public participation.
        if !active() {
            return Err(io::Error::other("closed"));
        }
        drop(listener);
        let (child, job) = run(&path, &root, &["daemon", "--enable-gc", "--migrate=false"])?;
        let mut node = Self {
            backend,
            child,
            _job: job,
            _image: image,
            _lease: lease,
        };
        let start = Instant::now();
        while active() && node.running() && start.elapsed() < Duration::from_secs(30) {
            if let Ok(response) = node.command("id") {
                if response.into_json::<Value>().is_ok_and(|v| v["ID"] == peer) {
                    return Ok(node);
                }
            }
            sleep(Duration::from_millis(150));
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "node not ready"))
    }

    fn command(&self, path: &str) -> Result<ureq::Response, ureq::Error> {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .try_proxy_from_env(false)
            .timeout(Duration::from_secs(2))
            .build();
        self.backend
            .authorize(agent.post(&format!("{}/api/v0/{path}", self.backend.kubo)))
            .call()
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        if self.running() {
            let _ = self.command("shutdown");
            wait(&mut self.child, Duration::from_secs(3));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::io::Cursor;
    impl crate::commands::community::Session {
        pub(crate) fn test_ipfs_connect(&self, other: &Self) {
            let from = self.ipfs.lock().unwrap();
            let to = other.ipfs.lock().unwrap();
            connect(from.as_ref().unwrap(), to.as_ref().unwrap());
        }
        pub(crate) fn test_ipfs_idle(&self) -> bool {
            self.ipfs.lock().unwrap().is_none()
        }
    }
    fn connect(a: &Node, b: &Node) {
        let id = b.command("id").unwrap().into_json::<Value>().unwrap();
        let addrs = id["Addresses"].as_array().unwrap();
        let local = addrs
            .iter()
            .filter_map(|v| v.as_str())
            .find(|s| s.starts_with("/ip4/127.0.0.1/tcp/") && s.contains("/p2p/"))
            .unwrap();
        a.command(&format!("swarm/connect?arg={local}")).unwrap();
    }

    #[test]
    #[ignore = "starts three isolated loopback Kubo instances in temporary directories"]
    fn managed_ipfs_roundtrip() {
        use super::super::super::tests::Scratch;
        let fresh = Scratch::new();
        let ipc = |name: &str| Node::start(&fresh.0.join(name), || true).unwrap();
        let a = ipc("a");
        let b = ipc("b");
        assert!(Node::start(&fresh.0.join("b"), || true).is_err());
        let url = format!("{}/api/v0/id", a.backend.kubo);
        assert!(matches!(
            ureq::post(&url).call(),
            Err(ureq::Error::Status(401 | 403, _))
        ));
        assert!(a.command("config/show").is_err());
        let mut png = Cursor::new(Vec::new());
        image::RgbImage::from_fn(540, 360, |x, y| image::Rgb([x as u8, y as u8, 120]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = STANDARD.encode(png.into_inner());
        // Upload must fail closed until the node can announce the CID to peers.
        assert!(a
            .backend
            .upload(&png)
            .is_err_and(|error| error.contains("announcement failed")));
        connect(&b, &a);
        let image = a.backend.upload(&png).unwrap();
        assert_ne!(image.cid, image.thumb);
        let kept = b.backend.keep(&fresh.0.join("b-cache"), &image).unwrap();
        assert!(kept > 0);
        drop(a);
        assert!(ureq::post(&url).call().is_err());
        let _gc = b.command("repo/gc").unwrap().into_string().unwrap();
        drop(b);
        let b = ipc("b");
        for cid in [&image.cid, &image.thumb] {
            let pins = b
                .command(&format!("pin/ls?arg={cid}&type=recursive"))
                .unwrap()
                .into_json::<Value>()
                .unwrap();
            assert_eq!(pins["Keys"][cid]["Type"], "recursive");
        }
        let c = ipc("c");
        connect(&c, &b);
        let cache = fresh.0.join("c-cache");
        assert!(!cache.exists());
        for cid in [&image.cid, &image.thumb] {
            assert!(c
                .backend
                .load(&cache, cid)
                .unwrap()
                .starts_with("data:image/"));
        }
        assert_eq!(
            fs::metadata(cache.join(image.cid)).unwrap().len()
                + fs::metadata(cache.join(image.thumb)).unwrap().len(),
            kept as u64
        );
    }
}
