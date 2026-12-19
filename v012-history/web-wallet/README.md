# ZecMail v0.1.2 · History 2 for browsers

Both HTML files are standalone. Use a current desktop Edge or Chromium browser with WebAssembly, secure random numbers, Web Crypto, DecompressionStream, workers and IndexedDB. Verify the release checksums and open the file locally. The HTML embeds executable code. Keep a separate test wallet and encrypted backup. Storage can disappear if you clear browser data, move the file or change profiles. Never type a recovery phrase into an unverified page.

## Build and test

Run the following from the source root with Node.js 22 or later. The packaged WebAssembly is already present. See [the Rust build instructions](../wasm-core/README.md) to regenerate it. No remote scripts, extension or native wallet service is required.

```sh
node wasm-api/tests/smoke.cjs wasm-core/pkg
node release-web/build.cjs - dist/ZecMail-0.1.2-History2-Viewer.html
node web-wallet/build.cjs dist/ZecMail-0.1.2-History2-Viewer.html dist/ZecMail-0.1.2-History2-Web.html
```

## Read public posts without a wallet

打开 Viewer.html 即可进入社区。使用 Web.html 时，选择「社区」或「进入社区阅读」。无需创建钱包、解锁或导入文件。点击「同意并同步」后，阅读器会连接 rpc.zecnero.org，从主网最新区块向前读到第 1 块。节点可以看到 IP 地址和查询高度。首次读取的数据量可能较大。进度条显示已经覆盖的区块范围，剩余块数降到零代表本次补读结束。

同步过程中可以阅读已载入的帖子。当前浏览器会缓存公开历史，并记住同步选择。点击「暂停并离线」会停止自动同步。使用同一浏览器再次打开文件可从缓存继续。如果连接失败，请检查网络和浏览器跨域限制，用新版 Edge 或 Chrome 打开后点「立即刷新」。无需关闭浏览器安全设置。存储不可用时，关闭页面后需要重新同步。

Open Viewer.html or choose **Community** on the Web.html landing screen. Choose **Agree & sync** to fetch public mainnet blocks directly from rpc.zecnero.org. The node sees your IP and block queries. The first download can be large. The reader checks block links, transaction roots and signed community events against the node’s chain tip. It depends on the node for chain selection and does not verify the entire consensus protocol.

The reader works backwards to block 1, showing available posts during the scan. It requests at most 12 blocks per batch and can fall back to single requests. The browser stores public history in a separate IndexedDB database. Subsequent visits resume automatically until you choose **Pause & go offline**. Storage eviction, a different browser or moving the HTML file may require downloading the history again.

The same reader runs in a sandbox in Web.html. A dedicated public worker has no wallet IPC. The history controls accept only start, pause and retry. The optional JSON importer reads local snapshots without verifying them, and automatically pauses public sync. The pixel studio works offline. The live reader shows public discussions only. Market charts and portraits still use imported public data. Posting, minting and marketplace settlement remain native features.

The browser regression test uses Playwright and an existing directory of local binary block fixtures.

```sh
node release-web/history.test.cjs /path/to/blocks dist/ZecMail-0.1.2-History2-Viewer.html dist/ZecMail-0.1.2-History2-Web.html
```

## Wallet boundaries

网页钱包每次解锁后，请先同步钱包。它从主网第 8356 块起核验 Z 身份历史，与钱包核对到同一区块后才允许转账、发信和重新广播。有效锁单对应的整笔 Orchard 收款将保留至锁单上链高度加 144 的区块结束。此后再次同步，仍未花费的部分恢复可用。钱包核验与论坛缓存和导入的快照无关。

网页无法获知其他设备上尚未上链的订单或本地保留。用同一助记词在其他设备下单时，请在原设备完成交易或等订单过期后再同步并使用网页钱包。阅读版只提供查阅功能，不处理订单或保留资金。

After each unlock, sync before sending ZMR, sending mail or rebroadcasting. The wallet independently replays mainnet Z identity actions from block 8356 to the current wallet tip. It reserves each matching Orchard note in full through the block at the hold height plus 144. A subsequent sync releases any remaining unspent notes. The wallet ignores forum caches and imported snapshots for this check.

This browser cannot see unmined orders or local reservations on another device. If you use the same recovery phrase elsewhere, complete the transaction on that device or wait for expiry before syncing and spending here. The viewer cannot place orders or protect wallet funds.

To test replay without network access, run `node web-wallet/protection.test.cjs PATH_TO_BLOCKS` with local mainnet binary blocks 8356 through 8575 named by height. The test opens only a disposable in-memory wallet.

Web.html is an experimental mainnet Orchard wallet. Signing and ZMAIL1 mail handling run in a dedicated local worker. The file contains the browser signing engine. It never requires installing the desktop app. The encrypted backup belongs to the browser version. Back up the recovery phrase independently and record the wallet birthday. Restoring an old wallet with a later birthday can hide earlier payments. For testing, create a fresh wallet instead of importing an active one.

Use a trusted HTTPS endpoint that permits CORS from local files. The endpoint sees the network address, heights queried and any signed transactions you explicitly broadcast. The browser checks the network, genesis, block linkage and transaction roots, and relies on the node for chain data. It does not independently validate consensus. Confirm the recipient, amount, fee and total. Mail is a real shielded transaction with a small amount per fragment plus a fee. If the broadcast result is uncertain, synchronize and inspect the pending transaction before trying again.

Offline tests used synthetic funds and locally saved public mainnet blocks. The test wallet sent no real-value payment or mail. This preview has not had an independent audit.
