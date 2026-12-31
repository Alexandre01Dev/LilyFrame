#!/usr/bin/env bash
# The kits: for each language, one archive that holds the adapter, the native libraries, the licences and one small program, and
# needs neither this repository, nor Rust, nor frog.   bash bindings/kits/build.sh [c python …]
#   LIBRARIES=<folder>  where the two libraries are, in release (bindings/lib: what bindings/build.sh makes)
#   OUT=<folder>        where the archives go (bindings/kits/out), with frog-extension.json, the list that `frog embed --for` reads
#   ADDRESS=<https…>    where they are to be published
# macOS on Apple silicon for now: the only system whose archives were tried.
set -euo pipefail
kits="$(cd "$(dirname "$0")" && pwd)"; bindings="$(dirname "$kits")"; root="$(dirname "$bindings")"
libraries="${LIBRARIES:-$bindings/lib}"; out="${OUT:-$kits/out}"; version=0.0.1; system=macos-arm64
embed=liblilyframe_embed.dylib; scripts=liblilyframe_jsbridge.dylib
for file in "$libraries/$embed" "$libraries/$scripts"; do [ -f "$file" ] || { echo "no $file: bash bindings/build.sh, or LIBRARIES=<folder>" >&2; exit 1; }; done
# What a stranger receives says nothing of the Mac that made it.
for file in "$libraries/$embed" "$libraries/$scripts"; do
    if LC_ALL=C grep -a -q -e "$HOME" -e '/Users/' -e '192\.168\.' "$file"; then echo "$file holds a path or an address of this Mac: native/release.sh, with RUSTFLAGS=--remap-path-prefix=$HOME=/home" >&2; exit 1; fi
    codesign --verify --strict "$file" || exit 1
done
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT; mkdir -p "$out"; out="$(cd "$out" && pwd)"
# One pair for all the kits, each known by its name alone: a program that links it finds it where it looks for libraries.
mkdir "$work/lib"; cp "$libraries/$embed" "$libraries/$scripts" "$work/lib"/; libraries="$work/lib"
for file in $embed $scripts; do
    install_name_tool -id "@rpath/$file" "$libraries/$file" 2>/dev/null; codesign --force --sign - --pagesize 16384 "$libraries/$file" 2>/dev/null
done

# begins <language>: the kit's folder, with what each has.
begins() {
    kit="$work/lilyframe-$1-$version-$system"; mkdir -p "$kit"
    cp "$kits/page/counter.html" "$kits/$1/README.md" "$kits/THIRD-PARTY-NOTICES.txt" "$kit"/; cp "$bindings/python/LICENSE" "$kit/LICENSE"
}
natives() { mkdir -p "$1"; cp "$libraries/$embed" "$libraries/$scripts" "$1"/; }
# ends: the archive. Its files have one date and one order: the same files give the same archive.
ends() {
    find "$kit" -name .DS_Store -delete; find "$kit" -exec touch -h -t 202601010000 {} +
    local name; name="$(basename "$kit")"; rm -f "$out/$name.zip"
    (cd "$work" && find "$name" -type f | LC_ALL=C sort | TZ=UTC zip -q -X -9 "$out/$name.zip" -@)
    echo "$name.zip: $(stat -f %z "$out/$name.zip") bytes, $(find "$kit" -type f -exec stat -f %z {} + | awk '{s += $1} END {print s}') unzipped, SHA-256 $(shasum -a 256 "$out/$name.zip" | cut -c1-64)"
}

kit_c() {
    begins c; natives "$kit/lib"; mkdir "$kit/include"
    cp "$root/native/lilyframe-embed/include/lilyframe_embed.h" "$bindings/c/lilyframe.hpp" "$bindings/c/lilyframe_json.hpp" "$kit/include"/
    cp "$kits/c/counter.c" "$bindings/c/examples/bmp.h" "$kit"/; ends
}
kit_python() {
    begins python; cp "$kits/python/counter.py" "$kit"/
    python3 -I "$kits/python/wheel.py" "$bindings/python" "$libraries" "$kits/THIRD-PARTY-NOTICES.txt" "$version" "$kit"; ends
}
kit_swift() {
    begins swift; mkdir -p "$kit/Sources/Counter"; mv "$kit/counter.html" "$kit/Sources/Counter"/; cp "$kits/swift/Package.swift" "$kit"/
    cp "$kits/swift/Sources/Counter/Counter.swift" "$kit/Sources/Counter"/; cp -R "$bindings/swift/Sources/LilyFrameEmbed" "$bindings/swift/Sources/CLilyFrameEmbed" "$kit/Sources"/
    # (CLilyFrameEmbed's header takes the library's own beside it, where there is one.)
    cp "$root/native/lilyframe-embed/include/lilyframe_embed.h" "$kit/Sources/CLilyFrameEmbed/include"/
    for file in $embed $scripts; do xcframework "$file" "$kit/lib/${file%.dylib}.xcframework"; done; ends
}
# xcframework <library> <folder>: what Swift packages and Xcode take a library in, for the one system it is made for.
xcframework() {
    mkdir -p "$2/$system"; cp "$libraries/$1" "$2/$system"/
    cat > "$2/Info.plist" <<XML
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>AvailableLibraries</key><array><dict>
<key>BinaryPath</key><string>$1</string><key>LibraryIdentifier</key><string>$system</string><key>LibraryPath</key><string>$1</string>
<key>SupportedArchitectures</key><array><string>arm64</string></array><key>SupportedPlatform</key><string>macos</string>
</dict></array>
<key>CFBundlePackageType</key><string>XFWK</string><key>XCFrameworkFormatVersion</key><string>1.0</string>
</dict></plist>
XML
}
kit_java() {
    begins java; natives "$kit/lib"; cp "$kits/java/Counter.java" "$kit"/; mkdir "$work/classes"
    find "$bindings/java/src" -name '*.java' -exec javac --release 22 -d "$work/classes" {} +
    jar --create --file "$kit/lib/lilyframe.jar" --date=2026-01-01T00:00:00Z -C "$work/classes" lilyframe; ends
}
kit_csharp() {
    begins csharp; cp "$kits/csharp/Counter.cs" "$kits/csharp/Counter.csproj" "$kits/csharp/nuget.config" "$bindings/csharp/Example/Png.cs" "$kit"/
    dotnet pack "$bindings/csharp/LilyFrame.Embed.csproj" -c Release -o "$kit/packages" -p:Version="$version" -p:LilyFrameNatives="$libraries/" -p:LilyFrameNotices="$kits/THIRD-PARTY-NOTICES.txt" --nologo -v quiet; ends
}
kit_node() {
    begins node; natives "$kit/lilyframe"; cp "$kits/node/counter.mjs" "$bindings/node/examples/png.mjs" "$kit"/
    cp "$bindings/node/"{lilyframe.mjs,lilyframe.d.ts,package.json,README.md,LICENSE} "$kits/THIRD-PARTY-NOTICES.txt" "$kit/lilyframe"/; ends
}
kit_rust() {
    begins rust; natives "$kit/lib"; mkdir -p "$kit/src/picture" "$kit/lilyframe-embed"; cp "$kits/rust/Cargo.toml" "$kit"/; cp "$kits/rust/src/main.rs" "$kit/src"/
    cp "$bindings/rust/examples/picture/mod.rs" "$kit/src/picture"/; cp -R "$bindings/rust/Cargo.toml" "$bindings/rust/README.md" "$bindings/rust/src" "$kit/lilyframe-embed"/; ends
}
kit_avalonia() {
    begins avalonia; cp "$kits/avalonia/Counter.cs" "$kits/avalonia/Counter.csproj" "$kits/avalonia/nuget.config" "$kit"/
    dotnet pack "$bindings/csharp/LilyFrame.Embed.csproj" -c Release -o "$kit/packages" -p:Version="$version" -p:LilyFrameNatives="$libraries/" -p:LilyFrameNotices="$kits/THIRD-PARTY-NOTICES.txt" --nologo -v quiet
    dotnet pack "$bindings/avalonia/LilyFrame.Avalonia.csproj" -c Release -o "$kit/packages" -p:Version="$version" --nologo -v quiet; ends
}
kit_godot() {
    begins godot; cp "$kits/godot/project.godot" "$kits/godot/counter.gd" "$kits/godot/counter.tscn" "$kit"/; cp "$bindings/godot/LilyFrameExample.csproj" "$kit/Counter.csproj"
    mkdir -p "$kit/addons"; cp -R "$bindings/godot/addons/lilyframe" "$kit/addons"/; cp "$bindings"/csharp/LilyFrame{Embed,Bound}.cs "$bindings/python/LICENSE" "$kits/THIRD-PARTY-NOTICES.txt" "$kit/addons/lilyframe"/
    natives "$kit/addons/lilyframe/bin/macos"; ends
}
[ $# -gt 0 ] || set -- c python swift java csharp node rust avalonia godot
for language in "$@"; do "kit_$language"; done
python3 -I "$kits/manifest.py" "$out" "$version" "${ADDRESS:-https://github.com/Alexandre01Dev/LilyFrame/releases/download/kits-$version}"
