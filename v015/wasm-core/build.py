#!/usr/bin/env python3
"""Regenerate and build the ZecMail Web Worker module from the sibling sources."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys

root = Path(__file__).resolve().parent
target = "wasm32-unknown-unknown"
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--offline", action="store_true", help="Only use the local Cargo cache")
parser.add_argument("--target-dir", type=Path, default=root / "target")
parser.add_argument("--out-dir", type=Path, default=root / "pkg")
parser.add_argument("--sysroot", type=Path, help="Optional local wasm32 Rust standard library")
args = parser.parse_args()
build_dir, pkg = args.target_dir.resolve(), args.out_dir.resolve()

def tool(name):
    path = shutil.which(name)
    if not path:
        raise SystemExit(f"Missing required executable on PATH: {name}")
    return path

env = os.environ.copy()
for variable, executable in [("CC_wasm32_unknown_unknown", "clang"),
                             ("AR_wasm32_unknown_unknown", "llvm-ar")]:
    if not os.environ.get(variable):
        env[variable] = tool(executable)
env.setdefault("CFLAGS_wasm32_unknown_unknown", "-ffreestanding -fno-stack-protector")
env["CARGO_TARGET_DIR"] = str(build_dir)
env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([
    *(["--sysroot", str(args.sysroot.resolve())] if args.sysroot else []),
    "--cfg", 'curve25519_dalek_backend="serial"',
    f"--remap-path-prefix={root.parent}=/src",
    f"--remap-path-prefix={Path(env.get('CARGO_HOME', Path.home() / '.cargo')).resolve()}=/cargo",
    "-C", "link-arg=-zstack-size=8388608",
])
bindgen = tool("wasm-bindgen")
if subprocess.check_output([bindgen, "--version"], text=True).strip().split()[-1] != "0.2.128":
    raise SystemExit("Install wasm-bindgen-cli 0.2.128 to match the lockfile")
subprocess.run([sys.executable, "-B", root / "prepare.py"], check=True)
cmd = [tool("cargo"), "build", "--release", "--locked", "--target", target,
       "--manifest-path", str(root / "build/Cargo.toml")]
if args.offline:
    cmd.append("--offline")
subprocess.run(cmd, cwd=root, env=env, check=True)
subprocess.run([bindgen, "--target", "no-modules", "--out-name", "zecmail",
                "--no-typescript", "--out-dir", pkg,
                build_dir / target / "release/zecmail_web.wasm"], check=True)
for name in ["zecmail.js", "zecmail_bg.wasm"]:
    print(hashlib.sha256((pkg / name).read_bytes()).hexdigest(), name)
