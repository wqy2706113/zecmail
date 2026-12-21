"""macOS packaging. Called by package.py on a Mac with Xcode installed."""
import os
import plistlib
import shutil
import subprocess


def run(*args):
    subprocess.run(args, check=True)


def build_app(gui, config, binary, stage, prefix, target, *, dmg):
    arch = "arm64" if target == "aarch64-apple-darwin" else "x86_64"
    actual = subprocess.check_output(["lipo", "-archs", binary], text=True).strip()
    if actual != arch:
        raise SystemExit(f"Expected {arch}, got {actual}")
    links = subprocess.check_output(["otool", "-L", binary], text=True)
    for row in links.splitlines()[1:]:
        if not row.strip().startswith(("/System/Library/", "/usr/lib/")):
            raise SystemExit(f"Unexpected non-system dependency {row.strip()}")
    image_root = stage / "image"
    app = image_root / "ZecMail Masquerade.app"
    contents = app / "Contents"
    resources = contents / "Resources"
    resources.mkdir(parents=True)
    (contents / "MacOS").mkdir()
    exe = contents / "MacOS/ZecMail"
    shutil.copyfile(binary, exe)
    exe.chmod(0o755)
    shutil.copyfile(gui / "icons/icon.icns", resources / "ZecMail.icns")
    for filename in ("LICENSE-MIT", "LICENSE-APACHE"):
        shutil.copyfile(gui.parent / filename, resources / filename)
    version = config["version"]
    numeric = version.split("-")[0]
    plist = contents / "Info.plist"
    with plist.open("wb") as f:
        plistlib.dump({
            "CFBundleDevelopmentRegion": "en",
            "CFBundleDisplayName": "ZecMail Masquerade",
            "CFBundleExecutable": "ZecMail",
            "CFBundleIconFile": "ZecMail.icns",
            "CFBundleIdentifier": config["identifier"],
            "CFBundleInfoDictionaryVersion": "6.0",
            "CFBundleName": "ZecMail",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": numeric,
            "CFBundleVersion": numeric,
            "CFBundleGetInfoString": f"ZecMail {version} Masquerade",
            "LSMinimumSystemVersion": os.environ["MACOSX_DEPLOYMENT_TARGET"],
            "NSHighResolutionCapable": True,
            "NSHumanReadableCopyright": config["bundle"]["copyright"],
        }, f)
    run("plutil", "-lint", plist)
    # Ad hoc only, with no Apple account, provisioning or submission.
    run("codesign", "--force", "--timestamp=none", "--sign", "-", app)
    run("codesign", "--verify", "--strict", "--verbose=2", app)
    archive = stage / f"{prefix}.app.zip"
    run("ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", app, archive)
    unpacked = stage / "zip-check"
    unpacked.mkdir()
    run("ditto", "-x", "-k", archive, unpacked)
    run("codesign", "--verify", "--strict", "--verbose=2", unpacked / app.name)
    files = [archive]
    if dmg:
        (image_root / "Applications").symlink_to("/Applications", target_is_directory=True)
        disk = stage / f"{prefix}.dmg"
        run("hdiutil", "create", "-volname", "ZecMail Masquerade", "-srcfolder", image_root,
            "-fs", "HFS+", "-format", "UDZO", disk)
        run("hdiutil", "verify", disk)
        files.append(disk)
    return files
