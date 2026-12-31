#!/bin/sh
# A release build on a Mac at its smallest, with nothing left out of it: sh native/release.sh <crate> [cargo's arguments]
#   froglight                                                        FrogLight
#   froglight --no-default-features --features webgl,static-engine   an application's: no inspector, FrogEngine linked in
#   froglight-lite, lilyframe-jsbridge [--features v8]
# What it adds to `cargo build --release`:
#   - the compact unwinding tables for Rust's functions too: LLVM writes the DWARF ones, eight times larger, for every
#     function whose personality is not a C++ or Objective-C one;
#   - LLD where rustup has it (LILYFRAME_LD=system for Apple's), which folds functions of the same code into one;
#   - no table of where functions start (debuggers read it, of a program without symbols);
#   - a signature by pages of 16 KB, an Apple silicon Mac's own, not 4.
# RUSTFLAGS given are kept: --remap-path-prefix (docs/froglight.md, "What a package says of its maker").
set -eu
[ "$(uname -s)-$(uname -m)" = Darwin-arm64 ] || { echo "release.sh: for a Mac with Apple silicon" >&2; exit 1; }
crate=${1:?froglight, froglight-lite or lilyframe-jsbridge}; shift
cd "$(dirname "$0")/$crate"
flags="-Cllvm-args=-emit-compact-unwind-non-canonical -Clink-arg=-Wl,-no_function_starts -Clink-arg=-Wl,-no_data_in_code_info"
case $crate in
    lilyframe-jsbridge) what=--lib file=liblilyframe_jsbridge.dylib flags="$flags -Clink-arg=-Wl,-install_name,@loader_path/liblilyframe_jsbridge.dylib";;
    *) what="--bin $crate" file=$crate;;
esac
if [ "${LILYFRAME_LD:-}" != system ]; then
    for lld in "${RUSTUP_HOME:-$HOME/.rustup}"/toolchains/*/lib/rustlib/aarch64-apple-darwin/bin/gcc-ld/ld64.lld; do
        [ -x "$lld" ] && flags="$flags -Clink-arg=-fuse-ld=$lld -Clink-arg=-Wl,--icf=all -Clink-arg=-Wl,--deduplicate-strings" && break
    done
fi
export RUSTFLAGS="${RUSTFLAGS:-} $flags" MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-13.0}
cargo build --release --locked $what "$@"
out=${CARGO_TARGET_DIR:-target}/release/$file
codesign --force --sign - --pagesize 16384 "$out" 2>/dev/null
echo "$out: $(stat -f %z "$out") bytes"
