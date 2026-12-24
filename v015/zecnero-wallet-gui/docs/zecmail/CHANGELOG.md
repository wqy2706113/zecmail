# Changelog

## v0.3.0-alpha.10 · Community feedback

- Keep the current transaction in view during Wallet Overview and History refreshes. Discard late results from older requests.
- Show the correct balance heading for spending and incoming-only wallets. On shielded-only networks, open Send with shielded funds selected. Manual source selection still works. MAX requires transparent funds and no memo.
- Follow the corresponding transaction in Sent, including confirmation changes and expiry. Clear the status when leaving Sent. Keep warnings when a broadcast outcome is unclear.
- Display each ZMR amount once and use real line breaks in the contact card preview.
- Make complete backup and restore easier to find. Compare the community public key on each device in My identity. After a full replay the online clock uses the higher of local time and the same account’s signed published minutes. Nothing is published automatically.

## v0.3.0-alpha.9 · Apple Silicon user test

- Review a pin reservation after the first confirmation of your post. New pin reservations and new signed Z Identity listings allow manual payment after six confirmations on the winning hold. Legacy orders keep their original requirements. Discount checkpoints and treasury withdrawal policy are unchanged.
- Community shows up to 99 unread posts and replies in the wallet, inbox and forum. Clicking Community clears the displayed count. Initial sync and history backfill do not generate unread alerts.
- The community scanner rechecks the portion of older indexes that could contain the new orders. Let the wallet and community finish syncing before reviewing a transaction. All participants need a compatible client.

## v0.3.0-alpha.8 · Apple Silicon user test

- Community retries a temporary node read failure after 2 and 4 seconds while keeping the last verified scan position. The third consecutive failure shows a specific error. Wallet connectivity, authentication and block validation remain independent.
- Applies to both background history and new blocks. No changes to payments, signing or broadcasts.

## v0.3.0-alpha.7 · Apple Silicon user test

- Community backfills mainnet history in the native app while both the wallet and community are unlocked. Switching pages or minimizing the window no longer pauses the scan. The reader reuses connections, adjusts batch size to the node and checks contiguous history through block 1.
- The post menu opens [Mainnet pins](../MASQUERADE.md#mainnet-pins) for the selected original post. A reservation and a payment each need separate approval. They spend real ZMR. The client waits for 21 confirmations on the post and then 21 on the reservation. Eligible clients can hide paid placements.
- Removed the service simulator and private group controls. Existing local encrypted archives remain recoverable. No migration is required for the alpha.6 desktop profile.
- HPKE mail now explains the sender and recipient steps, including verification of the signed message. Contact checks and payment confirmation remain separate.
- Built on [Zecnero Wallet 0.4.4](https://gitlab.com/zecnero/zecnero-wallet/-/tags/wallet-v0.4.4) with ZecMail extensions.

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
