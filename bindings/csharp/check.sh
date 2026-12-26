#!/usr/bin/env bash
# Checks the binding on this machine, without a window or a person: exit code 0 or 1. Each of its two assemblies runs on
# .NET 10 with bindings/page and a copy of bindings/examples, then from a folder where the native library is not. Then the
# examples run: check.sh <folder> keeps their pictures there. What is in Froglet needs its compiler, frog, on the PATH or in
# $LILYFRAME_FROG, and is left out without it. It restores offline: only packages that .NET has on this machine already.
# What fails does not keep the rest from running.
set -euo pipefail
pictures="${1:-}"
if [ -n "$pictures" ]; then pictures="$(mkdir -p "$pictures" && cd "$pictures" && pwd)"; fi
cd "$(dirname "$0")"
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 MSBUILDDISABLENODEREUSE=1
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
mkdir "$scratch/no-packages" "$scratch/run"
answer=0
build() {
  dotnet build "$@" -c Release -v quiet -p:RestoreSources="$scratch/no-packages" -p:NuGetAudit=false \
    -p:UseSharedCompilation=false
}
pages() {
  rm -rf "$scratch/pages" && mkdir "$scratch/pages" && cp ../examples/*.* "$scratch/pages/"
}
for binding in net10.0 netstandard2.0; do
  build Check -o "Check/bin/$binding" -p:Binding=$binding
  pages
  dotnet "Check/bin/$binding/Check.dll" ../page "$scratch/pages" || answer=1
  cp -R "Check/bin/$binding" "$scratch/$binding"
  env -u LILYFRAME_EMBED dotnet "$scratch/$binding/Check.dll" --without-library || answer=1
done

build Example -o Example/bin/check
example="$PWD/Example/bin/check/Example.dll"
check="$PWD/Check/bin/net10.0/Check.dll"
shop="$PWD/../site/shop.html"
examples="menu plain"
if [ -n "${LILYFRAME_FROG-$(command -v frog || true)}" ]; then examples="hud rules menu plain"; fi
pages
cd "${pictures:-$scratch/run}"
for name in $examples; do
  dotnet "$example" "$name" "$scratch/pages" || answer=1
done
dotnet "$check" --example "" dotnet "$example" site || answer=1
dotnet "$check" --example "$shop" dotnet "$example" bound || answer=1
exit $answer
