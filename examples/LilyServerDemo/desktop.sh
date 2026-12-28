#!/usr/bin/env bash
# Apple Silicon / macOS. Run from any folder with absolute executable paths.
set -euo pipefail
cd "$(dirname "$0")"
frog=${FROG:-frog}
mode=${1:-embedded}
case "$mode" in
    embedded|split|direct|all) ;;
    *) echo "usage: bash desktop.sh [embedded|split|direct|all]" >&2; exit 2 ;;
esac
pkg=$(cd ../../packages/lilyframe && pwd)
host="$pkg/desktop"
mkdir -p build/embedded
node "$pkg/rest/generate.mjs" notes.lily src api
if [[ $mode != direct ]]; then
    "$frog" build --role client --variant prod --platform web -o web
    cp "$pkg/browser.js" web/
fi
bundle() {
    # A page built with --no-direct-js comes with froglet-vm.js, the others without it.
    local machine=; [[ ! -f web/froglet-vm.js ]] || machine=froglet-vm.js
    node "$host/embed.mjs" web "build/$1.flet" "$2" index.html lilyserverdemo.js browser.js $machine
}
if [[ $mode == embedded || $mode == all ]]; then
    bundle embedded 0
    # The window source is a link input outside Froglet's own dependency cache.
    "$frog" build --role server --variant prod --no-cache --clang --cc "$host/clang" build/embedded.flet -o build/embedded/Notes
    bash "$host/app.sh" build/embedded/Notes build/Notes.app
fi
if [[ $mode == split || $mode == all ]]; then
    bundle standalone "${PORT:-8787}"
    "$frog" build --role server --variant prod --clang build/standalone.flet -o build/NotesServer
    /usr/bin/clang -fobjc-arc -framework AppKit -framework WebKit -Os "$host/Window.m" -o build/NotesClient
    bash "$host/app.sh" build/NotesClient build/NotesClient.app
fi
if [[ $mode == direct || $mode == all ]]; then
    light=${FROGLIGHT:-$(command -v froglight || true)}
    [[ -x "$light" && -f "$(dirname "$light")/Engine.dylib" ]] || {
        echo "Set FROGLIGHT to an executable beside its Engine.dylib." >&2; exit 2;
    }
    mkdir -p build/local
    cp desktop/device.html build/local/
    "$frog" build --role device --variant prod --lib --shared --name device -o build/local/.lily/froglet --page build/local/device.html
    bash "$host/app.sh" "$light" build/NotesLocal.app "$(dirname "$light")/Engine.dylib" build/local
fi
