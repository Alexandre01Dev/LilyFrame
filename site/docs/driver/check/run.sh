#!/bin/bash
# run.sh <name> <page> [frames] [isolation] : plays <name>.test.flet in the FrogLight inside the installed Unbound Browser, without a window, and keeps its lines in real/<name>.jsonl.
# The picture it makes of each failure (about 1 MB) goes away with the temporary folder. Frames: how long a line is tried again (300, five seconds, when nothing is said).
here=$(cd "$(dirname "$0")" && pwd); site=$(cd "$here/../../.." && pwd); K="/Applications/Unbound Browser.app/Contents/Resources/runtime"
away=$(mktemp -d); cp "$here/$1.test.flet" "$away/"; trap 'find "$away" -maxdepth 1 -type f -name "$1.test.flet*" -delete; rmdir "$away"' EXIT
FROG_JSBRIDGE="$K/v8/lilyframe_jsbridge.dylib" FROGLIGHT_TEST_TIMEOUT_FRAMES="${3:-300}" "$K/froglight" --site "$site" --page "$2" --size "${SIZE:-600x480}" --test "$away/$1.test.flet" --test-reporter jsonl --test-isolation "${4:-test}" 2>&1 | grep '^PWTEST' | cut -c8- \
  | node -e 'for (const l of require("fs").readFileSync(0, "utf8").trim().split("\n")) { const { event, name, line, message } = JSON.parse(l); if (event === "pass" || event === "fail") console.log(JSON.stringify({ event, name, line, message })) }' > "$here/real/$1.jsonl"
wc -l < "$here/real/$1.jsonl"
