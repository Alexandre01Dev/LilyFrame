#!/bin/bash
# Builds the application of the Froglet section, in place, in the two languages. The files are the English ones; only the comment of the sheet is French.
#     bash build.sh [frog]
set -e
frog=${1:-$HOME/build/site-frog/frog}
cd "$(dirname "$0")"
sed -e 's|// a place on the water.*|// un endroit de l’eau, en centièmes|' en/pond.moss > fr/pond.moss
cp en/pond.fletx fr/
cp en/*.svg fr/
# froglet.js changes values in the bytecode of pond.js, which a frog writes when it is asked to, or when it has no other form.
machine=; if "$frog" help build 2>/dev/null | grep -q -- --no-direct-js; then machine=--no-direct-js; fi
for lang in en fr; do
  (cd "$lang" && "$frog" build --target web pond.fletx -o . $machine)
done
