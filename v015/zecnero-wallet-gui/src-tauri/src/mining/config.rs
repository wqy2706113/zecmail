use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use zecnero_wallet::{
    keys::{parse_destination, Destination},
    shield::orchard_receiver,
    Network,
};
pub(super) const CATALOG: &str = include_str!("../../../ui/assets/mining-pools.json");
const OFFICIAL_PIN: &str = "7b9008238d300004c54c1aa4652eaeca6a75263f0bbc0fb37216f329b5fbeb19";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pool {
    name: String,
    kind: String,
    scheme: String,
    host: String,
    fee: String,
    port: u16,
    secure: u16,
    solo: u16,
    solo_tls: u16,
    min: String,
    solo_min: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    pub mode: String,
    pub server: String,
    pub tls: bool,
    pub tier: String,
    pub worker: String,
    pub kind: String,
    pub payout: String,
    pub manual: bool,
}
#[derive(Clone, Serialize)]
pub(super) struct Plan {
    pub input: Input,
    pub threads: usize,
    pub pool: String,
    pub fee: String,
    pub scheme: String,
    pub minimum: String,
    pub pin: Option<&'static str>,
    pub login: String,
}

pub(super) fn tiers(n: usize) -> [usize; 3] {
    let n = n.max(1);
    [n.div_ceil(4), n.div_ceil(2), n]
}
pub(super) fn threads() -> [usize; 3] {
    #[cfg(target_os = "android")]
    return super::foreground::budgets(std::thread::available_parallelism().map(usize::from).unwrap_or(1));
    #[cfg(not(target_os = "android"))]
    tiers(
        std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1),
    )
}
fn split_endpoint(value: &str) -> Result<(&str, u16), String> {
    let (host, raw) = value.rsplit_once(':').ok_or("endpoint")?;
    let port = raw.parse::<u16>().map_err(|_| "endpoint")?;
    if port == 0
        || port.to_string() != raw
        || host.len() > 253
        || !host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err("endpoint".into());
    }
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && host.parse::<std::net::Ipv4Addr>().is_err()
    {
        return Err("endpoint".into());
    }
    Ok((host, port))
}
fn address_valid(kind: &str, addr: &str) -> bool {
    if !addr.is_ascii() || addr.len() > 512 || !addr.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    match kind {
        "nu1" => addr.starts_with("nu1") && orchard_receiver(Network::Mainnet, addr).is_ok(),
        "N1" => {
            addr.starts_with("N1")
                && matches!(
                    parse_destination(Network::Mainnet, addr),
                    Ok(Destination::P2pkh(_))
                )
        }
        _ => false,
    }
}

pub(super) fn review(mut input: Input, ua: &str, ta: &str) -> Result<Plan, String> {
    let tier = match input.tier.as_str() {
        "eco" => 0,
        "balanced" => 1,
        "max" => 2,
        _ => return Err("tier".into()),
    };
    let solo = match input.mode.as_str() {
        "solo" | "bridge" => true,
        "pool" => false,
        _ => return Err("mode".into()),
    };
    input.server = input.server.trim().to_ascii_lowercase();
    let (host, port) = split_endpoint(&input.server)?;
    let bridge = input.mode == "bridge";
    #[cfg(target_os = "android")]
    if bridge {return Err("mode".into());}
    if bridge != matches!(host, "localhost" | "127.0.0.1")
        || bridge && (input.tls || input.kind != "N1" || port == 8732)
    {
        return Err("bridge".into());
    }
    if input.worker.is_empty()
        || input.worker.len() > 32
        || !input
            .worker
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        return Err("worker".into());
    }
    let mut pool = String::new();
    let mut fee = String::new();
    let mut scheme = String::new();
    let mut minimum = String::new();
    let mut pin = None;
    let rows: Vec<Pool> = serde_json::from_str(CATALOG).map_err(|_| "catalog")?;
    if let Some(p) = rows.into_iter().find(|p| p.host == host) {
        if p.kind == "Kr" {
            return Err("account".into());
        }
        let expected = match (solo, input.tls) {
            (false, false) => p.port,
            (false, true) => p.secure,
            (true, false) => p.solo,
            (true, true) => p.solo_tls,
        };
        let alternate =
            p.host == "zmr.suprnova.cc" && !solo && !input.tls && (8393..=8396).contains(&port);
        if port != expected && !alternate {
            return Err("port".into());
        }
        if p.kind != input.kind {
            return Err("kind".into());
        }
        if host == "stratum.zecnero.org" && input.tls {
            pin = Some(OFFICIAL_PIN);
        }
        pool = p.name;
        fee = p.fee;
        minimum = if solo { p.solo_min } else { p.min };
        scheme = if solo { "SOLO".into() } else { p.scheme };
    }
    if !address_valid(&input.kind, &input.payout) {
        return Err("address".into());
    }
    if !input.manual && input.payout != if input.kind == "nu1" { ua } else { ta } {
        return Err("changed".into());
    }
    let login = if bridge {
        "x".to_string()
    } else if pool == "XtraPool" {
        input.payout.clone()
    } else {
        format!("{}.{}", input.payout, input.worker)
    };
    Ok(Plan {
        input,
        threads: threads()[tier],
        pool,
        fee,
        scheme,
        minimum,
        pin,
        login,
    })
}
pub(super) fn as_json(plan: &Plan) -> Value {
    let p = &plan.input;
    // Equivalent to standalone -t N with no --cpu-priority on Max. Keep
    // yielding enabled, and never elevate above the user's normal priority.
    // Select by the reviewed tier, even when two tiers round to the same size.
    let priority = (p.tier != "max").then_some(1);
    let cpus = vec![-1; plan.threads];
    let mut connection = json!({"algo":"rx/zecnero2","url":p.server,"user":plan.login,
        "pass":"x","keepalive":true,"tls":p.tls,"enabled":true,"nicehash":false});
    if let Some(pin) = plan.pin {
        connection["tls-fingerprint"] = json!(pin);
    }
    if plan.pool == "XtraPool" {
        connection["rig-id"] = json!(p.worker);
    }
    json!({
        "autosave":false,"background":false,"colors":false,"title":false,"watch":false,
        "print-time":5,"retries":3,"retry-pause":8,"pause-on-active":false,"dmi":false,
        "donate-level":0,"syslog":false,"log-file":null,"http":{"enabled":false},
        "randomx":{"mode":if cfg!(target_os="android") {"light"} else {"fast"},"init":plan.threads,"rdmsr":false,"wrmsr":false,
            "1gb-pages":false,"numa":false},
        "cpu":{"enabled":true,"huge-pages":false,"huge-pages-jit":false,"priority":priority,"yield":true,
            "rx/zecnero2":cpus,"rx":cpus,"*":cpus},
        "opencl":false,"cuda":false,"pools":[connection]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zecnero_wallet::keys::encode_p2pkh;
    fn n1() -> String {
        encode_p2pkh(Network::Mainnet, &[9; 20])
    }
    fn rabid() -> Input {
        Input {
            mode: "solo".into(),
            server: "zmr.rabidmining.com:9034".into(),
            tls: false,
            tier: "eco".into(),
            worker: "Node-01".into(),
            kind: "N1".into(),
            payout: n1(),
            manual: false,
        }
    }
    #[test]
    fn max_uses_the_default_scheduler_without_changing_pool_or_safety_settings() {
        assert_eq!(tiers(12), [3, 6, 12]);
        let mut input = rabid();
        let mut reference = None;
        for (index, tier) in ["eco", "balanced", "max"].into_iter().enumerate() {
            input.tier = tier.into();
            let mut plan = review(input.clone(), "", &n1()).unwrap();
            assert_eq!(plan.threads, threads()[index]);
            plan.threads = tiers(12)[index];
            let cfg = as_json(&plan);
            let cpu = &cfg["cpu"];
            assert_eq!(
                cpu["priority"],
                if tier == "max" { Value::Null } else { json!(1) }
            );
            for profile in ["rx/zecnero2", "rx", "*"] {
                assert_eq!(cpu[profile], json!(vec![-1; plan.threads]));
            }
            assert_eq!(cpu["yield"], true);
            assert_eq!(cfg["randomx"]["init"], plan.threads);
            assert_eq!(cfg["randomx"]["mode"], "fast");
            assert_eq!(cfg["randomx"]["wrmsr"], false);
            assert_eq!(cfg["randomx"]["rdmsr"], false);
            assert_eq!(cpu["huge-pages"], false);
            assert_eq!(cfg["donate-level"], 0);
            assert_eq!(cfg["http"]["enabled"], false);
            assert_eq!(
                &cfg["pools"],
                reference.get_or_insert_with(|| cfg["pools"].clone())
            );
        }
    }
    #[test]
    fn pool_modes_and_resource_limits() {
        assert_eq!(tiers(16), [4, 8, 16]);
        assert_eq!(tiers(1), [1, 1, 1]);
        let mut i = rabid();
        let solo = review(i.clone(), "", &n1()).unwrap();
        assert_eq!(solo.scheme, "SOLO");
        let cfg = as_json(&solo);
        assert_eq!(cfg["pools"].as_array().unwrap().len(), 1);
        assert_eq!(cfg["randomx"]["wrmsr"], false);
        assert_eq!(cfg["cpu"]["*"].as_array().unwrap().len(), solo.threads);
        i.mode = "pool".into();
        assert!(review(i.clone(), "", &n1()).is_err());
        i.server = "zmr.rabidmining.com:9033".into();
        assert_eq!(review(i.clone(), "", &n1()).unwrap().scheme, "PPLNS");
        assert!(review(i.clone(), "", "").is_err());
        i.manual = true;
        assert!(review(i.clone(), "", "").is_ok());
        i.payout = encode_p2pkh(Network::Testnet, &[9; 20]);
        assert!(review(i, "", "").is_err());
    }
    #[test]
    fn endpoint_address_and_worker_are_not_commands() {
        for url in [
            "",
            "x:0",
            "foo.com:0001",
            "--config:9",
            "foo:1/..",
            "user@pool.host:3334",
            "pool:443\n--tls",
            "a:65536",
            "localhost:3333",
            "stratum.zecnero.org:3334",
            "127.0.0.1:8732",
        ] {
            let mut i = rabid();
            i.server = url.into();
            assert!(review(i, "", &n1()).is_err(), "{url}");
        }
        let mut i = rabid();
        i.worker = "a.b".into();
        assert!(review(i, "", &n1()).is_err());
        let mut i = rabid();
        i.payout.push('x');
        i.manual = true;
        assert!(review(i, "", "").is_err());
    }
    #[test]
    fn official_pool_is_tls_pinned_and_not_solo() {
        let mut i = rabid();
        i.server = "stratum.zecnero.org:3334".into();
        i.tls = true;
        i.mode = "pool".into();
        i.kind = "nu1".into();
        // Public, synthetic Orchard receiver derived from the wallet test fixture.
        let account =
            zecnero_wallet::orchard_pool::OrchardKeys::from_seed(Network::Mainnet, &[42; 32])
                .unwrap();
        i.payout = zecnero_wallet::orchard_pool::encode_orchard_only(
            Network::Mainnet,
            &account.address(0).unwrap(),
        );
        let p = review(i.clone(), &i.payout, "").unwrap();
        assert_eq!(as_json(&p)["pools"][0]["tls-fingerprint"], OFFICIAL_PIN);
        assert_eq!(p.login, format!("{}.Node-01", i.payout));
        i.mode = "solo".into();
        assert!(review(i.clone(), &i.payout, "").is_err());
        i.mode = "pool".into();
        i.tls = false;
        assert!(review(i.clone(), &i.payout, "").is_err());
    }
    #[test]
    fn own_bridge_does_not_promise_to_set_the_node_payout() {
        let mut i = rabid();
        i.mode = "bridge".into();
        i.server = "127.0.0.1:3333".into();
        assert_eq!(review(i, "", &n1()).unwrap().login, "x");
    }
}
