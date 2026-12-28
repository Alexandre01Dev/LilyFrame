#!/usr/bin/env bash
# The tests default to isolated temporary SQLite files and never use the live application's database.
set -euo pipefail
cd "$(dirname "$0")/.."
frog=${FROG:-frog}
python=${PYTHON:-python3}
unset LILY_DSN LILY_DRIVER LILY_PUBLIC_ORIGIN LILY_CERT LILY_KEY LILY_SESSION_TTL LILY_PAGE_LIMIT
bash build.sh "$@"
"$frog" test --role server tests/components_test.flet
"$frog" build --role server tests/data.flet -o build/data-test
"$frog" build --role server tests/external.flet -o build/external
LILY_DSN=:memory: ./build/data-test
mkdir -p build/open
LILY_EXPORT="$PWD/build/open/input.json" "$python" -I tests/http.py
cp ../../packages/lilyframe.openapi/tools/{project.pad,import.flet} build/open/
(cd build/open; "$frog" run import.flet)
cat build/open/client.flet tests/contract.flet >build/roundtrip.flet
"$frog" run --role client build/roundtrip.flet >build/contract.log
grep "ok OpenAPI" build/contract.log
if grep -E 'lily_call|CREATE TABLE|LILY_DSN|lily_sessions|argon2' web/lilydata.js; then
    echo "Server code in the browser bundle" >&2; exit 1
fi
echo "ok   server code is absent from the web bundle"
