#!/bin/zsh
# Compiles the bar and the first screen of Scalpel's page: zsh site/scalpel/build.sh. FROG=<path> for another frog.
# The sources are Froglet and MOSS: site/design/scalpel/froglet/, site/design/nav/, site/design/button/. What is in app/ is made here: change the sources.
set -e
A=${0:A:h}; D=$A/../design; B=$D/built/scalpel-page
node $D/nav/draw.mjs > /dev/null
node $D/build.mjs --page design/scalpel
mkdir -p $A/app; cp $B/main.js $B/main.css $A/app/
sed -n '/<!--fletx-templates-->/,/<!--\/fletx-templates-->/p' $B/index.html > $A/app/markup.html
