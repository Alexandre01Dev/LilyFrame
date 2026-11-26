#!/bin/sh
# The shared host's C ABI (native/lilyframe-host, include/lilyframe_host.h, host ABI 3; LILYFRAME_PLAN.md §2.3b, H4.1,
# H4.3) checked from its three sides: the Rust tests (which leave their bundle in a fixture folder), the header compiled
# by the C compiler (tests/header.rs), and the C# binding (RustHostViewTests) reading the same bundle back through the
# library. LFH_JSBRIDGE (a build of native/lilyframe-jsbridge) runs the live pages' tests too (tests/live_abi.rs,
# tests/abi_security.rs, the binding's OpenSite); without it they are skipped.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
host="$root/native/lilyframe-host"
fixtures=$(mktemp -d "${TMPDIR:-/tmp}/lfh-fixtures.XXXXXXXX")
trap 'rm -rf -- "$fixtures"' EXIT

echo '== Rust: the host crate (lib, end to end, header) =='
(cd "$host" && LFH_FIXTURE_DIR="$fixtures" cargo test --release --lib --tests)
(cd "$host" && cargo build --release --lib)

case "$(uname -s)" in
    Darwin) library="$host/target/release/liblilyframe_host.dylib" ;;
    Linux) library="$host/target/release/liblilyframe_host.so" ;;
    *) library="$host/target/release/lilyframe_host.dll" ;;
esac
[ -f "$fixtures/abi2.lfb" ] || { echo "the Rust test wrote no bundle (Arial missing?)" >&2; exit 1; }

echo '== C#: the binding reads the same frame =='
LILYFRAME_HOST_LIBRARY="$library" LFH_FIXTURE_DIR="$fixtures" dotnet test \
    "$root/tests/LilyFrame.UI.Interop.Tests/LilyFrame.UI.Interop.Tests.csproj" -c Release -p:UseAppHost=false \
    --filter "FullyQualifiedName~RustHostView"
