#!/usr/bin/env bash
# Builds the example and the logic of its page with frog, runs them as native programs, without a window, and reads what
# they print. $FROG names the frog to use, else the one on PATH.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
frog="${FROG:-frog}"
cd "$here/example"
mkdir -p native out
cp "$here/../lib/"*lilyframe_* native/
(cd "$here/page" && "$frog" build --lib logic.flet -o .lily/froglet --cc clang)
# (The linker, then the program, look for the library in these folders: frog 0.1.2 gives them neither.)
export LIBRARY_PATH="$PWD/native" DYLD_LIBRARY_PATH="$PWD/native" LD_LIBRARY_PATH="$PWD/native"
# (ffi: the package next door calls the native library. frog writes the grant in this example's frog.lock alone.)
"$frog" install --allow-capability ffi
"$frog" run --native main.flet | tee out/said.txt
wanted=(
  'loaded: LilyFrame anywhere' 'message: {"kind":"ready"}' 'message: {"kind":"count","count":1}'
  'message: {"kind":"name","name":"Zoé"}' 'page.bmp: 960 by 800' 'loaded: Froglet counter'
  'message: {"channel":"ready","payload":""}' 'message: {"channel":"count","payload":"1"}' 'froglet-page.bmp: 960 by 520'
  'LILYFRAME: The view was not made'
)
for line in "${wanted[@]}"; do
  grep -qF "$line" out/said.txt || { echo "missing: $line" >&2; exit 1; }
done
echo "froglet: passed"
