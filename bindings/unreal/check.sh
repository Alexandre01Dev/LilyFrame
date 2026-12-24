#!/usr/bin/env bash
# Checks the plugin with the real library and pages, without Unreal and without a window, in two parts:
#   check/check.cpp   what has nothing of Unreal's (LilyFrameView.h, LilyFrameKeys.h);
#   check/plugin.cpp  the rest and the examples, on stand-ins for Unreal's headers: check/stand-ins/CoreMinimal.h says what they
#                     are worth. What is for other systems, and the README's C++, is compiled only.
# check.sh [<a plugin that pack.sh made>]: that one, with its own header, pages and library, in place of this folder.
# Needs a C++20 compiler ($CXX, else c++). The library: $LILYFRAME_EMBED, else the one in bindings/lib. Froglet's compiler:
# $LILYFRAME_FROG, else the frog on the PATH; without one, all but the pages and the scripts in Froglet is checked.
# The pictures it saw are kept in bindings/out/unreal: menu.bmp, hud.bmp and site.bmp are the first part's, example-*.bmp the second's.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bindings="$(dirname "$here")"
case "$(uname)" in
  Darwin) system=Mac this=MAC others=(WINDOWS LINUX) name=liblilyframe_embed.dylib ;;
  *) system=Linux this=LINUX others=(WINDOWS MAC) name=liblilyframe_embed.so ;;
esac
if [ $# -gt 0 ]; then
  plugin="$(cd "$1" && pwd)"
  include="$plugin/Source/ThirdParty/LilyFrame/include"
  library="$plugin/Binaries/ThirdParty/LilyFrame/$system/$name"
else
  plugin="$here"
  include="$bindings/../native/lilyframe-embed/include"
  library="${LILYFRAME_EMBED:-$bindings/lib/$name}"
fi
if [ ! -f "$library" ]; then echo "No native library at $library (bash bindings/build.sh, or \$LILYFRAME_EMBED)" >&2; exit 1; fi
frog="${LILYFRAME_FROG-$(command -v frog || true)}"
cxx="${CXX:-c++}"
built="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$built"' EXIT
pictures="$bindings/out/unreal"
mkdir -p "$pictures"
flags=(-std=c++20 -Wall -Wextra -Wshadow -Werror -I "$plugin/Source/LilyFrame/Public" -I "$include")
sanitizers=(-fsanitize=address,undefined -fno-sanitize-recover=all)
build() { "$cxx" "${flags[@]}" ${sanitizers[@]+"${sanitizers[@]}"} "$@" -pthread; }
syntax() { "$cxx" "${flags[@]}" -fsyntax-only "$@"; }
echo 'int main() {}' > "$built/empty.cpp"
if ! { build "$built/empty.cpp" -o "$built/empty" && "$built/empty"; } 2> "$built/said"; then
  echo "the address and undefined behaviour sanitizers: not used, $cxx has none"
  sanitizers=()
fi

# (Copies: a page is built beside its source, and the checks change some.)
mkdir "$built/pages"
cp "$bindings"/examples/{hud.fletx,hud.moss,rules.flet,menu.html,menu.css,menu.js} "$built/pages/"
build "$here/check/check.cpp" -o "$built/check"
"$built/check" "$library" "$bindings/page" "$built/pages" "$frog" "$pictures"

echo "the plugin on the stand-ins for Unreal's headers"
content="$built/project/Content"
if [ $# -gt 0 ]; then
  mkdir "$built/project"
  cp -R "$plugin/ExampleContent" "$content"
  folder="$plugin"
else
  mkdir -p "$content"/{Hud,Rules,Menu}
  cp "$bindings"/examples/hud.{fletx,moss} "$content/Hud/"
  cp "$bindings/examples/rules.flet" "$content/Rules/"
  cp "$bindings"/examples/menu.{html,css,js} "$content/Menu/"
  cp -R "$bindings/page" "$content/Page"
  # (Where pack.sh would put the library, and what is beside it.)
  folder="$built/LilyFrame"
  mkdir -p "$folder/Binaries/ThirdParty/LilyFrame"
  ln -s "$(cd "$(dirname "$library")" && pwd)" "$folder/Binaries/ThirdParty/LilyFrame/$system"
fi
# (What the Header Tool would write.)
mkdir "$built/include"
for header in "$plugin"/Source/LilyFrame/Public/LilyFrameWidget.h "$plugin"/Examples/*.h; do
  : > "$built/include/$(basename "$header" .h).generated.h"
done
awk -v to="$built/include/listing" '/^```/ { if (!inside && /cpp$/) out = to (++count) ".inc"; else out = ""; inside = !inside; next } out { print > out }' "$plugin/README.md"
flags+=(-I "$here/check/stand-ins" -I "$built/include" -I "$plugin/Source/LilyFrame/Private" -I "$plugin/Examples")
sources=("$plugin"/Source/LilyFrame/Private/*.cpp "$plugin"/Examples/*.cpp)
# (As Unreal compiles: neither exceptions nor type information. One of the two is a packaged game, without an editor.)
syntax -fno-exceptions -fno-rtti "-DPLATFORM_${others[0]}=1" -DWITH_EDITOR=1 "${sources[@]}"
syntax -fno-exceptions -fno-rtti "-DPLATFORM_${others[1]}=1" -DWITH_EDITOR=0 "${sources[@]}"
syntax -Wno-unused-parameter "$here/check/readme.cpp"
build "-DPLATFORM_$this=1" -DWITH_EDITOR=1 "${sources[@]}" "$here/check/plugin.cpp" -o "$built/plugin"
"$built/plugin" "$built/project" "$folder" "$frog" "$pictures"
