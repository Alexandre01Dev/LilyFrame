#!/usr/bin/env python3
"""Report the relative links of the repository's Markdown files that lead nowhere.

Usage: python3 scripts/check_doc_links.py [--exclude DIR ...]

Checks every Markdown file git tracks, except third-party code and the archive (frozen notes
whose links point at the repository as it was). A link is `[text](target)` or `<img src="target">`;
web addresses, mail addresses and in-page anchors are skipped, and `#anchor` is cut off before the
file is looked up. Exit code 0 when every link resolves, 1 otherwise (each broken link is listed).
"""
import argparse
import os
import re
import subprocess
import sys

DEFAULT_EXCLUDES = (
    "docs/archive/", "ThirdParty/", "vendor/", "node_modules/", "glfw/", "Linking/", "third_party/",
)
LINK = re.compile(r"!?\[[^\]]*\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)|<img[^>]+src=\"([^\"]+)\"")
FENCE = re.compile(r"^\s*(```|~~~)")


def tracked_markdown(root):
    out = subprocess.run(["git", "ls-files", "-z", "*.md"], cwd=root, capture_output=True, check=True)
    return [p for p in out.stdout.decode("utf-8").split("\0") if p]


def links(text):
    in_fence = False
    for number, line in enumerate(text.splitlines(), 1):
        if FENCE.match(line):
            in_fence = not in_fence
            continue
        if in_fence:
            continue
        line = re.sub(r"`[^`]*`", "", line)
        for match in LINK.finditer(line):
            yield number, match.group(1) or match.group(2)


def is_external(target):
    return re.match(r"^[a-zA-Z][a-zA-Z0-9+.-]*:", target) is not None or target.startswith("#")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--exclude", action="append", default=[], help="a path prefix to skip")
    args = parser.parse_args()
    root = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True,
                          check=True).stdout.strip()
    excludes = DEFAULT_EXCLUDES + tuple(args.exclude)
    broken = []
    files = [f for f in tracked_markdown(root) if not any(f.startswith(e) or f"/{e}" in f for e in excludes)]
    for path in files:
        with open(os.path.join(root, path), encoding="utf-8", errors="replace") as handle:
            text = handle.read()
        for number, target in links(text):
            if is_external(target):
                continue
            target = target.split("#", 1)[0].split("?", 1)[0]
            if not target:
                continue
            base = root if target.startswith("/") else os.path.join(root, os.path.dirname(path))
            if not os.path.exists(os.path.normpath(os.path.join(base, target.lstrip("/")))):
                broken.append(f"{path}:{number}: {target}")
    for line in broken:
        print(line)
    print(f"{len(files)} Markdown files checked, {len(broken)} broken links", file=sys.stderr)
    return 1 if broken else 0


if __name__ == "__main__":
    sys.exit(main())
