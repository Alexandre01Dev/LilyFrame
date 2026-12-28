#!/bin/zsh
# Makes the app that this page shows: zsh site/ship/app/build.sh. frog compiles it, FrogLight packs it into app.lfb, opens that file out of sight and takes
# its picture, notebook.<language>.png. FROG=<path> and KIT=<folder of froglight> for others.
A=${0:A:h}; T=$(mktemp -d); K=${KIT:-$HOME/.local/share/unbound-web/runtime}
export LILYFRAME_CACHE=$T/cache FROG_JSBRIDGE=$K/quickjs/lilyframe_jsbridge.dylib
for l in en fr; do
  mkdir -p $T/$l/app && cp $A/source/* $T/$l/app/ && cd $T/$l || exit 1
  [[ $l == en ]] || cp $A/source.$l/* app/
  nice -n 10 ${FROG:-$K/froglet/bin/frog} build --target web app -o out || exit 1
  nice -n 10 $K/froglight --site out --app --size 720x480 --hidden --build app.lfb || exit 1
  nice -n 10 $K/froglight app.lfb --app --hidden --wait 400 --capture shot.bmp && sips -s format png shot.bmp --out $A/notebook.$l.png || exit 1
done
rm -r $T
