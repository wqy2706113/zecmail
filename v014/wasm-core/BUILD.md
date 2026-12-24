# Auditing the browser builds

Run `bash wasm-core/ci.sh` from a clean version directory on Ubuntu 24.04 with rustup, clang-18, llvm-18, Python 3.11 or newer, and Node.js 22 or newer. The command installs Rust 1.99.1 with the wasm32 target, builds wasm-bindgen-cli 0.2.128 with its locked dependencies and fetches the crates listed in [Cargo.lock](build/Cargo.lock). Cargo then runs offline. CI expects no prebuilt WASM or JavaScript glue in the source tree.

1. [prepare.py](prepare.py) regenerates the browser subset from the sibling native sources. CI compares the results to the reviewable Rust files and manifest. When editing native code, rerun `python3 -I -B wasm-core/prepare.py` and review the generated changes before committing.
2. [build.py](build.py) compiles the [web API](../wasm-api/src/lib.rs) and wallet for `wasm32-unknown-unknown` with `cargo build --release --locked`. It prints SHA-256 hashes of the new module and binding code. The build and package directories are temporary and independent of previously compiled outputs.
3. A native [test fixture](../wasm-api/tests/native/fixture.rs) constructs a synthetic note. The [offline test](../wasm-api/tests/smoke.cjs) checks wallet recovery, transaction and mail previews, approval, signing, pending records and recovery after reloading. Transport tests use in-memory responses.
4. Both [Viewer](../release-web/build.cjs) and [Web](../web-wallet/build.cjs) package this build's outputs. [verify-bundle.cjs](verify-bundle.cjs) compares the unpacked module and complete worker code with their inputs, and checks the copy of Viewer inside Web. The two resulting HTML files are under `dist/`.

For a local comparison with downloaded HTML files, compile fresh outputs with the matching toolchain and run `node wasm-core/verify-bundle.cjs path/to/pkg Viewer.html Web.html`. Different operating systems, compiler versions and C toolchains may produce different bytes. The comparison checks the modules and workers. Verify the signed release manifest separately to authenticate the full files.

The [browser RPC budget](../release-web/RPC-BUDGET.md) covers node choice, request counts and the independent wallet protection scan.
