#!/bin/bash
# build.sh <a folder holding "Chromium Embedded Framework.framework", CEF 127 (Chromium 127.0.6533.120), arm64>
# Makes ../../engines/cef/Chat.app. The framework is copied, never changed where it is.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; from="$1"; out="$here/../../engines/cef"; app="$out/Chat.app/Contents"
mkdir -p "$app/MacOS" "$app/Frameworks"
cp -cR "$from/Chromium Embedded Framework.framework" "$app/Frameworks/"
plist() { cat <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>CFBundleName</key><string>$1</string><key>CFBundleExecutable</key><string>$1</string><key>CFBundleIdentifier</key><string>$2</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleVersion</key><string>1</string><key>CFBundleShortVersionString</key><string>1.0</string><key>NSHighResolutionCapable</key><true/><key>NSSupportsAutomaticGraphicsSwitching</key><true/>$3</dict></plist>
P
}
plist Chat local.lilyframe-bench.cef "<key>NSPrincipalClass</key><string>HostApplication</string>" > "$app/Info.plist"
clang -Os -fobjc-arc -framework Cocoa "$here/host.m" -o "$app/MacOS/Chat"; strip "$app/MacOS/Chat"
clang -Os "$here/helper.c" -o "$out/helper"; strip "$out/helper"
for kind in "" " (GPU)" " (Renderer)" " (Plugin)" " (Alerts)"; do
  h="$app/Frameworks/Chat Helper$kind.app/Contents"; mkdir -p "$h/MacOS"; cp "$out/helper" "$h/MacOS/Chat Helper$kind"
  id="$(echo "$kind" | tr -d ' ()' | tr A-Z a-z)"; plist "Chat Helper$kind" "local.lilyframe-bench.cef.helper${id:+.$id}" "<key>LSUIElement</key><string>1</string>" > "$h/Info.plist"
  codesign -f -s - "$app/Frameworks/Chat Helper$kind.app"
done
rm "$out/helper"; codesign -f -s - "$out/Chat.app"
