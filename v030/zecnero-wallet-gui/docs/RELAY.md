# Run a ZecMail relay

This small reference service is for a trusted alpha group. It needs only the `relay` and `social` crates. It has no wallet, Kubo or RPC credentials. Run a single process per data directory with a dedicated unprivileged OS account. Keep data on a private local filesystem that supports exclusive locks and same-directory rename.

## Encrypted group delivery

Use the relay from this source tree. Older public-feed relays lack the private endpoints. On Linux or macOS, run the following from the GUI directory with a Rust toolchain. The Windows instructions follow below.

```sh
cargo run --release --locked --manifest-path relay/Cargo.toml
```

1. Start the service on loopback. For a local trial, use `http://127.0.0.1:8791`. For other devices use the verified tunnel or restricted HTTPS setup below. Give everyone the origin only. No public server is preconfigured.
2. Open **Private groups** on each device on the same network. Mainnet asks for group consent on every open. Under **Encrypted relay**, enter the origin, read the disclosure, check the box and choose **Enable sync**. This separate grant covers every group and pending delivery in this profile for the open dialog. No wallet fee or chain submission is involved. The public relay list and public feed mode are independent.
3. For each new device, generate a fresh join card on that device. Verify signing keys independently. Exchange the card and the owner's encrypted invitation privately. Keep invite requests and the first invitation manual. Enable the same service on both sides before accepting. The recipient approves the invitation. The relay carries the encrypted response, the owner's welcome, membership updates and messages. The owner's client must sync to process the response. Complete pairing before the invitation expires.
4. Close one client. Send a message on another and let its queue drain. Reopen the first client, open the group dialog and enable sync again. It should collect retained messages for its membership epochs. Each device has an independent key and counts as a member. A device added later cannot read earlier epochs. Remove lost devices and never copy active MLS state. An exported transcript cannot send messages or resume an epoch.
5. During an outage the encrypted outbox persists next to the community vault. Retry resumes while the dialog is visible and sync is enabled. **Sync now** requests an immediate check. **Pause sync**, dismissal or locking revokes access. In-flight transfers may complete. Previously manual messages stay manual. Finish the queue on the original origin before changing services.

The relay stores opaque `ZME1` records under `sealed-v1`. An authenticated encryption layer wraps each `ZMC1` packet. Routes are digests derived from an MLS epoch exporter or a one-time private invitation. URLs and records contain no group name, signing key, message body or decryption key. Operators can still correlate addresses, route identifiers, timings, sizes and epoch endings. Anyone who learns a route can fetch its encrypted log or interfere with delivery. Use access controls, disable request logging and protect backups. The relay cannot guarantee availability, honest ordering, deletion or delivery to a reader.

Entries append in receipt order. Exact retries receive the original index. The client reads back the indexed ciphertext before removing it from the queue. Even a matching record provides no proof of retention or receipt by another member. Network failures cause retries with increasing delays. A rate limit pauses retries for one minute. A verified membership commit retires pending sends from the previous epoch. Review the new roster before manually resending. Sync before changing members to reduce races with concurrent traffic. If the client reports a missing update, obtain the original packet from its sender through a verified private channel and import it in order. If state was lost, remove the old member and re-invite a fresh device.

The outbox accepts up to 256 entries or 8 MiB. The single-writer spool accepts up to 64,000 entries or 96 MiB across all networks and rate limits requests to 1,800 per connected IP per minute. It has no automatic expiry or compaction. Monitor space. Keep and restore the entire stopped spool in order. Never reset or truncate a live log.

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

# Separate group service. Omit the public location above for groups only.
location ^~ /zmc/v1/ {
    limit_except GET POST { deny all; }
    access_log off;
    client_max_body_size 350000;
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

## Public feed operation and recovery

- Each accepted event becomes an indexed JSON file under its network folder. The process validates the contiguous log at startup and refuses corrupt entries. Stop it before backups. Back up all three network folders together. Never renumber entries or edit an active log.
- There is no server-side content removal, user authentication or operator moderation console. Public data includes deletion markers. Restrict admission at the proxy or tunnel. Avoid logging client addresses and request bodies.
- A 60-second window permits up to 60 writes per author and 240 per connected IP. A reverse proxy shares the loopback quota across clients. The local listener is single-writer and vulnerable to slow connections. The proxy must buffer requests and enforce limits.
- Per network, the service stops accepting events at 12,000 entries or 32 MiB. Replace the endpoint with a fresh one before exhaustion and keep the old one available for historical reads. The client also has a combined local capacity. It has no log compaction or automatic archival.
- For recovery after a shortened log the client handles HTTP 416 by clearing its cursor. For divergent backups with equal lengths remove, save and re-add the endpoint to read it again. This replays all of your public history. Missing records require a surviving copy. See [the protocol](ZSOCIAL1.md).
