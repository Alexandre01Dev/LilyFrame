#!/bin/bash
# Builds the application of the Froglet section, in place, in the two languages. The sheet is the English one; only its two comments are French.
#     bash build.sh [frog]
set -e
frog=${1:-$HOME/build/site-frog/frog}
cd "$(dirname "$0")"
sed -e 's|// the circle that .*|// le cercle qui commence à `at` secondes du bord du disque|' -e 's|// light and shade.*|// des reflets, qui tournent avec le disque|' en/record.moss > fr/record.moss
for lang in en fr; do
  (cd "$lang" && "$frog" build --target web record.fletx -o .)
done
