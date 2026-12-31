#!/usr/bin/env python3
"""Check the first-party licences and the self-contained notices used outside this tree."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SPDX = "AGPL-3.0-only"
FILES = ["LICENSE", "LICENSES/EXCLUSIONS.md", "LICENSES/Community.md",
         "LICENSES/Enterprise.md", "LICENSES/AGPL-3.0-only.txt"]
SIGNATURE = b"LilyFrame licensing options | Standalone distribution\n"
AGPL_HASH = "0d96a4ff68ad6d4b6f1f30f713b18d5184912ba8dd389f86aa7710db079abcb0"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="Refresh generated standalone notices")
    parser.add_argument("--unbound-web", type=Path, help="Compare the separate Unbound repository")
    args = parser.parse_args()
    errors = []
    terms = {rel: (ROOT / rel).read_bytes() for rel in FILES}
    if hashlib.sha256(terms[FILES[-1]].replace(b"\r\n", b"\n")).hexdigest() != AGPL_HASH:
        sys.exit("Check the original GNU AGPLv3 text before distributing")
    for rel, data in terms.items():
        if not data.strip() or b"LicenseRef-LilyFrame-Draft" in data or b"NOT AN EFFECTIVE" in data:
            sys.exit(f"Review {rel} before distributing")
    agreements = {
        "CLA.md": ("Contributor License Agreement · version 2.2", "Core CLA 2.2", SPDX, "Unbound Web", "LilyFrame Studio"),
        "LICENSES/Corporate-CLA.md": ("schedule · version 2.2", "Core CLA 2.2"),
    }
    for name, required in agreements.items():
        text = (ROOT / name).read_text(encoding="utf-8")
        if any(marker not in text for marker in required) or "Draft for review only" in text:
            errors.append(f"Review the CLA version and scope in {name}")
    if args.unbound_web:
        for name in FILES + ["CLA.md", "LICENSES/Corporate-CLA.md"]:
            other = args.unbound_web / name
            if not other.is_file() or other.read_text(encoding="utf-8") != (ROOT / name).read_text(encoding="utf-8"):
                errors.append(f"Unbound Web terms differ from {name}")

    # The package format copies files under the package root only. One file
    # carries all the texts, including the scope and earlier-grant rules.
    body = SIGNATURE + b"Paths in the licence selector below identify sections in this file.\n"
    for rel, data in terms.items():
        body += b"\n===== " + rel.encode() + b" =====\n\n" + data
    pads = sorted((ROOT / "packages").glob("*/project.pad")) + [ROOT / "bindings/froglet/package/project.pad"]
    for manifest in pads + [ROOT / "native/unbound-electron/tools/scalpel-window/v4/project.pad"]:
        if not re.search(r'^\s*license\s*=\s*"AGPL-3\.0-only"\s*$', manifest.read_text(encoding="utf-8"), re.M):
            errors.append(f"Check the open source option in {manifest.relative_to(ROOT)}")
    crates = list((ROOT / "native").glob("*/Cargo.toml")) + [
        ROOT / name for name in ("bindings/rust/Cargo.toml", "native/froglight/android/Cargo.toml",
                                 "native/lilyframe-wasm/web-std/Cargo.toml",
                                 "native/unbound-tauri/examples/hello/Cargo.toml",
                                 "scripts/bench/compare/hosts/tauri/Cargo.toml")
    ]
    for file in crates:
        if not re.search(r'^license\s*=\s*"AGPL-3\.0-only"', file.read_text(encoding="utf-8"), re.M):
            errors.append(f"Check {file.relative_to(ROOT)}")
    for file in ["native/unbound/package.json", "native/unbound-electron/package.json",
                 "native/unbound-electron/tools/scalpel-window/package.json",
                 "native/unbound-electron/tools/scalpel-window/site-preview/resources/app/package.json",
                 "native/unbound-electron/examples/hello/package.json",
                 "native/unbound/chromium-app/package.json", "scripts/bench/compare/hosts/electron/package.json",
                 "bindings/node/package.json", "bindings/unity/package.json"]:
        if json.loads((ROOT / file).read_text(encoding="utf-8")).get("license") != SPDX:
            errors.append(f"Check {file}")
    folders = [p.parent for p in pads] + [ROOT / "bindings/node", ROOT / "bindings/python"]
    for folder in folders:
        output = folder / "LICENSE"
        if output.is_symlink() or folder.is_symlink():
            errors.append(f"Review linked path {output}")
            continue
        old = output.read_bytes() if output.is_file() else None
        if old is not None and old.replace(b"\r\n", b"\n") == body.replace(b"\r\n", b"\n"):
            continue
        if args.write and (old is None or old.replace(b"\r\n", b"\n").startswith(SIGNATURE)):
            output.write_bytes(body)
        else:
            errors.append(f"Review {output.relative_to(ROOT)} before running with --write")
    if errors:
        sys.exit("\n".join(errors))
    print(f"Checked CLA 2.2, {len(pads)} Froglet packages and {len(folders)} standalone notices.")


if __name__ == "__main__":
    main()
