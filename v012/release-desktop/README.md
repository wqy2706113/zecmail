# ZecMail V2 desktop builds

Keep `release-desktop/`, `zecnero-wallet-gui/`, `zecnero-wallet/` and `zecnerod/` alongside one another. Run commands from their common parent. Use the V2 wallet and GUI from the same checkout, including `src/wallet/atomic.rs`, the GUI Cargo lockfile, and the node's vendored `zcash_protocol`. No running node, wallet, Tauri CLI, JavaScript toolchain or Kubo executable is needed to package the app.

The workflow in `desktop.yml` can be placed under `.github/workflows/` in that combined repository. It builds three independent targets when manually dispatched. It only attaches the packages to Actions when `upload_packages` is selected. It always attaches checksums and build records. It does not publish a release.

## Prepare the checkout

The original desktop entry point probes Microsoft WebView2 on every desktop platform and exits with Windows installation advice if the probe fails. The included patch restricts that probe to Windows. Apply it once for a local build. The workflow performs this step in its disposable checkout.

```sh
if ! git apply --reverse --check release-desktop/windows-webview2.patch 2>/dev/null
then
  git apply --check release-desktop/windows-webview2.patch &&
  git apply release-desktop/windows-webview2.patch
fi
```

Use Python 3.9 or newer and rustup. The following Rust version matches the source's existing Windows workflow. The first build needs Cargo's locked dependency sources. After caching them, use `--offline` to prohibit Cargo downloads.

## macOS

Use a Mac with Xcode command line tools. The target is selected explicitly, so both builds can run on the same host.

```sh
export RUSTUP_TOOLCHAIN=1.99.1
rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal
rustup target add aarch64-apple-darwin x86_64-apple-darwin
python3 -B release-desktop/package.py macos-arm64
python3 -B release-desktop/package.py macos-intel
```

Each build produces an `.app.zip` and a compressed `.dmg` with an Applications shortcut. Add `--no-dmg` to produce just the ZIP. Build metadata requests a macOS 11.0 deployment target. Test on each supported OS and architecture before advertising compatibility. The packager checks Mach-O architecture and linked libraries, signs the app ad hoc, verifies the signature again after unpacking the ZIP, and verifies the disk image.

The included ad hoc signature provides no publisher identity. These files are for internal testing. A release intended for public distribution should use a Developer ID signature and Apple notarization. Gatekeeper can block downloaded test builds.

## Linux

Use a native amd64 Ubuntu 24.04 build host. A different base can produce different library version requirements. For public packaging, set `DEB_MAINTAINER` to the actual maintainer's name and email address. The local default uses a reserved invalid address.

```sh
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  build-essential pkg-config binutils dpkg-dev desktop-file-utils \
  libssl-dev libgtk-3-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev
export RUSTUP_TOOLCHAIN=1.99.1
rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal --target x86_64-unknown-linux-gnu
python3 -B release-desktop/package.py linux-amd64
```

The unsigned `.deb` provides `/usr/bin/zecmail`, a launcher, icons and license texts. Its declared shared-library dependencies are generated from the release executable using `dpkg-shlibdeps`. The packager checks the ELF architecture, validates the desktop entry, reopens the package and compares its binary with the build result. An Ubuntu 24.04 build may require newer libraries than older Debian or Ubuntu editions provide.

## Outputs and limits

Look in `dist/` or pass `--out PATH`. Each target includes a build record and a SHA-256 checksum file. To verify the files, run `shasum -a 256 -c ZecMail-*.sha256` on macOS or `sha256sum -c ZecMail-*.sha256` on Linux inside the output directory. Checksums should come from a trusted source.

The scripts build only the desktop binary with Cargo's locked graph and the `standalone-alpha` feature, which embeds the existing UI through `custom-protocol`. They verify that the wallet and patched protocol crates resolve to the intended sibling directories. Windows ACL setup, Windows system-proxy discovery and the Windows-only bundled IPFS node do not run on these platforms. The Unix app uses the Tauri configuration directory for `app.zecmail.desktop`, with wallets under `wallets/` unless explicitly overridden. External IPFS configuration remains available.

Packaging checks do not launch the wallet. Before distributing a build, use a disposable OS profile to verify startup, UI, wallet setup, community history, connectivity and V2 Regtest settlement on each intended architecture. No mainnet payment is required.
