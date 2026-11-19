#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
case "$(uname -s)" in
    Darwin) library=liblillyframe_ui.dylib ;;
    Linux) library=liblillyframe_ui.so ;;
    *) echo 'test-rust-ui.sh supports macOS and Linux only (64-bit).' >&2; exit 2 ;;
esac

case "$#:${1-}" in
    0:) ;;
    1:--offline-nuget)
        # Only use the pre-populated global cache; the local source has no NuGet packages.
        set -- -p:NuGetAudit=false "-p:RestoreSources=$root/native/lillyframe-ui" ;;
    *) echo 'Usage: scripts/test-rust-ui.sh [--offline-nuget]' >&2; exit 2 ;;
esac

native="$root/native/lillyframe-ui"
CARGO_TARGET_DIR="$native/target" cargo build --manifest-path "$native/Cargo.toml" --offline --locked
native_library="$native/target/debug/$library"
if [ ! -f "$native_library" ]; then
    echo "Missing host-architecture Rust library: $native_library" >&2
    exit 1
fi
LILLYFRAME_RUST_UI_LIBRARY="$native_library" dotnet test \
    "$root/tests/LillyFrame.UI.Interop.Tests/LillyFrame.UI.Interop.Tests.csproj" -c Release -p:UseAppHost=false "$@"
