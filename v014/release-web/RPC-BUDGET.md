# Browser RPC usage

These figures cover one active HTML tab. They describe the client code and offline tests, without telemetry or a production load test. See the [native budget](../zecnero-wallet-gui/docs/COMMUNITY-RPC.md) for installed apps.

## Node selection

Opening the standalone Viewer or its embedded copy in Web sends **zero RPC requests**. Select **Sync with my node** to use `http://127.0.0.1:8732/`, or **Use public node** to contact `https://rpc.zecnero.org/`. Pause to switch. Only the selected endpoint is retried. No previous public-node consent is inherited. A new page load requires a new choice. Previously verified public history can still be read offline when browser storage is available.

The Web wallet has an independent node picker on creation and in Settings. It defaults to the local endpoint for each session. It also accepts user-selected HTTPS endpoints and offers the same explicit public option. A wallet node choice never sends the user's URL or credentials to the viewer. Both transports omit cookies, reject redirects and require a browser-compatible RPC endpoint with CORS support. Loopback means the device running the browser. For an authenticated daemon, use an appropriately restricted local gateway or a native client. Keep daemon authentication enabled.

## Reading the social feed

The standalone and embedded viewers use the same [worker](history-worker.js). The worker remains active when switching tabs inside Web until paused or the page closes. With local sync selected the public server receives **zero** reader requests. When public sync is selected, the following counts assume one stable chain, working storage, accepted batches, no retries and no manual refreshes.

| Scenario | HTTP POSTs | JSON-RPC method calls |
| --- | ---: | ---: |
| First 25 blocks in a fast offline test | 6 | 28 |
| Cold scan at height 11,944, illustrative 9 anchor checks | 1,023 | 11,971 |
| Cold scan at height 100,000, illustrative 69 anchor checks | 8,541 | 100,207 |
| Poll with no change | 3 | 3 |
| Poll with one new block | 5 | 5 |
| Synced, unchanged for an hour | about 180 | about 180 |

At chain height `H`, a cold scan needs `H` raw `getblock` calls in `ceil(H / 12)` HTTP batches. Each anchor check adds three POSTs for the genesis hash, chain info and tip hash. Check once at startup, then recheck after roughly each minute of scanning. Public reads wait 500 ms between batches. The two illustrative large scans assume minimal latency and decoding time. Slower scans require more anchor checks. Download size depends on the blocks. Multiple tabs do their own work.

After catch-up, the public reader waits 60 seconds between polls. For `K > 0` new blocks, a poll adds a previous-tip check, `ceil(K / 12)` block batches and a hash check for each intermediate page. A reorg, a cache reset or interrupted storage can require additional requests. An endpoint rejecting JSON batches can cause one failed batch followed by individual reads on that same endpoint, paced at 250 ms on public sync. HTTP 429 pauses requests for 60 seconds. Other transient errors use exponential backoff up to 90 seconds. Browser CORS preflight OPTIONS traffic is additional.

## Separate wallet work

The [wallet worker](../web-wallet/worker.js) syncs on demand. It does not consume the reader's cache to authorize spending. After each unlock it rebuilds the order protection state starting at block 8,356. It uses up to 12 raw blocks per POST through the already scanned wallet height. It then requests one raw block per new wallet height and reuses those bytes for protection. A fresh scan checks the wallet hash every 25 blocks and at the end. A mainnet probe costs three calls.

For example, an existing wallet already at height 11,944 with an unchanged tip needs 3,589 protection reads on its first sync after unlock. With batching, that is 300 POSTs plus seven control POSTs. A repeat sync within that session needs eight control POSTs and no raw blocks. Initializing a new scan also requires a starting hash and tree state. A preview uses one probe. A successful broadcast uses two further probes and one submission. These wallet costs reach the public endpoint only if the user selects it.

Run `node --test release-web/history-worker.test.cjs web-wallet/rpc.test.cjs` from the source root to verify the small counts, node selection, retry isolation and chain checks offline.
