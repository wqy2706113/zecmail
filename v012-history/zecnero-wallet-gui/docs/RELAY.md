# Run a ZSOCIAL1 relay

This small reference service is for a trusted alpha group. It needs only the `relay` and `social` crates. It has no wallet, Kubo or RPC credentials. Run a single process per data directory with a dedicated unprivileged OS account. Keep data on a private local filesystem that supports exclusive locks and same-directory rename.

## Windows

From the GUI repository root use a Rust MSVC toolchain and the compiler configuration used by the client.

```powershell
$env:RUSTFLAGS = '--cfg curve25519_dalek_backend="serial"'
cargo build --manifest-path relay/Cargo.toml --release --locked
$env:ZSOCIAL_BIND = '127.0.0.1:8791'
$env:ZSOCIAL_DATA = Join-Path $env:LOCALAPPDATA 'ZecMail-Relay'
& .\relay\target\release\zsocial-relay.exe
```

If using the portable archive, run `.\zsocial-relay.exe` from the unpacked directory after setting the two variables. A custom `CARGO_TARGET_DIR` also changes the executable path. The defaults are `127.0.0.1:8791` and `zsocial-data` under the working directory. Stop with Ctrl+C. Restart with the same data path.

In another PowerShell window, verify that a new history is empty.

```powershell
Invoke-RestMethod 'http://127.0.0.1:8791/zsocial/v1/regtest/0'
```

Expect cursor zero and an empty events array. The client setting is the origin `http://127.0.0.1:8791`, without the route. Localhost on a different machine refers to that other machine.

## Multiple devices

One option for a private test is to keep the service on the host's loopback and use authenticated SSH forwarding on each client with a verified host key.

```powershell
ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:18791:127.0.0.1:8791 operator@relay.example
```

Set the remote client's relay origin to `http://127.0.0.1:18791`. Keep the tunnel active. The SSH account should have narrowly restricted forwarding rights. The social data remains public to all participants even when transport is private.

For a shared HTTPS origin, terminate TLS using a controlled reverse proxy. The following Nginx fragment assumes an existing TLS server and a restricted client network. Place the rate zone in the HTTP context, then the location inside the server. Replace the example hostname in clients with the real certificate name.

```nginx
limit_req_zone $binary_remote_addr zone=zsocial:10m rate=5r/s;

# Inside the HTTPS server
location ^~ /zsocial/v1/ {
    limit_except GET POST { deny all; }
    client_max_body_size 16k;
    client_body_timeout 10s;
    proxy_connect_timeout 3s;
    proxy_read_timeout 10s;
    proxy_request_buffering on;
    proxy_cache off;
    limit_req zone=zsocial burst=40 nodelay;
    proxy_pass http://127.0.0.1:8791;
}
```

Choose `https://relay.example` in the client. Do not publish Kubo administrative endpoints through this server. The client does not follow redirects or accept inline credentials. Verify access controls, request buffering, timeouts and abuse response before admitting users. This sample is untested on a public network. Do not expose the reference listener directly.

## Operation and recovery

- Each accepted event becomes an indexed JSON file under its network folder. The process validates the contiguous log at startup and refuses corrupt entries. Stop it before backups. Back up all three network folders together. Never renumber entries or edit an active log.
- There is no server-side content removal, user authentication or operator moderation console. Public data includes deletion markers. Restrict admission at the proxy or tunnel. Avoid logging client addresses and request bodies.
- A 60-second window permits up to 60 writes per author and 240 per connected IP. A reverse proxy shares the loopback quota across clients. The local listener is single-writer and vulnerable to slow connections. The proxy must buffer requests and enforce limits.
- Per network, the service stops accepting events at 12,000 entries or 32 MiB. Replace the endpoint with a fresh one before exhaustion and keep the old one available for historical reads. The client also has a combined local capacity. It has no log compaction or automatic archival.
- For recovery after a shortened log the client handles HTTP 416 by clearing its cursor. For divergent backups with equal lengths remove, save and re-add the endpoint to read it again. This replays all of your public history. Missing records require a surviving copy. See [the protocol](ZSOCIAL1.md).
