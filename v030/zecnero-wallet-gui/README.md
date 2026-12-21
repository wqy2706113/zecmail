<div align="center">
  <img src="ui/assets/zecmail.svg" alt="ZecMail" width="100" />

  <h1>ZecMail</h1>

  <p><strong>Your Identity. Your Keys. Your Mail.</strong></p>

  <p>Self-custodial wallet, private ZMAIL1 messaging and public ZSOCIAL1 communities.</p>

  <p><strong>v0.3.0-alpha.5 · The Masquerade Update · Android ARM64 and desktop test branch</strong></p>
  <p><a href="docs/MASQUERADE.md">Start here for test instructions, restrictions and compatibility.</a> Older release notes below describe the baseline.</p>
  <p>The badges and installers below refer to prior releases. They do not include Community.</p>

  <p>
    <a href="https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.1-windows-alpha.1">
      <img src="https://img.shields.io/github/v/release/wqy2706113/zecmail?style=flat-square&color=FF681E" alt="Release" />
    </a>
    <a href="https://github.com/wqy2706113/zecmail/actions/workflows/windows-build.yml">
      <img src="https://github.com/wqy2706113/zecmail/actions/workflows/windows-build.yml/badge.svg?branch=main" alt="Windows Build" />
    </a>
    <a href="https://github.com/wqy2706113/zecmail/stargazers">
      <img src="https://img.shields.io/github/stars/wqy2706113/zecmail?style=flat-square" alt="GitHub Stars" />
    </a>
    <img src="https://img.shields.io/badge/status-released-FF681E?style=flat-square" alt="Release" />
  </p>

  <p>
    <img src="https://img.shields.io/badge/macOS-ARM64-555555?style=flat-square&logo=apple" alt="macOS" />
    <img src="https://img.shields.io/badge/Windows-x64-0078D4?style=flat-square" alt="Windows" />
    <img src="https://img.shields.io/badge/Rust-Tauri%202-555555?style=flat-square&logo=rust" alt="Rust" />
    <a href="#license">
      <img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-555555?style=flat-square" alt="License" />
    </a>
  </p>

  <p>
    <a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_aarch64.dmg">
      <img src="https://img.shields.io/badge/Download-macOS%20ARM64-FF681E?style=for-the-badge&logo=apple&logoColor=white" alt="Download for Mac" />
    </a>
    <a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_x64-setup.exe">
      <img src="https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge" alt="Download for Windows" />
    </a>
  </p>

  <p>English · 简体中文 · 한국어</p>

  <p>
    <a href="#features">Features</a> ·
    <a href="#download-and-get-started">Download</a> ·
    <a href="#architecture">Architecture</a> ·
    <a href="#security-and-privacy">Security</a> ·
    <a href="#roadmap">Roadmap</a>
  </p>

  <img src="docs/zecmail/images/inbox.png" alt="ZecMail desktop inbox" width="100%" />

  <p><sub>Actual desktop screenshot from the early v0.1.0 alpha. Current interface may differ.</sub></p>
</div>

> [!IMPORTANT]
> ZecMail is software under active development and has not undergone an independent security audit. Use test wallets or small amounts only. The macOS installer is not Apple-notarized. Windows automated builds have passed, but manual Windows runtime validation is pending. Read the security limitations before use.

## Community Alpha

**Five public boards** are available without server registration. Choose **Frequency**, **Deep Web**, **Ghost Files**, **Cypherpunk** or **Midnight**. **All boards** combines their feeds. The [community rules](docs/COMMUNITY_RULES.md) open on first entry and remain accessible from the shield in the toolbar. Posts on every board can be linked by social public key.

On Windows x64, close any earlier standalone Alpha and open the [current test build](docs/MASQUERADE.md#profiles-and-display). The [Community network card](docs/COMMUNITY.md#reading-the-network-card) shows the current block height, connected peers and pending publications. Select the sync status to compare the wallet and community heights or open a recent block to see its hash.

Open **Community** from Mail or Wallet after verifying a disposable wallet. Set a separate social password. New profiles read public ZSOCIAL1 events through the wallet node by default. Existing local or relay profiles can choose **Set up Zecnero**. Reading text requires no relay or IPFS service. Each on-chain publication requires an Orchard balance and explicit fee approval. Mainnet fees spend real ZMR. See [on-chain setup and limits](docs/CHAIN.md).

[Private groups](docs/MASQUERADE.md#private-groups) require consent every time the Mainnet dialog opens. Exchange the first card and invitation privately on each device. Use manual delivery or opt into [encrypted relay sync](docs/RELAY.md#encrypted-group-delivery) for subsequent messages and membership updates. Each device joins independently and receives messages from that point forward. A relay can retain ciphertext, observe metadata or delay delivery.

Use [Mainnet pins](docs/MASQUERADE.md#mainnet-pins) only after independently verifying the same treasury address on every client. Reservations and payments require separate approval and spend real ZMR. Placement is a participating-client rule and can be hidden by readers. The [single-device treasury](docs/MASQUERADE.md#mainnet-2-of-3-treasury) has no built-in address. Compromise of that device may expose multiple shares. The service simulator and group creation are free.

The optional HTTP relay mode uses separate history. Adding an endpoint sends previously authored relay-mode content, including deletion markers. Switching modes never converts old posts into paid transactions.

[Built-in IPFS](docs/IPFS.md) starts disabled. Choose **Community → IPFS → Start node** to share public images without a separate server. Readers can enlarge a post image and choose **Help keep this image** to host a copy. Availability depends on a reachable provider. Sharing uses disk space and bandwidth and may expose your IP address, peer ID and image identifiers. External Kubo remains available.

The three-column feed supports public posts, image galleries, replies, quotes, reposts, likes, follows, profiles, activity, search and local moderation. Favorites, filters and reports stay encrypted on this device. Recommendations and automatic image fetching start disabled. No test users or counts ship in the application.

| Task | Guide |
| --- | --- |
| Choose a board and understand the local controls | [Forum](docs/COMMUNITY.md#forum-boards) and [社区规则](docs/COMMUNITY_RULES.md) |
| Build on Windows, configure two clients and check the feed | [Community setup](docs/COMMUNITY.md) |
| Run your own relay | [Relay deployment](docs/RELAY.md) |
| Pin and serve public images | [IPFS and Kubo](docs/IPFS.md) |
| Verify a profile, open mail or review a payment | [Privacy](docs/zecmail/PRIVACY.md) and [Shielded tips](docs/TIPPING.md) |
| Inspect event bytes, synchronization and ranking | [ZSOCIAL1](docs/ZSOCIAL1.md) |
| Review limits and test scope | [Status](STATUS.md) and [Security](docs/zecmail/SECURITY.md) |

## What is ZecMail?

ZecMail explores a different model for private communication: a desktop mailbox built on the shielded transaction capabilities of the Zecnero blockchain, with a self-custodial wallet at its core.

Rather than depending on a conventional email account and centralized mailbox for message delivery, ZecMail encodes signed messages into Orchard shielded transaction memos. The recipient's wallet scans the chain, decrypts the relevant memos, reconstructs the message and verifies its signature. Users manage their own wallet keys and exchange public identity cards with their contacts.

ZecMail is not an SMTP/IMAP client and cannot send messages to ordinary email addresses. Its aliases are local identity labels, not globally registered email names. Sending on-chain messages requires ZMR and network fees.

### Design principles

| Principle | What it means |
| :--- | :--- |
| Self-custody | Wallet keys remain under the user's control. |
| Private message content | Orchard shielded memos protect the subject, body and embedded signature from ordinary public chain inspection. |
| Verifiable authenticity | Ed25519 signatures authenticate messages against a public identity key; independent fingerprint checks are needed to establish real-world identity. |
| Open implementation | The desktop client and wallet core are available for review, modification and community contribution. |
| Transparent limitations | Public transaction metadata, viewing-key access, fees and the absence of forward secrecy are explicitly acknowledged. |

## Features

| | Feature | Description |
| :---: | :--- | :--- |
| ✉️ | **Inbox & sent messages** | Read confirmed signed messages, inspect their transaction details and review locally archived outgoing mail. |
| 🛡️ | **Orchard messaging** | Deliver encoded messages in shielded transaction memos using the ZMAIL1 framing protocol. |
| 🔑 | **Wallet-bound identities** | Create a local alias and signing identity, export a public identity card or QR code, and compare fingerprints. |
| 👥 | **Local contacts** | Import public identity cards, validate signatures and record independent fingerprint verification. |
| 💬 | **Message composition** | Write messages, review the recipient, estimated fees, memo fragments and total ZMR cost before confirming. |
| 💳 | **Integrated wallet** | Create or restore a wallet, receive and send assets, inspect balances and transaction history. |
| 🔒 | **Encrypted local records** | Protect wallet data and local identity, contact and outgoing-message records with the wallet's encrypted storage mechanisms. |
| 🌐 | **Network visibility** | View synchronization information, block height, peer count and transaction confirmation status when available. |
| 🌍 | **Multilingual UI** | English, Simplified Chinese and Korean in one application, with persistent language preferences and an integrated selector. |
| 💻 | **Cross-platform desktop** | macOS ARM64 and Windows x64 installers, with automated Windows build validation. |

## How it works

<div align="center">
  <img src="ui/assets/mail-privacy.svg" alt="Sender signs a message, Orchard protects the on-chain content, recipient decrypts and verifies" width="760" />
</div>

1. **Identity.** Create a ZecMail identity and exchange public identity cards. Verify the fingerprint through a trusted channel when authenticity matters.
2. **Compose.** Enter a recipient, subject and message. The client builds a signed message envelope and calculates the transaction requirements.
3. **Review.** Check the actual recipient address, fees and total ZMR expenditure. Confirm only when those values are correct.
4. **Send.** The wallet signs and broadcasts an Orchard transaction containing the framed memo payloads. Transactions are irreversible.
5. **Receive.** The recipient's wallet scans the chain, decrypts relevant memos, reassembles the envelope and checks the signature.

A valid signature proves possession of the corresponding signing key; it does not by itself establish the sender's real-world identity. Delivery depends on network availability, successful scanning and blockchain confirmation.

## Architecture

```mermaid
flowchart TD
    U[ZecMail desktop UI] --> T[Tauri IPC / Rust commands]
    T --> W[Zecnero wallet core]
    T --> I[Identity and contacts]
    T --> M[Signed message envelope / ZMAIL1 framing]
    M --> W
    W --> S[Encrypted local wallet storage]
    I --> L[Encrypted local records]
    W <-->|RPC and synchronization| N[Zecnero network]
    N --> O[Orchard shielded transactions]
    O --> R[Recipient wallet: decrypt and verify]
    classDef accent fill:#30241d,stroke:#ff681e,color:#eeeeee
    classDef neutral fill:#242424,stroke:#555,color:#eeeeee
    class U,M,O,R accent
    class T,W,I,S,L,N neutral
```

| Component | Technology / responsibility |
| :--- | :--- |
| Desktop application | Tauri 2, Rust, HTML, CSS and JavaScript |
| Wallet core | [zecmail-wallet](https://github.com/wqy2706113/zecmail-wallet) — key management, transaction construction, signing, scanning and storage |
| Chain | [Zecnero node](https://gitlab.com/zecnero/zecnerod) — blockchain and consensus |
| Message transport | Orchard shielded memos and the experimental ZMAIL1 framing format |
| Message authenticity | Ed25519 signatures and public identity fingerprints |
| Local encryption | XChaCha20-Poly1305 and Argon2id-based wallet protection |

## Download and get started

### Platform availability

| Platform | Architecture | Installer | Availability |
| --- | --- | --- | --- |
| macOS | Apple Silicon ARM64 | [DMG](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_aarch64.dmg) | Available |
| Windows | Intel / AMD x64 | [EXE](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_x64-setup.exe) | Available |
| macOS | Intel x64 | DMG | Planned |
| Windows | ARM64 | EXE | Planned |
| Linux | x64 | AppImage / DEB | Planned |

[View all release assets](https://github.com/wqy2706113/zecmail/releases/tag/zecmail-v0.1.1-windows-alpha.1)

### macOS installation

1. Download the DMG and SHA256SUMS.txt from the same release.
2. Open Terminal in the download directory.
3. Verify the installer:

       shasum -a 256 -c SHA256SUMS.txt

4. Open the DMG and move ZecMail into Applications.
5. The installer is not notarized. Do not disable system-wide security protections.

### First Launch on macOS

The current macOS release uses ad-hoc application
code signing and has not yet been notarized by Apple.

When launching ZecMail for the first time, macOS Gatekeeper
may display a security warning.

> [!NOTE]
> Download ZecMail only from the official GitHub Releases
> page and verify the published SHA256 checksum before
> opening the application.

If macOS cannot verify the developer or check ZecMail
for malicious software:

1. Click **Done**, not **Move to Trash**.
2. Open **Apple Menu → System Settings**.
3. Select **Privacy & Security**.
4. Scroll down to the **Security** section.
5. Locate the notification that ZecMail was blocked.
6. Click **Open Anyway**.
7. Confirm the prompt and authenticate if requested.

**System Settings → Privacy & Security → Open Anyway**

This approval is normally required only once for the
installed application.

No Terminal commands or system-wide security changes
are required.

If macOS reports that the application is damaged or
contains malware, do not override the warning.
Download a fresh copy and verify its integrity.

Apple official guide:
[Safely open apps on your Mac](https://support.apple.com/en-us/102445).

### Windows installation

1. Download the EXE and SHA256SUMS-Windows.txt.
2. Open PowerShell in the download directory.
3. Verify the installer:

       $expected = ((Get-Content SHA256SUMS-Windows.txt) -split '\s+')[0]
       $actual = (Get-FileHash ZecMail_0.1.1_x64-setup.exe -Algorithm SHA256).Hash
       if ($actual -ieq $expected) { "SHA256 OK" } else { throw "Checksum mismatch" }

4. Run the NSIS installer only after verification succeeds.
5. Microsoft Edge WebView2 Runtime is required.
6. Installer code signing has not been verified. Do not disable Defender or SmartScreen.

Windows automated wallet and desktop tests passed. Manual Windows installation and runtime testing remain pending.

### First launch

Create a test wallet, back up the recovery phrase securely,
and choose your preferred interface language.

Never share private keys, recovery phrases or wallet passwords.

### Release provenance

The macOS and Windows v0.1.1 installers were built from
different source revisions. See the release notes and
original source tags for platform-specific provenance.

A matching SHA256 checksum verifies file integrity against
the published checksum. It is not a security audit or a
digital signature from the publisher.

## Security and privacy

| Protected or verified by design | Not guaranteed |
| :--- | :--- |
| Shielded memo content | Full network anonymity or IP-address privacy |
| Signature integrity | Real-world identity without an independent fingerprint check |
| Locally encrypted wallet and mail records | Protection against a compromised or unlocked device |
| Transaction preview before confirmation | Reversal of a broadcast transaction |
| Local wallet key custody | Forward secrecy or recovery from key compromise |

The public blockchain still exposes information such as transaction IDs, fees, confirmation blocks and transaction structure. Relevant viewing keys can reveal Orchard memos, including legacy mail. An HPKE envelope requires the separate mail key to read its contents. Encryption cannot erase past transactions.

In the [native alpha.5 clients](docs/MASQUERADE.md#native-alpha5), Mainnet HPKE is off by default. Consent lasts until you disable it or lock the wallet. Check full fingerprints through a separate trusted channel and select **Require HPKE** before sending. Each [private attachment](docs/Markdown.md#private-attachments) upload and fetch requires its own approval. IPFS peers can observe requests and keep encrypted copies. A compromised long-term mail key may expose past mail. The application has not undergone an independent security audit.

- [Security policy](docs/zecmail/SECURITY.md)
- [Privacy model](docs/zecmail/PRIVACY.md)
- [Release history](https://github.com/wqy2706113/zecmail/releases)

Report suspected vulnerabilities through GitHub private vulnerability reporting if enabled. Do not publish recovery phrases, keys, private message content or sensitive reproduction data in public issues.

## Build from source

The application uses sibling repositories for local Cargo dependencies. Follow the pinned revisions and toolchain instructions in [BUILD.md](docs/zecmail/BUILD.md) for the version you intend to build.

```sh
mkdir -p ZecMail && cd ZecMail
git clone https://gitlab.com/zecnero/zecnerod.git zecnerod
git clone https://github.com/wqy2706113/zecmail-wallet.git zecnero-wallet
git clone https://github.com/wqy2706113/zecmail.git zecnero-wallet-gui
```

Check out the release-specific revisions listed in the build documentation before running Cargo. With the appropriate Rust toolchain, macOS development tools and Tauri CLI installed:

```sh
cd zecnero-wallet-gui
cargo tauri build --target aarch64-apple-darwin \
  --bundles app,dmg --features custom-protocol -- --locked
```

The build produces an application bundle and a DMG. Finder/AppleScript can occasionally fail during DMG packaging even after the Rust compilation succeeds; see the build environment and retry packaging if needed.


### Windows x64 build

Windows builds require Rust, the MSVC C++ toolchain,
Windows SDK, WebView2 Runtime and Tauri CLI.

For alpha.5 keep the checked-out tree and follow the
[native test guide](docs/MASQUERADE.md#test-commands).
For older releases use the repository revisions pinned in the
[Windows build workflow](https://github.com/wqy2706113/zecmail/actions/workflows/windows-build.yml).

The workflow also preserves LF source line endings
and configures the curve25519-dalek serial backend
as a platform-specific security precaution.

Refer to the workflow for the complete tested configuration.
Do not omit its security-related compiler settings.

[Windows build status](https://github.com/wqy2706113/zecmail/actions/workflows/windows-build.yml)

### Development and testing

```sh
# Wallet core
cd ../zecnero-wallet
cargo test --locked --lib

# Desktop application
cd ../zecnero-wallet-gui/src-tauri
cargo test --locked --features custom-protocol
```

Earlier alpha validation recorded 166 passing wallet-core tests and 55 passing desktop tests, with three ignored tests in total. These figures describe that validation run, not a live CI badge or an independent security certification. Run the test suite again for your revision.

## Roadmap

### Implemented in the current release

- [x] Orchard shielded messaging
- [x] Integrated self-custodial wallet
- [x] Ed25519 signed message envelopes
- [x] Public identity cards and fingerprints
- [x] Local contact management
- [x] Encrypted local records
- [x] Inbox and outgoing message history
- [x] English, Simplified Chinese and Korean
- [x] Persistent language preferences
- [x] macOS Apple Silicon installer
- [x] Windows x64 NSIS installer
- [x] Windows automated build and tests
- [x] SHA256 release checksums

### Current priorities

- [ ] Manual Windows runtime and interoperability validation
- [ ] Windows filesystem security review
- [ ] Unified multi-platform release builds
- [ ] Improved CI caching and build provenance
- [ ] Complete native-dialog and backend-error localization
- [ ] macOS code signing and notarization
- [ ] Windows code signing
- [ ] Independent security review

### Future directions

- [ ] Message search and filtering
- [ ] Draft management
- [ ] Read-state management
- [ ] Linux desktop support
- [ ] macOS Intel support
- [ ] Windows ARM64 support
- [ ] Additional message encryption and key-management evaluation
- [ ] Independent security and interoperability review of experimental HPKE transport

The roadmap describes development priorities,
not guaranteed features or delivery dates.

## Contributing

Feedback, bug reports, translations, documentation improvements and code review are welcome. Start with the [issue tracker](https://github.com/wqy2706113/zecmail/issues) and read the [build instructions](docs/zecmail/BUILD.md). Include the application version, operating system, expected behavior and reproducible steps; redact private data. Security reports should use the private reporting route described above.

If the project is useful to you, consider starring the repository to help other developers discover it.

## Acknowledgements and upstream

ZecMail is an independent project derived from Zecnero's wallet and desktop GUI software. It builds on the Zecnero network and the cryptographic ecosystem underlying Orchard. The upstream authors and contributors retain their original credit and license rights.

- [Zecnero node](https://gitlab.com/zecnero/zecnerod)
- [Upstream wallet](https://gitlab.com/zecnero/zecnero-wallet)
- [Upstream desktop GUI](https://gitlab.com/zecnero/zecnero-wallet-gui)
- [Original upstream README](UPSTREAM-README.md)
- [ZecMail wallet core](https://github.com/wqy2706113/zecmail-wallet)

## License

Dual-licensed under the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option. Third-party components retain their respective licenses.

<div align="center">
  <sub>Private by Design · Built with Rust · Powered by Zecnero</sub>
</div>
