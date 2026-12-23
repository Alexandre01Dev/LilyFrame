#!/usr/bin/env bash
# Builds the two libraries every binding loads, and puts them side by side in bindings/lib: lilyframe_embed (the page: its
# layout, its drawing, the C interface of native/lilyframe-embed/include/lilyframe_embed.h) and lilyframe_jsbridge (its
# scripts; without it a page is shown and does not run). An application ships both, side by side.
set -euo pipefail
bindings="$(cd "$(dirname "$0")" && pwd)"
native="$bindings/../native"
target="${CARGO_TARGET_DIR:-$native/lilyframe-embed/target}"
(cd "$native/lilyframe-embed" && cargo build --release --target-dir "$target")
(cd "$native/lilyframe-jsbridge" && cargo build --release --no-default-features --target-dir "$target")
mkdir -p "$bindings/lib"
for name in lilyframe_embed lilyframe_jsbridge; do
  for file in "lib$name.dylib" "lib$name.so" "$name.dll" "$name.dll.lib"; do
    # (Another file, then its name: a program that runs keeps the one it loaded.)
    if [ -f "$target/release/$file" ]; then cp "$target/release/$file" "$bindings/lib/$file.new" && mv "$bindings/lib/$file.new" "$bindings/lib/$file"; fi
  done
done
ls -l "$bindings/lib"
