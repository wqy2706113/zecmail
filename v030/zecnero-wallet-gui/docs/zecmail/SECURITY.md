# Security Policy

## Native alpha.5 testing

Use disposable test profiles. [Mainnet consent](../MASQUERADE.md#native-alpha5) lasts for one unlocked wallet session for HPKE mail, one open dialog for private groups and one transfer for each encrypted attachment. Review the [privacy limits](PRIVACY.md#hpke) before testing. On-chain activity can incur real network fees. A leaked long-term mail key can expose earlier messages.

Use [Mainnet pins](../MASQUERADE.md#mainnet-pins) only after independently verifying the same treasury address on every client. Reservations and payments require separate approval and spend real ZMR. Placement is a participating-client rule and can be hidden by readers. The [single-device treasury](../MASQUERADE.md#mainnet-2-of-3-treasury) has no built-in address. Compromise of that device may expose multiple shares. The service simulator and group creation are free.

## v0.1.2 Community Alpha

- Board names are a [signed text convention](../ZSOCIAL1.md#forum-boards). Check the selected board, body and fee before approving. The client rejects a preview with an altered board tag. Authors choose their own board. A tag conveys no trust or proof of moderation.
- The [community rules](../COMMUNITY_RULES.md) describe acceptable use. Reports hide individual posts locally. Blocks apply to a social public key, and a user can create another key. No global enforcement or removal is implied.

- The dedicated public Orchard receiver has a globally known incoming viewing key. **Never send it funds.** The patched wallet accepts only zero-value public frames in the dedicated preview, spends Orchard notes, validates change and recovers every planned Orchard memo after proving. Ordinary dust restrictions remain in force.
- Each publication requires a one-use fee quote and affirmative approval. A previously authorized signed transaction may be retried by normal wallet recovery. If RPC delivery is unclear, inspect wallet history and wait for resolution before spending again.
- Readers verify the network, a contiguous header range, transaction Merkle roots and Ed25519 signatures. They rely on the configured node for consensus, availability and the canonical chain. A dishonest node can withhold events or invent a history. [Read the limitations](../CHAIN.md) before enabling this alpha.

Use disposable profiles and test wallets. The new protocol, relay, media decoder paths and payment UI have not received an independent security audit. Testing uses generated keys and synthetic payment results. Review [scope and limits](../../STATUS.md) before evaluating the build.

- The asset wallet must be unlocked and its backup acknowledged. Social signing uses a fresh random 32-byte seed per application profile and network. A separate social password derives a 32-byte key using Argon2id v1.3 with 64 MiB, three passes, one lane and a 16-byte random salt. Each write uses a new 24-byte XChaCha20-Poly1305 nonce and authenticates the network as additional data. Social seeds and derived keys are held in zeroizing buffers. WebView password strings and OS memory copies cannot be guaranteed erased.
- The app holds a separate writer lock, syncs a temporary file and replaces the vault. Unknown magic, corruption and incorrect passwords fail closed. Wallet lock clears the social session. In-flight HTTP requests may finish. A local attacker with write access can roll back an encrypted vault. Do not run simultaneous copies of one signing identity.
- The relay and client independently bound and verify signed events. Profile links are optional. Publishing mail requires the current wallet's own public card. A copied valid card or receiving address in someone else's profile does not prove control. Verify fingerprints and full addresses independently.
- Text enters the DOM as text nodes. Community does not embed HTML, remote scripts or external image URLs. Rust checks CIDs, limits decodes, strips metadata on new uploads and re-encodes display images. Sharing a copy preserves the original published bytes, including any metadata in content from other clients. The CSP allows image data URLs.
- Protect Kubo RPC on loopback. The managed Windows build checks the extracted executable against a pinned SHA-256, creates a new bearer credential at each start, restricts RPC methods and disables the HTTP gateway. Neither credentials nor the management endpoint are returned to the WebView. Treat the IPFS repository as private local data. The daemon runs as the desktop user and is not a security sandbox. Review [image sharing](../IPFS.md) before participating.
- Shielded tips reuse wallet previews. The user must confirm the exact preview. No tip receipt is a social event. After authorization, existing wallet logic may rebroadcast the same signed transaction. See [payment handling](../TIPPING.md).
- A malicious relay can withhold events, return incomplete history or exhaust a bounded local log. Key farms, denial of service, timing correlation and spam remain possible. Enforce proxy limits and monitor disk usage. See [relay operations](../RELAY.md).

## Historical v0.1.0 Public Alpha notes

The validation and advisory notes below describe the original build only.

## Security Model

- Locally controlled wallet keys.
- Encrypted wallet storage.
- Cryptographically signed messages.
- Orchard shielded transaction delivery.
- Encrypted contacts and outgoing mail archive.
- Transaction persistence before authorized broadcast.
- HTTPS requirements for non-loopback RPC connections.

## Validation

- 166 wallet-core tests passed.
- 55 desktop-client tests passed.
- Zero failures among executed tests.
- Three conditionally ignored tests.
- Manual installation and functional checks completed.
- Dependency vulnerability assessment completed.
- Git secret scans completed.

These checks are not an independent security audit.

## Dependency Advisory

RUSTSEC-2026-0620 remains reported for curve25519-dalek 4.1.3.

The advisory concerns the x86_64 AVX-512 backend.
The ARM64 target does not use that backend.
The X25519 multiplication path is also unaffected
according to the advisory.

Other dependency warnings remain under review.

## Reporting

Use GitHub private vulnerability reporting when available.

Never disclose private keys, recovery phrases, passwords
or sensitive wallet files in public issues.

## Limitations

No independent security audit or Apple notarization
has been completed. Use disposable wallets and test funds only.
