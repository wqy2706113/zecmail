# zecnero-wallet-gui status

Tauri 2 desktop wallet, Windows first. Testnet beta, transparent only.
Every key, address, amount, fee, coin-selection and signing operation is a
call into `zecnero-wallet` (../zecnero-wallet, API.md v1 plus the v1.1
`set_regtest_coinbase_spendable`). This crate holds no wallet logic.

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
- The "Testnet beta · transparent only" label is on every screen.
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

## Open risks / follow-ups

1. **Testnet coinbase.** The library keeps coinbase shield-only outside
   Regtest, but zecnerod now allows unshielded coinbase spends on Testnet
   (`testnet.rs`, `should_allow_unshielded_coinbase_spends: true`).
   Testnet miners will see mined coins as "not spendable here" in this
   wallet. This is conservative, so no coins are lost, but it needs a
   decision with the library owner before tonight.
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
