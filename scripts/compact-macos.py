#!/usr/bin/env python3
"""Strip a local ad hoc Mach-O copy, check it, then publish to a new path only."""

import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile


def run(*args):
    return subprocess.check_output(args, stderr=subprocess.STDOUT)


def signature(path):
    run("codesign", "--verify", "--strict", "--all-architectures", path)
    info = run("codesign", "-dv", "--verbose=4", path)
    if b"Signature=adhoc" not in info.splitlines():
        raise ValueError("only ad hoc signatures are supported")
    if not re.search(rb"flags=0x(?:2|20002)\(adhoc(?:,linker-signed)?\)", info):
        raise ValueError("refusing special signing flags")
    if subprocess.check_output(["codesign", "-d", "--entitlements", "-", path], stderr=subprocess.DEVNULL):
        raise ValueError("refusing a binary with entitlements")
    return re.search(rb"(?m)^Identifier=(.+)$", info)[1].decode()


def inspect_slice(path):
    """Check all load commands except the three tables strip/sign may rewrite."""
    identifier = signature(path)
    run("dyld_info", "-validate_only", path)
    raw = path.read_bytes()
    magic, _, _, kind, count, size = struct.unpack_from("<6I", raw)
    if magic != 0xFEEDFACF or kind not in (2, 6, 8):
        raise ValueError("expected a 64-bit executable, dylib or bundle")
    commands = [raw[:32]]
    at, uuid, symoff, linkedit = 32, None, None, None
    for _ in range(count):
        tag, n = struct.unpack_from("<II", raw, at)
        if n < 8 or at+n > 32+size:
            raise ValueError("bad Mach-O load command")
        cmd = raw[at:at+n]
        if tag == 0x1B:
            uuid = cmd[8:].hex()
        if tag == 0x2:
            symoff = struct.unpack_from("<I", cmd, 8)[0]
        if tag == 0x19 and cmd[8:24].rstrip(b"\0") == b"__LINKEDIT":
            linkedit = struct.unpack_from("<Q", cmd, 40)[0]
            cmd = cmd[:32] + cmd[40:48] + cmd[56:]  # Only vmsize and filesize may change.
        if tag not in (0x2, 0xB, 0x1D):  # SYMTAB, DYSYMTAB, CODE_SIGNATURE
            commands.append(cmd)
        at += n
    if not (uuid and symoff and linkedit and at == 32+size <= linkedit <= symoff <= len(raw)):
        raise ValueError("missing UUID or unsupported Mach-O layout")
    # Include code, constants, data, unwind info and dyld metadata before the symbol table.
    data = hashlib.sha256(memoryview(raw)[at:symoff]).digest()
    symbols = sorted(run("nm", "-gU", path).splitlines())
    dyld = run("dyld_info", "-exports", "-imports", path).splitlines()[1:]
    return dict(identifier=identifier, uuid=uuid, commands=commands, data=data, exports=symbols, dyld=dyld)


def inspect(path):
    archs = run("lipo", "-archs", path).decode().split()
    if not archs:
        raise ValueError("no architecture")
    parts = {}
    for arch in archs:
        piece = path
        if len(archs) > 1:
            piece = path.with_name("slice")
            run("lipo", path, "-thin", arch, "-output", piece)
        parts[arch] = inspect_slice(piece)
        if piece != path:
            piece.unlink()
    if len({s["identifier"] for s in parts.values()}) != 1:
        raise ValueError("different signing identifiers across slices")
    return parts


def compact(src, out):
    if not src.is_file() or src.is_symlink() or os.path.lexists(out):
        raise ValueError("expected a regular input and a new output path")
    with tempfile.TemporaryDirectory(prefix=".strip-", dir=out.parent) as tmp:
        path = Path(tmp).resolve()/"image"
        shutil.copyfile(src, path)
        path.chmod(0o700)
        size = path.stat().st_size
        before = inspect(path)
        identifier = next(iter(before.values()))["identifier"]
        run("strip", "-x", "-S", path)
        run("codesign", "--force", "--sign", "-", "--timestamp=none", "--identifier", identifier, path)
        run("codesign", "--verify", "--strict", "--all-architectures", path)
        after = inspect(path)
        if before.keys() != after.keys():
            raise ValueError("architectures changed")
        for arch, info in before.items():
            for field, value in info.items():
                if after[arch][field] != value:
                    raise ValueError(f"{arch}: {field} changed")
            print(f"{arch}: {info['uuid']}, {len(info['exports'])} exports unchanged")
        new = path.stat().st_size
        if new >= size:
            raise ValueError("no size reduction")
        path.chmod(src.stat().st_mode & 0o777)
        os.link(path, out)  # Atomic no-clobber publication, even if a concurrent run wins.
        print(f"{size} -> {new} bytes, saved {size-new} bytes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        compact(args.input, args.output)
    except subprocess.CalledProcessError as err:
        parser.error(f"{err.cmd[0]} failed: {(err.output or b'').decode(errors='replace')}")
    except (OSError, ValueError, struct.error) as err:
        parser.error(str(err))
