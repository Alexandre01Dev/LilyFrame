#!/bin/sh
# FrogLight checked for the targets other than this machine's that are installed (rustup target list --installed): a
# module declared under another's #[cfg(...)] (cpuprof's Windows x64 only) built here and failed elsewhere twice. Each
# installed target among macOS, Linux and Android is checked (cargo check: no linker needed); none installed: says so.
# Usage: scripts/check-froglight-targets.sh [target-dir]
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
froglight="$root/native/froglight"
target_dir=${1:-"$froglight/target/check-other-targets"}
installed=$(rustup target list --installed)
checked=0
for target in aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-linux-android aarch64-linux-android; do
    if printf '%s\n' "$installed" | grep -qx "$target"; then
        echo "== cargo check --target $target =="
        (cd "$froglight" && cargo check --release --target "$target" --target-dir "$target_dir")
        checked=$((checked + 1))
    fi
done
if [ "$checked" -eq 0 ]; then
    echo "no other target installed (rustup target add x86_64-unknown-linux-gnu, for one)" >&2
    exit 2
fi
echo "FrogLight checked for $checked other target(s)"
