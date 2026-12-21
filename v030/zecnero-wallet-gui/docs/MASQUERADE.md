# The Masquerade Update · v0.3.0-alpha.4

**Android ARM64 and desktop test branch.** Use disposable test profiles and independent passwords. This branch has no release job. It includes the ZecMail changes on top of the [upstream Zecnero wallet v0.4.4](https://gitlab.com/zecnero/zecnero-wallet/-/tree/wallet-v0.4.4) (commit `9e0d632628e907a64decc1f72cc315ab920e652b`). Check upstream releases at [Zecnero wallets](https://zecnero.org/wallets). This fork retains its own wallet extensions and desktop front end. No official upstream endorsement is implied.

## Native alpha.4

These settings apply to the desktop and Android clients. Use Testnet or Regtest with disposable wallets. The Mainnet features below are experimental and have not undergone independent security review. Do not use real secrets, funds or sensitive messages for tests.

| Feature | Mainnet approval | What leaves the device |
| --- | --- | --- |
| HPKE mail | Off by default. Enable in Mail privacy for the current unlocked wallet session. Disabling or locking the wallet ends consent. | Sending still requires a transaction preview and confirmation. Encrypted memos can persist on-chain and cost real ZMR. |
| [Private attachments](Markdown.md#private-attachments) | Review and approve each upload and each fetch separately. | IPFS receives encrypted data or a CID request. Peers can observe size, timing and network addresses. |
| [Private groups](#private-groups) | Approve each time you open the dialog. Closing it ends consent. | You copy and deliver `ZMC1` packets manually. The group does not post them to the chain or a relay. |

These permissions are independent. Enabling one does not authorize the others. Public posts and public images remain readable by anyone. Creating a group and using the service simulator cost **0 real ZMR**. Ordinary Mainnet transactions, including mail and public on-chain posts, still incur network fees.

## Profiles and display

Use a fresh test profile. The Windows standalone profile is now `%LOCALAPPDATA%\ZecMail-Masquerade-Alpha4`. Linux and macOS use `app.zecmail.masquerade.desktop`. Windows does not copy an older profile. Other platforms retain the alpha.2 application identifiers. Keep your existing app and backups.

- Mail and community use a shared Markdown display switch and a separate, short-lived parser worker. Unsupported or unusually complex formatting falls back to readable text. Signed message bytes and fee calculation are unchanged.
- The link dialog displays the full destination, warns about lookalike names and allows copying after review. Address and contact QR codes include verification reminders. See [Markdown](Markdown.md) for limitations and tests.

## Changes carried forward from alpha.2

- Groups track the context and expiry of their last delivery. Cancelling one invitation must preserve an unrelated group's pending delivery. A group owner rejects already consumed or concurrently assigned joining cards. The new checks also cover restart, damaged updates, removal and rejoining.
- The service simulator checks the account and level before issuing signed test orders. Replay tracking is scoped to the actor. The test clock, seat limits, discount, compensation and reorganization tests cover competing orders across boards and the five-minute boundary. This feature still uses test funds and test levels only.
- The new wallet-to-wallet Regtest case sends a signed HPKE message to an offline recipient and verifies cancellation, duplicate confirmation, inbox filtering and locked mail. A Windows test build with `bundled-kubo` additionally runs two loopback-only IPFS nodes, pins encrypted text, delivers its reference inside the message and checks explicit consent to fetch the attachment. An offline test checks both directions for text and PNG with a local HTTP fixture.

The opt-in `hpke_mail_regtest_round_trip` test requires a fresh, isolated Zecnero Regtest node at height zero with the Orchard upgrade from block 1, RPC on 127.0.0.1 port 29631 and `ZSOCIAL_REGTEST_COOKIE` pointing to that test node's cookie file. It verifies the genesis block, uses disposable wallets, and mines test blocks. The ordinary CI jobs do not run this live-node case. Never provide production data to the test harness.

## Android ARM64

The [Android build and test instructions](../../release-android/README.zh-CN.md) cover the separate **ZecMail Masquerade TEST** package, version 0.3.0-alpha.4 (30004). The package uses the same frontend, wallet and protocol modules as desktop. It has a separate data directory. It never imports the old app’s wallet automatically. Do not uninstall the old app to run this test.

Use a disposable wallet. On Android, choose a destination in the system document picker to save an encrypted backup or a public identity card. Keep the backup off the device in a trusted place. The community vault, MLS state and their passwords remain separate. A cancelled picker does not create a usable backup. The package does not ship a Kubo daemon. Private attachments require a separately accessible local Kubo API. The Android settings offer Testnet for the new encryption flows.

CI builds the ARM64 APK, uses a temporary signing certificate, checks package metadata, native code, exported component markers and shared interface files, and discards the APK. The headless touch smoke test uses synthetic inputs. Verify the operating system picker, actual WebView, keyboard, backgrounding, lock and restore on physical phones before distributing a mobile release.

## Shared walkthrough

1. Choose Testnet or Regtest before creating an empty wallet. New wallets normally query the chain tip. When offline, explicitly check the block 1 option for a full scan after reconnection. Seed restoration and community history have separate scans.
2. In wallet tools, verify the passphrase before revealing secrets. A public address can receive payments. A viewing key has no spending authority. An incoming viewing key sees deposits only and cannot determine a balance. Use an empty destination for restore. The encrypted `.zmb` archive covers the local wallet and supported mail files, including encrypted mail keys when present. Protect their separate password. The community vault, MLS state, external media and node settings have separate lifecycles. Never test by overwriting a live wallet.
3. Open a signed message, block its sender, check the inbox and edit the encrypted local list in settings. Synchronize before unblocking if you want to keep the intervening mail hidden. This is a local display rule. It does not notify senders, stop on-chain transactions, or hide the sender on a different device.
4. For [HPKE mail](MAIL-PRIVACY.zh-CN.md), use compatible clients, set up communication keys, exchange signed cards and compare full fingerprints over an independent authenticated channel. Select **Require HPKE** and check the preview before sending. A verified HPKE contact cannot silently fall back to legacy delivery. Contacts without verified cards can still receive ordinary signed Orchard mail when HPKE is optional. Protect the separate mail vault and password. A recovery phrase alone cannot recreate the mail key. A leaked long-term key can expose earlier messages. One-time prekeys are test-only. This release has no Double Ratchet or forward secrecy for mail.
5. Try the [Markdown modes](Markdown.md) on messages, posts, replies and group messages. The wallet preview includes signed framing. External links require user action. Private attachments use encrypted IPFS objects. A gateway still observes requests. Do not put secrets into public posts or public images.

## Private groups

For a trial, use two separate profiles on the same test network and unlock both community vaults. Verify signing keys through a trusted channel. Exchange a fresh joining card, send the encrypted invitation to the invitee and return the acceptance to the owner. Distribute the resulting welcome and epoch update to the indicated participants. For each step, including chat, copy the indicated `ZMC1` packet to a trusted private channel and have the recipient import it. Clipboard managers and recipients may keep copies.

This alpha uses OpenMLS 0.8.3, X25519, ChaCha20-Poly1305 and Ed25519. The owner serializes membership commits. Authorized members can submit requests. Invitations can expire, be declined or revoked. Apply membership updates in order. Removal is effective after the new epoch is committed and received. A new member gets no prior transcript. Members can retain anything previously received. Message size, timing, forwarding routes and opaque identifiers can be observable. Never publish these packets or place them in public posts.

Delivery is manual. There is no automatic group relay, multi-device merge or public directory. Keep the encrypted local group state with the matching community vault. Never run two copies of one MLS device state or resume a stale state after sending. Recover a lost participant by removing the old member and inviting a fresh device. Group creation here does not charge a wallet.

## Community service sandbox

**My local estimate** uses the locally available Z Identity level for a price illustration. The level is unverified and grants no entitlement. The simulator uses separate test identities, test levels and test balances. You can create test orders, review a quote, advance simulated blocks and replay competing bids. No real service fee is collected. There is no production treasury address or service payment broadcast.

| Service | Standard | Human Body · L7 | Solar System · L10 |
|---|---:|---:|---:|
| Community promotion | 2 | 1.8 | 1.6 |
| Board promotion | 0.2 | 0.18 | 0.16 |
| Group creation, once | 1 | 0.9 | 0.8 |

All amounts are simulated ZMR, including the hypothetical group creation fee. Other levels use the standard estimate. Discounts exclude network charges, compensation, tips and transfers. Each simulated area has five seats. The six hours begin on simulated confirmation. A bid can replace a seat once, with a five-minute cutoff. The displaced test account receives its simulated service fee back. Losing bids cannot debit the test account. Rebuilding the test ledger after a simulated reorganization does not modify the wallet.

Production activation requires verifiable entitlements, a published treasury policy and address, reliable chain replay, and atomic or refundable compensation and service delivery. No real payment should be made for any of these facilities.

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
node tools/circles-ui.cjs
node tools/services-ui.cjs
```

From the GUI directory, run `node tools/masquerade-mobile.cjs` and `node tools/vault.cjs` for the touch and backup scenarios. Browser tests require Playwright and a compatible browser. They use a mock IPC bridge. Native unit tests exercise real cryptographic code with synthetic data. Ignored live-node or hardware tests are outside this matrix. CI runs the desktop tests on Windows x64, Linux x64 and macOS ARM64 and cross-checks compilation for Intel macOS. This does not certify installers, mobile clients, the Web wallet, mainnet transfers, security or device interoperability.
