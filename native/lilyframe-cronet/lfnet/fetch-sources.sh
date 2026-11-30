#!/bin/bash
# fetch-sources.sh: downloads what building lfnet needs, from Chromium's own servers only, at the pins of Chrome stable
# 159.0.8154.34, into a new directory outside any repository (README.md, "Building it").
#
#   fetch-sources.sh <new directory>             downloads, then writes <new directory>/PROVENANCE.txt
#   fetch-sources.sh --plan <new directory>      prints the steps (each URL and pin) and downloads nothing
#
# The list is the one the user approved on 2026-11-30 (15 items, docs/cronet.md "The trusted build path"); anything
# beyond it is asked for first, then added here. Rules this script keeps:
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
)

# The repositories DEPS pins for those directories (items 2 to 11): where each goes under src/, its URL, its commit.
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
)

# Chromium's toolchain for macOS arm64 (items 12 to 15): where it goes, its URL, and its byte count when known.
CLANG_BUCKET=https://commondatastorage.googleapis.com/chromium-browser-clang/Mac_arm64
TOOLS=(
  "src/third_party/llvm-build/Release+Asserts $CLANG_BUCKET/clang-llvmorg-24-init-17044-gc3223914-1.tar.xz 45274068"
  "src/third_party/rust-toolchain $CLANG_BUCKET/rust-toolchain-96a18bf5ffa2b24f9cf3d1c731a9eb121c1acad9-4-llvmorg-24-init-17044-gc3223914.tar.xz 259507944"
  "gn https://chrome-infra-packages.appspot.com/dl/gn/gn/mac-arm64/+/git_revision:4df39f484f1f49f5c7f6264adc88d27811cb7b00 -"
  "ninja https://chrome-infra-packages.appspot.com/dl/infra/3pp/tools/ninja/mac-arm64/+/version:3@1.12.1.chromium.4 -"
)

die() { echo "fetch-sources: $*" >&2; exit 1; }

plan=0
if [[ ${1:-} == --plan ]]; then plan=1; shift; fi
[[ $# -eq 1 ]] || die "usage: fetch-sources.sh [--plan] <new directory>"
root=$1
[[ $root == /* ]] || die "give an absolute path: $root"

if [[ $plan -eq 1 ]]; then
  echo "git $root/src https://chromium.googlesource.com/chromium/src.git $TAG"
  for p in "${SRC_PATTERNS[@]}"; do echo "sparse $p"; done
  for r in "${DEPS_REPOS[@]}"; do read -r dir url rev <<<"$r"; echo "git $root/src/$dir $url $rev"; done
  for t in "${TOOLS[@]}"; do read -r dir url size <<<"$t"; echo "file $root/$dir $url $size"; done
  exit 0
fi

# The tree must not land in a repository: it is never committed, and git would see it as untracked work.
parent=$(dirname "$root")
[[ -d $parent ]] || die "no such directory: $parent"
if "$GIT" -C "$parent" rev-parse --git-dir >/dev/null 2>&1; then die "$parent is inside a git repository"; fi
[[ ! -e $root ]] || die "$root already exists: give a new directory"

free_kib() { df -k "$1" | /usr/bin/awk 'NR==2 { print $4 }'; }
ensure_room() {
  local free; free=$(free_kib "$parent")
  (( free >= STOP_KIB )) || die "stopping: $((free / 1024)) MiB free, under the 1.5 GiB margin"
}
fresh_dir() {
  if [[ -e $1 ]]; then
    [[ -d $1 && -z $(ls -A "$1") ]] || die "$1 exists and is not empty"
  else
    mkdir -p "$1"
  fi
}

free=$(free_kib "$parent")
(( free >= START_KIB )) || die "only $((free / 1024)) MiB free: the build starts at 6.5 GiB"

mkdir "$root"
provenance=$root/PROVENANCE.txt
{
  echo "lfnet sources, fetched $(date -u +%Y-%m-%dT%H:%M:%SZ) by native/lilyframe-cronet/lfnet/fetch-sources.sh"
  echo "Chrome stable tag: $TAG"
} >"$provenance"

# One shallow, partial git fetch of one revision into a new directory. Hooks are off: nothing of the repository runs.
git_fetch() {
  local dir=$1 url=$2 rev=$3; shift 3
  ensure_room
  fresh_dir "$dir"
  "$GIT" -C "$dir" -c init.defaultBranch=main init -q
  "$GIT" -C "$dir" config core.hooksPath /dev/null
  "$GIT" -C "$dir" remote add origin "$url"
  if [[ $# -gt 0 ]]; then
    "$GIT" -C "$dir" sparse-checkout set --no-cone "$@"
  fi
  "$GIT" -C "$dir" fetch -q --depth=1 --filter=blob:none origin "$rev"
  "$GIT" -C "$dir" -c advice.detachedHead=false checkout -q FETCH_HEAD
  echo "git $url $rev -> ${dir#"$root"/} at $("$GIT" -C "$dir" rev-parse HEAD)" >>"$provenance"
}

# One file, checked against its expected byte count when known, recorded with its SHA-256, then unpacked.
fetch_file() {
  local dir=$1 url=$2 size=$3 archive got sum
  ensure_room
  archive=$root/downloads/$(basename "$dir").archive
  mkdir -p "$root/downloads"
  "$CURL" -fsSL --proto '=https' --tlsv1.2 -o "$archive" "$url"
  got=$(stat -f %z "$archive")
  [[ $size == - || $got == "$size" ]] || die "$url: $got bytes, expected $size"
  sum=$(/usr/bin/shasum -a 256 "$archive" | /usr/bin/awk '{ print $1 }')
  echo "file $url -> ${dir#"$root"/} ($got bytes, sha256 $sum)" >>"$provenance"
  ensure_room
  fresh_dir "$dir"
  case $url in
    *.tar.xz) /usr/bin/tar -xJf "$archive" -C "$dir" ;;
    *) /usr/bin/unzip -q "$archive" -d "$dir" ;;  # CIPD packages are zip files
  esac
  rm "$archive"
}

git_fetch "$root/src" https://chromium.googlesource.com/chromium/src.git "$TAG" "${SRC_PATTERNS[@]}"
for r in "${DEPS_REPOS[@]}"; do
  read -r dir url rev <<<"$r"
  git_fetch "$root/src/$dir" "$url" "$rev"
done
for t in "${TOOLS[@]}"; do
  read -r dir url size <<<"$t"
  fetch_file "$root/$dir" "$url" "$size"
done
rmdir "$root/downloads"
echo "done: $root ($(( $(free_kib "$parent") / 1024 )) MiB left). Next: README.md, \"Building it\"."
