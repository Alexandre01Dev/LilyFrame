#!/bin/zsh
# Makes what the code of the lessons is changed with, in made/: Ribbit's editor alone (small/), and the whole of Ribbit over the page,
# with the view of what the code draws: the kit of ~/build/ribbit-kit (its README.md; read only), whose file READY says its version.
#
#   zsh ribbit/build.sh          KIT: another kit; RIBBIT: its clone; COMMIT: which one, that of the kit without it
set -eu
S=${0:A:h}
export PATH=/opt/homebrew/bin:$PATH
export CC=$HOME/build/macos-shims/clang FROG_REPO_ROOT=$HOME/build/froglet-current
KIT=${KIT:-$HOME/build/ribbit-kit}
[[ -f $KIT/READY ]] || { print "$KIT has no file READY: it is being made. Try again later."; exit 1; }
COMMIT=${COMMIT:-$(sed -E 's/.* ribbit ([0-9a-f]+).*/\1/' $KIT/READY)}
stage=$(mktemp -d "${TMPDIR:-/tmp}/ribbit-small.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir -p $stage/src/frogengine
git -C "${RIBBIT:-$HOME/dev/alexandre/ribbit}" archive "$COMMIT" ribbit styles/ribbit.moss | tar -x -C $stage/src/frogengine
cp $S/small/project.pad $stage/
cp $S/small/src/small.fletx $S/small/src/index.html $stage/src/
frog=${FROG:-$HOME/build/site-frog-3/frog}
# froglet-vm.js is copied below: a frog writes it when it is asked to, or when it has no other form.
machine=; if "$frog" help build 2>/dev/null | grep -q -- --no-direct-js; then machine=--no-direct-js; fi
(cd $stage && FROG_NO_CACHE=1 "$frog" build --target web src -o $stage/out $machine)
rm -rf $S/made
mkdir -p $S/made/small
cp $stage/out/index.html $stage/out/small.js $stage/out/froglet-vm.js $stage/out/ribbit.css $S/small/src/frame.js $S/small/src/small.css $S/made/small/
cp $KIT/dist/jetbrains-mono-400.woff2 $KIT/dist/JetBrainsMono-OFL.txt $S/made/small/
cp $KIT/READY $KIT/{ribbit-ide,maker,check,page,guard,preview}.js $S/made/
cp -R $KIT/dist $S/made/dist
ls -la $S/made $S/made/small
