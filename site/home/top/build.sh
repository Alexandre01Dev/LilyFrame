#!/bin/zsh
# Compiles the top of the home page (its bar and its first screen): zsh site/home/top/build.sh. FROG=<path> for another frog.
# The sources are Froglet and MOSS: site/design/ecrans/froglet/ (the first screen), site/design/nav/ (the bar), site/design/button/. main.js, main.css
# and the pictures are made here from them: change the sources, never these. main.js begins with the templates of the app: in a file of their own, a browser
# that keeps an older main.js (Safari does when a page is loaded again) finds none of its templates in the new one, and the first screen never starts. It takes a frog that has std.webgl.
set -e
A=${0:A:h}; D=$A/../../design; B=$D/built/ecrans-page
node $D/nav/draw.mjs > /dev/null
node $D/build.mjs --page design/ecrans
cp $B/main.css $A/
node -e '
const fs = require("fs"), [from, to] = process.argv.slice(1), page = fs.readFileSync(from + "/index.html", "utf8"), all = page.match(/<!--fletx-templates-->([\s\S]*?)<!--\/fletx-templates-->/); if (!all) throw Error("no templates in the built page")
fs.writeFileSync(to + "/main.js", `{const t=document.createElement("div");t.hidden=true;t.innerHTML=${JSON.stringify(all[1].trim())};document.body.append(t)}\n` + fs.readFileSync(from + "/main.js", "utf8"))' $B $A
cp $D/ecrans/froglet/mirrors.webp $D/ecrans/froglet/map-wide.jpg $D/ecrans/froglet/map-tall.jpg $D/ecrans/froglet/game-lit.webp $D/ecrans/froglet/game-dark.webp $A/
# the section that says how this page is made shows these very files
node $A/../tools/made.mjs | head -1
