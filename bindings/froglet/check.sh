#!/usr/bin/env bash
# Builds the examples and the logic of their page with frog, runs them as native programs, without a window, and reads what
# they print. $FROG, or $LILYFRAME_FROG, names the frog to use, else the one on PATH; $LILYFRAME_EMBED the library, else the one
# in bindings/lib.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
frog="${FROG:-${LILYFRAME_FROG:-frog}}"
# (Not grep -q, which leaves before frog has said all.)
"$frog" help 2>&1 | grep embed > /dev/null || { echo "$(command -v "$frog") does not know \"frog embed\": name another in \$LILYFRAME_FROG" >&2; exit 2; }
cd "$here/example"
libraries="$(dirname "${LILYFRAME_EMBED:-$here/../lib/liblilyframe_embed}")"
mkdir -p native out
cp "$libraries/"*.* native/
# (The program that shows pages of the web, where there is one, whole and as it is.)
if [ -d "$libraries/web" ]; then
  cp -Rp "$libraries/web" native/
elif [ -d native/web ]; then
  echo "froglet: $PWD/native/web is from another library than $libraries" >&2
fi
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
# A page of the web, from a small server on this machine (shop.flet, which knows macOS's sockets alone).
if [ "$(uname)" != Darwin ]; then echo "a page of the web: not checked here"; echo "froglet: passed"; exit 0; fi
"$frog" build --native shop.flet -o out/shop
servers=()
trap 'kill "${servers[@]}" 2> /dev/null || true' EXIT
# serve <file> <its arguments>: starts one, which writes in the file; $origin is its own.
serve() {
  : > "$1"
  out/shop "${@:2}" >> "$1" &
  servers+=($!)
  until [ -s "$1" ]; do kill -0 "${servers[@]}"; sleep 0.1; done
  origin="http://127.0.0.1:$(head -n 1 "$1")"
}
serve out/asked_away.txt ""
away="$origin"
serve out/asked.txt "$away" "$(cat ../../site/shop.html)"
address="HTTP${origin#http}/shop?q=%C3%A9#top"
"$frog" run web.flet -- "$address" | tee out/web.txt
if grep -q '^wrong' out/web.txt; then exit 1; fi
if ! grep -q "not checked further" out/web.txt; then
  "$frog" run site.flet -- "$address" | tee -a out/web.txt
  for line in 'right: 9' "the page is at http${address#HTTP}" 'its title is Shop' 'out/site.bmp: 1800 by 1200'; do
    grep -qF "$line" out/web.txt || { echo "missing: $line" >&2; exit 1; }
  done
  # (The page asks for /given when it finds something of the program's.)
  grep -q '^GET /clicked ' out/asked.txt || { echo "the page did not answer the click" >&2; exit 1; }
  if grep -q '^GET /given ' out/asked.txt; then echo "something of the program's reached the page" >&2; exit 1; fi
  "$frog" run web_bound.flet -- "$origin" "$away" | tee out/web_bound.txt
  if grep -q '^wrong' out/web_bound.txt; then exit 1; fi
  "$frog" run bound_site.flet -- "$origin/shop.html" | tee -a out/web_bound.txt
  for line in 'bound, right: 29' 'Potion bought for 12, 88 gold left' 'Potion bought for 9, 79 gold left' \
    "$origin/shop.html is in out/bound_site.bmp: 840 by 540"; do
    grep -qF "$line" out/web_bound.txt || { echo "missing: $line" >&2; exit 1; }
  done
fi
echo "froglet: passed"
