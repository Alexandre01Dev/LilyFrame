#!/usr/bin/env bash
# Builds and runs check/check.cpp: the part of the plugin that has nothing of Unreal's, with the real library and pages.
# Needs a C++20 compiler ($CXX, else c++). The library: $LILYFRAME_EMBED, else the one in bindings/lib. Froglet's compiler:
# $LILYFRAME_FROG, else the frog on the PATH; without one, all but the page and the script in Froglet is checked.
# The pictures it saw are kept in bindings/out/unreal: menu.bmp, hud.bmp.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bindings="$(dirname "$here")"
library="${LILYFRAME_EMBED:-}"
for file in "$bindings"/lib/liblilyframe_embed.{dylib,so}; do
  if [ -z "$library" ] && [ -f "$file" ]; then library="$file"; fi
done
if [ ! -f "$library" ]; then echo "No native library: neither \$LILYFRAME_EMBED nor $bindings/lib has it (bash bindings/build.sh)" >&2; exit 1; fi
frog="${LILYFRAME_FROG-$(command -v frog || true)}"
built="$(mktemp -d)"
trap 'rm -rf "$built"' EXIT
"${CXX:-c++}" -std=c++20 -Wall -Wextra -O1 -I "$here/Source/LilyFrame/Public" -I "$bindings/../native/lilyframe-embed/include" \
  "$here/check/check.cpp" -o "$built/check" -pthread
# (Copies: a page is built beside its source, and the check changes some.)
mkdir -p "$built/pages" "$bindings/out/unreal"
cp "$bindings"/examples/{hud.fletx,hud.moss,rules.flet,menu.html,menu.css,menu.js} "$built/pages/"
"$built/check" "$library" "$bindings/page" "$built/pages" "$frog" "$bindings/out/unreal"
