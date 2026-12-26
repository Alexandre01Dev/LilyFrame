#!/usr/bin/env bash
# Builds what shows pages of the web, and puts it in bindings/lib/web, beside the library: froglight (LilyFrame's browser
# program), FrogEngine's Engine.dylib, which draws for it, and the libraries that one needs. An application that shows no page of
# the web ships without this folder. macOS on Apple's processors. Engine.dylib: $FROG_ENGINE, else FrogEngine-CPP's own build.
set -euo pipefail
bindings="$(cd "$(dirname "$0")" && pwd)"
native="$bindings/../native"
target="${CARGO_TARGET_DIR:-$native/lilyframe-embed/target}"
engine="${FROG_ENGINE:-$HOME/CLionProjects/FrogEngine-CPP/cmake-build-release/Engine.dylib}"
[ "$(uname -s)-$(uname -m)" = Darwin-arm64 ] || { echo "web.sh: pages of the web are shown on macOS, on Apple's processors, only" >&2; exit 1; }
[ -f "$engine" ] || { echo "web.sh: no Engine.dylib at $engine: name one in \$FROG_ENGINE" >&2; exit 1; }
# (Without `inspector` it does not compile: src/inspector_off.rs lacks compose and text_caret, which src/main.rs calls.)
(cd "$native/froglight" && cargo build --release --no-default-features --features inspector --target-dir "$target")

mkdir -p "$bindings/lib"
made="$bindings/lib/web.new"
rm -rf "$made"
mkdir "$made"
cp "$target/release/froglight" "$made/froglight"
cp "$engine" "$made/Engine.dylib"
# What a file asks for, but what every Mac has: a copy of each beside it, asked for there.
own() { otool -L "$1" | tail -n +2 | awk '{ print $1 }' | grep -v '^/usr/lib/\|^/System/\|^@loader_path/\|^@rpath/' || true; }
todo=("$made/froglight" "$made/Engine.dylib")
while [ "${#todo[@]}" -gt 0 ]; do
  file="${todo[0]}"
  todo=("${todo[@]:1}")
  chmod u+w "$file"
  case "$file" in *.dylib) install_name_tool -id "@loader_path/$(basename "$file")" "$file" 2> /dev/null ;; esac
  for needed in $(own "$file"); do
    name="$(basename "$needed")"
    if [ ! -f "$made/$name" ]; then
      cp -L "$needed" "$made/$name"
      todo+=("$made/$name")
    fi
    install_name_tool -change "$needed" "@loader_path/$name" "$file" 2> /dev/null
  done
  # (@rpath names of a library that lies beside the one that asks: Homebrew's brotli does so.)
  for needed in $(otool -L "$file" | tail -n +2 | awk '{ print $1 }' | grep '^@rpath/' || true); do
    name="$(basename "$needed")"
    if [ ! -f "$made/$name" ]; then
      from="$(find -L /opt/homebrew/lib -maxdepth 1 -name "$name" | head -n 1)"
      [ -n "$from" ] || { echo "web.sh: $file asks for $needed, which was not found" >&2; exit 1; }
      cp -L "$from" "$made/$name"
      todo+=("$made/$name")
    fi
    install_name_tool -change "$needed" "@loader_path/$name" "$file" 2> /dev/null
  done
done
# (A changed file has lost its signature, and Apple's processors run none without one.)
for file in "$made"/*; do codesign --force --sign - "$file" 2> /dev/null; done
for file in "$made"/*; do
  if otool -L "$file" | tail -n +2 | grep -q '/opt/homebrew\|/usr/local/\|@rpath/'; then
    echo "web.sh: $file still asks for a library another Mac has not:" >&2
    otool -L "$file" >&2
    exit 1
  fi
done
# (Another folder, then its name: a program that runs keeps the files it opened.)
rm -rf "$bindings/lib/web.old"
if [ -d "$bindings/lib/web" ]; then mv "$bindings/lib/web" "$bindings/lib/web.old"; fi
mv "$made" "$bindings/lib/web"
rm -rf "$bindings/lib/web.old"
ls -l "$bindings/lib/web"
