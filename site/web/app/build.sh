#!/bin/zsh
# Compiles the counter that the page LilyFrame Web shows: zsh site/web/app/build.sh. FROG=<path> for another frog.
A=${0:A:h}; T=$(mktemp -d)
(cd $A/source && nice -n 10 ${FROG:-$HOME/.local/share/unbound-web/runtime/froglet/bin/frog} build --target web . -o $T/out) || exit 1
cp $T/out/{index.html,fonts.css,counter.css,counter.js,froglet-vm.js} $A/ && rm -r $T
