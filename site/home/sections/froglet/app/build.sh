#!/bin/bash
# Builds the application of the Froglet section, in place, in the two languages. The sheet is the English one; only its two comments are French.
#     bash build.sh [frog]
set -e
frog=${1:-$HOME/build/site-frog/frog}
cd "$(dirname "$0")"
sed -e 's|// the water .*|// l’eau monte et soulève le bateau|' -e 's|// the bow: .*|// la proue : son étrave, et la mer au-delà|' en/heron.moss > fr/heron.moss
for lang in en fr; do
  (cd "$lang" && "$frog" build --target web heron.fletx -o .)
done
