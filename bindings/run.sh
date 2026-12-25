#!/usr/bin/env bash
# Starts an example: bash bindings/run.sh <language or toolkit> [example]. Without a name it lists them.
# A page of the web: bash bindings/run.sh <language or toolkit> site [address]. A site bound to the program: the same with bound.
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
    avalonia  hud menu page   beside Avalonia's own controls: each tells the other of its clicks
    godot     hud menu gdscript page   Godot 4's .NET edition ($GODOT, else bindings/out/tools, else the PATH's);
                                its pages are the copies in bindings/out/godot: save that hud/hud.moss

  A picture, written then opened
    c         hud        C11
    cpp       hud menu   C++17
    csharp    hud menu   .NET
    node      hud menu
    rust      hud menu

  A page of the web, in the same window or picture: bash bindings/run.sh <name> site [address], else https://example.com
    python java swift metal opengl avalonia godot   cpp csharp node rust froglet

  A site bound to the program, the shop of bindings/site: its purse and its prices are the program's, whose own button gives a
  discount. It is served on this machine while the example runs: bash bindings/run.sh <name> bound
    python java swift avalonia godot   cpp csharp node rust froglet

  In the terminal: Froglet as a program's scripting language, without a page
    python cpp csharp java node rust swift godot   rules
  In the terminal: a page by the names it has, typed bindings written by frog embed --types
    python cpp csharp rust   typed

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
if { [ "$example" = site ] || [ "$example" = bound ]; } && [ ! -d "$here/lib/web" ]; then fail "no bindings/lib/web, which shows pages of the web: bash bindings/web.sh"; fi

# (The example is this script again, with the shop's address.)
if [ "$example" = bound ] && [ $# -eq 0 ]; then
  need python3 "no python3 here, which serves the shop"
  exec python3 "$here/site/serve.py" bash "$here/run.sh" "$name" bound
fi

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

# Godot, its .NET edition.
godot_engine() {
  local one
  for one in "${GODOT:-}" "$here/out/tools/Godot_mono.app/Contents/MacOS/Godot" "$(command -v godot || true)"; do
    if [ -n "$one" ] && [ -x "$one" ]; then echo "$one"; return; fi
  done
  fail "no Godot here: name its .NET edition in \$GODOT"
}

# The project of Godot's examples in bindings/out/godot, made again when a file it comes from is newer.
godot_project() {
  local built="$here/out/godot.built" packages
  if [ -f "$built" ] && [ -d "$here/out/godot" ] && [ -z "$(find "$here/godot" "$here/csharp" "$here/lib" "$here/page" "$here/examples" "$here/site" \
    -type f \( -name '*.cs' -o -name '*.gd' -o -name '*.tscn' -o -name '*.godot' -o -name '*.dylib' -o -name '*.so' -o -name '*.dll' \
    -o -name '*.fletx' -o -name '*.moss' -o -name '*.flet' -o -name '*.css' -o -name '*.js' -o -name '*.html' -o -name froglight \) \
    -not -path '*/bin/*' -not -path '*/obj/*' -newer "$built" | head -n 1)" ]; then return; fi
  echo "The Godot project is being built, once..." >&2
  bash "$here/godot/pack.sh" > /dev/null
  # Godot brings the packages its C# projects are built with: nothing is fetched.
  packages="$(dirname "$(dirname "$1")")/Resources/GodotSharp/Tools/nupkgs"
  [ -d "$packages" ] || packages="$(dirname "$1")/GodotSharp/Tools/nupkgs"
  if [ -d "$packages" ]; then
    printf '<configuration><packageSources><clear /><add key="godot" value="%s" /></packageSources></configuration>\n' "$packages" > "$here/out/nuget.config"
  fi
  dotnet build -nologo -v quiet -clp:ErrorsOnly -p:NuGetAudit=false "$here/out/godot" >&2
  "$1" --headless --path "$here/out/godot" --import > /dev/null 2>&1 || true
  touch "$built"
}

case "$name $example" in
  "python hud") python="$(python_with_windows)"; exec "$python" "$here/python/examples/hud.py" "$@" ;;
  "python site") python="$(python_with_windows)"; exec "$python" "$here/python/examples/site.py" "$@" ;;
  "python bound") python="$(python_with_windows)"; exec "$python" "$here/python/examples/bound.py" "$@" ;;
  "python rules") exec "${PYTHON:-python3}" "$here/python/examples/rules.py" "$@" ;;

  "python typed") exec "${PYTHON:-python3}" "$here/typed/use.py" "$@" ;;
  "cpp typed")
    mkdir -p "$here/typed/build"
    c++ -std=c++17 -O1 -I "$here/c" -I "$here/../native/lilyframe-embed/include" "$here/typed/use.cpp" \
      -L "$here/lib" -llilyframe_embed "-Wl,-rpath,$here/lib" -o "$here/typed/build/use"
    exec "$here/typed/build/use" "$pages/hud.fletx" ;;
  "csharp typed")
    need dotnet "the .NET SDK is not here"
    exec dotnet run --project "$here/typed/csharp" -c Release -p:NuGetAudit=false -- "$pages/hud.fletx" ;;
  "rust typed")
    need cargo "Rust is not here"
    exec cargo run --quiet --manifest-path "$here/rust/Cargo.toml" --example typed ;;

  "java hud") exec bash "$here/java/run.sh" Hud "$@" ;;
  "java menu") exec bash "$here/java/run.sh" Menu "$@" ;;
  "java site") exec bash "$here/java/run.sh" Site "$@" ;;
  "java bound") exec bash "$here/java/run.sh" Bound "$@" ;;
  "java rules") exec bash "$here/java/run.sh" Rules "$@" ;;

  "c hud") make -s -C "$here/c" build/example; "$here/c/build/example" "$pages/hud.fletx" "$pictures/c-hud.bmp"; show "$pictures/c-hud.bmp" ;;
  "cpp hud") make -s -C "$here/c" build/hud; "$here/c/build/hud" "$pages/hud.fletx" "$pictures/cpp-hud.bmp"; show "$pictures/cpp-hud.bmp" ;;
  "cpp menu") make -s -C "$here/c" build/menu; "$here/c/build/menu" "$pages/menu.html" "$pictures/cpp-menu.bmp"; show "$pictures/cpp-menu.bmp" ;;
  "cpp site") make -s -C "$here/c" build/site; "$here/c/build/site" "${1:-https://example.com}" "$pictures/cpp-site.bmp"; show "$pictures/cpp-site.bmp" ;;
  "cpp bound") make -s -C "$here/c" build/bound; "$here/c/build/bound" "$1" "$pictures/cpp-bound.bmp"; show "$pictures/cpp-bound.bmp" ;;
  "cpp rules") make -s -C "$here/c" build/rules; exec "$here/c/build/rules" "$pages/rules.flet" ;;

  "node hud" | "node menu" | "node site" | "node bound" | "node rules")
    need node "Node is not here"
    mkdir -p "$pictures/node" && cd "$pictures/node"
    node --experimental-ffi --disable-warning=ExperimentalWarning "$here/node/examples/$example.mjs" "$@"
    if [ "$example" = hud ]; then show "$PWD/hud-after.png"; elif [ "$example" != rules ]; then show "$PWD/$example.png"; fi ;;

  "rust hud" | "rust menu" | "rust site" | "rust rules")
    need cargo "Rust is not here"
    if [ "$example" != rules ]; then set -- "$pictures/rust-$example.bmp" "$@"; fi
    cargo run --quiet --manifest-path "$here/rust/Cargo.toml" --example "$example" -- "$@"
    if [ "$example" != rules ]; then show "$1"; fi ;;

  "rust bound")
    need cargo "Rust is not here"
    cargo run --quiet --manifest-path "$here/rust/Cargo.toml" --example bound -- "$1" "$pictures/rust-bound.bmp"
    show "$pictures/rust-bound.bmp" ;;

  "swift hud" | "swift menu" | "swift site" | "swift bound" | "swift rules")
    need swift "Swift is not here"
    case "$example" in hud) product=Hud ;; menu) product=Menu ;; site) product=Site ;; bound) product=Bound ;; *) product=Rules ;; esac
    exec swift run --package-path "$here/swift" "$product" "$@" ;;

  "metal hud" | "opengl hud" | "metal site" | "opengl site")
    program=metal; [ "$name" = opengl ] && program=gl
    if [ ! -x "$here/engine/build/$program" ] || [ -n "$(find "$here/engine" -maxdepth 1 -newer "$here/engine/build/$program" -type f)" ]; then
      bash "$here/engine/check.sh" --build
    fi
    if [ ! -x "$here/engine/build/$program" ]; then echo "$name needs SDL3 (pkg-config sdl3), which is not here" >&2; exit 1; fi
    if [ "$example" = site ]; then set -- --page "${@:-https://example.com}"; fi
    exec "$here/engine/build/$program" "$@" ;;

  "csharp hud" | "csharp menu" | "csharp site" | "csharp bound" | "csharp rules")
    need dotnet "the .NET SDK is not here"
    mkdir -p "$pictures/csharp" && cd "$pictures/csharp"
    dotnet run --project "$here/csharp/Example" -c Release -p:NuGetAudit=false "$example" "$@"
    if [ "$example" != rules ]; then show "$PWD/$example.png"; fi ;;

  "avalonia hud" | "avalonia menu" | "avalonia page" | "avalonia site" | "avalonia bound")
    need dotnet "the .NET SDK is not here"
    exec dotnet run --project "$here/avalonia/Example" -c Release -p:NuGetAudit=false -- "$example" "$@" ;;

  "froglet site" | "froglet bound")
    frog="${LILYFRAME_FROG:-$(command -v frog || true)}"
    [ -n "$frog" ] || fail "no frog here: name Froglet's compiler in \$LILYFRAME_FROG"
    program=site; [ "$example" = bound ] && program=bound_site
    cd "$here/froglet/example"
    # (frog takes a library that lies in the project alone, and that one finds its scripts' library and web beside it.)
    rm -rf native
    mkdir -p native out
    cp -Rp "$here/lib/." native/
    LIBRARY_PATH="$PWD/native" DYLD_LIBRARY_PATH="$PWD/native" "$frog" run "$program.flet" -- "$@"
    cp "out/$program.bmp" "$pictures/froglet-$example.bmp"
    show "$pictures/froglet-$example.bmp" ;;

  "godot hud" | "godot menu" | "godot gdscript" | "godot rules" | "godot page" | "godot site" | "godot bound")
    need dotnet "the .NET SDK is not here"
    godot="$(godot_engine)"
    godot_project "$godot"
    case "$example" in
      gdscript) scene=hud/hud_gdscript.tscn ;;
      page) scene=main.tscn ;;
      *) scene="$example/$example.tscn" ;;
    esac
    if [ "$example" = rules ]; then set -- --headless --quit-after 60 "$@"; fi
    # (Godot gives a game what comes after a "--".)
    if [ "$example" = site ] || [ "$example" = bound ]; then set -- -- "$@"; fi
    exec "$godot" --path "$here/out/godot" "res://$scene" "$@" ;;

  *) list >&2; echo >&2; fail "no example \"$name $example\"" ;;
esac
