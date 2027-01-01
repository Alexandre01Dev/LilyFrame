# LilyFrame for Rust

An HTML and CSS page inside your program, as pixels in memory or in a texture of your engine. For a Mac with Apple silicon, macOS 13
or later, Rust 1.88 or later; no other crate and no network.
Tried on 31 December 2026 on an M1 Pro with macOS 27, with Rust 1.98, in a debug build. Not tried: an older macOS or Rust, a release build.

In this folder:

    cargo run

`src/main.rs` opens `counter.html`, answers its button and keeps its picture in `counter.bmp`. In your own project:
`lilyframe-embed = { path = "…/lilyframe-embed" }`; its libraries are in `lib`, for debug builds. Ship both beside your program.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/rust. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).

**A page in Froglet**, instead of HTML: `frog embed hud.fletx --for rust` puts this kit in place, and the page ready in its folder `page`: a
native library, which needs clang (`xcode-select --install`) on the machine that makes it and nothing on the one that runs it. Open
`Page::open(absolute("page/hud.html")?, …)`. Its `extern "app" fun` are what your program defines.

**See it as you edit.** While you write the page, open its source instead: `Page::open(absolute("hud.fletx")?, ViewOptions { watch: true, … })`.
Each save is there in the running program, its values kept. `frog` is on the PATH, or named by `$LILYFRAME_FROG`. A save takes the seconds
clang needs, or half a second with a frog that comes with `libfletvm_dom`.

**Where to take the kit.** `frog embed --for rust` brings these same files and checks them. Downloaded with a browser, macOS may refuse
the libraries: they are not signed with an Apple certificate yet. Compare the archive's SHA-256 with the one its page gives
(`shasum -a 256 <the .zip>`), then `xattr -dr com.apple.quarantine .` in this folder takes off the browser's mark.
`LILYFRAME_LOG=1` says which libraries a program took.
