"""wheel.py <bindings/python> <libraries> <notices> <version> <folder>: the package with its libraries, as a wheel. Nothing but Python: no
setuptools, so nothing to fetch. The same files give the same wheel."""
import base64
import hashlib
import pathlib
import re
import sys
import zipfile

package, libraries, notices, version, out = map(pathlib.Path, sys.argv[1:])
tag = "py3-none-macosx_13_0_arm64"  # (the libraries' own minimum: otool -l, minos)
info = f"lilyframe-{version}.dist-info"
about = (package / "pyproject.toml").read_text(encoding="utf-8")
summary, needs = (re.search(rf'^{key} = "(.*)"', about, re.M)[1] for key in ("description", "requires-python"))
files = {f"lilyframe/{f.name}": f.read_bytes() for f in sorted((package / "lilyframe").iterdir()) if f.suffix in (".py", ".typed")}
files.update({f"lilyframe/{f.name}": f.read_bytes() for f in sorted(libraries.glob("liblilyframe_*.dylib"))})
files[f"{info}/licenses/LICENSE"] = (package / "LICENSE").read_bytes()
files[f"{info}/licenses/THIRD-PARTY-NOTICES.txt"] = notices.read_bytes()
files[f"{info}/METADATA"] = (
    f"Metadata-Version: 2.4\nName: lilyframe\nVersion: {version}\nSummary: {summary}\nRequires-Python: {needs}\n"
    "License-File: LICENSE\nLicense-File: THIRD-PARTY-NOTICES.txt\nDescription-Content-Type: text/markdown\n\n"
    + (package / "README.md").read_text(encoding="utf-8")
).encode()
files[f"{info}/WHEEL"] = f"Wheel-Version: 1.0\nGenerator: lilyframe-kits\nRoot-Is-Purelib: false\nTag: {tag}\n".encode()
digest = lambda data: base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
record = "".join(f"{name},sha256={digest(data)},{len(data)}\n" for name, data in files.items())
files[f"{info}/RECORD"] = (record + f"{info}/RECORD,,\n").encode()
with zipfile.ZipFile(out / f"lilyframe-{version}-{tag}.whl", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as wheel:
    for name, data in files.items():
        entry = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
        entry.compress_type, entry.external_attr = zipfile.ZIP_DEFLATED, 0o100644 << 16
        wheel.writestr(entry, data)
