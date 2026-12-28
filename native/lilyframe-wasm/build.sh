#!/usr/bin/env bash
# LilyFrame to WebAssembly: copies the engine's crates out of the repository, applies engine.patch to the copy and builds
# there. The engine under native/ is never touched.
#
#   bash native/lilyframe-wasm/build.sh [release|small|quick]     the .wasm, in target/lilyframe_wasm.<profile>.wasm
#   bash native/lilyframe-wasm/build.sh native                    the same page drawn without WebAssembly (examples/native.rs)
#   bash native/lilyframe-wasm/build.sh test                      the tests of this folder's own code
#
# Needs the Rust target wasm32-unknown-unknown (rustup). Nothing is downloaded.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); native=$(dirname "$here"); out="$here/target"; copy="$out/engine"; what=${1:-release}
crates=(graphic-angle vendor/taffy lilyframe-compiler lilyframe-css-color lilyframe-embed lilyframe-host lilyframe-html lilyframe-svg lilyframe-truetype lilyframe-ui lilyframe-webgl)
free=$(df -Pk "$here" | awk 'NR == 2 { print int($4 / 1048576) }')
[ "$free" -ge "${FREE_GB:-10}" ] || { echo "only $free GB free on the disk (FREE_GB=n to go lower)" >&2; exit 4; }
case $what in release | small | quick | native | test) ;; *) sed -n '2,9p' "$0"; exit 2 ;; esac

# A fresh copy each time: the files as they are here, without what they built.
mkdir -p "$copy"
for c in "${crates[@]}"; do mkdir -p "$copy/$c"; rsync -a --delete --exclude target "$native/$c/" "$copy/$c/"; done
rsync -a --delete "$here/web-std/" "$copy/lilyframe-web-std/"
rsync -a --delete --exclude target --exclude web --exclude web-std "$here/" "$copy/lilyframe-wasm/"
patch -s -p1 -d "$copy" < "$here/engine.patch"

export CARGO_TARGET_DIR="$out/cargo" CARGO_NET_OFFLINE=true
if command -v rustup > /dev/null; then PATH="$(dirname "$(rustup which cargo)"):$PATH"; fi
cd "$copy/lilyframe-wasm"
if [ "$what" = test ]; then cargo test --offline --profile quick --lib -- pieces parts; exit; fi
if [ "$what" = native ]; then cargo build --offline --release --example native; echo "$CARGO_TARGET_DIR/release/examples/native"; exit; fi
cargo build --offline --lib --profile "$what" --target wasm32-unknown-unknown
wasm="$out/lilyframe_wasm.$what.wasm"; cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/$what/lilyframe_wasm.wasm" "$wasm"
printf '%s: %s bytes, gzip %s' "$wasm" "$(wc -c < "$wasm" | tr -d ' ')" "$(gzip -9 -c "$wasm" | wc -c | tr -d ' ')"
if command -v brotli > /dev/null; then printf ', brotli %s' "$(brotli -q 11 -c "$wasm" | wc -c | tr -d ' ')"; fi; echo
