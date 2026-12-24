#!/bin/bash
# install.sh: puts next/ in place, one folder up, each file whole (written beside, then renamed).
# Run it from next/source/. It adds and replaces files; it removes nothing.
set -e
next="$(cd "$(dirname "$0")/.." && pwd)"
[ "$(basename "$next")" = next ] || { echo "run the copy that is in next/source/"; exit 1; }
place="$(dirname "$next")"
cd "$next"
find . -type f ! -name '.DS_Store' | while read -r file; do
  mkdir -p "$place/$(dirname "$file")"
  cp "$file" "$place/$file.part"
  # next/ is one folder deeper than the place: the two shared addresses of index.html lose one level
  if [ "$file" = ./index.html ]; then /usr/bin/sed -i '' -e 's#\.\./\.\./commun\.css#../commun.css#' -e 's#\.\./\.\./polices/#../polices/#' "$place/$file.part"; fi
  mv "$place/$file.part" "$place/$file"
done
