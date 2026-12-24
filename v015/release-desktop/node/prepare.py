#!/usr/bin/env python3
"""Prepare the verified Zecnerod companion for the desktop build (Python 3.10+)."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import socket
import struct
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parent
INFO = ROOT / "upstream"
VERSION = "1.0.1"
RELEASE = f"mainnet-v{VERSION}"
KEY = "FFFC8AC02BF7B4B450B43B1F653209A344E75767"
PINS = {
    "zecnero.asc": "4db23f85cceeaa7a532c607416ed79f161f888d2b77ee52df2033fbb8970ee22",
    "SHA256SUMS": "743fb20fddb526a8492805c6b218c269e7ef29c6c3e00b95aaa6e009ef899ffa",
    "SHA256SUMS.asc": "c2452b47babe10f2536ff848edf069b61d0cd2bfdfdf30497a5618d65bd99ff1",
}
ARCHIVE = "zecnerod-linux-x86_64.tar.xz"
LINUX_ARCHIVE_SHA = "47cf9d6607f1cf8527c65702eaa17561309aa537cbff88b7778c1d7527b83f12"
LINUX_SHA = "8e1065ce1127da8c0a6a58ab39689b6be1d566f8a3780d4f5482e3be37a49422"
SOURCE = "https://gitlab.com/zecnero/zecnerod.git"
COMMIT = "bcb88b44054427dd4f5ee9396c784ccb0c33e8cb"
TREE = "539d48bc807354b626b40dafa7ec0276b9d9fde1"
LOCK = "16c93281653462242d73a84a5ed50d4482f1461d5a77ee5122eba7ed57c81772"
RUST = "1.91.0"
MACS = {"macos-arm64": ("arm64", "aarch64-apple-darwin", 0x100000c),
        "macos-intel": ("x86_64", "x86_64-apple-darwin", 0x1000007)}


def require(condition, reason):
    if not condition:
        raise SystemExit("Zecnerod: " + reason)


def sha(path):
    require(path.is_file() and not path.is_symlink(), f"expected a regular file at {path}")
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run(*args, capture=False, **kwargs):
    p = subprocess.run([str(s) for s in args], check=True, text=True,
                       stdout=subprocess.PIPE if capture else None, **kwargs)
    return p.stdout.strip() if capture else None


def verify_records():
    for name, expected in PINS.items():
        require(sha(INFO / name) == expected, f"incorrect {name} digest")
    signed = {}
    for line in (INFO / "SHA256SUMS").read_text(encoding="ascii").splitlines():
        digest, name = line.split("  ", 1)
        require(re.fullmatch("[a-f0-9]{64}", digest) and name not in signed,
                "ambiguous signed checksums")
        signed[name] = digest
    for name in ("BUILD-INFO.txt", "RELEASE"):
        require(sha(INFO / name) == signed[name], f"wrong upstream {name}")
    require((INFO / "RELEASE").read_text().strip() == RELEASE, "wrong release label")
    lines = (INFO / "BUILD-INFO.txt").read_text().splitlines()
    require(lines[0] == "Zecnero " + RELEASE and
            next(x for x in lines if x.startswith("zecnerod commit:")).split()[-1] == COMMIT and
            ["zecnerod", LINUX_SHA, "zecnerod", VERSION] in [x.split() for x in lines] and
            signed[ARCHIVE] == LINUX_ARCHIVE_SHA, "pin mismatch with signed build information")


def verify_signature():
    # The verification job runs once per source revision on Ubuntu. Platform
    # jobs separately check the same public key, signature and manifest bytes.
    with tempfile.TemporaryDirectory() as td:
        opts = ["gpg", "--no-options", "--homedir", td, "--batch", "--no-tty",
                "--no-auto-key-retrieve", "--no-auto-check-trustdb", "--no-autostart"]
        run(*opts, "--import", "zecnero.asc", cwd=INFO)
        status = run(*opts, "--status-fd=1", "--verify", "SHA256SUMS.asc", "SHA256SUMS",
                     cwd=INFO, capture=True)
        fingerprints = [s.split()[2] for s in status.splitlines()
                        if s.startswith("[GNUPG:] VALIDSIG ")]
        require(fingerprints == [KEY] and not any(
            flag in status for flag in ("EXPKEYSIG", "EXPSIG", "REVKEYSIG", "BADSIG", "ERRSIG")),
            "unexpected release signature")
    print(f"Verified {RELEASE} release key {KEY}", flush=True)


def obtain_linux(tmp, local):
    archive = local or (tmp / ARCHIVE)
    if local is None:
        run("curl", "-q", "-fsSL", "--proto", "=https", "--proto-redir", "=https",
            "--max-filesize", "100000000", "--retry", "3", "--connect-timeout", "20",
            "--max-time", "600", "-o", archive,
            f"https://downloads.zecnero.org/{RELEASE}/{ARCHIVE}")
    require(sha(archive) == LINUX_ARCHIVE_SHA, "wrong upstream Linux archive")
    binary = tmp / "zecnerod"
    with tarfile.open(archive, mode="r:xz") as tar:
        entries = tar.getmembers()
        require(len(entries) == 1 and entries[0].name == "zecnerod" and entries[0].isfile()
                and entries[0].size == 83081664, "unexpected Linux archive layout")
        with tar.extractfile(entries[0]) as src, binary.open("xb") as dest:
            shutil.copyfileobj(src, dest)
    require(sha(binary) == LINUX_SHA, "wrong upstream Linux executable")
    with binary.open("rb") as f:
        h = f.read(20)
    require(h[:6] == b"\x7fELF\x02\x01" and h[18:20] == b"\x3e\x00", "not ELF x86_64")
    return binary


def mac_source(tmp):
    source = tmp / "zecnerod-src"
    run("git", "init", "-q", source)
    run("git", "-c", "credential.helper=", "fetch", "--no-tags", "--depth=1",
        SOURCE, COMMIT, cwd=source)
    run("git", "-c", "core.autocrlf=false", "checkout", "--detach", COMMIT, cwd=source)
    check_source(source)
    return source


def check_source(source):
    require(run("git", "rev-parse", "HEAD", cwd=source, capture=True) == COMMIT and
            run("git", "rev-parse", "HEAD^{tree}", cwd=source, capture=True) == TREE and
            sha(source / "Cargo.lock") == LOCK and
            (source / "ZECNERO_VERSION").read_text().strip() == VERSION,
            "source metadata mismatch")
    run("git", "diff", "--no-ext-diff", "--quiet", "HEAD", "--", cwd=source)


def build_mac(tmp, label):
    arch, target, _ = MACS[label]
    require(sys.platform == "darwin" and platform.machine() == arch,
            f"build {label} on a native {arch} macOS runner")
    source = mac_source(tmp)
    clang = Path(run("xcrun", "--find", "clang", capture=True))
    env = dict(os.environ, RUSTUP_TOOLCHAIN=RUST, CARGO_TARGET_DIR=str(tmp / "build"),
               CARGO_INCREMENTAL="0", CARGO_PROFILE_RELEASE_LTO="off",
               CARGO_PROFILE_RELEASE_DEBUG="0", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16",
               CARGO_PROFILE_RELEASE_STRIP="debuginfo", CARGO_NET_GIT_FETCH_WITH_CLI="true",
               CMAKE_POLICY_VERSION_MINIMUM="3.5", MACOSX_DEPLOYMENT_TARGET="11.0",
               SDKROOT=run("xcrun", "--sdk", "macosx", "--show-sdk-path", capture=True),
               CC=str(clang), CXX=run("xcrun", "--find", "clang++", capture=True),
               LIBCLANG_PATH=str(clang.parent.parent / "lib"), LIBZ_SYS_STATIC="1",
               CARGO_BUILD_JOBS="3", PKG_CONFIG="/usr/bin/false")
    run("cmake", "--version")
    run("rustup", "toolchain", "install", RUST, "--profile", "minimal",
        "--target", target, "--no-self-update", cwd=source, env=env)
    run("rustc", "-vV", cwd=source, env=env)
    run("cargo", "fetch", "--locked", "--target", target, cwd=source, env=env)
    env["CARGO_NET_OFFLINE"] = "true"
    # mainnet-release checks upstream genesis, seed hosts and end of support.
    # The node does not need optional telemetry, metrics or a progress bar.
    run("cargo", "build", "--frozen", "--release", "--target", target, "--package", "zebrad",
        "--bin", "zecnerod", "--no-default-features", "--features",
        "mainnet-release,release_max_level_info", cwd=source, env=env)
    check_source(source)
    binary = tmp / "build" / target / "release" / "zecnerod"
    run("codesign", "--force", "--sign", "-", "--timestamp=none",
        "--identifier", "app.zecmail.masquerade.zecnerod", binary)
    return binary


def import_mac(path):
    require(path.name == "zecnerod", "unexpected node artifact name")
    digest = sha(path)
    require(path.with_suffix(".sha256").read_text(encoding="ascii") ==
            digest + "  zecnerod\n", "macOS artifact SHA256 mismatch")
    return path


def check_mac(path, label):
    arch, _, cpu = MACS[label]
    with path.open("rb") as f:
        header = f.read(16)
    require(len(header) == 16 and struct.unpack_from("<II", header) == (0xfeedfacf, cpu) and
            struct.unpack_from("<I", header, 12)[0] == 2, "wrong Mach-O architecture or file type")
    require(sys.platform == "darwin", "only validate Mac artifacts on macOS")
    require(run("lipo", "-archs", path, capture=True) == arch, "wrong lipo architecture")
    deps = run("otool", "-L", path, capture=True).splitlines()[1:]
    require(deps and all(s.strip().startswith(("/usr/lib/", "/System/Library/")) for s in deps),
            "non-system or missing dynamic dependency list: " + repr(deps))
    run("codesign", "--verify", "--strict", "--verbose=2", path)


def smoke(binary, tmp):
    # check-config briefly binds the ports. It never starts P2P, a miner or a chain scan.
    data = json.dumps(str(tmp), ensure_ascii=False)
    with socket.socket() as p2p, socket.socket() as rpc:
        for s in (p2p, rpc):
            s.bind(("127.0.0.1", 0))
        listen = f"127.0.0.1:{p2p.getsockname()[1]}"
        api = f"127.0.0.1:{rpc.getsockname()[1]}"
    cfg = tmp / "smoke.toml"
    cfg.write_text(f'[network]\nnetwork = "Mainnet"\nlisten_addr = "{listen}"\n'
                   f'cache_dir = {data}\n[state]\ncache_dir = {data}\n'
                   f'[rpc]\nlisten_addr = "{api}"\nenable_cookie_auth = true\n'
                   f'cookie_dir = {data}\n', encoding="utf8")
    env = {k: v for k, v in os.environ.items()
           if not k.startswith(("ZECNERO_", "SENTRY_", "RUST_LOG", "RUST_BACKTRACE"))}
    version = run(binary, "--version", cwd=tmp, capture=True, timeout=30, env=env)
    require(version == "zecnerod " + VERSION, "wrong runtime version: " + version[:120])
    result = run(binary, "-c", cfg, "check-config", cwd=tmp, capture=True, timeout=30, env=env)
    require(f"Config OK: Mainnet, RPC {api}, miner address not set" in result.splitlines(),
            "check-config failed")
    print(f"Verified {version} mainnet check-config", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("platform", choices=["verify", "linux-x86_64", *MACS])
    p.add_argument("--out", type=Path, help="new path ending in zecnerod")
    p.add_argument("--linux-archive", type=Path, help="pinned upstream tar.xz for offline staging")
    p.add_argument("--import-binary", type=Path, help="verified same-run macOS artifact")
    args = p.parse_args()
    verify_records()
    if args.platform == "verify":
        verify_signature()
        return
    linux = args.platform == "linux-x86_64"
    require(not (linux and args.import_binary or not linux and args.linux_archive),
            "invalid arguments for this target")
    require(args.out and args.out.name == "zecnerod", "specify --out /path/to/zecnerod")
    out = args.out.absolute()
    record = out.with_suffix(".sha256")
    require(not out.exists() and not record.exists(), "refusing to replace staged files")
    require(not any(c in str(out) for c in "\n\r"), "invalid staging path")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="zecmail-node-", dir=out.parent) as td:
        tmp = Path(td)
        if linux:
            candidate = obtain_linux(tmp, args.linux_archive)
        else:
            candidate = import_mac(args.import_binary) if args.import_binary else build_mac(tmp, args.platform)
            check_mac(candidate, args.platform)
        digest = sha(candidate)
        staged = tmp / "tested"
        shutil.copyfile(candidate, staged)
        staged.chmod(0o755)
        require(sha(staged) == digest, "staged bytes changed")
        if (linux and sys.platform == "linux") or (
                not linux and platform.machine() == MACS[args.platform][0]):
            smoke(staged, tmp)
        with staged.open("rb") as src, out.open("xb") as dest:
            shutil.copyfileobj(src, dest)
        out.chmod(0o755)
        require(sha(out) == digest, "output digest mismatch")
        with record.open("x", encoding="ascii", newline="\n") as f:
            f.write(f"{digest}  zecnerod\n")
        if os.environ.get("GITHUB_ENV"):
            with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8", newline="\n") as f:
                f.write(f"ZECMAIL_NODE_BIN={out}\nZECMAIL_NODE_SHA256={digest}\n")
        print(f"Verified {args.platform} node SHA-256 {digest}")


if __name__ == "__main__":
    main()
