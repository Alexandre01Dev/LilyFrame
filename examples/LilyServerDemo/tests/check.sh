#!/usr/bin/env bash
# FROG must be absolute if it is outside PATH. Node 22 or later. No third-party packages.
set -euo pipefail
cd "$(dirname "$0")/.."
frog=${FROG:-frog}
bash build.sh dev
"$frog" build --role server --variant dev tests/fixture.flet -o build/fixture
node tests/http.mjs
"$frog" build --role server --variant dev tests/names.flet -o build/names
node tests/names.mjs
node --test tests/browser.test.mjs tests/rest.test.mjs
"$frog" build --role server --variant prod tests/rest.flet -o build/rest
node tests/rest.mjs
node ../../packages/lilyframe/rest/generate.mjs tests/catalog.openapi.json src catalog Catalog
"$frog" run --role client tests/consumer.flet >build/consumer.log
grep "returned a typed Item" build/consumer.log
"$frog" check --no-fix --role server tests/consumer.flet
cat > build/wrong-id.flet <<'FLET'
role client
import apiClient.{NotesApi};
import lilyframe.browser.{browserRest};
NotesApi(browserRest).find("42").detach();
FLET
if "$frog" check --no-fix --role client build/wrong-id.flet >build/type.log 2>&1 || ! grep -q FLET1216 build/type.log; then
    cat build/type.log
    exit 1
fi
echo "ok   rejected String for a generated integer parameter"
"$frog" check --no-fix --role device --variant prod
"$frog" check --no-fix --role server --variant prod
"$frog" check --no-fix --role client --variant prod --platform web
if "$frog" check --no-fix --role client src/service.flet >build/role.log 2>&1 || ! grep -q FLET4129 build/role.log; then
    cat build/role.log
    exit 1
fi
echo "ok   production selections and refusal of a server entry in a client build"
