<a name="top"></a>

<p align="center">
  <img src="docs/masquerade/v015/masquerade.svg" width="100%" alt="Zecmail Masquerade v0.1.5. Your identity. Your keys. Your mail." />
</p>

<p align="center"><strong>Encrypted mail, a public forum and a self-custody ZMR wallet on Zecnero.</strong></p>

<p align="center">
  <a href="#install"><img src="docs/masquerade/v015/get-en.svg" width="31%" alt="Get Zecmail v0.1.5" /></a>
  <a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Viewer.html"><img src="docs/masquerade/v015/viewer-en.svg" width="31%" alt="Download the read-only HTML Viewer" /></a>
  <a href="#verify"><img src="docs/masquerade/v015/verify-en.svg" width="31%" alt="Verify the release and inspect the source" /></a>
</p>

<p align="center"><a href="#tour">Community &amp; mail</a> &nbsp; &nbsp; <a href="#studio">Pixel studio</a> &nbsp; &nbsp; <a href="#network">Nodes &amp; fees</a> &nbsp; &nbsp; <a href="#backup">Backup</a> &nbsp; &nbsp; <a href="README.zh-CN.md">简体中文</a></p>

<a name="preview"></a>

## Canvas & mining · Preview

**[Android ARM64 APK](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-Masquerade-0.1.5-Canvas-Android-arm64.apk)**　 [All platforms](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.5-canvas-mining-preview.1)　 [Verify](#verify)

Draw a satellite’s orbit on your phone and add the equation. Zecmail renders both from the post itself, without IPFS.

<p align="center">
  <a href="docs/masquerade/v015/android/community-en.png"><img src="docs/masquerade/v015/android/community-en.png" width="32%" alt="Five public boards and the post composer in the Android community." /></a>
  <a href="docs/masquerade/v015/android/orbit-en.png"><img src="docs/masquerade/v015/android/orbit-en.png" width="32%" alt="A post with a LaTeX equation and a drawing of a satellite orbiting Earth." /></a>
  <a href="docs/masquerade/v015/android/mining-en.png"><img src="docs/masquerade/v015/android/mining-en.png" width="32%" alt="The Android CPU mining dashboard with sample hashrate and a Stop mining button." /></a>
</p>

<p align="center"><sub>Community　·　LaTeX and Canvas　·　CPU mining</sub><br/><sub>Tap to enlarge. Mobile previews use sample accounts and simulated hashrates.</sub></p>

[Canvas editor](docs/masquerade/v015/android/canvas-en.png)　 [Canvas demo](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-Canvas-Demo.html)　 [Mining demo](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-Mining-Demo.html)

<details>
<summary><strong>Android CPU mining</strong>　Start, stop and power use</summary>

Preview build 30017 runs on ARM64 phones with Android 7 or later. Make a complete encrypted backup before upgrading. Mining is off by default.

1. Unlock your backed-up Mainnet wallet. Open **Mining**, select a pool or a compatible solo endpoint and check the payout address.
2. Try **Eco** first (1 thread). **Balanced** uses up to 2 threads and **Max** up to 4. Allow notifications and confirm each session on your phone.
3. Mining can keep using power in the background, with the screen locked or when the battery is low. Tap **Stop mining** in the notification or the app.

The app stops mining at a reported battery temperature of 42 °C or a severe thermal warning. Locking the wallet, removing the app from Recents or disabling the notification also ends the session. Android power management can interrupt it. Each restart requires your approval.

[Android build checks](https://github.com/wqy2706113/zecmail/actions/runs/52287407777)　 [Android source](https://github.com/wqy2706113/zecmail/tree/4635a9d5778e1ce17371cfe13f9d5fe513155fc5/v015)　 [Miner source and licenses](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-Android-Miner-Sources.tar.gz)

</details>

**Curious? Start without a wallet.** [Get Viewer.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Viewer.html), [verify the file](#verify) and open it in your browser. Sync to read the five public boards, or stay offline and [paint a portrait](#studio). You need no seed phrase or ZMR for either.

<sub>Independent, unaudited software. Mainnet transactions spend real ZMR. The screens below use the v0.1.5 app with fictional accounts and simulated network data.</sub>

<a name="tour"></a>

## A public question, a private reply

> Which picture would you send to yourself ten years from now?

Orbit asks everyone on **Frequency**. Luna thinks of a photo she wants to share with just one person.

[![The v0.1.5 community feed with five boards, Orbit’s question and a live block panel.](docs/masquerade/v015/forum-en.png)](docs/masquerade/v015/forum-en.png)

<details>
<summary><strong>Open Luna’s letter</strong>　Which photo did she choose?</summary>

Luna switches to **Compose**. She and Orbit have exchanged signed mail cards and checked their fingerprints. She selects **Require HPKE** to add a second layer of encryption before sending.

![Luna composes a private letter about a rainy night at the observatory.](docs/masquerade/v015/mail-en.png)

![The sender signs a letter, the wallet puts it in shielded memos, and the recipient decrypts and verifies it.](docs/masquerade/v015/route-en.svg)

**How delivery works.** Standard ZMAIL1 letters travel in Orchard shielded memos. HPKE adds encryption with a separate mail key. The recipient can be offline when you send. They receive the letter after the transaction lands in a block and their wallet scans it. A confirmation records inclusion in a block. It is not a read receipt.

Mail works between compatible wallets. An alias like `luna@zecmail` is a local label. Check the full address and fingerprint before sending. Gmail and other SMTP inboxes cannot receive these letters.

[Mail encryption](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MAIL-PRIVACY.zh-CN.md) (中文)　 [Attachments and Markdown](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/Markdown.md)

</details>

<details>
<summary><strong>What would everyone else see?</strong>　Public posts, photos and local bookmarks</summary>

Posts, replies, likes and follows are public signed events. Deleting a post cannot erase its history on the chain. Bookmarks, blocked accounts and muted words stay on your device.

A post can reference up to nine public IPFS images. The chain records their content identifiers. A reachable peer must have the image bytes for a new reader to retrieve them. With the desktop defaults, keeping Community unlocked lets your device serve them. Another reader can choose **Help keep this image → Save and share**.

Public gateways can see the requested identifier and your network address. Android can view these images by default. Sharing from Android requires a separate local Kubo service.

[Public image guide](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/IPFS.md)　 [Community rules](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/COMMUNITY_RULES.md)

</details>

<a name="studio"></a>

## Your portrait, in 512 bytes

Pick a drawing and change one pixel. A 32 × 32 portrait uses 16 colors, so each byte holds two pixels. The **entire drawing** fits in 512 bytes.

![Three animated pixel portraits to remix. A rocket, a sunset on a lake and a fox in a space helmet.](docs/masquerade/v015/identity.svg)

<p align="center"><strong>Download a 512-byte drawing</strong><br/>
<a href="https://raw.githubusercontent.com/wqy2706113/zecmail/main/docs/masquerade/v015/rocket.bin">Rocket</a> &nbsp; &nbsp; <a href="https://raw.githubusercontent.com/wqy2706113/zecmail/main/docs/masquerade/v015/sunset.bin">Sunset</a> &nbsp; &nbsp; <a href="https://raw.githubusercontent.com/wqy2706113/zecmail/main/docs/masquerade/v015/fox.bin">Space fox</a></p>

In **[Viewer.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Viewer.html) → Pixel studio → Load BIN / HEX**, choose the saved `.bin` drawing. Paint with the mouse or use the arrow keys and Space. Save a PNG or export the 512 bytes before closing. This works offline and publishes nothing.

<details>
<summary><strong>Explore the studio and Z Identity market</strong>　What transfers with a portrait?</summary>

![The native Pixel studio with a ringed planet, a 16-color palette and a preview.](docs/masquerade/v015/studio-en.png)

The native app can mint the artwork itself on-chain without an IPFS host. Minting is optional. You can write mail and post without a Z Identity. The mint number is unique, and anyone can copy the art.

**A sale transfers the portrait and mint number.** The seller keeps their community account, credit, level and keys. New atomic orders require six reservation confirmations before payment. Older ones may require 21. Always review the payment deadline in the app. Never transfer funds directly to a listing address.

[Market rules](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MASQUERADE.md#mainnet-z-identity-listings)　 [Illustrated guide to levels and trading](docs/masquerade/tour.md#z-market)

</details>

<a name="install"></a>

## Standard v0.1.5 downloads

For Canvas or CPU mining, choose the **[public preview](#preview)**. The downloads below are the standard edition.

**New in v0.1.5**　The desktop app includes a Zecnero full node. Your computer can verify blocks and share public images over IPFS while Community is open. Android and the browser start with a public node.

**[Standard release notes and downloads](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.5-masquerade)**　 [Verify a file](#verify)　 [Moving from an older version?](#backup)

| Your device | Download | Before you start |
| --- | --- | --- |
| Windows x64 | [Portable EXE](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Windows-x64.exe) | Requires WebView2. Built-in node mode uses WSL 2. |
| Mac | [Apple silicon DMG](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-macos-arm64.dmg) or [Intel DMG](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-macos-intel.dmg) | Check **About This Mac** for your chip. The bundled Mac node is experimental. |
| Linux x64 | [Debian package](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-linux-amd64.deb) | Built on Ubuntu 24.04 with WebKitGTK 4.1. |
| Android ARM64 | [Signed APK](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Android-arm64.apk) | Android 7 or later. Uses the v0.1.4 signing certificate. |
| Browser reader | [Viewer.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Viewer.html) | Sync to read public posts. Draw offline without a wallet. |
| Browser wallet | [Web.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-Web.html) | Manage a wallet, sign locally, send standard mail and read the forum. |

Use a desktop or Android app for posting, HPKE mail, trading, paid pins and complete backups. Both HTML editions are downloadable files. Open a verified copy locally in a compatible browser.

<a name="network"></a>

<details>
<summary><strong>Which node will I use?</strong>　Setup, sync and public RPC traffic</summary>

New desktop profiles start a bundled Zecnero 1.0.1 full node. Allow **20 GiB free** for the first launch and space for growth. On Windows, prepare a default x86-64 WSL 2 distribution with a non-root user first. Zecmail leaves WSL setup to you.

Android and the browser default to the public endpoint. The browser reader starts only when you select sync. Its node choice is independent of the browser wallet. Upgrading keeps your saved native settings.

Already running a node? Choose it in **Node settings → Save and test** to avoid a second chain download. Local mode will stay offline if it cannot connect. The native community reads recent blocks first, then fills in older history while both the wallet and community are unlocked.

[Node setup](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/NODES-AND-IMAGES.md)　 [Desktop and Android traffic](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/COMMUNITY-RPC.md)　 [Browser traffic](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/release-web/RPC-BUDGET.md)

</details>

<details>
<summary><strong>What costs ZMR?</strong>　Mail, public posts and promoted posts</summary>

Read and draw for free. Before you sign a transaction, check the full recipient address, network fee and total. Network fees have no fixed recipient address.

| Action | Where the money goes |
| --- | --- |
| Send mail | Each memo fragment pays the recipient 0.00000054 ZMR. The project service fee is zero. |
| Publish a post or reply | Network fee only. Expand the preview to inspect the zero-value memo addresses. |
| Pin a post for six hours | Base service fee of 0.2 ZMR for one board or 2 ZMR for all boards. The preview shows the developer-controlled treasury address, the final service fee after any discount and any compensation owed to the displaced author. |

A pin reservation and its payment require separate approvals. A reservation can incur a network fee even if you lose the seat. [See fees and the full treasury address](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/PAYMENTS.md).

</details>

<a name="backup"></a>

<details>
<summary><strong>Switching devices?</strong>　Keep your community identity and mail keys</summary>

**The wallet phrase alone cannot restore a separate community identity or an independent mail key.** Both native backup types end in `.zmb`.

1. With the wallet and Community unlocked, select **Keys & backup → Complete backup**. Save the file outside the app. Keep the original wallet, community and any separate mail passwords safe.
2. On the new device, choose the same network and **Restore complete backup** in an empty profile. Do this before creating another wallet.
3. Compare the full community keys, then check mail, progress and portraits after syncing. Keep the old copy until you verify the restore. Back up IPFS files separately.

[Backup formats and migration](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/MASQUERADE.md#backup-and-device-migration)

</details>

<a name="verify"></a>

## Verify the release and build from source

**Canvas and mining preview**　[Checksums](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/SHA256SUMS.txt) · [Signature](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/SHA256SUMS.txt.sig) · [Public key](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-canvas-mining-preview.1/Zecmail-release-public.pem) · [Source by platform](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.5-canvas-mining-preview.1)

**Standard edition**　[8 of 8 build jobs passed](https://github.com/wqy2706113/zecmail/actions/runs/51506975603) for [commit d593311](https://github.com/wqy2706113/zecmail/commit/d5933115adafdad22d57e2629256cd63021dc3b4). The release lives under [`v015/` on the release tag](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015). The default branch includes older code.

<details>
<summary><strong>Verify your download</strong>　Signed checksums and Android certificate</summary>

Choose the files for **the same edition** as your download. For the preview, use the links above. For the standard edition, download the [release public key](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-release-public.pem), [checksum list](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/SHA256SUMS.txt) and [detached signature](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/SHA256SUMS.txt.sig). Compute the public key’s [fingerprint](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/release-signing/FINGERPRINTS.txt) and compare it with a trusted copy from an independent source. If it matches, verify the signature on the list.

```sh
openssl pkey -pubin -in Zecmail-release-public.pem -outform DER | openssl dgst -sha256
openssl dgst -sha256 -verify Zecmail-release-public.pem -signature SHA256SUMS.txt.sig SHA256SUMS.txt
```

After `Verified OK`, compare your file’s exact name and SHA-256 with the signed list. Stop on any mismatch. The Android APK also uses a [long-term certificate](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Android-cert.pem). Windows has no Authenticode signature. macOS apps are ad hoc signed without Apple notarization.

[Verification steps for each platform](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/release-signing/VERIFY.md)

</details>

<details>
<summary><strong>Build the standard edition from source</strong>　Rust, Tauri and browser WASM</summary>

```sh
git clone --depth 1 --branch zecmail-v0.1.5-masquerade https://github.com/wqy2706113/zecmail.git zecmail-015
cd zecmail-015/v015
```

Start with the [release workflow](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/.github/workflows/release-masquerade-015.yml) and the [full node build](https://github.com/wqy2706113/zecmail/actions/runs/51505677875). CI compiles the browser wallet from locked Rust sources and compares its WASM and workers with the contents of both HTML files. Offline transaction tests use synthetic data.

[WASM build guide](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/wasm-core/BUILD.md)　 [Native app](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui)　 [Android build](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.5-masquerade/v015/release-android)　 [Release source ZIP](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.5-masquerade/Zecmail-Masquerade-0.1.5-src.zip)

</details>

## Get involved

[Illustrated walkthrough](docs/masquerade/tour.md)　 [Report a bug or suggest a feature](https://github.com/wqy2706113/zecmail/issues)　 [Upstream contribution guide](CONTRIBUTING.md)　 [Security policy](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/docs/zecmail/SECURITY.md)

Never share a seed phrase, private key, backup or private letter in an issue. Include the app version, OS and steps to reproduce the problem.

Special thanks to **PyromaniHack**, **tamby_** and **CypherNayt** for testing early builds, and to everyone who reported a bug, translated a screen or reviewed the code.

<table align="center">
  <tr>
    <td align="center" width="33%"><img src="docs/masquerade/thanks-pyromanihack.webp" alt="PyromaniHack avatar" width="56" /><br /><sub><strong>PyromaniHack</strong></sub></td>
    <td align="center" width="33%"><img src="docs/masquerade/thanks-tamby.webp" alt="tamby_ avatar" width="56" /><br /><sub><strong>tamby_</strong></sub></td>
    <td align="center" width="33%"><img src="docs/masquerade/thanks-cyphernayt.webp" alt="CypherNayt avatar" width="56" /><br /><sub><strong>CypherNayt</strong></sub></td>
  </tr>
</table>

Built on the work of the Zecnero [node](https://gitlab.com/zecnero/zecnerod), [wallet](https://gitlab.com/zecnero/zecnero-wallet) and [desktop GUI](https://gitlab.com/zecnero/zecnero-wallet-gui) contributors. [Upstream README](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.5-masquerade/v015/zecnero-wallet-gui/UPSTREAM-README.md). Available under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). Third-party components retain their own licenses.

<p align="center"><a href="#top">Back to top ↑</a></p>
