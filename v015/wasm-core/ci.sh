#!/usr/bin/env bash
# Run from a clean Linux source tree. Inputs are the native wallet, wasm-api,
# the generator, the local path dependencies and the committed Cargo.lock.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -e wasm-core/pkg/zecmail.js || -e wasm-core/pkg/zecmail_bg.wasm || -L wasm-core/pkg ]]; then
  echo 'Refusing a prebuilt browser package. Use a clean source checkout.' >&2
  exit 1
fi

scratch="$(mktemp -d "${RUNNER_TEMP:-/tmp}/zecmail-web.XXXXXXXX")"
manifest=wasm-core/build/Cargo.toml
export RUSTUP_TOOLCHAIN=1.99.1
rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal --target wasm32-unknown-unknown
export CC_wasm32_unknown_unknown="$(command -v clang-18 || command -v clang)"
export AR_wasm32_unknown_unknown="$(command -v llvm-ar-18 || command -v llvm-ar)"
"$CC_wasm32_unknown_unknown" --version
"$AR_wasm32_unknown_unknown" --version
rustc --version
node --version
python3 --version
cargo install --locked --version '=0.2.128' --root "$scratch/tools" wasm-bindgen-cli
export PATH="$scratch/tools/bin:$PATH"
wasm-bindgen --version

# Require the reviewable generated Rust subset to match the native sources.
# A source archive works too. No git history or binary artifacts are needed.
sha256sum wasm-core/src/*.rs "$manifest" > "$scratch/reviewed"
python3 -I -B wasm-core/prepare.py
sha256sum wasm-core/src/*.rs "$manifest" | diff -u "$scratch/reviewed" -
sha256sum wasm-core/build/Cargo.lock
host="$(rustc -vV | awk '/^host:/{print $2}')"
cargo fetch --locked --manifest-path "$manifest" --target wasm32-unknown-unknown --target "$host"
export CARGO_NET_OFFLINE=true
python3 -I -B wasm-core/build.py --offline --target-dir "$scratch/target" --out-dir "$scratch/pkg"

# Generate one test note natively. The browser signer must spend, sign,
# recover and re-read both kinds of transaction with network access blocked.
RUSTFLAGS='--cfg curve25519_dalek_backend="serial"' cargo build --offline --locked \
  --manifest-path "$manifest" --target-dir "$scratch/target" --example synthetic-note
node wasm-api/tests/smoke.cjs "$scratch/pkg" "$scratch/target/debug/examples/synthetic-note"
node --test release-web/history-worker.test.cjs release-web/pictures.test.cjs web-wallet/rpc.test.cjs

version="$(python3 -I -c 'import tomllib; print(tomllib.load(open("wasm-api/Cargo.toml","rb"))["package"]["version"])')"
prefix="dist/Zecmail-Masquerade-$version"
node release-web/build.cjs - "$prefix-Viewer.html" "$scratch/pkg"
node web-wallet/build.cjs "$prefix-Viewer.html" "$prefix-Web.html" "$scratch/pkg"
node wasm-core/verify-bundle.cjs "$scratch/pkg" "$prefix-Viewer.html" "$prefix-Web.html"
sha256sum "$prefix-Viewer.html" "$prefix-Web.html"
