#!/usr/bin/env bash
# Starts an example: bash bindings/run.sh <language or toolkit> [example]. Without a name it lists them.
#
# An example without a window writes its picture in bindings/out/pictures and opens it ($NO_OPEN=1: only writes it).
# The libraries come from bindings/lib (bash bindings/build.sh). A page in Froglet is built by frog: $LILYFRAME_FROG, else
# bindings/out/tools/frog, else the PATH's.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
pages="$here/examples"
pictures="$here/out/pictures"

list() {
  cat <<'L'
bash bindings/run.sh <name> [example]

  In a window: click a slot of the bag; save bindings/examples/hud.moss and the page follows
    python    hud        tkinter
    java      hud menu   Swing, the page over a painted scene
    swift     hud menu   AppKit and SwiftUI
    metal     hud        an engine of one's own: a page over a 3D scene, Metal
    opengl    hud        the same with SDL3 and OpenGL
    avalonia  page       Avalonia's own controls beside a page in HTML: each tells the other of its clicks

  A picture, written then opened
    c         hud        C11
    cpp       hud menu   C++17
    csharp    hud menu   .NET
    node      hud menu
    rust      hud menu

  In the terminal: Froglet as a program's scripting language, without a page
    python cpp csharp java node rust swift   rules

hud is written in Froglet and MOSS, menu in HTML, CSS and JavaScript: bindings/examples.
L
}

fail() { echo "run.sh: $1" >&2; exit 2; }
need() { command -v "$1" > /dev/null || fail "$2"; }

name="${1:-}"
[ -n "$name" ] || { list; exit 0; }
example="${2:-hud}"
[ $# -gt 1 ] && shift 2 || shift
[ -n "$(ls "$here/lib" 2>/dev/null)" ] || fail "no library in bindings/lib: bash bindings/build.sh"
if [ -z "${LILYFRAME_FROG:-}" ] && [ -x "$here/out/tools/frog" ]; then export LILYFRAME_FROG="$here/out/tools/frog"; fi
mkdir -p "$pictures"

show() {
  echo "The picture: $1"
  if [ -z "${NO_OPEN:-}" ] && command -v open > /dev/null; then open "$1"; fi
}

# A Python that has tkinter: Homebrew's has none.
python_with_windows() {
  local one
  for one in "${PYTHON:-python3}" /usr/local/bin/python3 /usr/bin/python3; do
    if command -v "$one" > /dev/null && "$one" -c 'import tkinter' 2>/dev/null; then echo "$one"; return; fi
  done
  fail "no Python with tkinter here: name one in \$PYTHON"
}

case "$name $example" in
  "python hud") python="$(python_with_windows)"; exec "$python" "$here/python/examples/hud.py" "$@" ;;
  "python rules") exec "${PYTHON:-python3}" "$here/python/examples/rules.py" "$@" ;;

  "java hud") exec bash "$here/java/run.sh" Hud "$@" ;;
  "java menu") exec bash "$here/java/run.sh" Menu "$@" ;;
  "java rules") exec bash "$here/java/run.sh" Rules "$@" ;;

  "c hud") make -s -C "$here/c" build/example; "$here/c/build/example" "$pages/hud.fletx" "$pictures/c-hud.bmp"; show "$pictures/c-hud.bmp" ;;
  "cpp hud") make -s -C "$here/c" build/hud; "$here/c/build/hud" "$pages/hud.fletx" "$pictures/cpp-hud.bmp"; show "$pictures/cpp-hud.bmp" ;;
  "cpp menu") make -s -C "$here/c" build/menu; "$here/c/build/menu" "$pages/menu.html" "$pictures/cpp-menu.bmp"; show "$pictures/cpp-menu.bmp" ;;
  "cpp rules") make -s -C "$here/c" build/rules; exec "$here/c/build/rules" "$pages/rules.flet" ;;

  "node hud" | "node menu" | "node rules")
    need node "Node is not here"
    cd "$pictures"
    node --experimental-ffi --disable-warning=ExperimentalWarning "$here/node/examples/$example.mjs" "$@"
    if [ "$example" = hud ]; then show "$pictures/hud-after.png"; elif [ "$example" = menu ]; then show "$pictures/menu.png"; fi ;;

  "rust hud" | "rust menu" | "rust rules")
    need cargo "Rust is not here"
    if [ "$example" != rules ]; then set -- "$pictures/rust-$example.bmp" "$@"; fi
    cargo run --quiet --manifest-path "$here/rust/Cargo.toml" --example "$example" -- "$@"
    if [ "$example" != rules ]; then show "$1"; fi ;;

  "swift hud" | "swift menu" | "swift rules")
    need swift "Swift is not here"
    case "$example" in hud) product=Hud ;; menu) product=Menu ;; *) product=Rules ;; esac
    exec swift run --package-path "$here/swift" "$product" "$@" ;;

  "metal hud" | "opengl hud")
    program=metal; [ "$name" = opengl ] && program=gl
    if [ ! -x "$here/engine/build/$program" ]; then bash "$here/engine/check.sh" --build; fi
    exec "$here/engine/build/$program" "$@" ;;

  "csharp hud" | "csharp menu" | "csharp rules")
    need dotnet "the .NET SDK is not here"
    cd "$pictures"
    dotnet run --project "$here/csharp/Example" -c Release -p:NuGetAudit=false "$example" "$@"
    if [ "$example" != rules ]; then show "$pictures/$example.png"; fi ;;

  "avalonia page")
    need dotnet "the .NET SDK is not here"
    exec dotnet run --project "$here/avalonia/Example" -c Release -p:NuGetAudit=false -- "$here/page" "$@" ;;

  *) list >&2; echo >&2; fail "no example \"$name $example\"" ;;
esac
