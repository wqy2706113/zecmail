# The Masquerade Update · v0.3.0-alpha.10

**Android ARM64 and desktop test branch.** Use disposable test profiles and independent passwords. This branch has no release job. It includes the ZecMail changes on top of the [upstream Zecnero wallet v0.4.4](https://gitlab.com/zecnero/zecnero-wallet/-/tree/wallet-v0.4.4) (commit `9e0d632628e907a64decc1f72cc315ab920e652b`). Check upstream releases at [Zecnero wallets](https://zecnero.org/wallets). This fork retains its own wallet extensions and desktop front end. No official upstream endorsement is implied.

## Native clients

These settings apply to the desktop and Android clients. Use Testnet or Regtest with disposable wallets. The Mainnet features below are experimental and have not undergone independent security review. Do not use real secrets, funds or sensitive messages for tests.

| Feature | Mainnet approval | What leaves the device |
| --- | --- | --- |
| HPKE mail | Off by default. Enable in Mail privacy for the current unlocked wallet session. Disabling or locking the wallet ends consent. | Sending still requires a transaction preview and confirmation. Encrypted memos can persist on-chain and cost real ZMR. |
| [Private attachments](Markdown.md#private-attachments) | Approve each attachment and each open. Use **Small encrypted file** for text up to 1,536 bytes or a static thumbnail. | Embedded files increase the message size and may increase mail fees. Optional IPFS transfers expose size, timing and network addresses. |
| [Mainnet pins](#mainnet-pins) | Check the fixed treasury address. Review the reservation and payment separately. | On-chain orders permanently link your community identity, post, amounts and receiving addresses. Successful transactions spend real ZMR. |

These permissions are independent. Enabling one does not authorize the others. Public posts and public images remain readable by anyone. Ordinary Mainnet transactions, including mail and public on-chain posts, still incur network fees.

## Profiles and display

Use a fresh test profile. The Windows standalone profile is now `%LOCALAPPDATA%\ZecMail-Masquerade-Alpha5`. Linux and macOS use `app.zecmail.masquerade.desktop`. Windows does not copy an older profile. Other platforms retain the alpha.2 application identifiers. Keep your existing app and backups.

- Mail and community use a shared Markdown display switch and a separate, short-lived parser worker. Unsupported or unusually complex formatting falls back to readable text. Signed message bytes and fee calculation are unchanged.
- The link dialog displays the full destination, warns about lookalike names and allows copying after review. Address and contact QR codes include verification reminders. See [Markdown](Markdown.md) for limitations and tests.

## Test coverage

- The new wallet-to-wallet Regtest case sends a signed HPKE message to an offline recipient and verifies cancellation, duplicate confirmation, inbox filtering and locked mail. A Windows test build with `bundled-kubo` additionally runs two loopback-only IPFS nodes, pins encrypted text, delivers its reference inside the message and checks explicit consent to fetch the attachment. An offline test checks both directions for text and PNG with a local HTTP fixture.

The opt-in `hpke_mail_regtest_round_trip` test requires a fresh, isolated Zecnero Regtest node at height zero with the Orchard upgrade from block 1, RPC on 127.0.0.1 port 29631 and `ZSOCIAL_REGTEST_COOKIE` pointing to that test node's cookie file. It verifies the genesis block, uses disposable wallets, and mines test blocks. The ordinary CI jobs do not run this live-node case. Never provide production data to the test harness.

## Android ARM64

The [Android build and test instructions](../../release-android/README.zh-CN.md) cover the separate **ZecMail Masquerade TEST** package, version 0.3.0-alpha.10 (versionCode 30010). The package uses the same frontend, wallet and protocol modules as desktop. It has a separate data directory. It never imports the old app’s wallet automatically. Do not uninstall the old app to run this test.

Use a disposable wallet. On Android, use the system document picker to save a [backup](#backup-and-device-migration) outside the app directory. Cancellation or a failed write can leave an empty file. Keep a verified copy off the device. Uninstalling deletes app-private files, and a public identity card cannot recover private keys. Android supports small embedded attachments directly. The optional IPFS mode requires a separately accessible Kubo API.

CI builds the ARM64 APK, uses a temporary signing certificate, checks package metadata, native code, exported component markers and shared interface files, and discards the APK. The headless touch smoke test uses synthetic inputs. Verify the operating system picker, actual WebView, keyboard, backgrounding, lock and restore on physical phones before distributing a mobile release.

## Backup and device migration

**Z Identity → My identity → Community account & devices** shows the public key that owns your on-chain avatars. Compare the full key and network on both devices. Each independently created community account has its own key, even if the wallet phrase and passwords match. Different keys remain separate. Never delete an existing account to resolve a mismatch.

For a move, use **Open complete backup** on the source device. On the destination, select **Restore complete backup** before creating a wallet or community account. Check both public keys after restoring, then let Community finish loading its history. A backup captures private time up to the point it was created. The app can also recover the highest signed level you published under that same key. It uses the larger value to avoid double counting. Unpublished progress stays local until the next backup. Publishing minutes is optional, public and requires manual approval of a fee. No device automatically publishes a level or pays a fee. The displayed level cannot authorize a discount.

In **Keys & backup**, choose the archive that fits your test. Both encrypted formats use the `.zmb` extension. The size limit is 64 MiB.

| Export | Contents | Import |
| --- | --- | --- |
| Encrypted backup (v1) | Wallet, imported keys and supported local mail files, including contacts, outbox, blocklist and the separate encrypted HPKE vault if present | Restore encrypted backup |
| Complete backup (v2) | Everything in v1 plus the community identity, local community data and read-only group transcripts | Restore complete backup |

1. For v2, use a spending wallet with an existing community identity. Enter the original wallet and community passwords, plus the independent mail password if an HPKE vault exists. Store the archive and passwords separately. A recovery phrase alone cannot restore imported private keys, the HPKE vault or community identity. Keep treasury shares and their passwords separately.
2. On a fresh profile, select the same network and the matching restore option. Verify the archive source. Existing wallet and mail files are protected from replacement. A complete restore also requires an empty community destination. A native `.wallet` file can restore the wallet alone via **Restore encrypted backup**.
3. Keep the old installation offline. Verify the wallet addresses, mail identity and community identity on the new device before retiring the old one. Migration does not revoke the old keys. Check node settings, configure trusted relays and media endpoints, and verify the treasury address again. The backup excludes external IPFS files. Let the wallet and community finish syncing before spending.
4. **Read-only group history** shows text restored from older backups. This version has no active group messaging interface. Active MLS keys, send state and delivery queues remain on the source device.

## Shared walkthrough

1. Choose Testnet or Regtest before creating an empty wallet. New wallets normally query the chain tip. When offline, explicitly check the block 1 option for a full scan after reconnection. Seed restoration and community history have separate scans.
2. In wallet tools, verify the passphrase before revealing secrets. A public address can receive payments. A viewing key has no spending authority. An incoming viewing key sees deposits only and cannot determine a balance. Test [backup and device migration](#backup-and-device-migration) in a fresh profile.
3. Open a signed message, block its sender, check the inbox and edit the encrypted local list in settings. Synchronize before unblocking if you want to keep the intervening mail hidden. This is a local display rule. It does not notify senders, stop on-chain transactions, or hide the sender on a different device.
4. For [HPKE mail](MAIL-PRIVACY.zh-CN.md), use compatible clients, set up communication keys, exchange signed cards and compare full fingerprints over an independent authenticated channel. Select **Require HPKE** and check the preview before sending. A verified HPKE contact cannot silently fall back to legacy delivery. Contacts without verified cards can still receive ordinary signed Orchard mail when HPKE is optional. Protect the separate mail vault and password. A recovery phrase alone cannot recreate the mail key. A leaked long-term key can expose earlier messages. One-time prekeys are test-only. This release has no Double Ratchet or forward secrecy for mail.
5. Try the [Markdown modes](Markdown.md) on messages, posts and replies. The wallet preview includes signed framing. External links require user action. Small attachments travel inside encrypted HPKE letters. Larger files can use Kubo after configuration. IPFS gateways can observe requests. Keep secrets out of public posts and images.

## Mainnet Z Identity listings

The seller signs the six-confirmation policy when publishing a new atomic listing or explicitly upgrading a display-only listing. Existing atomic listings and holds retain their 21-confirmation policy. To change an eligible open listing, cancel it, wait for cancellation to be confirmed and publish a new listing. A buyer cannot change an offer's confirmation policy. The payment deadline remains 144 blocks after inclusion of the winning hold.

For both pins and identities the inclusion block counts as confirmation one. A new hold included at H becomes eligible for review at tip H + 5. An accepted payment must be mined at H + 6 or later. Always review the order and approve payment manually. Fewer confirmations leave more exposure to a chain reorganization. Use alpha.9 or a compatible build for all participants. Older clients may miss the new listings, transfers or pins.

## Mainnet pins

On your own original post, open **••• → Paid pin · Mainnet**. This selects that exact post in **Community → Mainnet pins**. Opening the menu does not spend funds. The reservation and payment previews use the actual Mainnet PIN1 order book. Verify the full Orchard-only Mainnet treasury address independently on each device. The address determines which market you see. An address alone cannot prove that two of three people control the treasury. Native mainnet clients use only the address compiled from `src-tauri/src/community/official_treasury.txt`. Local profile settings and imported backups cannot override it. Existing reservations to other addresses are not converted. Their pending funds remain protected until normal expiry. Only the pin service fee goes to this address. Bid compensation goes to the displaced author.

| Service fee in ZMR | Standard | Human Body · L7 | Solar System · L10 |
|---|---:|---:|---:|
| Global pin for six hours | 2 | 1.8 | 1.6 |
| Single-board pin for six hours | 0.2 | 0.18 | 0.16 |

The service level counts distinct UTC hours containing a confirmed on-chain post or eligible reply from the community account. Multiple contributions in one UTC hour count once. The calculation uses a checkpoint with 21 confirmations. The account must own a Z Identity there to qualify for a discount. L7 covers 96–167 hours and L10 covers 480–799 hours. All other levels pay the standard fee. The existing online level remains separate. Discounts leave network fees and compensation unchanged.

1. Wait for complete community history, matching wallet height and one confirmation on your own visible post. Choose a global or board seat. Each area has five seats. If the wallet has only one usable Orchard note, review a separate transfer of 0.001 ZMR to yourself. Check the destination and network fee, approve it and wait for confirmation.
2. Check the reservation terms. **Only the network fee is spent at this step.** The wallet protects a funding note. Orders compete by inclusion height and then event ID. Even a losing reservation costs its network fee. A pending or losing reservation can keep a note unavailable until expiry.
3. Once a winning reservation reaches **6 confirmations** (21 for a legacy reservation), open **Community → Mainnet pins → My reservations**, select **Refresh**, then **Review payment**. A reservation mined at height H has a payment deadline of H + 144. A new review needs at least five blocks remaining. The payment must be mined by the deadline. Check the recipient addresses, amounts, compensation, network fee and expiry before approving. There is no automatic payment. If the result is uncertain, check wallet history before taking any further action.

When an area is full, an eligible bid can replace another author's seat with at least five minutes remaining. The displaced author receives their original service fee in full. This compensation is fixed at reservation even if the old seat expires before payment. The approved payment includes the service and compensation outputs in the same transaction. A successful bid protects the new seat for its six-hour term.

Clients replay verified payments and use chain time to derive occupancy. Only compatible clients using the same treasury participate. Consensus cannot force a reader to display a post, guarantee a view or prevent reorganization. Readers can hide promotions in settings. Local filters still apply.

## Mainnet 2-of-3 treasury

Only a separate administrator build with the `treasury-admin` feature exposes **Community → 2-of-3 treasury** on Mainnet. The mainnet recipient is independent of the administrative wallet you restore. A Windows-only, offline backup tool is built separately with `treasury-offline`. Never put local shares, recovery passwords or DPAPI data into a software build or a release archive. The [Chinese guide](TREASURY.zh-CN.md) covers independent passwords, encrypted share export and recovery. Keep all three backups apart and protect each password separately. Verify that two different pairs recover the same complete address before any deposit. Wallet seeds and ordinary wallet backups cannot recover this treasury.

Withdrawal review uses a deposit transaction ID, its block height, two matching shares with passwords and an Orchard-only destination. The incoming note needs at least 21 confirmations. A review queries historical blocks, then displays the full spend of that one note, the fee, net amount and expiry height. A new chain tip or three minutes invalidates the review. Only explicit confirmation triggers both signatures and broadcast. If submission is uncertain, check the transaction ID before retrying.

**This experimental implementation handles both authorizations on one device.** Compromise of the device can expose both shares. It has no independent security audit. Run `node tools/treasury-ui.cjs` for simulated three-language UI checks with no real transactions.

## Offline Orchard 2-of-3 experiment

The [Rust integration test](../src-tauri/tests/orchard_treasury.rs) runs three simulated participants in one process with temporary key shares and synthetic Orchard notes. It exercises two-party authorization, proof generation and binding signatures entirely offline. It has no production keys, funded account or network connection. Never supply real keys to this test or send funds to a test address. A single process cannot demonstrate independent custody, recovery across devices or safe production settlement.

The fixture uses the wallet's Zecnero v5 transaction format and the repository's patched consensus parameters. It decrypts a synthetic incoming output, builds a one-leaf test tree, and verifies all three signer pairs against Orchard's randomized spend key. It rejects a lone share, a repeated share, a changed expiry and a different action. One pair also completes a proof, binding signature, transaction serialization and change scan. The incoming output has no on-chain funding.

This is a library interoperability test. It uses the RedPallas DKG and the FROST compatibility signing API with the randomizer generated by the local Orchard builder. The compatibility call is deprecated upstream. Never pass a coordinator-controlled randomizer to this harness. Before any live implementation, review the signing protocol, independent device enrollment and custody, authenticated channels, nonce handling, operator approval of each output and fee, backups and recovery. See [ZIP 312](https://github.com/zcash/zips/blob/main/zips/zip-0312.rst) for the underlying threshold-signing design.

## Test commands

From the `v030` directory with the platform's Tauri build dependencies installed, run

```sh
cargo test --release --locked --manifest-path zecnero-wallet/Cargo.toml --lib -- --test-threads=2
cargo test --release --locked --manifest-path zecnero-wallet-gui/src-tauri/Cargo.toml --features standalone-alpha --bin zecnero-wallet-gui -- --test-threads=2
cargo test --release --locked --manifest-path zecnero-wallet-gui/src-tauri/Cargo.toml --features standalone-alpha --test orchard_treasury
cd zecnero-wallet-gui
node --test tools/community-*.test.cjs tools/z-*.test.cjs
node tools/mail-privacy.cjs
node tools/hpke-mainnet.cjs
node tools/promotions-ui.cjs
```

From the GUI directory, run `node tools/masquerade-mobile.cjs` and `node tools/vault.cjs` for the touch and backup scenarios. Browser tests require Playwright and a compatible browser. They use a mock IPC bridge. Native unit tests exercise real cryptographic code with synthetic data. Ignored live-node or hardware tests are outside this matrix. CI runs the desktop tests on Windows x64, Linux x64 and macOS ARM64 and cross-checks compilation for Intel macOS. This does not certify installers, mobile clients, the Web wallet, mainnet transfers, security or device interoperability.
