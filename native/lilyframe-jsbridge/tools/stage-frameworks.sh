#!/usr/bin/env sh
# Stages the todo apps (tests/frameworks) with the frameworks' official builds from the corpus into <corpus>/sites/todo:
#   sh tools/stage-frameworks.sh <corpus folder>
set -e
corpus="${1:?usage: stage-frameworks.sh <corpus folder>}"
here="$(cd "$(dirname "$0")/.." && pwd)"
site="$corpus/sites/todo"
mkdir -p "$site/lib"
cp "$here"/tests/frameworks/*.html "$here"/tests/frameworks/driver.js "$site/"
npm="$corpus/npm"
cp "$npm/preact@10.29.8/dist/preact.umd.js" "$npm/preact@10.29.8/hooks/dist/hooks.umd.js" "$npm/htm@3.1.1/dist/htm.umd.js" \
   "$npm/react@18.3.1/umd/react.production.min.js" "$npm/react-dom@18.3.1/umd/react-dom.production.min.js" \
   "$npm/vue@3.5.46/dist/vue.global.prod.js" "$npm/alpinejs@3.17.5/dist/cdn.min.js" "$npm/jquery@3.8.0/dist/jquery.min.js" "$site/lib/"
echo "staged $site"
# ES module frameworks: their packages' files under lib/ (each page's import map points there).
for pair in "lit@3.3.3:lit" "lit-html@3.3.3:lit-html" "lit-element@4.2.2:lit-element" "@lit+reactive-element@2.1.2:reactive-element"; do
  from="${pair%%:*}"; to="${pair##*:}"
  mkdir -p "$site/lib/$to"
  (cd "$npm/$from" && find . -name '*.js' -not -path './node/*' -not -path './development/*' | while read -r f; do mkdir -p "$site/lib/$to/$(dirname "$f")"; cp "$f" "$site/lib/$to/$f"; done)
done
mkdir -p "$site/lib/solid-js"
cp -r "$npm/solid-js@1.9.20/dist" "$npm/solid-js@1.9.20/web" "$npm/solid-js@1.9.20/html" "$site/lib/solid-js/"
echo "staged the module frameworks"
