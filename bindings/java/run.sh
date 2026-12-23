#!/usr/bin/env bash
# Compiles the binding into bindings/java/build, then runs a file of example/: bash bindings/java/run.sh Hud [--check hud.png]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/build"
javac --release 22 -d "$here/build" $(find "$here/src" -name '*.java')
name="$1"
shift
exec java --enable-native-access=ALL-UNNAMED -cp "$here/build" "$here/example/$name.java" "$@"
