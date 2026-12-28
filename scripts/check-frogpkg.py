"""Validate Frogpkg pages and type-check the distributed examples without running package code."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PACKAGES = ROOT / "packages"
FROG = shutil.which(os.environ.get("FROG", "frog"))
# Only these reviewed examples may use these capabilities when installing local dependencies.
PERMISSIONS = {
    "fs": {"lily.app"},
    "net": {"lilyframe", "lilyframe.auth", "lilyframe.crud", "lilyframe.deploy",
            "lilyframe.http", "lilyframe.realtime", "lilyframe.storage", "lilyframe.websocket"},
    "ffi": {"engine.shader", "graphic.angle", "lilyframe.webgl", "lilyframe.backend",
            "lilyframe.database", "lilyframe.auth", "lilyframe.orm", "lilyframe.crud",
            "lilyframe.deploy", "lilyframe.http", "lilyframe.openapi", "lilyframe.storage",
            "lilyframe.websocket", "lilyframe.realtime"},
}


RUNNABLE = {
    "lily.router", "lily.workspace", "lily.app", "lilyframe.rest", "graphic.willow",
    "lilyframe.backend", "lilyframe.database", "lilyframe.cache", "lilyframe.forms",
    "lilyframe.orm", "lilyframe.openapi", "lilyframe.ssr",
}


def frog(folder, *args):
    result = subprocess.run([FROG, *args], cwd=folder, stdin=subprocess.DEVNULL,
                            text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=90)
    if result.returncode:
        raise SystemExit(f"{folder.name} {args[0]} failed\n{result.stdout}")


def run_example(name, folder, role, source):
    if name in PERMISSIONS["ffi"]:
        suffix = "dylib" if os.uname().sysname == "Darwin" else "so"
        library = ROOT / "examples" / "LilyDataDemo" / "build" / f"liblilykit.{suffix}"
        if not library.is_file():
            raise SystemExit("Build LilyDataDemo before running native package examples")
        (folder / "build").mkdir()
        shutil.copyfile(library, folder / "build" / library.name)
    env = dict(os.environ, LILY_DSN=":memory:", LILY_DRIVER="sqlite3")
    result = subprocess.run([FROG, "run", *role, source], cwd=folder, stdin=subprocess.DEVNULL,
                            text=True, env=env, timeout=90, check=True, stdout=subprocess.PIPE)
    print(result.stdout.strip())


def extra_calls(package, items):
    """Compiler hooks, Fletx exports and explicit constructors have no independent API entries."""
    names = set()
    sources = {}
    for item in items:
        if item["kind"] != "class":
            continue
        source = item["source"]
        path = package / source["path"]
        if path not in sources:
            sources[path] = path.read_text().splitlines()
        lines = sources[path]
        for line in lines[source["line"]:]:
            if line.startswith("}"):
                break
            if re.match(r"\s+init\(", line):
                names.add(item["qualified_name"] + ".init")
                break
    # Compiler hooks can live outside the importable module tree.
    manifest = package / "froglet-package.json"
    if manifest.is_file():
        descriptor = json.loads(manifest.read_text())
        for feature in descriptor.get("features", []):
            for syntax in feature.get("syntaxes", []):
                for hook in syntax.get("lowering", {}).get("declarations", []):
                    if hook.get("kind") == "froglet":
                        names.add(f"{package.name}.{Path(hook['module']).stem}.{hook['function']}")
    for path in package.rglob("*.fletx"):
        local = path.relative_to(package)
        if set(local.parts) & {"examples", "tests", "docs", "build", "native", ".frog"}:
            continue
        module = ".".join([package.name, *local.with_suffix("").parts[1:]])
        record = None
        for line in path.read_text().splitlines():
            function = re.match(r"export (?:async )?fun (\w+)", line)
            if function:
                names.add(f"{module}.{function[1]}")
            declaration = re.match(r"export record (\w+)", line)
            if declaration:
                record = declaration[1]
            if record:
                for field in re.findall(r"(\w+):\s*fun\(", line):
                    names.add(f"{module}.{record}.{field}")
                if "}" in line:
                    record = None
    return names


def check_reference(package, generated, items):
    reference = (generated / "reference.md").read_text()
    sections = re.split(r"^### `([^`]+)`\n", reference, flags=re.MULTILINE)
    entries = dict(zip(sections[1::2], sections[2::2]))
    names = extra_calls(package, items)
    for item in items:
        name = item["qualified_name"]
        if not item.get("summary", "").strip():
            raise SystemExit(f"Missing API summary for {name}")
        callback = item["kind"] == "field" and re.search(r":\s*fun\(", item["signature"])
        if item["kind"] not in ("function", "method") and not callback:
            continue
        names.add(name)
        doc = item.get("doc", "")
        entry = entries.get(name, "")
        if item["signature"] not in entry:
            raise SystemExit(f"Missing or outdated signature for {name}")
        for label in ("Failure behavior", "Example"):
            block = doc.partition(f"**{label}**")[2].split("\n\n**")[0].strip()
            if not block or block not in entry:
                raise SystemExit(f"{label} missing or inconsistent for {name}")
    if len(entries) != len(sections[1::2]) or set(entries) != names:
        raise SystemExit(f"Duplicate or mismatched reference entries for {package.name}: {sorted(set(entries) ^ names)}")
    for name, entry in entries.items():
        example = re.search(r"\*\*Example\*\*\s+```froglet\n(.+?)\n```", entry, re.DOTALL)
        target = name.split(".")[-2 if name.endswith(".init") else -1]
        if not example or not re.search(rf"\b{re.escape(target)}(?:<[^()]+>)?\(", example[1]):
            raise SystemExit(f"Missing call example for {name}")
        if not re.search(r"\*\*Failure behavior\*\*\s+\S", entry):
            raise SystemExit(f"Missing failure behavior for {name}")
    return len(entries)


def verify(package, workspace, output, execute, advanced):
    name = package.name
    docs = package / "docs"
    generated = output / name / "docs"
    if not (docs / "frogdoc.json").is_file():
        raise SystemExit(f"{name} needs docs/frogdoc.json")
    frog(ROOT, "doc", str(package), "--frogpkg", "--output", str(generated))
    nav = json.loads((generated / "frogdoc.json").read_text())
    model = json.loads((generated / nav["api"]).read_text())
    identity = {key: model["package"][key] for key in ("name", "version")}
    if identity["name"] != name or nav["package"] != identity or not model["items"]:
        raise SystemExit(f"{name} has inconsistent documentation metadata")
    samples = [e["path"] for e in nav["examples"]]
    mains = [p for p in samples if p in ("examples/main.flet", "examples/main.fletx")]
    if len(mains) != 1 or "examples/project.pad" not in samples:
        raise SystemExit(f"{name} needs an example program and its project.pad")
    pages = {p["path"] for p in nav["pages"]}
    if not {"index.md", "setup.md", "reference.md", "advanced.md"} <= pages:
        raise SystemExit(f"{name} needs a guide, setup, reference and advanced tutorial")
    count = check_reference(package, generated, model["items"])
    tutorials = [p for p in samples if p in ("examples/advanced.flet", "examples/advanced.fletx")]
    if len(tutorials) != 1:
        raise SystemExit(f"{name} needs one advanced program")
    for page, source in [("index.md", mains[0]), ("advanced.md", tutorials[0])]:
        if (generated / source).read_text().strip() not in (generated / page).read_text():
            raise SystemExit(f"{name} must show the checked source {source} in {page}")
    folder = workspace / "examples" / name
    shutil.copytree(generated / "examples", folder)
    grants = []
    for capability, allowed in PERMISSIONS.items():
        if name in allowed:
            grants.extend(["--allow-capability", capability])
    frog(folder, "install", *grants)
    for sample in (mains[0], tutorials[0]):
        source = folder / Path(sample).name
        role = ["--role", "server"] if source.read_text().startswith("role server") else []
        frog(folder, "check", "--no-fix", *role, source.name)
        if execute and advanced == (sample == tutorials[0]):
            run_example(name, folder, role, source.name)
    print(f"ok {name}  {len(model['items'])} symbols  {count} calls  2 examples", flush=True)
    return len(model["items"]), count


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="new directory for generated Frogpkg documentation")
    parser.add_argument("--run", choices=sorted(RUNNABLE), help="run one local example in a temporary project")
    parser.add_argument("--advanced", action="store_true", help="select the advanced program for --run")
    args = parser.parse_args()
    if args.advanced and not args.run:
        parser.error("--advanced requires --run PACKAGE")
    if not FROG:
        raise SystemExit("Set FROG to the self-hosted compiler")
    with tempfile.TemporaryDirectory() as temp:
        workspace = Path(temp)
        (workspace / "packages").symlink_to(PACKAGES, target_is_directory=True)
        output = args.output.resolve() if args.output else workspace / "output"
        if PACKAGES == output or PACKAGES in output.parents or output.exists():
            raise SystemExit("Choose a new directory outside packages")
        output.mkdir(parents=True)
        packages = sorted(p.parent for p in PACKAGES.glob("*/project.pad"))
        if args.run:
            packages = [p for p in packages if p.name == args.run]
        if not packages:
            raise SystemExit("No local packages")
        totals = [verify(p, workspace, output, bool(args.run), args.advanced) for p in packages]
        symbols, calls = zip(*totals)
        print(f"Verified {len(packages)} package guides, {len(packages) * 2} programs, "
              f"{sum(symbols)} API symbols and {sum(calls)} call examples")


if __name__ == "__main__":
    main()
