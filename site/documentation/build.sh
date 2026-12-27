#!/bin/zsh
# Builds LilyFrame's documentation.
#
#   zsh build.sh                          the whole site, in every language
#   zsh build.sh learn/01-window          one page or several, in English; --lang en,fr for both languages
#   OUT=<folder> zsh build.sh …           elsewhere than where http://localhost:8125/lilyframe/site/ reads it
#   FROG=<frog> zsh build.sh …            with another frog than the newest
#   PAGE=<folder> zsh build.sh …          with another compiler for the pages; PAGE= for none: the code in Froglet is then only read
#
# One build at a time: a second one waits for the first, fifteen minutes at most. The options are those of tools/build.mjs (its
# first lines list them). It builds the folder that it stands in: a copy of this folder makes a site beside that copy.
S=${0:A:h}
export PATH=/opt/homebrew/bin:$PATH
export CC=$HOME/build/macos-shims/clang FROG_REPO_ROOT=$HOME/build/froglet-current
mkdir -p $S/.cache
/usr/bin/lockf -s -k -t 0 $S/.cache/building true || echo "Another build is running: this one waits for it."
exec /usr/bin/lockf -k -t 900 $S/.cache/building nice -n 5 \
    node $S/tools/build.mjs --frog "${FROG:-$HOME/build/site-frog-3/frog}" \
    --page "${PAGE-$HOME/build/ribbit-kit/froglet}" \
    --ribbit $HOME/dev/alexandre/ribbit --lilyframe $HOME/dev/alexandre/lilyframe \
    --desk "$S/ribbit/made" --out "${OUT:-${S:h}/maquettes/site}" "$@"
