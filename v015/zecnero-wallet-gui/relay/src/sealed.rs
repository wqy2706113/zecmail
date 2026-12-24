//! Independent opaque mailboxes. Never enumerate routes, decode payloads,
//! expose group identifiers, or mix sealed deliveries with public feeds.
use super::{fs, HashMap, Method, PathBuf, Read, Request, Write};
use std::sync::Arc;

const FRAME: usize = 350_000;
const BYTES: usize = 96 * 1024 * 1024;
const ENTRIES: usize = 64_000;
const PAGE: usize = 16;

#[derive(Default)]
struct BoxLog {
    events: Vec<Arc<str>>,
    seen: HashMap<Arc<str>, usize>,
    closed: bool,
}

pub(super) struct Spool {
    dir: PathBuf,
    boxes: HashMap<String, BoxLog>,
    bytes: usize,
    count: usize,
}

fn valid(path: &str, body: &str) -> bool {
    let Some((network, route)) = path.split_once('/') else {
        return false;
    };
    zsocial::valid_network(network)
        && zsocial::valid_id(route)
        && (64..=FRAME).contains(&body.len())
        && body.strip_prefix("ZME1.").is_some_and(|s| {
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

impl Spool {
    pub(super) fn open(dir: PathBuf) -> Result<Self, String> {
        const BAD: &str = "Invalid sealed spool";
        fs::create_dir_all(&dir).map_err(|_| BAD)?;
        let n = fs::read_dir(&dir)
            .map_err(|_| BAD)?
            .filter_map(Result::ok)
            .filter(|d| d.path().extension().is_some_and(|s| s == "zme"))
            .count();
        if n > ENTRIES {
            return Err(BAD.into());
        }
        let mut spool = Self {
            dir,
            boxes: HashMap::new(),
            bytes: 0,
            count: 0,
        };
        for i in 0..n {
            let file = spool.dir.join(format!("{i}.zme"));
            let meta = fs::symlink_metadata(&file).map_err(|_| BAD)?;
            if !meta.is_file() || meta.len() > (FRAME + 128) as u64 {
                return Err(BAD.into());
            }
            let (path, body, close): (String, String, bool) =
                serde_json::from_slice(&fs::read(file).map_err(|_| BAD)?).map_err(|_| BAD)?;
            if !valid(&path, &body) || spool.record(path, body, close, false).is_err() {
                return Err(BAD.into());
            }
        }
        Ok(spool)
    }
    fn record(
        &mut self,
        path: String,
        body: String,
        close: bool,
        persist: bool,
    ) -> Result<(), u16> {
        if let Some(log) = self.boxes.get(&path) {
            if log.seen.contains_key(body.as_str()) {
                return Err(409);
            }
            if log.closed {
                return Err(410);
            }
        }
        if self.count >= ENTRIES || self.bytes + body.len() > BYTES {
            return Err(507);
        }
        if persist {
            let data = serde_json::to_vec(&(&path, &body, close)).map_err(|_| 500u16)?;
            let tmp = self.dir.join("spool.tmp");
            let dest = self.dir.join(format!("{}.zme", self.count));
            if tmp.try_exists().map_err(|_| 500u16)? {
                fs::remove_file(&tmp).map_err(|_| 500u16)?;
            }
            if dest.try_exists().map_err(|_| 500u16)? {
                return Err(500);
            }
            let mut f = fs::File::create_new(&tmp).map_err(|_| 500u16)?;
            f.write_all(&data)
                .and_then(|_| f.sync_all())
                .map_err(|_| 500u16)?;
            drop(f);
            fs::rename(&tmp, &dest).map_err(|_| 500u16)?;
        }
        self.count += 1;
        self.bytes += body.len();
        let log = self.boxes.entry(path).or_default();
        let frame = Arc::<str>::from(body);
        log.seen.insert(frame.clone(), log.events.len());
        log.events.push(frame);
        log.closed = close;
        Ok(())
    }

    pub(super) fn handle(&mut self, req: &mut Request) -> Result<(u16, String), u16> {
        let url = req.url().strip_prefix("/zmc/v1/").ok_or(404u16)?.to_owned();
        let (path, command) = url.rsplit_once('/').ok_or(404u16)?;
        let (network, route) = path.split_once('/').ok_or(404u16)?;
        if !zsocial::valid_network(network) || !zsocial::valid_id(route) {
            return Err(404);
        }
        match req.method() {
            Method::Get => {
                let after = command.parse::<usize>().map_err(|_| 400u16)?;
                let log = self
                    .boxes
                    .get(path)
                    .map(|b| b.events.as_slice())
                    .unwrap_or(&[]);
                if after > log.len() {
                    return Err(416);
                }
                let mut bytes = 0;
                let mut page = vec![];
                for body in log[after..].iter().take(PAGE) {
                    bytes += body.len();
                    if bytes > 2 * FRAME {
                        break;
                    }
                    page.push(body.as_ref());
                }
                Ok((200, serde_json::to_string(&page).map_err(|_| 500u16)?))
            }
            Method::Post if matches!(command, "append" | "end") => {
                let len = req
                    .body_length()
                    .filter(|n| (64..=FRAME).contains(n))
                    .ok_or(413u16)?;
                let mut body = String::new();
                req.as_reader()
                    .take((FRAME + 1) as u64)
                    .read_to_string(&mut body)
                    .map_err(|_| 400u16)?;
                if body.len() != len || !valid(path, &body) {
                    return Err(422);
                }
                // Return the original index on retry. The client requires a
                // separate read of the exact ciphertext before dequeueing it.
                let status = match self.record(path.into(), body.clone(), command == "end", true) {
                    Ok(()) => 201,
                    Err(409) => 409,
                    Err(e) => return Err(e),
                };
                let index = self
                    .boxes
                    .get(path)
                    .and_then(|b| b.seen.get(body.as_str()))
                    .ok_or(500u16)?;
                Ok((status, index.to_string()))
            }
            _ => Err(404),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sealed_spool_is_separate_bounded_and_restart_safe() {
        let dir = std::env::temp_dir().join(format!(
            "zecmail-test-spool-{}-{}",
            std::process::id(),
            zsocial::now()
        ));
        fs::create_dir(&dir).unwrap();
        let route = format!("regtest/{}", "a".repeat(64));
        let event = format!("ZME1.{}", "x".repeat(90));
        assert!(!valid(&route, &event.replace("ZME1", "ZMC1")));
        assert!(!valid("../foo", &event));
        let mut s = Spool::open(dir.clone()).unwrap();
        s.record(route.clone(), event.clone(), true, true).unwrap();
        drop(s);
        let mut s = Spool::open(dir.clone()).unwrap();
        assert_eq!(s.record(route.clone(), event.clone(), true, true), Err(409));
        assert_eq!(s.record(route.clone(), event + "a", false, true), Err(410));
        assert_eq!(s.count, 1);
        fs::remove_file(dir.join("0.zme")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
