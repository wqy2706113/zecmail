# Community RPC traffic per native installation

These are client-side estimates for one unlocked desktop or Android profile. The counting test uses synthetic blocks on loopback. The figures exclude browser wallets, proxies, IPFS, optional relays, user actions and server-side processing. No live load test or user telemetry is needed.

## Choosing the node

On Mainnet, a fresh v0.1.5 desktop profile starts the [bundled node](../../NODES-AND-IMAGES.md) on 127.0.0.1:38732. Fresh Android profiles start on Public. Wallet and Community share the selected endpoint. Existing selections survive updates. A missing local daemon or cookie leaves local mode offline. The client never falls back silently to Public.

On the welcome page, open **Node settings**. On Android, loopback is the phone itself. To use a node on another device, choose **Custom node URL** and enter its HTTPS endpoint. To use the shared endpoint, choose **Public node** and review the server and privacy notice. Select **Save and test** to apply the choice. Each network keeps its own selection.

With a local or separate private node, the app sends **zero Community RPC requests to the project gateway**. The following budget applies when a user chooses that gateway. Each additional device or new profile has its own encrypted scan cursor.

## Typical cost

| Scenario | HTTP requests | JSON-RPC method calls |
| --- | ---: | ---: |
| New profile at example height 11,944 | 1,995 | 13,690–15,928 |
| New profile at example height 100,000 | 16,671 | 114,589–133,336 |
| One new block after catch-up | 5 | 5 |
| 2–12 new blocks in one catch-up page | 5 | 6–16 |
| Visible Community page, unchanged tip, no pending community broadcasts | ~180/hour | ~180/hour |
| Other screens, caught up, unchanged tip | 0 additional feed requests | 0 |

Assumptions include accepted 12-block batches, no reorgs, a stable tip during initial history, no errors, and no forced refresh. One HTTP POST can contain many RPC calls. Every covered height still requires one raw block. Bandwidth depends on the sizes of those blocks. The example heights are inputs to the calculation.

## Calculation

For a fresh scan at height `H ≥ 1`, define `P = ceil(H / 12)` pages and `N = P − 1` historical pages. The newest page makes four control calls and one block request, totalling five HTTP POSTs. The controls are chain info, genesis hash, the hash before the page, and the end hash. After that the scanner works backward to block 1. Each historical page takes two POSTs, one for controls and one for raw blocks. A short final page still needs both.

* HTTP total is `5 + 2N`.
* A historical group starts with four controls including the last verified hash and the lower boundary. Up to three more pages reuse the tip and only need a new lower boundary. If `G` is the number of groups, the method total is `H + 4 + N + 3G`, with `ceil(N / 4) ≤ G ≤ N`. Events, latency and fallback to single reads can shorten groups.
* After catch-up, a poll checks chain info, genesis and the saved tip hash. With new blocks it also requests those raw blocks and the end hash. Each forward page of `b` blocks costs `4 + b` methods. If a block arrives mid-backfill, the initial control batch may also include a speculative lower hash.
* The encrypted cursor resumes after interruption. A reorg, index migration, erased profile or interrupted page can cause reads to repeat. History starts at block 1 regardless of the wallet birthday. A full local index pauses scanning.

## Pacing, fallbacks and retries

* The public reader schedules one request at a time, with at least 125 ms between dispatch slots. This budgets roughly eight HTTP starts per second during backfill per active reader, including unsupported batch probes. Network latency and verification lower throughput. A full history at 11,944 therefore needs at least about four minutes on that path. Private nodes retain up to three concurrent single reads.
* At steady state the public feed waits 60 seconds after successful foreground sync. The prior interval was 15 seconds, or ~720 HTTP/hour at a stable tip. Pending community broadcasts retain 15 seconds. Manual refresh, switching back to the page and publishing can wake it sooner.
* During Mainnet backfill one native reader continues while both sessions are unlocked and the app is running. Foreground progress checks join it. Empty progress checks and unread badge polls use local IPC. After catch-up a newer wallet tip can wake this reader for incremental work. Wallet sync uses its own requests as detailed below.
* A server rejecting batches can reduce width from 12 to 4 to 1. With accepted width 4 the successful HTTP count is `4 + N + ceil(H / 4)`, or 3,985 at 11,944. With single reads it is `H + 4P`, or 15,928. Add rejected requests separately. For example, an initial rejected 12-call array and a rejected 4-call array add two attempted POSTs containing 16 method entries. The reader can retry full width after 300 seconds. A rejection of a four-call control batch can go straight to single reads.
* HTTP 429, a gateway busy response and authentication failures stop the affected batch without splitting it. The feed disables the wallet transport's automatic retry loop. Consecutive transient scan failures initially wait 2 and 4 seconds. The background worker then backs off up to 60 seconds and the foreground timer up to 240 seconds. A successful prefix of a group can be committed before the interrupted page resumes. Retry cost depends on errors and run time. These estimates give no fixed upper bound during outages.

## Separate wallet traffic

The native wallet keeps syncing when Community is closed. A caught-up, ordinary seeded wallet waits 10 seconds after a round. With a stable tip, successful public server, up to 200 known addresses and up to 200 unused lookahead addresses, no pending sends, no new or recent transparent transactions and genesis already checked, a round makes about **six HTTP requests**. They comprise one `getblockchaininfo`, one `GET /health`, one `getblockhash` for reorg detection, two `getaddresstxids` and one `getaddressutxos`. That is about **2,160 HTTP requests/hour** including 360 health checks, or ~2,340 HTTP/hour combined with an idle visible public feed. Round duration reduces this rate. Initial wallet sync, newly received funds, pending transactions, address discovery, wake-ups and retries change the total. Watch-only wallets without transparent keys skip the three address calls.

## How to verify

Run from the GUI project with its Rust build dependencies and Playwright installed. These tests use synthetic data and require no wallet, private credentials or live RPC endpoint.

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin zecnero-wallet-gui community_request_budget
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin zecnero-wallet-gui public_reader_paces
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin zecnero-wallet-gui settings::tests
node tools/own-node.cjs
```

The loopback test counts 9 HTTP requests and 34–37 method calls through height 25, then 3 requests for the idle poll and 5 for height 26. It checks that every block is read once. The pacing test exercises rejected batches and serialized fallback. The UI test checks three languages, a mobile viewport, failed local connections, saved custom settings and explicit public selection.

Source links cover [node selection](../src-tauri/src/settings.rs), [the scanner](../src-tauri/src/community/chain.rs), [loopback tests](../src-tauri/src/community/chain/tests.rs), [background scheduling](../src-tauri/src/community/history.rs), [foreground timing](../ui/js/community.js), [the wallet worker](../src-tauri/src/worker.rs), [wallet sync](../../zecnero-wallet/src/sync.rs), [shielded scan](../../zecnero-wallet/src/sapling.rs) and [the RPC client](../../zecnero-wallet/src/rpc.rs).
