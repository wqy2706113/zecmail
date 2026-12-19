# ZecMail browser core

Place `wasm-core`, `wasm-api`, `zecnero-wallet`, `zecnero-wallet-gui` and `zecnerod` under the same parent. The two files in `pkg/` are the existing browser payload. Regenerate them after any wallet, protocol or API change.

## Rebuild

Use Python 3.10+, Rust 1.99.1, LLVM Clang with WebAssembly support, llvm-ar and the matching wasm-bindgen CLI. Keep `build/Cargo.lock` and `build/Cargo.toml` under version control. From the common parent run these commands in a shell configured for Rust 1.99.1.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.128 --locked
python3 -B wasm-core/build.py
node wasm-api/tests/smoke.cjs wasm-core/pkg
```

On Windows use `python` instead of `python3`. Point `CC_wasm32_unknown_unknown` and `AR_wasm32_unknown_unknown` at a Clang and LLVM archiver if they are absent from PATH. The supplied package was built using Rust 1.99.1 on Windows, the LLVM frontend from Zig 0.14.1 targeting wasm32-unknown-unknown and wasm-bindgen 0.2.128. For an already populated Cargo cache, pass `--offline`. Different host tools and source paths may result in different byte hashes.

The generator copies the in-memory wallet primitives, derives a single-threaded scanner from the existing implementation and uses the GUI transaction-root check. It removes native storage, networking, automatic downloads, threaded prefetch and Sapling proving. Ordinary Orchard transactions use the original builder and output verification. The browser API supplies the checkpoint and raw blocks and owns the session. It remains dependent on trustworthy chain data. The scanner checks block linkage, transaction roots and the provided tree roots. It does not run a full consensus node.

Supply the generated classic script and WebAssembly bytes to an isolated dedicated Worker. Initialize with `await wasm_bindgen({module_or_path: bytes})`, then call `wasm_bindgen.dispatch(JSON.stringify(request))`. A secure random source through Web Crypto is required. The module has no filesystem or network imports. The JavaScript host is responsible for encrypted storage, user approval and network requests.

The public community reader is a separate export in the same module. Use `wasm_bindgen.read_block(JSON.stringify({height, raw}))` in a dedicated reader worker without opening a wallet. The generator reuses the GUI's block decoder, profile validation and signed-event checks through its sibling `social` crate. See `../wasm-api/README.md` for input validation, chain anchoring and offline tests.
