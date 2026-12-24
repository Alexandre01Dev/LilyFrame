#!/bin/zsh
# Builds the application of this section, in English and in French, with the site's frog: heron.html, heron.css, heron.js, froglet-vm.js.
# The section shows these very sources, and nothing touches what the compiler writes.
here=${0:A:h}; frog=$HOME/build/site-frog/frog
cp $here/en/heron.moss $here/fr/heron.moss
for lang in en fr; do nice -n 15 $frog build --target web $here/$lang/heron.fletx -o $here/$lang || exit 1; done
