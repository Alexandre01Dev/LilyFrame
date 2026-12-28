#!/usr/bin/env bash
# Local, reversible release of a built app. No publication or edits to host configuration.
set -euo pipefail
umask 077
action=${1:?release.sh stage|rollback|run <directory> [project folder]}
root=${2:?deployment directory is required}
mkdir -p "$root"
root=$(cd "$root" && pwd -P)
mkdir -p "$root/releases" "$root/state"
switch_link() {
    # os.replace also works on macOS, where mv can follow a directory symlink.
    python3 -I - "$root" "$1" "$2" <<'PY'
import os, sys
root, name, target = sys.argv[1:]
dest = os.path.join(root, name)
if os.path.lexists(dest) and not os.path.islink(dest):
    raise SystemExit("Reserved release name already exists")
temp = dest + ".stage-" + str(os.getpid())
os.symlink(target, temp)
os.replace(temp, dest)
PY
}
case "$action" in
    stage)
        project=$(cd "${3:?project folder}" && pwd -P)
        frog=${FROG:-frog}
        version=$(mktemp -d "$root/releases/app-XXXXXXXX")
        # Bind the native grant to the physical release directory before switching current.
        python3 -I - "$project" "$version" <<'PY'
from pathlib import Path
import shutil,sys
project,version=map(Path,sys.argv[1:])
workspace=version/"workspace"
(workspace/"examples").mkdir(parents=True)
(workspace/"packages").mkdir()
app=workspace/"examples"/project.name
app.mkdir()
for name in ["project.pad","frog.lock"]:
    shutil.copyfile(project/name,app/name)
shutil.copytree(project/"src",app/"src")
import json
lock=json.loads((app/"frog.lock").read_text())
for name,item in lock["packages"].items():
    if "path" not in item: raise SystemExit("Use local package sources for this release")
    folder=(app/item["path"]).resolve()
    if folder.parent != (workspace/"packages").resolve(): raise SystemExit("Expected packages beside examples")
    shutil.copytree((project/item["path"]).resolve(),folder,ignore=shutil.ignore_patterns(".git",".frog","build","target"))
(app/"build").mkdir()
for binary in (project/"build").glob("liblilykit.*"):
    shutil.copyfile(binary,app/"build"/binary.name)
PY
        (cd "$version/workspace/examples/$(basename "$project")"; "$frog" build --role server --variant prod -o "$version/server")
        python3 -I - "$version/server" <<'PY'
import os,selectors,subprocess,sys,tempfile,urllib.parse,http.client
with tempfile.TemporaryDirectory() as work:
    app=subprocess.Popen([sys.argv[1]],cwd=work,stdout=subprocess.PIPE,text=True,
        env=dict(PATH=os.environ["PATH"],LILY_ADDR="127.0.0.1:0",LILY_DSN=":memory:",LILY_DEV_HTTP="1"))
    try:
        with selectors.DefaultSelector() as selector:
            selector.register(app.stdout,selectors.EVENT_READ)
            if not selector.select(10):raise SystemExit("Smoke check timed out")
        url=urllib.parse.urlsplit(app.stdout.readline().strip())
        if url.hostname!="127.0.0.1" or not url.port:raise SystemExit("Missing loopback listener")
        c=http.client.HTTPConnection(url.hostname,url.port,timeout=4)
        c.request("GET","/health")
        if c.getresponse().status!=200:raise SystemExit("Health check failed")
    finally:
        if app.poll() is None:app.terminate()
        app.wait(timeout=8)
PY
        if [[ -L "$root/current" ]]; then switch_link previous "$(readlink "$root/current")"; fi
        switch_link current "$version"
        echo "Ready at $version" ;;
    rollback)
        [[ -L "$root/previous" && -x "$root/previous/server" ]] || { echo "No previous release"; exit 1; }
        old=$(readlink "$root/current")
        switch_link current "$(readlink "$root/previous")"
        switch_link previous "$old" ;;
    run)
        cd "$root/state"
        exec "$root/current/server" ;;
    *) echo "Use stage, rollback or run" >&2; exit 2 ;;
esac
