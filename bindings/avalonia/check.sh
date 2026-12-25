#!/usr/bin/env bash
# Checks the control and the examples on this machine, without a window, a screen or a person: exit code 0 or 1.
# check.sh <folder> puts the pictures there; else they are left in build/pictures. What is in Froglet needs its
# compiler, frog, on the PATH or in $LILYFRAME_FROG, and is left out without it. It restores offline: the packages of
# LilyFrame.Avalonia.csproj and of the example must be in ~/.nuget/packages already.
set -euo pipefail
cd "$(dirname "$0")"
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 MSBUILDDISABLENODEREUSE=1
mkdir -p build/no-packages
dotnet build Check -c Release --use-current-runtime --artifacts-path build -v quiet \
  -p:RestoreSources="$PWD/build/no-packages" -p:NuGetAudit=false -p:UseSharedCompilation=false
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
cp ../examples/*.* "$scratch/"
dotnet "$(ls -t build/bin/Check/*/Check.dll | head -1)" ../page "$scratch" "${1:-build/pictures}"
