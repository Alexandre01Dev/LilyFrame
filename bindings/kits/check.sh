#!/usr/bin/env bash
# Tries kits as a stranger has them: an empty folder, an empty HOME, no cargo nor frog on the PATH, no network, and nothing of this
# account that can be read, so nothing of this repository either.   bash bindings/kits/check.sh <folder of archives> [c python …]
# Each program presses its page's button three times and keeps the picture; Swift and Java open a window, so here they are only
# compiled (WINDOWS=1 runs them too). WITHOUT=1 takes the libraries out first: every program must then fail, or the trial with them
# proved nothing, some other copy of this machine having been found.
set -uo pipefail
archives="$(cd "$1" && pwd)"; shift; [ $# -gt 0 ] || set -- c python swift java csharp node rust
where() { local f; f="$(command -v "$1")" || return 1; f="$(python3 -c 'import os, sys; print(os.path.realpath(sys.argv[1]))' "$f")"; dirname "$f"; }
rules="(version 1)(allow default)(deny network*)(allow network* (local unix))(deny file-read-data (subpath \"$HOME\"))"
failed=0
for language in "$@"; do
    # (Compiled, they need no library: only their window can tell.)
    case "${WITHOUT:-}$language" in 1java|1swift) echo "== $language: not tried without its libraries: its window is"; continue;; esac
    stranger="$(mktemp -d /private/tmp/lf-kit.XXXXXX)"; mkdir "$stranger/home" "$stranger/tmp"; at="$stranger/a folder"; mkdir "$at"
    unzip -q "$archives/lilyframe-$language-"*.zip -d "$at" || { failed=1; continue; }
    cd "$at"/lilyframe-*/ || exit 1; path=/usr/bin:/bin
    if [ -n "${WITHOUT:-}" ]; then
        find . -name '*.dylib' -delete; for package in *.whl packages/*.nupkg; do [ -f "$package" ] && zip -q -d "$package" '*.dylib'; done
    fi
    # The line of the kit's README, as it is.
    line="$(sed -n 's/^    //p' README.md | head -1)"
    case $language in
        python) path="$(where "${PYTHON:-python3}"):$path";; node) path="$(where node):$(dirname "$(command -v npm)"):$path";;
        java) path="$(where java):$path"; [ -n "${WINDOWS:-}" ] || line="javac -cp lib/lilyframe.jar -d \"$stranger/out\" Counter.java";;
        csharp) path="$(where dotnet):$path";; rust) path="$(where cargo):$path";;
        swift) [ -n "${WINDOWS:-}" ] || line="swift build --disable-sandbox";;
    esac
    echo "== $language: $line"
    env -i HOME="$stranger/home" TMPDIR="$stranger/tmp" PATH="$path" LANG=en_US.UTF-8 DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 DOTNET_SKIP_FIRST_TIME_EXPERIENCE=1 \
        sandbox-exec -p "$rules" bash -c "$line" > "$stranger/said" 2>&1; status=$?
    tail -${LINES_:-6} "$stranger/said"; made="$(find . -maxdepth 1 \( -name 'counter.bmp' -o -name 'counter.png' \))"
    if [ -n "${WITHOUT:-}" ]; then
        if [ $status != 0 ] && [ -z "$made" ]; then echo "   fails without the libraries, as it must"; else echo "   WORKS WITHOUT ITS LIBRARIES"; failed=1; fi
        cd /; rm -rf "$stranger"; continue
    fi
    if [ $status = 0 ]; then echo "   works${made:+, and made ${made#./}}"; [ -z "$made" ] || [ -z "${KEEP:-}" ] || cp "$made" "$KEEP/$language.${made##*.}"; else echo "   FAILED: $status"; failed=1; fi
    cd /; rm -rf "$stranger"
done
exit $failed
