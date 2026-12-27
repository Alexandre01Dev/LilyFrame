#!/bin/zsh
# Compiles the bar and the first two screens of the page about AI: zsh site/ai/build.sh. FROG=<path> for another frog.
# The sources are Froglet and MOSS: site/design/ai/froglet/, site/design/nav/, site/design/button/. What is in app/ is made here: change the sources.
set -e
A=${0:A:h}; D=$A/../design; B=$D/built/ai-page
node $D/nav/draw.mjs > /dev/null
node $D/build.mjs --page design/ai
mkdir -p $A/app; cp $B/main.js $B/main.css $A/app/
sed -n '/<!--fletx-templates-->/,/<!--\/fletx-templates-->/p' $B/index.html > $A/app/markup.html
