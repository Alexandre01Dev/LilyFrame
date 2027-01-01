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

**A page in Froglet**, instead of HTML: `frog embed hud.fletx --for node` puts this kit in place, and the page ready in its folder `page`: a
native library, which needs clang (`xcode-select --install`) on the machine that makes it and nothing on the one that runs it. Open
`Page.open('page/hud.html', …)`. Its `extern "app" fun` are what your program defines.

**See it as you edit.** While you write the page, open its source instead: `Page.open('hud.fletx', { watch: true, … })`.
Each save is there in the running program, its values kept. `frog` is on the PATH, or named by `$LILYFRAME_FROG`. A save takes the seconds
clang needs, or half a second with a frog that comes with `libfletvm_dom`.

**Where to take the kit.** `frog embed --for node` brings these same files and checks them. Downloaded with a browser, macOS may refuse
the libraries: they are not signed with an Apple certificate yet. Compare the archive's SHA-256 with the one its page gives
(`shasum -a 256 <the .zip>`), then `xattr -dr com.apple.quarantine .` in this folder takes off the browser's mark.
`LILYFRAME_LOG=1` says which libraries a program took.
