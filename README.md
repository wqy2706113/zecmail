<a name="top"></a>

<p align="center">
  <img src="docs/masquerade/letter.webp" width="100%" alt="ZecMail Masquerade v0.1.3 · Your Identity. Your Keys. Your Mail." />
</p>

<p align="center"><strong>Encrypted mail, a public forum and a self-custody ZMR wallet on Zecnero.</strong></p>

<p align="center">Public preview &nbsp; · &nbsp; macOS &nbsp; Windows &nbsp; Linux &nbsp; Android &nbsp; Web &nbsp; · &nbsp; <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.5-masquerade"><img src="docs/masquerade/download.webp" width="28%" alt="Download v0.1.5" /></a> &nbsp;
  <a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-Viewer.html"><img src="docs/masquerade/viewer.webp" width="28%" alt="Download read-only Viewer.html" /></a> &nbsp;
  <a href="https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.3-masquerade/v013"><img src="docs/masquerade/source.webp" width="28%" alt="View source" /></a>
</p>

<p align="center"><sub><a href="#private-mail">Mail</a> &nbsp; · &nbsp; <a href="#community">Community</a> &nbsp; · &nbsp; <a href="#z-identity">Z Identity</a> &nbsp; · &nbsp; <a href="#z-market">Market</a> &nbsp; · &nbsp; <a href="#download-and-installation">Install</a> &nbsp; · &nbsp; <a href="#backup-and-recovery">Backup</a> &nbsp; · &nbsp; <a href="#architecture">Architecture</a> &nbsp; · &nbsp; <a href="#build-from-source">Build</a> &nbsp; · &nbsp; <a href="#roadmap">Roadmap</a></sub></p>

## The tape from 2:17 a.m.

A cassette turns up in a drawer. Someone has crossed out the title and written *2:17 a.m.* on the label. The recording starts with rain, three piano notes and a train pulling away. Does anyone recognize it?

You ask in **Ghost Files**. Luna has a copy. Her public profile includes a ZecMail card, so you check her fingerprint through a channel you both trust. She sends a private reply. Later, you return to the thread to share the name of the radio show.

<img src="docs/masquerade/devices.webp" width="100%" alt="The Community screen in desktop and phone layouts, showing five boards and the cassette thread." />

<sub>Desktop and phone layouts rendered from the v0.1.3 interface. The people, messages, balances and market activity in this tour are simulated.</sub>

## What is ZecMail?

ZecMail is an independent, open-source app built on Zecnero. A wallet delivers private letters through shielded transactions. A separate community key signs public conversations. You decide whether to connect them by publishing a mail card or a tip address.

**Where to start** · [Read the public forum](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-Viewer.html) without a wallet. [Download a native app](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.3-masquerade) to write, send, mint or trade. [Inspect the release source](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.3-masquerade/v013) to see what runs on your device.

### Design principles

| Choice | What it means for you |
| --- | --- |
| Hold your own keys | You can move to another device. You also need to keep the backups and passwords that make the move possible. |
| Choose the audience | A letter goes to a compatible recipient. A community post is readable by anyone, including people without wallets. |
| Check the person | A signature establishes which key signed a letter. Verify the full fingerprint separately to connect that key to a person. |
| Review each payment | Check the destination, amount and network fee before authorizing a transaction. |

### What changed in Masquerade?

The earlier mailbox now shares a home with five public boards, a pixel studio, Z Identity trading and paid pins. Native clients add optional HPKE mail, encrypted attachments and a complete backup for moving a community identity. The release includes both Mac architectures and two browser editions.

**Native languages** · English · 简体中文 · 한국어

## Private mail

Luna can reply while your device is offline. Once your wallet syncs, it reconstructs the letter and checks who signed it. The inbox shows the signature and fingerprint checks separately.

<img src="docs/masquerade/mail.webp" width="100%" alt="A signed HPKE reply from Luna in the English inbox, with the message list and fingerprint status." />

1. **Exchange a card.** Pick an alias, then share a public card as a file or QR code. An alias such as `luna@zecmail` is a local label. Two people can choose the same one. ZecMail delivers to compatible wallets and cannot send to Gmail or other SMTP addresses.
2. **Write and review.** Compose in plain text or Markdown. Check the recipient, encryption mode, memo count and total cost. More fragments can increase fees.
3. **Follow the transaction.** Sent mail is archived locally in encrypted form. A confirmation records block inclusion. It says nothing about whether the recipient has opened the letter.

<details>
<summary><strong>When a message is missing or unwanted</strong></summary>

Wait for the wallet to sync. If the outbox reports an uncertain broadcast, look up the transaction ID in History before sending again. A second submission can spend funds twice.

Blocking a sender filters the local inbox. They can still publish transactions. When you unblock them, you can choose whether to restore messages from the blocked interval.

</details>

## Wallet

The balance you see and the amount you can spend can differ. In particular, a pending market reservation can protect funds that would otherwise be available. Look at **Available to spend** before planning a transfer.

<img src="docs/masquerade/wallet.webp" width="100%" alt="Wallet overview with an illustrative Orchard balance, reservation protection and recent receipts." />

- Create a wallet or restore from a recovery phrase. Check the network and scan progress before spending.
- Generate receiving addresses, display a QR code and preview a shielded payment. Compare the full address with the recipient before signing.
- Inspect transaction IDs and confirmations. Choose a public node, your own node or a custom RPC endpoint in Settings.
- Import a transparent WIF key or use a viewing key for observation. A viewing key can disclose private financial activity. An incoming-only key cannot calculate a reliable spendable balance.

## Community

<img src="docs/masquerade/community.webp" width="100%" alt="Community feed with the network panel, board selector, composer, trending topics and recent blocks." />

| Board | A question that belongs here |
| --- | --- |
| Frequency | Which photograph would you save for yourself ten years from now? |
| Deep Web | Who still maintains a text-only homepage? |
| Ghost Files | Can anyone identify a radio show from three piano notes? |
| Cypherpunk | What do you check before sharing a photo in public? |
| Midnight | The city has gone quiet. What are you listening to? |

**Find a thread.** Search names, post text or `#topics`. Switch between the latest posts, people you follow and the 24-hour or seven-day rankings. Tip amounts do not influence the ranking.

**Join in.** Reply, repost, follow or like. Each of these actions in on-chain mode publishes a signed event and costs a network fee. Bookmarks, muted words, blocks and local reports stay on your device. Local reports hide a post for you without contacting a moderator.

**Catch up.** New posts and replies can add to the unread count. Your own activity, blocked items and older posts loaded during backfill are excluded.

<details>
<summary><strong>Why an old thread can look incomplete</strong></summary>

The native client reads recent blocks first. With both Wallet and Community unlocked, the background reader works backward toward block 1 even while you read mail. Unlocking resumes an interrupted scan. Older profiles, replies and parent posts can appear later.

Check **Sync details** for the indexed range. A lagging RPC node or a full local index can interrupt progress. The reader checks block links, transaction Merkle roots and event signatures, but relies on its configured node for the canonical chain. The optional relay mode has different visibility and retention rules.

[Chain reader](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/CHAIN.md) · [Community rules](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/COMMUNITY_RULES.md) · [Relay notes](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/RELAY.md) · [Phone layout](docs/masquerade/phone.webp)

</details>

## Z Identity

### An avatar in 512 bytes

<img src="docs/masquerade/pixel-studio.png" width="100%" alt="Five original studio templates showing a seedling, planet, fox, robot and sunset." />

Start with a blank canvas or change a template. Turn on the mirror, draw one ear and watch the other appear. Use the eyedropper, flood fill and live preview to finish the portrait.

<img src="docs/masquerade/studio.webp" width="100%" alt="The pixel studio editing a fox on a 32 by 32 grid with a 16-color palette." />

A 16-color palette needs four bits per pixel. **32 × 32 × 4 bits = 512 bytes.** Those bytes hold the artwork itself. Signatures and on-chain framing add more data. The mint preview shows the fee, and the portrait needs no IPFS host. Minting is optional for both posting and mail.

<details>
<summary><strong>My identity, public keys and device checks</strong></summary>

<img src="docs/masquerade/profile.webp" width="100%" alt="My identity showing Luna’s mint number, community credit and online progress." />

Choose an avatar you own and optionally link a mail key. Open **My identity → Community account & devices** to compare the network and full community public key across devices. Two profiles created independently can have different community keys even when they restore the same wallet.

</details>

## From electron to observable universe

<img src="docs/masquerade/levels.webp" width="100%" alt="Fourteen online levels, from Electron at zero hours to Observable Universe at 3,200 hours." />

Three numbers describe different parts of the community experience.

| Measure | How it changes |
| --- | --- |
| Online level | Hold a Z avatar, stay connected and keep Community unlocked. Up to eight hours count per UTC day, including time in Mail or Wallet. Publishing your minutes is optional, public and costs a fee. |
| Community credit | Posts earn 2 points, replies or reposts of other people earn 1, and qualifying likes received earn 3. Daily caps are 10, 10 and 30 points respectively. Self-likes and duplicate likes do not count. |
| Pin discount | The client counts distinct UTC hours with qualifying on-chain activity at a 21-confirmation checkpoint. Multiple contributions in one hour count once. The online clock cannot authorize a discount. |

## Z Market

A creator can list an avatar for ZMR. The buyer reserves it at the listed price, reviews the payment and decides whether to sign. Compatible clients verify the qualifying payment before showing the new owner.

**The portrait and mint number change hands.** The seller keeps their community account, credit, online level, mail keys and wallet.

<img src="docs/masquerade/market.webp" width="100%" alt="Built-in sample candlestick chart and sample sales table. These figures are fictional." />

<sub>Offline sample chart. Switch between hourly, daily and weekly candles in the native app. This example contains no real sales.</sub>

<details>
<summary><strong>What happens between a listing and a transfer?</strong></summary>

1. **List.** A seller signs the listing terms. Check that the offer supports automatic transfer. A display-only listing does not authorize settlement.
2. **Reserve.** Enable atomic orders for the session and review the exact mint ID, price and cost. A reservation alone does not transfer ownership.
3. **Review.** New mainnet atomic orders use six confirmations. Legacy orders can still require 21. The winning reservation has a payment deadline 144 blocks after inclusion.
4. **Pay in the app.** Authorize payment separately. Never pay a listing address directly. If submission is uncertain, check History before trying again. A chain reorganization can change the result.

[Order rules](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/MASQUERADE.md#mainnet-z-identity-listings) · [Settlement code](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/src-tauri/src/community/zid/atomic.rs)

</details>

## Tips and paid pins

If Luna publishes an Orchard tip address, you can send a thank-you from her post or profile. Anyone can paste an address into a profile. Verify it independently before paying.

A post can also occupy a promoted position for **six hours**. The amounts below are service fees in ZMR. Network fees and any compensation are additional.

| Placement | Standard | Service L7 | Service L10 |
| --- | ---: | ---: | ---: |
| All boards | 2 | 1.8 | 1.6 |
| One board | 0.2 | 0.18 | 0.16 |

<details>
<summary><strong>Five seats, replacement bids and payment deadlines</strong></summary>

Each area has five seats. To reserve one, finish syncing and choose your own original post after at least one confirmation. A new winning reservation needs six confirmations before payment review. The reservation fee is spent even if you lose. Payment requires separate approval before the displayed deadline.

With a qualifying Z Identity, service level 7 covers 96–167 distinct hours and level 10 covers 480–799. Other levels pay the standard rate.

A winning replacement bid repays the displaced author’s original service fee in full. The service fee goes to the designated treasury. Readers can hide promotions. Placement in participating clients cannot guarantee views.

[Pin rules](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/MASQUERADE.md#mainnet-pins) · [Tipping](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/TIPPING.md)

</details>

## How it works

### A letter’s route

```mermaid
flowchart TD
  A["Ed25519 signature"] --> B["Standard mail"]
  A --> C["HPKE encryption"]
  B --> D["Orchard memos"]
  C --> D
  D --> E["Approve and send"]
  E --> F["Scan and verify"]
  classDef hot fill:#ff782d,stroke:#f6752d,color:#151516,stroke-width:1.5px
  classDef ink fill:#232327,stroke:#59595f,color:#fafafa
  class C,E hot
  class A,B,D,F ink
```

A sender signs the message with Ed25519. In standard ZMAIL1 mail, Orchard protects the signed message inside shielded transaction memos. With HPKE, a second encrypted envelope goes into those memos. The recipient scans, reassembles the parts, decrypts the message and checks its signature against the sender’s key.

<details>
<summary><strong>HPKE, fingerprints and what a viewing key reveals</strong></summary>

On mainnet, HPKE starts off. Both people need compatible clients. Create an independent mail vault under **Mail privacy**, exchange signed encryption cards, verify the full fingerprints through a trusted channel and select **Require HPKE** when composing. Locking the wallet ends the session authorization.

The implementation uses X25519, HKDF-SHA256 and ChaCha20-Poly1305. An Orchard viewing key can expose standard mail. With HPKE the additional ciphertext needs the mail decryption key. **No forward secrecy is provided.** A compromised long-term mail key may expose earlier letters. One-time prekeys remain test-only.

[Mail implementation](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet/src/mail_crypto.rs) · [Privacy notes](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/zecmail/PRIVACY.md) · [RFC 9180](https://www.rfc-editor.org/rfc/rfc9180.html)

</details>

### Attachments and IPFS

| What to share | Where it goes | Limits and visibility |
| --- | --- | --- |
| A short note | Inside HPKE mail | One UTF-8 file up to 1,536 bytes. |
| A thumbnail | Inside HPKE mail | An image up to 4 MiB becomes a still preview no larger than 128 px on its longest edge. |
| A larger private file | Encrypted upload via Kubo | The recipient receives a reference inside the letter. Opening or adding a mainnet attachment requires approval each time. |
| A public photo | Community media via IPFS | Up to nine images on a post. Other people can retain and redistribute them. |

An embedded letter, including its card and signature, must fit within 4,096 bytes. An IPFS upload can finish before you send the letter or publish the post. Cancelling the draft cannot recall an uploaded copy. Gateways can see requested content identifiers and connection details.

[Media handling](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/IPFS.md) · [Markdown and attachments](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/Markdown.md)

### Architecture

```mermaid
flowchart TD
  A["Desktop and Android"] --> B["Tauri 2 · Rust"]
  B --> C["Wallet and mail"]
  B --> D["Community index"]
  B -.-> I["Optional IPFS"]
  C --> G["Zecnero RPC"]
  D --> G
  W["Web · Viewer"] --> X["WebAssembly"]
  X --> G
  G --> H["Zecnero chain"]
  classDef hot fill:#ff782d,stroke:#f6752d,color:#151516,stroke-width:1.5px
  classDef ink fill:#232327,stroke:#59595f,color:#fafafa
  class G,H hot
  class A,B,C,D,I,W,X ink
```

The desktop and Android builds share a JavaScript interface and Rust commands through Tauri 2. The native wallet handles keys, fees, signing and broadcast. The community reader independently indexes public events. Its dedicated Orchard receiver has a publicly derivable viewing key, which is why anyone can read that channel. **Never send funds to the community protocol receiver.**

The browser editions use WebAssembly. Viewer reads public blocks through RPC or opens an offline public snapshot. A snapshot reflects the time it was exported. Importing one does not verify the underlying chain signatures.

[Native app](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui) · [Wallet](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.3-masquerade/v013/zecnero-wallet) · [Web wallet](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.3-masquerade/v013/web-wallet) · [Reader](https://github.com/wqy2706113/zecmail/tree/zecmail-v0.1.3-masquerade/v013/release-web) · [Social protocol](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/ZSOCIAL1.md)

## Download and installation

| Platform | Download v0.1.3 | Before you start |
| --- | --- | --- |
| macOS | [Apple silicon](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-macos-arm64.dmg) · [Intel](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-macos-intel.dmg) | Ad hoc signed, without Apple notarization. |
| Windows | [x64 EXE](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-Windows-x64.exe) | Portable, unsigned. Requires WebView2. |
| Linux | [amd64 DEB](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-linux-amd64.deb) | Built on Ubuntu 24.04 with WebKitGTK 4.1. |
| Android | [ARM64 APK](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-Android-arm64-TEST.apk) | Separate test app with a temporary signature. |
| Browser | [Viewer.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-Viewer.html) · [Web.html](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-Web.html) | Save locally and open in a desktop browser with WebAssembly. |

[All downloads and release notes](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.3-masquerade) · [Source ZIP](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-src.zip) · [SHA256SUMS.txt](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/SHA256SUMS.txt)

**Choose by task.** Viewer reads public discussions without a wallet and includes an offline pixel studio. Web adds wallet creation, local signing, transfers and standard ZMAIL1 mail. Choose a native build for posting, HPKE, trading, paid pins and complete backup migration.

### Installation by platform

<details>
<summary><strong>macOS · Apple silicon and Intel</strong></summary>

Choose the DMG for the chip listed in **About This Mac**. For the Apple silicon download, run the following in Terminal. Replace `arm64` with `intel` for an Intel Mac.

```sh
cd "$HOME/Downloads"
shasum -a 256 Zecmail-Masquerade-0.1.3-macos-arm64.dmg
```

After verification, open the disk image and drag the app to Applications. The release uses an ad hoc signature and has no Apple notarization. If macOS warns you, review [Apple’s guidance](https://support.apple.com/en-us/102445) before deciding whether to continue.

</details>

<details>
<summary><strong>Windows · x64 portable</strong></summary>

Use PowerShell in the download folder.

```powershell
Get-FileHash .\Zecmail-Masquerade-0.1.3-Windows-x64.exe -Algorithm SHA256
```

This is an unsigned portable executable. It requires Microsoft Edge WebView2. Keep it in its own folder. Do not replace your previous wallet files.

</details>

<details>
<summary><strong>Linux · amd64 DEB</strong></summary>

The package targets an Ubuntu 24.04 amd64 environment with WebKitGTK 4.1. In the directory containing the package, calculate its digest.

```sh
sha256sum Zecmail-Masquerade-0.1.3-linux-amd64.deb
```

After matching the digest, install with `sudo apt install ./Zecmail-Masquerade-0.1.3-linux-amd64.deb`. Review the proposed dependency changes before accepting. Launch Zecmail Masquerade from the application menu.

</details>

<details>
<summary><strong>Android ARM64 and browser editions</strong></summary>

**Android.** Verify the APK on your computer before transfer. The test app has a separate profile and temporary signing certificate. It cannot automatically import an older app’s data. Keep the old app installed. Save a verified backup outside the app’s private directory before uninstalling anything.

**Browser.** Download the HTML file and open the verified copy locally in a compatible desktop browser. Live history requires RPC access. Back up the web wallet before clearing browser data. Avoid using the same funds in Web while another device has an outstanding reservation.

</details>

**First launch** · Use a fresh profile, confirm the network, choose a node and let the wallet sync. Save the recovery phrase offline and verify it. Create a community identity only if you need one. If migrating, restore the complete backup first.

## Backup and recovery

**A recovery phrase alone cannot restore a community identity or an independent HPKE mail key.** Both native backup formats end in `.zmb`. Look at the export option you choose.

| What you keep | What it can restore |
| --- | --- |
| Wallet phrase | Wallet keys derived from that phrase. Imported private keys and local records need separate backups. |
| Encrypted backup · v1 | Wallet, imported keys, supported local mail records, contacts, outbox, blocklist and an existing encrypted HPKE vault. |
| Complete backup · v2 | All v1 data plus the community identity, local community records, unpublished progress and supported read-only group history. |

<details>
<summary><strong>Move your account to another device</strong></summary>

1. On the original device, check **Z Identity → My identity → Community account & devices**. Record the network and full public key.
2. With an existing community identity and a spending wallet, choose **Keys & backup → Complete backup**. Keep a copy off the device. Store the original wallet, community and any independent mail passwords separately.
3. On the new device, select the same network and **Restore complete backup** on an empty profile. Existing accounts cannot be merged.
4. Compare the public keys. After syncing, verify your wallet, mail and avatars. Reconfigure your node and relay settings. IPFS files require separate handling.
5. Stop using the old copy once verified. Migration leaves its keys valid. Group transcripts are read-only.

[Backup implementation](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/src-tauri/src/vault.rs) · [Migration guide](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/MASQUERADE.md#backup-and-device-migration)

</details>

## Security and privacy

Mainnet transactions use real ZMR. The experimental features have not yet undergone an independent security audit.

| Surface | What others may learn |
| --- | --- |
| On-chain mail | Transaction IDs, fees, inclusion times and structure can remain observable. A recipient can copy the plaintext. |
| Public activity | Posts, profiles, likes, follows, replies and their links to a public key may persist. Deleting in the app cannot erase on-chain copies. |
| Identity links | Publishing a mail card or tip address can connect identities that previously appeared separate. |
| Network and device | RPC nodes, relays and IPFS peers may observe network metadata. The local cache of public images can reveal viewing activity. |

For sensitive findings, follow the [security policy](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/zecnero-wallet-gui/docs/zecmail/SECURITY.md) and use private reporting when available. Never post recovery phrases, private keys, wallet files or private correspondence in issues.

## Build from source

The release tag is **`zecmail-v0.1.3-masquerade`**. Its build inputs live together under **`v013/`**. The [dedicated source ZIP](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.3-masquerade/Zecmail-Masquerade-0.1.3-src.zip) puts those directories at the archive root. Some bundled notes retain the earlier alpha.10 label. Use the [release workflow](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/.github/workflows/release-masquerade-013.yml) for this build’s packaging steps.

```sh
git clone --depth 1 --branch zecmail-v0.1.3-masquerade https://github.com/wqy2706113/zecmail.git zecmail-013
cd zecmail-013/v013
```

<details>
<summary><strong>Native builds and offline tests</strong></summary>

Keep `zecnero-wallet-gui`, `zecnero-wallet` and `zecnerod/vendor/zcash_protocol` together. Use a current stable Rust toolchain with the matching target, Python 3 and the host dependencies in the workflow. The package script checks versions, paths and Cargo features.

| Host | Entry point from `v013/` |
| --- | --- |
| macOS · Apple silicon | `python3 release-desktop/package.py macos-arm64` |
| macOS · Intel | `python3 release-desktop/package.py macos-intel` |
| Ubuntu 24.04 · amd64 | `python3 release-desktop/package.py linux-amd64` |
| Windows x64 · Android ARM64 | [Use the platform jobs in the release workflow](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/.github/workflows/release-masquerade-013.yml) |

Run these JavaScript checks with a recent Node.js from `v013/`. The optional Playwright cases need a compatible browser and `ZECMAIL_CHART_BROWSER=1`. Offline tests do not establish live settlement or physical-device compatibility.

```sh
cd zecnero-wallet-gui
node --test tools/z-pixel.test.cjs tools/z-chart.test.cjs tools/z-market.test.cjs tools/community-model.test.cjs tools/community-boards.test.cjs
```

[Desktop packaging](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/release-desktop/package.py) · [Android build](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/release-android/build_android.py) · [Web assembly and packaging](https://github.com/wqy2706113/zecmail/blob/zecmail-v0.1.3-masquerade/v013/web-wallet/build.cjs)

</details>

## Roadmap

**In this preview** · Public boards, replies, bookmarks, following, encrypted attachments, opt-in HPKE, Z Identity trading, paid pins, Intel Mac support, Android testing and two browser editions.

**Work still needed** · More physical-device and cross-platform recovery tests, release signing and macOS notarization.

**Under consideration** · Searchable mail, encrypted drafts, mail read-state controls and an experimental iOS build. These are directions without a promised delivery date.

## Contributing

Try one small test. Open the same thread in Viewer and the native app after both have synced. Does the text match? If anything differs, [open an issue](https://github.com/wqy2706113/zecmail/issues) with your platform, version, public block height and reproduction steps. Remove sensitive information first.

Translations, accessibility checks and code review are welcome. [Contribution guide](CONTRIBUTING.md) · [All releases](https://github.com/wqy2706113/zecmail/releases)

## Acknowledgements and license

Special thanks to these three community members for their extensive testing of early ZecMail builds.

<table align="center">
  <tr>
    <td align="center" width="33%"><img src="docs/masquerade/thanks-pyromanihack.webp" alt="PyromaniHack avatar" width="56" /><br /><sub><strong>PyromaniHack</strong></sub></td>
    <td align="center" width="33%"><img src="docs/masquerade/thanks-tamby.webp" alt="tamby_ avatar" width="56" /><br /><sub><strong>tamby_</strong></sub></td>
    <td align="center" width="33%"><img src="docs/masquerade/thanks-cyphernayt.webp" alt="CypherNayt avatar" width="56" /><br /><sub><strong>CypherNayt</strong></sub></td>
  </tr>
</table>

We’re also grateful to everyone who reported bugs, suggested features, or shared feedback along the way.

ZecMail builds on the work of the Zecnero [node](https://gitlab.com/zecnero/zecnerod), [wallet](https://gitlab.com/zecnero/zecnero-wallet) and [desktop GUI](https://gitlab.com/zecnero/zecnero-wallet-gui) contributors. [Upstream README](UPSTREAM-README.md)

Choose the [MIT License](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE). Third-party components retain their original licenses.

<p align="center"><strong>Your Identity. Your Keys. Your Mail.</strong><br/><a href="#top">Back to top ↑</a></p>
