#!/usr/bin/env bash
# Makes a plugin to copy into a project's Plugins folder: bindings/out/unreal/LilyFrame (or LilyFrame in the folder given), with the
# header, the examples and their pages, and the libraries of bindings/lib (bash bindings/build.sh), each in the folder of the
# platform it is for. The folder web beside them, the program that shows pages of the web, goes with the Mac's when it is there.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bindings="$(dirname "$here")"
plugin="${1:-$bindings/out/unreal}/LilyFrame"
rm -rf "$plugin"
mkdir -p "$plugin/Source/ThirdParty/LilyFrame/include" "$plugin/ExampleContent"/{Hud,Rules,Menu}
cp -R "$here/LilyFrame.uplugin" "$here/README.md" "$here/Examples" "$plugin/"
cp -R "$here/Source/LilyFrame" "$plugin/Source/"
cp "$bindings/../native/lilyframe-embed/include/lilyframe_embed.h" "$plugin/Source/ThirdParty/LilyFrame/include/"
# Include the first-party terms with the redistributable component.
mkdir -p "$plugin/LICENSES"
cp "$bindings/../LICENSE" "$plugin/"
cp "$bindings/../LICENSES/"{AGPL-3.0-only.txt,Community.md,Enterprise.md,EXCLUSIONS.md} "$plugin/LICENSES/"
cp "$bindings"/examples/hud.{fletx,moss} "$plugin/ExampleContent/Hud/"
cp "$bindings/examples/rules.flet" "$plugin/ExampleContent/Rules/"
cp "$bindings"/examples/menu.{html,css,js} "$plugin/ExampleContent/Menu/"
cp -R "$bindings/page" "$plugin/ExampleContent/Page"
packed=0
for file in "$bindings"/lib/{lib,}{lilyframe_embed,lilyframe_jsbridge,fletvm_dom}.{dylib,so,dll}; do
  if [ ! -f "$file" ]; then continue; fi
  case "$file" in
    *.dylib) platform=Mac ;;
    *.dll) platform=Win64 ;;
    *) platform=Linux ;;
  esac
  mkdir -p "$plugin/Binaries/ThirdParty/LilyFrame/$platform"
  cp "$file" "$plugin/Binaries/ThirdParty/LilyFrame/$platform/"
  packed=$((packed + 1))
done
if [ -d "$bindings/lib/web" ] && [ -d "$plugin/Binaries/ThirdParty/LilyFrame/Mac" ]; then
  cp -R "$bindings/lib/web" "$plugin/Binaries/ThirdParty/LilyFrame/Mac/"
fi
if [ "$packed" -eq 0 ]; then echo "No library in $bindings/lib: run bash bindings/build.sh first" >&2; exit 1; fi
echo "$plugin"
