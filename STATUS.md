# zecnero-wallet-gui status

Tauri 2 desktop wallet, Windows first. Testnet beta: transparent and
Sapling; Orchard is not supported yet. Every key, address, amount, fee,
coin-selection, proving and signing operation is a call into
`zecnero-wallet` (../zecnero-wallet, branch `phase2`, API.md v2.1). This
crate holds no wallet logic.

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

Built against the library at `phase2` 4cff594 (API.md v2.1).

Done, each driven in the release exe over CDP against an isolated Regtest
zecnerod (127.0.0.1:38732/38733, ephemeral state in a scratch dir, cookie
auth), using a test build with its own identifier
(`TAURI_CONFIG='{"identifier":"org.zecnero.wallet.paritytest"}'`) so the
user's settings and WebView profile were never touched. 6.25 ZMR per block.

- **Import key and sweep** (Import key tab). `import_wif`, then
  `preview_sweep` to the wallet's own receive address; the confirm screen
  shows the imported address, destination, amount, fee and inputs from the
  preview; `confirm_send`. The WIF field is emptied before the IPC call
  (`takeField`); Rust wraps it in `Zeroizing`. The library has no per-key
  sweep, so the sweep moves **all** spendable funds to the seed address,
  and the screen says so. Tested (coinbase opt-in on): 12.5 wallet + 18.75
  on a zecnero-keygen key -> amount 31.24975, fee 0.00025, 5 inputs, no
  change; node showed key address 0 and wallet address 31.24975; overview
  43.74975 (31.24975 spendable + 12.5 immature). A bad key is refused
  ("Invalid key: not a Base58Check WIF key").
- **Restore with birthday** (optional field, digits and commas, 1..u32).
  Checked by a separate command before the phrase fields are read, so a bad
  height doesn't cost the typed phrase. "12k", "0" and "99999999999" refused
  with a message; birthday 1 restored to exactly 12.5 ZMR (two mature coinbase).
- **Rescan** (sidebar): `rescan(None)`, the button shows "Rescanning…" and
  is disabled while it runs, then a status line ("Rescanned to block 108: 0
  new addresses found, 2 unspent outputs."). The library reports no
  progress, so there is no percentage. Balances were identical after a
  rescan with Sapling notes present.
- **Balance split** as in the mockup: total; Shielded (Sapling) tile; a
  Transparent tile with spendable, coinbase immature, coinbase mature
  (shield before spending) and pending. Under the Mainnet rule: 31.25 total
  = 0 spendable + 12.5 immature + 18.75 mature shield-only.
- **Shield it**: `preview_shield`, confirm screen with destination Sapling
  address, amount, fee, inputs; `confirm_send`. 18.74975 shielded, fee
  0.00025, 3 inputs. After one block: shielded 18.74975, transparent 12.5,
  history tag SHIELDED.
- **Send from shielded / memo**: "Pay from" Transparent|Shielded and a memo
  field. 5 ZMR with memo to another wallet's Sapling address: fee 0.0001,
  change 13.74965, 1 note; the recipient's CLI showed +5 shielded with
  the memo. A memo to a transparent address is refused by the library.
  2 ZMR shielded -> transparent: fee 0.00015, change 11.7495; the node
  showed exactly +2.0 at the recipient; wallet 11.7495 shielded + 12.5 = 24.2495.
- **Receive** shows the Sapling address (`sapling_address`) under the
  transparent one, plus "Orchard (unified) addresses are not supported yet".
- **Orchard / badge**: "Testnet beta · Sapling, no Orchard yet" (Regtest
  wallets: "Regtest · …"); Orchard notice on the overview and Receive.
- **WalletInUse**: a second instance on the same wallet file shows "This
  wallet is open in another program …"; after locking the first, the
  second unlocked.
- **Coinbase opt-in** (API v2.0): now `allow_unshielded_coinbase`, a
  labelled "Debug, Testnet and Regtest only" checkbox, default off, reset
  on a network switch, passed on every unlock/create/restore/save. Old
  `regtestCoinbaseSpendable` settings still load (serde alias). There is
  no Mainnet in the GUI.
- 19 unit tests pass as a Windows exe; `cargo fmt` and
  `cargo clippy --all-targets -D warnings` are clean.

Not done / found:

1. **Library: Sapling params download is broken.** With no params on disk,
   shielding fails with `Node unreachable: downloading
   https://downloads.zecnero.org/sapling-spend.params: … no TLS backend is
   configured` (ureq without TLS; also misfiled as NodeUnreachable). Nothing
   is broadcast. The test passed after copying `sapling-{spend,output}.params`
   next to the exe (a documented lookup path). Until fixed, the release zip
   has to ship the params, or users need `~/.zcash-params`.
2. Sweep of an imported key covers all spendable funds (no per-key sweep in
   the API). Mined coins on an imported key under the Mainnet rule are not
   swept; they need Shield.
3. The Sapling receive screen shows the address as text; there is no QR
   or "new Sapling address" button yet (`new_sapling_address` exists).
4. MAX is transparent-only and takes no memo; the page refuses the combination.
5. Shielded-send and Shield confirms depend on Groth16 proving; the first
   one loads the params (≈50 MB) and takes a few seconds.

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
