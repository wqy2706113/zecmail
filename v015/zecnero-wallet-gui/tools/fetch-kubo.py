"""Fetch one pinned official Kubo release during CI only. No runtime download."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import zipfile

VERSION = "0.43.2"
# https://api.github.com/repos/ipfs/kubo/releases/tags/v0.43.2
TARGETS = {
    "x86_64-pc-windows-msvc": ("windows-amd64.zip", "cca66dedb6bd80d5d6c7ca6b08e574f3a9c74a0f7057f8ddf18f2bb7b073f59f"),
    "aarch64-apple-darwin": ("darwin-arm64.tar.gz", "62a0d2cdfdc831bb9e21b89d8d6c7cd1f3187ab42efc8a359482e7d9be75679a"),
    "x86_64-apple-darwin": ("darwin-amd64.tar.gz", "134fd3c2923936ff0b725986a86123d7d735fc6847cfc0f9a14881207f03a169"),
    "x86_64-unknown-linux-gnu": ("linux-amd64.tar.gz", "94b3199660350530438be8bebf51e1e995d0bfae57184294c2f35b9a128378ca"),
}


ASSETS = {
    "darwin-amd64.tar.gz": 787873754,
    "darwin-arm64.tar.gz": 787874316,
    "linux-amd64.tar.gz": 787875473,
    "windows-amd64.zip": 787878333,
}


def sha256(path):
    h = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def install(target, destination, existing=None):
    suffix, expected = TARGETS[target]
    destination = destination.resolve()
    out = destination / "kubo"
    destination.mkdir(parents=True, exist_ok=True)
    filename = f"kubo_v{VERSION}_{suffix}"
    archive = existing or destination / filename
    if not existing:
        for url in (f"https://github.com/ipfs/kubo/releases/download/v{VERSION}/{filename}",
                    f"https://api.github.com/repos/ipfs/kubo/releases/assets/{ASSETS[suffix]}",
                    f"https://dist.ipfs.tech/kubo/v{VERSION}/{filename}"):
            result = subprocess.run([
                "curl", "-q", "--proto", "=https", "--proto-redir", "=https",
                "-fsSL", "--retry", "2", "--max-time", "150", "--max-filesize", "70000000",
                "-H", "Accept: application/octet-stream", "-o", str(archive), url
            ])
            if result.returncode == 0 and sha256(archive) == expected:
                break
        else:
            raise SystemExit("Kubo release could not be downloaded")
    if sha256(archive) != expected:
        raise SystemExit("Kubo release digest mismatch")
    out.mkdir(exist_ok=False)
    windows = suffix.endswith(".zip")
    exe = "ipfs.exe" if windows else "ipfs"
    # Darwin archives contain only the binary. Use the same release's
    # license texts from the official Windows archive on all platforms.
    for leaf in ("LICENSE", "LICENSE-MIT", "LICENSE-APACHE"):
        shutil.copyfile(Path(__file__).parent / "kubo-licenses" / leaf, out / leaf)
    with zipfile.ZipFile(archive) if windows else tarfile.open(archive, "r:gz") as bundle:
        name = f"kubo/{exe}"
        if windows:
            item = bundle.open(name, "r")
        else:
            member = bundle.getmember(name)
            if not member.isfile():
                raise SystemExit("Unexpected Kubo package entry")
            item = bundle.extractfile(member)
        with item, (out / exe).open("xb") as dest:
            shutil.copyfileobj(item, dest)
    print(f"{filename} SHA256 {expected}. {exe} SHA256 {sha256(out / exe)}")
    print(f"ZECMAIL_KUBO_DIR={out.as_posix()}")
    if os.getenv("GITHUB_ENV"):
        with open(os.environ["GITHUB_ENV"], "a", encoding="utf8") as env:
            print(f"ZECMAIL_KUBO_DIR={out.as_posix()}", file=env)


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4) or sys.argv[1] not in TARGETS:
        raise SystemExit("Usage: fetch-kubo.py TARGET NEW-DIRECTORY [ARCHIVE]")
    install(sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]) if len(sys.argv) == 4 else None)
