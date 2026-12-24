#!/usr/bin/env bash
# Compiles the examples and check.cpp with every warning an error and the address and undefined behaviour sanitizers, and runs
# them without a window: what they print, the colours of their pictures. Then the same examples by CMake, and another project
# that takes lilyframe::embed. Pages in Froglet are checked when there is a compiler: $LILYFRAME_FROG, or frog on the PATH.
# Answers 0 or 1.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
page="$(cd "$here/../page" && pwd)"
include="$here/../../native/lilyframe-embed/include"
case "$(uname)" in Darwin) name=liblilyframe_embed.dylib ;; *) name=liblilyframe_embed.so ;; esac
library="${LILYFRAME_EMBED:-$here/$name}"
[ -n "${LILYFRAME_EMBED:-}" ] || [ -f "$library" ] || library="$here/../lib/$name"
[ -f "$library" ] || { echo "no LilyFrame library at $library (bash bindings/build.sh makes it)" >&2; exit 1; }
folder="$(cd "$(dirname "$library")" && pwd)"
frog="${LILYFRAME_FROG-$(command -v frog || true)}"
out="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$out"' EXIT
# A page in Froglet is built beside its file: here, in a copy.
copy_pages() { mkdir "$1" && cp "$here"/../examples/{hud.fletx,hud.moss,rules.flet,menu.html,menu.css,menu.js} "$1"; }
pages="$out/pages"
copy_pages "$pages"

failed=0
wrong() { echo "FAILED: $1"; failed=1; }

compile() { # <compiler> <standard> <source> <program>
  "$1" -std="$2" -Wall -Wextra -Werror -g -fsanitize=address,undefined -fno-sanitize-recover=all -I "$include" -I "$here" \
    "$here/$3" -L "$folder" -llilyframe_embed -Wl,-rpath,"$folder" -o "$out/$4"
}

says() { # <the text a program prints> <program> <arguments>...
  local wanted="$1" said
  shift
  said="$("$@" 2>"$out/said")" || { wrong "$*: it answers an error"; cat "$out/said"; }
  [ "$said" = "$wanted" ] || { wrong "$*: it prints"; echo "$said"; }
}

colour() { # <picture> <its width> <x> <y> <the pixel there, as it is stored: BBGGRRAA>
  local found
  found="$(od -An -tx1 -j $((54 + ($4 * $2 + $3) * 4)) -N 4 "$1" | tr -d ' \n')"
  [ "$found" = "$5" ] || wrong "$(basename "$1"): $found at $3, $4, not $5"
}

refuses() { # <the words of the error> <program> <arguments>...
  local words="$1"
  shift
  if "$@" >"$out/said" 2>&1; then wrong "$*: no error"; fi
  /usr/bin/grep -q -- "$words" "$out/said" || { wrong "$*: why it stopped"; cat "$out/said"; }
}

shows_site() { # <the program of examples/site.cpp>
  if [ ! -d "$folder/web" ]; then
    # (Refused before anything is asked of the network.)
    refuses "http" "$1" https://example.com "$out/none.bmp"
    echo "examples/site.cpp: not checked further, $(tail -n 1 "$out/said")"
    return
  fi
  "$check" --site "$1" "$out/site.bmp" >"$out/said" 2>&1 || wrong "$1: it answers an error"
  if /usr/bin/grep -q '^the page of http://127.0.0.1:[0-9]*/shop?q=%C3%A9#top$' "$out/said" && /usr/bin/grep -q '^its title is Shop$' "$out/said"; then
    colour "$out/site.bmp" 1800 900 600 0000c8ff
  else
    wrong "$1: it prints"
    cat "$out/said"
  fi
}

sells() { # <the program of examples/bound.cpp>
  [ -d "$folder/web" ] || return 0
  says $'bought: Potion for 12, 88 gold left\nthe site: Sold: Potion\nthe site: Not enough gold\n2 prices of the site\'s are lower\nbought: Sword for 68, 20 gold left\nthe site: Sold: Sword\n'"$out/bound.bmp: 720 by 520 pixels" \
    "$check" --site "$1" "$out/bound.bmp" "$here/../site/shop.html"
  colour "$out/bound.bmp" 720 10 10 eef3f6ff
}

in_c() { # <program>
  if [ -n "$frog" ]; then
    says $'the player uses ["Sword"]\nheal gives 75, health is 75, 1 item used\n'"$out/c.bmp: 584 by 340 pixels" "$1" "$pages/hud.fletx" "$out/c.bmp"
    colour "$out/c.bmp" 584 40 98 449e2fff
  fi
  refuses "/no/such/hud.fletx is not there" "$1" /no/such/hud.fletx "$out/none.bmp"
}

in_cpp() { # <the folder of the programs>
  if [ -n "$frog" ]; then
    says $'the player uses Potion\nheal gives 75\nhealth is 75\n'"$out/hud.bmp: 584 by 340 pixels" "$1/hud" "$pages/hud.fletx" "$out/hud.bmp"
    colour "$out/hud.bmp" 584 40 98 449e2fff
    says "$rules" "$1/rules" "$pages/rules.flet"
  fi
  says $'change gives 70\nvolume 70\nZo\xc3\xa9 saves, volume 70\n'"$out/menu.bmp: 588 by 400 pixels" "$1/menu" "$pages/menu.html" "$out/menu.bmp"
  colour "$out/menu.bmp" 588 460 320 e84870ff
  says $'the page says {"kind":"ready"}\nthe page says {"kind":"count","count":1}\nthe page says {"kind":"name","name":"Zo\xc3\xa9"}\n'"$out/view.bmp: 960 by 800 pixels" \
    "$1/view" "$page" "$out/view.bmp"
  colour "$out/view.bmp" 960 112 280 de6f2fff
  shows_site "$1/site"
  sells "$1/bound"
  refuses "/no/such/hud.fletx is not there" "$1/hud" /no/such/hud.fletx "$out/none.bmp"
  [ ! -e "$out/none.bmp" ] || wrong "a picture of no page"
}

[ -n "$frog" ] || echo "the pages and scripts in Froglet: not checked, no frog here (\$LILYFRAME_FROG, or on the PATH)"
rules='level 1 strikes: 7 7 7 7 7 7 7 7
level 2 strikes: 17 17 17 17 17 17 17 34!
level 3 strikes: 27 27 27 27 27 54! 27 27'

echo "example.c, C11"
compile "${CC:-clang}" c11 example.c example-c
in_c "$out/example-c"
for standard in c++17 c++20; do
  echo "the examples and check.cpp, $standard"
  mkdir "$out/$standard"
  for example in hud rules menu view site bound; do
    compile "${CXX:-clang++}" "$standard" "examples/$example.cpp" "$standard/$example"
  done
  check="$out/$standard/check"
  compile "${CXX:-clang++}" "$standard" check.cpp "$standard/check"
  in_cpp "$out/$standard"
  copy_pages "$out/$standard/pages"  # (check.cpp saves some.)
  # (The folder of pages of the web is found the first time, and named the second.)
  if [ "$standard" = c++20 ] && [ -d "$folder/web" ]; then export PAGE_HOST="$folder/web"; fi
  "$check" "$page" ${frog:+"$out/$standard/pages"} || wrong "check.cpp, $standard"
done

if command -v cmake >/dev/null; then
  echo "CMake: the examples, and lilyframe::embed in another project"
  mkdir "$out/app"
  cp "$here"/examples/{menu.cpp,site.cpp,bmp.h} "$out/app"
  cat >"$out/app/CMakeLists.txt" <<EOF
cmake_minimum_required(VERSION 3.21)
project(app LANGUAGES CXX)
set(CMAKE_BUILD_WITH_INSTALL_RPATH ON)
add_subdirectory("$here" lilyframe)
foreach(program menu site)
  add_executable(\${program} \${program}.cpp)
  target_compile_features(\${program} PRIVATE cxx_std_17)
  target_link_libraries(\${program} PRIVATE lilyframe::embed)
  lilyframe_copy_libraries(\${program})
endforeach()
EOF
  build() { # <source folder> <build folder>
    cmake -S "$1" -B "$2" -DLILYFRAME_EMBED="$library" >"$out/said" 2>&1 && cmake --build "$2" >"$out/said" 2>&1
  }
  if build "$here" "$out/own"; then
    in_c "$out/own/example"
    in_cpp "$out/own"
  else
    wrong "the examples by CMake"
    cat "$out/said"
  fi
  if build "$out/app" "$out/built"; then
    # (Moved, and linked as it is installed: it finds only what was put beside it.)
    mv "$out/built" "$out/moved"
    says $'change gives 70\nvolume 70\nZo\xc3\xa9 saves, volume 70\n'"$out/moved.bmp: 588 by 400 pixels" "$out/moved/menu" "$pages/menu.html" "$out/moved.bmp"
    shows_site "$out/moved/site"
  else
    wrong "another project by CMake"
    cat "$out/said"
  fi
else
  echo "CMake: not checked, there is no cmake"
fi

[ "$failed" = 0 ] && echo "all is well"
exit "$failed"
