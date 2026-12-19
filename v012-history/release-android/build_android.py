#!/usr/bin/env python3
"""Build one native ARM64 Android preview, signed with a disposable test certificate."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import struct
import subprocess
import sys
import tempfile
from zipfile import ZipFile

HERE = Path(__file__).resolve().parent
APP = "app.zecmail.history2"
NAME = "ZecMail-0.1.2-History1-Android-arm64-TEST"
NDK = "28.2.13676358"
RUST_TARGET = "aarch64-linux-android"
BT = "35.0.0"


def require(ok, why):
    if not ok:
        raise SystemExit("Android build stopped: " + str(why))


def run(*args, cwd=None, env=None, capture=False):
    cp = subprocess.run(list(map(str, args)), cwd=cwd, env=env, check=True,
                        stdout=subprocess.PIPE if capture else None, text=True)
    return cp.stdout.strip() if capture else None


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def stage(src, tmp):
    # Avoid copying existing builds, user data, local.properties, credentials or
    # third-party signing configuration into the isolated source tree.
    gui = tmp / "zecnero-wallet-gui"
    roots = (
        (src, gui, ("ui", "src-tauri/src", "src-tauri/icons", "src-tauri/capabilities",
                    "src-tauri/build.rs", "src-tauri/tauri.conf.json",
                    "src-tauri/Cargo.toml", "src-tauri/Cargo.lock",
                    "src-tauri/gen/android", "social/src", "social/Cargo.toml",
                    "relay/src", "relay/Cargo.toml")),
        (src.parent / "zecnero-wallet", tmp / "zecnero-wallet", ("src", "Cargo.toml")),
        (src.parent / "zecnerod/vendor/zcash_protocol", tmp / "zecnerod/vendor/zcash_protocol",
         ("src", "Cargo.toml")),
    )
    ignore = shutil.ignore_patterns(
        ".git", ".gradle", ".idea", "target", "build", "local.properties", "*.jks",
        "*.keystore", "*.p12", "*.wallet", ".env*", "key.properties", "keystore.properties",
        "tauri.settings.gradle", "tauri.build.gradle.kts", "proguard-tauri.pro",
        "tauri.properties", "jniLibs", "*.so", "generated", "*.apk", "*.aab",
    )
    for base, dest, items in roots:
        for item in items:
            s, d = base / item, dest / item
            require(s.exists(), f"missing input {s}")
            d.parent.mkdir(parents=True, exist_ok=True)
            if s.is_dir():
                shutil.copytree(s, d, ignore=ignore, symlinks=True)
            else:
                shutil.copyfile(s, d)
    require(not any(p.is_symlink() for p in tmp.rglob("*")), "unexpected source symlink")
    tauri = gui / "src-tauri"
    android = tauri / "gen/android"
    # Unix gradlew and the release patch both need LF in Windows source exports.
    for p in android.rglob("*"):
        if p.is_file() and (p.suffix in (".xml", ".kts", ".kt", ".gradle", ".properties")
                            or p.name == "gradlew"):
            p.write_bytes(p.read_bytes().replace(b"\r\n", b"\n"))
    (android / "gradlew").chmod(0o755)
    # The original project ships an official older Gradle wrapper JAR, pinned
    # separately from the Gradle 8.14.3 binary ZIP it launches.
    wrapper = android / "gradle/wrapper"
    require(digest(wrapper / "gradle-wrapper.jar") in {
        "e996d452d2645e70c01c11143ca2d3742734a28da2bf61f25c82bdc288c9e637",
        "7d3a4ac4de1c32b59bc6a4eb8ecb8e612ccd0cf1ae1e99f66902da64df296172",
    }, "unexpected Gradle wrapper")
    props = (wrapper / "gradle-wrapper.properties").read_text()
    require("gradle-8.14.3-bin.zip" in props and
            "distributionSha256Sum=bd71102213493060956ec229d946beee57158dbd89d0e62b91bca0fa2c5f3531" in props,
            "unrecognized Gradle distribution or missing SHA256")
    run("git", "-c", "core.autocrlf=false", "apply", "--whitespace=error", HERE / "mobile-v2.patch", cwd=gui,
        env=dict(os.environ, GIT_CEILING_DIRECTORIES=str(tmp)))
    main = android / "app/src/main"
    logo = main / "res/drawable-nodpi/zecmail_logo.png"
    logo.parent.mkdir(exist_ok=True)
    shutil.copyfile(tauri / "icons/icon.png", logo)
    require(logo.read_bytes().startswith(b"\x89PNG\r\n\x1a\n"), "invalid ZecMail launcher icon")
    config = json.loads((tauri / "tauri.conf.json").read_text(encoding="utf-8"))
    mobile = json.loads((tauri / "tauri.android.conf.json").read_text(encoding="utf-8"))
    require(config["build"]["frontendDist"] == "../ui"
            and not config["build"].get("devUrl")
            and config["app"]["windows"][0]["url"] == "index.html"
            and "script-src 'self'" in config["app"]["security"]["csp"],
            "expected embedded frontend with local-only scripts")
    require(mobile["identifier"] == APP and mobile["bundle"]["android"]["minSdkVersion"] == 24,
            "unexpected Android identity")
    for item in ("index.html", "wallet.html", "community.html", "mail.html"):
        require((gui / "ui" / item).is_file(), "missing " + item)
    main_activity = main / "java/app/zecmail/history2/MainActivity.kt"
    gradle = (android / "app/build.gradle.kts").read_text()
    require(f'namespace = "{APP}"' in gradle and f'applicationId = "{APP}"' in gradle and
            main_activity.read_text().startswith("package " + APP + "\n") and
            "FLAG_SECURE" in main_activity.read_text(), "Android namespace or privacy mismatch")
    for path, token in (
        (tauri / "src/lib.rs", "#[tauri::mobile_entry_point]"),
        (tauri / "src/app.rs", "commands::community::community"),
        (tauri / "src/community/zid/atomic.rs", "preview_atomic_purchase"),
        (tmp / "zecnero-wallet/src/wallet/atomic.rs", "ZECMAIL:SALE:2:"),
        (tauri / "Cargo.toml", "../../zecnerod/vendor/zcash_protocol"),
    ):
        require(token in path.read_text(encoding="utf-8"), f"missing V2 component in {path.name}")
    print("Staged native Tauri app, seller verification, local UI and Android resources.", flush=True)
    return tauri


def elf_check(data):
    require(data[:6] == b"\x7fELF\x02\x01" and struct.unpack_from("<H", data, 18)[0] == 183,
            "expected ARM64 little-endian ELF library")
    off = struct.unpack_from("<Q", data, 32)[0]
    stride, count = struct.unpack_from("<HH", data, 54)
    loads = [off + i * stride for i in range(count)
             if struct.unpack_from("<I", data, off + i * stride)[0] == 1]
    require(loads and all(struct.unpack_from("<Q", data, p + 48)[0] >= 16384 for p in loads),
            "ELF load alignment is below 16 KiB")


def inspect_apk(apk, tools):
    run(tools / "zipalign", "-c", "-P", "16", "4", apk)
    badging = run(tools / "aapt", "dump", "badging", apk, capture=True)
    for token in (f"package: name='{APP}'", "sdkVersion:'24'", "targetSdkVersion:'36'",
                  f"launchable-activity: name='{APP}.MainActivity'", "android.permission.INTERNET"):
        require(token in badging, "Android manifest missing " + token)
    require("application-debuggable" not in badging, "debuggable APK")
    tree = run(tools / "aapt2", "dump", "xmltree", "--file", "AndroidManifest.xml", apk, capture=True)
    for name in ("allowBackup", "usesCleartextTraffic"):
        require(re.search(r"android:" + name + r"\b[^\n]*=\s*(?:\(type 0x12\))?(?:false|0x0+)\s*$", tree, re.M),
                f"expected android:{name}=false")
    with ZipFile(apk) as z:
        require(z.testzip() is None, "APK CRC failure")
        libs = [n for n in z.namelist() if n.startswith("lib/") and n.endswith(".so")]
        main = "lib/arm64-v8a/libzecnero_wallet_gui_lib.so"
        require(main in libs and all(n.startswith("lib/arm64-v8a/") for n in libs),
                "APK must contain only ARM64 native code with the wallet library")
        for lib in libs:
            data = z.read(lib)
            elf_check(data)
            if lib == main:
                for token in (b"Java_app_zecmail_history2_Rust_create", b"ZECMAIL:SALE:2:", b"zsettle2"):
                    require(token in data, "missing native JNI or V2 handler: " + token.decode())
                require(b"setWebContentsDebuggingEnabled" not in data, "WebView debugging detected")
    return next(line for line in badging.splitlines() if line.startswith("package:"))


def build(tauri, out, tmp):
    require(sys.platform == "linux", "use an Ubuntu runner, or --check for the offline source test")
    for key in ("ANDROID_HOME", "JAVA_HOME", "NDK_HOME"):
        require(os.getenv(key), key + " is unset")
    sdk = Path(os.environ["ANDROID_HOME"])
    tools = sdk / "build-tools" / BT
    ndk = Path(os.environ["NDK_HOME"])
    require((sdk / "platforms/android-36/android.jar").is_file(), "missing Android platform 36")
    require(NDK in (ndk / "source.properties").read_text(), "expected NDK " + NDK)
    for item in ("aapt", "aapt2", "zipalign", "apksigner"):
        require((tools / item).is_file(), "missing Android build-tools " + BT + " / " + item)
    require(RUST_TARGET in run("rustup", "target", "list", "--installed", capture=True),
            "missing Rust target " + RUST_TARGET)
    cli = run("cargo", "tauri", "--version", cwd=tauri, capture=True)
    require(cli.endswith(" 2.13.1"), "expected cargo-tauri 2.13.1")
    require(not any(c.isspace() for c in str(tmp)), "use a temporary directory without spaces")
    env = os.environ.copy()
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)
    env.pop("TAURI_CONFIG", None)
    env["CARGO_TARGET_DIR"] = str(tmp / "target")
    env["CARGO_INCREMENTAL"] = "0"
    env["RUSTFLAGS"] = ('--cfg curve25519_dalek_backend="serial" '
                        '-Clink-arg=-landroid -Clink-arg=-llog -Clink-arg=-lOpenSLES '
                        '-Clink-arg=-Wl,-z,max-page-size=16384 '
                        f'--remap-path-prefix={Path.home()}=/home --remap-path-prefix={tmp}=/src')
    env["CFLAGS"] = env["CXXFLAGS"] = f"-ffile-prefix-map={tmp}=/src -ffile-prefix-map={Path.home()}=/home"
    lock = digest(tauri / "Cargo.lock")
    tree = run("cargo", "tree", "--locked", "--target", RUST_TARGET, "-i", "zcash_protocol",
               "--prefix", "none", "--depth", "0", cwd=tauri, env=env, capture=True)
    require(tree == f"zcash_protocol v0.10.1 ({tmp}/zecnerod/vendor/zcash_protocol)",
            "wrong Zecnero protocol source")
    run("cargo", "tauri", "android", "build", "--ci", "--apk", "--target", "aarch64",
        "--features", "custom-protocol", "--", "--locked", cwd=tauri, env=env)
    require(digest(tauri / "Cargo.lock") == lock, "Cargo.lock changed")
    choices = list((tauri / "gen/android/app/build/outputs/apk").glob("*/release/*-unsigned.apk"))
    require(len(choices) == 1, "expected one fresh unsigned release APK")
    aligned = tmp / "aligned.apk"
    run(tools / "zipalign", "-P", "16", "4", choices[0], aligned)
    inspect_apk(aligned, tools)
    # Create the throwaway identity only after the build finishes. Neither
    # Gradle nor Cargo receives the signing password or the keystore.
    keystore = tmp / "throwaway.p12"
    signing = dict(os.environ, ZECMAIL_TEST_PASS=secrets.token_urlsafe(32))
    keytool = Path(os.environ["JAVA_HOME"]) / "bin/keytool"
    run(keytool, "-genkeypair", "-noprompt", "-keystore", keystore, "-storetype", "PKCS12",
        "-storepass:env", "ZECMAIL_TEST_PASS", "-alias", "preview", "-dname",
        "CN=ZecMail V2 disposable test build", "-keyalg", "RSA", "-keysize", "3072",
        "-validity", "365", env=signing)
    signed = tmp / (NAME + ".apk")
    run(tools / "apksigner", "sign", "--ks", keystore, "--ks-key-alias", "preview",
        "--ks-pass", "env:ZECMAIL_TEST_PASS", "--key-pass", "env:ZECMAIL_TEST_PASS",
        "--v4-signing-enabled", "false", "--out", signed, aligned, env=signing)
    keystore.unlink()
    signing.clear()
    cert = run(tools / "apksigner", "verify", "--verbose", "--print-certs", signed, capture=True)
    require("Verified using v2 scheme (APK Signature Scheme v2): true" in cert,
            "APK must validate on Android 7 and later")
    package = inspect_apk(signed, tools)
    sha = digest(signed)
    out.mkdir(parents=True, exist_ok=True)
    require(not any(out.iterdir()), "use an empty output directory")
    shutil.copyfile(signed, out / signed.name)
    require(digest(out / signed.name) == sha, "staging digest mismatch")
    (out / "SHA256SUMS.txt").write_text(f"{sha}  {signed.name}\n", encoding="utf-8")
    (out / "BUILD.txt").write_text(
        f"Disposable test certificate. No production signing key. No update across test builds.\n"
        f"{package}\n{cli}\n{run('rustc', '--version', capture=True)}\nNDK {NDK}\n"
        f"GUI Cargo.lock SHA256 {lock}\n{cert}\n", encoding="utf-8")
    print(f"Verified preview APK: {out / signed.name}\nSHA256 {sha}")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("gui", type=Path, help="path to zecnero-wallet-gui")
    ap.add_argument("output", type=Path, nargs="?", help="empty output directory")
    ap.add_argument("--check", action="store_true", help="only stage and validate sources, no Android SDK needed")
    args = ap.parse_args()
    require(args.check or args.output is not None, "output directory required")
    if not args.check:
        require(not args.output.exists() or not any(args.output.iterdir()), "use an empty output directory")
    with tempfile.TemporaryDirectory(prefix="zecmail-android-", dir=HERE if args.check else None) as folder:
        tmp = Path(folder).resolve()
        tauri = stage(args.gui.resolve(), tmp)
        if args.check:
            print("Source checks passed. No APK built or signed.")
        else:
            build(tauri, args.output.resolve(), tmp)


if __name__ == "__main__":
    main()
