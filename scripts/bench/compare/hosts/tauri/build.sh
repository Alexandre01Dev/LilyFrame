#!/bin/bash
# build.sh: the chat and Lantern as two Tauri applications, in ../../engines/tauri/. A build of its own takes about 500 MB
# while it runs; pass --offline when the crates of Cargo.lock are already on the machine.
set -euo pipefail
cd "$(dirname "$0")"; mkdir -p ../../engines/tauri
for page in chat lantern; do
  TAURI_CONFIG="{\"build\":{\"frontendDist\":\"../../pages/$page\"}}" cargo build --release --locked "$@"
  cp target/release/chat "../../engines/tauri/lilyframe-bench-$page"
done
