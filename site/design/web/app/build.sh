#!/bin/zsh
# Compiles the running diary that the page LilyFrame Web shows: zsh site/design/web/app/build.sh. FROG=<path> for another frog.
A=${0:A:h}; R=$A/../../../..; T=$(mktemp -d)
cp -R $A/source $T/diary; mkdir -p $T/diary/lily/router; cp $R/packages/lily.router/router.fletx $T/diary/lily/; cp $R/packages/lily.router/router/paths.flet $T/diary/lily/router/
(cd $T/diary && nice -n 10 ${FROG:-$HOME/.frog/bin/frog} build --target web . -o $T/out) || { rm -r $T; exit 1; }
ls $T/out; cp $T/out/{index.html,*.css,*.js} $A/ && rm -r $T
