#!/bin/sh
# macOS arm64. Use trusted Froglet sources, compiler and kit. Opening grants
# the native app access to process statistics and the Unbound launcher.
set -eu
umask 077
ulimit -c 0
unset CDPATH
PATH=/usr/bin:/bin:/usr/sbin:/sbin
export PATH

fail() { printf '%s\n' "$*" >&2; exit 1; }
usage() {
    cat >&2 <<'USAGE'
Usage: build-native-macos.sh [--dry-run] build|run|open|test /absolute/workspace [tests/name_test.flet ...]
  build   Create a new workspace and compile V4 from source.
  run     Build in a new workspace and open in the foreground.
  open    Open a trusted workspace made by build, at its original path.
  test    Copy V4 into a new workspace and run selected or all Froglet tests.
  --dry-run checks prerequisites without writing, building or opening.
Overrides: FROG_REPO_ROOT (frog-new/tree), SCALPEL_KIT (engine and bridge), SCALPEL_NODE.
  open/run use SCALPEL_FROGLIGHT or a current native/froglight/target/release build.
USAGE
    exit 2
}

absolute() {
    case "$1" in /*) ;; *) fail "An absolute path is required: $1" ;; esac
}
directory() {
    absolute "$1"
    (cd -P "$1" && pwd -P) || fail "Directory missing: $1"
}
executable() {
    absolute "$1"
    [ -f "$1" ] && [ -x "$1" ] || fail "Executable missing: $1"
}
required() {
    for file do [ -f "$file" ] || fail "File missing: $file"; done
}

dry=no
if [ "${1-}" = --dry-run ]; then dry=yes; shift; fi
[ "$#" -ge 2 ] || usage
mode=$1
requested=$2
shift 2
case "$mode" in
    build|run|open) [ "$#" -eq 0 ] || usage ;;
    test) ;;
    *) usage ;;
esac
[ "$(uname -sm)" = "Darwin arm64" ] || fail 'Scalpel native requires macOS on Apple silicon.'
here=$(cd -P "$(dirname "$0")" && pwd -P)
repo=$(cd -P "$here/../../../.." && pwd -P)
source="$here/v4"
preview="$here/site-preview/resources/app"
node=${SCALPEL_NODE:-/opt/homebrew/bin/node}
executable "$node"
absolute "$requested"
parent=$(directory "$(dirname "$requested")")
root="$parent/$(basename "$requested")"
case "$root" in "$repo"|"$repo"/*|*/.|*/..) fail 'Choose a workspace outside the source checkout.' ;; esac

if [ "$mode" = open ]; then
    [ -d "$root" ] && [ ! -L "$root" ] && [ "$(stat -f '%u:%Lp' "$root")" = "$(id -u):700" ] ||
        fail 'Expected a private workspace owned by the current user.'
    required "$root/.scalpel-v4" "$root/site-preview/resources/app/package.json" "$root/site-preview/resources/app/main.cjs"
    [ "$(cat "$root/.scalpel-v4")" = "$root" ] || fail 'The preview requires the original build directory.'
    for name in home tmp v4 v4/dist site-preview; do
        [ -d "$root/$name" ] && [ ! -L "$root/$name" ] || fail "Invalid workspace directory: $name"
    done
else
    [ ! -e "$root" ] && [ ! -L "$root" ] || fail "Workspace already exists: $root"
    tree=$(directory "${FROG_REPO_ROOT:-$HOME/develop/unbound-work/s/frog-new/tree}")
    frog="$(dirname "$tree")/two/frog-next"
    executable "$frog"
    executable /usr/bin/clang
    required "$tree/Tools/FrogCliSelfHost/src/Cli/PageBeside.flet" "$source/project.pad" \
        "$source/src/scalpel.native.fletx" "$preview/package.json" "$preview/main.cjs" \
        "$here/../scalpel-report/built/scalpel_report.mjs"
    for suite do
        case "$suite" in tests/*/*|*[!A-Za-z0-9_./]*) usage ;; tests/*_test.flet) required "$source/$suite" ;; *) usage ;; esac
    done
fi
if [ "$mode" = open ] || [ "$mode" = run ]; then
    kit=$(directory "${SCALPEL_KIT:-$HOME/develop/unbound-work/s/kit-b44}")
    # The kit supplies the graphics engine and V8. The launcher and the Rust host must include
    # the current package probe and isolated run support. An old kit alone is insufficient.
    runtime=${SCALPEL_FROGLIGHT:-$repo/native/froglight/target/release/froglight}
    electron="$repo/native/unbound-electron"
    executable "$runtime"
    required "$kit/Engine.dylib" "$kit/v8/lilyframe_jsbridge.dylib" "$electron/bin/unbound-electron.js" "$electron/lib/secondary-asar.cjs"
    LC_ALL=C /usr/bin/grep -aFq UNBOUND_ELECTRON_ASAR_SCRATCH "$runtime" ||
        fail 'Rebuild FrogLight with the current std.unbound host and specify it in SCALPEL_FROGLIGHT.'
fi
if [ "$dry" = yes ]; then printf '%s %s\n' "$mode" "$root"; exit 0; fi

isolated() {
    env -i HOME="$root/home" CFFIXED_USER_HOME="$root/home" USERPROFILE="$root/home" \
        TMPDIR="$root/tmp/" PATH="$PATH" LANG=en_US.UTF-8 "$@"
}
compiler() {
    isolated FROG_REPO_ROOT="$tree" LILYFRAME_ROOT="$repo" FROG_JOBS="$jobs" "$frog" "$@"
}
verify() {
    isolated "$node" "$here/generate-native-example.cjs" verify "$root"
    isolated /usr/bin/codesign --verify "$root/v4/dist/.lily/froglet/libscalpel.dylib"
}

if [ "$mode" != open ]; then
    mkdir "$root"
    cd "$root"
    mkdir home tmp v4 site-preview site-preview/resources
    # Copy only source inputs, never a previous dist/ or compiler cache.
    for name in project.pad public styles src tests; do cp -R "$source/$name" v4/; done
    cp -R "$preview" site-preview/resources/
    links=$(find v4 site-preview -type l -print)
    [ -z "$links" ] || fail 'Symbolic links are not allowed in the copied sources.'
    isolated "$node" "$here/generate-native-example.cjs" generate "$root"
    cd v4
    if [ "$mode" = test ]; then
        jobs=1
        if [ "$#" -eq 0 ]; then set -- tests/*_test.flet; fi
        for suite do compiler test "$suite"; done
        exit 0
    fi
    jobs=2
    compiler build --lib src/scalpel.fletx --shared --dev --cc /usr/bin/clang
    verify
    printf '%s\n' "$root" > "$root/.scalpel-v4"
    if [ "$mode" = build ]; then exit 0; fi
else
    verify
fi

cd "$root/v4/dist"
exec env -i HOME="$root/home" CFFIXED_USER_HOME="$root/home" USERPROFILE="$root/home" \
    TMPDIR="$root/tmp/" PATH="/opt/homebrew/bin:$PATH" LANG=fr_FR.UTF-8 \
    FROG_ENGINE="$kit/Engine.dylib" FROG_JSBRIDGE="$kit/v8/lilyframe_jsbridge.dylib" \
    FROGLIGHT_STARTUP_SNAPSHOT=0 UNBOUND_ELECTRON_FROGLIGHT="$runtime" \
    "$runtime" --site "$PWD" --page scalpel.html --app --app-name Scalpel \
    --app-id dev.lilyframe.scalpel.separateV4 --size 1280x820 --icon "$PWD/icons/scalpel-512.png" \
    --grant froglet-native,system,unbound --unbound-launcher "$electron/bin/unbound-electron.js" \
    --unbound-node "$node"
