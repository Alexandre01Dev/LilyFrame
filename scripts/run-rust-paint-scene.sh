#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
. "$root/scripts/rust-ui-host.sh"

usage() {
    echo 'Usage: scripts/run-rust-paint-scene.sh [--offline-nuget] <new absolute output file>' >&2
    exit 2
}
offline=false
if [ "${1-}" = --offline-nuget ]; then
    offline=true
    shift
fi
[ "$#" -eq 1 ] || usage
case "$1" in
    /*) output=$1 ;;
    *) usage ;;
esac

# MSBuild treats these as property-list separators or escapes even inside shell quotes.
# Reject before rustc, cargo or dotnet, including when offline NuGet is not requested.
case "$root" in
    *';'*|*','*|*'%'*)
        echo 'Checkout path contains ; , or %, which are unsafe in an MSBuild RestoreSources property.' >&2
        exit 2 ;;
esac

rust_ui_require_tools cargo rustc dotnet
cd "$root"
rust_ui_init_host
rust_ui_build_library debug

set -- -p:UseAppHost=false
if [ "$offline" = true ]; then
    set -- "$@" -p:NuGetAudit=false "-p:RestoreSources=$rust_ui_native"
fi
dotnet run --project "$root/examples/RustPaintScene/RustPaintScene.csproj" -c Debug "$@" -- "$rust_ui_library" "$output"
