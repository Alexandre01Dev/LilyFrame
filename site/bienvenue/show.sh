#!/bin/sh
# Shows the visit: sh site/bienvenue/show.sh app [en|fr], or: sh site/bienvenue/show.sh web.
# KIT=<folder>: froglight, Engine.dylib and v8/. ENGINE=<file>: another Engine.dylib (by default the one that shows WebGL without a copy, once built). UNBOUND=<folder>: unbound-electron, which opens a window without the system's bar.
here=$(cd "$(dirname "$0")" && pwd); kit=${KIT:-$HOME/build/lf-kit-release}; unbound=${UNBOUND:-$HOME/RiderProjects/lf-wt/mac-perf/native/unbound-electron}; [ -d "$unbound" ] || unbound=$HOME/RiderProjects/LilyFrame/native/unbound-electron
fast=$here/built/Engine.dylib; [ -f "$fast" ] || fast=$HOME/CLionProjects/frogcpp-wt/mac-perf/cmake-build-release/Engine.dylib; [ -f "$fast" ] || fast=$kit/Engine.dylib; engine=${ENGINE:-$fast}
if [ "${1:-app}" = web ]; then echo "http://127.0.0.1:8940/bienvenue/built/voir.html?lang=${2:-en}"; exec python3 -m http.server 8940 --bind 127.0.0.1 --directory "$here/.."; fi
# built/native (sh build.sh built/native native) and built/froglight, a FrogLight whose native pages have WebGL and sounds: then the visit is native code, and the live pages of the web are there.
light="$kit/froglight"; visit="$here/built"; if [ -x "$here/built/froglight" ] && [ -f "$here/built/native/dist/app.html" ]; then light="$here/built/froglight"; visit="$here/built/native/dist"; fi
VISIT="$visit" VISIT_LANG="${2:-en}" UNBOUND_ELECTRON_FROGLIGHT="$light" FROG_ENGINE="$engine" FROG_JSBRIDGE="$kit/v8/lilyframe_jsbridge.dylib" exec node "$unbound/bin/unbound-electron.js" "$here/window"
