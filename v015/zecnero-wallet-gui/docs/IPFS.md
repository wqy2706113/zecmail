# Public images with Kubo

For encrypted files in HPKE mail, see [private attachments](Markdown.md#private-attachments). Each upload and fetch requires separate approval. IPFS can retain copies of ciphertext and expose request metadata. The public gallery controls below apply to public images.

Community images are public. Approving **Upload** sends the image before you publish the post. Discarding the draft, deleting the post or editing a profile leaves the blocks pinned. Other people can retain copies. Use only images you want to disclose. Stripping metadata cannot remove faces, landmarks, text or other identifying details visible in the pixels.

## Share from Windows, macOS or Linux

1. Unlock Community. Desktop builds with bundled Kubo start a dedicated IPFS node automatically with default settings. **IPFS → Stop node** remembers your choice. **Start node** enables automatic startup again. Restored vaults start with automatic sharing and downloads disabled.
2. Choose, drop or paste up to nine images. Check the destination before approving **Upload**. The progress bar counts files. Wait for the node to connect before uploading. Failed uploads can leave local pins. Retry or remove failed entries before publishing.
3. Keep Community unlocked and connected while others view the post. Locking Community, locking the wallet or exiting the app stops the built-in node. Files and pins remain on disk. A reader can independently retain a copy with **Help keep this image → Save and share**. Viewing may also cache or temporarily serve blocks.
4. On a new profile, visible previews load automatically. Older profiles keep their previous setting. Turn automatic image loading off in Community settings to choose each image manually. Opening an image requests the larger version. If the sender has just connected, allow time for IPFS discovery and retry.

Android reads public images using HTTPS gateways with default settings. Uploading or retaining images on Android requires a separately running loopback Kubo service. No images are uploaded to a public gateway by this feature.

**Privacy and availability.** Peers may see your IP address, peer ID and the content identifiers (CIDs) you request or serve. Gateway requests reveal the requested CID, IP address and time to the gateway. Sharing uses bandwidth and disk space. Anyone can copy public images. Stopping the node cannot recall copies. A [pin](https://docs.ipfs.tech/concepts/persistence/) protects data from local garbage collection. Successful announcements queue provider records for distribution. Retrieval still needs a reachable provider and may fail behind a firewall, with restrictive NAT or when gateways are busy. This release does not add a hosted pinning service.

## External Kubo on Windows

1. Install the [official Kubo binary](https://docs.ipfs.tech/install/command-line/#windows). Verify the release digest and put the directory containing `ipfs.exe` on your PATH.
2. Use a dedicated, access-controlled directory on persistent storage. In PowerShell, run the following once for a **new** node. For an existing node, inspect the current settings first. Never initialize over a repository you already use.

```powershell
$env:IPFS_PATH = Join-Path $env:LOCALAPPDATA 'ZecMail-Kubo'
ipfs init
ipfs config Addresses.API /ip4/127.0.0.1/tcp/5001
ipfs config Addresses.Gateway /ip4/127.0.0.1/tcp/8080
ipfs daemon
```

3. Set the same `IPFS_PATH` when restarting the daemon or running administrative commands in another shell. Keep RPC and the local gateway on loopback. Never forward port 5001 to a network, open it through a public proxy or enable wildcard CORS. The [RPC API](https://docs.ipfs.tech/reference/kubo/rpc/) grants administrative control. An online daemon participates in IPFS and can expose its peer ID, IP address and public content availability.
4. Stop built-in IPFS and open **Community → Settings**. Set **External Kubo** to `http://127.0.0.1:5001` and **Gateway** to `http://127.0.0.1:8080`. Save. These are origins only. Omit paths, credentials, query strings and fragments. The client accepts loopback RPC only. For a remote read-only gateway choose an HTTPS origin supporting [raw block retrieval](https://specs.ipfs.tech/http-gateways/trustless-gateway/). Redirects and environment proxies are disabled for both endpoints. With default settings, signed public images can fall back to `https://ipfs.filebase.io` and `https://gateway.pinata.cloud`. Custom endpoints disable that fallback. The fallback never sends local credentials or private attachment requests.

With external Kubo, uncached reads use your gateway, which can see the requesting IP, time and CIDs. Uploading and saving a copy also require the local RPC service or an authenticated loopback tunnel. Closing ZecMail leaves an external daemon running.

## Keep images available

If you already have an always-on host, you can run Kubo there. Keep its API bound to the server's loopback and forward a local loopback port through an authenticated SSH session. Verify the host key and use a dedicated SSH account with limited forwarding rights.

```powershell
ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:15001:127.0.0.1:5001 -L 127.0.0.1:18080:127.0.0.1:8080 operator@your-node.example
```

Use `http://127.0.0.1:15001` for external Kubo and `http://127.0.0.1:18080` for the gateway. While the sender is reachable, use **Help keep this image** on that client. Verify each pin on the external node with `ipfs pin ls --type=recursive <cid>`. Test from another client with a fresh cache after closing the sender.

## Storage and limits

- Each event accepts up to nine image descriptors. Each input is at most 10 MiB, 6,000 pixels per side and 24 million pixels. The Rust decoder checks magic bytes and decodes JPG, PNG, WebP or GIF, limiting allocations and serializing decode work. Oversized and invalid inputs fail before upload.
- Static images are oriented, resized to at most 2,048 pixels per side and encoded from pixels as JPEG or PNG. Animated WebP and APNG are flattened. GIF animations are re-encoded with up to 80 frames and 24 million composited pixels total. The preview is static with a maximum side of 320 pixels. Decoders can reject images below these limits if they need excessive working memory.
- Each output fits a single 1 MiB raw block. Full images and previews can share a CID. Rust computes CIDv1 raw SHA-256 locally, checks the response from `block/put?cid-codec=raw&mhtype=sha2-256&pin=true` and checks `pin/ls` for a recursive pin before success. Bundled Kubo also accepts `provide/once` for each distinct CID before the app reports success. If the second pin fails the first may already exist. A retry with the same bytes reuses the same CID.
- Built-in IPFS uses `block/get` over a loopback API with a fresh bearer token at startup and a restricted set of commands. Its HTTP gateway is disabled. Protect the repository under `community-v1/ipfs-v1/<network>/repo` in the app configuration directory. It holds public blocks, the node identity and API credentials. Pinned blocks can exceed the 1 GB garbage collection target.
- External gateway reads use `GET /ipfs/{cid}?format=raw`. Rust verifies the digest and re-encodes the display copy. Before pinning a reader's copy, Rust checks both blocks against their size limits and CIDs and decodes both images. It pins the exact published bytes once per distinct CID, preserving any metadata already present. Only public images are supported.
- The disk cache retains up to 64 public blocks per network in `community-v1/media/<network>` under the app configuration directory. It is unencrypted and can reveal viewing activity. Close the app before clearing that media directory. Leave the community vault, wallets and Kubo repository intact.

## Build bundled Kubo

Run `python -I -B tools/fetch-kubo.py <rust-target> <scratch-directory>` from the GUI checkout. The script checks the official Kubo v0.43.2 archive SHA-256 digest. The app verifies the extracted executable digest before launch. Set `ZECMAIL_KUBO_DIR` to the printed directory when building with `--features bundled-kubo`. GitHub Actions receives this setting via `GITHUB_ENV`. Keep the licenses from `tools/kubo-licenses` with redistributed builds.

## Test three isolated Kubo repositories on Windows

Use PowerShell 7 in the GUI checkout. Follow the [Windows build setup](COMMUNITY.md#build-from-the-checked-out-revision) for the wallet patch, compiler flags and verified Kubo v0.43.2 directory. Use a private temporary directory on a local fixed drive. The script requires the GUI **test binary**. Cargo reports its exact path in the build output.

```powershell
$build = cargo test --locked --manifest-path src-tauri/Cargo.toml --features bundled-kubo --bin zecnero-wallet-gui --no-run --message-format=json-render-diagnostics
if ($LASTEXITCODE) { throw 'Test build failed' }
$tests = @($build | ConvertFrom-Json | Where-Object {
    $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'zecnero-wallet-gui' -and $_.profile.test -and $_.executable
} | Select-Object -ExpandProperty executable)
if ($tests.Count -ne 1) { throw 'Expected one GUI test executable' }
$ipfs = Join-Path $env:ZECMAIL_KUBO_DIR 'ipfs.exe'
& .\tools\community-ipfs-test.ps1 -KuboExe $ipfs -TestExe $tests[0] -TempRoot $env:TEMP
```

The script starts three real Kubo nodes in a private loopback swarm with separate temporary repositories. A uploads a synthetic image. B starts empty and pins both blocks using the reader's save operation. The script stops A, runs garbage collection on B, restarts B and checks both pins. C connects only to B and retrieves both blocks with an empty cache. The script cleans up its temporary repositories.

Run the companion test below to exercise the embedded executable, restricted API and direct block reads. Both tests run on one Windows host. Cross-device connectivity, NAT traversal and public IPFS discovery require separate testing.

```powershell
cargo test --locked --manifest-path src-tauri/Cargo.toml --features bundled-kubo --bin zecnero-wallet-gui managed_ipfs_roundtrip -- --ignored
cargo test --locked --manifest-path src-tauri/Cargo.toml --features bundled-kubo --bin zecnero-wallet-gui image_sharing_ipc -- --ignored
```

The second test uses three temporary application states and signed events. A local test relay distributes the post and CIDs. A publishes, B explicitly keeps the image, A locks its wallet and B restarts its node. C receives the signed post, the relay shuts down and C fetches both image blocks from B. Test binaries use loopback addresses, explicit connections, no bootstrap peers, no mDNS and no external routing service.

There is no per-image unpin control in this build. Stopping the built-in node stops serving all local copies. It leaves the repository on disk for the next session. An IPFS pin confirms local storage only. It does not prove another provider has pinned a copy.
