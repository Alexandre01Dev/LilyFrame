"""manifest.py <folder of archives> <version> <address the archives are published at>: frog-extension.json beside them, which `frog embed --for` reads: for each kit its
language, the line that runs its example (its README's own) and, for each system, the archive with its size and its SHA-256."""
import hashlib
import json
import pathlib
import re
import sys
import zipfile

out, version, address = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3].rstrip("/")
languages = {"c": "C and C++", "python": "Python", "swift": "Swift", "java": "Java", "csharp": "C#", "node": "JavaScript (Node)", "rust": "Rust", "avalonia": "C# (Avalonia)", "godot": "Godot"}
typed = {"c": "cpp", "python": "python", "csharp": "csharp", "rust": "rust", "avalonia": "csharp", "godot": "csharp"}
kits = []
for name, language in languages.items():
    systems, run = {}, ""
    for archive in sorted(out.glob(f"lilyframe-{name}-{version}-*.zip")):
        data = archive.read_bytes()
        with zipfile.ZipFile(archive) as files:
            run = next(line.strip() for line in files.read(f"{archive.stem}/README.md").decode().splitlines() if line.startswith("    "))
        system = re.fullmatch(rf"lilyframe-{name}-{re.escape(version)}-(.+)", archive.stem)[1]
        systems[system] = {"url": f"{address}/{archive.name}", "folder": archive.stem, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
    if systems:
        kits.append({"name": name, "language": language, "run": run, **({"types": typed[name]} if name in typed else {}), "systems": systems})
manifest = {"format": 1, "id": "lilyframe", "name": "LilyFrame", "version": version, "publisher": "LilyFrame", "description": "What a program of another language needs to show a page", "kits": kits}
(out / "frog-extension.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
print(f"frog-extension.json: {len(kits)} kits")
