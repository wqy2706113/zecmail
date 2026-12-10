#!/usr/bin/env bash
# Builds the Android APK (arm64-v8a for phones, x86_64 for Chromebooks and the emulator):
#
#   tools/build-android.sh debug [cargo arguments]   debug-signed, for tests
#   tools/build-android.sh release                   unsigned, for signing with the release key
#
# Needs JAVA_HOME (JDK 17), ANDROID_HOME (platform 36, build-tools 35), NDK_HOME (NDK 28.2.13676358), the Rust
# targets aarch64-linux-android and x86_64-linux-android, and tauri-cli 2.11.5 from `cargo install --locked`.
# The source layout is the one Cargo.toml expects: zecnero-wallet-gui, zecnero-wallet and zecnerod/vendor side by side.
#
# Two builds of the same commit from the same source path give the same APK (the same debug key, for debug):
# paths are remapped to fixed names, and the build fails if the APK holds this machine's home folder. Cargo hashes
# the path of the wallet library and the vendored crate into crate metadata, so the source path must match.
#
# Debug takes extra cargo arguments, e.g. --config 'profile.dev.package.wry.debug-assertions=true' for WebView
# debugging in automated tests. Release takes none, refuses the placeholder Mainnet node (settings.rs) unless
# ZECNERO_ALLOW_PLACEHOLDER=1 (a preview, never to be signed), and checks that the APK is not debuggable and has
# no WebView debugging.
set -euo pipefail

mode=${1:-}
case "$mode" in
  debug) shift ;;
  release)
    shift
    [ $# = 0 ] || { echo "release builds take no extra cargo arguments" >&2; exit 2; }
    ;;
  *) echo "usage: $0 debug [cargo arguments] | $0 release" >&2; exit 2 ;;
esac

cd "$(dirname "$0")/../src-tauri"
root=$(cd ../.. && pwd)
target=${CARGO_TARGET_DIR:-$PWD/target}
mkdir -p "$target"
target=$(cd "$target" && pwd)
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}

placeholder_ok=${ZECNERO_ALLOW_PLACEHOLDER:-0}
if [ "$mode" = release ] && [ "$placeholder_ok" != 1 ] && grep -q '^const MOBILE_MAINNET_NODE_URL: &str = "[^"]*\.invalid"' src/settings.rs; then
  echo "the Mainnet node in src/settings.rs is still the placeholder" >&2
  exit 1
fi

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
if [ "$mode" = debug ]; then
  cargo tauri android build --debug --apk --target x86_64 aarch64 -- --locked "$@"
  apk=gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
else
  cargo tauri android build --apk --target x86_64 aarch64 -- --locked
  apk=gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk
fi
[ "$(sha256sum Cargo.lock)" = "$lock" ] || { echo "Cargo.lock changed during the build" >&2; exit 1; }

n=$(unzip -p $apk | grep -a -c "$HOME/" || true)
[ "$n" = 0 ] || { echo "the APK holds $n lines with this machine's home folder" >&2; exit 1; }
if [ "$mode" = release ]; then
  n=$(unzip -p $apk 'lib/*' | grep -a -c setWebContentsDebuggingEnabled || true)
  [ "$n" = 0 ] || { echo "the release libraries hold WebView debugging" >&2; exit 1; }
  n=$(unzip -p $apk 'lib/*' | grep -a -c 'zecnero\.invalid' || true)
  [ "$n" = 0 ] || [ "$placeholder_ok" = 1 ] || { echo "the release libraries hold the placeholder node" >&2; exit 1; }
  aapt2=$(ls -d "$ANDROID_HOME"/build-tools/*/aapt2 | tail -1)
  if "$aapt2" dump xmltree --file AndroidManifest.xml $apk | grep -q 'android:debuggable.*=true'; then
    echo "the release APK is debuggable" >&2
    exit 1
  fi
fi
sha256sum $apk
