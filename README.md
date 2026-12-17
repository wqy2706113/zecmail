<div align="center">

<img src="branding/zecmail.svg" alt="ZecMail" width="120">

<h1>ZecMail</h1>

<h3>Your Identity. Your Keys. Your Mail.</h3>

<p>Private messaging · Self-custodial wallet · Open source</p>

<p>Powered by the Zecnero blockchain.</p>

<p>
<a href="https://github.com/wqy2706113/zecmail/releases">
<img src="https://img.shields.io/badge/VERSION-0.1.1-FF681E?style=flat-square" alt="VERSION-0.1.1">
</a>
<img src="https://img.shields.io/badge/STATUS-PUBLIC%20ALPHA-FF681E?style=flat-square" alt="STATUS-PUBLIC%20ALPHA">
<img src="https://img.shields.io/badge/RUST-TAURI%202-555555?style=flat-square&logo=rust" alt="RUST-TAURI%202">
<a href="#license">
<img src="https://img.shields.io/badge/LICENSE-MIT%20OR%20Apache--2.0-555555?style=flat-square" alt="LICENSE-MIT%20OR%20Apache--2.0">
</a>
<a href="https://github.com/wqy2706113/zecmail/stargazers">
<img src="https://img.shields.io/github/stars/wqy2706113/zecmail?style=flat-square" alt="GitHub Stars">
</a>
</p>

<h2>One application. Four platforms. Three languages.</h2>

<p>English · 简体中文 · 한국어</p>

<table>
<tr>
<td align="center" width="50%">
<h3>macOS</h3>
<p>Apple Silicon · ARM64</p>
<a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_aarch64.dmg"><img src="https://img.shields.io/badge/Download-DMG-FF681E?style=for-the-badge&logo=apple" alt="Download-DMG"></a>
<p><sub>Public Alpha</sub></p>
</td>
<td align="center" width="50%">
<h3>Windows</h3>
<p>Intel / AMD · x64</p>
<a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_x64-setup.exe"><img src="https://img.shields.io/badge/Download-EXE-0078D4?style=for-the-badge" alt="Download-EXE"></a>
<p><sub>Public Alpha</sub></p>
</td>
</tr>
<tr>
<td align="center">
<h3>Linux</h3>
<p>Intel / AMD · x86_64</p>
<a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_amd64.AppImage"><img src="https://img.shields.io/badge/Download-AppImage-FCC624?style=for-the-badge&logo=linux" alt="Download-AppImage"></a>
<br>
<a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_amd64.deb"><img src="https://img.shields.io/badge/Download-DEB-A81D33?style=for-the-badge&logo=debian" alt="Download-DEB"></a>
<p><sub>Experimental Alpha</sub></p>
</td>
<td align="center">
<h3>Android</h3>
<p>ARM64 · Android 7.0+</p>
<a href="https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_android_arm64-debug.apk"><img src="https://img.shields.io/badge/Download-APK-3DDC84?style=for-the-badge&logo=android" alt="Download-APK"></a>
<p><sub>Experimental Debug Alpha</sub></p>
</td>
</tr>
</table>

<p><img src="https://img.shields.io/badge/iOS-COMING%20NEXT-555555?style=flat-square&logo=apple" alt="iOS-COMING%20NEXT"></p>

<p>
<a href="#features">Features</a> ·
<a href="#download-and-get-started">Download</a> ·
<a href="#architecture">Architecture</a> ·
<a href="#security-and-privacy">Security</a> ·
<a href="#roadmap">Roadmap</a>
</p>

<img src="docs/zecmail/images/inbox.png" alt="ZecMail desktop inbox" width="100%">

<p><sub>Actual desktop screenshot from the early v0.1.0 alpha. Current interface may differ.</sub></p>

</div>

---

> [!IMPORTANT]
> ZecMail is software under active development and has not undergone an independent security audit. Use test wallets or small amounts only. The macOS installer is not Apple-notarized. Windows, Linux and Android automated builds have passed, but physical-device runtime validation remains pending. Android is a debug build; use test wallets only on Android. Read the security limitations before use.

## What is ZecMail?

ZecMail explores a different model for private communication: a cross-platform mailbox built on the shielded transaction capabilities of the Zecnero blockchain, with a self-custodial wallet at its core.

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
| 💻 | **Cross-platform application** | macOS ARM64, Windows x64, experimental Linux x64 and Android ARM64 builds. |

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
    U[ZecMail desktop and mobile UI] --> T[Tauri IPC / Rust commands]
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
| Desktop and mobile application | Tauri 2, Rust, HTML, CSS and JavaScript |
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
| Linux | Intel / AMD x64 | [AppImage](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_amd64.AppImage) / [DEB](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_amd64.deb) | Experimental Alpha |
| Android | ARM64 | [APK](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_android_arm64-debug.apk) | Experimental Debug Alpha |
| iOS | ARM64 | IPA | Planned |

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

### Android installation

<img src="https://img.shields.io/badge/Android-ARM64-3DDC84?style=flat-square&logo=android&logoColor=black">
<img src="https://img.shields.io/badge/STATUS-DEBUG%20ALPHA-FF681E?style=flat-square">

The first Android build targets ARM64 devices with
Android 7.0 or later (minimum SDK 24).

1. Download the [APK](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/ZecMail_0.1.1_android_arm64-debug.apk).
2. Download [SHA256SUMS-Android.txt](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/SHA256SUMS-Android.txt).
3. Verify the APK on your computer:

       shasum -a 256 -c SHA256SUMS-Android.txt

4. Transfer the APK to your Android device.
5. Open it and allow installation from the selected source if prompted.
6. Install ZecMail and create a new test wallet.

> [!WARNING]
> Android is an experimental debug build.
> Debugging and screenshots are permitted.
> Do not import wallets containing real funds.
> Actual device compatibility remains unverified.

[Android build record](https://github.com/wqy2706113/zecmail/actions/runs/50067530607)

### Linux installation

Linux x86_64 packages are available as experimental Public Alpha builds.

Download the appropriate package and [SHA256SUMS-Linux.txt](https://github.com/wqy2706113/zecmail/releases/download/zecmail-v0.1.1-windows-alpha.1/SHA256SUMS-Linux.txt) from the same release.

Verify the downloaded package before installation:

    sha256sum --ignore-missing -c SHA256SUMS-Linux.txt

**AppImage**

    chmod +x ZecMail_0.1.1_amd64.AppImage
    ./ZecMail_0.1.1_amd64.AppImage

**Debian / Ubuntu**

    sudo apt install ./ZecMail_0.1.1_amd64.deb

The packages were built on Ubuntu 22.04. AppImage may require FUSE support, depending on the distribution.

Automated Linux builds and package checksum verification have passed. Native Linux installation and runtime testing remain pending.

[Linux build workflow run](https://github.com/wqy2706113/zecmail/actions/runs/50052575560)

### First launch

Create a test wallet, back up the recovery phrase securely,
and choose your preferred interface language.

Never share private keys, recovery phrases or wallet passwords.

### Release provenance

The macOS, Windows and Linux v0.1.1 installers were built from
platform-specific source revisions.

| Platform | Source revision |
| :--- | :--- |
| macOS ARM64 | [b03f39f](https://github.com/wqy2706113/zecmail/commit/b03f39fd33ce8ec20044a0b3801f8393b292fafc) |
| Windows x64 | [7a71675](https://github.com/wqy2706113/zecmail/commit/7a7167581201f6d32031f9e63e5f45c4b4801399) |
| Linux x64 | [5ef1d08](https://github.com/wqy2706113/zecmail/commit/5ef1d08) |

Linux packages were built from the feat/linux-desktop branch.
See the release notes for platform-specific provenance.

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

The public blockchain still exposes information such as transaction IDs, fees, confirmation blocks and transaction structure. People holding relevant viewing keys may decrypt message contents. The chain is persistent; encryption does not provide a right to erase past transactions.

The independent HPKE message-encryption layer is **not active** in the current release transport. Do not interpret shielded memos as an additional HPKE layer or as a promise of forward secrecy. The application has not undergone an independent security audit.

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

Use the repository revisions pinned in the
[Windows build workflow](.github/workflows/windows-build.yml).

The workflow also preserves LF source line endings
and configures the curve25519-dalek serial backend
as a platform-specific security precaution.

Refer to the workflow for the complete tested configuration.
Do not omit its security-related compiler settings.

[Windows build status](https://github.com/wqy2706113/zecmail/actions/workflows/windows-build.yml)

### Linux x64 build

Experimental Linux AppImage and Debian packages are built
using Ubuntu 22.04 and Tauri 2.

Refer to the [Linux build workflow](https://github.com/wqy2706113/zecmail/blob/feat/linux-desktop/.github/workflows/linux-build.yml)
for pinned dependencies, toolchain versions and packaging instructions.

The Linux build workflow is currently maintained on the
feat/linux-desktop branch.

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

<div align="center">

<h3>Beyond private messaging.</h3>

<img src="https://img.shields.io/badge/NEXT-iOS-555555?style=for-the-badge&logo=apple">
<img src="https://img.shields.io/badge/PLANNED-COMMUNITY%20ALPHA-FF681E?style=for-the-badge">

</div>

### Cross-platform expansion

| Platform | Current milestone |
| :--- | :--- |
| macOS | ARM64 installer available |
| Windows | x64 installer available |
| Linux | Experimental AppImage and DEB available |
| Android | Experimental ARM64 Debug APK available |
| iOS | Experimental build planned |

### Community vision

The planned v0.2.0 Community Alpha explores decentralized
social interaction alongside private messaging.

| | Planned capability |
| :---: | :--- |
| 💬 | Public posts and community feed |
| ❤️ | Likes and bookmarks |
| 👥 | Profiles and following |
| 🔁 | Reposts and discovery |
| 🖼️ | IPFS-based image sharing |
| 💎 | Wallet-integrated tipping |

These capabilities are planned, not included in v0.1.1.

### Next milestones

- Android physical-device validation and production signing.
- iOS experimental build.
- Mobile interface refinement.
- Further privacy and security review.

### Existing development roadmap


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
- [x] Experimental Linux x64 AppImage and DEB packages
- [x] Linux automated build
- [x] SHA256 release checksums

### Current priorities

- [ ] Manual Windows runtime and interoperability validation
- [ ] Manual Linux installation, runtime and interoperability validation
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
- [ ] macOS Intel support
- [ ] Windows ARM64 support
- [ ] Additional message encryption and key-management evaluation
- [ ] HPKE transport after security and interoperability validation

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
