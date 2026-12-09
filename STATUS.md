# zecnero-wallet-gui status

Tauri 2 desktop wallet, Windows first. Testnet beta: transparent, Sapling
and Orchard (unified addresses). Every key, address, amount, fee,
coin-selection, proving and signing operation is a call into
`zecnero-wallet` (../zecnero-wallet, API.md v4.4). This
crate holds no wallet logic.

## 0.4.3 (Mainnet on the desktop; not yet built or uploaded)

Built on zecnero-wallet 0.4.2, as the Android 0.4.2 is. A fresh install starts on Mainnet
through https://rpc.zecnero.org (zecnero-gateway; the library has no public Mainnet node, so
the app keeps the URL), and Testnet and Regtest stay selectable. The settings keep each
network's node, so switching away and back finds that network's node and wallet file as they
were left. Until Mainnet starts, rpc.zecnero.org does not resolve or answers 530: the app still
opens, a wallet can be created or restored offline (a new wallet's birthday falls back to
block 1), and the overview names the server that does not answer, with Retry and Change
server. 49 unit tests pass on Linux and as a Windows exe, and clippy is clean on both. Two
ignored tests: one drives the pages' commands on a Regtest zecnerod (`ZECNEROD_BIN`), including
a send whose broadcast fails and goes out once later; the other prints the receive addresses
for a phrase read from a file. The README still describes the Testnet beta.

## 0.4.0 (Testnet NU2: Orchard only from NU2; not yet built or uploaded)

Built on zecnero-wallet 0.4.0 (API.md v4.4) with zecnerod's v2 vendored zcash_protocol at
`../../zecnerod`. From the Testnet NU2 no transaction may have Sapling spends or outputs, so
Sapling notes not moved before it are frozen for good (the library reports them as
`sapling_frozen`, outside the balance). Before NU2 the overview offers **Move Sapling to
Orchard** (the library's `preview_move_to_orchard`, confirmed like any send, at most 150 notes
per transaction) with the blocks left to NU2. From NU2 the receive screen shows the unified
address only, with a note where the Sapling address was; the send form takes unified addresses
only; an imported key is swept to the unified address. 0.3.x and 0.2.2 stop sending at NU2
("update the wallet or the node"). The wallet file stays format 2. The README badge and
download links keep the previous release until the 0.4.0 zip is built, signed and uploaded.
`TESTNET_NU2_HEIGHT` is a placeholder until the freeze, below the live Testnet tip, so a build
before the freeze treats the Testnet as past NU2: test it on Regtest until then.

## 0.3.0-beta (Orchard, testnet beta; 0.2.2 stays the recommended release)

Needs zecnero-wallet 0.3.0-beta (API.md v4.0). Before NU1 (Testnet block 16,529) the library
shields to Sapling even when asked for Orchard; the shield confirmation says which pool from the
preview's `own_pool`. Released as 0.3.0-beta before the activation, beside 0.2.2: files at
https://downloads.zecnero.org/wallet-v0.3.0-beta/. The README badge and download links still
name 0.2.2. The library rewrites a 0.2.x wallet file as format 2 on first open (0.2.x cannot
open it) after copying it to `testnet.wallet.v1.bak`; the README's Download section says so.

## 0.2.2 (NU1 release, October 5, 2026)

The shielded-only / NU1 GUI is 0.2.2, built on zecnero-wallet 0.2.2 (0.2.1 fails at NU1). The
Orchard GUI (ws-b/orchard-gui) is 0.3.0. Files: https://downloads.zecnero.org/wallet-v0.2.2/
(the README badge and download links name 0.2.2).

## Layout

- `ui/`: the design-bundle screens, ported to a strict CSP. Markup lives
  in `<template id="dc">`; `ui/js/dc.js` renders it. Inline styles are
  written `css="..."` and applied through CSSOM, so `style-src 'self'`
  holds with zero violations. No inline script, no remote anything.
  Fonts are the bundle's self-hosted woff2 files.
- `src-tauri/src/commands.rs`: the Tauri commands, each a thin library call.
- `src-tauri/src/onboarding.rs`: holds the new phrase (`Zeroizing`) until
  the 3-word check passes; hands the words to the page once only.
- `src-tauri/src/qr.rs`: receive QR from the `qrcode` crate, 4-module quiet zone.
- `src-tauri/src/settings.rs`: network, RPC port, cookie path (no secrets).

## Build (from WSL, no Tauri CLI needed)

    cd src-tauri
    cargo test --target x86_64-pc-windows-gnu            # runs the .exe via WSL interop
    cargo build --release --target x86_64-pc-windows-gnu --features custom-protocol

Output: `target/x86_64-pc-windows-gnu/release/zecnero-wallet-gui.exe`, which
needs `WebView2Loader.dll` from the same folder beside it. The NSIS
installer is not built yet: that needs `tauri-cli` and `makensis`.

`Cargo.toml` repeats the library's `[patch.crates-io] zcash_protocol`,
because Cargo ignores a dependency's patches. Check it with
`cargo tree --target x86_64-pc-windows-gnu -i zcash_protocol`, which must
show `zecnerod/vendor/zcash_protocol`.

## 0.2.1, rebuilt (2026-09-26)

The first 0.2.1 build was never uploaded; this rebuild replaces it. Library API v3.0.

**Blank grey window after Settings -> Back (root cause).** The reported screens ("Node
syncing", "Block 2,134, 100.0%") come from 0.2.0: that label and the percent were removed from
the code before the first 0.2.1 build, and the 0.2.0 zip had been downloaded and extracted
again that day. In 0.2.0, Back from Settings went to `index.html`, whose `app_state` was a plain
(sync) Tauri command. Tauri runs those on the main thread, and `app_state` locked the wallet
mutex, which `wallet_overview` held for a whole sync (minutes at 47 ms per RPC call). Reproduced
on the 0.2.0 source with only the test-folder overrides added, Testnet wallet scanning from
block 1: Back left `index.html` blank dark grey and Windows reported the process as not
responding from 2 s after Back until the sync ended. The packaged first 0.2.1 build did not
freeze in the same test (Back went straight to the wallet page), but every page still waited for
the wallet: "Connecting…", an empty receive address and a white QR box, History on
"Loading…", for 3.5 minutes.

Fix at the root: every command is `async` (none runs on the main thread); the wallet mutex is
only held for local work, and commands wait for it at most 20 s; a background worker does all
network I/O without holding it (rounds of at most 3 s of scanning), and pages read a snapshot.
Signing happens under the lock, broadcasting after it is released.

**Status line.** "Synced · block N", "Scanning your wallet · block X of N" (with the live
position), "Syncing · block X of N" when the public node's `/health` says it is behind (and its
`peer_best_height` is known) or the wallet has already seen blocks the node has not, "Syncing ·
block X" when an own node's tip races ahead (zecnerod reports no peer heights, so no target is
invented), "Waiting for peers", "Node offline", "Public node unreachable", "Public node busy",
"Wrong network". No percentages; `verificationprogress` is not used. Each state was produced on
a test instance and checked on screen: synced, scanning,
syncing of N, busy, unreachable, waiting for peers, node offline.

**Node settings.** Public node (default for a fresh install), my own node, custom URL, and one
paragraph on what a node you do not run can and cannot see. Old settings files keep their own
node; with a wallet open the page shows the node saved in the wallet.

**Tests.**
- 36 unit tests (`cargo test --target x86_64-pc-windows-gnu`), clippy clean. New: status line
  states, settings migration and defaults, reads never wait for a busy wallet, wallet waits are
  bounded.
- `tools/back_walk.mjs` on the release build, every path, `--pid` checking Windows
  responsiveness after each Back: `welcome` (all create/restore/seed/verify Back paths),
  `restore` (restores through a gateway and walks every tab -> Settings -> Back while the
  scan runs: "Scanning your wallet · block 141..162 of 2,206"), `tabs idle` ("Synced · block
  2,217"), `unlocked` on a funded Regtest wallet (send and shield previews, Cancel, Lock in 110
  ms). Every page rendered in 1-130 ms, Receive showed both addresses and QRs in 6-118 ms,
  History never showed "Loading", the window kept responding.
- Funded Regtest flows through the GUI (own node): shield 6.25 -> 6.24985 (fee 0.00015,
  preview 0.3 s, sign and broadcast 1.3 s), shielded send 0.5 to a transparent address (fee
  0.00015), balance 5.7497 exact, history "Sent to nmFj…LMND".
- Fresh-folder run of the packaged zip, no WSL, no local node, fresh data folders, public node
  https://node.zecnero.org: welcome after 0.9 s, wallet created 0.8 s (asks the node for its
  tip), "Synced · block 2,237 · Public node · 7 peers" 2.1 s after it opened, both addresses
  shown, a send attempt reaches "Not enough spendable funds" (the send gate opened). The faucet
  needs a Turnstile captcha per claim, so the receive-and-send-back part needs a person.

## 0.2.1 (2026-09-25)

- Window: 1280x800, resizable, min 960x640, same size before and after
  unlock (measured 1942x1256 physical at 150% both ways; 0.2.0 was also
  constant at 1942x1376, the "switch" was the 390x844 phone frame).
  Sign-in, onboarding, unlock, restore and settings are a centered card.
- Blank screen after Back: app_state (a sync command, main thread) waited
  for the wallet lock held by a sync; 9.3 s measured on 0.2.0. Fixed with
  an AtomicBool; explicit Back routes; webview history navigation off.
  `tools/back_walk.mjs` walks every Back/Cancel path over CDP.
- Crash/startup log: `%APPDATA%\zecnero-wallet\logs\gui.log` (1 MiB, one
  rotation). Send/shield/sweep stages and outcomes are logged (amounts,
  txid; addresses cut to 6 characters; no memo, key or seed).
- WebView2: registry decides "not installed" vs "installed but failed".
  A missing WebView2Loader.dll stops the exe before main (0xC0000135);
  it is a load-time import and windows-gnu cannot link the static loader.
- Sync indicator: tip + peers (library `is_synced`), never
  verificationprogress. Action errors are no longer wiped by the poll.
- Test-only overrides: ZECNERO_GUI_CONFIG_DIR, ZECNERO_GUI_WALLET_DIR,
  WEBVIEW2_USER_DATA_FOLDER.
- Tests: 26 unit (cargo test --target x86_64-pc-windows-gnu), clippy clean.
  Packaged exe smoke-tested from the extracted zip on Regtest
  (127.0.0.1:38732): back_walk all pass, shield, shielded and transparent
  sends mined, balances reconciled.

## Done (2026-09-24)

- Screens: welcome, create passphrase, seed (shown once), verify, unlock,
  restore, node settings, and the wallet (overview, send, confirm, sent,
  receive, history). There is no sample data; the design's fake seed,
  answers, QR and balances are gone.
- The "Testnet beta" label is on every screen (now "· Sapling, no Orchard yet").
- Settings: network (Testnet/Regtest), RPC port, cookie path (for example
  `\\wsl.localhost\Ubuntu-22.04\home\you\.cache\zebra\.cookie`), and a
  Regtest-only "node allows transparent coinbase spends" flag passed to the library.
- Send: the library previews it; the confirm screen shows amount, fee,
  total, change, input count and dust folded into the fee; the page only
  returns the preview id; a preview can be confirmed once.
- 15 unit tests (seed challenge, QR encode/decode round trip, settings,
  error text) pass as a Windows exe. cargo fmt and clippy are clean.

## Tested against Regtest on this PC (2026-09-24)

This used an isolated `zecnerod` (release build) in WSL on 127.0.0.1:28732
with cookie auth. The release exe ran on Windows and read the cookie over
`\\wsl.localhost`. It was driven over CDP (WebView2 remote debugging,
enabled for the test only):

- Settings saved. Create: after a reload the seed page refuses to show the
  phrase again. "Start over" deleted the unfinished wallet file. A short
  passphrase is refused. Wrong verify answers are rejected and get new
  positions; right answers open the wallet.
- 110 blocks mined locally (regtest `generate`). The overview showed the
  sync state, spendable, immature and shield-only amounts, and coinbase history.
- Rejected: an invalid address, and an amount over the balance
  ("Not enough spendable funds …").
- Sent 1.5 ZMR: fee 0.0001 (ZIP-317), change 4.7499, 1 input. The txid
  entered the node mempool and was mined; the balance reconciled to 74.9999.
- History, lock, a wrong passphrase (refused) and unlock all worked.
- The receive QR, read from the live app's SVG, decodes to the address on screen.
- Test wallet, settings and WebView profile were deleted afterwards.

## GUI parity (branch gui-parity, 2026-09-24)

Built against the library at `phase2` 8c3ab2f (API.md v2.2).

Every flow below was driven in the release exe over CDP against an isolated
Regtest zecnerod (127.0.0.1:38732/38733, ephemeral state in a scratch dir,
cookie auth, **Mainnet coinbase rule**: no unshielded coinbase spends). The
test build had its own identifier
(`TAURI_CONFIG='{"identifier":"org.zecnero.wallet.paritytest"}'`), so the
user's settings and WebView profile were never touched. 6.25 ZMR per block.
Note: ports 58637-58736 are reserved by Windows on this PC, so 5873x can't
be forwarded from WSL.

- **Sapling params download (fresh).** No params next to the exe, and no
  `%APPDATA%\ZcashParams` or `%APPDATA%\zecnero-wallet\params`. (The params
  paths are Windows known folders, so an APPDATA override has no effect;
  both were verified absent instead.) The first Shield downloaded
  sapling-spend (47,958,396 B) and sapling-output (3,592,860 B) over HTTPS,
  verified them and broadcast the transaction. The downloaded params were
  deleted afterwards. `ParamsDownload` has its own message ("Could not
  download the Sapling parameters … Nothing was sent."); this is unit-tested,
  not triggered live.
- **Balance split**: after restore, 31.25 total = 0 spendable + 12.5
  immature + 18.75 mature (shield before spending), 0 shielded.
- **Shield it**: 18.74975 shielded, fee 0.00025, 3 inputs.
- **Shielded send to transparent**: 3 ZMR to a zecnero-keygen address K,
  fee 0.00015, change 15.7496, 1 note.
- **Import key, only that key's coins** (`preview_sweep_from`/
  `preview_shield_from`). K held 12.5 mature coinbase + 3.0. The WIF field
  is empty right after the click. Sweep: 2.9999, fee 0.0001, 1 input, to
  the seed receive address; the node then showed K = 12.5 and the seed
  address = 2.9999. Shield this key's coins: 12.4998, fee 0.0002, 2
  inputs; K = 0 afterwards. The wallet's own 12.5 immature coinbase was
  untouched. Overview: 43.7493 = shielded 28.2494 (15.7496 + 12.4998) +
  transparent 15.4999 (2.9999 + 12.5 immature).
- **Sapling receive**: QR plus "New shielded address". Two QRs taken from
  the live SVG decode (rqrr) to the addresses shown. 1 ZMR with a memo to
  the new address: fee 0.0001, shielded 28.2494 -> 28.2493, so the
  address belongs to this wallet.
- **Rescan with progress** (`scan_progress`, polled every 500 ms while the
  rescan holds the wallet): "block 0 of 112 (0%)" … "block 109 of 111
  (98%)", then "Rescanned to block 112 …"; balances identical after an
  unlock plus a rescan.
- Also done (earlier run, same build line): restore with birthday
  ("12k", "0", "99999999999" refused without losing the typed phrase;
  birthday 1 restored exactly), memo to a transparent address refused,
  shielded send with memo received by another wallet, WalletInUse message
  for a second instance, and the debug coinbase checkbox (default off,
  reset on a network switch, passed on every unlock).
- 21 unit tests pass as a Windows exe; `cargo fmt` and
  `cargo clippy --all-targets -D warnings` are clean.

Not done / found:

1. Library quirk: after `new_sapling_address`, `sapling_address()` can
   return an older diversified address (it rounds `next_diversifier - 1`
   up to the next valid diversifier). No coin risk, since all of them belong
   to the wallet, but Receive can show an older address after "New
   shielded address" when the screen is reopened.
2. The ParamsDownload failure path is unit-tested only (not triggered live).
3. MAX is transparent-only and takes no memo; the page refuses the combination.

## Open risks / follow-ups

1. **Testnet coinbase.** Since API v2.0 mined coins are shield-only on
   every network by default; Testnet miners use Shield it (or the debug
   option). Resolved in the gui-parity branch.
2. **Secrets in the WebView.** The phrase is sent to the page once, as a
   JSON string, to be displayed. The passphrase and restore phrase are
   typed there. JS strings can't be zeroized; the page blanks fields and
   drops references, and there is no logging or storage. The Rust side
   uses `Zeroizing`. Spellcheck and autocomplete are off on secret fields.
3. **Interrupted setup.** If the app closes between create and verify,
   the next unlock re-reveals the phrase (library `reveal_seed`) and
   requires the check again. That shows it a second time; this is
   deliberate, so an unchecked backup never becomes usable.
4. **No installer or code signing yet.** The exe is unsigned, so SmartScreen will warn.
5. **WebView2 debugging.** Setting
   `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port` in the
   environment exposes the page to CDP. This is standard WebView2
   behaviour; it was used for testing and should be documented for users.
6. **Performance.** History takes about 8 s on a 111-block regtest
   chain, because the library syncs on each call. A loading state is
   shown; the cost lives in the library.
7. The library's `InvalidSeedPhrase` detail may quote a word; the GUI
   replaces it with generic text.
