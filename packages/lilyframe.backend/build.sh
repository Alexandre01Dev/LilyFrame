#!/usr/bin/env bash
# Join only selected native adapters in the application's build folder.
set -euo pipefail
out=${1:?usage: build.sh destination [database orm auth deploy storage websocket http]}
shift
mkdir -p "$out"
out=$(cd "$out" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "$out/lily-build.XXXXXX")
trap 'rm -rf "$work"' EXIT
cp "$root/lilyframe.backend/native/"{main.go,go.mod,go.sum} "$work/"
module() {
    case "$1" in
        storage|websocket) module auth; module deploy ;;
        auth|orm) module database ;;
        database|http|deploy) ;;
        *) echo "Unknown native adapter: $1" >&2; exit 2 ;;
    esac
    cp "$root/lilyframe.$1/native/"*.go "$work/"
}
for name in "$@"; do module "$name"; done
cd "$work"
case $(uname -s) in
    Darwin) ext=dylib ;;
    Linux) ext=so ;;
    *) echo "Expected macOS or Linux" >&2; exit 2 ;;
esac
export CGO_ENABLED=1
go build -mod=readonly -trimpath -tags sqlite_omit_load_extension -buildmode=c-shared -ldflags="-s -w" -o "$out/liblilykit.$ext" .
if [[ ${LILY_CHECK_DRIVER:-0} == 1 ]]; then
    go test -mod=readonly -tags sqlite_omit_load_extension .
fi
