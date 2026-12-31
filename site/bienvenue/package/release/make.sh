#!/bin/sh
# make.sh <mac.zip> <oldest macOS, 13> [<windows.zip>]: writes out/ with the zips, the scripts and SHA256SUMS. Publishes nothing.
set -eu
here=$(cd "$(dirname "$0")" && pwd); out=$here/out; base=${BASE:-https://github.com/Alexandre01Dev/LilyFrame/releases/download/demo-1}; mkdir -p "$out"
one() { # <zip> <name> <script> <macos>
    cp "$1" "$out/$2"; sum=$(shasum -a 256 "$out/$2" | cut -d' ' -f1); mb=$(( ($(stat -f %z "$out/$2") + 500000) / 1000000 ))
    sed -e "s|@ADDRESS@|$base/$2|" -e "s|@SHA256@|$sum|" -e "s|@MB@|$mb|" -e "s|@MACOS@|$4|g" "$here/$3.in" > "$out/$3"; ! grep -q '@[A-Z0-9]*@' "$out/$3"; }
one "$1" welcome-to-lilyframe-macos-arm64.zip try-macos.sh "$2"; sh -n "$out/try-macos.sh"
if [ $# -gt 2 ]; then one "$3" welcome-to-lilyframe-windows-x64.zip try-windows.ps1 0; fi
cd "$out"; shasum -a 256 *.zip try-* > SHA256SUMS; cat SHA256SUMS; stat -f '%z %N' *
