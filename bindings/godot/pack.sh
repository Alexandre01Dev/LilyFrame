#!/usr/bin/env bash
# Makes the Godot project of the examples, whole: bindings/out/godot (or godot in the folder given), with the C# binding, their
# pages and the libraries of bindings/lib (bash bindings/build.sh), each in the folder of its system. Its addons/lilyframe is
# what another project takes.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bindings="$(dirname "$here")"
project="${1:-$bindings/out}/godot"
addon="$project/addons/lilyframe"
rm -rf "$project"
mkdir -p "$project"
cp -R "$here/addons" "$here/hud" "$here/menu" "$here/rules" "$here/site" "$here/bound" "$here/project.godot" "$here/LilyFrameExample.csproj" "$here"/*.cs "$here"/*.tscn "$project/"
cp "$here/README.md" "$bindings"/csharp/LilyFrame{Embed,Bound}.cs "$addon/"
# Include the first-party terms with the redistributable component.
mkdir -p "$addon/LICENSES"
cp "$bindings/../LICENSE" "$addon/"
cp "$bindings/../LICENSES/"{AGPL-3.0-only.txt,Community.md,Enterprise.md,EXCLUSIONS.md} "$addon/LICENSES/"
cp "$bindings"/examples/hud.{fletx,moss} "$project/hud/"
cp "$bindings"/examples/menu.{html,css,js} "$project/menu/"
cp "$bindings/examples/rules.flet" "$project/rules/"
cp "$bindings/site/shop.html" "$project/bound/"
cp -R "$bindings/page" "$project/page"
packed=0
for file in "$bindings"/lib/{lib,}{lilyframe_embed,lilyframe_jsbridge,fletvm_dom}.{dylib,so,dll}; do
  if [ ! -f "$file" ]; then continue; fi
  case "$file" in
    *.dylib) system=macos ;;
    *.dll) system=windows ;;
    *) system=linuxbsd ;;
  esac
  mkdir -p "$addon/bin/$system"
  cp "$file" "$addon/bin/$system/"
  packed=$((packed + 1))
done
if [ "$packed" -eq 0 ]; then echo "No library in $bindings/lib: run bash bindings/build.sh first" >&2; exit 1; fi
# The program that shows pages of the web, where the library has one: macOS alone so far.
if [ -d "$bindings/lib/web" ]; then cp -R "$bindings/lib/web" "$addon/bin/macos/web"; fi
echo "$project"
