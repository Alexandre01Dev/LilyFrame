#!/bin/sh
# Builds the visit for the web: sh site/bienvenue/build.sh <folder>; as native code, for the app: sh site/bienvenue/build.sh <folder> native (the page is in <folder>/dist). FROG=<path>: a frog that has std.webgl (main of 27 December 2026 or later).
# frog reads one flat folder: the sums and the colours are taken from the home page, not copied in the sources.
set -eu
here=$(cd "$(dirname "$0")" && pwd); out=${1:?the folder to write}; pond="$here/../design/ecrans/froglet"
stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT
cp "$here"/source/*.fletx "$here"/source/*.flet "$here"/source/*.moss "$here"/source/index.html "$here"/source/voir.html "$here"/source/fonts.css "$stage"/
for f in light.fletx sums.fletx colour.fletx tool.fletx; do cp "$pond/$f" "$stage"/; done
mkdir -p "$stage/fonts"; cp "$here"/../home/fonts/FiraSans-Regular.woff2 "$here"/../home/fonts/FiraSans-Medium.woff2 "$here"/../polices/FiraSans-LICENSE.txt "$stage/fonts"/
sh "$here/race/listing.sh" | tr -d '\r' > "$stage/listing.flet"
# (Windows, in Git's sh: the race's harness is written for macOS, and the race is out of the visit for now (words.fletx). The page is told there is none, as in a browser.)
race=1; case $(uname) in MINGW*|MSYS*) race=; mv "$stage/racer.web.flet" "$stage/racer.flet";; esac
if [ "${2:-web}" = native ]; then
  # the race's programs, in the page's own library
  if [ -n "$race" ]; then sh "$here/race/build.sh" "$out/race"; mkdir -p "$out/ui"; for n in race.h librace.a; do cmp -s "$out/race/$n" "$out/ui/$n" || cp "$out/race/$n" "$out/ui/$n"; done; fi
  # (kept from one time to the next: only what changed is compiled again)
  mkdir -p "$out/ui" "$out/public/fonts"; mv "$stage/main.fletx" "$stage/app.fletx"
  for f in "$stage"/*.fletx "$stage"/*.flet "$stage"/*.moss; do n=$(basename "$f"); cmp -s "$f" "$out/ui/$n" || cp "$f" "$out/ui/$n"; done
  cp "$stage/fonts.css" "$out/public"/; cp "$stage"/fonts/* "$out/public/fonts"/
  printf 'project visit {\n    include std\n    sources = "ui"\n    site    = "dist"\n    public  = "public"\n    app { title = "Welcome to LilyFrame" }\n}\n' > "$out/project.pad"
  # (the sheets are written anew each time: tools/first-only.py must see them whole)
  for f in "$out"/ui/*.moss; do rm -f "$out/dist/$(basename "$f" .moss).css"; done
  # (A frog without std.webgl for native pages only warns, FLETC1502: the window would open on a black page, without a sound.)
  said="$stage/said"; (cd "$out" && "${FROG:-frog}" build --lib ui/app.fletx --shared ${DEV:+--dev}) > "$said" 2>&1 || { cat "$said" >&2; exit 1; }; cat "$said"
  if grep -q 'FLETC1502.*std\.webgl' "$said"; then echo "build.sh: this frog cannot draw with WebGL in a native page: give FROG=<path> one that has it" >&2; exit 1; fi; out="$out/dist"; python3 "$here/tools/first-only.py" "$out/app.html"
else
  (cd "$stage" && "${FROG:-frog}" build --target web . -o "$out"); python3 "$here/tools/first-only.py" "$out/index.html"
fi
# the film's music and the small sounds, from sounds/ (MUSIC=<file>: another music). Someone may be watching: a file that did not change is left alone, and one that did is replaced at once
# (written over while it is played, a music stops there).
made="$stage/sounds"; mkdir -p "$made" "$out/sounds"; cp "$here"/sounds/*.wav "$here"/sounds/*.m4a "$made"/ 2>/dev/null || true
if [ -n "${MUSIC:-}" ] && [ ! "$out/sounds/music.m4a" -nt "$MUSIC" ]; then ffmpeg -v error -y -i "$MUSIC" -c:a aac -b:a 160k -movflags +faststart "$made/music.m4a"; fi
for f in "$made"/*; do [ -e "$f" ] || continue; n=$(basename "$f"); cmp -s "$f" "$out/sounds/$n" || { cp "$f" "$out/sounds/.$n" && mv "$out/sounds/.$n" "$out/sounds/$n"; }; done
