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
    0:) ;;
    1:--offline-nuget)
        # Only use the pre-populated global cache; the local source has no NuGet packages.
        set -- -p:NuGetAudit=false "-p:RestoreSources=$root/native/lillyframe-ui" ;;
    *) echo 'Usage: scripts/test-rust-ui.sh [--offline-nuget]' >&2; exit 2 ;;
esac

rust_ui_require_tools cargo rustc dotnet cc
cd "$root"
rust_ui_init_host
tests="$root/tests/LillyFrame.UI.Interop.Tests"

echo "== Rust unit tests ($rust_ui_host, locked, offline) =="
cargo test --manifest-path "$rust_ui_manifest" --target "$rust_ui_host" --locked --offline
rust_ui_build_library debug

# Isolate the executable; remove only our mktemp-created directory and its known output file.
run_c_smoke() (
    smoke_dir=$(mktemp -d "$CARGO_TARGET_DIR/c11-smoke.XXXXXXXX")
    trap 'rm -f "$smoke_dir/smoke"; rmdir "$smoke_dir"' 0
    trap 'exit 1' HUP INT TERM
    case "$rust_ui_extension" in
        so) set -- -ldl ;;
        *) set -- ;;
    esac
    cc -std=c11 -Wall -Wextra -Werror -I "$rust_ui_native/include" \
        "$rust_ui_native/tests/c_abi_smoke.c" -o "$smoke_dir/smoke" "$@"
    "$smoke_dir/smoke" "$rust_ui_library"
)
echo '== C11 header and runtime smoke =='
run_c_smoke

echo '== Native loader fixtures (test-only) =='
fixtures="$CARGO_TARGET_DIR/$rust_ui_host/interop-loader-fixtures"
mkdir -p "$fixtures"
rustc --target "$rust_ui_host" --edition 2024 --crate-type cdylib --crate-name lf_ui_missing_batch \
    "$tests/NativeFixtures/loader_fixture.rs" -o "$fixtures/liblf_ui_missing_batch.$rust_ui_extension"
rustc --target "$rust_ui_host" --edition 2024 --crate-type cdylib --crate-name lf_ui_wrong_abi --cfg fixture_wrong_abi \
    "$tests/NativeFixtures/loader_fixture.rs" -o "$fixtures/liblf_ui_wrong_abi.$rust_ui_extension"
rustc --target "$rust_ui_host" --edition 2024 --crate-type cdylib --crate-name lf_ui_lifetime --cfg fixture_lifetime \
    "$tests/NativeFixtures/loader_fixture.rs" -o "$fixtures/liblf_ui_lifetime.$rust_ui_extension"
rustc --target "$rust_ui_host" --edition 2024 --crate-type cdylib --crate-name lf_ui_document_wrong_abi \
    --cfg fixture_document_wrong_abi "$tests/NativeFixtures/loader_fixture.rs" \
    -o "$fixtures/liblf_ui_document_wrong_abi.$rust_ui_extension"

echo "== .NET interop tests ($rust_ui_library + loader fixtures) =="
LILLYFRAME_RUST_UI_LIBRARY="$rust_ui_library" LILLYFRAME_RUST_UI_FIXTURE_DIR="$fixtures" dotnet test \
    "$tests/LillyFrame.UI.Interop.Tests.csproj" -c Release -p:UseAppHost=false "$@"
