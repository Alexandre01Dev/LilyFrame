"""Validate Frogpkg pages and type-check the distributed examples without running package code."""
import argparse
import json
import os
from pathlib import Path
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
    "lily.router", "lily.workspace", "lily.app", "lilyframe.rest",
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


def verify(package, workspace, output, execute):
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
    folder = workspace / "examples" / name
    shutil.copytree(generated / "examples", folder)
    main = folder / Path(mains[0]).name
    grants = []
    for capability, allowed in PERMISSIONS.items():
        if name in allowed:
            grants.extend(["--allow-capability", capability])
    frog(folder, "install", *grants)
    role = ["--role", "server"] if main.read_text().startswith("role server") else []
    frog(folder, "check", "--no-fix", *role, main.name)
    if execute:
        run_example(name, folder, role, main.name)
    print(f"ok {name}  {len(model['items'])} symbols  {main.name}", flush=True)
    return len(model["items"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="new directory for generated Frogpkg documentation")
    parser.add_argument("--run", choices=sorted(RUNNABLE), help="run one local example in a temporary project")
    args = parser.parse_args()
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
        symbols = sum(verify(package, workspace, output, bool(args.run)) for package in packages)
        print(f"Verified {len(packages)} package guides and examples, {symbols} API symbols")


if __name__ == "__main__":
    main()
