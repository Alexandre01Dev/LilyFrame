#!/bin/sh
# build-native.sh: native/libgraphic_angle.dylib, LilyFrame's ANGLE loader (native/graphic-angle with its C ABI, the
# Cargo feature `ffi`), for this Mac. Not ANGLE itself: the library loads the system's at run time. Offline: libc, the
# crate's one dependency, must be in cargo's cache already (it is wherever LilyFrame's native code has been built).
#   sh build-native.sh [target folder]
set -e
here=$(cd "$(dirname "$0")" && pwd)
crate="$here/../../native/graphic-angle"
target=${1:-${CARGO_TARGET_DIR:-$here/.target}}
CARGO_TARGET_DIR="$target" cargo rustc --manifest-path "$crate/Cargo.toml" --release --locked --offline --lib \
    --crate-type cdylib --features ffi -- -C link-arg=-Wl,-install_name,@rpath/libgraphic_angle.dylib
mkdir -p "$here/native"
cp "$target/release/libgraphic_angle.dylib" "$here/native/libgraphic_angle.dylib"
codesign -f -s - "$here/native/libgraphic_angle.dylib" 2>/dev/null || true
echo "$here/native/libgraphic_angle.dylib"
