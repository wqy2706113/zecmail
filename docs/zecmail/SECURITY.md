# Security Policy

ZecMail v0.1.0 Public Alpha is experimental software.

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
has been completed. Use test funds or small amounts only.
