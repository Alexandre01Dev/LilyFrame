#!/bin/sh
# Writes the race's sources as the page shows them, word for word, with the command that compiles each: sh site/bienvenue/race/listing.sh > listing.flet
here=$(cd "$(dirname "$0")" && pwd)
text() { sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/\$/\\$/g' -e 's/$/\\n/' "$1" | tr -d '\n'; }
echo "// Written by race/listing.sh from the files that were compiled."
echo "const CODE: List<List<String>> = ["
for w in sort bodies trees words shape numbers; do printf '    ["'; text "$here/c/$w.c"; printf '", "'; text "$here/rust/$w.rs"; printf '", "'; text "$here/froglet/$w.flet"; printf '"],\n'; done | sed '$s/,$//'
echo "];"
printf 'const ASKED: List<String> = ['; sed -n 's/^does [a-z]* "\([^"]*\)".*/"\1"/p' "$here/build.sh" | paste -sd, - | tr -d '\n'; echo '];'
echo "/// What the language l (0 C, 1 Rust, 2 Froglet) does the work w with; and the command that compiled it."
echo "export fun code(w: Int, l: Int): String { return CODE[w][l]; }"
echo "export fun asked(l: Int): String { return ASKED[l]; }"
