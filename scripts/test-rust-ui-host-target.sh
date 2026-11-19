#!/bin/sh
set -eu

# Preserve trailing newlines in the path so preflight can reject them explicitly.
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P && printf '.')
root=${root%.}
newline=$(printf '\nx')
newline=${newline%x}
root=${root%"$newline"}
. "$root/scripts/rust-ui-host.sh"
case "$#:${1-}" in
    0:|1:--offline-nuget) ;;
    *) echo 'Usage: scripts/test-rust-ui-host-target.sh [--offline-nuget]' >&2; exit 2 ;;
esac
rust_ui_require_tools cargo rustc dotnet cc
cd "$root"
rust_ui_init_host

mkdir -p "$rust_ui_native/target"
sandbox=$(mktemp -d "$rust_ui_native/target/host-target-regression.XXXXXXXX")
echo "Isolated target regression artifacts: $sandbox"
mkdir "$sandbox/debug"
stale="$sandbox/debug/liblillyframe_ui.$rust_ui_extension"
tests="$root/tests/LillyFrame.UI.Interop.Tests"
# This is a genuine same-host dylib/so reporting ABI 99, not a cross binary or a corrupt file.
rustc --target "$rust_ui_host" --edition 2024 --crate-type cdylib --crate-name lf_ui_stale --cfg fixture_wrong_abi \
    "$tests/NativeFixtures/loader_fixture.rs" -o "$stale"

expected="$sandbox/$rust_ui_host/debug/liblillyframe_ui.$rust_ui_extension"
# A nonexistent triple would fail if passed to Cargo; never run any actual cross-compiled binary.
if ! CARGO_BUILD_TARGET=lf-ui-nonexistent-target CARGO_TARGET_DIR="$sandbox/inherited-dir" \
    LILLYFRAME_RUST_UI_TARGET_DIR="$sandbox" LILLYFRAME_RUST_UI_LIBRARY="$stale" \
    LILLYFRAME_RUST_UI_EXPECTED_LIBRARY="$expected" \
    "$root/scripts/test-rust-ui.sh" "$@" >"$sandbox/host-suite.log" 2>&1; then
    cat "$sandbox/host-suite.log" >&2
    exit 1
fi
cat "$sandbox/host-suite.log"
if [ ! -f "$expected" ] || ! grep -Fxq "Using Rust host library: $expected" "$sandbox/host-suite.log" \
    || ! grep -Fxq "C11 ABI smoke passed against $expected" "$sandbox/host-suite.log"; then
    echo "Host-target regression: did not build and test the expected artifact: $expected" >&2
    exit 1
fi

# Positive control for the trap: directing xUnit to the stale path must actually reach the ABI 99 rejection.
if LILLYFRAME_RUST_UI_LIBRARY="$stale" LILLYFRAME_RUST_UI_EXPECTED_LIBRARY="$stale" \
    dotnet test "$tests/LillyFrame.UI.Interop.Tests.csproj" \
    -c Release -p:UseAppHost=false --no-build --filter FullyQualifiedName~RealModuleHasExpectedAbiAndManagedLayouts \
    >"$sandbox/stale-rejected.log" 2>&1; then
    echo 'Host-target regression: xUnit unexpectedly accepted the stale library.' >&2
    exit 1
fi
if ! grep -Fq "but '$stale' reported 99." "$sandbox/stale-rejected.log"; then
    cat "$sandbox/stale-rejected.log" >&2
    echo 'Host-target regression: xUnit failed for a reason other than the stale ABI.' >&2
    exit 1
fi
echo "Host-target regression passed: used $expected; xUnit rejected the stale ABI 99 control."
"$root/scripts/test-rust-ui-reuse-bench-failures.sh"
"$root/scripts/test-rust-ui-path-safety.sh"
