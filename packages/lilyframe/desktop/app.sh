#!/usr/bin/env bash
# Minimal unnotarized macOS app for a single executable, optionally with a FrogLight site.
set -euo pipefail
bin=$1
app=$2
name=$(basename "$bin")
root="$app/Contents"
mkdir -p "$root/MacOS" "$root/Resources"
cp "$bin" "$root/MacOS/$name"
if [[ $# == 4 ]]; then
    # A direct build uses only the native library and the corresponding HTML, never its source or build cache.
    cp "$3" "$root/MacOS/Engine.dylib"
    site="$root/Resources/site"
    mkdir -p "$site/.lily/froglet"
    cp "$4/device.html" "$site/"
    cp "$4/.lily/froglet/libdevice.dylib" "$site/.lily/froglet/"
    name=NotesLocal
    cat > "$root/MacOS/$name" <<'LAUNCH'
#!/bin/bash
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../Resources"
exec "$here/froglight" --site "$PWD/site" --page device.html --app --grant froglet-native --size 820x550 "$@"
LAUNCH
    chmod +x "$root/MacOS/$name"
fi
cat > "$root/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>local.lilyframe.$name</string>
  <key>CFBundleExecutable</key><string>$name</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
/usr/bin/plutil -lint "$root/Info.plist"
