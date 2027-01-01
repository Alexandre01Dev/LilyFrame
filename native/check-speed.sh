#!/bin/sh
# Whether a FrogLight that was just linked still has its speed: sh native/check-speed.sh <froglight> [--say]
#   photographs   three of them (chromas whole, halved, progressive) opened until each has made 50 million pixels
#   cards         a page of 1,000 cards opened and drawn once, when FROG_ENGINE names the engine
# It counts instructions, not time: another program at work does not change them. Past the bounds of check-speed.txt, it says so and
# fails; --say prints the counts alone, to set the bounds by (30 % above the build that was chosen).
# Twice, a build lost the wide registers in the photographs' loops (built for size, then linked for size): every test was green, and
# each photograph took twice the processor's time or more.
set -eu
here=$(cd "$(dirname "$0")" && pwd) program=${1:?the program} say=${2:-}
repo=$(dirname "$here") work=$(mktemp -d "${TMPDIR:-/tmp}/check-speed.XXXXXX")
trap 'rm -rf "$work"' EXIT
count() { /usr/bin/time -l "$@" 2>"$work/time" >/dev/null || { cat "$work/time" >&2; echo "check-speed: $* failed" >&2; exit 1; }; awk '/instructions retired/ {print int($1 / 1000000)}' "$work/time"; }
bad=0
judge() {
    most=$(awk -v n="$1" '$1 == n {print $2}' "$here/check-speed.txt")
    if [ -n "$say" ]; then echo "$1 $2"
    elif [ "$2" -gt "$most" ]; then echo "check-speed: $1: $2 million instructions, and $most are allowed (native/check-speed.txt)" >&2; bad=1
    else echo "check-speed: $1: $2 million instructions, of $most allowed"; fi
}
judge photographs "$(count "$program" --open-photographs "$here/lilyframe-host/tests/data/ffmpeg-444.jpg" "$repo/scripts/bench/compare/pages/lantern/pictures/01.jpg" "$repo/site/home/fonts/source/door/door.jpg")"
if [ -n "${FROG_ENGINE:-}" ]; then
    awk 'BEGIN {
        print "<!doctype html><title>cards</title><style>body{font:14px sans-serif;display:flex;flex-wrap:wrap;gap:12px;padding:12px;background:#eef2f0}.c{width:180px;padding:12px;border-radius:12px;background:#fff;box-shadow:0 2px 8px #0002}.c h2{font-size:16px;margin:0 0 6px}.c p{margin:0;color:#456}.t{display:flex;gap:4px;margin-top:8px}.t span{padding:2px 8px;border-radius:9px;background:#d9efe4}</style>"
        for (i = 1; i <= 1000; i++) print "<div class=c><h2>Card " i "</h2><p>A few words about the thing this card is for, on two or three lines.</p><div class=t><span>one</span><span>two</span><span>" i % 7 "</span></div></div>"
    }' > "$work/cards.html"
    judge cards "$(count "$program" --site "$work" --page cards.html --capture "$work/cards.png")"
fi
exit $bad
