#!/bin/sh
# Makes « Bienvenue dans LilyFrame.app », an application for a Mac (arm64) that has nothing installed, its .zip, and checks both: sh site/bienvenue/package.sh
#   KIT=<folder>    the engine: froglight, Engine.dylib, quickjs/ and v8/lilyframe_jsbridge.dylib (~/build/lf-kit-release)
#   OUT=<folder>    where the application and its .zip go                                 (to be given)
#   ENGINE=<file>   another Engine.dylib than the kit's                                   ($KIT/Engine.dylib)
#   JS=quickjs|v8   which JavaScript engine of the kit: QuickJS weighs 5 MB, V8 48 MB      (quickjs)
#   MAX=<MB>        the most the application may weigh, a MB being 1 000 000 bytes        (30; V8 needs 80)
#   SITE=<folder>   the compiled page, build.sh's                                         (site/bienvenue/built)
#   SIGN=<identity> « Developer ID Application: … » signs for Apple's notarisation        (- : signed by no one)
#   REV=<revision>  where LilyFrame's licence and the icon are read in git                (main)
# Nothing is compiled and nothing is downloaded. It replaces only an application it made itself.
set -eu
here=$(cd "$(dirname "$0")" && pwd); kit=${KIT:-$HOME/build/lf-kit-release}; out=${OUT:?the folder to write}; engine=${ENGINE:-$kit/Engine.dylib}; js=${JS:-quickjs}; max=${MAX:-30}; site=${SITE:-$here/built}; sign=${SIGN:--}; rev=${REV:-main}
name="Bienvenue dans LilyFrame"; id=dev.froglight.bienvenue-dans-lilyframe; app="$out/$name.app"; c="$app/Contents"
die() { echo "package.sh: $*" >&2; exit 1; }
for f in "$kit/froglight" "$engine" "$kit/$js/lilyframe_jsbridge.dylib" "$site/index.html" "$site/main.js"; do [ -f "$f" ] || die "missing $f"; done
if [ "$js" = quickjs ] && [ -f "$site/froglet-vm.js" ]; then die "$site is bytecode run by froglet-vm.js: QuickJS shows 5 pictures of it in 11 seconds. Build the page as plain JavaScript with a frog of 30 December 2026 or later: FROG=\$HOME/.frog/native/bin/frog sh site/bienvenue/build.sh <folder>, then SITE=<folder>"; fi
stage=$(mktemp -d); trap 'rm -rf "$stage"' EXIT
mkdir -p "$out"
if [ -e "$app" ]; then [ "$(plutil -extract CFBundleIdentifier raw "$c/Info.plist" 2>/dev/null)" = "$id" ] || die "$app is not an application of this script: not replaced"; rm -rf "$app"; fi

# 1. The page: only the files it uses (built/ also has voir.html, a copy of the sources and two pictures of other pages), and what makes its window.
page="$stage/page"; mkdir -p "$page/sounds"
cp "$site"/index.html "$site"/*.css "$site"/*.js "$here"/package/app.webmanifest "$here"/package/window.css "$page"/
cp -R "$site/fonts" "$page"/; for d in "$here/built" "$site"; do cp "$d"/sounds/*.m4a "$d"/sounds/*.wav "$page/sounds"/ 2>/dev/null || true; done
sed 's|</head>|<link rel="stylesheet" href="window.css"><link rel="manifest" href="app.webmanifest"></head>|' "$site/index.html" > "$page/index.html"
grep -q 'window.css' "$page/index.html" || die "no </head> in index.html"

# 2. The application. FrogLight opens the app.lfb beside it when it is named FrogLightApp, and looks for its two libraries beside it too. The page is not code: it is in Resources, with a link to it.
mkdir -p "$c/MacOS" "$c/Frameworks" "$c/Resources/Licences/LICENSES"
FROG_ENGINE="$engine" FROG_JSBRIDGE="$kit/$js/lilyframe_jsbridge.dylib" "$kit/froglight" --site "$page" --page index.html --app --size 1280x800 --build "$c/Resources/app.lfb"
ln -s ../Resources/app.lfb "$c/MacOS/app.lfb"
cp "$kit/froglight" "$c/MacOS/FrogLightApp"; cp "$engine" "$c/MacOS/Engine.dylib"; cp "$kit/$js/lilyframe_jsbridge.dylib" "$c/MacOS/liblilyframe_jsbridge.dylib"
chmod 755 "$c"/MacOS/FrogLightApp "$c"/MacOS/*.dylib; chmod 644 "$c/Resources/app.lfb"

# 3. The libraries that are not the system's (Homebrew's libpng and Brotli) come along; each one is then looked for beside the others.
code() { find "$c/MacOS" "$c/Frameworks" -type f; }
links() { otool -L "$1" | tail -n +2 | sed -E 's/^[[:space:]]+//; s/ \(compatibility version.*//'; }
own() { otool -D "$1" | tail -n +2; }
for f in Engine.dylib liblilyframe_jsbridge.dylib; do install_name_tool -id "@loader_path/$f" "$c/MacOS/$f" 2>/dev/null; done
again=1
while [ $again = 1 ]; do again=0; code > "$stage/code"
    while IFS= read -r f; do
        me=$(own "$f"); links "$f" > "$stage/links"
        while IFS= read -r l; do
            [ "$l" != "$me" ] || continue
            case "$l" in /usr/lib/*|/System/*|@loader_path/*) continue;; esac
            n=$(basename "$l"); from="$l"
            case "$l" in @rpath/*) from=$(cat "$stage/from-$(basename "$f")" 2>/dev/null)/$n;; esac
            [ -f "$from" ] || die "$(basename "$f") needs $l, which is not on this machine"
            if [ ! -f "$c/Frameworks/$n" ]; then
                cp "$from" "$c/Frameworks/$n"; chmod 755 "$c/Frameworks/$n"; again=1
                real=$(cd "$(dirname "$from")" && pwd -P); echo "$real" > "$stage/from-$n"; dirname "$real" >> "$stage/homes"
                install_name_tool -id "@loader_path/$n" "$c/Frameworks/$n" 2>/dev/null
            fi
            case "$f" in */Frameworks/*) to="@loader_path/$n";; *) to="@loader_path/../Frameworks/$n";; esac
            install_name_tool -change "$l" "$to" "$f" 2>/dev/null
        done < "$stage/links"
    done < "$stage/code"
done
code | while IFS= read -r f; do otool -l "$f" | awk '/LC_RPATH/{r=1} r&&/ path /{print $2; r=0}' | while IFS= read -r r; do install_name_tool -delete_rpath "$r" "$f" 2>/dev/null; done; done

# 4. The licences, the icon, what the system is told. The oldest macOS is the newest of those its files were made for. LFJS_BUDGET_MS: LilyFrame cuts a script that holds the page for 250 ms, and
#    QuickJS takes 290 ms for one picture of the film (at 0:28, a new world is made): it was cut there and the film stood still for 5 seconds.
git -C "$here" show "$rev:LICENSE" > "$c/Resources/Licences/LICENSE"
for f in AGPL-3.0-only.txt Community.md Enterprise.md EXCLUSIONS.md; do git -C "$here" show "$rev:LICENSES/$f" > "$c/Resources/Licences/LICENSES/$f"; done
cp "$here/package/THIRD-PARTY.txt" "$site/fonts/FiraSans-LICENSE.txt" "$c/Resources/Licences"/; if [ "$js" = v8 ]; then cp "$here/package/V8.txt" "$c/Resources/Licences"/; fi
if [ -f "$stage/homes" ]; then sort -u "$stage/homes" | while IFS= read -r h; do n=$(basename "$(dirname "$h")"); [ -f "$h/LICENSE" ] || die "no LICENSE in $h"; cp "$h/LICENSE" "$c/Resources/Licences/$n-LICENSE.txt"; done; fi
echo "LilyFrame $(cat "$kit/lilyframe-commit" 2>/dev/null || echo '(commit not known)')" > "$c/Resources/Licences/VERSION.txt"
icons="$stage/app.iconset"; mkdir "$icons"
for s in 16:16x16 32:16x16@2x 32:32x32 64:32x32@2x 128:128x128 256:128x128@2x 256:256x256 512:256x256@2x 512:512x512 1024:512x512@2x; do git -C "$here" show "$rev:examples/AppIdentity/icons/lily-${s%%:*}.png" > "$icons/icon_${s#*:}.png"; done
iconutil -c icns -o "$c/Resources/app.icns" "$icons"
oldest=$(code | while IFS= read -r f; do otool -l "$f" | awk '/minos/{print $2}'; done | sort -t. -k1,1n -k2,2n | tail -1)
cat > "$c/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>FrogLightApp</string>
<key>CFBundleIdentifier</key><string>$id</string>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleDisplayName</key><string>$name</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
<key>CFBundleShortVersionString</key><string>1.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleIconFile</key><string>app</string>
<key>LSMinimumSystemVersion</key><string>$oldest</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSEnvironment</key><dict><key>LFJS_BUDGET_MS</key><string>2000</string></dict>
</dict></plist>
P
plutil -lint -s "$c/Info.plist"

# 5. The signature, from the inside out: every library, then the application. Only V8 writes machine code as it runs, and asks for the right to (package/entitlements.plist).
xattr -cr "$app"
if [ "$sign" = - ]; then hard="--timestamp=none"; else hard="--timestamp --options runtime"; fi
code | grep -v '/FrogLightApp$' | while IFS= read -r f; do codesign --force -s "$sign" $hard "$f" 2>/dev/null || die "codesign: $f"; done
if [ "$sign" = - ]; then codesign --force -s - $hard "$app" 2>/dev/null; elif [ "$js" = v8 ]; then codesign --force -s "$sign" $hard --entitlements "$here/package/entitlements.plist" "$app"; else codesign --force -s "$sign" $hard "$app"; fi

# 6. What would stop it elsewhere, or show where it was made, stops the script.
codesign --verify --deep --strict "$app" || die "the signature is not valid"
code | while IFS= read -r f; do links "$f" | grep -v -E '^(/usr/lib/|/System/|@loader_path/)' && die "$(basename "$f") needs a file from outside" || true; done
if LC_ALL=C grep -r -a -l -e '/Users/' "$app" "$page"; then die "a folder of this machine is named in the files above"; fi
bytes=$(find "$app" -type f -exec stat -f %z {} + | awk '{n+=$1} END{print n}'); [ "$bytes" -le $((max * 1000000)) ] || die "$bytes bytes: more than $max MB"
zip="$out/bienvenue-lilyframe-macos-arm64.zip"; rm -f "$zip"; ditto -c -k --norsrc --noextattr --noqtn --keepParent "$app" "$zip"
echo "$app: $bytes bytes ($(stat -f %z "$zip") zipped), macOS $oldest or later, signed by: $sign"
shasum -a 256 "$zip" "$c/MacOS/FrogLightApp" | sed "s|$out/||"
