# Build ZecMail from Source

For this alpha keep the checked-out source tree and follow the [native test guide](../MASQUERADE.md#test-commands) and [Android ARM64 instructions](../../../release-android/README.zh-CN.md). The fixed GUI tag below describes a previous macOS build.

## Target

Apple Silicon macOS (aarch64-apple-darwin).

Tested toolchain:
- Rust 1.99.1
- Tauri CLI 2.13.1
- macOS Command Line Tools

## Source Repositories

The sibling directory layout is required by the
relative Cargo dependencies.

    mkdir ZecMail
    cd ZecMail

    git clone https://gitlab.com/zecnero/zecnerod.git zecnerod
    git clone https://github.com/wqy2706113/zecmail-wallet.git zecnero-wallet
    git clone https://github.com/wqy2706113/zecmail.git zecnero-wallet-gui

## Fixed Source Versions

    git -C zecnerod checkout --detach e5301a84218ff293fc4a1b89056e58bb61963d7c

    git -C zecnero-wallet checkout --detach 076f07b21201b48ffe20de1131d86504cada809f

    git -C zecnero-wallet-gui checkout --detach zecmail-v0.1.1-alpha.1

## Build Tools

    xcode-select --install
    cargo install tauri-cli --version 2.13.1 --locked

## Tests

    cd zecnero-wallet
    cargo test --locked --lib

    cd ../zecnero-wallet-gui/src-tauri
    cargo test --locked --features custom-protocol

## Build

    cd ..
    cargo tauri build --target aarch64-apple-darwin --bundles app,dmg --features custom-protocol -- --locked

Output directory:

    src-tauri/target/aarch64-apple-darwin/release/bundle/

Source builds are not guaranteed to be byte-for-byte
identical to distributed packages.

Developer ID signing and Apple notarization require
separate credentials and release procedures.
