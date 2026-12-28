#!/bin/bash
# Opens a page of this site in FrogLight, LilyFrame's own window: no browser. open.sh [page under site/] [WxH]
# The programs are those that Unbound already installed on this Mac: nothing is built, nothing is downloaded.
site="$(cd "$(dirname "$0")/../../.." && pwd)"; kit="$HOME/.local/share/unbound-web/runtime"
# (The world is made in one go, longer than the 250 ms a script has by default.)
FROG_JSBRIDGE="$kit/v8/lilyframe_jsbridge.dylib" LFJS_BUDGET_MS=0 exec "$kit/froglight" --site "$site" --page "${1:-design/gaming/index.html}" --size "${2:-1440x810}"
