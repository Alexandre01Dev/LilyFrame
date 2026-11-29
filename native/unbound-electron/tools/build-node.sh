#!/bin/sh
# tools/build-node.sh (--source <folder | node-v….tar.gz | node-v….tar.xz> | --download <version>) [--out <folder>]
#                     [--intl small-icu | full-icu | none] [--no-inspector] [--shared] [--pointer-compression]
#                     [--jobs <n>] [--force] [--dry-run]
#
# Builds a smaller Node for a package's native/<platform>/node (make-package.cjs --node <out>/node, or
# make-package.cjs --build-node <source>, which runs this). Node's own configure, with:
#   --with-intl=small-icu     ICU's data in English only, built in: the default. full-icu keeps every locale; none
#                             leaves out Intl, String.prototype.normalize, \p{…} in regular expressions, buffer.transcode
#                             and IDNA (Node's doc/api/intl.md), which VS Code's Node processes use (Intl.Collator,
#                             Intl.Segmenter, Intl.DateTimeFormat in vs/base/common and vs/editor/common).
#   --without-npm --without-corepack
#                             neither installed, each where this Node's configure offers it (Node 26's has no
#                             --without-corepack: it leaves corepack out unless --with-corepack is given). They never
#                             were part of the binary: nothing is saved there, only in an installed tree, which a
#                             package does not carry.
#   --without-inspector       with --no-inspector only: no node:inspector, --inspect, --cpu-prof or test coverage.
#                             Node's inspector module throws when it is built without it, and VS Code's agent host imports
#                             it as it starts: keep the inspector for VS Code.
#   --without-amaro --without-sqlite
#                             with --no-inspector too, where this Node's configure offers them (TypeScript type
#                             stripping, node:sqlite).
#   --shared                  with --shared only: libnode beside node, named @loader_path on macOS, for a JS bridge
#                             that would use Node's V8 instead of its own (docs/electron-compat.md, "One V8").
#   --experimental-enable-pointer-compression
#                             with --pointer-compression only: V8 keeps its references in 4 bytes instead of 8, as
#                             Electron's V8 does, and a heap costs about 40% less (docs/electron-compat.md, "Memory").
#                             Each heap is then capped at 4 GB, as in Electron. N-API modules load as before. A module
#                             built on V8's C++ API (NAN) has the same NODE_MODULE_VERSION but not the same object
#                             layout, so it must be rebuilt against this Node's headers.
# Then the result is stripped of its debug and local symbols (the exported ones stay: N-API modules look them up) and,
# on macOS, signed again (ad hoc); <out>/build-node.txt says what was built, and from what. A build with the same
# source and options is not done again (--force does it). It takes tens of minutes and about 8 GB of free disk while
# it builds: out/ was past 4 GB before V8 was done, and the static libraries copy the objects they are made of.
#
# --download fetches node-v<version>.tar.xz and SHASUMS256.txt from https://nodejs.org/dist and checks the tarball's
# sum. A tarball is unpacked into <out>/src, and kept there for the next build. --dry-run prints what would run.

set -eu

here=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
source=
download=
out=$here/target/node
intl=small-icu
inspector=yes
shared=no
compress=no
jobs=
force=no
dry=no

fail() {
  echo "build-node: $*" >&2
  exit 2
}

while [ $# -gt 0 ]; do
  case $1 in
    --source | --download | --out | --intl | --jobs)
      [ $# -ge 2 ] || fail "$1 needs a value"
      case $1 in
        --source) source=$2 ;;
        --download) download=${2#v} ;;
        --out) out=$2 ;;
        --intl) intl=$2 ;;
        --jobs) jobs=$2 ;;
      esac
      shift 2
      ;;
    --no-inspector) inspector=no; shift ;;
    --shared) shared=yes; shift ;;
    --pointer-compression) compress=yes; shift ;;
    --force) force=yes; shift ;;
    --dry-run) dry=yes; shift ;;
    -h | --help)
      sed -n '2,/^$/s/^# \{0,1\}//p' "$0"
      exit 0
      ;;
    *) fail "unknown argument $1" ;;
  esac
done

case $intl in small-icu | full-icu | none) ;; *) fail "--intl is one of small-icu, full-icu, none" ;; esac
if [ -n "$source" ] && [ -n "$download" ]; then fail "--source or --download, not both"; fi
if [ -z "$source" ] && [ -z "$download" ]; then fail "which Node? --source <folder | tarball>, or --download <version>"; fi
case $download in '' | [0-9]*.[0-9]*.[0-9]*) ;; *) fail "--download takes a version such as 26.5.0" ;; esac
if [ -z "$jobs" ]; then
  jobs=$(sysctl -n hw.ncpu 2>/dev/null || nproc 2>/dev/null || echo 4)
fi
case $out in /*) ;; *) out=$(pwd)/$out ;; esac

# Runs its arguments, or with --dry-run says it would.
run() {
  if [ "$dry" = yes ]; then
    echo "+ $*"
  else
    "$@"
  fi
}

# The tarball, fetched and checked.
if [ -n "$download" ]; then
  tarball=node-v$download.tar.xz
  base=https://nodejs.org/dist/v$download
  run mkdir -p "$out/download"
  run curl -fsSL -o "$out/download/$tarball" "$base/$tarball"
  run curl -fsSL -o "$out/download/SHASUMS256.txt" "$base/SHASUMS256.txt"
  if [ "$dry" = yes ]; then
    echo "+ (check $tarball's sum against SHASUMS256.txt)"
  else
    (cd "$out/download" && grep " $tarball\$" SHASUMS256.txt | shasum -a 256 -c -) || fail "$tarball: its sum is not SHASUMS256.txt's"
  fi
  source=$out/download/$tarball
fi

# The source tree: a folder as given, or a tarball's, unpacked.
if [ -d "$source" ]; then
  src=$(CDPATH= cd -- "$source" && pwd)
elif [ -f "$source" ] || [ -n "$download" ]; then
  src=$out/src
  if [ ! -f "$src/configure" ] || [ "$force" = yes ]; then
    run rm -rf "$src"
    run mkdir -p "$src"
    run tar -xf "$source" -C "$src" --strip-components 1
  fi
else
  fail "$source: no such folder or tarball"
fi
if [ "$dry" = no ] && [ ! -f "$src/configure" ]; then fail "$src has no configure: not Node's source"; fi

# Whether this Node's configure takes the option $1.
offered() {
  [ -f "$src/configure" ] && (cd "$src" && sh ./configure --help 2>/dev/null) | grep -q -- "$1"
}

flags="--with-intl=$intl"
for option in --without-npm --without-corepack; do
  if offered "$option"; then
    flags="$flags $option"
  elif [ "$dry" = yes ] && [ ! -f "$src/configure" ]; then
    flags="$flags $option?"
  fi
done
if [ "$inspector" = no ]; then
  flags="$flags --without-inspector"
  for option in --without-amaro --without-sqlite; do
    if offered "$option"; then
      flags="$flags $option"
    elif [ "$dry" = yes ] && [ ! -f "$src/configure" ]; then
      flags="$flags $option?"
    fi
  done
fi
[ "$shared" = yes ] && flags="$flags --shared"
if [ "$compress" = yes ]; then
  if offered --experimental-enable-pointer-compression; then
    flags="$flags --experimental-enable-pointer-compression"
  elif [ "$dry" = yes ] && [ ! -f "$src/configure" ]; then
    flags="$flags --experimental-enable-pointer-compression?"
  else
    fail "this Node's configure has no --experimental-enable-pointer-compression"
  fi
fi

stamp="source $source
flags $flags"
if [ "$force" = no ] && [ -f "$out/node" ] && [ -f "$out/build-node.txt" ] && [ "$(sed -n '1,2p' "$out/build-node.txt")" = "$stamp" ]; then
  echo "build-node: $out/node is already built from $source with $flags (--force builds it again)"
  exit 0
fi

echo "build-node: $src: ./configure $flags && make -j$jobs"
if [ "$dry" = yes ]; then
  echo "+ (cd $src && ./configure $flags)"
else
  # (the flags are split into words on purpose)
  # shellcheck disable=SC2086
  (cd "$src" && sh ./configure $flags)
fi
run make -C "$src" -j"$jobs"

release=$src/out/Release
if [ "$dry" = yes ]; then
  echo "+ (copy $release/node$([ "$shared" = yes ] && echo ' and libnode') to $out, strip it, sign it on macOS)"
  exit 0
fi

# Mach-O, ELF, or neither, from the file's first bytes.
kind() {
  case $(od -An -tx1 -N4 "$1" | tr -d ' \n') in
    cffaedfe | cefaedfe | feedfacf | feedface | cafebabe) echo macho ;;
    7f454c46) echo elf ;;
    *) echo other ;;
  esac
}

mkdir -p "$out"
rm -f "$out/node" "$out"/libnode.*
cp "$release/node" "$out/node"
chmod 755 "$out/node"
library_out=
if [ "$shared" = yes ]; then
  library=
  for candidate in "$release"/libnode.*.dylib "$release"/lib/libnode.so.* "$release"/libnode.so.*; do
    if [ -f "$candidate" ] && [ ! -L "$candidate" ]; then
      library=$candidate
      break
    fi
  done
  [ -n "$library" ] || fail "--shared, but $release has no libnode"
  name=$(basename "$library")
  library_out=$out/$name
  cp "$library" "$library_out"
  chmod 755 "$library_out"
  if [ "$(kind "$out/node")" = macho ]; then
    linked=$(otool -L "$out/node" | awk '/libnode\./ { print $1 }')
    install_name_tool -id "@loader_path/$name" "$out/$name"
    [ -z "$linked" ] || install_name_tool -change "$linked" "@loader_path/$name" "$out/node"
  else
    echo "build-node: $name is found as the build names it (its RUNPATH); beside node, LD_LIBRARY_PATH may be needed" >&2
  fi
fi

for file in "$out/node" ${library_out:+"$library_out"}; do
  case $(kind "$file") in
    macho)
      strip -S -x "$file" 2>/dev/null
      codesign --force --sign - "$file" 2>/dev/null
      ;;
    elf) strip --strip-unneeded "$file" ;;
  esac
done

{
  echo "$stamp"
  echo "built $(date -u +%Y-%m-%dT%H:%M:%SZ) on $(uname -sm)"
  for file in "$out/node" ${library_out:+"$library_out"}; do
    echo "size $(basename "$file") $(wc -c <"$file" | tr -d ' ')"
  done
} >"$out/build-node.txt"

for file in "$out/node" ${library_out:+"$library_out"}; do
  printf 'build-node: %s, %s MB\n' "$file" "$(awk "BEGIN { printf \"%.1f\", $(wc -c <"$file") / 1048576 }")"
done
"$out/node" -p '`${process.version}: Intl ${typeof Intl === "object" ? new Intl.DateTimeFormat().resolvedOptions().locale : "none"}, inspector ${process.config.variables.v8_enable_inspector ? "yes" : "no"}, ${process.config.variables.node_shared ? "shared" : "static"}, pointer compression ${process.config.variables.v8_enable_pointer_compression ? "on" : "off"}`' || true
