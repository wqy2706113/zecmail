#!/usr/bin/env bash
# Builds the Android debug APK (arm64-v8a for phones, x86_64 for the emulator), Testnet and Regtest only.
#
# Needs JAVA_HOME (JDK 17), ANDROID_HOME (platform 36, build-tools 35), NDK_HOME (NDK 28.2.13676358), the Rust
# targets aarch64-linux-android and x86_64-linux-android, and tauri-cli 2.11.5 from `cargo install --locked`.
# The source layout is the one Cargo.toml expects: zecnero-wallet-gui, zecnero-wallet and zecnerod/vendor side by side.
#
# Two builds of the same commit, with the same arguments and the same debug key, give the same APK: paths are
# remapped to fixed names, and the APK fails the build if it holds this machine's home folder. Optional:
#   ZECNERO_MOBILE_NODE_URL   the fresh-install Testnet node (settings.rs); without it, the public node
#   extra arguments           passed to cargo, e.g. --config 'profile.dev.package.wry.debug-assertions=true'
#                             for WebView debugging in automated tests
set -euo pipefail

cd "$(dirname "$0")/../src-tauri"
root=$(cd ../.. && pwd)
target=${CARGO_TARGET_DIR:-$PWD/target}
mkdir -p "$target"
target=$(cd "$target" && pwd)
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}

for t in aarch64-linux-android x86_64-linux-android; do
  src=$(cargo tree --locked --target $t -i zcash_protocol --prefix none --depth 0)
  case "$src" in
    "zcash_protocol v0.10.1 ($root/zecnerod/vendor/zcash_protocol)") ;;
    *) echo "$t links $src, not zecnerod's vendored zcash_protocol" >&2; exit 1 ;;
  esac
done

# A debug APK with optimized Rust: an unoptimized Orchard prover takes minutes per send.
export CARGO_PROFILE_DEV_OPT_LEVEL=3 CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false CARGO_PROFILE_DEV_OVERFLOW_CHECKS=false
# Panic messages and C asserts carry source paths. The last matching map wins, so the general one comes first.
maps=("$HOME=/home" "$root=/src" "$cargo_home=/cargo" "$rustup_home=/rustup" "$target=/target")
rustflags="-Clink-arg=-landroid -Clink-arg=-llog -Clink-arg=-lOpenSLES"
cflags=""
for m in "${maps[@]}"; do
  rustflags+=" --remap-path-prefix=$m"
  cflags+=" -ffile-prefix-map=$m"
done
# RUSTFLAGS replaces the per-target flags tauri-cli 2.11.5 sets, so its three link args are repeated here.
export RUSTFLAGS=$rustflags CFLAGS=$cflags CXXFLAGS=$cflags

lock=$(sha256sum Cargo.lock)
cargo tauri android build --debug --apk --target x86_64 aarch64 -- --locked "$@"
[ "$(sha256sum Cargo.lock)" = "$lock" ] || { echo "Cargo.lock changed during the build" >&2; exit 1; }

apk=gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
n=$(unzip -p $apk | grep -a -c "$HOME/" || true)
[ "$n" = 0 ] || { echo "the APK holds $n lines with this machine's home folder" >&2; exit 1; }
sha256sum $apk
