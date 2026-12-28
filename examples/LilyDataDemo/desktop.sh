#!/usr/bin/env bash
# Build in the final folder so that the Froglet native grant names the installed adapter.
set -euo pipefail
cd "$(dirname "$0")"
frog=${FROG:-frog}
host=$(cd ../../packages/lilyframe/desktop && pwd)
[[ $(uname -sm) == "Darwin arm64" ]] || { echo "This host requires macOS on Apple Silicon." >&2; exit 2; }
bash build.sh "$@"
LILY_LOCAL_DATA=1 "$frog" build --role server --variant prod --no-cache --clang --cc "$host/clang" -o build/FieldNotes
bash "$host/app.sh" build/FieldNotes build/FieldNotes.app
/usr/bin/clang -fobjc-arc -framework AppKit -framework WebKit -Os "$host/Window.m" -o build/FieldNotesClient
bash "$host/app.sh" build/FieldNotesClient build/FieldNotesClient.app
printf '%s\n' "Embedded: build/FieldNotes.app" "Split: build/FieldNotesClient.app + build/demo"
