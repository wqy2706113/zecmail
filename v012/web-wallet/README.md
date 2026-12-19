# ZecMail v0.1.2 for browsers

Both HTML files are standalone. Use a current desktop Edge or Chromium browser with WebAssembly, secure random numbers, Web Crypto, DecompressionStream, workers and IndexedDB. Verify the release checksums and open the file locally. The HTML embeds executable code. Keep a separate test wallet and encrypted backup. Storage can disappear if you clear browser data, move the file or change profiles. Never type a recovery phrase into an unverified page.

## Build and test

Run the following from the source root with Node.js 22 or later. The packaged WebAssembly is already present. See [the Rust build instructions](../wasm-core/README.md) to regenerate it. No remote scripts, extension or native wallet service is required.

```sh
node wasm-api/tests/smoke.cjs wasm-core/pkg
node release-web/build.cjs - dist/ZecMail-0.1.2-Viewer.html
node web-wallet/build.cjs dist/ZecMail-0.1.2-Viewer.html dist/ZecMail-0.1.2-Web.html
```

The viewer accepts a public snapshot. The dash starts it empty. It has no network access. The same viewer runs in a sandbox in Web.html. The pixel studio works offline. Posting, minting and marketplace settlement remain native features.

## Wallet boundaries

Web.html is an experimental mainnet Orchard wallet. Signing and ZMAIL1 mail handling run in a dedicated local worker. The file contains the browser signing engine. It never requires installing the desktop app. The encrypted backup belongs to the browser version. Back up the recovery phrase independently and record the wallet birthday. Restoring an old wallet with a later birthday can hide earlier payments. For testing, create a fresh wallet instead of importing an active one.

Use a trusted HTTPS endpoint that permits CORS from local files. The endpoint sees the network address, heights queried and any signed transactions you explicitly broadcast. The browser checks the network, genesis, block linkage and transaction roots, and relies on the node for chain data. It does not independently validate consensus. Confirm the recipient, amount, fee and total. Mail is a real shielded transaction with a small amount per fragment plus a fee. If the broadcast result is uncertain, synchronize and inspect the pending transaction before trying again.

Offline tests used synthetic funds and blocks. Edge performed a live read-only sync with a disposable wallet. No real-value payment or mail was sent for the release. This preview has not had an independent audit.
