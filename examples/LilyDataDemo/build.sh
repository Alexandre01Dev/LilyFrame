#!/usr/bin/env bash
# Compile Froglet in the actual deployment directory. The explicit native grant binds its canonical library file.
set -euo pipefail
cd "$(dirname "$0")"
frog=${FROG:-frog}
variant=${VARIANT:-prod}
mkdir -p build/site
case "$(uname -s)" in
    Darwin) ext=dylib ;;
    Linux) ext=so ;;
    *) echo "Expected macOS or Linux" >&2; exit 2 ;;
esac
if [[ ${1:-} == --prebuilt ]]; then
    test -f "build/liblilykit.$ext" || { echo "Missing native adapters" >&2; exit 1; }
else
    bash ../../packages/lilyframe.backend/build.sh build orm auth deploy storage websocket http
fi
"$frog" build --role client --variant "$variant" --platform web -o web
cp tools/{embed.flet,project.pad} web/{index.html,lilydata.js} ../../packages/lilyframe/browser.js ../../packages/lilyframe.realtime/live.js build/site/
# A page built with --no-direct-js comes with froglet-vm.js, the others without it.
rm -f build/site/froglet-vm.js
[[ ! -f web/froglet-vm.js ]] || cp web/froglet-vm.js build/site/
(cd build/site; "$frog" run embed.flet)
cp build/site/assets.flet src/
"$frog" build --role server --variant "$variant" -o build/demo
