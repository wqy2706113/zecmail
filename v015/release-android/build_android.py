#!/usr/bin/env python3
"""Build one native ARM64 Android preview, aligned for offline production signing."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from xml.etree import ElementTree
from zipfile import ZipFile

HERE = Path(__file__).resolve().parent
# Keep the permanent signing identity separate from test builds. Use a new
# installation and data directory so that no older wallet must be removed.
APP = "app.zecmail.masquerade.mobile"
# The backup picker has its own Kotlin package, independent of the launcher.
PICKER = "app.zecmail.masquerade"
VERSION = "0.1.5"
CODE = 30017
LABEL = "Zecmail Masquerade"
WALLET = "0.4.4"
NAME = f"Zecmail-Masquerade-{VERSION}-Android-arm64-unsigned"
NDK = "28.2.13676358"
RUST_TARGET = "aarch64-linux-android"
BT = "35.0.0"
CARD_MODULES = ("zmath", "zdraw", "zcards")
CARD_ASSETS = ("vendor/katex-source.js", *(f"css/{module}.css" for module in CARD_MODULES))
UI = {
    "mining.html": ("mining-visual", "mining-process", "mining-phone", "mining"),
    "index.html": (),
    "wallet.html": ("wallet", "link-safety", "z-common"),
    "restore.html": ("restore",),
    "vault.html": ("vault",),
    "community.html": ("markdown-worker", "markdown", "markdown-preference", *CARD_MODULES,
                       "link-safety", "z-common", "z-market", "promotions", "community"),
    "mail.html": ("markdown-worker", "markdown", "markdown-preference", *CARD_MODULES,
                  "link-safety", "z-common", "private-attachments", "mail-privacy"),
}
STORAGE_PERMISSIONS = {"android.permission." + item for item in
                       ("MANAGE_EXTERNAL_STORAGE", "READ_EXTERNAL_STORAGE", "WRITE_EXTERNAL_STORAGE")}


def require(ok, why):
    if not ok:
        raise SystemExit("Android build stopped: " + str(why))


def run(*args, cwd=None, env=None, capture=False):
    cp = subprocess.run(list(map(str, args)), cwd=cwd, env=env, check=True,
                        stdout=subprocess.PIPE if capture else None, text=True)
    return cp.stdout.strip() if capture else None


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def check_android(tauri):
    android = tauri / "gen/android"
    main = android / "app/src/main"
    java = main / "java" / Path(*APP.split("."))
    activity = (java / "MainActivity.kt").read_text(encoding="utf-8")
    require(activity.startswith("package " + APP + "\n") and "FLAG_SECURE" in activity
            and "WindowInsetsCompat.Type.ime()" in activity,
            "Android launcher, keyboard insets or screenshot protection missing")
    plugin = (main / "java" / Path(*PICKER.split(".")) / "BackupExportPlugin.kt").read_text(encoding="utf-8")
    keep = (android / "app/proguard-rules.pro").read_text(encoding="utf-8")
    for name in ("MiningSafetyPlugin", "MiningLiveService", "MiningAuthorization"):
        require(f"-keep class {PICKER}.{name} " in keep, "missing " + name)
    require(plugin.startswith("package " + PICKER + "\n") and "Intent.ACTION_CREATE_DOCUMENT" in plugin
            and "class BackupExportPlugin" in plugin and "@ActivityCallback" in plugin
            and all(f"-keep class {PICKER}.{name} " in keep for name in ("BackupExportPlugin", "ExportRequest")),
            "missing document picker or ProGuard rules")
    gradle = (android / "app/build.gradle.kts").read_text(encoding="utf-8")
    settings = {s.strip() for s in gradle.splitlines()}
    for line in (f'namespace = "{APP}"', f'applicationId = "{APP}"', f'ndkVersion = "{NDK}"',
                 "compileSdk = 36", "targetSdk = 36", "minSdk = 24", f"versionCode = {CODE}",
                 f'versionName = "{VERSION}"', 'manifestPlaceholders["usesCleartextTraffic"] = "false"'):
        require(line in settings, "missing Gradle setting: " + line)
    attrs = "{http://schemas.android.com/apk/res/android}"
    manifest = ElementTree.parse(main / "AndroidManifest.xml")
    app = manifest.find("application")
    require(app is not None and app.get(attrs + "allowBackup") == "false"
            and app.get(attrs + "label") == "@string/app_name"
            and app.get(attrs + "dataExtractionRules") == "@xml/data_extraction_rules"
            and app.get(attrs + "usesCleartextTraffic") == "${usesCleartextTraffic}",
            "Android manifest: label or privacy settings changed")
    rules = ElementTree.parse(main / "res/xml/data_extraction_rules.xml")
    for scope in ("cloud-backup", "device-transfer"):
        excluded = {e.get("domain") for e in rules.findall(scope + "/exclude") if not e.get("path")}
        require({"root", "file", "database", "sharedpref", "external"} <= excluded,
                "incomplete data exclusions in " + scope)
    permissions = {p.get(attrs + "name") for p in manifest.findall("uses-permission")}
    require("android.permission.INTERNET" in permissions and not STORAGE_PERMISSIONS & permissions,
            "unexpected Android permissions")
    require(permissions == {"android.permission."+p for p in ("INTERNET", "FOREGROUND_SERVICE",
            "FOREGROUND_SERVICE_SPECIAL_USE", "POST_NOTIFICATIONS", "WAKE_LOCK")}, "unexpected app permissions")
    service = app.find("service")
    require(service is not None and service.get(attrs+"name") == PICKER+".MiningLiveService"
            and service.get(attrs+"exported")=="false" and service.get(attrs+"stopWithTask")=="true"
            and service.get(attrs+"foregroundServiceType")=="specialUse", "foreground service settings")
    require("jniLibs.useLegacyPackaging = true" in settings, "installer extraction required")
    launcher = app.find("activity")
    require(launcher is not None and launcher.get(attrs + "name") == ".MainActivity"
            and launcher.get(attrs + "exported") == "true"
            and launcher.get(attrs + "label") == "@string/main_activity_title"
            and any(e.get(attrs + "name") == "android.intent.category.LAUNCHER"
                    for e in launcher.findall("intent-filter/category")), "wrong Android launcher")
    strings = ElementTree.parse(main / "res/values/strings.xml")
    for key in ("app_name", "main_activity_title"):
        require(strings.findtext(f"string[@name='{key}']") == LABEL, f"incorrect {key}")


def check_features(gui, tauri, wallet):
    for page, scripts in UI.items():
        html = (gui / "ui" / page).read_text(encoding="utf-8")
        for script in scripts:
            path = f"js/{script}.js"
            defer = " defer" if script == "markdown-preference" else ""
            asset = gui / "ui" / path
            require(f'<script{defer} src="{path}">' in html and asset.is_file() and asset.stat().st_size,
                    f"missing {path} in {page}")
        if "markdown" in scripts:
            require('<script src="vendor/marked-source.js">' in html and
                    (gui / "ui/vendor/marked-source.js").stat().st_size, "Missing packaged parser")
            for path in CARD_ASSETS:
                tag = (f'<link rel="stylesheet" href="{path}">' if path.endswith(".css")
                       else f'<script src="{path}">')
                asset = gui / "ui" / path
                require(tag in html and asset.is_file() and asset.stat().st_size,
                        f"missing {path} in {page}")
    require(digest(tauri / "src/community/official_treasury.txt") ==
            "267bbf33eb23c9cd8721ed5c8920cae5016e8fff30446be3a673a6f503fd27f0",
            "Unexpected official ZecMail mainnet receiver")
    community = (gui / "ui/community.html").read_text(encoding="utf-8")
    require("js/treasury.js" not in community,
            "Ordinary clients must not preload treasury administration")
    for name in ("services", "circles"):
        for ext in ("js", "css"):
            path = f"{ext}/{name}.{ext}"
            require(path not in community and not (gui / "ui" / path).exists(),
                    "Retired community asset: " + path)
    lock = (tauri / "Cargo.lock").read_text(encoding="utf-8")
    for crate, directory, version in (("zecnero-wallet", wallet, WALLET),
                                      ("zecnero-wallet-gui", tauri, VERSION)):
        marker = f'name = "{crate}"\nversion = "{version}"'
        require(marker in lock and marker in (directory / "Cargo.toml").read_text(encoding="utf-8"),
                f"expected {crate} {version} in Cargo manifest and lockfile")
    files = {
        gui / "ui/js/community.js": ("treasury_admin === true", "js/treasury.js", "ZPromotions.open(post)"),
        gui / "ui/js/promotions.js": ("official===true", "'pin_reserve'", "'pin_payment'", "'pin_confirm'"),
        tauri / "src/community/promotion.rs": ('include_str!("official_treasury.txt")',),
        gui / "ui/js/private-attachments.js": ("'private_inline'", "'za-inline'", "'mail_fee_probe'", "'private_upload'"),
        tauri / "Cargo.toml": ("../../zecnerod/vendor/zcash_protocol", "../../zecnero-wallet"),
        tauri / "src/lib.rs": ("#[tauri::mobile_entry_point]",),
        tauri / "src/app.rs": ("commands::community::community", "commands::vault::wallet_backup",
                               "commands::vault::restore_watch", "commands::vault::restore_backup",
                               "commands::mail_blocklist", "commands::mail_hpke_unlock",
                               "commands::vault::migration_history", "commands::android_documents::init()"),
        tauri / "src/commands/android_documents.rs": (f'"{PICKER}"', '"BackupExportPlugin"',),
        tauri / "src/vault.rs": ('android_documents::Document::new', '"zmb"'),
        tauri / "src/commands.rs": ('android_documents::Document::new', '"json"'),
        tauri / "src/community/mod.rs": ("Request::PinReserve", "Request::PinPayment", "Request::PinConfirm",
                                         "Request::PrivateInline", "retired(&req)"),
        tauri / "src/community/media/sealed.rs": ("Cannot authenticate private attachment", "fn private_inline("),
        tauri / "src/community/zid/atomic.rs": ("preview_atomic_purchase",),
        wallet / "src/wallet.rs": ("pub fn preview_send_split", "pub fn create_with_birthday",
                                   "pub sent_memos:", "pub atomic_protected:"),
        wallet / "src/wallet/atomic.rs": ("ZECMAIL:SALE:2:",),
        wallet / "src/wallet/backup.rs": ("zecmail-backup",),
        wallet / "src/wallet/mail_privacy.rs": ("pub fn mail_hpke_open",),
    }
    for path, markers in files.items():
        source = path.read_text(encoding="utf-8")
        for marker in markers:
            require(marker in source, f"missing {marker} in {path.name}")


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
        "*.pem", "*.key", "*.zmb", "*.bak", "*.sqlite*", "*.db", "*.zecmail-*", ".cxx",
        "tauri.settings.gradle", "tauri.build.gradle.kts", "proguard-tauri.pro",
        "tauri.properties", "jniLibs", "*.so", "generated", "*.apk", "*.aab",
    )
    for base, dest, items in roots:
        for item in items:
            s, d = base / item, dest / item
            require(s.exists() and not s.is_symlink(), f"missing or linked input {s}")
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
    git_env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    run("git", "-c", "core.autocrlf=false", "apply", "--whitespace=error", HERE / "mobile-v2.patch", cwd=gui,
        env=dict(git_env, GIT_CEILING_DIRECTORIES=str(tmp)))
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
    bundle = mobile["bundle"]["android"]
    require(mobile["identifier"] == APP and mobile["productName"] == config["productName"] == LABEL
            and mobile["version"] == config["version"] == VERSION
            and bundle["minSdkVersion"] == 24 and bundle["versionCode"] == CODE
            and bundle["autoIncrementVersionCode"] is False, "unexpected Android identity or version")
    check_android(tauri)
    check_features(gui, tauri, tmp / "zecnero-wallet")
    print(f"Staged {APP} {VERSION} ({CODE}), wallet {WALLET}, native features and embedded UI.", flush=True)
    return tauri


def elf_check(data):
    require(len(data) >= 64 and data[:6] == b"\x7fELF\x02\x01"
            and struct.unpack_from("<H", data, 18)[0] == 183,
            "expected ARM64 little-endian ELF library")
    off = struct.unpack_from("<Q", data, 32)[0]
    stride, count = struct.unpack_from("<HH", data, 54)
    require(stride >= 56 and off + stride * count <= len(data), "bad ELF program headers")
    loads = [off + i * stride for i in range(count)
             if struct.unpack_from("<I", data, off + i * stride)[0] == 1]
    require(loads, "missing ELF load segments")
    for p in loads:
        offset, addr, _, size, _, align = struct.unpack_from("<6Q", data, p + 8)
        require(offset + size <= len(data) and align >= 16384 and align & (align - 1) == 0
                and offset % align == addr % align, "invalid ARM64 segment or 16 KiB page alignment")


def inspect_apk(apk, tools, receiver, engine_sha):
    run(tools / "zipalign", "-c", "-P", "16", "4", apk)
    badging = run(tools / "aapt", "dump", "badging", apk, capture=True)
    for token in (f"package: name='{APP}'", f"versionCode='{CODE}'", f"versionName='{VERSION}'",
                  "sdkVersion:'24'", "targetSdkVersion:'36'", f"application-label:'{LABEL}'",
                  f"launchable-activity: name='{APP}.MainActivity'", "android.permission.INTERNET"):
        require(token in badging, "Android manifest missing " + token)
    require(not any(name in badging for name in STORAGE_PERMISSIONS), "unexpected storage access")
    require("application-debuggable" not in badging, "debuggable APK")
    tree = run(tools / "aapt2", "dump", "xmltree", "--file", "AndroidManifest.xml", apk, capture=True)
    require("MiningLiveService" in tree and "FOREGROUND_SERVICE_SPECIAL_USE" in tree
            and "POST_NOTIFICATIONS" in tree and "RECEIVE_BOOT_COMPLETED" not in tree,
            "unexpected Android service configuration")
    require(not re.search(r"android:extractNativeLibs\b[^\n]*=\s*(?:\(type 0x12\))?(?:false|0x0+)\s*$", tree, re.M),
            "engine must be installed to the read-only native library directory")
    for name in ("allowBackup", "usesCleartextTraffic"):
        require(re.search(r"android:" + name + r"\b[^\n]*=\s*(?:\(type 0x12\))?(?:false|0x0+)\s*$", tree, re.M),
                f"expected android:{name}=false")
    with ZipFile(apk) as z:
        require(z.testzip() is None and len(z.namelist()) == len(set(z.namelist())),
                "APK CRC failure or duplicate entry")
        plugin = f"L{PICKER.replace('.', '/')}/BackupExportPlugin;".encode("ascii")
        require(any(plugin in z.read(n) for n in z.namelist() if re.fullmatch(r"classes\d*\.dex", n)),
                "missing document picker class in DEX")
        libs = [n for n in z.namelist() if n.startswith("lib/") and n.endswith(".so")]
        for klass in ("MiningLiveService", "MiningSafetyPlugin", "MiningAuthorization"):
            desc = f"L{PICKER.replace('.', '/')}/{klass};".encode("ascii")
            require(any(desc in z.read(n) for n in z.namelist() if re.fullmatch(r"classes\d*\.dex", n)),
                    "missing native class " + klass)
        engine = "lib/arm64-v8a/libzecmailminer.so"
        require(engine in libs and sha256(z.read(engine)).hexdigest()==engine_sha and
                len(z.read("assets/mining/LICENSES.txt")) > 1000, "bundled engine or license mismatch")
        main = "lib/arm64-v8a/libzecnero_wallet_gui_lib.so"
        require(main in libs and all(n.startswith("lib/arm64-v8a/") for n in libs),
                "APK must contain only ARM64 native code with the wallet library")
        for lib in libs:
            data = z.read(lib)
            elf_check(data)
            if lib == main:
                require(b"Java_app_zecmail_masquerade_MiningLiveService_nativeSignal" in data
                        and engine_sha.encode("ascii") in data and b"ZECMAIL_MINER_PARENT" in data,
                        "missing session guard or engine integrity pin")
                jni = f"Java_{APP.replace('.', '_')}_Rust_create".encode("ascii")
                require(receiver and receiver in data, "compiled-in public receiver missing")
                for token in (jni, b"ZECMAIL:SALE:2:", b"zsettle2", b"wallet_backup", b"mail_blocklist",
                              b"mail_hpke_unlock", b"migration_history", b"pin_reserve", b"pin_payment",
                              b"pin_confirm", b"community_unread", b"BackupExportPlugin"):
                    require(token in data, "missing native marker: " + token.decode())
                for page, scripts in UI.items():
                    require(page.encode("ascii") in data, "missing embedded page: " + page)
                    for script in scripts:
                        require(f"js/{script}.js".encode("ascii") in data, "missing embedded UI: " + script)
                for path in CARD_ASSETS:
                    require(path.encode("ascii") in data, "missing embedded UI: " + path)
                require(b"setWebContentsDebuggingEnabled" not in data, "WebView debugging detected")
    return next(line for line in badging.splitlines() if line.startswith("package:"))


def build(tauri, out, tmp):
    require(sys.platform == "linux", "use an Ubuntu runner, or --check for the offline source test")
    for key in ("ANDROID_HOME", "JAVA_HOME", "NDK_HOME"):
        require(os.getenv(key), key + " is unset")
    sdk = Path(os.environ["ANDROID_HOME"])
    tools = sdk / "build-tools" / BT
    ndk = Path(os.environ["NDK_HOME"])
    folder = Path(os.environ["ZECMAIL_ANDROID_ENGINE"]).resolve(strict=True)
    binary = folder / "libzecmailminer.so"
    data = binary.read_bytes()
    elf_check(data)
    require(100000 <= len(data) <= 48*1024*1024 and b"rx/zecnero2" in data
            and b"ZECMAIL_MINER_PARENT" in data and b"/system/bin/linker64" in data, "wrong engine")
    engine_sha = sha256(data).hexdigest()
    app = tauri / "gen/android/app"
    jni = app / "phoneJni/arm64-v8a"
    licenses = app / "phoneAssets/mining"
    for dest in (jni, licenses):
        dest.mkdir(parents=True, exist_ok=False)
    shutil.copyfile(binary, jni / binary.name)
    shutil.copyfile(folder / "LICENSES.txt", licenses / "LICENSES.txt")
    (app / "phone-engine.sha256").write_text(engine_sha+"\n", encoding="ascii")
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
    graph = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1",
                           "--filter-platform", RUST_TARGET, "--features", "custom-protocol",
                           cwd=tauri, env=env, capture=True))["resolve"]
    features = set(next(node["features"] for node in graph["nodes"] if node["id"] == graph["root"]))
    require(features == {"custom-protocol"}, "unexpected Android application features")
    tree = run("cargo", "tree", "--locked", "--target", RUST_TARGET, "-i", "zcash_protocol",
               "--prefix", "none", "--depth", "0", cwd=tauri, env=env, capture=True)
    require(tree == f"zcash_protocol v0.10.1 ({tmp}/zecnerod/vendor/zcash_protocol)",
            "wrong Zecnero protocol source")
    tree = run("cargo", "tree", "--locked", "--target", RUST_TARGET, "-i", "zecnero-wallet",
               "--prefix", "none", "--depth", "0", cwd=tauri, env=env, capture=True)
    require(tree == f"zecnero-wallet v{WALLET} ({tmp}/zecnero-wallet)", "wrong wallet core")
    run("cargo", "tauri", "android", "build", "--ci", "--apk", "--target", "aarch64",
        "--features", "custom-protocol", "--", "--locked", cwd=tauri, env=env)
    require(digest(tauri / "Cargo.lock") == lock, "Cargo.lock changed")
    choices = list((tauri / "gen/android/app/build/outputs/apk").glob("*/release/*-unsigned.apk"))
    require(len(choices) == 1, "expected one fresh unsigned release APK")
    aligned = tmp / "aligned.apk"
    run(tools / "zipalign", "-P", "16", "4", choices[0], aligned)
    receiver = (tauri / "src/community/official_treasury.txt").read_bytes().strip()
    package = inspect_apk(aligned, tools, receiver, engine_sha)
    sha = digest(aligned)
    out.mkdir(parents=True, exist_ok=True)
    require(not any(out.iterdir()), "use an empty output directory")
    dest = out / (NAME + ".apk")
    with aligned.open("rb") as src, dest.open("xb") as target:
        shutil.copyfileobj(src, target)
    require(digest(dest) == sha, "staging digest mismatch")
    (out / "SHA256SUMS.txt").write_text(f"{sha}  {dest.name}\n", encoding="utf-8")
    print(f"Verified unsigned build for offline signing: {package} {sha}")


def main():
    os.umask(0o077)
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("gui", type=Path, help="path to zecnero-wallet-gui")
    ap.add_argument("output", type=Path, nargs="?", help="empty output directory")
    ap.add_argument("--check", action="store_true", help="only stage and validate sources, no Android SDK needed")
    args = ap.parse_args()
    require(args.check or args.output is not None, "output directory required")
    if not args.check:
        require(not args.output.exists() or not any(args.output.iterdir()), "use an empty output directory")
    with tempfile.TemporaryDirectory(prefix="zecmail-android-") as folder:
        tmp = Path(folder).resolve()
        tauri = stage(args.gui.resolve(), tmp)
        if args.check:
            print("Source checks passed. No APK built or signed.")
        else:
            build(tauri, args.output.resolve(), tmp)


if __name__ == "__main__":
    main()
