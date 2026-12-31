"""The two paths of lily.app write the same app: this runs src/main.flet against each and compares what it prints.

- native: src/app.flet (`use lily.app;` + `app Demo { ... }`), lowered by the compiler (lily.app's froglet lowering);
- generated: the same app file at the root of a twin project, LilyAppDemo's tools/lily.flet, and src/app.flet replaced by the
  model.fletx it writes.

    python3 tools/parity.py       (FROG_CLI: the frog to use; `frog` on PATH otherwise)

The twin lives in examples/.parity-LilyAppNative while it runs (beside this project, so that frog.lock's path to
lily.app still holds) and is removed afterwards. Exit code 0 when both print the same lines.
"""
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TWIN = os.path.join(os.path.dirname(HERE), ".parity-LilyAppNative")
DEMO = os.path.join(os.path.dirname(HERE), "LilyAppDemo")
FROG = os.environ.get("FROG_CLI", "frog")


def run(args, cwd):
    done = subprocess.run([FROG, *args], cwd=cwd, capture_output=True, text=True, encoding="utf-8")
    lines = [line for line in (done.stdout + done.stderr).splitlines()
             if not line.startswith("·") and "installed in" not in line]
    return done.returncode, lines


def twin():
    if os.path.exists(TWIN):
        shutil.rmtree(TWIN)
    os.makedirs(os.path.join(TWIN, "src", "gen"))
    shutil.copytree(os.path.join(DEMO, "locales"), os.path.join(TWIN, "locales"))
    for name in ("frog.lock",):
        shutil.copy(os.path.join(HERE, name), os.path.join(TWIN, name))
    for name in ("main.flet", "projets.flet"):
        shutil.copy(os.path.join(HERE, "src", name), os.path.join(TWIN, "src", name))
    shutil.copy(os.path.join(HERE, "src", "app.flet"), os.path.join(TWIN, "app.flet"))
    shutil.copytree(os.path.join(DEMO, "tools"), os.path.join(TWIN, "tools"))
    with open(os.path.join(TWIN, "project.pad"), "w", encoding="utf-8") as pad:
        pad.write('project {\n    include std\n    capability fs-read "."\n    capability fs "src/gen"\n'
                  '    sources = "src"\n    dependencies {\n        lily.app { path = "../../packages/lily.app" }\n'
                  '    }\n}\n')


def main():
    code, native = run(["run", "src/main.flet", "--entry", "main"], HERE)
    if code != 0:
        print("native path failed:\n" + "\n".join(native))
        return 1
    twin()
    try:
        code, out = run(["run", "tools/lily.flet", "--", "gen", "app.flet", "--out", "src/gen", "--module", "gen"], TWIN)
        if code != 0:
            print("lily gen failed:\n" + "\n".join(out))
            return 1
        shutil.copy(os.path.join(TWIN, "src", "gen", "model.fletx"), os.path.join(TWIN, "src", "app.flet"))
        shutil.rmtree(os.path.join(TWIN, "src", "gen"))
        code, generated = run(["run", "src/main.flet", "--entry", "main"], TWIN)
        if code != 0:
            print("generated path failed:\n" + "\n".join(generated))
            return 1
    finally:
        shutil.rmtree(TWIN, ignore_errors=True)
    if native != generated:
        print("the two paths differ:")
        for index in range(max(len(native), len(generated))):
            left = native[index] if index < len(native) else "(none)"
            right = generated[index] if index < len(generated) else "(none)"
            print(("  " if left == right else "! ") + left + "  |  " + right)
        return 1
    print(f"parity: {len(native)} lines, the same on both paths")
    return 0


if __name__ == "__main__":
    sys.exit(main())
