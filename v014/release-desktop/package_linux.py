"""Ubuntu/Debian amd64 packaging. Called by package.py."""
import filecmp
import os
from pathlib import Path
import shutil
import subprocess


def output(*args, cwd=None):
    return subprocess.check_output(args, text=True, cwd=cwd).strip()


def build_deb(gui, config, binary, stage, prefix):
    os.environ["LC_ALL"] = "C"
    if output("dpkg", "--print-architecture") != "amd64":
        raise SystemExit("An amd64 Debian build host is required")
    header = output("readelf", "-h", binary)
    if "ELF64" not in header or "X86-64" not in header:
        raise SystemExit("Invalid amd64 ELF binary")
    # Keep the v0.1.2 launcher and executable intact. Tauri uses a separate
    # identifier for the Masquerade profile shared with its previous alphas.
    slug = "zecmail-masquerade"
    name = config["productName"]
    version = config["version"] + "-1"
    maintainer = os.environ.get("DEB_MAINTAINER", "Zecmail Masquerade build <builder@localhost.invalid>")
    if not maintainer or not maintainer.isprintable():
        raise SystemExit("Invalid DEB_MAINTAINER")
    debian = stage / "debian"
    package = debian / slug
    control = package / "DEBIAN"
    control.mkdir(parents=True)
    share = package / "usr/share"
    exe = package / "usr/bin" / slug
    exe.parent.mkdir(parents=True)
    shutil.copyfile(binary, exe)
    exe.chmod(0o755)
    for size in (32, 64, 128, 256):
        icon = f"{size}x{size}"
        out = share / "icons/hicolor" / icon / "apps" / f"{slug}.png"
        out.parent.mkdir(parents=True)
        shutil.copyfile(gui / "icons" / f"{icon}.png", out)
    desktop = share / "applications" / f"{slug}.desktop"
    desktop.parent.mkdir()
    desktop.write_text(
        f"[Desktop Entry]\nType=Application\nName={name}\n"
        "Comment=Private blockchain messaging and community\n"
        f"Exec=/usr/bin/{slug}\nIcon={slug}\nTerminal=false\n"
        "Categories=Network;Email;\n", encoding="utf-8")
    subprocess.run(["desktop-file-validate", desktop], check=True)
    doc = share / "doc" / slug
    doc.mkdir(parents=True)
    (doc / "copyright").write_text(
        "\n\n".join((gui.parent / name).read_text(encoding="utf-8")
                    for name in ("LICENSE-MIT", "LICENSE-APACHE")), encoding="utf-8")
    # Resolve versioned dependencies on the actual linked ELF, including the
    # correct GTK/WebKit package names on t64 and pre-t64 distributions.
    source = (
        f"Source: {slug}\nSection: net\nPriority: optional\n"
        f"Maintainer: {maintainer}\n\nPackage: {slug}\nArchitecture: amd64\n"
        f"Description: {name} desktop wallet and community\n")
    (debian / "control").write_text(source, encoding="utf-8")
    result = output("dpkg-shlibdeps", "-O", "-e" + str(exe), cwd=stage)
    deps = next((row.partition("=")[2] for row in result.splitlines()
                 if row.startswith("shlibs:Depends=")), "")
    if not deps or "libwebkit2gtk-4.1" not in deps:
        raise SystemExit(f"Missing WebKitGTK 4.1 runtime dependency in {deps!r}")
    size = output("du", "-sk", package).split()[0]
    (control / "control").write_text(
        f"Package: {slug}\nVersion: {version}\nArchitecture: amd64\n"
        f"Section: net\nPriority: optional\nMaintainer: {maintainer}\n"
        f"Installed-Size: {size}\nDepends: {deps}, ca-certificates\n"
        f"Description: {name} desktop wallet and community\n"
        " Private mail, community reading and Z identities.\n", encoding="utf-8")
    for directory, _, names in os.walk(package):
        Path(directory).chmod(0o755)
        for name in names:
            path = Path(directory) / name
            path.chmod(0o755 if path == exe else 0o644)
    artifact = stage / f"{prefix}.deb"
    subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "--build", package, artifact], check=True)
    for key, expected in (("Package", slug), ("Version", version), ("Architecture", "amd64")):
        if output("dpkg-deb", "--field", artifact, key) != expected:
            raise SystemExit(f"Invalid Debian field {key}")
    extract = stage / "deb-check"
    subprocess.run(["dpkg-deb", "--extract", artifact, extract], check=True)
    installed = extract / exe.relative_to(package)
    if not os.access(installed, os.X_OK) or not filecmp.cmp(installed, binary, shallow=False):
        raise SystemExit("Executable failed package verification")
    subprocess.run(["desktop-file-validate", extract / desktop.relative_to(package)], check=True)
    return artifact
