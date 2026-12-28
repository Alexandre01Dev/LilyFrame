#!/usr/bin/env bash
# Makes the Unity package, whole: bindings/out/unity/com.lilyframe.embed (or in the folder given), with the C# binding, the
# pages of the samples and the libraries of bindings/lib (bash bindings/build.sh), each in the folder of its system.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bindings="$(dirname "$here")"
package="${1:-$bindings/out/unity}/com.lilyframe.embed"
rm -rf "$package"
mkdir -p "$package"
cp -R "$here/package.json" "$here/README.md" "$here/Runtime" "$here/Samples~" "$here/Tests" "$package/"
cp "$bindings"/csharp/LilyFrame{Embed,Bound}.cs "$package/Runtime/"
# Include the first-party terms with the redistributable component.
mkdir -p "$package/LICENSES"
cp "$bindings/../LICENSE" "$package/"
cp "$bindings/../LICENSES/"{AGPL-3.0-only.txt,Community.md,Enterprise.md,EXCLUSIONS.md} "$package/LICENSES/"
cp "$bindings"/examples/hud.{fletx,moss} "$package/Samples~/Hud/"
cp "$bindings"/examples/menu.{html,css,js} "$package/Samples~/Menu/"
cp "$bindings/examples/rules.flet" "$package/Samples~/Rules/"
cp "$bindings/site/shop.html" "$package/Samples~/Bound/"
cp -R "$bindings/page" "$package/Samples~/Page/page"

# A file's or a folder's settings in Unity. Its identity comes from its path, so that a scene finds its scripts again after
# the package is replaced.
meta() {
  printf 'fileFormatVersion: 2\nguid: %s\n' "$(printf %s "com.lilyframe.embed/${1#"$package/"}" | shasum | cut -c 1-32)" > "$1.meta"
}

# The settings of a native library: the Editor of one system, and its players (1) or not (0).
plugin_meta() {
  local file="$1" editor="$2" player="$3" cpu="$4" shipped="$5"
  meta "$file"
  cat >> "$file.meta" <<END
PluginImporter:
  externalObjects: {}
  serializedVersion: 2
  iconMap: {}
  executionOrder: {}
  defineConstraints: []
  isPreloaded: 0
  isOverridable: 0
  isExplicitlyReferenced: 0
  validateReferences: 1
  platformData:
  - first:
      Any:
    second:
      enabled: 0
      settings: {}
  - first:
      Editor: Editor
    second:
      enabled: 1
      settings:
        CPU: $cpu
        DefaultValueInitialized: true
        OS: $editor
  - first:
      Standalone: $player
    second:
      enabled: $shipped
      settings:
        CPU: $cpu
  userData:
  assetBundleName:
  assetBundleVariant:
END
}

packed=0
for file in "$bindings"/lib/{lib,}{lilyframe_embed,lilyframe_jsbridge,fletvm_dom}.{dylib,so,dll}; do
  if [ ! -f "$file" ]; then continue; fi
  # What runs a Froglet page while it is written: a page that ships has none of it.
  case "$file" in *fletvm_dom.*) shipped=0 ;; *) shipped=1 ;; esac
  case "$file" in
    *.dylib) system=macOS editor=OSX player=OSXUniversal cpu=AnyCPU ;;
    *.dll) system=Windows editor=Windows player=Win64 cpu=x86_64 ;;
    *) system=Linux editor=Linux player=Linux64 cpu=x86_64 ;;
  esac
  mkdir -p "$package/Runtime/Plugins/$system"
  cp "$file" "$package/Runtime/Plugins/$system/"
  plugin_meta "$package/Runtime/Plugins/$system/$(basename "$file")" "$editor" "$player" "$cpu" "$shipped"
  packed=$((packed + 1))
done
if [ "$packed" -eq 0 ]; then echo "No library in $bindings/lib: run bash bindings/build.sh first" >&2; exit 1; fi
# The program that shows pages of the web, where the library has one: macOS alone so far. LilyFrameBuild.cs puts it in a player.
if [ -d "$bindings/lib/web" ]; then cp -R "$bindings/lib/web" "$package/Runtime/Plugins/macOS/web~"; fi

# (Unity does not see what ends with ~.)
find "$package" -mindepth 1 -name '*~' -prune -o -not -name '*.meta' -print | while read -r file; do
  if [ -d "$file" ]; then
    meta "$file"
    echo "folderAsset: yes" >> "$file.meta"
  elif [ ! -f "$file.meta" ]; then
    meta "$file"
  fi
done
echo "$package"
