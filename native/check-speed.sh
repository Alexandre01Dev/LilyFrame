#!/bin/sh
# Whether a FrogLight that was just linked still has its speed: sh native/check-speed.sh <froglight> [--say]
#   photographs   three of them (chromas whole, halved, progressive) opened until each has made 50 million pixels
#   cards         a page of 1,000 cards opened and drawn once, when FROG_ENGINE names the engine
# It counts instructions and cycles, not time: another program at work changes the first by nothing, the second by a few hundredths
# (the lowest of five runs is taken). Past a bound of check-speed.txt, it says so and fails; --say prints the counts alone, to set the
# bounds by (30 % above the build that was chosen).
# Twice, a build lost the wide registers in the photographs' loops (built for size, then linked for size): every test was green, and
# the processor worked twice as long. Both counts are needed: code made for size can have fewer instructions and take more cycles.
set -eu
here=$(cd "$(dirname "$0")" && pwd) program=${1:?the program} say=${2:-}
repo=$(dirname "$here") work=$(mktemp -d "${TMPDIR:-/tmp}/check-speed.XXXXXX")
trap 'rm -rf "$work"' EXIT
# The lowest of five runs: « <millions of instructions> <millions of cycles> ».
count() {
    for run in 1 2 3 4 5; do
        /usr/bin/time -l "$@" 2>"$work/time" >/dev/null || { cat "$work/time" >&2; echo "check-speed: $* failed" >&2; exit 1; }
        awk '/instructions retired/ {i = int($1 / 1000000)} /cycles elapsed/ {c = int($1 / 1000000)} END {print i, c}' "$work/time"
    done | awk '{if (!i || $1 < i) i = $1; if (!c || $2 < c) c = $2} END {if (!i || !c) exit 1; print i, c}'
}
bad=0
# judge <name> <instructions> <cycles>
judge() {
    if [ -n "$say" ]; then echo "$1 $2 $3"; return; fi
    set -- "$1" "$2" "$3" $(awk -v n="$1" '$1 == n {print $2, $3}' "$here/check-speed.txt")
    if [ $# -ne 5 ]; then echo "check-speed: $1: no bound in native/check-speed.txt ($2 million instructions, $3 million cycles)" >&2; bad=1
    elif [ "$2" -gt "$4" ] || [ "$3" -gt "$5" ]; then echo "check-speed: $1: $2 million instructions and $3 million cycles; $4 and $5 are allowed (native/check-speed.txt)" >&2; bad=1
    else echo "check-speed: $1: $2 million instructions of $4 allowed, $3 million cycles of $5"; fi
}
found=$(count "$program" --open-photographs "$here/lilyframe-host/tests/data/ffmpeg-444.jpg" "$repo/scripts/bench/compare/pages/lantern/pictures/01.jpg" "$repo/site/home/fonts/source/door/door.jpg") || exit 1
judge photographs $found
if [ -n "${FROG_ENGINE:-}" ]; then
    awk 'BEGIN {
        print "<!doctype html><title>cards</title><style>body{font:14px sans-serif;display:flex;flex-wrap:wrap;gap:12px;padding:12px;background:#eef2f0}.c{width:180px;padding:12px;border-radius:12px;background:#fff;box-shadow:0 2px 8px #0002}.c h2{font-size:16px;margin:0 0 6px}.c p{margin:0;color:#456}.t{display:flex;gap:4px;margin-top:8px}.t span{padding:2px 8px;border-radius:9px;background:#d9efe4}</style>"
        for (i = 1; i <= 1000; i++) print "<div class=c><h2>Card " i "</h2><p>A few words about the thing this card is for, on two or three lines.</p><div class=t><span>one</span><span>two</span><span>" i % 7 "</span></div></div>"
    }' > "$work/cards.html"
    found=$(count "$program" --site "$work" --page cards.html --capture "$work/cards.png") || exit 1
    judge cards $found
fi
exit $bad
