//! A small, single-writer relay. Bind loopback only. Put a body/time/rate
//! limiting HTTPS reverse proxy in front for access from other devices.
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tiny_http::{Method, Request, Response, Server};
use zsocial::{Event, Page, MAX_BYTES, MAX_EVENTS, MAX_WIRE, PAGE};
mod sealed;

#[derive(Default)]
struct Log {
    events: Vec<Event>,
    ids: HashSet<String>,
    sequences: HashSet<(String, u64)>,
    bytes: usize,
}
impl Log {
    fn check(&self, e: &Event) -> Result<(), u16> {
        if self.ids.contains(&e.id) {
            return Err(409);
        }
        if self.sequences.contains(&(e.author.clone(), e.seq)) {
            return Err(422);
        }
        if self.events.len() >= MAX_EVENTS || self.bytes + e.wire_len() > MAX_BYTES {
            return Err(507);
        }
        Ok(())
    }
    fn append(&mut self, e: Event) {
        self.ids.insert(e.id.clone());
        self.sequences.insert((e.author.clone(), e.seq));
        self.bytes += e.wire_len();
        self.events.push(e);
    }
    fn open(path: &Path, network: &str) -> Result<Self, String> {
        fs::create_dir_all(path).map_err(|e| e.to_string())?;
        let mut log = Log::default();
        let count = fs::read_dir(path)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter(|d| d.path().extension().is_some_and(|s| s == "json"))
            .count();
        if count > MAX_EVENTS {
            return Err("Relay log too large".into());
        }
        for i in 0..count {
            let data = fs::read(path.join(format!("{i}.json"))).map_err(|e| e.to_string())?;
            if data.len() > MAX_WIRE {
                return Err("Bad relay log entry".into());
            }
            let event: Event = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            event.verify(network, zsocial::now())?;
            log.check(&event).map_err(|_| "Corrupt relay log")?;
            log.append(event);
        }
        Ok(log)
    }
}

pub struct Relay {
    _writer: fs::File,
    server: Server,
    dir: PathBuf,
    logs: HashMap<String, Log>,
    private: sealed::Spool,
    window: Instant,
    rates: HashMap<String, usize>,
}
impl Relay {
    pub fn bind(addr: SocketAddr, dir: PathBuf) -> Result<Self, String> {
        if !addr.ip().is_loopback() {
            return Err("Use a loopback listen address behind HTTPS".into());
        }
        let server = Server::http(addr).map_err(|e| e.to_string())?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let writer = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("writer.lock"))
            .map_err(|e| e.to_string())?;
        fs2::FileExt::try_lock_exclusive(&writer)
            .map_err(|_| "Relay directory is already in use")?;
        let mut logs = HashMap::new();
        for network in ["regtest", "testnet", "mainnet"] {
            logs.insert(network.into(), Log::open(&dir.join(network), network)?);
        }
        let private = sealed::Spool::open(dir.join("sealed-v1"))?;
        Ok(Self {
            _writer: writer,
            server,
            dir,
            logs,
            private,
            window: Instant::now(),
            rates: HashMap::new(),
        })
    }
    pub fn address(&self) -> SocketAddr {
        self.server.server_addr().to_ip().expect("IP listener")
    }
    fn rate(&mut self, key: String, limit: usize) -> Result<(), u16> {
        if self.window.elapsed() >= Duration::from_secs(60) {
            self.window = Instant::now();
            self.rates.clear();
        }
        let n = self.rates.entry(key).or_default();
        *n += 1;
        if *n > limit {
            Err(429)
        } else {
            Ok(())
        }
    }
    fn handle(&mut self, req: &mut Request) -> Result<(u16, String), u16> {
        if req.url().starts_with("/zmc/v1/") {
            if req.headers().iter().any(|h| h.field.equiv("Origin")) {
                return Err(403);
            }
            self.rate(format!("zmc/{}", req.remote_addr().ok_or(400u16)?.ip()), 1800)?;
            return self.private.handle(req);
        }
        let route = req
            .url()
            .strip_prefix("/zsocial/v1/")
            .ok_or(404u16)?
            .to_owned();
        let (network, cursor) = route.split_once('/').ok_or(404u16)?;
        if !zsocial::valid_network(network) {
            return Err(404);
        }
        match req.method() {
            Method::Get => {
                let after = cursor.parse::<usize>().map_err(|_| 400u16)?;
                let events = &self.logs[network].events;
                if after > events.len() {
                    return Err(416);
                }
                let end = (after + PAGE).min(events.len());
                let page = Page {
                    cursor: end,
                    events: events[after..end].to_vec(),
                };
                Ok((200, serde_json::to_string(&page).map_err(|_| 500u16)?))
            }
            Method::Post if cursor == "events" => {
                if req.headers().iter().any(|h| h.field.equiv("Origin")) {
                    return Err(403);
                }
                if !req.body_length().is_some_and(|n| n > 0 && n <= MAX_WIRE) {
                    return Err(413);
                }
                self.rate(req.remote_addr().ok_or(400u16)?.ip().to_string(), 240)?;
                let mut data = Vec::new();
                req.as_reader()
                    .take((MAX_WIRE + 1) as u64)
                    .read_to_end(&mut data)
                    .map_err(|_| 400u16)?;
                if data.len() > MAX_WIRE {
                    return Err(413);
                }
                let event: Event = serde_json::from_slice(&data).map_err(|_| 400u16)?;
                event.verify(network, zsocial::now()).map_err(|_| 422u16)?;
                self.rate(event.author.clone(), 60)?;
                let log = self.logs.get_mut(network).ok_or(404u16)?;
                if log.ids.contains(&event.id) {
                    return Ok((409, event.id));
                }
                log.check(&event)?;
                let dir = self.dir.join(network);
                let temp = dir.join("writing.tmp");
                let dest = dir.join(format!("{}.json", log.events.len()));
                if temp.try_exists().map_err(|_| 500u16)? {
                    fs::remove_file(&temp).map_err(|_| 500u16)?;
                }
                let mut f = fs::File::create_new(&temp).map_err(|_| 500u16)?;
                let wire = serde_json::to_vec(&event).map_err(|_| 400u16)?;
                f.write_all(&wire)
                    .and_then(|_| f.sync_all())
                    .map_err(|_| 500u16)?;
                drop(f);
                // One writer holds the directory lock. Rename works even on
                // volumes and sandboxes that disallow hard links.
                if dest.try_exists().map_err(|_| 500u16)? {
                    return Err(500);
                }
                fs::rename(&temp, &dest).map_err(|_| 500u16)?;
                let id = event.id.clone();
                log.append(event);
                Ok((201, id))
            }
            _ => Err(405),
        }
    }
    pub fn step(&mut self, timeout: Duration) -> std::io::Result<()> {
        if let Some(mut req) = self.server.recv_timeout(timeout)? {
            let (status, body) = self.handle(&mut req).unwrap_or_else(|s| (s, String::new()));
            let response = Response::from_string(body).with_status_code(status)
                .with_header(tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap());
            let _ = req.respond(response);
        }
        Ok(())
    }
}
