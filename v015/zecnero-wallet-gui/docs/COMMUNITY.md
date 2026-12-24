# Community Alpha on Windows

See the [native test guide](MASQUERADE.md) for desktop and Android test profiles. The wallet core and chain protocol remain pinned separately.

## Double-click on Windows

The Windows test build uses a separate profile at `%LOCALAPPDATA%\ZecMail-Masquerade-Alpha5`. Use an empty test wallet. This build does not automatically import earlier profiles.

[Zecnero mode](CHAIN.md) uses your wallet node for text. For public images, choose **Community → IPFS → Start node**, read the disclosure and select **Agree and start**. This lasts until you stop the node, lock Community or the wallet, or exit. You can also [use an external Kubo node](IPFS.md#external-kubo-on-windows). No IPFS node starts automatically.

## Paid pins

On your own original post, choose **••• → Paid pin · Mainnet**. Wait for the wallet and community to finish syncing and for the post to receive its first confirmation. Select the board or global feed, then review the reservation fee. Once a winning reservation reaches six confirmations (21 for legacy reservations), open **Community → Mainnet pins → My reservations** and review its payment before the deadline.

Use [Mainnet pins](MASQUERADE.md#mainnet-pins) only after independently verifying the same treasury address on every client. Reservations and payments require separate approval and spend real ZMR. Placement is a participating-client rule and can be hidden by readers. The [single-device treasury](MASQUERADE.md#mainnet-2-of-3-treasury) has a fixed mainnet receiving address compiled into this version. Regular builds do not expose administration. Compromise of that device may expose multiple shares.

## Unread posts and replies

The Community button in the wallet, mail and forum shows up to 99 unread posts and replies from other people. Select Community to clear the count through the displayed block. Your posts, blocked authors, hidden content, likes, pending messages and older history do not increase it. The read position stays in the encrypted local index. Keep the wallet and Community unlocked in on-chain mode to receive updates.

## Forum boards

No server registration is needed. The wallet still needs to be unlocked and backed up, and a separate password protects the local social identity. Open **Community rules** using the shield in the toolbar, even on the social unlock screen. The rules appear on first entry. **I understand** stores a versioned preference on this device. Closing the dialog without acknowledging it leaves the reminder enabled for the next visit.

| Board | Typical discussion |
| --- | --- |
| Frequency · 自由频道 | Open questions and everyday life, including posts from older builds |
| Deep Web · 深网探索 | Independent sites, lesser-known networks and internet culture |
| Ghost Files · 幽灵档案 | Unsolved mysteries, lost media and sources |
| Cypherpunk · 密码朋克 | Cryptography, privacy tools, ZMR and decentralized systems |
| Midnight · 午夜树洞 | Personal experiences and conversation. Remove identifying details before sharing. |

Select a board to filter the feed, topics and 24-hour chart. The post search follows this selection. People searches, profiles, notifications and bookmarks cover all boards. Click a post's board badge to open its feed, or choose **All boards** to return to the combined view. Switching boards keeps the current draft in memory. Selecting a specific board on the feed also changes the draft destination. Check **Post to** before sending. Its initial value is **Frequency**.

The byte counter reserves space for a [signed board tag](ZSOCIAL1.md#forum-boards). **Review fee** shows the destination, tag and post text separately. A longer post can use more memo parts and change the fee. Cancelling the fee review preserves the draft. Every board is public, including Midnight. Using the same social key links actions across boards. Read the [community rules](COMMUNITY_RULES.md) before posting.

## Reading posts

The feed, profile, bookmarks and search results start with compact previews. Put a title on the first line to use it as your preview. Readers see at most two lines and the number of attached pictures. Select a preview or **Read full post** to expand that post in place. Opening another post folds the previous one. The top arrow and **Collapse post** at the end return to the same card. The keyboard shortcuts are Enter and Space when the preview has focus.

Opening a conversation shows its main post and replies immediately. Back restores the previous list. Reading state stays in memory and resets on a board or sort change. An unopened gallery makes no image requests. After expansion, the existing image consent setting still applies. Reading controls never submit an event, spend funds or change the 4,000-byte wire budget.

## Reading the network card

Select the status next to the network name to compare the wallet node height, its estimate of network height, the community scan height and any remaining history. A missing estimate is shown as a dash.

While Community is visible, the card reads the wallet's local status every ten seconds. In [Zecnero mode](CHAIN.md), **Synced** means the community scan has caught up to the observed tip and finished its history window. **Loading history** means the scan has reached the tip but earlier blocks are still being read. A node can lag behind the wider network without reporting it. The pending count tracks local publications awaiting inclusion.

**Connected peers** counts connections reported by your wallet node. The total number of nodes worldwide is unknown. A dash means the count is unavailable. Zero means the node reported no connections. The wallet uses `/health` or `getpeerinfo`. If neither supplies a count, a successful chain scan may query `getnetworkinfo` on the same custom endpoint without credentials or cookies. This fallback caches the count in memory for one minute. The animated globe is a local illustration and uses no IP lookup or map service.

In **Block activity**, select a bar to inspect the block height, time, transaction count and hash. Bars cover up to 12 recent blocks checked by the scanner and count every transaction, including the block reward. The encrypted chain index stores these summaries. On upgrade, the next successful scan fills the chart while preserving earlier scan progress and pending publications. A detected chain reorganization clears outdated summaries.

## Try two clients in HTTP relay mode

1. Use the isolated launcher in the portable build or set the three test paths described below. Use a new disposable wallet. Never import a funded wallet or use a real recovery phrase in a development build. Select the same network for both clients. The wallet can be created offline. Complete its normal backup verification before opening Community.
2. Start a [relay](RELAY.md) on one machine. On a second machine use a tunnel to that relay or a shared HTTPS endpoint. For two local instances run `.\Start-Community.ps1 -Profile A` and `.\Start-Community.ps1 -Profile B` in separate PowerShell windows. Both may use `http://127.0.0.1:8791` if the relay runs on that machine.
3. From Mail or Wallet open Community. Set an independent password of at least ten characters. Each instance generates its own Ed25519 key. Check the public keys on Profile. They should differ. No other user can see an unreplicated local post.
4. In Community Settings turn off Zecnero on-chain mode and enter one relay origin per line, up to six. Save and review the disclosure. Adding an endpoint shares your authored relay history, including past deletion markers and original content. The status bar reports sent and received events, errors and pending local work. Remove all endpoints to work locally.
5. Publish a short tagged post on A. Use Sync now on A and B. On B reply, quote, like and follow. On A check Notifications, profile counts and the conversation. Unlike and unfollow on B and sync again. Lock A, reopen it and check that bookmarks survive. A bookmark is local and will not appear on B. Use the post options to block a key or record a local report.
6. For [public images](IPFS.md), start IPFS on both clients. On A choose, paste or drop up to nine files. Upload approval publishes the blocks immediately. On B load and enlarge a post image. Choose **Help keep this image → Save and share**. Wait for the byte count before closing A. Keep B online so other readers can retrieve the image.
7. Edit Profile to optionally link a public ZecMail identity card and an Orchard address. Verify identities out of band. A mail link opens the existing composer after review. A [tip](TIPPING.md) uses the existing wallet with a separate approval. There is no need to make a payment to test the feed.

The Latest and Following feeds operate on the locally verified event log. Hot windows are rolling 24 hours and seven days. Enabling personalized ranking adds suggestions and a recommended feed. The [formula and event format](ZSOCIAL1.md) are public. Search covers synchronized content only. Reports and blocked keys are local. Notifications are derived from active interactions and have no push or read receipts.

## Build from the checked-out revision

On Windows x64 use Visual Studio Build Tools with the C++ workload, a Windows SDK, Rust MSVC 1.99.1, WebView2 and Node 24 for JS tests. The source archive already includes the wallet and vendored protocol siblings. A Git checkout needs the following siblings from the parent directory. Skip the clone commands for folders already present.

```powershell
git clone https://github.com/wqy2706113/zecmail-wallet.git zecnero-wallet
git -C zecnero-wallet checkout --detach 076f07b21201b48ffe20de1131d86504cada809f
# Only on a fresh pinned checkout. The chain source ZIP already contains this patch.
git -C zecnero-wallet apply --check ../zecnero-wallet-gui/tools/zecnero-social.patch
git -C zecnero-wallet apply ../zecnero-wallet-gui/tools/zecnero-social.patch
git clone https://gitlab.com/zecnero/zecnerod.git zecnerod
git -C zecnerod checkout --detach e5301a84218ff293fc4a1b89056e58bb61963d7c
Set-Location zecnero-wallet-gui
$env:RUSTUP_TOOLCHAIN = '1.99.1-x86_64-pc-windows-msvc'
$env:RUSTFLAGS = '--cfg curve25519_dalek_backend="serial"'
```

For **ZecMail-Forum.exe**, verify and extract the official [Kubo v0.43.2 Windows amd64 release](https://github.com/ipfs/kubo/releases/tag/v0.43.2). Point `ZECMAIL_KUBO_DIR` at the directory containing `ipfs.exe`, `LICENSE`, `LICENSE-MIT` and `LICENSE-APACHE`. Adjust the example path. The app checks the extracted executable against the same SHA-256 digest before starting it.

```powershell
$env:ZECMAIL_KUBO_DIR = (Resolve-Path 'C:\Tools\kubo').Path
$ipfs = Join-Path $env:ZECMAIL_KUBO_DIR 'ipfs.exe'
if ((Get-FileHash -LiteralPath $ipfs -Algorithm SHA256).Hash -ne '5e58e80850d09a2574291d9b8760f5a841b87c5f0bffebe9f0b146ebf8b6f636') {
    throw 'Unexpected Kubo executable'
}
cargo build --manifest-path src-tauri/Cargo.toml --locked --release --features bundled-kubo
if ($LASTEXITCODE) { throw 'Build failed' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { '.\src-tauri\target' }
Copy-Item -LiteralPath (Join-Path $target 'release\zecnero-wallet-gui.exe') -Destination .\ZecMail-Forum.exe
```

`bundled-kubo` includes `standalone-alpha` and `custom-protocol`. For a smaller standalone build using external Kubo only, use `--features standalone-alpha` without the Kubo directory. For the installed profile, use `--features custom-protocol`. The optional HTTP relay builds separately with `cargo build --manifest-path relay/Cargo.toml --locked --release`. Isolated profiles can override `ZECNERO_GUI_CONFIG_DIR`.

The portable build used `CARGO_PROFILE_RELEASE_LTO=false` and `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16` for the GUI. Keep the serial curve backend. The project does not require an npm build to embed `ui/`. An optional Playwright smoke test uses a locally installed Playwright and Edge with synthetic IPC fixtures and no network. It never ships in the frontend.

## Isolated tests and launch

Use a fresh test directory with private inheritance. In PowerShell set these variables for this session before running the tests. Never change permissions on an existing user's wallet directory.

```powershell
$root = Join-Path $env:LOCALAPPDATA ("ZecMail-QA-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $root | Out-Null
$id = [System.Security.Principal.WindowsIdentity]::GetCurrent().User
icacls.exe $root /inheritance:r /grant:r "*$($id.Value):(OI)(CI)F" '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F'
if ($LASTEXITCODE -ne 0) { throw "Private test directory required" }
$env:TMP = (New-Item -ItemType Directory -Path "$root/tmp").FullName
$env:TEMP = $env:TMP
$env:ZECNERO_GUI_CONFIG_DIR = "$root/config"
$env:ZECNERO_GUI_WALLET_DIR = "$root/wallets"
$env:WEBVIEW2_USER_DATA_FOLDER = "$root/webview"
cargo test --locked --manifest-path ../zecnero-wallet/Cargo.toml --lib
cargo test --locked --manifest-path social/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
node --test tools/community-model.test.cjs tools/community-tip.test.cjs
& .\src-tauri\target\release\zecnero-wallet-gui.exe
```

If `CARGO_TARGET_DIR` is set, adjust the executable path. The native GUI acceptance tests use temporary wallets. The multi-client test starts real loopback HTTP relays and launches separate test processes with different encrypted vaults. It requires loopback sockets. See [IPFS](IPFS.md) for the separate Kubo integration commands. Do not enable the suite's existing phrase-file test or point tests at user data.

## Storage and upgrades

Back up the matching encrypted `<network>.chain` file alongside the vault after closing the app. It holds the chain cursor, pending publications, mode and last reserved author sequence. Restoring only one file or writing with an earlier client can reuse author sequences. Avoid mixing versions or running active copies of a social identity.

No wallet schema migration is needed. An opt-in vault is created under `community-v1/<network>.vault` in the app configuration folder. Its binary header is `ZSCVAU01` followed by a 16-byte salt, 24-byte nonce and authenticated ciphertext over the seed and state. Unknown formats are refused. Close the app before backing up or restoring this file. Recovering the wallet does not recover Community. Losing the social password or file loses the signing identity. Never use two live copies of a vault. Older builds ignore the directory. The public image cache can be cleared independently.

The same Rust commands are registered through the existing mobile entry point. Android requires its SDK and NDK. The older macOS guide targets an earlier tag. Only the Windows desktop build and responsive browser layouts have been exercised here. See [Status](../STATUS.md).
