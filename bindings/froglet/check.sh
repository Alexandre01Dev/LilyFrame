#!/usr/bin/env bash
# Builds the examples and the logic of their page with frog, runs them as native programs, without a window, and reads what
# they print. $FROG, or $LILYFRAME_FROG, names the frog to use, else the one on PATH.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
frog="${FROG:-${LILYFRAME_FROG:-frog}}"
"$frog" help 2>&1 | grep -q embed || { echo "$(command -v "$frog") does not know \"frog embed\": name another in \$LILYFRAME_FROG" >&2; exit 2; }
cd "$here/example"
mkdir -p native out
cp "$here/../lib/"*.* native/
(cd "$here/page" && "$frog" build --lib logic.flet -o .lily/froglet --cc clang)
# (The linker, then the program, look for the library in these folders: frog 0.1.2 gives them neither.)
export LIBRARY_PATH="$PWD/native" DYLD_LIBRARY_PATH="$PWD/native" LD_LIBRARY_PATH="$PWD/native"
# (ffi: the package next door calls the native library. frog writes the grant in this example's frog.lock alone.)
"$frog" install --allow-capability ffi
export LILYFRAME_FROG="$(command -v "$frog")"
"$frog" run bound.flet | tee out/said.txt
"$frog" run main.flet | tee -a out/said.txt
wanted=(
  'health is 83, said by heal: 83' 'hud.bmp: 584 by 340' 'the page has no value helth: health?'
  'the menu calls save []' 'the volume is 40' 'menu.bmp: 600 by 520'
  'loaded: LilyFrame anywhere' 'message: {"kind":"ready"}' 'message: {"kind":"count","count":1}'
  'message: {"kind":"name","name":"Zoé"}' 'page.bmp: 960 by 800' 'loaded: Froglet counter'
  'message: {"channel":"ready","payload":""}' 'message: {"channel":"count","payload":"1"}' 'froglet-page.bmp: 960 by 520'
  'LILYFRAME: The view was not made'
)
for line in "${wanted[@]}"; do
  grep -qF "$line" out/said.txt || { echo "missing: $line" >&2; exit 1; }
done
echo "froglet: passed"
