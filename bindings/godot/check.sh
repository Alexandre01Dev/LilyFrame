#!/usr/bin/env bash
# Packs the project of the examples (in the folder given, else in bindings/out), builds it, and uses it in Godot without a
# window: exit code 0 or 1. $GODOT names the engine, its .NET edition; else it is `godot` on the PATH.
set -euo pipefail
godot="${GODOT:-godot}"
project="$(bash "$(dirname "$0")/pack.sh" "$@")"
dotnet build -v quiet "$project"
"$godot" --headless --path "$project" --import
"$godot" --headless --path "$project" res://check.tscn
