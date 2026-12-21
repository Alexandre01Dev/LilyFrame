#!/usr/bin/env python3
"""Stage a trusted LFA1 application's signed Froglet library before signing its .app."""
import argparse
import hashlib
from pathlib import Path
import re
import struct
import subprocess
import tempfile


def checksum(data):
    value = 0xcbf29ce484222325
    for byte in data:
        value = ((value ^ byte) * 0x100000001b3) & 0xffffffffffffffff
    return struct.pack("<Q", value)


def split(data):
    """Return a new LFA1 bundle, relative path and unchanged Mach-O image."""
    end = len(data) - 24
    if (data[:8] != b"LFBUNDLE" or data[12:16] != b"LFA1"
            or data[-16:] != b"END" + bytes(13) or data[end:-16] != checksum(data[:end])):
        raise ValueError("Invalid LFA1 header, trailer or checksum")
    pos = 16
    for expected in (b"META", b"FACE", b"NODE", b"IMGS", b"LAOT"):
        tag, flags, length = struct.unpack_from("<4sIQ", data, pos)
        if (tag, flags) != (expected, 0) or pos + 16 + length > end + 8:
            raise ValueError("Invalid section")
        pos += 16
        if tag != b"LAOT":
            pos += length
    if pos + length != end + 8:
        raise ValueError("Invalid LAOT size")
    length_at = pos - 8

    def blob():
        nonlocal pos
        size = struct.unpack_from("<I", data, pos)[0]
        pos += 4 + size
        if pos > end:
            raise ValueError("Truncated record")
        return data[pos - size:pos]

    blob()  # page
    app, _, _, count = struct.unpack_from("<BiiI", data, pos)
    pos += 13
    if app != 1 or count > (end - pos) // 9:
        raise ValueError("Expected a compiled application")
    found = None
    for _ in range(count):
        start = pos
        kind = data[pos]
        pos += 1
        key = blob()
        size_at = pos
        value = blob()
        if kind == 66:
            raise ValueError("Application already staged")
        if kind == 64 and key.startswith(b".lily/froglet/"):
            if found or not re.fullmatch(rb"\.lily/froglet/[a-zA-Z0-9_-][a-zA-Z0-9._-]*\.dylib", key):
                raise ValueError("Expected one native library and no other Froglet payload")
            found = (key.decode("ascii"), value, start, size_at, pos)
    if pos != end or not found:
        raise ValueError("Missing native library or trailing data")
    name, image, start, size_at, stop = found
    digest = hashlib.sha256(image).hexdigest().encode("ascii")
    payload = bytearray(data[:size_at]) + struct.pack("<I", len(digest)) + digest + data[stop:end]
    payload[start] = 66
    struct.pack_into("<Q", payload, length_at, length + len(digest) - len(image))
    return payload + checksum(payload) + data[-16:], name, image


def stage(bundle, resources):
    if resources.exists() or resources.is_symlink():
        raise FileExistsError(resources)
    payload, name, image = split(bundle.read_bytes())
    # Prepare in a sibling folder. The source bundle is never edited in place.
    with tempfile.TemporaryDirectory(dir=resources.parent) as tmp:
        folder = Path(tmp) / "Resources"
        library = folder / name
        library.parent.mkdir(parents=True)
        library.write_bytes(image)
        library.chmod(0o755)
        subprocess.run(["/usr/bin/codesign", "--verify", "--strict", library], check=True)
        (folder / "app.lfb").write_bytes(payload)
        folder.rename(resources)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path, help="trusted app.lfb built with --app")
    parser.add_argument("resources", type=Path, help="new .app/Contents/Resources folder")
    args = parser.parse_args()
    stage(args.bundle, args.resources)
