"""Apply only Android host integration changes to a fresh verified upstream tree."""
import hashlib
from pathlib import Path
import shutil
import sys

root = Path(sys.argv[1])

def replace(relative, expected_sha, old, new):
    path = root / relative
    text = path.read_bytes()
    if hashlib.sha256(text).hexdigest() != expected_sha or text.count(old) != 1:
        raise SystemExit("Unexpected upstream source: " + relative)
    path.write_bytes(text.replace(old, new))

# API 24 provides pthread and clock APIs directly in bionic.
replace("CMakeLists.txt", "c947f0d3aba249ecc98b5505fc4221b649b703e060e8559957e59aa28c44f9e1",
        b"set(EXTRA_LIBS pthread rt dl log)",
        b"# Zecmail Android, 2026-12-28: bionic provides pthread and clock APIs\n"
        b"        set(EXTRA_LIBS dl log)")
replace("src/xmrig.cpp", "d136c3029eefe4a2b12d6289506c49a3fa6dc6e138a68774d5857370333b0aa5",
        b"int main(int argc, char **argv)\n{",
        b'// Zecmail Android, 2026-12-28: require a supervised foreground session\n'
        b'#include "android_main.h"\nint main(int argc, char **argv)\n{\n'
        b'    if (!zecmail_android::allow(argc, argv)) return 72;')
shutil.copyfile(Path(__file__).with_name("android_main.h"), root / "src/android_main.h")

# No background fork, even if a malformed settings file requests one.
unix = root / "src/App_unix.cpp"
if hashlib.sha256(unix.read_bytes()).hexdigest() != "9fd8777626272aece875f8b9e165264ebd815f533843140e4e5f171de4c21157":
    raise SystemExit("Unexpected upstream App_unix.cpp")
unix.write_text(unix.read_text().split("bool xmrig::App::background(", 1)[0] +
                """// Zecmail Android, 2026-12-28: foreground sessions only.
bool xmrig::App::background(int &rc)
{
    if (!m_controller->isBackground()) return false;
    rc = 72;
    return true;
}
""")

# A piped stdout is not an interactive TTY. Avoid libuv terminal setup and
# flush real telemetry to the wallet, which bounds and parses records locally.
replace("src/base/io/log/backends/ConsoleLog.cpp",
        "388a6c83dfd9440cca4f3575f300ace47b59626bd8672a7c98b808efcbd52f7a",
        b"    if (!isSupported()) {",
        b"    // Zecmail Android, 2026-12-28: no interactive terminal in the app.\n"
        b"    Log::setColors(false);")
path = root / "src/base/io/log/backends/ConsoleLog.cpp"
text = path.read_text()
if text.count("if (!m_tty || Log::isColors() != colors)") != 1:
    raise SystemExit("Unexpected log implementation")
text = (text.split("    Log::setColors(false);", 1)[0] +
        "    Log::setColors(false);\n}\n\n\n" +
        text[text.index("xmrig::ConsoleLog::~ConsoleLog()"):])
path.write_text(text.replace("if (!m_tty || Log::isColors() != colors)", "if (colors)"))
if "kDefaultDonateLevel = 0;" not in (root / "src/donate.h").read_text():
    raise SystemExit("Unexpected default donation level")
