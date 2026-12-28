#!/bin/zsh
# Compiles the top of the home page (its bar and its first screen): zsh site/home/top/build.sh. FROG=<path> for another frog.
# The sources are Froglet and MOSS: site/design/ecrans/froglet/ (the first screen), site/design/nav/ (the bar), site/design/button/. main.js, main.css,
# markup.html and the pictures are made here from them: change the sources, never these. It takes a frog that has std.webgl.
set -e
A=${0:A:h}; D=$A/../../design; B=$D/built/ecrans-page
node $D/nav/draw.mjs > /dev/null
node $D/build.mjs --page design/ecrans
cp $B/main.js $B/main.css $A/
sed -n '/<!--fletx-templates-->/,/<!--\/fletx-templates-->/p' $B/index.html > $A/markup.html
cp $D/ecrans/froglet/mirrors.webp $D/ecrans/froglet/map-wide.jpg $D/ecrans/froglet/map-tall.jpg $A/
