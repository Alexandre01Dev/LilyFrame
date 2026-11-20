#!/bin/sh
set -eu

# Preserve trailing newlines in the path so preflight can reject them explicitly.
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P && printf '.')
root=${root%.}
newline=$(printf '\nx')
newline=${newline%x}
root=${root%"$newline"}
. "$root/scripts/rust-ui-host.sh"

usage() {
    echo 'Usage: scripts/run-rust-ui-retained-bench.sh [--offline-nuget] <calls-per-sample> <rounds>=2+' >&2
    exit 2
}

offline=false
if [ "${1-}" = --offline-nuget ]; then
    offline=true
    shift
fi
[ "$#" -eq 2 ] || usage
case "$1" in ''|*[!0-9]*) usage ;; *[1-9]*) ;; *) usage ;; esac
case "$2" in ''|*[!0-9]*) usage ;; esac
[ "$2" -ge 2 ] 2>/dev/null || usage
calls=$1
rounds=$2

rust_ui_require_tools cargo rustc dotnet || exit $?
cd "$root"
rust_ui_init_host || exit $?
rust_ui_build_library release || exit $?

set -- -p:UseAppHost=false
if [ "$offline" = true ]; then
    set -- "$@" -p:NuGetAudit=false "-p:RestoreSources=$rust_ui_native"
fi
dotnet build "$root/examples/RustUiRetainedBench/RustUiRetainedBench.csproj" -c Release "$@" || exit $?
dotnet "$root/examples/RustUiRetainedBench/bin/Release/net10.0/RustUiRetainedBench.dll" \
    "$rust_ui_library" "$calls" "$rounds"
