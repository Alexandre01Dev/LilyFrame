#!/usr/bin/env bash
# Both windows must render the login form without writing to the user's application store.
set -euo pipefail
cd "$(dirname "$0")/.."
bash desktop.sh "$@"
bin="$PWD/build"
folder=$(mktemp -d)
cd "$folder"
pid=
finish() {
    if [[ -n $pid ]]; then kill "$pid" 2>/dev/null || true; wait "$pid" || true; fi
    rm -rf "$folder"
}
trap finish EXIT
unset LILY_DSN LILY_DRIVER LILY_PUBLIC_ORIGIN LILY_CERT LILY_KEY
export LILY_EXPECT_TEXT='Create account' LILY_SIGNUP=1
"$bin/FieldNotes.app/Contents/MacOS/FieldNotes" --check-window
LILY_DEV_HTTP=1 LILY_ADDR=127.0.0.1:0 "$bin/demo" >server.log &
pid=$!
for i in {1..100}; do
    kill -0 "$pid"
    if [[ -s server.log ]]; then break; fi
    sleep .05
done
read -r base <server.log
[[ $base == http://127.0.0.1:* ]]
"$bin/FieldNotesClient.app/Contents/MacOS/FieldNotesClient" --check-window "$base"
