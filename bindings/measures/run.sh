#!/usr/bin/env bash
# Measures the same small interface, a health bar and a bag, as a page of LilyFrame and as this machine's toolkits show it, one
# after the other, without a window. $LILYFRAME_FROG (else the frog of the PATH) builds the Froglet page. A toolkit that is not
# there is passed over. Let the machine rest first: other work changes the figures.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
frog="${LILYFRAME_FROG:-frog}"
lib="$here/../lib"
items='[{"name":"Sword","count":1,"rank":"epic"},{"name":"Potion","count":5,"rank":"common"}]'

cc -std=c11 -O2 -I "$here/../../native/lilyframe-embed/include" "$here/page.c" -L "$lib" -llilyframe_embed -Wl,-rpath,"$lib" -o "$out/page"
three() { # name, command...: the first run reads new files, so it is not kept
  local name=$1; shift
  "$@" > /dev/null 2>&1 || { echo "$name: failed"; return; }
  for _ in 1 2 3; do echo "$name: $("$@" 2>/dev/null | grep -E 'open|phys_footprint:' | tr -s '\n\t ' ' ')"; done
}

if command -v "$frog" > /dev/null; then
  mkdir "$out/bytecode" "$out/native"
  cp "$here/../examples/hud".* "$out/bytecode"; cp "$here/../examples/hud".* "$out/native"
  (cd "$out/native" && "$frog" embed --release hud.fletx > /dev/null)
  three "LilyFrame, Froglet built ahead" env LILYFRAME_FROG= "$out/page" "$out/native/hud.fletx" "$items"
  three "LilyFrame, Froglet built ahead, all drawn again" env LILYFRAME_FROG= "$out/page" "$out/native/hud.fletx" "$items" color.panel
  three "LilyFrame, Froglet bytecode" env LILYFRAME_FROG="$(command -v "$frog")" "$out/page" "$out/bytecode/hud.fletx" "$items"
fi
three "LilyFrame, HTML and JavaScript" "$out/page" "$here/hud.html" "$items"
three "LilyFrame, HTML and JavaScript, all drawn again" "$out/page" "$here/hud.html" "$items" --panel
if command -v swiftc > /dev/null; then
  swiftc -O -parse-as-library -swift-version 5 -import-objc-header "$here/process.h" "$here/Hud.swift" -o "$out/swiftui"
  three "SwiftUI" "$out/swiftui"
fi
if command -v dotnet > /dev/null; then
  dotnet build -c Release --nologo -v q -o "$out/avalonia" "$here/Avalonia/Hud.csproj" > /dev/null
  three "Avalonia" dotnet "$out/avalonia/Hud.dll"
fi
if command -v javac > /dev/null; then
  javac -d "$out/swing" "$here/Hud.java"
  three "Swing" java -cp "$out/swing" Hud
fi

# What an author writes, up to the measure itself, in characters: comments, spaces and line breaks are not counted.
written() {
  sed -E '/^\/\/ The measure/,$d; s/<!--.*-->//; /<!--/,/-->/d; /^[[:space:]]*\/\//d; s/[[:space:]]\/\/ .*$//' | tr -d '[:space:]' | wc -c | tr -d ' '
}
echo "written: Froglet $(written < "$here/../examples/hud.fletx") and MOSS $(written < "$here/../examples/hud.moss")"
echo "written: HTML, CSS and JavaScript $(written < "$here/hud.html"), SwiftUI $(written < "$here/Hud.swift")," \
  "Avalonia $(cat "$here/Avalonia/Hud.axaml" "$here/Avalonia/Hud.axaml.cs" | written), Swing $(written < "$here/Hud.java")"
