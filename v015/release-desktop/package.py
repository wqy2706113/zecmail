#!/usr/bin/env python3
"""Build Zecmail Masquerade for one desktop target using native packaging tools."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import tempfile

from package_linux import build_deb
from package_macos import build_app

TARGETS = {
    "macos-arm64": "aarch64-apple-darwin",
    "macos-intel": "x86_64-apple-darwin",
    "linux-amd64": "x86_64-unknown-linux-gnu",
}
NAME = "zecnero-wallet-gui"


def output(cmd, cwd=None):
    return subprocess.check_output(cmd, cwd=cwd, text=True).strip()


def digest(path):
    with path.open("rb") as f:
        sha = hashlib.sha256()
        for block in iter(lambda: f.read(1024 * 1024), b""):
            sha.update(block)
    return sha.hexdigest()


def check_graph(root, gui, options, config):
    metadata = json.loads(output(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform",
         options["target"], *options["args"]], gui))
    packages = metadata["packages"]
    local = {
        NAME: gui,
        "zecnero-wallet": root / "zecnero-wallet",
        "zcash_protocol": root / "zecnerod/vendor/zcash_protocol",
    }
    for name, folder in local.items():
        found = [p for p in packages if p["name"] == name]
        if len(found) != 1 or Path(found[0]["manifest_path"]).resolve() != (folder / "Cargo.toml").resolve():
            raise SystemExit(f"Unexpected dependency source for {name}")
        if name == NAME and found[0]["version"] != config["version"]:
            raise SystemExit("Cargo and Tauri package versions disagree")
    graph = metadata["resolve"]
    features = next(n["features"] for n in graph["nodes"] if n["id"] == graph["root"])
    if not {"standalone-alpha", "custom-protocol", "bundled-kubo", "embedded-node"}.issubset(features) or (
        {"treasury-admin", "treasury-offline"} & set(features)
    ):
        raise SystemExit(f"Unexpected desktop features {features}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=TARGETS)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1],
                        help="Directory containing the three sibling repositories")
    parser.add_argument("--out", type=Path, help="Output directory (default ROOT/dist)")
    parser.add_argument("--offline", action="store_true", help="For a populated Cargo cache")
    parser.add_argument("--no-dmg", action="store_true", help="macOS ZIP only")
    args = parser.parse_args()
    target = TARGETS[args.platform]
    mac = args.platform.startswith("macos-")
    if mac and platform.system() != "Darwin":
        raise SystemExit("Build macOS artifacts on a Mac with Xcode command line tools")
    if not mac and (platform.system(), platform.machine()) != ("Linux", "x86_64"):
        raise SystemExit("Build the Debian package on amd64 Linux")
    root = args.root.resolve()
    gui = root / NAME / "src-tauri"
    dest = (args.out or root / "dist").resolve()
    config = json.loads((gui / "tauri.conf.json").read_text(encoding="utf-8"))
    version = config["version"]
    if (config["productName"] != "Zecmail Masquerade"
            or config["identifier"] != "app.zecmail.masquerade.desktop"
            or version != "0.1.5"):
        raise SystemExit("Unexpected Masquerade release name, profile ID or version")
    required = [
        gui / "Cargo.lock", gui / "src/community/zid/atomic.rs",
        root / "zecnero-wallet/src/wallet/atomic.rs",
        root / "zecnerod/vendor/zcash_protocol/Cargo.toml",
        *(gui / config["build"]["frontendDist"] / html
          for html in ("index.html", "mail.html", "community.html")),
    ]
    for path in required:
        if not path.is_file():
            raise SystemExit(f"Missing V2 build input {path}")
    startup = (gui / "src/main.rs").read_text(encoding="utf-8")
    if "match webview2::check()" in startup and not re.search(
            r"#\[cfg\(windows\)\]\s*match webview2::check\(\)", startup):
        raise SystemExit("Apply release-desktop/windows-webview2.patch first (see README.md)")
    if "CARGO_ENCODED_RUSTFLAGS" in os.environ:
        raise SystemExit("Unset CARGO_ENCODED_RUSTFLAGS to avoid overriding the release flags")
    os.environ["RUSTFLAGS"] = '--cfg curve25519_dalek_backend="serial"'
    os.environ["CARGO_INCREMENTAL"] = "0"
    os.environ["CARGO_TARGET_DIR"] = str(
        Path(os.environ.get("CARGO_TARGET_DIR", root / "target")).resolve())
    if mac:
        os.environ["MACOSX_DEPLOYMENT_TARGET"] = "11.0"
        os.environ["SDKROOT"] = output(["xcrun", "--sdk", "macosx", "--show-sdk-path"])
    else:
        subprocess.run(["pkg-config", "--exists", "--print-errors", "gtk+-3.0", "webkit2gtk-4.1"], check=True)
    flags = ["--locked", "--features", "embedded-node,bundled-kubo"]
    if args.offline:
        flags.append("--offline")
    check_graph(root, gui, {"args": flags, "target": target}, config)
    subprocess.run(["cargo", "build", "--release", "--target", target, "--bin", NAME, *flags],
                   cwd=gui, check=True)
    binary = Path(os.environ["CARGO_TARGET_DIR"]) / target / "release" / NAME
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise SystemExit(f"Missing release binary {binary}")
    dest.mkdir(parents=True, exist_ok=True)
    prefix = f"Zecmail-Masquerade-{version}-{args.platform}"
    with tempfile.TemporaryDirectory(prefix="zecmail-package-") as scratch:
        stage = Path(scratch)
        if mac:
            files = build_app(gui, config, binary, stage, prefix, target, dmg=not args.no_dmg)
        else:
            files = [build_deb(gui, config, binary, stage, prefix)]
        record = stage / f"{prefix}.build.json"
        record.write_text(json.dumps({
            "target": target, "version": version, "commit": os.environ.get("GITHUB_SHA"),
            "product": config["productName"], "profile": config["identifier"],
            "rustc": output(["rustc", "--version"]), "cargo": output(["cargo", "--version"]),
            "rustflags": os.environ["RUSTFLAGS"], "features": ["embedded-node", "bundled-kubo", "standalone-alpha"],
            "cargo_lock_sha256": digest(gui / "Cargo.lock"),
            "signing": "ad-hoc, not notarized" if mac else "unsigned",
        }, indent=2) + "\n", encoding="utf-8")
        files.append(record)
        sums = stage / f"{prefix}.sha256"
        sums.write_text("".join(f"{digest(p)}  {p.name}\n" for p in files), encoding="utf-8")
        for src in [*files, sums]:
            out = dest / src.name
            if out.is_symlink():
                raise SystemExit(f"Refusing to overwrite symlink {out}")
            with tempfile.NamedTemporaryFile(dir=dest, delete=False) as incoming:
                tmp = Path(incoming.name)
            try:
                shutil.copyfile(src, tmp)
                if digest(src) != digest(tmp):
                    raise SystemExit(f"Copy verification failed for {out}")
                tmp.chmod(0o644)
                tmp.replace(out)
                print(out)
            finally:
                tmp.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
