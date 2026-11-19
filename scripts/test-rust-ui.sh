#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
case "$(uname -s)" in
    Darwin) extension=dylib ;;
    Linux) extension=so ;;
    *) echo 'test-rust-ui.sh supports macOS and Linux only (64-bit).' >&2; exit 2 ;;
esac

case "$#:${1-}" in
    0:) ;;
    1:--offline-nuget)
        # Only use the pre-populated global cache; the local source has no NuGet packages.
        set -- -p:NuGetAudit=false "-p:RestoreSources=$root/native/lillyframe-ui" ;;
    *) echo 'Usage: scripts/test-rust-ui.sh [--offline-nuget]' >&2; exit 2 ;;
esac

for tool in cargo rustc dotnet; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "Missing '$tool': install a matching 64-bit Rust toolchain (Cargo and rustc) and .NET 10 SDK." >&2
        exit 1
    fi
done

cd "$root"
native="$root/native/lillyframe-ui"
tests="$root/tests/LillyFrame.UI.Interop.Tests"
export CARGO_TARGET_DIR="$native/target"

echo '== Rust unit tests (locked, offline) =='
cargo test --manifest-path "$native/Cargo.toml" --locked --offline
echo '== Rust host library (locked, offline) =='
cargo build --manifest-path "$native/Cargo.toml" --locked --offline
native_library="$CARGO_TARGET_DIR/debug/liblillyframe_ui.$extension"
if [ ! -f "$native_library" ]; then
    echo "Missing host-architecture Rust library: $native_library (check the Cargo build target)." >&2
    exit 1
fi

echo '== Native loader fixtures (test-only) =='
fixtures="$CARGO_TARGET_DIR/interop-loader-fixtures"
mkdir -p "$fixtures"
rustc --edition 2024 --crate-type cdylib --crate-name lf_ui_missing_batch \
    "$tests/NativeFixtures/loader_fixture.rs" -o "$fixtures/liblf_ui_missing_batch.$extension"
rustc --edition 2024 --crate-type cdylib --crate-name lf_ui_wrong_abi --cfg fixture_wrong_abi \
    "$tests/NativeFixtures/loader_fixture.rs" -o "$fixtures/liblf_ui_wrong_abi.$extension"
rustc --edition 2024 --crate-type cdylib --crate-name lf_ui_lifetime --cfg fixture_lifetime \
    "$tests/NativeFixtures/loader_fixture.rs" -o "$fixtures/liblf_ui_lifetime.$extension"

echo '== .NET interop tests (actual host library + loader fixtures) =='
LILLYFRAME_RUST_UI_LIBRARY="$native_library" LILLYFRAME_RUST_UI_FIXTURE_DIR="$fixtures" dotnet test \
    "$tests/LillyFrame.UI.Interop.Tests.csproj" -c Release -p:UseAppHost=false "$@"
