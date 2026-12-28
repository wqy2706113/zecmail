# Android CPU miner source

Zecmail builds the worker as a separate, foreground-only Android ARM64 process.
It is named `libzecmailminer.so` for the Android native library packaging convention.
It is a PIE executable, independent of the wallet's native library.
Opening a wallet does not authorize mining.

## Rebuild

On Ubuntu 24.04 x86-64, install Android NDK 28.2.13676358, CMake, Make, Perl,
GNU tar, curl and Python 3. Start from this directory and use an unused output path.

```sh
export NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
bash build.sh "$PWD/out"
```

From the corresponding source archive, the same command uses the included
sources without downloading them. Each archive includes these build scripts,
upstream source, dependency archives, notices and a file inventory. The separate
Android app source and packaging instructions are in the Zecmail release branch.
The build inspects the executable without launching it or connecting to a pool.

## Origins and changes

- [Zecnero's XMRig fork](https://gitlab.com/zecnero/xmrig-zecnero/-/tree/c0c92364c96a261e087752a66787feb4445cf0e1), upstream 6.26.0-zmr, GPL-3.0-or-later. The commit matches the project's pinned Zecnero build record. The Android source bundle omits the unrelated Windows driver. The upstream donation default remains zero.
- [libuv 1.53.0](https://dist.libuv.org/dist/v1.53.0/) and [OpenSSL 3.5.10](https://github.com/openssl/openssl/releases/tag/openssl-3.5.10) are statically linked. See the accompanying LICENSES.txt and source headers.
- Zecmail changes dated 2026-12-28 are provided under GPL-3.0-or-later. The adaptation removes standalone pthread and rt linkage on Android, sends plain log lines to a pipe and checks the parent process before and during every run. The wallet must provide the parent PID and a reviewed configuration in a private session directory. The worker exits on loss of that parent. No hash algorithm changes are applied.
- The Android build disables HTTP controls, GPU backends, MSR writes, embedded configuration and benchmark mode. It uses TLS-capable Stratum and write/execute separation for the upstream ARM64 JIT. The app remains responsible for explicit session approval, resource limits and stopping when no longer foregrounded.
