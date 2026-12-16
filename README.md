<div align="center">
  <img src="ui/assets/zecmail.svg" alt="ZecMail logo" width="96" />
  <h1>ZecMail</h1>
  <p><strong>Your Identity. Your Keys. Your Mail.</strong></p>
  <p>Open-source, self-custodial blockchain messaging for the Zecnero network.</p>
  <p>
    <a href="https://github.com/wqy2706113/zecmail/releases"><img src="https://img.shields.io/github/v/release/wqy2706113/zecmail?include_prereleases&style=flat-square&color=FF681E&label=release" alt="Release" /></a>
    <a href="https://github.com/wqy2706113/zecmail/releases"><img src="https://img.shields.io/badge/status-public%20alpha-FF681E?style=flat-square" alt="Public alpha" /></a>
    <img src="https://img.shields.io/badge/macOS-Apple%20Silicon-555555?style=flat-square" alt="macOS Apple Silicon" />
    <img src="https://img.shields.io/badge/Rust-Tauri%202-555555?style=flat-square" alt="Rust and Tauri 2" />
    <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-555555?style=flat-square" alt="MIT or Apache 2.0" /></a>
  </p>
  <p><a href="https://github.com/wqy2706113/zecmail/releases"><strong>Download</strong></a> · <a href="#features">Features</a> · <a href="#how-it-works">How it works</a> · <a href="#build-from-source">Build</a> · <a href="#security-and-privacy">Security</a></p>
  <img src="docs/zecmail/images/inbox.png" alt="ZecMail desktop inbox, with message navigation, Orchard privacy information and Zecnero network status" width="100%" />
  <p><sub>Actual ZecMail desktop screenshot from an early alpha build. Current builds may differ.</sub></p>
</div>

> [!IMPORTANT]
> ZecMail is experimental alpha software, not an independently audited security product. Use test funds or small amounts only. The macOS build is not Apple-notarized. Read the [security and privacy limitations](#security-and-privacy) before using it.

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
| 🌍 | **Multilingual UI** | The v0.1.1 update targets a single client with English, Simplified Chinese and Korean, a persistent language preference and a dark language selector. Check Releases for availability. |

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

<div align="center">
  <a href="https://github.com/wqy2706113/zecmail/releases"><img src="https://img.shields.io/badge/Download-ZecMail%20for%20macOS-FF681E?style=for-the-badge&logo=apple&logoColor=white" alt="Download ZecMail for macOS" /></a>
</div>

The initial distribution target is **macOS on Apple Silicon (ARM64)**. Other platforms are not validated by this release workflow.

1. Open [GitHub Releases](https://github.com/wqy2706113/zecmail/releases) and select the newest available alpha release.
2. Download the `.dmg` and `SHA256SUMS.txt` from the **same release** into the same directory.
3. In that directory, verify the files:

   ```sh
   shasum -a 256 -c SHA256SUMS.txt
   ```

4. Open the DMG and install the application. macOS may restrict unnotarized applications. Do not disable system security protections; if installation is blocked, review the release information or build the software yourself.
5. Create a test wallet or restore a compatible wallet securely. Never share a recovery phrase or private key. Back up local records separately if you need them.

A matching checksum verifies the downloaded bytes against the published checksum, not the authenticity of the publisher or the security of the code.

## Security and privacy

| Protected or verified by design | Not guaranteed |
| :--- | :--- |
| Shielded memo content | Full network anonymity or IP-address privacy |
| Signature integrity | Real-world identity without an independent fingerprint check |
| Locally encrypted wallet and mail records | Protection against a compromised or unlocked device |
| Transaction preview before confirmation | Reversal of a broadcast transaction |
| Local wallet key custody | Forward secrecy or recovery from key compromise |

The public blockchain still exposes information such as transaction IDs, fees, confirmation blocks and transaction structure. People holding relevant viewing keys may decrypt message contents. The chain is persistent; encryption does not provide a right to erase past transactions.

The independent HPKE message-encryption layer is **not active** in the current alpha transport. Do not interpret shielded memos as an additional HPKE layer or as a promise of forward secrecy. The application has not undergone an independent security audit.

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

The following are directions for future development, not release commitments.

- Improve multilingual coverage and usability, including native-dialog and backend-error localization.
- Improve message search, drafts and read-state management.
- Evaluate additional message encryption and key-management safeguards before activating HPKE transport.
- Expand platform validation and improve the macOS signing and notarization workflow.
- Strengthen automated integration tests and invite independent security review.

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
