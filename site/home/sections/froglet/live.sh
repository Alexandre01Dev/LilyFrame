#!/bin/bash
# Puts next/ on the page: the same files, whose addresses lose one step up.
set -e; cd "$(dirname "$0")"
sed "s#'../../../code.js'#'../../code.js'#" next/froglet.js > froglet.js
cp next/froglet.css froglet.css
sed -e 's#../../../../commun.css#../../../commun.css#' -e 's#../../../code.css#../../code.css#' next/index.html > index.html
rm -rf app && cp -R next/app app
