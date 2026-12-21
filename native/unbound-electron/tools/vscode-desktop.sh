#!/usr/bin/env bash
# VS Code's desktop (VsCompiled's sources, unchanged) on unbound-electron.
#
#   tools/vscode-desktop.sh build                 # transpile the desktop output into the app root (5 s)
#   tools/vscode-desktop.sh build --min           # or bundle it, minified, with its strings, as VS Code ships (1–2 min)
#   tools/vscode-desktop.sh run [--min] [VS Code args…]   # start it: its windows are FrogLight
#
# A transpiled output is one module per file and runs in VS Code's development mode (VSCODE_DEV: its utility processes
# and extension host started with --inspect and --nolazy, the workbench's style sheets one file each); a bundled one is
# what VS Code's own builds are (out/ of its product: a few bundles, minified), and runs as they do (packaged), not in
# development mode. The app root says which it holds in unbound-build.txt; a bundled one is built into its own app root
# by default (…/vscode-desktop-min).
#
# The renderer loads its modules from `<app root>/out/` (workbench.js), so the desktop output must be a folder named
# `out` beside VS Code's package.json, product.json, node_modules and extensions. VsCompiled's own `out/` is left alone
# (and `lilyframe/out`, the web build, too): the app root is a folder of its own whose `out/` is built here and whose
# other entries are links to VsCompiled's (node_modules of a bundled one, a clone: see below).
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

self="${BASH_SOURCE[0]}"
[[ "$self" == */* ]] || self="./$self"
here="$(cd "${self%/*}/.." && pwd)"
vsc="${VSCOMPILED:-$HOME/RiderProjects/VsCompiled}"
if [[ "${OSTYPE:-}" == darwin* ]]; then cache="$HOME/Library/Caches"; else cache="${XDG_CACHE_HOME:-$HOME/.cache}"; fi
command="${1:-}"
[[ $# -gt 0 ]] && shift
suffix=
if [[ "${1:-}" == --min ]]; then suffix=-min; shift; fi
root="${UNBOUND_VSCODE_ROOT:-$cache/unbound-electron/vscode-desktop$suffix}"
data="${UNBOUND_VSCODE_DATA:-${TMPDIR:-/tmp}/unbound-vscode}"
data="${data%/}"

case "$command" in
build)
  mkdir -p "$root"
  for entry in package.json product.json resources; do
    ln -sfn "$vsc/$entry" "$root/$entry"
  done
  if [[ -z $suffix ]]; then
    # (A folder left by an older bundled build works as well: kept.)
    [[ -d "$root/node_modules" && ! -L "$root/node_modules" ]] || ln -sfn "$vsc/node_modules" "$root/node_modules"
  else
    # A built VS Code imports a package only from inside its app root (its node_modules.asar) and refuses one whose real
    # path leads out of it, as a link's does: node_modules is a copy, a copy-on-write clone where the disk has them
    # (APFS, Btrfs, XFS), so it costs no space. (--preserve-symlinks would not do: VS Code clears NODE_OPTIONS for the
    # processes it starts.)
    rm -rf -- "${root:?}/node_modules.new" "${root:?}/node_modules.old"
    if [[ "$(uname)" == Darwin ]]; then cp -cR "$vsc/node_modules/" "$root/node_modules.new"; else cp -R --reflink=auto "$vsc/node_modules/." "$root/node_modules.new"; fi
    if [[ -L "$root/node_modules" ]]; then rm "$root/node_modules"; elif [[ -e "$root/node_modules" ]]; then mv "$root/node_modules" "$root/node_modules.old"; fi
    mv "$root/node_modules.new" "$root/node_modules"
    rm -rf -- "${root:?}/node_modules.old"
    # Configuration (the app's packaging, as VS Code's own build lays out a product): a packaged VS Code reads its
    # packages from node_modules.asar (the renderer's imports: vscode-textmate, xterm…) and the files that must stay
    # files from node_modules.asar.unpacked (onig.wasm, native helpers). Electron reads a folder of that name as any
    # folder, so both are links to node_modules here (an asar archive itself is not read yet: docs/electron-compat.md).
    ln -sfn node_modules "$root/node_modules.asar"
    ln -sfn node_modules "$root/node_modules.asar.unpacked"
  fi
  # (build/next joins --out to the source tree: a relative path. It empties its target first: only `out` of the app root.)
  rel="$(node -e 'console.log(require("path").relative(process.argv[1], process.argv[2]))' "$vsc" "$root/out")"
  rm -f "$root/unbound-build.txt"
  if [[ -n $suffix ]]; then
    (cd "$vsc" && node build/next/index.ts bundle --minify --nls --target desktop --out "$rel")
    echo "bundle --minify --nls" >"$root/unbound-build.txt"
  else
    (cd "$vsc" && node build/next/index.ts transpile --out "$rel" --exclude-tests)
    echo "transpile" >"$root/unbound-build.txt"
  fi
  # Configuration (the app's packaging, as VS Code's product build packages its built-in extensions): each one whose Node
  # entry VS Code's build bundles (esbuild.mts, a main under out/) bundled into <app root>/extensions, its main
  # rewritten to dist/; the others links to VsCompiled's. VsCompiled's tree is never written (tools/vscode-builtin-extensions.cjs).
  # One that fails stays a link, as before, and the build goes on.
  node "$here/tools/vscode-builtin-extensions.cjs" "$vsc" "$root" | tail -n 1 || echo "warning: some built-in extensions were not bundled (above): left as links" >&2
  echo "built: $root/out ($(cat "$root/unbound-build.txt"))"
  ;;
run)
  if [[ ! -f "$root/out/main.js" ]]; then echo "no desktop output in $root: run '$0 build${suffix:+ --min}' first" >&2; exit 2; fi
  [[ -d "$data/user-data" && -d "$data/extensions" ]] || mkdir -p "$data/user-data" "$data/extensions"
  # (Portable mode needs its folder to exist, and is ignored by a product.json with a "target": VsCompiled's has none.
  # --shared-data-dir says the shared one outright as well.)
  export VSCODE_CLI=1 VSCODE_SKIP_PRELAUNCH=1 VSCODE_PORTABLE="$data"
  # (A transpiled output runs in development mode only; a root built before unbound-build.txt was transpiled. A bundled
  # one runs as VS Code's builds run, packaged: its app root is not an argument, which a built VS Code would open as a
  # folder.)
  # (Read by the shell: each command is a process, tens of milliseconds of the start where processes are dear.)
  build=transpile
  if [[ -f "$root/unbound-build.txt" ]]; then read -r build < "$root/unbound-build.txt" || true; fi
  if [[ "$build" == transpile ]]; then
    export VSCODE_DEV=1 NODE_ENV=development
  else
    export UNBOUND_ELECTRON_PACKAGED=1
    if [[ "$OSTYPE" == darwin* ]]; then
      # Start the first local window's engine alongside the packaged main script.
      # Editors should show the current file as soon as it is drawn. A cached
      # picture of yesterday's workbench can cover it until the page settles.
      export UNBOUND_ELECTRON_PREPARE_WINDOW="${UNBOUND_ELECTRON_PREPARE_WINDOW-1}"
      export FROGLIGHT_OPEN_ANIMATION="${FROGLIGHT_OPEN_ANIMATION-0}"
      export FROGLIGHT_STARTUP_SNAPSHOT="${FROGLIGHT_STARTUP_SNAPSHOT-0}"
      export UNBOUND_ELECTRON_COMPACT_HEAP="${UNBOUND_ELECTRON_COMPACT_HEAP-1}"
      # Only the two built-in services. Extensions and terminals still run in
      # their own processes. Set 0 to keep independent crash boundaries for all.
      export UNBOUND_ELECTRON_UTILITY_THREADS="${UNBOUND_ELECTRON_UTILITY_THREADS-fileWatcher,shared-process}"
      # These built-in Node addons already link their own macOS frameworks.
      export UNBOUND_ELECTRON_LINKED_ADDONS="${UNBOUND_ELECTRON_LINKED_ADDONS-vscode-policy-watcher.node,unbound-cocoa.node,spdlog.node,vscode-sqlite3.node,keymapping.node}"
    fi
    # Give the bridge one local module to prepare while the window opens.
    # It still loads and verifies the actual module. LFJS_PRELOAD_MODULE=0 opts out.
    if [[ -z "${LFJS_PRELOAD_MODULE+x}" && -f "$root/out/vs/workbench/workbench.desktop.main.js" ]]; then
      export LFJS_PRELOAD_MODULE="$root/out/vs/workbench/workbench.desktop.main.js"
    fi
  fi
  exec sh "${UNBOUND_ELECTRON_CLI:-$here/bin/unbound-electron}" "$root" --user-data-dir "$data/user-data" --extensions-dir "$data/extensions" \
    --shared-data-dir "$data/shared-data" "$@"
  ;;
*)
  sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//'
  exit 2
  ;;
esac
