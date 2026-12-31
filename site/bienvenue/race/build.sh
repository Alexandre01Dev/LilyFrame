#!/bin/sh
# Makes the race's programs one library for the page, librace.a and its header: sh site/bienvenue/race/build.sh <folder>. Only what changed is made again.
# The page shows the three command lines as they are written here (commands.txt), with the sources they were given.
set -eu
here=$(cd "$(dirname "$0")" && pwd); out=${1:?the folder to write}; mkdir -p "$out"; out=$(cd "$out" && pwd); new=${MACOSX_DEPLOYMENT_TARGET:-13.0}; export MACOSX_DEPLOYMENT_TARGET="$new"
# (the standard library of rustup's Rust is made for macOS 11; that of Homebrew's for the macOS of the machine)
rust=${RUSTC:-$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin/rustc}; [ -x "$rust" ] || rust=rustc
print() { cat "$here"/*.h "$here"/*.c "$here"/build.sh "$here"/keep.sh "$here"/c/* "$here"/rust/* "$here"/froglet/*; ${FROG:-frog} --version; "$rust" --version; clang --version; }
[ ! -f "$out/librace.a" ] || [ "$(print | shasum)" != "$(cat "$out/made" 2>/dev/null)" ] || exit 0
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; cp "$here"/*.h "$here"/*.c "$here"/keep.sh "$work"/; cp -R "$here/c" "$here/rust" "$here/froglet" "$work"/; cp "$here/pace.h" "$work/froglet"/; cd "$work"
: > "$out/commands.txt"
does() { echo "$1|$2" >> "$out/commands.txt"; echo "+ $2" >&2; (cd "$1"; shift; shift; "$@"); }

# -ffp-contract=off: clang would round a * b + c once where Rust and Froglet round twice, and the three results would not be the same.
does c "clang -O3 -ffp-contract=off -c *.c" sh -c 'clang -O3 -ffp-contract=off -fvisibility=hidden -ffile-prefix-map="$PWD=." -c *.c'
does rust "rustc -C opt-level=3 --crate-type staticlib lib.rs" "$rust" --edition 2024 -C opt-level=3 --remap-path-prefix="$HOME=/home" --remap-path-prefix="$work=." --crate-name rust_works --crate-type staticlib lib.rs
does froglet "frog build works.flet" ${FROG:-frog} build works.flet --cc "$work/keep.sh" -o ../frogworks.o
clang -O2 -fvisibility=hidden -ffile-prefix-map="$work=." -c race.c
rm -f "$out/librace.a"; libtool -static -o "$out/librace.a" race.o c/*.o frogworks.o rust/librust_works.a
cp race.h "$out"/; print | shasum > "$out/made"
