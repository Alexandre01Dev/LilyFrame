#!/usr/bin/env bash
# VS Code's desktop (VsCompiled's sources, unchanged) on unbound-electron.
#
#   tools/vscode-desktop.sh build                 # transpile the desktop output into the app root (5 s)
#   tools/vscode-desktop.sh run [VS Code args…]   # start it: its windows are FrogLight
#
# The renderer loads its modules from `<app root>/out/` (workbench.js), so the desktop output must be a folder named
# `out` beside VS Code's package.json, product.json, node_modules and extensions. VsCompiled's own `out/` is left alone
# (and `lilyframe/out`, the web build, too): the app root is a folder of its own whose `out/` is built here and whose
# other entries are links to VsCompiled's.
#
# Environment:
#   VSCOMPILED          VS Code's source tree (~/RiderProjects/VsCompiled)
#   UNBOUND_VSCODE_ROOT    the app root (~/Library/Caches/unbound-electron/vscode-desktop, or $XDG_CACHE_HOME/… elsewhere)
#   UNBOUND_VSCODE_DATA    the user data, extensions and a folder to open ($TMPDIR/unbound-vscode: short, as VS Code's
#                       socket path in the user data folder must stay under 104 bytes); never ~/.vscode-oss
#   UNBOUND_ELECTRON_CLI   the launcher that starts it (this checkout's bin/unbound-electron; a package's
#                       cli/unbound-electron runs it on that package's FrogLight, bridge and, with
#                       UNBOUND_ELECTRON_NODE=bundled, Node)
#
# Everything VS Code keeps stays in UNBOUND_VSCODE_DATA: it runs in its own portable mode (VSCODE_PORTABLE), so the paths
# it otherwise derives from the home folder, which --user-data-dir does not move (the shared storage of
# ~/.vscode-oss-shared, ~/.vscode-oss/argv.json, the policy file), are folders of UNBOUND_VSCODE_DATA too.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
vsc="${VSCOMPILED:-$HOME/RiderProjects/VsCompiled}"
if [[ "$(uname)" == Darwin ]]; then cache="$HOME/Library/Caches"; else cache="${XDG_CACHE_HOME:-$HOME/.cache}"; fi
root="${UNBOUND_VSCODE_ROOT:-$cache/unbound-electron/vscode-desktop}"
data="${UNBOUND_VSCODE_DATA:-${TMPDIR:-/tmp}/unbound-vscode}"
data="${data%/}"

case "${1:-}" in
build)
  mkdir -p "$root"
  for entry in package.json product.json node_modules extensions resources; do
    ln -sfn "$vsc/$entry" "$root/$entry"
  done
  # (build/next joins --out to the source tree: a relative path. It empties its target first: only `out` of the app root.)
  rel="$(node -e 'console.log(require("path").relative(process.argv[1], process.argv[2]))' "$vsc" "$root/out")"
  (cd "$vsc" && node build/next/index.ts transpile --out "$rel" --exclude-tests)
  echo "built: $root/out"
  ;;
run)
  shift
  if [[ ! -f "$root/out/main.js" ]]; then echo "no desktop output in $root: run '$0 build' first" >&2; exit 2; fi
  mkdir -p "$data/user-data" "$data/extensions"
  # (Portable mode needs its folder to exist, and is ignored by a product.json with a "target": VsCompiled's has none.
  # --shared-data-dir says the shared one outright as well.)
  export VSCODE_DEV=1 NODE_ENV=development VSCODE_CLI=1 VSCODE_SKIP_PRELAUNCH=1 VSCODE_PORTABLE="$data"
  exec sh "${UNBOUND_ELECTRON_CLI:-$here/bin/unbound-electron}" "$root" --user-data-dir "$data/user-data" --extensions-dir "$data/extensions" \
    --shared-data-dir "$data/shared-data" "$@"
  ;;
*)
  sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//'
  exit 2
  ;;
esac
