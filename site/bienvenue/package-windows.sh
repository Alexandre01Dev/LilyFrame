#!/bin/sh
# Makes « Welcome to LilyFrame » for Windows 10 and 11 (x64), for a PC that has nothing installed: welcome-to-lilyframe-windows-x64.zip. In Git's sh: OUT=<folder> KIT=<folder> CRT=<folder> sh site/bienvenue/package-windows.sh
#   KIT=<folder>    froglight.exe, Engine.dll, and ANGLE's libEGL.dll and libGLESv2.dll: those of Electron 43.10.1, whose sums are below      (to be given)
#   CRT=<folder>    Microsoft's own libraries: …/VC/Redist/MSVC/<version>/x64/Microsoft.VC143.CRT            (to be given)
#   OUT=<folder>    where the folder « Welcome to LilyFrame » and its .zip go                                 (to be given)
#   SITE=<folder>   the page as native code, build.sh <folder> native's                                       (site/bienvenue/built/native/dist)
#   SHADERS=<folder> what Direct3D compiles for the visit, so that no start waits for it: an empty folder given as FROG_SHADER_CACHE to a visit gone through once
#                   from a package without it, on a PC with a graphics card                                   (none: each PC compiles it at its first start, some 5 s of a black window)
#   FROG=<path>     the frog that compiles the small program that starts FrogLight, in Froglet too             (frog)
#   BRIDGE=<file>   the JavaScript engine's library with V8 (lilyframe_jsbridge.dll): the application then has the live sites and the browser, as show.sh app shows them: window/, on
#                   unbound-electron and this machine's Node, which come along (190 MB, 70 zipped): welcome-to-lilyframe-windows-x64-sites.zip.
#                   None: neither (--grant web-views is of FrogLight on a Mac for now, docs/froglight.md), and the visit ends by its last page
#   ENGINE_COMMIT=, FROGLET_COMMIT=   the commits Engine.dll and the page's frog were made from: Licences/VERSION.txt says them, or that they were not said   (not said)
#   QUICKJS=<file>  QuickJS's library (lilyframe_jsbridge.dll, 5.6 MB): the inspector is a page with scripts, and F12, which the visit offers, opens a white panel without it.
#                   To be given without BRIDGE, whose V8 does it
#   MAX=<MB>        the most the folder may weigh, a MB being 1 000 000 bytes                                 (60; 220 with BRIDGE)
# It is signed by no one.
# Nothing is downloaded; what is compiled is the small program that starts FrogLight. It replaces only a folder it made itself.
set -eu
here=$(cd "$(dirname "$0")" && pwd); win=$here/package/windows; kit=${KIT:?froglight.exe, Engine.dll and ANGLE}; crt=${CRT:?the Visual C++ libraries}; out=${OUT:?the folder to write}; site=${SITE:-$here/built/native/dist}; bridge=${BRIDGE:-}; shaders=${SHADERS:-}; max=${MAX:-$([ -n "$bridge" ] && echo 220 || echo 60)}
name="Welcome to LilyFrame"; zip=welcome-to-lilyframe-windows-x64${bridge:+-sites}.zip; version=1.0.0.0
die() { echo "package-windows.sh: $*" >&2; exit 1; }
w() { cygpath -w "$1"; }
says() { python3 -I "$(w "$win/version.py")" "$(w "$1")" "$version" "$2" "$name"; }
for f in "$kit/froglight.exe" "$kit/Engine.dll" "$kit/libEGL.dll" "$kit/libGLESv2.dll" "$crt/msvcp140.dll" "$crt/vcruntime140.dll" "$crt/vcruntime140_1.dll" "$site/app.html" "$site/.lily/froglet/app.dll" "$site/sounds/music.m4a"; do [ -f "$f" ] || die "missing $f"; done
if [ -n "$bridge" ] && [ ! -f "$bridge" ]; then die "missing $bridge"; fi
quickjs=${QUICKJS:-}; if [ -z "$bridge" ] && [ ! -f "$quickjs" ]; then die "missing QUICKJS=<file>${quickjs:+: $quickjs}: F12 would open a white panel"; fi
# (ANGLE's two files are the ones whose licences package/windows/ANGLE.txt holds: others, a browser's or an editor's, may not be given away.)
for s in be35bfef1e527ec3fda08f5c1fd8d88cdacfc5074c044742e7d70b5134581af8:libGLESv2.dll 293808c97f2b5482f876a55dc533c7f2fb5ff0a6462c59e50b880d0df3556d8c:libEGL.dll; do
    [ "$(sha256sum < "$kit/${s#*:}" | cut -d" " -f1)" = "${s%%:*}" ] || die "$kit/${s#*:} is not the one of Electron 43.10.1"
done
if [ -n "$shaders" ]; then ls "$shaders"/*.dxbc >/dev/null 2>&1 && ls "$shaders"/*.dxbc.refl >/dev/null 2>&1 || die "no compiled shaders in $shaders"; fi
mkdir -p "$out"; out=$(cd "$out" && pwd); d="$out/$name"; c="$d/app"
if [ -e "$d" ]; then [ -f "$c/app.lfb" ] || [ -f "$c/window/main.js" ] || die "$d is not a folder of this script: not replaced"; rm -rf "$d"; fi
stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT; mkdir -p "$c" "$d/Licences/LICENSES"

# 1. The page: only the files it uses, and what makes its window (borderless: the page draws its buttons, data-window tells it so).
page="$stage/page"; mkdir -p "$page/sounds" "$page/.lily/froglet"
cp "$site"/*.css "$page"/; cp "$site/.lily/froglet/app.dll" "$page/.lily/froglet"/; cp -R "$site/fonts" "$page"/; cp "$site"/sounds/*.wav "$site"/sounds/*.m4a "$page/sounds"/
sed -e 's|</head>|<link rel="manifest" href="app.webmanifest"></head>|' -e 's|^<html[^>]*>|<html data-window="" lang="en">|' "$site/app.html" > "$page/app.html"
grep -q 'data-window=""' "$page/app.html" || die "no <html …> in app.html"; grep -q 'app.webmanifest' "$page/app.html" || die "no </head> in app.html"
sed 's|window-controls-overlay|borderless|' "$here/package/app.webmanifest" > "$page/app.webmanifest"
says "$page/.lily/froglet/app.dll" "The visit's own code"

# 2. The programs. FrogLight opens the app.lfb beside it when it is named FrogLightApp. Microsoft's libraries are left as Microsoft signed them.
libraries() { cp "$kit/libEGL.dll" "$kit/libGLESv2.dll" "$crt/msvcp140.dll" "$crt/vcruntime140.dll" "$crt/vcruntime140_1.dll" "$1"/; }
if [ -n "$bridge" ]; then
    # With the live sites: the page is a folder that window/ opens (its window is told by its address, not by the page), and FrogLight is unbound-electron's.
    cp -R "$page" "$c/page"; cp "$site/app.html" "$c/page/app.html"; rm "$c/page/app.webmanifest"; cp -R "$here/window" "$c/window"
    node "$(w "$here/../../native/unbound-electron/tools/make-package.cjs")" --out "$(w "$stage")\\electron" --froglight "$(w "$kit/froglight.exe")" --engine "$(w "$kit/Engine.dll")" --bridge "$(w "$bridge")" --node "$(node -p process.execPath)" > "$stage/said" 2>&1 || { cat "$stage/said" >&2; exit 1; }
    ! grep -E 'lacks [0-9]+ commit|changes not committed' "$stage/said" >&2 || die "the JavaScript engine is older than this LilyFrame: build it again"
    mkdir "$c/electron"; for f in cli lib native package.json LilyFrame; do cp -R "$stage/electron/$f" "$c/electron"/; done; own="$c/electron/native/win-x64"; libraries "$own"
    says "$own/froglight.exe" "FrogLight, LilyFrame's page engine"; says "$own/Engine.dll" "FrogEngine, the graphics engine"; says "$own/lilyframe_jsbridge.dll" "LilyFrame, the pages' JavaScript (V8)"
else
FROG_ENGINE=$(w "$kit/Engine.dll") "$kit/froglight.exe" --site "$(w "$page")" --page app.html --app --grant froglet-native --size 1280x800 --build "$(w "$c/app.lfb")"
[ -s "$c/app.lfb" ] || die "no app.lfb"
cp "$kit/froglight.exe" "$c/FrogLightApp.exe"; cp "$kit/Engine.dll" "$c"/; cp "$quickjs" "$c/lilyframe_jsbridge.dll"; libraries "$c"
says "$c/FrogLightApp.exe" "FrogLight, LilyFrame's page engine"; says "$c/Engine.dll" "FrogEngine, the graphics engine"; says "$c/lilyframe_jsbridge.dll" "LilyFrame, the inspector's JavaScript (QuickJS)"
fi
cp -R "$win/launcher" "$stage/launcher"; (cd "$stage/launcher" && "${FROG:-frog}" build launcher.flet -o launcher.exe); mv "$stage/launcher/launcher.exe" "$d/$name.exe"
python3 -I "$(w "$win/window.py")" "$(w "$d/$name.exe")" "$(w "$here/../../examples/AppIdentity/icons")" "$(w "$win/app.manifest")"; says "$d/$name.exe" "$name"

# Beside the engine and ANGLE, which read it and never write in it.
if [ -n "$shaders" ]; then own=${own:-$c}; mkdir "$own/ShaderCache"; cp "$shaders"/*.dxbc "$shaders"/*.dxbc.refl "$own/ShaderCache"/; fi

# 3. The licences.
cp "$here/../../LICENSE" "$d/Licences"/; for f in AGPL-3.0-only.txt Community.md Enterprise.md EXCLUSIONS.md; do cp "$here/../../LICENSES/$f" "$d/Licences/LICENSES"/; done
cp "$here/licences/THIRD-PARTY-NOTICES.txt" "$site/fonts/FiraSans-LICENSE.txt" "$d/Licences"/; cp "$win/THIRD-PARTY.txt" "$d/Licences/THIRD-PARTY-WINDOWS.txt"; cp "$win/ANGLE.txt" "$d/Licences"/; if [ -n "$bridge" ]; then cp "$here/package/V8.txt" "$d/Licences"/; fi
{ echo "LilyFrame $(git -C "$here" rev-parse --short HEAD 2>/dev/null || echo '(commit not known)')"; echo "FrogEngine-CPP ${ENGINE_COMMIT:-(commit not said)}"; echo "Froglet ${FROGLET_COMMIT:-(commit not said)}"; } > "$d/Licences/VERSION.txt"

# 4. What would stop it elsewhere, or show where it was made, stops the script; then the .zip, the same bytes for the same files.
python3 -I "$(w "$win/zip.py")" "$(w "$d")" "$(w "$page")" "$(w "$out/$zip")" "$max"
