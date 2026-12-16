# Changelog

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
