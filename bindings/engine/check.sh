#!/usr/bin/env bash
# Builds gl.c, and metal.mm on a Mac, in build/, and checks both: no window, no person. Answers 0 or 1.
# Needs the libraries of bindings/lib (bindings/build.sh), a C compiler, SDL3 (pkg-config sdl3), and Froglet's compiler for the
# page: $LILYFRAME_FROG, or frog on the PATH. Without it, only the input is checked, on a page in HTML.
# Pictures of what was drawn: build/gl.bmp and build/metal.png. With --build, it only builds them.
set -uo pipefail
cd "$(dirname "$0")"
mkdir -p build
include=../../native/lilyframe-embed/include
failed=0
check() { if [ "$only" != --build ]; then "$@"; fi; }
only="${1:-}"

# The check saves the page's files, and a page is built beside them: here, in a copy.
pages="$(mktemp -d)"
trap 'rm -rf "$pages"' EXIT
cp ../examples/{hud.fletx,hud.moss,menu.html,menu.css,menu.js} "$pages"
[ -n "${LILYFRAME_FROG:-}" ] || command -v frog >/dev/null || export NO_FROG=1

echo "== OpenGL"
libraries="$(pkg-config --cflags --libs sdl3) -lm" || exit 1
if [ "$(uname)" = Linux ]; then libraries="$libraries -ldl"; fi
# shellcheck disable=SC2086
"${CC:-cc}" -std=c11 -O2 -Wall -Wextra gl.c -I"$include" $libraries -o build/gl &&
  check build/gl --check --pages "$pages" --capture build/gl.bmp || failed=1

if [ "$(uname)" = Darwin ]; then
  echo "== Metal, its validation on"
  clang++ -std=c++20 -fobjc-arc -O2 -Wall -Wextra -Wno-unused-parameter metal.mm -I"$include" \
    -framework AppKit -framework Metal -framework QuartzCore -o build/metal &&
    check env MTL_DEBUG_LAYER=1 MTL_SHADER_VALIDATION=1 build/metal --check --pages "$pages" --capture build/metal.png || failed=1
fi

if [ $failed = 0 ]; then echo "all right"; else echo "FAILED"; fi
exit $failed
