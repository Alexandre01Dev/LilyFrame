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
