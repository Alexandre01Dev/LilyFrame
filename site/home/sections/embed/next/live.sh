#!/bin/bash
# Puts this folder on the home page as it is now: next/ is where one works, live/ is what the page shows.
# Left out: the pages that show one window alone (hosts/*.html), the pictures of the real programs, the tools.
cd "$(dirname "$0")"
/usr/bin/rsync -a --delete --exclude='hosts/*.html' --exclude='hosts/real' --exclude='index.html' --exclude='*.sh' ./ ../live/
ls ../live ../live/hosts | tr '\n' ' '; echo
