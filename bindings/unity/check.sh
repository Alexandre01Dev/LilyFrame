#!/usr/bin/env bash
# Checks the package on this machine, without Unity, a window or a person: exit code 0 or 1. It makes the package with
# pack.sh, compiles it as C# 9 in the sets of symbols that Unity defines, and runs its tests, its samples and check/Run on
# check/Unity, stand-ins for Unity's classes: no proof that Unity does the same. check.sh <folder> keeps the pictures there.
# What is in Froglet needs its compiler, frog, on the PATH or in $LILYFRAME_FROG, and is left out without it. It restores
# offline: .NET Standard's assemblies are taken where .NET has them on this machine already.
set -euo pipefail
pictures="${1:-}"
if [ -n "$pictures" ]; then pictures="$(mkdir -p "$pictures" && cd "$pictures" && pwd)"; fi
cd "$(dirname "$0")"
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 DOTNET_CLI_UI_LANGUAGE=en MSBUILDDISABLENODEREUSE=1
# The library checked is the package's own.
unset LILYFRAME_EMBED
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
mkdir "$scratch/no-packages"

case "$(uname -s)" in
  Darwin) system=OSX plugins=PlugIns ;;
  Linux) system=LINUX plugins=Plugins ;;
  *) system=WIN plugins=Plugins/x86_64 ;;
esac

# A project with the package, its samples imported and a few pages, and a player as Unity makes it from there.
export PACKAGE
PACKAGE="$(bash pack.sh "$scratch/project/Packages")"
assets="$scratch/project/Assets/StreamingAssets"
mkdir -p "$assets/source" "$scratch/player/$plugins"
cp -R "$PACKAGE/Samples~" "$scratch/project/Assets/Samples"
cp -R "$PACKAGE/Samples~/Page/page" "$assets/page"
cp "$PACKAGE"/Samples~/Hud/hud.* "$assets/source/"
cp -R "$assets/source" "$assets/built"
frog="${LILYFRAME_FROG-$(command -v frog || true)}"
if [ -n "$frog" ] && ! "$frog" embed "$assets/built/hud.fletx" > /dev/null; then
  echo "$frog does not build a page: name another compiler in \$LILYFRAME_FROG, or none (LILYFRAME_FROG=)" >&2
  exit 1
fi
cp -R "$assets" "$scratch/player/StreamingAssets"
# (fletvm_dom with them, which a game that ships has not: built/ is not built with --release.)
find "$PACKAGE/Runtime/Plugins" -maxdepth 2 -type f ! -name '*.meta' -exec cp {} "$scratch/player/$plugins/" \;
if [ -d "$PACKAGE/Runtime/Plugins/macOS/web~" ]; then
  mkdir "$scratch/player/StreamingAssets/LilyFrame"
  cp -R "$PACKAGE/Runtime/Plugins/macOS/web~" "$scratch/player/StreamingAssets/LilyFrame/web"
fi

# The scripts of the README.
awk '/^```csharp/ { on = 1; next } /^```/ { on = 0 } on' README.md > "$PACKAGE/README.cs"

standard=net10.0
if [ -d "${NUGET_PACKAGES:-$HOME/.nuget/packages}/netstandard.library/2.0.3" ]; then
  standard=netstandard2.0
else
  echo "not checked: .NET Standard 2.0, which .NET does not have on this machine: compiled for .NET 10 instead"
fi

# A set of Unity's symbols: the package, its tests, its samples and the README's scripts are compiled with it.
compile() {
  echo "$1"
  SYMBOLS="$1" dotnet build check/Run -c Release -v quiet --artifacts-path "$scratch/build" -p:Framework=$standard \
    -p:RestoreSources="$scratch/no-packages" -p:NuGetAudit=false -p:UseSharedCompilation=false > "$scratch/build.log" \
    || { cat "$scratch/build.log" >&2; exit 1; }
}
answer=0
run() {
  local kept="$scratch/pictures/$1"
  compile "$2"
  mkdir -p "$kept/LilyFrame.Tests"
  (cd "$scratch/project" && dotnet "$scratch/build/bin/Run/release/Run.dll" "$scratch" "$kept") || answer=1
  if [ -n "$pictures" ]; then
    mkdir -p "$pictures/$1"
    cp "$kept"/LilyFrame.Tests/*.png "$pictures/$1/" || answer=1
  fi
}
old=ENABLE_LEGACY_INPUT_MANAGER new="ENABLE_INPUT_SYSTEM;LILYFRAME_INPUT_SYSTEM" neither=ENABLE_INPUT_SYSTEM
run player-old-input "$old;UNITY_STANDALONE_$system"
run editor-new-input "$new;UNITY_EDITOR;UNITY_EDITOR_$system;UNITY_STANDALONE_$system"
run player-no-input "$neither;UNITY_STANDALONE_$system"
# The other sets are compiled, not run.
for symbols in "$new;UNITY_STANDALONE_WIN" "$old;$new;UNITY_STANDALONE_LINUX" \
  "$old;UNITY_EDITOR;UNITY_EDITOR_OSX;UNITY_STANDALONE_OSX" \
  "$new;UNITY_EDITOR;UNITY_EDITOR_WIN;UNITY_STANDALONE_WIN" \
  "$old;$new;UNITY_EDITOR;UNITY_EDITOR_LINUX;UNITY_STANDALONE_LINUX"; do
  compile "$symbols"
done
exit $answer
