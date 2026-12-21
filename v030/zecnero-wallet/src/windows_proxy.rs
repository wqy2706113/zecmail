//! Follow an explicit, local Windows HTTP proxy for the public mainnet
//! endpoint only. TLS is still established by ureq/rustls to the real host.
use super::{NodeMode, RpcConfig};
use windows_sys::Win32::{
    Foundation::GlobalFree,
    Networking::WinHttp::{
        WinHttpGetIEProxyConfigForCurrentUser, WINHTTP_CURRENT_USER_IE_PROXY_CONFIG,
    },
};

const HOST: &str = "rpc.zecnero.org";

pub(super) fn proxy_for(cfg: &RpcConfig) -> Option<ureq::Proxy> {
    if cfg.mode != NodeMode::Public
        || cfg.url != "https://rpc.zecnero.org"
        || cfg.cookie_path.is_some()
    {
        return None;
    }
    let mut c = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    // SAFETY: WinHTTP fills the structure with owned, null-terminated strings.
    // Read them before releasing all returned allocations, including PAC URLs.
    let (server, bypass) = unsafe {
        if WinHttpGetIEProxyConfigForCurrentUser(&mut c) == 0 {
            return None;
        }
        let read = |ptr: *mut u16| {
            if ptr.is_null() {
                return Some(String::new());
            }
            let mut n = 0;
            while n < 32768 && *ptr.add(n) != 0 {
                n += 1;
            }
            if n == 32768 {
                return None;
            }
            String::from_utf16(std::slice::from_raw_parts(ptr, n)).ok()
        };
        let manual = c.lpszAutoConfigUrl.is_null();
        let server = read(c.lpszProxy);
        let bypass = read(c.lpszProxyBypass);
        for p in [c.lpszProxy, c.lpszProxyBypass, c.lpszAutoConfigUrl] {
            if !p.is_null() {
                GlobalFree(p.cast());
            }
        }
        if !manual {
            return None;
        }
        (server?, bypass?)
    };
    let port = local_port(&server, &bypass)?;
    ureq::Proxy::new(format!("http://127.0.0.1:{port}")).ok()
}

// Match Windows host exceptions without executing proxy auto-config scripts.
// Track possible positions only in the short, fixed destination hostname.
fn matches_exception(pattern: &str, destination: &str) -> bool {
    let mut matched = vec![false; destination.len() + 1];
    matched[0] = true;
    for ch in pattern.bytes() {
        if ch == b'*' {
            for i in 1..matched.len() {
                matched[i] |= matched[i - 1];
            }
        } else {
            for (i, byte) in destination.bytes().enumerate().rev() {
                matched[i + 1] = matched[i] && (ch == b'?' || ch == byte);
            }
            matched[0] = false;
        }
    }
    matched[destination.len()]
}

fn local_port(server: &str, bypass: &str) -> Option<u16> {
    for entry in bypass
        .split([';', ' ', '\t', ','])
        .filter(|s| !s.is_empty())
    {
        let entry = entry.to_ascii_lowercase();
        let name = entry
            .strip_prefix("https://")
            .unwrap_or(&entry)
            .trim_end_matches('/');
        let name = name
            .strip_suffix(":443")
            .unwrap_or(name)
            .trim_end_matches('.');
        if name == "<local>" {
            continue;
        }
        if matches_exception(name, HOST) || matches_exception(name, "rpc.zecnero.org:443") {
            return None;
        }
    }
    let server = server.trim();
    let value = if server.contains('=') {
        server.split(';').find_map(|entry| {
            let (key, value) = entry.trim().split_once('=')?;
            key.eq_ignore_ascii_case("https").then_some(value.trim())
        })?
    } else {
        server
    };
    let endpoint = value.strip_prefix("http://").unwrap_or(value);
    let port = endpoint.strip_prefix("127.0.0.1:")?.parse::<u16>().ok()?;
    (port > 0).then_some(port)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_only() {
        assert_eq!(
            local_port("127.0.0.1:1080", "localhost;127.*;10.*;<local>"),
            Some(1080)
        );
        assert_eq!(
            local_port("http=127.0.0.1:10;https=127.0.0.1:2000", ""),
            Some(2000)
        );
        for invalid in [
            "",
            "127.0.0.1:0",
            "127.0.0.1:123@other",
            "u:p@127.0.0.1:8080",
            "10.0.0.1:80",
            "socks://127.0.0.1:80",
        ] {
            assert_eq!(local_port(invalid, ""), None);
        }
    }
    #[test]
    fn respects_bypass_and_private_nodes() {
        for bypass in [
            "*",
            "*.zecnero.org",
            "RPC.ZECNERO.ORG",
            "https://rpc.zecnero.org:443",
            "*zecnero*",
            "*.zecnero.org:*",
            "rp?.zecnero.org",
            "https://rpc.zecnero.org/",
        ] {
            assert_eq!(local_port("127.0.0.1:5000", bypass), None);
        }
        assert_eq!(
            local_port("127.0.0.1:5000", "foo.*;*.example.org;rpc.zecnero.org:80"),
            Some(5000)
        );
        let mut cfg = RpcConfig::custom("https://rpc.zecnero.org").unwrap();
        assert!(proxy_for(&cfg).is_none());
        cfg.mode = NodeMode::OwnNode;
        assert!(proxy_for(&cfg).is_none());
        cfg.mode = NodeMode::Public;
        cfg.url = "https://rpc.zecnero.org.example".into();
        assert!(proxy_for(&cfg).is_none());
    }
}
