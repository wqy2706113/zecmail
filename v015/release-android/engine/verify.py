"""Reject a non-Android, non-PIE or improperly aligned packaged CPU worker."""
import struct
from pathlib import Path
import sys

def require(condition, reason):
    if not condition:
        raise SystemExit("Android worker check failed: " + reason)

def check(binary):
    require(128 * 1024 <= len(binary) <= 32 * 1024 * 1024, "size")
    require(binary[:7] == b"\x7fELF\x02\x01\x01", "ELF64 little-endian")
    kind, machine, _, start, offset = struct.unpack_from("<HHIQQ", binary, 16)
    entry, count = struct.unpack_from("<HH", binary, 54)
    require((kind, machine) == (3, 183) and start != 0 and entry == 56 and 0 < count < 128,
            "dynamic AArch64 executable")
    executable = interpreter = stack = relro = False
    for i in range(count):
        typ, flags, fileoff, address, _, size, memsize, alignment = struct.unpack_from(
            "<IIQQQQQQ", binary, offset + entry * i)
        require(fileoff + size <= len(binary), "segment bounds")
        if typ == 1:
            require(alignment >= 16384 and (address-fileoff) % 16384 == 0, "16 KiB segments")
            require(flags & 3 != 3, "writable executable segment")
            if flags & 1 and address <= start < address + memsize:
                executable = True
        if typ == 3:
            interpreter = binary[fileoff:fileoff+size].rstrip(b"\0") == b"/system/bin/linker64"
        if typ == 0x6474e551:
            stack = not (flags & 1)
        if typ == 0x6474e552:
            relro = True
    require(executable and interpreter and stack and relro, "entry, Android interpreter, stack or RELRO")
    for marker in (b"rx/zecnero2", b"ZECMAIL_MINER_PARENT", b"miner.json", b"OpenSSL 3.5.10"):
        require(marker in binary, marker.decode())
    print("PASS Android ARM64 worker, PIE, 16 KiB alignment, TLS, supervised launch")

if __name__ == "__main__":
    check(Path(sys.argv[1]).read_bytes())
