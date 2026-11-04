# zecnero-wallet-gui

Windows desktop wallet for Zecnero (ZMR). A Tauri app on top of the [zecnero-wallet](https://gitlab.com/zecnero/zecnero-wallet) library. It reaches the network through the public node, your own zecnerod, or a node URL you choose; keys, the scan for your coins and signing stay on your computer.

Every Zecnero payment is shielded. Transparent outputs exist only in mining rewards, which must be shielded before they can be spent. Mainnet enforces this from block 1. The testnet enforces it from its network upgrade (NU1).

From the testnet's NU2 upgrade the testnet is Orchard only, as Mainnet is from block 1: no transaction can pay a Sapling address or spend a Sapling note. Before NU2 the overview offers **Move Sapling to Orchard**, which moves every Sapling note into your Orchard address in one shielded transaction, and counts down the blocks left. Sapling funds not moved before NU2 cannot be spent after it. From NU2 the receive screen shows your unified address only, and the send form takes unified addresses only.

[![License: MIT OR Apache-2.0](docs/badges/license.svg)](#license)
[![Release 0.2.2](docs/badges/release.svg)](https://zecnero.org/wallets)
[![Status: testnet beta](docs/badges/testnet-beta.svg)](#status)

![The overview screen: total balance, transparent and shielded amounts, recent activity](docs/screenshot-overview.png)

The overview at the default 1280x800 window size, captured from the 0.2.1 release build against a local Regtest node. That is why it says Regtest and 0 peers (a Regtest node has none), and the dates are the Regtest node's block times.

## Status

| | |
|---|---|
| **Works today** | Create a wallet (24-word seed with a backup check), restore with a birthday height, a unified (Orchard) receive address plus Sapling (until NU2) and transparent ones with QR codes, sends to unified and Sapling (until NU2) addresses with memos, shielding mined coins into Orchard (into Sapling until the network upgrade NU1, where Orchard starts; before it a unified address is paid through its Sapling receiver), moving Sapling funds to Orchard before NU2, importing a `zecnero-keygen` key and sweeping or shielding only its coins, rescan, history. New wallets use the public node at node.zecnero.org, so nothing else needs installing; your own zecnerod or another node URL work too (Node settings). There is no light server: the wallet downloads whole blocks and finds its notes itself. |
| **Not yet** | Mainnet: not launched. No installer and no code signing yet, so Windows SmartScreen warns on first start. |
| **Network** | Testnet only (Regtest for local testing). Testnet coins have no value. |

All wallet logic (keys, addresses, fees, coin selection, proving, signing) lives in the library. This repository holds the screens and a thin command layer.

## Download

Get `zecnero-wallet-gui-0.2.2-win64.zip` (0.2.2, the recommended release) with `SHA256SUMS` and `SHA256SUMS.asc` from <https://downloads.zecnero.org/wallet-v0.2.2/>, or from [zecnero.org/wallets](https://zecnero.org/wallets). Verify before you unzip. The release key fingerprint is `FFFC 8AC0 2BF7 B4B4 50B4 3B1F 6532 09A3 44E7 5767`.

Windows (PowerShell, with [Gpg4win](https://www.gpg4win.org/) installed):

```powershell
$base = "https://downloads.zecnero.org/wallet-v0.2.2"
foreach ($f in "zecnero-wallet-gui-0.2.2-win64.zip", "SHA256SUMS", "SHA256SUMS.asc") { curl.exe -fLO "$base/$f" }
curl.exe -fLO https://zecnero.org/zecnero.asc
$gpg = "C:\Program Files\GnuPG\bin\gpg.exe"
& $gpg --import zecnero.asc
& $gpg --fingerprint 653209A344E75767
& $gpg --verify SHA256SUMS.asc SHA256SUMS
$f = "zecnero-wallet-gui-0.2.2-win64.zip"
$expected = (Select-String -Path SHA256SUMS -Pattern " $f$").Line.Split(" ")[0]
if ((Get-FileHash $f -Algorithm SHA256).Hash.ToLower() -eq $expected) { "OK  $f" } else { "MISMATCH  $f" }
```

Compare the fingerprint by eye; gpg says "Good signature" for any key you have imported. The Linux and WSL commands are in the [zecnero-wallet README](https://gitlab.com/zecnero/zecnero-wallet#download).

**0.3.0-beta (Orchard).** A beta of 0.3.0, `zecnero-wallet-gui-0.3.0-beta-win64.zip`, is at <https://downloads.zecnero.org/wallet-v0.3.0-beta/>; verify it the same way, with `wallet-v0.3.0-beta` and that file name in the commands above. It adds the unified (Orchard) receive address and Orchard balances. Orchard starts at NU1 (Testnet block 16,529); before that the beta shields to Sapling. 0.2.2 stays the recommended release.

The beta changes the wallet file to format 2, which 0.2.2 cannot open. The first time it opens your wallet, it copies `%APPDATA%\zecnero-wallet\testnet.wallet` unchanged to `testnet.wallet.v1.bak` in the same folder (unless that file already exists), rewrites `testnet.wallet` in format 2 and scans the shielded pools again from the wallet's birthday. To keep a 0.2.2 copy of your own, close the wallet and copy `testnet.wallet` somewhere else before you start the beta. To go back to 0.2.2, close the wallet and copy `testnet.wallet.v1.bak` (or your copy) over `testnet.wallet`.

Extract the whole zip into one folder and run `zecnero-wallet-gui.exe` from there. It needs `WebView2Loader.dll` beside it. The two `.params` files are the Sapling parameters; keep them there too, or the wallet downloads them the first time you shield or send from shielded funds. The app uses the Microsoft Edge WebView2 Runtime, which Windows 11 and current Windows 10 already have. If it is missing, the app says so and how to install it. If the app fails to start, the reason is in the log file listed under [How it works](#how-it-works).

## Quick start

1. **Start the wallet.** It uses the public node unless you choose otherwise under **Node settings**.
2. **Create a new wallet.** Choose a passphrase of at least 10 characters. Write down the 24 words; the next screen asks for three of them before the wallet opens.
3. **Receive.** Open Receive and copy your unified (`nutest1…`) address, or show its QR code. Until NU2 your Sapling (`ntestsapling1…`) address is below it, for senders whose wallet does not support unified addresses; from NU2 Sapling addresses cannot be paid and it is not shown. The addresses show at once; the status at the bottom left says whether the wallet is still scanning.
4. **Get coins.** Paste the address into the faucet at [faucet.zecnero.org](https://faucet.zecnero.org) (it asks you to pass a captcha first), mine some coins with the [mining guide](https://zecnero.org/mine) and import the key, or ask someone on Testnet to send you some. After one confirmation the payment shows in the overview under shielded, with its memo in the history.

### Node settings

- **Public node (easiest):** nothing to install. A node you do not run can see your IP address, each transaction you send and when, and your transparent addresses with their balances and history (the wallet looks up their coins by address). It also sees which blocks the wallet downloads, which shows roughly when the wallet was created. It cannot see your keys, which shielded addresses and notes are yours, your shielded balance, or shielded amounts and memos. The public node is run by the Zecnero project behind Cloudflare.
- **My own node:** zecnerod on this computer, the most private. With the node in WSL2, run a Testnet node with RPC on `127.0.0.1:18732` ([config](https://gitlab.com/zecnero/zecnero-wallet#your-own-node)), then choose Testnet, keep port 18732, and set the cookie file path to the node's cookie seen from Windows, for example `\\wsl.localhost\Ubuntu-22.04\home\you\.cache\zebra\.cookie` (your distro name from `wsl -l`, your WSL user name). Click **Save and test**.
- **Custom node URL:** another node you trust, `https://` only (`http://` only for 127.0.0.1).

An open wallet keeps the node saved in its file; wallets from before 0.2.1's node setting keep using your own node.

### Status

The box at the bottom left says one thing at a time: **Synced · block N**; **Scanning your wallet · block X of N** while the wallet catches up (balance and history show what it has found so far); **Syncing · block X** when the node itself is behind; **Waiting for peers**; **Node offline** or **Public node unreachable**, retried every few seconds; **Public node busy** when it rate-limits. Sending waits until the wallet has scanned up to the node's tip.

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
| Wallet (encrypted) | `%APPDATA%\zecnero-wallet\testnet.wallet` |
| Node settings (no secrets) | `%APPDATA%\org.zecnero.wallet\gui-settings.json` |
| WebView2 profile | `%LOCALAPPDATA%\org.zecnero.wallet\` |
| Log (no secrets, rotated at 1 MiB) | `%APPDATA%\zecnero-wallet\logs\gui.log` |
| Sapling parameters | beside the exe, or `%APPDATA%\ZcashParams`, or `%APPDATA%\zecnero-wallet\params` |

The GUI holds one wallet per network at that fixed path. It is the same file the command-line wallet uses by default, so both see the same wallet, one at a time.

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
