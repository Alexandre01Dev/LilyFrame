# LilyFrame for Node

An HTML and CSS page inside your program, as pixels in memory. For a Mac with Apple silicon, macOS 13 or later, Node 26 or later;
it needs no other package and no network.
Tried on 31 December 2026 on an M1 Pro with macOS 27, with Node 26.5, whose `node:ffi` is experimental. Not tried: an older macOS, Deno, a bundler.

In this folder:

    npm install ./lilyframe && node --experimental-ffi counter.mjs

`counter.mjs` opens `counter.html`, answers its button and keeps its picture in `counter.png`. In your own project, copy the folder
`lilyframe` into it, then `npm install ./lilyframe`.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/node. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).

Downloaded with a browser, macOS may refuse the libraries: they are not signed with an Apple certificate yet. In this folder, before the
line above: `xattr -dr com.apple.quarantine .` takes off the mark the browser put on them. `LILYFRAME_LOG=1` says which libraries are used.
