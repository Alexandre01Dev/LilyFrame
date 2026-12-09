#!/bin/bash
# fetch-sources.sh: downloads what building lfnet needs, from Chromium's own servers only, at the pins of Chrome stable
# 159.0.8154.34, into a new directory outside any repository (README.md, "Building it").
#
#   fetch-sources.sh [--platform <p>] <new directory>         downloads, then writes <new directory>/PROVENANCE.txt
#   fetch-sources.sh [--platform <p>] --plan <new directory>  prints the steps (each URL and pin), downloads nothing
#   fetch-sources.sh --more <root> <path>...                  adds files gn names as missing (addition C, below)
#   fetch-sources.sh --deps <root>                            adds the DEPS repositories listed since <root> was fetched
#
# <p> is the platform the library is built for, and on: mac-arm64 (the default), linux-x64 or win-x64. The sources are
# the same for all three; only Chromium's toolchain differs (items 12 to 15, and Linux's sysroot).
#
# The list is the one the user approved on 2026-11-30: the 15 items (docs/cronet.md, "The trusted build path"), then
# additions A, B and C, and D on 2026-12-01 (docs/cronet.md, "What gn reads besides"); then E, asked for on
# 2026-12-06: the same toolchain for Linux x64 and Windows x64, and Linux's sysroot (docs/cronet.md, "Toolchain").
# Anything beyond it is asked for first, then added here.
# The script runs on macOS for mac-arm64, and on Linux (WSL included) for linux-x64 and win-x64: a Windows tree is
# fetched from WSL onto a Windows drive (/mnt/c/...), then built from Windows. Rules this script keeps:
# - It starts only with at least 6.5 GiB free on the target's disk, and stops as soon as less than 1.5 GiB is left.
# - Each download lands in a directory of its own that did not exist (or was empty) before.
# - Nothing inside a downloaded tree is run. Archives are only checked (byte count, SHA-256) and unpacked; the
#   toolchain they hold runs later, through gn and ninja, the build's documented steps.
# - No user agent, cookie or credential is sent: plain curl and git over https.
set -euo pipefail

TAG=refs/tags/159.0.8154.34
GIT=/usr/bin/git
CURL=/usr/bin/curl
START_KIB=$((6656 * 1024))  # 6.5 GiB
STOP_KIB=$((1536 * 1024))   # 1.5 GiB

# Paths of chromium/src that the build reads (item 1). Non-cone sparse patterns, so a single file can be named.
SRC_PATTERNS=(
  /net/ /base/ /url/ /crypto/ /build/ /build_overrides/ /buildtools/ /tools/clang/scripts/ /tools/rust/
  /chrome/VERSION
  /third_party/abseil-cpp/ /third_party/protobuf/ /third_party/zlib/ /third_party/brotli/ /third_party/simdutf/
  /third_party/modp_b64/
  # The crates //base uses: serde_json_lenient, cxx, and their dependencies (each crate's BUILD.gn under
  # third_party/rust names its deps; syn is v3 there, not v2).
  /third_party/rust/chromium_crates_io/vendor/serde_json_lenient-v0_2/
  /third_party/rust/chromium_crates_io/vendor/serde-v1/
  /third_party/rust/chromium_crates_io/vendor/serde_core-v1/
  /third_party/rust/chromium_crates_io/vendor/serde_derive-v1/
  /third_party/rust/chromium_crates_io/vendor/itoa-v1/
  /third_party/rust/chromium_crates_io/vendor/memchr-v2/
  /third_party/rust/chromium_crates_io/vendor/ryu-v1/
  /third_party/rust/chromium_crates_io/vendor/cxx-v1/
  /third_party/rust/chromium_crates_io/vendor/cxxbridge-macro-v1/
  /third_party/rust/chromium_crates_io/vendor/cxxbridge-flags-v1/
  /third_party/rust/chromium_crates_io/vendor/foldhash-v0_2/
  /third_party/rust/chromium_crates_io/vendor/indexmap-v2/
  /third_party/rust/chromium_crates_io/vendor/equivalent-v1/
  /third_party/rust/chromium_crates_io/vendor/hashbrown-v0_17/
  /third_party/rust/chromium_crates_io/vendor/proc-macro2-v1/
  /third_party/rust/chromium_crates_io/vendor/quote-v1/
  /third_party/rust/chromium_crates_io/vendor/syn-v3/
  /third_party/rust/chromium_crates_io/vendor/unicode-ident-v1/
  # Addition A: what gn reads besides, found by walking every target and import gn gen reaches from
  # //lilyframe/net:lfnet at the tag, each `if` evaluated for macOS arm64 and args.gn. About 4.4 MB.
  # A1. The wrapper directories around items 2 to 11, for their BUILD.gn (each src/ inside is its own repository).
  /third_party/boringssl/ /third_party/libc++/ /third_party/libc++abi/ /third_party/libunwind/
  /third_party/llvm-libc/ /third_party/zstd/ /third_party/dragonbox/ /third_party/fast_float/
  # A2. The BUILD.gn directories of the crates gn builds.
  /third_party/rust/base64/v0_23/ /third_party/rust/cxx/v1/ /third_party/rust/cxx/chromium_integration/
  /third_party/rust/cxxbridge_macro/v1/ /third_party/rust/cxxbridge_flags/v1/ /third_party/rust/equivalent/v1/
  /third_party/rust/foldhash/v0_2/ /third_party/rust/hashbrown/v0_17/ /third_party/rust/indexmap/v2/
  /third_party/rust/itoa/v1/ /third_party/rust/log/v0_4/ /third_party/rust/memchr/v2/ /third_party/rust/proc_macro2/v1/
  /third_party/rust/quote/v1/ /third_party/rust/ref_cast/v1/ /third_party/rust/ref_cast_impl/v1/
  /third_party/rust/ryu/v1/ /third_party/rust/serde/v1/ /third_party/rust/serde_core/v1/
  /third_party/rust/serde_derive/v1/ /third_party/rust/serde_json_lenient/v0_2/ /third_party/rust/sfv/v0_15/
  /third_party/rust/syn/v3/ /third_party/rust/unicode_ident/v1/ /third_party/rust/anyhow/v1/
  /third_party/rust/subtle/v2/ /third_party/rust/syn/v2/
  # A3. More crate sources: //base's base64 and log; //net's structured headers (sfv, ref-cast, ref-cast-impl); and
  #     anyhow, subtle and syn v2, other Rust targets of //base the walk did not reach, to save a round trip.
  /third_party/rust/chromium_crates_io/vendor/base64-v0_23/
  /third_party/rust/chromium_crates_io/vendor/log-v0_4/
  /third_party/rust/chromium_crates_io/vendor/sfv-v0_15/
  /third_party/rust/chromium_crates_io/vendor/ref-cast-v1/
  /third_party/rust/chromium_crates_io/vendor/ref-cast-impl-v1/
  /third_party/rust/chromium_crates_io/vendor/anyhow-v1/
  /third_party/rust/chromium_crates_io/vendor/subtle-v2/
  /third_party/rust/chromium_crates_io/vendor/syn-v2/
  # A4. Code //net builds from outside net/.
  /components/network_time/time_tracker/ /components/unexportable_keys/
  /mojo/public/cpp/bindings/BUILD.gn /mojo/public/cpp/bindings/default_construct_tag.h
  # A5. Build files a loaded BUILD.gn imports.
  /extensions/buildflags/buildflags.gni /testing/test.gni /testing/libfuzzer/fuzzer_test.gni
  /third_party/jni_zero/jni_zero.gni /third_party/closure_compiler/closure_args.gni
  /third_party/closure_compiler/compile_js.gni /tools/grit/grit_rule.gni /tools/grit/grit_args.gni
  /tools/ipc_fuzzer/ipc_fuzzer.gni /tools/metrics/generate_allowlist_from_histograms_file.gni
)

# The repositories DEPS pins for those directories (items 2 to 11, then additions B and D): where each goes under src/,
# its URL, its commit, and its sparse patterns when only some files are fetched (none: the whole tree at that commit).
DEPS_REPOS=(
  "third_party/boringssl/src https://boringssl.googlesource.com/boringssl 7968531b8f882e3ab4c38fac8d8674231f40442e"
  "net/third_party/quiche/src https://quiche.googlesource.com/quiche ac027f3065b8dcdf268386040785a5dc759f79a9"
  "third_party/perfetto https://chromium.googlesource.com/external/github.com/google/perfetto b6533c5df1422eae58d2d3212510d47483d2631c"
  "third_party/libc++/src https://chromium.googlesource.com/external/github.com/llvm/llvm-project/libcxx def01bd012f56d2fd8f5e2dc75dc28a846ab9cdb"
  "third_party/libc++abi/src https://chromium.googlesource.com/external/github.com/llvm/llvm-project/libcxxabi de3f73284c8614bb9408e45d70649f8e7933172e"
  "third_party/libunwind/src https://chromium.googlesource.com/external/github.com/llvm/llvm-project/libunwind 9e44ea2ff4f53a60c2a3d2b6f511d7bab9ab12f0"
  "third_party/llvm-libc/src https://chromium.googlesource.com/external/github.com/llvm/llvm-project/libc 885e2a900ba002ef0ba7b4757da90b0f3aa309e8"
  "third_party/zstd/src https://chromium.googlesource.com/external/github.com/facebook/zstd 10da6ba6de05e29169261fa4b68eb99239f770dd"
  "third_party/dragonbox/src https://chromium.googlesource.com/external/github.com/jk-jeon/dragonbox beeeef91cf6fef89a4d4ba5e95d47ca64ccb3a44"
  "third_party/fast_float/src https://chromium.googlesource.com/external/github.com/fastfloat/fast_float dbeabeeb3e6791cb96994c2a7a084c36e62ccfb2"
  # Addition B: ICU's config.gni alone (net/BUILD.gn imports it whatever the args; no ICU code is built). 2 KB.
  "third_party/icu https://chromium.googlesource.com/chromium/deps/icu.git d3c612f4414600bd06a68db89944df130b5bc248 /config.gni"
  # Addition D (approved 2026-12-01): googletest's gtest_prod.h alone, the FRIEND_TEST macro //base/gtest_prod_util.h
  # includes (through testing/gtest/include/gtest/gtest_prod.h) in most of //base and //net. 2,502 bytes; no test code.
  "third_party/googletest/src https://chromium.googlesource.com/external/github.com/google/googletest.git 6450691fd7d07ef932582206fbafb1a513927e08 /googletest/include/gtest/gtest_prod.h"
)

# Addition C: further files gn gen names as missing, from the sparse repositories above (chromium/src at the tag, ICU
# at its pin) at the commits PROVENANCE.txt records, each recorded there too, up to 20 MB in all across every run.
# Anything larger, or from another repository, is asked for again.
MORE_BUDGET=20000000

die() { echo "fetch-sources: $*" >&2; exit 1; }

# Chromium's toolchain for each platform (items 12 to 15, and addition E): where it goes, its URL, its byte count when
# known, and its SHA-256 when Chromium publishes one. The archives' names are the tag's pins
# (tools/clang/scripts/update.py, tools/rust/update_rust.py, DEPS); only the bucket's folder differs. Linux builds
# against Chromium's Debian sysroot, pinned with its SHA-256 by build/linux/sysroot_scripts/sysroots.json.
CLANG_BUCKET=https://commondatastorage.googleapis.com/chromium-browser-clang
CIPD=https://chrome-infra-packages.appspot.com/dl
SYSROOTS=https://commondatastorage.googleapis.com/chrome-linux-sysroot
CLANG=clang-llvmorg-24-init-17044-gc3223914-1.tar.xz
RUST=rust-toolchain-96a18bf5ffa2b24f9cf3d1c731a9eb121c1acad9-4-llvmorg-24-init-17044-gc3223914.tar.xz
GN=git_revision:4df39f484f1f49f5c7f6264adc88d27811cb7b00
NINJA=version:3@1.12.1.chromium.4
SYSROOT_AMD64=f851add76bdae472fb6c94b4f920bc4a132d85ac607951391297f636af7e934e
tools_for() {
  case $1 in
    mac-arm64) TOOLS=(
      "src/third_party/llvm-build/Release+Asserts $CLANG_BUCKET/Mac_arm64/$CLANG 45274068"
      "src/third_party/rust-toolchain $CLANG_BUCKET/Mac_arm64/$RUST 259507944"
      "gn $CIPD/gn/gn/mac-arm64/+/$GN -"
      "ninja $CIPD/infra/3pp/tools/ninja/mac-arm64/+/$NINJA -"
    ) ;;
    linux-x64) TOOLS=(
      "src/third_party/llvm-build/Release+Asserts $CLANG_BUCKET/Linux_x64/$CLANG 58862184"
      "src/third_party/rust-toolchain $CLANG_BUCKET/Linux_x64/$RUST 287943124"
      "gn $CIPD/gn/gn/linux-amd64/+/$GN -"
      "ninja $CIPD/infra/3pp/tools/ninja/linux-amd64/+/$NINJA -"
      "src/build/linux/debian_bullseye_amd64-sysroot $SYSROOTS/$SYSROOT_AMD64 19314716 $SYSROOT_AMD64"
    ) ;;
    win-x64) TOOLS=(
      "src/third_party/llvm-build/Release+Asserts $CLANG_BUCKET/Win/$CLANG 53275320"
      "src/third_party/rust-toolchain $CLANG_BUCKET/Win/$RUST 427769668"
      "gn $CIPD/gn/gn/windows-amd64/+/$GN -"
      "ninja $CIPD/infra/3pp/tools/ninja/windows-amd64/+/$NINJA -"
    ) ;;
    *) die "no such platform: $1 (mac-arm64, linux-x64 or win-x64)" ;;
  esac
}

byte_count() { /usr/bin/wc -c <"$1" | /usr/bin/tr -d ' '; }
sha256_of() {
  if [[ -x /usr/bin/sha256sum ]]; then /usr/bin/sha256sum "$1"; else /usr/bin/shasum -a 256 "$1"; fi | /usr/bin/awk '{ print $1 }'
}

free_kib() { df -k "$1" | /usr/bin/awk 'NR==2 { print $4 }'; }
ensure_room() {
  local free; free=$(free_kib "$parent")
  (( free >= STOP_KIB )) || die "stopping: $((free / 1024)) MiB free, under the 1.5 GiB margin"
}

# --- Addition C ------------------------------------------------------------------------------------------------------

# Reads a Gitiles JSON tree listing (one field per line) on stdin: "<type> <size> <name>" per entry, "-" for no size.
gitiles_entries() {
  /usr/bin/awk -F'"' '
    /^ *"type":/ { t = $4 }
    /^ *"name":/ { n = $4 }
    /^ *"size":/ { s = $3; gsub(/[^0-9]/, "", s) }
    /^ *}/ { if (t != "") print t, (s == "" ? "-" : s), n; t = ""; n = ""; s = "" }'
}

# What the server holds at <path> in <url> at <commit>, before anything is fetched: "<type> <size> <path>" per entry,
# recursively (type blob, or commit for another repository's directory). Gitiles for Chromium's hosts; the repository
# itself for a file:// origin (tests).
server_listing() {
  local url=$1 commit=$2 rel=$3
  case $url in
    file://*)
      "$GIT" -C "${url#file://}" ls-tree -r -l "$commit" -- "$rel" | /usr/bin/awk -F'\t' '{ split($1, f, " "); print f[2], f[4], $2 }' ;;
    https://*.googlesource.com/*)
      local parent name entry type size
      parent=$(dirname "$rel"); [[ $parent == . ]] && parent=
      name=$(basename "$rel")
      entry=$("$CURL" -fsSL --retry 5 --retry-delay 2 --proto '=https' --tlsv1.2 "$url/+/$commit/$parent?format=JSON&long=1" | gitiles_entries |
        /usr/bin/awk -v n="$name" '$3 == n') || die "$url: no listing of /$parent (Gitiles refused or failed; try again later)"
      read -r type size _ <<<"$entry"
      case $type in
        blob | commit) echo "$type $size $rel" ;;
        tree)
          "$CURL" -fsSL --retry 5 --retry-delay 2 --proto '=https' --tlsv1.2 "$url/+/$commit/$rel?format=JSON&recursive=1&long=1" | gitiles_entries |
            while read -r type size name; do echo "$type $size $rel/$name"; done ;;
      esac ;;
    *) die "$url: not a host this script lists" ;;
  esac
}

# fetch-sources.sh --more <root> <path>...: each path as gn names it (//foo/bar.gni, or foo/bar/ for a directory).
# Every path is checked before anything is fetched, and one refused path refuses them all.
more() {
  local root=$1; shift
  [[ $root == /* ]] || die "give an absolute path: $root"
  local provenance=$root/PROVENANCE.txt
  [[ -f $provenance ]] || die "$root has no PROVENANCE.txt: fetch into it first"
  parent=$(dirname "$root")
  local used; used=$(/usr/bin/awk '$1 == "more" { sum += $NF } END { print sum + 0 }' "$provenance")
  # What each accepted path fetches: its repository, its sparse pattern, the file or directory it checks out, its
  # PROVENANCE.txt line, and what to say once it is there.
  local raw repos=() wanted=() paths=() records=() said=()
  for raw in "$@"; do
    local p=${raw#//}; p=${p%/}
    [[ $p =~ ^[A-Za-z0-9_][A-Za-z0-9_./+-]*$ && /$p/ != */../* && /$p/ != */./* ]] ||
      die "not a plain path inside src/: $raw"
    # The repository it belongs to: the longest DEPS directory it is under, else chromium/src.
    local repo=$root/src rel=$p r dir url rev patterns best= sparse=
    for r in "${DEPS_REPOS[@]}"; do
      read -r dir url rev patterns <<<"$r"
      if [[ $p == "$dir"/* && ${#dir} -gt ${#best} ]]; then best=$dir sparse=$patterns; fi
    done
    if [[ -n $best ]]; then
      [[ -n $sparse ]] || die "$p is in $best, fetched whole at its pin: it has no such file; ask before fetching elsewhere"
      repo=$root/src/$best rel=${p#"$best"/}
    fi
    # Still the repository, URL and commit PROVENANCE.txt recorded when it was fetched.
    local head reldir=${repo#"$root"/}
    url=$("$GIT" -C "$repo" config remote.origin.url) || die "$repo is not a fetched repository"
    head=$("$GIT" -C "$repo" rev-parse HEAD)
    /usr/bin/awk -v u="$url" -v d="$reldir" -v h="$head" '$1 == "git" && $2 == u && $4 == "->" && $5 == d && $7 == h { ok = 1 } END { exit !ok }' "$provenance" ||
      die "$reldir is not at the URL and commit PROVENANCE.txt records"

    local listing bytes pattern
    listing=$(server_listing "$url" "$head" "$rel")
    bytes=$(/usr/bin/awk '$1 == "blob" { sum += $2 } END { print sum + 0 }' <<<"$listing")
    /usr/bin/grep -q '^blob ' <<<"$listing" || die "$p: no such file in $url at $head (another repository's, or a mistake): ask"
    if [[ $listing == "blob $bytes $rel" ]]; then pattern=/$rel; else pattern=/$rel/; fi
    (( used + bytes <= MORE_BUDGET )) ||
      die "$p: $bytes bytes would bring addition C to $((used + bytes)) bytes, over its 20 MB: ask"
    /usr/bin/awk '$1 == "commit" { print "not fetched, another repository (ask first): " $3 }' <<<"$listing"
    used=$((used + bytes))
    repos+=("$repo") wanted+=("$pattern") paths+=("$repo/$rel") records+=("more $url $head $p $bytes")
    said+=("$p: $bytes bytes from $url (addition C: $used of $MORE_BUDGET bytes used)")
  done

  # One sparse-checkout add per repository: each one rewrites the whole index, about a minute on Chromium's.
  ensure_room
  local r i add
  while IFS= read -r r; do
    add=()
    for i in "${!repos[@]}"; do [[ ${repos[$i]} == "$r" ]] && add+=("${wanted[$i]}"); done
    "$GIT" -C "$r" sparse-checkout add "${add[@]}"
  done < <(printf '%s\n' "${repos[@]}" | /usr/bin/sort -u)
  for i in "${!repos[@]}"; do
    [[ -e ${paths[$i]} ]] || die "${paths[$i]#"$root"/src/}: not checked out"
    echo "${records[$i]}" >>"$provenance"
    echo "${said[$i]}"
  done
}

fresh_dir() {
  if [[ -e $1 ]]; then
    [[ -d $1 && -z $(ls -A "$1") ]] || die "$1 exists and is not empty"
  else
    mkdir -p "$1"
  fi
}

# One shallow, partial git fetch of one revision into a new directory, recorded in $provenance. Hooks are off: nothing
# of the repository runs.
git_fetch() {
  local dir=$1 url=$2 rev=$3; shift 3
  ensure_room
  fresh_dir "$dir"
  "$GIT" -C "$dir" -c init.defaultBranch=main init -q
  "$GIT" -C "$dir" config core.hooksPath /dev/null
  # The files as the server holds them, whatever the user's git does with line ends (a Windows tree included).
  "$GIT" -C "$dir" config core.autocrlf false
  "$GIT" -C "$dir" remote add origin "$url"
  if [[ $# -gt 0 ]]; then
    "$GIT" -C "$dir" sparse-checkout set --no-cone "$@"
  fi
  "$GIT" -C "$dir" fetch -q --depth=1 --filter=blob:none origin "$rev"
  "$GIT" -C "$dir" -c advice.detachedHead=false checkout -q FETCH_HEAD
  echo "git $url $rev -> ${dir#"$root"/} at $("$GIT" -C "$dir" rev-parse HEAD)" >>"$provenance"
}

# fetch-sources.sh --deps <root>: the DEPS repositories above that <root>'s PROVENANCE.txt does not record yet, for a
# root fetched before they joined the list (each was approved first). One recorded at another commit is refused.
deps() {
  root=$1
  [[ $root == /* ]] || die "give an absolute path: $root"
  provenance=$root/PROVENANCE.txt
  [[ -f $provenance ]] || die "$root has no PROVENANCE.txt: fetch into it first"
  parent=$(dirname "$root")
  local r dir url rev patterns recorded added=0
  for r in "${DEPS_REPOS[@]}"; do
    read -r dir url rev patterns <<<"$r"
    recorded=$(/usr/bin/awk -v d="src/$dir" '$1 == "git" && $4 == "->" && $5 == d { print $2, $3 }' "$provenance")
    if [[ -n $recorded ]]; then
      [[ $recorded == "$url $rev" ]] || die "src/$dir is recorded as $recorded, not $url $rev"
      continue
    fi
    # shellcheck disable=SC2086 # the patterns are words without spaces or glob characters
    git_fetch "$root/src/$dir" "$url" "$rev" $patterns
    echo "src/$dir: $url at $rev"
    added=$((added + 1))
  done
  echo "$added repositories added"
}

if [[ ${1:-} == --more ]]; then
  shift
  [[ $# -ge 2 ]] || die "usage: fetch-sources.sh --more <root> <path>..."
  more "$@"
  exit 0
fi
if [[ ${1:-} == --deps ]]; then
  shift
  [[ $# -eq 1 ]] || die "usage: fetch-sources.sh --deps <root>"
  deps "$1"
  exit 0
fi

# --- Items 1 to 15, A, B and D ------------------------------------------------------------------------------------------

platform=mac-arm64
if [[ ${1:-} == --platform ]]; then
  [[ $# -ge 2 ]] || die "usage: fetch-sources.sh [--platform <p>] [--plan] <new directory>"
  platform=$2; shift 2
fi
tools_for "$platform"
plan=0
if [[ ${1:-} == --plan ]]; then plan=1; shift; fi
[[ $# -eq 1 ]] || die "usage: fetch-sources.sh [--platform <p>] [--plan] <new directory>"
root=$1
[[ $root == /* ]] || die "give an absolute path: $root"

if [[ $plan -eq 1 ]]; then
  echo "git $root/src https://chromium.googlesource.com/chromium/src.git $TAG"
  for p in "${SRC_PATTERNS[@]}"; do echo "sparse $p"; done
  for r in "${DEPS_REPOS[@]}"; do
    read -r dir url rev patterns <<<"$r"
    echo "git $root/src/$dir $url $rev"
    for p in $patterns; do echo "sparse $p"; done
  done
  for t in "${TOOLS[@]}"; do read -r dir url size _ <<<"$t"; echo "file $root/$dir $url $size"; done
  exit 0
fi

# The tree must not land in a repository: it is never committed, and git would see it as untracked work.
parent=$(dirname "$root")
[[ -d $parent ]] || die "no such directory: $parent"
if "$GIT" -C "$parent" rev-parse --git-dir >/dev/null 2>&1; then die "$parent is inside a git repository"; fi
[[ ! -e $root ]] || die "$root already exists: give a new directory"

free=$(free_kib "$parent")
(( free >= START_KIB )) || die "only $((free / 1024)) MiB free: the build starts at 6.5 GiB"

mkdir "$root"
provenance=$root/PROVENANCE.txt
{
  echo "lfnet sources, fetched $(date -u +%Y-%m-%dT%H:%M:%SZ) by native/lilyframe-cronet/lfnet/fetch-sources.sh"
  echo "Chrome stable tag: $TAG"
  echo "Platform: $platform"
} >"$provenance"

# One file, checked against its expected byte count when known and its SHA-256 when published, recorded with its
# SHA-256, then unpacked.
fetch_file() {
  local dir=$1 url=$2 size=$3 expected=${4:-} archive got sum
  ensure_room
  archive=$root/downloads/$(basename "$dir").archive
  mkdir -p "$root/downloads"
  "$CURL" -fsSL --retry 5 --retry-delay 2 --proto '=https' --tlsv1.2 -o "$archive" "$url"
  got=$(byte_count "$archive")
  [[ $size == - || $got == "$size" ]] || die "$url: $got bytes, expected $size"
  sum=$(sha256_of "$archive")
  [[ -z $expected || $sum == "$expected" ]] || die "$url: sha256 $sum, expected $expected"
  echo "file $url -> ${dir#"$root"/} ($got bytes, sha256 $sum)" >>"$provenance"
  ensure_room
  fresh_dir "$dir"
  case $url in
    *.tar.xz | "$SYSROOTS"/*) /usr/bin/tar -xJf "$archive" -C "$dir" ;;
    *) /usr/bin/unzip -q "$archive" -d "$dir" ;;  # CIPD packages are zip files
  esac
  rm "$archive"
}

git_fetch "$root/src" https://chromium.googlesource.com/chromium/src.git "$TAG" "${SRC_PATTERNS[@]}"
for r in "${DEPS_REPOS[@]}"; do
  read -r dir url rev patterns <<<"$r"
  # shellcheck disable=SC2086 # the patterns are words without spaces or glob characters
  git_fetch "$root/src/$dir" "$url" "$rev" $patterns
done
for t in "${TOOLS[@]}"; do
  read -r dir url size sum <<<"$t"
  fetch_file "$root/$dir" "$url" "$size" "$sum"
done
rmdir "$root/downloads"
echo "done: $root ($(( $(free_kib "$parent") / 1024 )) MiB left). Next: README.md, \"Building it\"."
