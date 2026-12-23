#!/bin/sh
# build-native.sh: <project>/native/liblilyframe_webgl.dylib, LilyFrame's WebGL contexts with their C ABI (native/lilyframe-webgl,
# the Cargo feature `ffi`), for this Mac. Offline: its crates (graphic-angle, libc) must be in cargo's cache already.
# graphic.angle's own library is built by ../graphic.angle/build-native.sh; ANGLE itself is the system's.
# <project> is the folder of the program that uses the package (its project.pad names the file), this package's tests by
# default.
#   sh build-native.sh [project folder] [target folder]
set -e
here=$(cd "$(dirname "$0")" && pwd)
project=$(cd "${1:-$here/tests}" && pwd)
crate="$here/../../native/lilyframe-webgl"
target=${2:-${CARGO_TARGET_DIR:-$here/.target}}
CARGO_TARGET_DIR="$target" cargo rustc --manifest-path "$crate/Cargo.toml" --release --locked --offline --lib \
    --crate-type cdylib --features ffi -- -C link-arg=-Wl,-install_name,@rpath/liblilyframe_webgl.dylib
mkdir -p "$project/native"
cp "$target/release/liblilyframe_webgl.dylib" "$project/native/liblilyframe_webgl.dylib"
codesign -f -s - "$project/native/liblilyframe_webgl.dylib" 2>/dev/null || true
echo "$project/native/liblilyframe_webgl.dylib"
