#!/bin/sh
# Makes « Welcome to LilyFrame » for Windows 10 and 11 (x64), for a PC that has nothing installed: welcome-to-lilyframe-windows-x64.zip. In Git's sh: OUT=<folder> KIT=<folder> CRT=<folder> sh site/bienvenue/package-windows.sh
#   KIT=<folder>    froglight.exe, Engine.dll, and ANGLE's libEGL.dll and libGLESv2.dll                       (to be given)
#   CRT=<folder>    Microsoft's own libraries: …/VC/Redist/MSVC/<version>/x64/Microsoft.VC143.CRT            (to be given)
#   OUT=<folder>    where the folder « Welcome to LilyFrame » and its .zip go                                 (to be given)
#   SITE=<folder>   the page as native code, build.sh <folder> native's                                       (site/bienvenue/built/native/dist)
#   FROG=<path>     the frog that compiles the small program that starts FrogLight, in Froglet too             (frog)
#   MAX=<MB>        the most the folder may weigh, a MB being 1 000 000 bytes                                 (60)
# The live sites are of FrogLight on a Mac for now (docs/froglight.md, --grant web-views): here the visit ends by its last page. It is signed by no one.
# Nothing is downloaded; what is compiled is the small program that starts FrogLight. It replaces only a folder it made itself.
set -eu
here=$(cd "$(dirname "$0")" && pwd); win=$here/package/windows; kit=${KIT:?froglight.exe, Engine.dll and ANGLE}; crt=${CRT:?the Visual C++ libraries}; out=${OUT:?the folder to write}; site=${SITE:-$here/built/native/dist}; max=${MAX:-60}
name="Welcome to LilyFrame"; zip=welcome-to-lilyframe-windows-x64.zip; version=1.0.0.0
die() { echo "package-windows.sh: $*" >&2; exit 1; }
w() { cygpath -w "$1"; }
says() { python3 -I "$(w "$win/version.py")" "$(w "$1")" "$version" "$2" "$name"; }
for f in "$kit/froglight.exe" "$kit/Engine.dll" "$kit/libEGL.dll" "$kit/libGLESv2.dll" "$crt/msvcp140.dll" "$crt/vcruntime140.dll" "$crt/vcruntime140_1.dll" "$site/app.html" "$site/.lily/froglet/app.dll" "$site/sounds/music.m4a"; do [ -f "$f" ] || die "missing $f"; done
mkdir -p "$out"; out=$(cd "$out" && pwd); d="$out/$name"; c="$d/app"
if [ -e "$d" ]; then [ -f "$c/app.lfb" ] || die "$d is not a folder of this script: not replaced"; rm -rf "$d"; fi
stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT; mkdir -p "$c" "$d/Licences/LICENSES"

# 1. The page: only the files it uses, and what makes its window (borderless: the page draws its buttons, data-window tells it so).
page="$stage/page"; mkdir -p "$page/sounds" "$page/.lily/froglet"
cp "$site"/*.css "$page"/; cp "$site/.lily/froglet/app.dll" "$page/.lily/froglet"/; cp -R "$site/fonts" "$page"/; cp "$site"/sounds/*.wav "$site"/sounds/*.m4a "$page/sounds"/
sed -e 's|</head>|<link rel="manifest" href="app.webmanifest"></head>|' -e 's|^<html[^>]*>|<html data-window="" lang="en">|' "$site/app.html" > "$page/app.html"
grep -q 'data-window=""' "$page/app.html" || die "no <html …> in app.html"; grep -q 'app.webmanifest' "$page/app.html" || die "no </head> in app.html"
sed 's|window-controls-overlay|borderless|' "$here/package/app.webmanifest" > "$page/app.webmanifest"
says "$page/.lily/froglet/app.dll" "The visit's own code"

# 2. The programs. FrogLight opens the app.lfb beside it when it is named FrogLightApp. Microsoft's libraries are left as Microsoft signed them.
FROG_ENGINE=$(w "$kit/Engine.dll") "$kit/froglight.exe" --site "$(w "$page")" --page app.html --app --grant froglet-native --size 1280x800 --build "$(w "$c/app.lfb")"
[ -s "$c/app.lfb" ] || die "no app.lfb"
cp "$kit/froglight.exe" "$c/FrogLightApp.exe"; cp "$kit/Engine.dll" "$kit/libEGL.dll" "$kit/libGLESv2.dll" "$crt/msvcp140.dll" "$crt/vcruntime140.dll" "$crt/vcruntime140_1.dll" "$c"/
says "$c/FrogLightApp.exe" "FrogLight, LilyFrame's page engine"; says "$c/Engine.dll" "FrogEngine, the graphics engine"
cp -R "$win/launcher" "$stage/launcher"; (cd "$stage/launcher" && "${FROG:-frog}" build launcher.flet -o launcher.exe); mv "$stage/launcher/launcher.exe" "$d/$name.exe"
python3 -I "$(w "$win/window.py")" "$(w "$d/$name.exe")" "$(w "$here/../../examples/AppIdentity/icons")" "$(w "$win/app.manifest")"; says "$d/$name.exe" "$name"

# 3. The licences.
cp "$here/../../LICENSE" "$d/Licences"/; for f in AGPL-3.0-only.txt Community.md Enterprise.md EXCLUSIONS.md; do cp "$here/../../LICENSES/$f" "$d/Licences/LICENSES"/; done
cp "$here/licences/THIRD-PARTY-NOTICES.txt" "$site/fonts/FiraSans-LICENSE.txt" "$d/Licences"/; cp "$win/THIRD-PARTY.txt" "$d/Licences/THIRD-PARTY-WINDOWS.txt"
echo "LilyFrame $(git -C "$here" rev-parse --short HEAD 2>/dev/null || echo '(commit not known)')" > "$d/Licences/VERSION.txt"

# 4. What would stop it elsewhere, or show where it was made, stops the script; then the .zip, the same bytes for the same files.
for f in msvcp140.dll vcruntime140.dll vcruntime140_1.dll; do [ -f "$c/$f" ] || die "no $f"; done
python3 -I "$(w "$win/zip.py")" "$(w "$d")" "$(w "$page")" "$(w "$out/$zip")" "$max"
