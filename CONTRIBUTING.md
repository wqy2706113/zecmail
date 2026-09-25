# Contributing to zecnero-wallet-gui

Thanks for helping. This page covers what a change needs before it can be merged.

## Where things go

Issues and merge requests go to <https://gitlab.com/zecnero/zecnero-wallet-gui>. For anything larger than a small fix, open an issue first so the approach can be agreed before you write code. Keep each merge request to one logical change.

## Signed commits

Every commit must be signed with a GPG or SSH key that is linked to your GitLab account. Unsigned commits are not merged.

```bash
git commit -S
```

To sign by default, set `git config commit.gpgsign true` (for SSH signing, also `git config gpg.format ssh` and `git config user.signingkey <path-to-public-key>`).

## Commit messages

History here uses a short sentence-case summary, sometimes prefixed with the area it touches, for example `Per-key import sweep and shield, scan progress, Sapling receive QR` or `STATUS: v2.2 results with a fresh Sapling params download`. Keep the summary under about 72 characters and explain the why in the body.

## Building and testing

This is a Tauri desktop app: the Rust side is in `src-tauri/`, the UI in `ui/`. It depends on [zecnero-wallet](https://gitlab.com/zecnero/zecnero-wallet) and zecnerod's vendored `zcash_protocol` by path, so check out `zecnero-wallet` and `zecnerod` next to this repository.

The Windows build is cross-compiled from Linux:

```bash
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --target x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu --features custom-protocol
```

`STATUS.md` records the current results and known open issues.

## Security issues

Do not open a public issue or merge request for a vulnerability. Email **security@zecnero.org** instead, with enough detail to reproduce it. You can encrypt the report with the project's PGP key, which is published on zecnero.org.

## License

Licensed under either the Apache License 2.0 or the MIT license, at your option (`license = "MIT OR Apache-2.0"` in `Cargo.toml` of `src-tauri/`; there is no separate LICENSE file in this repository yet), matching zecnerod. Contributions are accepted under the same terms.
