#!/usr/bin/env bash
# FROG must be absolute if it is outside PATH. Node 22 or later. No third-party packages.
set -euo pipefail
cd "$(dirname "$0")/.."
frog=${FROG:-frog}
bash build.sh dev
"$frog" build --role server --variant dev tests/fixture.flet -o build/fixture
node tests/http.mjs
node --test tests/browser.test.mjs
"$frog" check --no-fix --role server --variant prod
"$frog" check --no-fix --role client --variant prod --platform web
if "$frog" check --no-fix --role client src/service.flet >build/role.log 2>&1 || ! grep -q FLET4129 build/role.log; then
    cat build/role.log
    exit 1
fi
echo "ok   production selections and refusal of a server entry in a client build"
