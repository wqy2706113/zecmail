# Desktop full node inputs

The [official Mainnet release](https://zecnero.org/mainnet) provides a Linux x86_64 executable. The Mac builds use the [upstream commit](https://gitlab.com/zecnero/zecnerod/-/tree/bcb88b44054427dd4f5ee9396c784ccb0c33e8cb) identified in [its signed build information](upstream/BUILD-INFO.txt). The publisher signs the resulting application downloads separately.

## Verify before building

From the release source directory, with Python 3.10+, GnuPG and gpgv installed, run this in a clean workspace.

```sh
python3 -I -B release-desktop/node/prepare.py verify
```

Compare the upstream key fingerprint `FFFC8AC02BF7B4B450B43B1F653209A344E75767` against the project’s independent publication. The verifier uses a temporary, isolated keyring, verifies the detached signature and checks that the signed manifest covers the expected release, build information and Linux archive. All build jobs compare these inputs to pinned hashes.

## Prepare an executable

Each output path must be new. The script writes a companion `zecnerod.sha256` and exports the full path and executable digest into `GITHUB_ENV` for subsequent steps. Locally, set `ZECMAIL_NODE_BIN` and `ZECMAIL_NODE_SHA256` to the corresponding values before building the GUI.

```sh
python3 -I -B release-desktop/node/prepare.py linux-x86_64 --out "$RUNNER_TEMP/node/zecnerod"
```

Use the same Linux output for Windows x64 with a compatible WSL 2 distribution. The official binary requires glibc 2.34 or newer, libstdc++ and libgcc. To stage a previously downloaded archive without network access, add `--linux-archive /path/to/zecnerod-linux-x86_64.tar.xz`. The same archive and executable checks apply.

Build on native macOS runners using the matching target. Set `PLATFORM` to `macos-arm64` or `macos-intel`. Git, Xcode command line tools, CMake, rustup and internet access to the pinned sources and dependencies are required.

```sh
python3 -I -B release-desktop/node/prepare.py "$PLATFORM" --out "$RUNNER_TEMP/node/zecnerod"
```

The build checks the source commit, tree, version and Cargo lockfile. It fetches dependencies from the lockfile, then builds offline with the upstream Mainnet release checks enabled. macOS binaries are ad hoc signed. The script checks the CPU, dynamic dependencies and code signature and runs `--version` and `check-config` on a native host. These checks do not exercise live block synchronization.

Within the same trusted CI run, the packaging job can import the two files from the producer job using `--import-binary /download/path/zecnerod`. The adjacent digest detects transfer errors. It cannot identify a trusted producer on its own. Pin the workflow run and source revision, and check the artifact digest when importing between runs. Do not re-sign or strip the node after the final digest is recorded.

## Maintenance

Ship the [software notices](NOTICE.txt) with the application. Preserve the upstream end-of-support checks. Version 1.0.1 estimates the Mainnet release at block 0 and [warns at 91 days of blocks, stopping after 105](https://gitlab.com/zecnero/zecnerod/-/blob/bcb88b44054427dd4f5ee9396c784ccb0c33e8cb/zebrad/src/components/sync/end_of_support.rs). Plan an upgrade ahead of that height. The trigger depends on chain progress, not the calendar alone.

When upgrading, independently verify the new upstream key and signed release, refresh the five original files under `upstream/`, review the source and dependency changes, update the pins, and rebuild on all architectures. Keep secrets, live chain databases and RPC cookies out of build inputs.
