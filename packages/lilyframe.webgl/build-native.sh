#!/bin/sh
# build-native.sh: native/liblilyframe_webgl.dylib, LilyFrame's WebGL contexts with their C ABI (native/lilyframe-webgl,
# the Cargo feature `ffi`), for this Mac. Offline: its crates (graphic-angle, libc) must be in cargo's cache already.
# graphic.angle's own library is built by ../graphic.angle/build-native.sh; ANGLE itself is the system's.
#   sh build-native.sh [target folder]
set -e
here=$(cd "$(dirname "$0")" && pwd)
crate="$here/../../native/lilyframe-webgl"
target=${1:-${CARGO_TARGET_DIR:-$here/.target}}
CARGO_TARGET_DIR="$target" cargo rustc --manifest-path "$crate/Cargo.toml" --release --locked --offline --lib \
    --crate-type cdylib --features ffi -- -C link-arg=-Wl,-install_name,@rpath/liblilyframe_webgl.dylib
mkdir -p "$here/native"
cp "$target/release/liblilyframe_webgl.dylib" "$here/native/liblilyframe_webgl.dylib"
codesign -f -s - "$here/native/liblilyframe_webgl.dylib" 2>/dev/null || true
echo "$here/native/liblilyframe_webgl.dylib"
