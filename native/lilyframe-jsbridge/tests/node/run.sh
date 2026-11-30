#!/bin/bash
# The node runtime (src/node) against Node itself: every case in cases/ run by both, their outputs compared.
#   bash tests/node/run.sh [case...]
# LFJS_NODE: the runtime's runner (examples/node.rs; default target/release/examples/node, built with
#   cargo build --release --features v8 --example node); NODE: the real node (default: node on PATH).
# The addon case needs a C compiler (cc): addon/addon.c is built into addon/build/addon.node first. The TLS cases need
# openssl, for their certificates (tls/build).
set -u
here=$(cd "$(dirname "$0")" && pwd)
crate=$(cd "$here/../.." && pwd)
runner=${LFJS_NODE:-$crate/target/release/examples/node}
# The cases run from cases/: a relative runner is taken from where this was started.
case "$runner" in /*) ;; *) runner="$PWD/$runner" ;; esac
node=${NODE:-$(command -v node)}
[ -x "$runner" ] || { echo "no runner at $runner (cargo build --release --features v8 --example node)"; exit 2; }
[ -x "$node" ] || { echo "no node (NODE=...)"; exit 2; }
mkdir -p "$here/addon/build"
case "$(uname)" in
  Darwin) cc -O1 -bundle -undefined dynamic_lookup -o "$here/addon/build/addon.node" "$here/addon/addon.c" ;;
  *) cc -O1 -shared -fPIC -o "$here/addon/build/addon.node" "$here/addon/addon.c" ;;
esac || { echo "the addon did not build"; exit 2; }
# The TLS cases' certificates, made fresh each run (openssl: tls/make-certs.sh), the same for both runtimes.
bash "$here/tls/make-certs.sh" "$here/tls/build" || { echo "the TLS certificates were not made (OPENSSL=...)"; exit 2; }
cases=("$@")
[ ${#cases[@]} -gt 0 ] || cases=($(cd "$here/cases" && ls *.js *.mjs))
out=$(mktemp -d)
failed=0
# A case that does not end (a handle that keeps the loop alive) fails after LFJS_TEST_TIMEOUT seconds (default 30).
limit=${LFJS_TEST_TIMEOUT:-30}
# A case whose first line is `// run.sh env: NAME=value ...` runs with those variables (paths relative to cases/).
bounded() { local vars=$1; shift; env $vars perl -e 'alarm shift; exec @ARGV or die "exec: $!"' "$limit" "$@"; }
for c in "${cases[@]}"; do
  vars=$(sed -n '1s|^// run\.sh env: ||p' "$here/cases/$c")
  (cd "$here/cases" && bounded "$vars" "$node" "$c" >"$out/$c.node" 2>&1; echo "exit $?" >>"$out/$c.node")
  (cd "$here/cases" && bounded "$vars" "$runner" "$c" >"$out/$c.lf" 2>&1; echo "exit $?" >>"$out/$c.lf")
  if cmp -s "$out/$c.node" "$out/$c.lf"; then
    echo "ok   $c"
  else
    echo "FAIL $c"
    diff -a "$out/$c.node" "$out/$c.lf" | sed 's/^/     /'
    failed=$((failed + 1))
  fi
done
rm -rf "$out"
echo "$((${#cases[@]} - failed)) of ${#cases[@]} the same as node $("$node" --version)"
[ $failed -eq 0 ]
