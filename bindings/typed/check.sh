#!/usr/bin/env bash
# Writes the typed bindings of ../examples/hud.fletx again and compares them with those here, then runs the program of each
# language that is on this machine: all four say what expected.txt says. bash check.sh --write keeps the new ones.
set -uo pipefail
cd "$(dirname "$0")"
here="$(pwd)"
bindings="$(dirname "$here")"
frog="${LILYFRAME_FROG:-$(command -v frog || true)}"
[ -n "$frog" ] || { echo "Froglet: not checked: no frog here (\$LILYFRAME_FROG, or on the PATH)"; exit 0; }
export LILYFRAME_FROG="$frog"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failed=0
said() { if [ "$1" = 0 ]; then echo "ok    $2"; else echo "WRONG $2"; failed=1; fi; }

cp "$bindings"/examples/hud.{fletx,moss} "$work/"
(cd "$work" && "$frog" embed hud.fletx --types python,csharp,cpp,rust --types-out made) > "$work/embed.log" 2>&1 || { cat "$work/embed.log"; exit 1; }
if [ "${1:-}" = --write ]; then cp "$work"/made/{hud.py,Hud.cs,hud.hpp,hud.rs} "$here/"; fi
for file in hud.py Hud.cs hud.hpp hud.rs; do
  diff "$file" "$work/made/$file" > "$work/diff"; said $? "$file is what frog embed writes (else: bash check.sh --write)"
done

page="$work/hud.fletx"
runs() {
  local name="$1"; shift
  "$@" > "$work/$name.out" 2> "$work/$name.err"
  diff "$work/$name.out" expected.txt; local same=$?
  said $same "$name"; [ $same = 0 ] || tail -n 20 "$work/$name.err"
}
flags=(-std=c++17 -Wall -Wextra -Werror -I "$bindings/c" -I "$bindings/../native/lilyframe-embed/include")
runs python "${PYTHON:-python3}" use.py
if command -v c++ > /dev/null; then
  c++ "${flags[@]}" -O1 use.cpp -L "$bindings/lib" -llilyframe_embed "-Wl,-rpath,$bindings/lib" -o "$work/use" && runs cpp "$work/use" "$page" || said 1 cpp
  sed 's/set_health(25)/set_helth(25)/' use.cpp > "$work/name.cpp"
  sed 's/set_health(25)/set_health("full")/' use.cpp > "$work/type.cpp"
  for wrong in name type; do
    ! c++ "${flags[@]}" -I . -fsyntax-only "$work/$wrong.cpp" 2> "$work/why"; said $? "cpp: a wrong $wrong does not compile"
  done
fi
if command -v dotnet > /dev/null; then
  dotnet build -nologo -v quiet -clp:ErrorsOnly -p:NuGetAudit=false -c Release csharp && runs csharp dotnet csharp/bin/Release/net10.0/Typed.dll "$page" || said 1 csharp
fi
if command -v cargo > /dev/null; then
  cargo build --quiet --offline --manifest-path "$bindings/rust/Cargo.toml" --example typed && runs rust cargo run --quiet --offline --manifest-path "$bindings/rust/Cargo.toml" --example typed || said 1 rust
fi
exit $failed
