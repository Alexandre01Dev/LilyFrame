#!/usr/bin/env sh
# Fetches the DOM work's test corpus, pinned (approved by the user on 2026-11-23), into a folder outside the repository:
#   sh tools/fetch-corpus.sh <corpus folder>
# npm packages: their published tarballs (npm pack: no install script runs), unpacked in npm/<name>@<version>/.
# WPT: dom/, domparsing/ and resources/ of web-platform-tests at one commit (a sparse, blob-filtered clone).
# html5lib-tests: the tree-construction and tokenizer tests. WHATWG: the named character references (entities.json).
set -e
corpus="${1:?usage: fetch-corpus.sh <corpus folder>}"
mkdir -p "$corpus/npm" "$corpus/whatwg"
cd "$corpus/npm"
for package in react@19.1.10 react-dom@19.1.10 react@18.3.1 react-dom@18.3.1 scheduler@0.23.2 preact@10.29.8 \
    @preact/signals@2.11.4 @preact/signals-core@1.14.5 htm@3.1.1 vue@3.5.46 svelte@5.59.1 solid-js@1.9.20 lit@3.3.3 \
    lit-html@3.3.3 lit-element@4.2.2 @lit/reactive-element@2.1.2 alpinejs@3.17.5 jquery@3.8.0; do
  folder=$(echo "$package" | tr '/' '+')
  if [ ! -d "$folder" ]; then
    tarball=$(npm pack "$package" --silent)
    mkdir "$folder"
    tar -xzf "$tarball" -C "$folder" --strip-components=1
    rm "$tarball"
  fi
done
cd "$corpus"
if [ ! -d wpt ]; then
  git clone --quiet --filter=blob:none --sparse --depth 1 https://github.com/web-platform-tests/wpt wpt
  git -C wpt sparse-checkout set dom domparsing resources
fi
if [ ! -d html5lib-tests ]; then
  git clone --quiet --filter=blob:none --sparse --depth 1 https://github.com/html5lib/html5lib-tests html5lib-tests
  git -C html5lib-tests fetch --quiet --filter=blob:none --unshallow && git -C html5lib-tests checkout --quiet 9329e64  # the last commit with the tree-construction tests (they moved to WPT)
  git -C html5lib-tests sparse-checkout set tree-construction tokenizer
fi
[ -f whatwg/entities.json ] || curl -sSfL -o whatwg/entities.json https://html.spec.whatwg.org/entities.json
echo "wpt $(git -C wpt rev-parse HEAD)"
echo "html5lib-tests $(git -C html5lib-tests rev-parse HEAD)"
du -sh npm wpt html5lib-tests whatwg 2>/dev/null || true
