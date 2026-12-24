# ZSOCIAL1 v1

This protocol carries signed **public** events. ZMAIL1 remains independent. The [Zecnero Orchard channel](CHAIN.md) and the HTTP relay share event validation rules and have separate local histories. See [social](../social/src/lib.rs), [the relay](../relay/src/lib.rs), [relay sync](../src-tauri/src/community/sync.rs) and [Orchard framing](../src-tauri/src/community/wire.rs). No payment receipt is included.

## Relay choice

| Option | Compatibility and operational cost |
| --- | --- |
| [Nostr NIP-01](https://github.com/nostr-protocol/nips/blob/master/01.md) | Its signed-event, multi-relay model fits the feed. Nostr uses secp256k1 Schnorr signatures and WebSocket wire messages. An Ed25519 event would need a signed wrapper and separate identity and deduplication rules. |
| [Matrix federation](https://spec.matrix.org/latest/server-server-api/) | Homeservers exchange room state, transactions, keys and backfill. A bridge would need to manage room membership and server trust, and map user events between two representations. |
| ZSOCIAL1 over HTTPS | Fixed Ed25519 signing domain, bounded pages, a small standalone relay and a shared Rust verifier. Requires deploying separate infrastructure. No built-in Nostr, Matrix or relay-to-relay interoperability. |
| ZSOCIAL1 on Zecnero | Reads the existing wallet node. Each publication needs an Orchard fee. History is public and block scanning consumes bandwidth. |

In relay mode, the client writes its own events to each configured relay and merges the verified union. Two users need an overlapping relay. Removing all endpoints stops future synchronization. The client does not ferry strangers' posts between relays. The alpha has no public bootstrap nodes, global discovery, delivery quorum or consistency proof.

## Encoding and signature

The JSON transport object contains `version, network, author, created, seq, kind, target, text, media, profile, id, signature`. Unknown fields fail closed. Event IDs, public keys and signatures are lowercase hex of 32, 32 and 64 bytes. The signing preimage is the following fixed-order JSON **array** encoded as compact UTF-8, without a BOM, trailing newline or whitespace outside strings.

```text
["ZSOCIAL1",1,network,author,created,seq,kind,target,text,mediaTuples,profileTupleOrNull]
```

Use JSON string escaping as implemented by `serde_json::to_vec`, literal non-ASCII characters, no Unicode normalization, no slash escaping and no floating-point values. A wire image object has named keys `cid,thumb,width,height`. Its tuple has those four values in that order. A profile object becomes `[name,bio,avatar,banner,mail,tip]`. All six are strings, empty when omitted by the user. The optional public card is itself a JSON **string**. Re-serializing that nested string changes the hash. Use empty strings for unused text and target, `[]` for no media and `null` for no profile.

Compute `id = hex(SHA-256(preimage))` and sign the 32 raw digest bytes using ordinary [Ed25519](https://www.rfc-editor.org/rfc/rfc8032). Verify the recomputed ID and the signature. The author must encode a canonical, non-small-order, torsion-free Edwards point. The relay checks structure, version, bounds, time, signature, event ID and sequence uniqueness. The client checks them again and also validates linked mail signatures and Orchard destinations against the selected network.

### Interoperability vector

The test seed is 32 repetitions of byte `0x0c`. Never use this public fixture for a real identity. An independent Node crypto implementation produced the same digest and signature as the Rust test.

```text
["ZSOCIAL1",1,"regtest","0b513ad9b4924015ca0902ed079044d3ac5dbec2306f06948c10da8eb6e39f2d",1700000000,1,"post","","#隐私\n한글",[],null]
id = f44e16776f24b95239a1660026eeb1efae105acedc1d0bbc95573269b7e8cafe
signature = dc12cff83da9568aae41cca11bec202911df5e8bf4914fec3584e840cd96fe136d603e38915135a3c815119c627b35c8e9aa901f6d912e0ebbdc77e1d9899e01
```

## Forum boards

A forum client writes the exact first line `#ZecMail/<slug>\n` into a top-level `post` text. The delimiter is a single LF byte. The five case-sensitive slugs are `frequency`, `deep-web`, `ghost-files`, `cypherpunk` and `midnight`. The aggregate view has no wire value. An image-only post keeps the LF and an empty caption. The client requires a caption or an image and suppresses empty cards containing only a recognized board header and whitespace.

For example, the JSON value `"#ZecMail/midnight\n今晚在听什么？"` includes both the board and the body in the 4,000 UTF-8 byte limit. Verify the entire original text before decoding any header. Compare every byte during fee review. The signed v1 object, payment framing, HTTP relay and storage formats stay unchanged. Legacy readers display the first line as text. A legacy root already starting with this exact reserved line is interpreted as tagged.

Readers strip only one recognized header for display, search, muted words and topic counts. Missing or unknown headers stay visible as written in Frequency. Replies and reposts inherit their root board, even across locally hidden parents. Missing or cyclic ancestry falls back to Frequency and is reevaluated as history arrives. Only `post` selects a board. A header in a reply or quote remains literal text.

All boards use the same public key, network and transport within a profile. Board selection is a local filter. It gives no access control, separate encryption or network anonymity.

## Event rules

| Kind | Target | Body and effect |
| --- | --- | --- |
| profile | empty | Full replacement profile. Names up to 96 UTF-8 bytes, bio up to 800, mail up to 4,096 and tip up to 1,024. Avatar and banner are raw image CIDs. |
| post | empty | Text or 1–9 images. |
| reply | parent event ID | Text or images. Replies can target replies. |
| reaction | content ID | One active like per author and target. |
| repost | content ID | Empty body for a plain repost. Text or images make a quote. |
| follow, unfollow | other public key | Most recent action determines the directed relationship. |
| delete | own event ID | A tombstone. Deleting an active reaction unlikes it. A tombstone signed by someone else has no effect. |

A signed body is limited to 16,384 bytes including the signature, with up to 4,000 UTF-8 text bytes. Control characters other than tabs and line endings and selected bidirectional overrides are rejected. [Public images](IPFS.md) use CIDv1 raw SHA-256, base32 lowercase. Other types and private attachments require a new version with an explicit media type, limits, encryption and consent rules. V1 never interprets a CID as a URL, HTML, arbitrary file or key.

Networks are `mainnet`, `testnet` and `regtest`. The network and version are signed. Use positive Unix seconds, at most 300 seconds ahead of the verifier, and a positive author sequence up to 2^53−1. Keep creation time nondecreasing and increment sequence for every local event. Historical events can arrive out of order. Duplicate IDs are idempotent. A different ID reusing a sequence is rejected after the first accepted one. Never run two writers using a copied seed. Conflicting histories can diverge across relays. There is no fork resolution or rollback detection in v1.

The client sorts by `(created,seq,id)` ascending for state projection. It checks tombstone ownership independently of arrival order. Count active reactions by author, resolve the final follow state per pair and do not reactivate earlier likes when unliking. Missing parents remain unavailable until fetched. The relay can store references before their targets arrive. No shared moderator or identity registry is implied.

## HTTP and recovery

- `POST /zsocial/v1/{network}/events` takes one JSON event with Content-Length. `201` returns the stored ID as plain ASCII. `409` returns an already stored ID. Only an exact matching ID advances the local acknowledgement count. `400/413/422` indicate invalid data, length or verification. `429` is throttling and `507` represents a full log.
- `GET /zsocial/v1/{network}/{cursor}` starts at zero and returns `{"cursor":next,"events":[...]}` in append order, at most 32 events. The next cursor must equal the requested offset plus returned count. An invalid offset beyond the log returns `416` and resets that origin's local cursors. An empty response is an empty page. A malformed page cannot advance a cursor. Individual invalid signatures are skipped and reported.
- Each origin has its own durable send and read offsets. A round attempts up to 16 sends and three pages per origin. Removing and re-adding a relay resets its offsets and resends all locally authored events. A lost acknowledgement is safe to retry. The UI polls while Community is visible, normally every 15 seconds with error backoff up to four minutes. The user can request a sync. No background service runs after exit.
- The client persists merged events and offsets together. Limits per network are 12,000 events and 32 MiB of event JSON. The local encrypted vault has a 48 MiB file limit. Storage rewrites and feed projections scale with accumulated history. A full log needs operator intervention. There is no silent eviction or automatic pruning.

## Ranking

Latest and Following use descending event order. Threads show direct and nested replies. Hot 24h and Hot 7d use rolling publication windows. For a post with age `h` hours, use `max(h,0)`. Exclude the post author from all interaction terms. Count distinct public keys once in each category and once in the union.

```text
score = (1 + 2 × union + likes + 2 × replies + 3 × reposts) / (2 + h)^1.35
```

Use newest-first to break ties. Optional recommendations multiply the seven-day score by 1.5 for followed authors. Follow suggestions count second-degree follows. Topic counts cover hashtag-bearing feed entries from the last seven days. The calculations are local to received, visible content. Payments have zero weight. Keys are cheap to generate, so uniqueness per key cannot prevent Sybil manipulation.
