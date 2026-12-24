#!/bin/bash
# Builds the application of the Froglet section, in place, in the two languages. The files are the English ones; only the comment of the sheet is French.
#     bash build.sh [frog]
set -e
frog=${1:-$HOME/build/site-frog/frog}
cd "$(dirname "$0")"
sed -e 's|// a place on the water.*|// un endroit de l’eau, en centièmes|' en/pond.moss > fr/pond.moss
cp en/pond.fletx fr/
cp en/*.svg fr/
for lang in en fr; do
  (cd "$lang" && "$frog" build --target web pond.fletx -o .)
done
