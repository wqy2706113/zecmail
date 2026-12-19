# ZecMail browser core

This crate exposes a single `dispatch(json: &str) -> String` WebAssembly entry point. Load it in an isolated worker with the matching `wasm-bindgen` glue. The protocol file comes directly from the sibling GUI. Generate the dependency in `../wasm-core` with its preparation script first.

## Data boundary

Keep `save` and `unlock` inside the worker. A save string contains the seed phrase and scan state in plaintext. Only encrypted, authenticated records may leave the worker for storage. Never log dispatch input, output, seed phrases, note records or signed transaction bytes. The worker must show a recovery phrase for backup during creation. Terminate the worker to lock it.

This build handles Mainnet Orchard and signed ZMAIL1 messages. It reads blocks supplied by the caller. Network selection, genesis and tip checks, connection timeouts, durable storage and user approval belong to the browser host. Comparing hashes and transaction roots does not independently establish consensus. Use a trusted node.

## Commands

Send a JSON object with an `op` field. Successful calls return `{ok:true,result}` and failures return `{ok:false,error}`. Amounts are ZMR decimal strings. Heights are integers. Identity cards are signed JSON strings.

| Operation | Additional fields | Result |
|---|---|---|
| create | birthday | phrase and view |
| restore | phrase, birthday | view |
| unlock | data | view |
| save | | Sensitive state string, encrypt immediately |
| lock | | true |
| view | | Address, balances, scan cursor, pending, recent history, identity and inbox |
| identity | alias | Updated view |
| init | tree, hash | Cursor at birthday minus one |
| block | height, raw | Cursor after a verified parent and transaction-root check |
| rewind | | Prior checkpoint cursor or empty cursor |
| rescan | birthday | Reset scan, retain pending and identity |
| preview | to, amount, memo, tip | Quote with one-use id |
| mail_preview | to, subject, body, tip | Signed mail quote with amount, fees and fragment count |
| cancel | | true |
| confirm | id, approved, tip | Signed txid, raw and expiry |
| rebroadcast | txid, approved, tip | Reverified, previously signed txid, raw and expiry |

Use `tip = {chain:"main", blocks, hash}` from the latest node probe. Confirm requires an explicit boolean true and an unchanged scanned tip. Save encrypted state successfully before submitting raw bytes via `sendrawtransaction` once. A timeout may follow successful submission. Keep the pending record until confirmed or expired, and require fresh approval for rebroadcast.

Run `node tests/smoke.cjs ../wasm-core/pkg` for the network-free API check. To exercise real proofs, also pass the path to an offline generator built from `tests/native/fixture.rs` with the native wallet dependencies. Its widely known BIP-39 test vector and fabricated Orchard commitment must only be used offline.
