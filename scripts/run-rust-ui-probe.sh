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
    echo 'Usage: scripts/run-rust-ui-probe.sh [--offline-nuget] [--benchmark <iterations>]' >&2
    exit 2
}

offline=false
if [ "${1-}" = --offline-nuget ]; then
    offline=true
    shift
fi
profile=debug
configuration=Debug
iterations=
case "$#:${1-}" in
    0:) ;;
    2:--benchmark)
        case "$2" in
            ''|*[!0-9]*) usage ;;
            *[1-9]*) ;;
            *) usage ;;
        esac
        iterations=$2
        profile=release
        configuration=Release ;;
    *) usage ;;
esac

rust_ui_require_tools cargo rustc dotnet
cd "$root"
rust_ui_init_host
rust_ui_build_library "$profile"

set -- -p:UseAppHost=false
if [ "$offline" = true ]; then
    set -- "$@" -p:NuGetAudit=false "-p:RestoreSources=$rust_ui_native"
fi
set -- "$@" -- "$rust_ui_library"
if [ -n "$iterations" ]; then
    rust_version=$(rustc --version)
    set -- "$@" --benchmark "$iterations" "$rust_version"
fi
dotnet run --project "$root/examples/RustUiProbe/RustUiProbe.csproj" -c "$configuration" "$@"
