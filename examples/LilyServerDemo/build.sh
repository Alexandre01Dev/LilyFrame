#!/usr/bin/env bash
# Run from any folder with FROG set to the absolute path of a role-aware frog.
set -euo pipefail
cd "$(dirname "$0")"
frog=${FROG:-frog}
variant=${1:-dev}
node ../../packages/lilyframe/rest/generate.mjs notes.lily src api
"$frog" build --role client --platform web --variant "$variant" -o web
cp ../../packages/lilyframe/browser.js web/browser.js
# A built program finds its files beside it: build/ can be moved as a whole.
rm -rf build/web
mkdir -p build
cp -R web build/web
"$frog" build --role server --variant "$variant" -o build/notes
