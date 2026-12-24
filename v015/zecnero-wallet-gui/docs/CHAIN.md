# Public ZSOCIAL1 over Zecnero Orchard

## Windows quick start

1. Close the older Community Alpha. Open the [current test build](MASQUERADE.md#profiles-and-display), unlock a disposable wallet and complete backup verification. The network name comes from that wallet. The Windows standalone test build uses its own profile and does not import earlier wallets automatically.
2. Open Community, unlock the separate social vault, and check the network. New communities start on-chain. Existing local or relay profiles can select **Set up Zecnero → Use Zecnero on-chain → Save**. New wallet profiles use a local node. Choose a custom HTTPS endpoint or opt into a public server in **Node settings**. Your wallet node must answer `getblockchaininfo`, `getblockhash` and raw `getblock` calls. Community does not start a node, contact a relay or use IPFS to read text. The operator of the wallet node can see your requests. The reader tries batches of up to 12 blocks and reduces the batch size on rejection. Public gateway reads run one request at a time. See [Community RPC traffic](COMMUNITY-RPC.md) for request counts, fallback behavior and timing.
3. Both clients must use this channel on the same Zecnero network. Open Community or click Sync. The first scan starts at the newest 12 blocks and works back to block 1. Existing installations continue beyond the previous window using the saved block hash. Posts appear as batches are verified. A Z Identity and an imported snapshot are unnecessary. The node must serve historical blocks. Text reads have no transaction fee. Block downloads use bandwidth. Mainnet history continues while the app is running and the wallet and community are unlocked, even when you switch to mail or minimize the window. Locking either session or disabling on-chain mode stops the reader. Reopening resumes at the last verified batch. System sleep or app suspension can interrupt downloads.
4. Publishing requires spendable Orchard notes. Review the exact content, network, targets, media CIDs, number of memos and fee. The amount transferred to channel receivers is zero. Every new public post, reply, like, unlike, repost, quote, follow, unfollow, profile update and deletion marker requires its own fee and confirmation. A longer event may cost more. Mainnet uses real ZMR. Use an isolated Regtest for development.
5. Pending means the event has yet to be seen in a scanned block. Only interact with a parent post after inclusion. If delivery is uncertain, check wallet history and wait for settlement or expiry. The wallet may retry the same authorized bytes. Do not publish a duplicate.
6. Turning off this mode restores the local or relay view. There is no automatic bridge. A user can independently copy any signed public event between transports. Bookmarks, blocks, filters and local reports remain private. Search, trends, feeds and notifications are derived from locally available events.

Images use [built-in IPFS or external Kubo](IPFS.md). Approving an upload makes the image public even if you cancel the chain preview. Only the image and thumbnail identifiers and dimensions go on-chain. Readers can enlarge an image and choose **Help keep this image → Save and share** to pin both blocks without a ZMR transaction. A fresh reader still needs a reachable provider after the sender goes offline.

## Wire format and safety

The pinned Zecnero consensus source, revision `e5301a84218ff293fc4a1b89056e58bb61963d7c` in `zebra-consensus/src/transaction/check.rs`, requires Orchard on Mainnet and disallows ordinary transparent payment outputs. Public text uses a dedicated incoming viewing key and zero-value Orchard outputs. No private wallet viewing material is needed. There is no known spending key for this channel. **Never transfer funds to its addresses.**

Compute SHA-512 over UTF-8 `Zecnero/ZSOCIAL1/Orchard/incoming/{network}`, using a lowercase network name. Mask byte 63 with `0x3f` and parse the resulting 64 bytes with Orchard IncomingViewingKey::from_bytes. Use address_at(i) as an Orchard-only unified receiver for part i. The public key is a protocol constant. It carries no authority over wallet notes. Each event remains authenticated with its author's Ed25519 key, using the normal [ZSOCIAL1 hash and signature](ZSOCIAL1.md).

The transport payload is compact UTF-8 JSON in this order.

```text
[version,network,author,created,seq,kind,target,text,media,profile,id,signature]
```

Media objects use keys `cid,thumb,width,height` in order. The profile is null or an ordered object with keys `name,bio,avatar,banner,mail,tip`. Split greedily at UTF-8 character boundaries into bodies of up to 497 bytes. Prepend the ASCII header `ZSOCIAL1:00:01:` with two decimal digits for zero-based index and two for total count. Use one transaction per event, at most 40 frames, one zero-valued Orchard output per frame, zero-fill memos to 512 bytes. The shared event verifier enforces its own 16 KiB wire limit and per-field limits. Transactions randomize output order. The reader groups only within one transaction, checks the note recipient, value and commitment, rejects missing or duplicate parts, re-encodes the payload, verifies profile links, network, ID and signature and uses block time plus a 300-second skew allowance on Mainnet and Testnet. Regtest uses the local clock with that same allowance because generated blocks may be dated near genesis.

The index is a separate `community-v1/<network>.chain` file with a random 24-byte nonce, XChaCha20-Poly1305 ciphertext and associated data `ZSOCIAL1/index/v1/{network}/{socialPublicKey}`. The key is the social vault's Argon2id-derived key. It includes no spending key. Back up both encrypted files together. The client deduplicates events by signed author and sequence. For a collision it keeps the earliest block, then the smaller ID. The original HTTP log and relay cursors are never used as the chain outbox.

## Limits

- The client checks network identifiers, block links and transaction Merkle roots. It trusts its configured RPC node for the canonical chain and consensus. A visible event has at least one inclusion and can be reorganized. A changed saved tip triggers reindexing. A lagging node pauses the scan. Sync details show the verified range. Older posts, profiles and parents can be missing until that range reaches block 1. A full index pauses the scan and reports incomplete coverage.
- Anyone can derive the incoming viewing key. Publishing reveals the event, its transaction, links between actions, timing and any optional public identity links. Readers can copy the full history indefinitely. Deletion markers only change cooperating clients' displays. There is no built-in traffic anonymity or forward secrecy for public records. A fee and deduplication cannot prevent coordinated abuse.
- The wallet patch is required for source builds. The ordinary send path still rejects below-dust payments. Review the [build steps](COMMUNITY.md) and [test status](../STATUS.md). This is an unsigned and unaudited alpha.

## Reproduce the isolated tests

Run these commands from the GUI checkout in a private temporary Windows test environment with the build variables from [Community](COMMUNITY.md). Use new output paths each time. The first stage creates synthetic multilingual memo payments. The second stage signs against a fabricated Regtest note. The last stage reads a synthetic single-transaction block via loopback RPC into two independent vaults.

```powershell
$env:ZSOCIAL_TEST_PAYMENTS = Join-Path $env:TEMP ([guid]::NewGuid().ToString() + '.json')
$env:ZSOCIAL_TEST_TX = Join-Path $env:TEMP ([guid]::NewGuid().ToString() + '.hex')
cargo test --locked --manifest-path src-tauri/Cargo.toml --features standalone-alpha social_fixture_create -- --ignored
cargo test --locked --release --manifest-path ../zecnero-wallet/Cargo.toml --lib social_fixture_offline -- --ignored
cargo test --locked --manifest-path src-tauri/Cargo.toml --features standalone-alpha social_fixture_read -- --ignored
```

The ignored `inspect_public_blocks` test accepts `ZSOCIAL_READ_ONLY_NODE` for a custom Mainnet RPC. It only reads public data and tests three rounds of synchronization. Optionally set `ZSOCIAL_EXPECT_TEXT` to compare a known public post locally. It does not print the URL, text or transaction identifiers.

The optional `community_regtest_round_trip` test requires a separate disposable zecnerod on loopback port 29631 with a Regtest genesis, NU6, NU6.2 and NU6.3 active at height 1, no external peers, no prior funds and a private RPC cookie. Set `ZSOCIAL_REGTEST_COOKIE` to the temporary cookie path. The test creates new wallets, generates local blocks and spends test rewards. Run only on a node dedicated to this test.

```powershell
cargo test --locked --release --manifest-path src-tauri/Cargo.toml --features standalone-alpha community_regtest_round_trip -- --ignored
```
