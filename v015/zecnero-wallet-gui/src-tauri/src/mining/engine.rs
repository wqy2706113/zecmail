//! One GUI-owned, explicitly started xmrig-zecnero child. No shell, service,
//! HTTP control port, saved logs, reconnect launcher or user-supplied arguments.
//! The caller validates the binary and creates one private directory per run.
use serde::Serialize;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::Instant,
};

#[cfg(windows)]
use std::os::windows::{
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::CommandExt,
};
#[cfg(windows)]
use windows_sys::Win32::System::{JobObjects::*, Threading::CREATE_NO_WINDOW};

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Serialize)]
pub struct Event {
    pub seq: u64,
    pub at_secs: u64,
    pub kind: String,
    pub value: Option<u64>,
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub running: bool,
    pub phase: String,
    #[cfg(target_os = "macos")]
    pub last_stop: Option<super::LastStop>,
    pub uptime_secs: u64,
    pub hashrate: Option<f64>,
    pub hashrate_60s: Option<f64>,
    pub rate_age_secs: Option<u64>,
    pub accepted: u64,
    pub rejected: u64,
    pub height: Option<u64>,
    pub difficulty: Option<String>,
    pub dataset_ready_ms: Option<u64>,
    pub threads: Option<u32>,
    // CPU READY reports worker scratchpads, separate from the RandomX dataset.
    pub memory_kib: Option<u64>,
    pub huge_pages: Option<String>,
    pub jobs: u64,
    pub latency_ms: Option<u32>,
    pub history: Vec<f64>,
    pub event_seq: u64,
    pub events: Vec<Event>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            running: false,
            phase: "idle".into(),
            #[cfg(target_os = "macos")]
            last_stop: None,
            uptime_secs: 0,
            hashrate: None,
            hashrate_60s: None,
            rate_age_secs: None,
            accepted: 0,
            rejected: 0,
            height: None,
            difficulty: None,
            dataset_ready_ms: None,
            threads: None,
            memory_kib: None,
            huge_pages: None,
            jobs: 0,
            latency_ms: None,
            history: vec![],
            event_seq: 0,
            events: vec![],
        }
    }
}

// Only this run's file and its empty directory. Never recurse into a directory.
struct Config(PathBuf);
impl Drop for Config {
    fn drop(&mut self) {
        if self.0.is_absolute() {
            if let Some(parent) = self.0.parent() {
                let _ = fs::remove_file(&self.0);
                let _ = fs::remove_dir(parent);
            }
        }
    }
}

#[cfg(windows)]
fn new_job() -> io::Result<OwnedHandle> {
    // SAFETY: Unnamed job, non-inheritable handle, one owner. The structure
    // remains valid throughout SetInformationJobObject. The job is closed on
    // every failure and by the OS if the GUI terminates abnormally.
    unsafe {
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
        Ok(job)
    }
}

struct Process {
    child: Child,
    #[cfg(windows)]
    _job: OwnedHandle,
    _config: Config,
}

impl Process {
    fn launch(mut cmd: Command, config: Config) -> io::Result<Self> {
        let root = config.0.parent().ok_or(io::ErrorKind::InvalidInput)?;
        #[cfg(windows)]
        let job = new_job()?;
        cmd.current_dir(root)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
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
        #[cfg(windows)]
        {
            // The visible dashboard owns the child and consumes its stdout.
            cmd.creation_flags(CREATE_NO_WINDOW);
            for key in [
                "SystemRoot",
                "WINDIR",
                "NUMBER_OF_PROCESSORS",
                "PROCESSOR_ARCHITECTURE",
            ] {
                if let Some(v) = std::env::var_os(key) {
                    cmd.env(key, v);
                }
            }
        }
        let proc = Process {
            child: cmd.spawn()?,
            #[cfg(windows)]
            _job: job,
            _config: config,
        };
        #[cfg(windows)]
        // SAFETY: both kernel handles are owned by proc and remain live here.
        if unsafe {
            AssignProcessToJobObject(proc._job.as_raw_handle(), proc.child.as_raw_handle())
        } == 0
        {
            // Process::drop also reaps a child that failed assignment.
            return Err(io::Error::last_os_error());
        }
        Ok(proc)
    }

    fn finish(&mut self) -> io::Result<()> {
        if self.child.try_wait()?.is_none() {
            // Exit between try_wait and kill is a successful stop, too.
            if let Err(e) = self.child.kill() {
                if self.child.try_wait()?.is_none() {
                    return Err(e);
                }
            }
            self.child.wait()?;
        }
        Ok(())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

enum StopSource {
    Requested,
    Algorithm,
    Channel,
}

#[cfg(target_os = "macos")]
impl StopSource {
    fn diagnostic(&self, child: &mut Child) -> Option<super::LastStop> {
        // The supervisor supplies the reason for a requested stop. Never
        // include the command line, child output or OS error text in IPC.
        let reason = match self {
            Self::Requested => return None,
            Self::Algorithm => "unexpected_algorithm",
            Self::Channel => {
                // macOS may deliver pipe EOF just before the exit status
                // becomes waitable. Give it a bounded 100 ms to settle, then
                // treat a still-live process as a lost telemetry channel.
                for _ in 0..10 {
                    if !matches!(child.try_wait(), Ok(None)) {
                        break;
                    }
                    thread::sleep(std::time::Duration::from_millis(10));
                }
                if matches!(child.try_wait(), Ok(Some(_))) {
                    "engine_exit"
                } else {
                    "telemetry_lost"
                }
            }
        };
        Some(super::LastStop::new(reason))
    }
}

#[derive(Default)]
struct Run {
    process: Option<Process>,
    started: Option<Instant>,
    speed_at: Option<u64>,
    data: Snapshot,
}

impl Run {
    fn tick(&mut self) {
        if let Some(start) = self.started {
            self.data.uptime_secs = start.elapsed().as_secs();
            self.data.rate_age_secs = self
                .speed_at
                .map(|at| self.data.uptime_secs.saturating_sub(at));
            if self.data.rate_age_secs.is_some_and(|age| age > 45) {
                self.data.hashrate = None;
                self.data.hashrate_60s = None;
            }
        }
    }

    fn observe(&mut self, line: &str) {
        self.tick();
        if self.data.observe(line) {
            self.speed_at = Some(self.data.uptime_secs);
        } else if self.data.rate_age_secs.is_none() {
            self.speed_at = None;
        }
        if self.data.phase == "error" {
            let _ = self.end(StopSource::Algorithm);
        }
    }

    fn end(&mut self, source: StopSource) -> Result<()> {
        if let Some(proc) = self.process.as_mut() {
            // Only the first successful end of this run owns the diagnosis.
            // In particular, a late pipe EOF cannot overwrite an explicit stop.
            #[cfg(target_os = "macos")]
            let diagnosis = source.diagnostic(&mut proc.child);
            proc.finish().map_err(|_| "stop")?;
            self.process = None;
            #[cfg(target_os = "macos")]
            {
                self.data.last_stop = diagnosis;
            }
            let event = match source {
                StopSource::Requested => "stopped",
                StopSource::Algorithm | StopSource::Channel => "error",
            };
            self.tick();
            self.started = None;
            self.data.running = false;
            self.speed_at = None;
            self.data.clear_job();
            self.data.clear_worker();
            self.data.phase = event.into();
            self.data.event(event, None);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Engine {
    run: Arc<Mutex<Run>>,
}

fn lock(run: &Mutex<Run>) -> MutexGuard<'_, Run> {
    run.lock().unwrap_or_else(|err| err.into_inner())
}

impl Engine {
    #[cfg(all(test, target_os = "macos"))]
    pub(super) fn inert_session(&mut self, marker: PathBuf) {
        // Exercise the real child ownership and monitor without hashing or networking.
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("240");
        self.launch(cmd, Config(marker)).unwrap();
    }

    /// Accept only a verified, absolute executable path and a fresh, validated
    /// config file. The basename is relative to the private working directory
    /// to avoid non-ASCII profile paths in Windows miner argument parsing.
    pub fn start(&mut self, exe: &Path, config: &Path) -> Result<()> {
        let config = Config(config.to_owned());
        if cfg!(test) || !exe.is_absolute() || !config.0.is_absolute() {
            return Err("spawn");
        }
        let mut cmd = Command::new(exe);
        cmd.arg("-c").arg(config.0.file_name().ok_or("spawn")?);
        self.launch(cmd, config)
    }

    fn launch(&mut self, cmd: Command, config: Config) -> Result<()> {
        if lock(&self.run).process.is_some() {
            return Err("running");
        }
        let mut proc = Process::launch(cmd, config).map_err(|_| "spawn")?;
        let stdout = proc.child.stdout.take().ok_or("spawn")?;
        // A late reader can only touch its own session, never a restarted one.
        let mut run = Run {
            process: Some(proc),
            started: Some(Instant::now()),
            ..Run::default()
        };
        run.data.running = true;
        run.data.phase = "starting".into();
        run.data.event("starting", None);
        let next = Arc::new(Mutex::new(run));
        let reader = Arc::clone(&next);
        thread::Builder::new()
            .name("mining-telemetry".into())
            .spawn(move || {
                lines(stdout, |line| {
                    let mut s = lock(&reader);
                    if s.data.running {
                        s.observe(line);
                    }
                });
                // Any unexpected exit, broken pipe, or loss of the telemetry
                // channel shuts this session down. Never restart automatically.
                let _ = lock(&reader).end(StopSource::Channel);
            })
            .map_err(|_| "spawn")?;
        self.run = next;
        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> {
        lock(&self.run).end(StopSource::Requested)
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let mut run = lock(&self.run);
        run.tick();
        run.data.clone()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

// XMRig with colors disabled writes one record per stdout line. Bound memory
// independently of newlines. Discard oversized/invalid lines in their entirety.
fn lines(mut source: impl Read, mut observe: impl FnMut(&str)) {
    let mut buf = [0u8; 4096];
    let mut record = [0u8; 2048];
    let mut len = 0;
    loop {
        let n = match source.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        for &b in &buf[..n] {
            if b == b'\n' {
                if let Some(s) = record.get(..len).and_then(|s| std::str::from_utf8(s).ok()) {
                    observe(s.trim());
                }
                len = 0;
            } else if len < record.len() {
                record[len] = b;
                len += 1;
            } else {
                len = record.len() + 1;
            }
        }
    }
}

fn count(s: &str) -> Option<u64> {
    s.parse::<u64>()
        .ok()
        .filter(|n| *n <= 9_007_199_254_740_991)
}

fn rate(s: &str, unit: &str) -> Option<f64> {
    let scale = match unit {
        "H/s" => 1.0,
        "kH/s" | "KH/s" => 1e3,
        "MH/s" => 1e6,
        "GH/s" => 1e9,
        _ => return None,
    };
    let value = s.parse::<f64>().ok()? * scale;
    (0.0..=1e15).contains(&value).then_some(value)
}

// Preserve the miner's compact precision. A rounded "123K" cannot tell us
// the exact Stratum target. Arbitrary response strings must never reach IPC.
fn difficulty(token: &str) -> Option<String> {
    if token.len() > 16 {
        return None;
    }
    let value = token.strip_suffix(['K', 'M', 'G']).unwrap_or(token);
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let valid = match value.split_once('.') {
        Some((whole, frac)) => digits(whole) && digits(frac),
        None => digits(value),
    };
    (valid && value.bytes().any(|b| matches!(b, b'1'..=b'9'))).then(|| token.to_owned())
}

fn page_ratio(token: &str) -> Option<String> {
    let (used, total) = token.split_once('/')?;
    let used = used.parse::<u32>().ok()?;
    let total = total.parse::<u32>().ok()?;
    (used <= total && total > 0).then(|| format!("{used}/{total}"))
}

impl Snapshot {
    fn clear_job(&mut self) {
        self.height = None;
        self.difficulty = None;
        self.hashrate = None;
        self.hashrate_60s = None;
        self.rate_age_secs = None;
        self.latency_ms = None;
    }

    fn clear_worker(&mut self) {
        self.dataset_ready_ms = None;
        self.threads = None;
        self.memory_kib = None;
        self.huge_pages = None;
    }

    fn event(&mut self, kind: &'static str, value: Option<u64>) {
        // Multiple events can arrive in one second. The UI consumes each
        // once even when polling repeatedly or after the ring rotates.
        self.event_seq = self.event_seq.saturating_add(1);
        if self.events.len() >= 24 {
            self.events.remove(0);
        }
        self.events.push(Event {
            seq: self.event_seq,
            at_secs: self.uptime_secs,
            kind: kind.to_owned(),
            value,
        });
    }

    // Parse a fixed vocabulary and numeric fields only. Never send hostnames,
    // config paths, rejected login strings or other miner output to the UI.
    // Returns true only on a fresh 10-second rate observation.
    fn observe(&mut self, line: &str) -> bool {
        let text = if let Some(l) = line.strip_prefix('[') {
            let Some((stamp, rest)) = l.split_once(']') else {
                return false;
            };
            if !stamp
                .bytes()
                .all(|b| b.is_ascii_digit() || b" -:.".contains(&b))
            {
                return false;
            }
            rest.trim_start()
        } else {
            line
        };
        let parts: Vec<_> = text.split_ascii_whitespace().take(32).collect();
        match parts.as_slice() {
            ["net", "use", "pool", ..] => {
                self.phase = "connecting".into();
                self.clear_job();
                self.event("connected", None);
            }
            ["net", "new", "job", "from", _, rest @ ..] => {
                // The miner negotiates jobs with the pool. Abort if its own
                // job announcement reports an unexpected or missing algorithm.
                let algo = rest.windows(2).find(|w| w[0] == "algo").map(|w| w[1]);
                if !matches!(algo, Some("rx/zecnero2" | "randomx/zecnero2" | "rx/zmr2")) {
                    self.phase = "error".into();
                    self.clear_job();
                    return false;
                }
                self.jobs = self.jobs.saturating_add(1);
                self.difficulty = rest
                    .windows(2)
                    .find(|w| w[0] == "diff")
                    .and_then(|w| difficulty(w[1]));
                self.height = rest
                    .windows(2)
                    .find(|w| w[0] == "height")
                    .and_then(|w| count(w[1]));
                if self.phase != "mining" {
                    self.phase = "initializing".into();
                }
                self.event("job", self.height);
            }
            ["randomx", "init", "dataset", ..] if self.phase != "disconnected" => {
                self.phase = "initializing".into();
                self.clear_worker();
                self.hashrate = None;
                self.hashrate_60s = None;
                self.rate_age_secs = None;
                self.event("dataset", None);
            }
            ["randomx", "dataset", "ready", elapsed, "ms)"]
            | ["randomx", _, "dataset", "ready", elapsed, "ms)"]
                if self.phase != "disconnected" =>
            {
                // A NUMA-enabled build also prefixes the line with a node ID.
                if parts.len() == 6
                    && !parts[1]
                        .strip_prefix('#')
                        .is_some_and(|n| count(n).is_some())
                {
                    return false;
                }
                if let Some(ms) = elapsed.strip_prefix('(').and_then(count) {
                    self.dataset_ready_ms = Some(ms);
                    self.event("dataset_ready", Some(ms));
                }
            }
            ["cpu", "READY", "threads", p, rest @ ..] if self.phase != "disconnected" => {
                if let Some(n) = p
                    .split('/')
                    .next()
                    .and_then(|s| s.parse::<u32>().ok())
                    .filter(|n| *n > 0)
                {
                    self.threads = Some(n);
                    self.memory_kib = rest
                        .windows(3)
                        .find(|w| w[0] == "memory" && w[2] == "KB")
                        .and_then(|w| count(w[1]));
                    self.huge_pages = rest
                        .windows(4)
                        .find(|w| w[0] == "huge" && w[1] == "pages" && w[2].ends_with('%'))
                        .and_then(|w| page_ratio(w[3]));
                    self.phase = "mining".into();
                    self.event("ready", Some(n.into()));
                }
            }
            ["miner", "speed", "10s/60s/15m", short, minute, _, unit, ..]
                if !matches!(self.phase.as_str(), "disconnected" | "connecting") =>
            {
                self.hashrate = rate(short, unit);
                // Read both windows from one sample. Never estimate a minute
                // from a series of overlapping 10-second measurements.
                self.hashrate_60s = self.hashrate.and_then(|_| rate(minute, unit));
                self.rate_age_secs = self.hashrate.map(|_| 0);
                if let Some(h) = self.hashrate {
                    if h > 0.0 {
                        self.phase = "mining".into();
                    }
                    if self.history.len() >= 90 {
                        self.history.remove(0);
                    }
                    self.history.push(h);
                    self.event("speed", Some(h.round() as u64));
                    return true;
                }
            }
            ["cpu", kind @ ("accepted" | "rejected"), pair, "diff", ..]
                if self.phase != "disconnected" =>
            {
                let counters = pair
                    .strip_prefix('(')
                    .and_then(|p| p.strip_suffix(')'))
                    .and_then(|p| p.split_once('/'))
                    .and_then(|(a, r)| Some((count(a)?, count(r)?)));
                if let Some((ok, bad)) = counters {
                    // The pair is accepted/rejected, not accepted/total.
                    self.accepted = ok;
                    self.rejected = bad;
                    self.latency_ms = text
                        .strip_suffix(" ms)")
                        .and_then(|s| s.rsplit_once('('))
                        .and_then(|(_, n)| n.parse().ok());
                    if *kind == "accepted" {
                        self.event("accepted", Some(ok));
                    } else {
                        self.event("rejected", Some(bad));
                    }
                }
            }
            ["net", "no", "active", "pools,", ..]
            | ["net", _, "connect", "error:", ..]
            | ["net", _, "DNS", "error:", ..]
            | ["net", _, "read", "error:", ..]
            | ["net", _, "login", "error:", ..]
            | ["net", _, "TLS", "error:", ..] => {
                if self.phase != "disconnected" {
                    self.phase = "disconnected".into();
                    self.clear_job();
                    self.event("disconnected", None);
                }
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[test]
    fn captures_real_format_without_serializing_raw_lines() {
        let mut s = Snapshot::default();
        for line in [
            "[2026-02-14 12:34:56.738]  net      use pool private-address.invalid:3334 TLSv1.3",
            "net new job from private-address.invalid:3334 diff 51.2K algo rx/zecnero2 height 16755 (2 tx)",
            "randomx  init dataset algo rx/zecnero2 (8 threads) seed deadbeef",
            "randomx  dataset ready (1234 ms)",
            "cpu      READY threads 7/8 (7) huge pages 0% 0/7 memory 14336 KB (241 ms)",
            "miner    speed 10s/60s/15m 14820.2 n/a n/a H/s max 15000.3 H/s",
            "cpu      accepted (257/0) diff 43K (45 ms)",
            "cpu      rejected (257/1) diff 43K \"private-address nu1PAYEE\" (33 ms)",
        ] {
            s.observe(line);
        }
        assert_eq!(s.phase, "mining");
        assert_eq!(s.jobs, 1);
        assert_eq!(s.height, Some(16755));
        assert_eq!(s.difficulty.as_deref(), Some("51.2K"));
        assert_eq!(s.dataset_ready_ms, Some(1234));
        assert_eq!(s.events[3].kind, "dataset_ready");
        assert_eq!(s.events[3].value, Some(1234));
        assert_eq!(s.threads, Some(7));
        assert_eq!(s.memory_kib, Some(14336));
        assert_eq!(s.huge_pages.as_deref(), Some("0/7"));
        assert_eq!(s.hashrate, Some(14820.2));
        assert_eq!(s.rate_age_secs, Some(0));
        assert_eq!(s.history, vec![14820.2]);
        assert_eq!((s.accepted, s.rejected), (257, 1));
        assert_eq!(s.latency_ms, Some(33));
        let json = serde_json::to_string(&s).unwrap();
        for secret in ["private-address", "nu1PAYEE", "deadbeef"] {
            assert!(!json.contains(secret));
        }
        s.observe("net no active pools, stop mining");
        assert_eq!(s.phase, "disconnected");
        assert_eq!(s.hashrate, None);
        assert!(s.height.is_none() && s.difficulty.is_none() && s.rate_age_secs.is_none());
        assert!(!s.observe("miner speed 10s/60s/15m 1.2 n/a n/a MH/s"));
        s.observe("cpu accepted (258/1) diff 51.2K (37 ms)");
        assert_eq!(s.accepted, 257);
        assert_eq!(s.latency_ms, None);
        s.observe("net new job from 127.0.0.1:3333 diff 1K algo rx/zecnero2");
        assert_eq!(s.height, None);
        assert_eq!(s.difficulty.as_deref(), Some("1K"));
        assert!(s.observe("miner speed 10s/60s/15m 1.2 n/a n/a MH/s"));
        assert_eq!(s.hashrate, Some(1_200_000.0));
    }

    #[test]
    fn job_and_worker_fields_are_bounded_and_do_not_leak_between_updates() {
        let mut s = Snapshot::default();
        for val in ["51.2K", "51200", "1024M", "321G"] {
            s.observe(&format!(
                "net new job from localhost:3333 diff {val} algo rx/zecnero2"
            ));
            assert_eq!(s.difficulty.as_deref(), Some(val));
        }
        for val in [
            "secret",
            "1K<script>",
            "NaN",
            "12..4",
            "9K2",
            ".",
            "0K",
            "-1",
            "1e4",
            "12345678901234567",
        ] {
            s.observe(&format!(
                "net new job from localhost:3333 diff {val} algo rx/zecnero2"
            ));
            assert_eq!(s.difficulty, None);
        }
        s.observe("randomx #0 dataset ready (714 ms)");
        assert_eq!(s.dataset_ready_ms, Some(714));
        s.observe("cpu READY threads 8/8 (8) huge pages 88% 7/8 memory 16384 KB (73 ms)");
        assert_eq!(s.huge_pages.as_deref(), Some("7/8"));
        assert_eq!(s.memory_kib, Some(16384));
        s.observe("cpu READY threads 8/8 (8) huge pages 88% 9/8 memory secret KB (73 ms)");
        assert_eq!(s.huge_pages, None);
        assert_eq!(s.memory_kib, None);
        s.observe("randomx init dataset algo rx/zecnero2 (8 threads) seed secret");
        s.observe("randomx dataset ready (secret ms)");
        assert_eq!(s.phase, "initializing");
        assert!(s.dataset_ready_ms.is_none() && s.threads.is_none());
        assert!(!serde_json::to_string(&s).unwrap().contains("secret"));
    }

    #[test]
    fn minute_rate_matches_standalone_and_clears_with_worker_and_connection() {
        let mut s = Snapshot::default();
        s.observe("cpu READY threads 12/12 (12) huge pages 0% 0/12 memory 24576 KB (3 ms)");
        assert_eq!(s.threads, Some(12));
        let sample = "miner speed 10s/60s/15m 3958.6 3956.8 n/a H/s max 3978.7 H/s";
        assert!(s.observe(sample));
        assert_eq!((s.hashrate, s.hashrate_60s), (Some(3958.6), Some(3956.8)));
        assert!(s.observe("miner speed 10s/60s/15m 2.50 3.91 n/a kH/s"));
        assert_eq!(s.hashrate_60s, Some(3910.0));
        for missing in ["n/a", "-1", "NaN", "inf"] {
            assert!(s.observe(&format!("miner speed 10s/60s/15m 2500 {missing} n/a H/s")));
            assert_eq!(s.hashrate_60s, None);
        }
        s.observe(sample);
        s.observe("randomx init dataset algo rx/zecnero2 (12 threads)");
        assert_eq!(s.hashrate_60s, None);
        s.observe(sample);
        s.observe("net no active pools, stop mining");
        assert_eq!(s.hashrate_60s, None);
    }

    #[test]
    fn zero_rate_is_a_sample_but_expiry_and_disconnect_are_distinct() {
        let mut run = Run {
            started: Some(Instant::now()),
            ..Run::default()
        };
        run.observe("miner speed 10s/60s/15m 0 1499 n/a H/s");
        assert_eq!(run.data.hashrate_60s, Some(1499.0));
        assert_eq!(run.data.hashrate, Some(0.0));
        assert_eq!(run.data.rate_age_secs, Some(0));
        run.started = Some(Instant::now() - Duration::from_secs(60));
        run.tick();
        assert_eq!(run.data.hashrate, None);
        assert_eq!(run.data.hashrate_60s, None);
        assert!(run.data.rate_age_secs.unwrap() > 45);
        run.observe("net no active pools, stop mining");
        run.tick();
        assert!(run.data.rate_age_secs.is_none() && run.speed_at.is_none());
        run.observe("net new job from local:3333 diff 9999 algo rx/zecnero2");
        run.observe("miner speed 10s/60s/15m 1501 n/a n/a H/s");
        assert_eq!(run.data.hashrate, Some(1501.0));
        assert_eq!(run.data.rate_age_secs, Some(0));
    }

    #[test]
    fn bounded_lines_and_numeric_telemetry() {
        let mut s = Snapshot::default();
        let mut input = vec![b' '; 2050];
        input.extend_from_slice(
            b"cpu accepted (999/0) diff 5 (7 ms)\r\n\xffcpu accepted (500/0) diff 7 (8 ms)\n",
        );
        input.extend_from_slice(b"net invalid worker cpu accepted (99/0) diff 2 (8 ms)\n");
        input.extend_from_slice(b"cpu accepted (1/0) diff 2 (15 ms)\r\n");
        input.extend_from_slice(b"cpu accepted (999999999999999999/7) diff 7 (9 ms)\n");
        lines(&input[..], |line| {
            s.observe(line);
        });
        assert_eq!((s.accepted, s.rejected, s.events.len()), (1, 0, 1));
        for invalid in ["-4", "inf", "NaN", "n/a", "1e38"] {
            assert!(!s.observe(&format!("miner speed 10s/60s/15m {invalid} n/a n/a H/s")));
            assert!(s.hashrate.is_none());
        }
        for _ in 0..400 {
            assert!(s.observe("miner speed 10s/60s/15m 3.14 n/a n/a kH/s"));
        }
        assert_eq!(s.history.len(), 90);
        assert_eq!(s.events.len(), 24);
        assert_eq!(s.event_seq, 401);
        assert_eq!(s.events[0].seq, 378);
        assert_eq!(s.events.last().unwrap().seq, s.event_seq);
        assert_eq!(s.hashrate, Some(3140.0));
        let mut run = Run {
            data: s,
            started: Some(Instant::now() - Duration::from_secs(60)),
            speed_at: Some(1),
            ..Run::default()
        };
        run.tick();
        assert_eq!(run.data.hashrate, None);
    }

    fn fixture() -> PathBuf {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("zecmail-mining-test-{}-{now}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let config = dir.join("test.json");
        fs::write(&config, b"{}").unwrap();
        config
    }

    #[test]
    fn inert_child_lifecycle() {
        // Re-run only this test, with an explicit test-harness marker. This
        // covers process ownership, pipes, EOF and cleanup without a network,
        // a miner installation, a wallet profile or any hashing.
        const WAIT: &str = "__fixture_keep_alive__";
        const EXIT: &str = "__fixture_sudden_exit__";
        const WRONG: &str = "__fixture_wrong_algo__";
        if let Some(marker) = std::env::args().find(|s| s == WAIT || s == EXIT || s == WRONG) {
            println!("\nminer speed 10s/60s/15m 87.6 n/a n/a H/s\n");
            if marker == WRONG {
                println!("net new job from host.invalid:1 diff 1K algo wrong");
            }
            if marker != EXIT {
                thread::sleep(Duration::from_secs(15));
            }
            return;
        }
        let child = |marker: &str| {
            let test = format!(
                "{}::inert_child_lifecycle",
                module_path!().split_once("::").unwrap().1
            );
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args([
                "--exact",
                &test,
                "--test-threads=1",
                "--nocapture",
                "--skip",
                marker,
            ]);
            cmd
        };
        let mut engine = Engine::default();
        assert_eq!(engine.snapshot().phase, "idle");
        let bad = fixture();
        assert_eq!(engine.start(Path::new("no-miner"), &bad), Err("spawn"));
        assert!(!bad.exists());
        for marker in [WAIT, EXIT, WRONG, WAIT] {
            let file = fixture();
            engine.launch(child(marker), Config(file.clone())).unwrap();
            let until = Instant::now() + Duration::from_secs(8);
            loop {
                let s = engine.snapshot();
                if (marker == WAIT && s.hashrate == Some(87.6)) || (marker != WAIT && !s.running) {
                    assert_eq!(s.history, vec![87.6]);
                    assert_eq!(s.events.first().unwrap().seq, 1);
                    assert!(s.height.is_none() && s.difficulty.is_none());
                    break;
                }
                assert!(Instant::now() < until, "fixture timeout at {}", s.phase);
                thread::sleep(Duration::from_millis(20));
            }
            if marker == WAIT {
                let duplicate = fixture();
                assert_eq!(
                    engine.launch(child(WAIT), Config(duplicate.clone())),
                    Err("running")
                );
                assert!(!duplicate.exists());
                assert!(engine.snapshot().running);
                engine.stop().unwrap();
                assert_eq!(engine.snapshot().phase, "stopped");
                #[cfg(target_os = "macos")]
                {
                    lock(&engine.run).end(StopSource::Channel).unwrap();
                    assert!(engine.snapshot().last_stop.is_none());
                }
            } else {
                assert_eq!(engine.snapshot().phase, "error");
                #[cfg(target_os = "macos")]
                {
                    let previous = engine.snapshot().last_stop.unwrap();
                    assert_eq!(
                        previous.reason,
                        if marker == EXIT {
                            "engine_exit"
                        } else {
                            "unexpected_algorithm"
                        }
                    );
                    assert!(previous.at > 0);
                    engine.stop().unwrap();
                    lock(&engine.run).end(StopSource::Channel).unwrap();
                    let current = engine.snapshot().last_stop.unwrap();
                    assert_eq!(current.reason, previous.reason);
                    assert_eq!(current.at, previous.at);
                }
            }
            assert!(!engine.snapshot().running);
            assert!(engine.snapshot().hashrate.is_none());
            assert!(!file.exists());
        }
        #[cfg(target_os = "macos")]
        {
            // Simulate losing the reader while the inert child is still alive.
            let file = fixture();
            engine.launch(child(WAIT), Config(file.clone())).unwrap();
            assert!(engine.snapshot().last_stop.is_none());
            lock(&engine.run).end(StopSource::Channel).unwrap();
            let s = engine.snapshot();
            assert!(!s.running);
            assert_eq!(s.phase, "error");
            assert_eq!(s.last_stop.unwrap().reason, "telemetry_lost");
            assert!(!file.exists());
        }
        let file = fixture();
        engine.launch(child(WAIT), Config(file.clone())).unwrap();
        let run = engine.run.clone();
        drop(engine);
        assert!(!lock(&run).data.running);
        assert!(!file.exists());
    }
}
