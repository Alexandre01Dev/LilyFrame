#!/bin/zsh
# Builds LilyFrame's documentation.
#
#   zsh build.sh                          the whole site, in every language
#   zsh build.sh learn/01-window          one page or several, in English; --lang en,fr for both languages
#   OUT=<folder> zsh build.sh …           elsewhere than in .cache/site
#   FROG=<frog> zsh build.sh …            with another frog than the newest
#   PAGE=<folder> zsh build.sh …          with a compiler for the pages; without it, the code in Froglet is only read
#
# One build at a time: a second one waits for the first, fifteen minutes at most. The options are those of tools/build.mjs (its
# first lines list them). It builds the folder that it stands in: a copy of this folder makes a site beside that copy.
S=${0:A:h}
. $S/kit.sh
mkdir -p $S/.cache
/usr/bin/lockf -s -k -t 0 $S/.cache/building true || echo "Another build is running: this one waits for it."
exec /usr/bin/lockf -k -t 900 $S/.cache/building nice -n 5 \
    node $S/tools/build.mjs --frog "$FROG" \
    ${PAGE:+--page "$PAGE"} \
    --ribbit "$RIBBIT" --lilyframe "$LILYFRAME" \
    ${PAGE:+--desk "$S/ribbit/made"} --out "${OUT:-$S/.cache/site}" "$@"
