<!-- ZECMAIL-PUBLIC-ALPHA -->

<div align="center">

<img src="branding/zecmail.svg" width="100" alt="ZecMail">

# ZecMail

### Private blockchain messaging.

**Your keys. Your messages.**

![Version](https://img.shields.io/badge/version-0.1.0--alpha-FF681E)
![Platform](https://img.shields.io/badge/platform-macOS%20ARM64-black)
![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)
![Status](https://img.shields.io/badge/status-experimental-orange)

[Download](https://github.com/wqy2706113/zecmail/releases) ·
[Build](docs/zecmail/BUILD.md) ·
[Security](docs/zecmail/SECURITY.md) ·
[Privacy](docs/zecmail/PRIVACY.md)

</div>

---

## What is ZecMail?

ZecMail is an open-source desktop application for private
blockchain-based messaging, powered by the Zecnero network
and its Orchard shielded transaction protocol.

It combines a self-custodial wallet, cryptographic identities,
and blockchain-based message delivery.

## Features

- Orchard shielded messaging
- Cryptographically signed messages
- Self-custodial wallet and identities
- Encrypted local contacts and sent-mail archive
- Blockchain-based message delivery
- Transaction fee estimation
- Transaction status tracking
- Real-time network status
- Integrated asset wallet
- Apple Silicon macOS desktop application

## Download

Download the DMG and SHA256SUMS.txt from GitHub Releases.

Verify the downloaded package:

    shasum -a 256 -c SHA256SUMS.txt

The initial release is available for Apple Silicon Macs.

The application has not been notarized by Apple.
Do not disable operating-system security protections.

## Public Alpha Notice

ZecMail is experimental software and has not undergone
an independent security audit.

Use test funds or small amounts only.

Blockchain and network metadata may remain observable.

The independent HPKE encryption layer is experimental
and is not active in the current messaging transport.

ZecMail does not guarantee anonymity or forward secrecy.

## Documentation

- [Build from source](docs/zecmail/BUILD.md)
- [Security policy](docs/zecmail/SECURITY.md)
- [Privacy model](docs/zecmail/PRIVACY.md)
- [Changelog](docs/zecmail/CHANGELOG.md)

## Credits and License

ZecMail is an independent project derived from the
Zecnero wallet and desktop wallet projects.

It is not an official Zecnero release.

The original upstream history, copyright notices,
and licenses are retained.

Licensed under MIT OR Apache-2.0.

- [MIT License](LICENSE-MIT)
- [Apache License 2.0](LICENSE-APACHE)

---

## Original Upstream Documentation

# zecnero-wallet-gui

Desktop wallet for Zecnero (ZMR). A Tauri app on top of the [zecnero-wallet](https://gitlab.com/zecnero/zecnero-wallet) library. It reaches the network through the public node, your own zecnerod, or a node URL you choose; keys, the scan for your coins and signing stay on your computer.

Every Zecnero payment is shielded. Mainnet is Orchard only from block 1: no transaction can pay a Sapling address or spend a Sapling note. Transparent outputs exist only in mining rewards, which must be shielded into Orchard before they can be spent.

[![License: MIT OR Apache-2.0](docs/badges/license.svg)](#license)
[![Release 0.4.3](docs/badges/release.svg)](https://zecnero.org/wallets)

![The overview screen: total balance, transparent and shielded amounts, recent activity](docs/screenshot-overview.png)

The overview at the default 1280x800 window size, captured from the 0.2.1 release build against a local Regtest node. That is why it says Regtest and 0 peers (a Regtest node has none), and the dates are the Regtest node's block times.

## Status

| | |
|---|---|
| **Works today** | Create a wallet (24-word seed with a backup check), restore with a birthday height, a unified (Orchard) receive address and a transparent mining address with QR codes, sends to unified addresses with memos, shielding mined coins into Orchard, importing a `zecnero-keygen` key and sweeping or shielding only its coins, rescan, history. On the Testnet before its NU2 upgrade, also a Sapling address, sends to Sapling addresses and moving Sapling funds to Orchard. New wallets use the public node (rpc.zecnero.org on Mainnet, node.zecnero.org on the Testnet), so nothing else needs installing; your own zecnerod or another node URL work too (Node settings). There is no light server: the wallet downloads whole blocks and finds its notes itself. |
| **Not yet** | Code signing: the Windows exe has no Authenticode signature, so SmartScreen warns on first start, and a macOS build, where there is one, is not notarized. |
| **Network** | Mainnet by default. The Testnet (coins of no value) and Regtest (local testing against your own node) are in Node settings, each with its own wallet file and node. |

All wallet logic (keys, addresses, fees, coin selection, proving, signing) lives in the library. This repository holds the screens and a thin command layer.

## Download

Builds of 0.4.3 for Windows and Linux, and for macOS where the release page lists one, are linked from [zecnero.org/wallets](https://zecnero.org/wallets). Each release folder has `SHA256SUMS` and `SHA256SUMS.asc`. Verify before you install or unzip. The release key fingerprint is `FFFC 8AC0 2BF7 B4B4 50B4 3B1F 6532 09A3 44E7 5767`.

Windows (PowerShell, with [Gpg4win](https://www.gpg4win.org/) installed). Set `$base` to the release folder and `$f` to the file you want, both as the release page names them:

```powershell
$base = "<release folder URL>"
$f = "<file name>"
foreach ($x in $f, "SHA256SUMS", "SHA256SUMS.asc") { curl.exe -fLO "$base/$x" }
curl.exe -fLO https://zecnero.org/zecnero.asc
$gpg = "C:\Program Files\GnuPG\bin\gpg.exe"
& $gpg --import zecnero.asc
& $gpg --fingerprint 653209A344E75767
& $gpg --verify SHA256SUMS.asc SHA256SUMS
$expected = (Select-String -Path SHA256SUMS -Pattern " $f$").Line.Split(" ")[0]
if ((Get-FileHash $f -Algorithm SHA256).Hash.ToLower() -eq $expected) { "OK  $f" } else { "MISMATCH  $f" }
```

Compare the fingerprint by eye; gpg says "Good signature" for any key you have imported. The Linux and WSL commands are in the [zecnero-wallet README](https://gitlab.com/zecnero/zecnero-wallet#download).

On Windows, extract the whole zip into one folder and run `zecnero-wallet-gui.exe` from there. It needs `WebView2Loader.dll` beside it. If the zip has the two `.params` files (the Sapling parameters), keep them there too; without them the wallet downloads them the first time it needs them. The app uses the Microsoft Edge WebView2 Runtime, which Windows 11 and current Windows 10 already have. If it is missing, the app says so and how to install it. On Linux and macOS, install the package the release page offers for your system in the usual way. If the app fails to start, the reason is in the log file listed under [How it works](#how-it-works).

## Quick start

1. **Start the wallet.** It starts on Mainnet with the public node at rpc.zecnero.org. **Node settings** has the other choices: your own node, another node URL, the Testnet and Regtest.
2. **Create a new wallet.** Choose a passphrase of at least 10 characters. Write down the 24 words; the next screen asks for three of them before the wallet opens.
3. **Receive.** Open Receive and copy your unified (`nu1…`) address, or show its QR code; give it to anyone paying you. Below it is your transparent mining address (`N1…`). Only mined coins may be paid to it, and **Shield it** on the overview moves them into Orchard before you spend them. The addresses show at once; the status at the bottom left says whether the wallet is still scanning.
4. **Get coins.** Mine some coins with the [mining guide](https://zecnero.org/mine) and import the key, or ask someone to send you some. After one confirmation the payment shows in the overview under shielded, with its memo in the history.

### Before Mainnet starts

Mainnet starts on Saturday, December 12, 2026 at 16:00 UTC. Until then rpc.zecnero.org does not answer, and the overview says **Can't reach the server**, with **Retry** and **Change server**. You can create or restore a wallet in the meantime. Its keys and addresses stay on your computer and nothing is lost; the wallet keeps trying the server by itself. A wallet created while the server cannot be reached scans from block 1.

### Testnet

Choose **Testnet** under **Node settings** and click **Save and test**. The Testnet has its own wallet file and its own node setting (the public node at node.zecnero.org unless you choose another), so switching networks and back finds each wallet as you left it. Testnet coins have no value.

From the Testnet's NU2 upgrade the Testnet is Orchard only, as Mainnet is from block 1. Before NU2 the overview offers **Move Sapling to Orchard**, which moves every Sapling note into your Orchard address in one shielded transaction, and counts down the blocks left. Sapling funds not moved before NU2 cannot be spent after it.

On the Testnet the unified address starts with `nutest1…` and the mining address with `nm…`. Until NU2 a Sapling (`ntestsapling1…`) address is shown below the unified one, for senders whose wallet does not support unified addresses; from NU2 Sapling addresses cannot be paid and it is not shown.

To get Testnet coins, paste your unified address into the faucet at [faucet.zecnero.org](https://faucet.zecnero.org) (it asks you to pass a captcha first), mine some coins with the [mining guide](https://zecnero.org/mine) and import the key, or ask someone on Testnet to send you some.

Coming from 0.2.x: the first time a later version opens your `testnet.wallet`, it copies the file unchanged to `testnet.wallet.v1.bak` in the same folder (unless that file already exists), rewrites `testnet.wallet` in format 2, which 0.2.x cannot open, and scans the shielded pools again from the wallet's birthday.

### Node settings

- **Public node (easiest):** nothing to install. A node you do not run can see your IP address, each transaction you send and when, and your transparent addresses with their balances and history (the wallet looks up their coins by address). It also sees which blocks the wallet downloads, which shows roughly when the wallet was created. It cannot see your keys, which shielded addresses and notes are yours, your shielded balance, or shielded amounts and memos. The public node is run by the Zecnero project behind Cloudflare.
- **My own node:** zecnerod on this computer, the most private. With the node in WSL2, run zecnerod with RPC on `127.0.0.1:8732` for Mainnet or `127.0.0.1:18732` for the Testnet ([config](https://gitlab.com/zecnero/zecnero-wallet#your-own-node)), then choose the network, keep its port, and set the cookie file path to the node's cookie seen from Windows, for example `\\wsl.localhost\Ubuntu-22.04\home\you\.cache\zebra\.cookie` (your distro name from `wsl -l`, your WSL user name). Click **Save and test**.
- **Custom node URL:** another node you trust, `https://` only (`http://` only for 127.0.0.1).

An open wallet keeps the node saved in its file; wallets from before 0.2.1's node setting keep using your own node. Each network keeps its own node setting, so a node chosen for one network never carries over to another.

### Status

The box at the bottom left says one thing at a time: **Synced · block N**; **Scanning your wallet · block X of N** while the wallet catches up (balance and history show what it has found so far); **Syncing · block X** when the node itself is behind; **Waiting for peers**; **Node offline** or **Public node unreachable**, retried every few seconds; **Public node busy** when it rate-limits. While the node cannot be reached, the top of the window says so too, with **Retry** and **Change server**. Sending waits until the wallet has scanned up to the node's tip.

## Build from source

The Windows build is cross-compiled from Linux with MinGW. This is how the release is built and the only path that has been tested. A native MSVC build and the NSIS installer (which needs `tauri-cli` and `makensis`) have not been.

Tested on Ubuntu 22.04 (WSL2) with rustc and cargo 1.98.1 and Tauri 2. `Cargo.toml` declares `rust-version = "1.85"`. The app depends on zecnero-wallet and on zecnerod's vendored `zcash_protocol` by path, so all three repositories sit side by side:

```sh
sudo apt install build-essential git gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
mkdir zecnero && cd zecnero
git clone https://gitlab.com/zecnero/zecnerod.git
git clone https://gitlab.com/zecnero/zecnero-wallet.git
git clone https://gitlab.com/zecnero/zecnero-wallet-gui.git
cd zecnero-wallet-gui/src-tauri
cargo build --release --locked --target x86_64-pc-windows-gnu --features custom-protocol
```

`--features custom-protocol` embeds the `ui/` folder in the binary. A plain `cargo build` leaves it out. The output folder `target/x86_64-pc-windows-gnu/release/` holds `zecnero-wallet-gui.exe` and `WebView2Loader.dll`. Copy both to the same folder on Windows.

Tests run as a Windows exe through WSL interop:

```sh
cargo test --target x86_64-pc-windows-gnu
```

Check that the vendored `zcash_protocol` is the one linked: `cargo tree --target x86_64-pc-windows-gnu -i zcash_protocol` must show `zecnerod/vendor/zcash_protocol`. [STATUS.md](STATUS.md) has the test results and open issues.

## How it works

Every key, address, fee and signing operation is a call into the zecnero-wallet library. The library's README covers the parts the two share: [how it reaches a node](https://gitlab.com/zecnero/zecnero-wallet#how-it-works), key derivation (BIP-44 `m/44'/coin'/…` and ZIP-32 `m_Sapling/32'/coin'/0'` and `m_Orchard/32'/coin'/0'`, coin type 1 on Testnet and 8733 on Mainnet), and where the Sapling parameters come from.

The screens are plain HTML, CSS and JavaScript under `ui/`, served from inside the exe under a strict Content Security Policy: no remote scripts, styles, fonts, images or connections. The Rust side is in `src-tauri/src/`: `commands.rs` holds the Tauri commands, `worker.rs` the background sync, `status.rs` the status line, `onboarding.rs` the backup check, `qr.rs` the QR codes and `settings.rs` the node settings. Every command runs off the window's thread, and none waits on the network or, for longer than a few seconds, on the wallet: the sync worker does all network work without holding the wallet, and pages read a snapshot it keeps up to date.

Files on Windows:

| What | Where |
|---|---|
| Wallets (encrypted), one per network | `%APPDATA%\zecnero-wallet\mainnet.wallet`, `testnet.wallet` and `regtest.wallet` |
| Node settings (no secrets) | `%APPDATA%\org.zecnero.wallet\gui-settings.json` |
| WebView2 profile | `%LOCALAPPDATA%\org.zecnero.wallet\` |
| Log (no secrets, rotated at 1 MiB) | `%APPDATA%\zecnero-wallet\logs\gui.log` |
| Sapling parameters | beside the exe, or `%APPDATA%\ZcashParams`, or `%APPDATA%\zecnero-wallet\params` |

On Linux the wallets and the log are under `~/.local/share/zecnero-wallet/` and the node settings under `~/.config/org.zecnero.wallet/`. On macOS both folders, `zecnero-wallet/` and `org.zecnero.wallet/`, are under `~/Library/Application Support/`.

The GUI keeps one wallet file per network at these fixed paths and opens the one for the network chosen in Node settings. They are the same files the command-line wallet uses by default, so both see the same wallet, one at a time.

## Security

The wallet file is encrypted with Argon2id and XChaCha20-Poly1305; the [library README](https://gitlab.com/zecnero/zecnero-wallet#security) has the parameters. What the GUI adds:

- **Seed phrase.** It is shown once, after you choose a passphrase. The wallet only opens after you pick three of its words correctly. If the app closes before that check, the next unlock shows the phrase again and asks again, so a backup that was never checked cannot be used.
- **Backup and restore.** The 24 words are the backup; write them down offline. **Restore from seed** takes the words, an optional birthday height and a new passphrase. A key imported from `zecnero-keygen` is not covered by the seed; keep it separately.
- **Secrets in the WebView.** The phrase and passphrase pass through the page as JavaScript strings, which cannot be wiped from memory. The page clears fields and drops references, and turns off spellcheck and autocomplete on them. The Rust side keeps secrets in zeroizing buffers.
- **Debugging.** If `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` contains `--remote-debugging-port`, WebView2 exposes the page to any local program. Do not run the wallet with it set.
- **Unsigned exe.** The exe has no Authenticode signature yet. The signed `SHA256SUMS` is what tells you the file is ours.

Report vulnerabilities to **security@zecnero.org**, not in a public issue. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Related repositories

- [zecnerod](https://gitlab.com/zecnero/zecnerod): the full node the wallet talks to
- [zecnero-wallet](https://gitlab.com/zecnero/zecnero-wallet): the wallet library this app is built on, and the command-line wallet
- [xmrig-zecnero](https://gitlab.com/zecnero/xmrig-zecnero): the CPU miner
- [zecnero-bridge](https://gitlab.com/zecnero/zecnero-bridge): connects the node to the miner
- [zecnero-explorer](https://gitlab.com/zecnero/zecnero-explorer): the block explorer at [explorer.zecnero.org](https://explorer.zecnero.org)

## License

`src-tauri/Cargo.toml` declares the license as `MIT OR Apache-2.0`, at your option, the same as zecnerod. The texts are in [`LICENSE-APACHE`](LICENSE-APACHE) and [`LICENSE-MIT`](LICENSE-MIT).
