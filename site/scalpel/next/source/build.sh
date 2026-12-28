#!/bin/bash
# build.sh <empty work folder>: compiles Scalpel v4's window for this page, into ../window (a minute or two).
# machine.js and host.js, in ../window, are written by hand: nothing here touches them.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
work="$1"
tools="${SCALPEL_TOOLS:-$HOME/dev/alexandre/lilyframe/native/unbound-electron/tools}"
frog="${FROG:-$HOME/build/site-frog/frog}"
export CC="${CC:-$HOME/build/macos-shims/clang}" FROG_REPO_ROOT="${FROG_REPO_ROOT:-$HOME/build/froglet-main}"

python3 "$here/gather.py" "$tools" "$work"
node "$here/recordings.mjs" "$work/src/recordings.flet"
mkdir "$work/web"
cp "$here/page.fletx" "$work/web/main.fletx"
printf '<!doctype html><html><head><meta charset="utf-8"><title>Scalpel</title></head><body>\n<script type="application/froglet" src="main.fletx"></script></body></html>\n' > "$work/web/index.html"
cd "$work"
# finish.py changes froglet-vm.js, which a frog writes when it is asked to, or when it has no other form.
machine=; if "$frog" help build 2>/dev/null | grep -q -- --no-direct-js; then machine=--no-direct-js; fi
"$frog" build --target web web -o "$work/built" $machine
mkdir -p "$here/../window/icons"
cp "$tools/scalpel-window/v4/public/icons/scalpel-64.png" "$here/../window/icons/"
python3 "$here/finish.py" "$work/built" "$here/../window"
