# Changelog

## v0.3.0-alpha.5 · Native test branch

- Added session consent for experimental Mainnet HPKE mail, a separate approval for each encrypted attachment transfer and Mainnet consent each time the private group dialog opens. Each device joins independently. Optional relay sync delivers encrypted group packets. See [privacy limits](PRIVACY.md#hpke).
- Added unified backup and recovery with read-only group archives, small encrypted attachments and verified activity discounts.
- Use [Mainnet pins](../MASQUERADE.md#mainnet-pins) only after independently verifying the same treasury address on every client. Reservations and payments require separate approval and spend real ZMR. Placement is a participating-client rule and can be hidden by readers. The [single-device treasury](../MASQUERADE.md#mainnet-2-of-3-treasury) has no built-in address. Compromise of that device may expose multiple shares. The service simulator and group creation are free.
- Added local, unverified level estimates to the service simulator. Group creation and simulated orders collect no real service fee. The [offline Orchard 2-of-3 test](../MASQUERADE.md#offline-orchard-2-of-3-experiment) uses temporary shares without production keys.

## v0.1.2 Community Alpha · historical notes

- Added compact previews and single-post expansion to feed, profile, search and bookmarks. Readers can fold long posts from either end. Collapsed galleries wait until the post opens before applying the image download setting.

- Added five public forum boards, an aggregate view, board-aware search, topics, ranking and post destinations. A signed first line keeps posts readable by older clients. Untagged posts appear in Frequency.
- Added [community rules](../COMMUNITY_RULES.md) in three interface languages with an on-device reading preference. Midnight reminds writers that their stories are public. Local reporting and blocking apply only to the reader's view.

- Added opt-in Zecnero public posts, replies, reactions, reposts, follows, unfollows, profiles and deletion markers via Orchard memos. Public operations require explicit fee review. Text has no IPFS dependency.
- Added a separate encrypted index, block history sync, transaction-root and signer validation, a wallet-core patch and offline integration tests.
- Added a live Community card for block height, node peer connections, pending work and sync progress. The Zecnero activity chart shows up to 12 recent blocks and preserves existing scan progress on upgrade.
- Added a separate Ed25519 social identity, encrypted versioned vault, Tauri commands and a self-hosted multi-relay protocol with history replay and deduplication.
- Added the public timeline, nested conversations, quotes, reactions, bookmarks, following, profile links, search, notifications, local filtering and ranking controls in English, Simplified Chinese and Korean.
- Added verified raw IPFS images, thumbnails, metadata removal, local caching and explicit public upload consent.
- Added an optional built-in Kubo node to `ZecMail-Forum.exe` on Windows x64. It starts only with consent and stops on lock or exit. External Kubo is still supported.
- Readers can choose **Help keep this image** to pin and publicly serve a post image and its thumbnail. Added isolated Windows tests with three Kubo repositories.
- Integrated shielded tip approval and transaction tracking through the existing wallet. Expanded history rows show the transaction ID locally.
- Kept ZMAIL1, wallet storage, contact and outbox formats intact. The community vault and public image cache are separate. Existing release downloads remain on the prior version.

## v0.1.0 Public Alpha

### Added

- ZecMail desktop branding and application icons.
- Orchard blockchain messaging.
- Signed messages and wallet-bound identities.
- Encrypted contacts and outgoing mail archive.
- Message composition and fee estimation.
- Inbox and sent-mail views.
- Transaction and network status monitoring.
- Integrated asset wallet.
- Apple Silicon APP and DMG packaging.

### Security

- Reduced sensitive diagnostic logging.
- Improved transaction persistence.
- Safer uncertain broadcast handling.
- Targeted dependency security updates.

### Experimental

- Independent HPKE encryption primitives.
- Version 2 mail identity infrastructure.

The experimental encryption components are not
active in the current messaging transport.

### Known Limitations

- No independent security audit.
- No Apple notarization.
- Apple Silicon is the initial release platform.
- Blockchain and network metadata remain observable.
- Mail aliases are local identifiers.
