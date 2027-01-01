# LilyFrame for C and C++

An HTML and CSS page inside your program. For a Mac with Apple silicon, macOS 13 or later.
Tried on 31 December 2026 on an M1 Pro with macOS 27, in C and C++17 with Apple's clang. Not tried: an older macOS, gcc, CMake, a window.

In this folder:

    cc counter.c -Iinclude -Llib -llilyframe_embed -Wl,-rpath,@executable_path/lib -o counter && ./counter

`counter.c` opens `counter.html`, answers its button and keeps its picture in `counter.bmp`. In C++17, `include/lilyframe.hpp`
says the same in fewer lines: `auto page = lilyframe::Page::open("counter.html", {320, 220, 2}); page.define("add", [&] { page.set("count", ++count); });`

Ship the two files of `lib` beside your program. Without `liblilyframe_jsbridge.dylib` a page is drawn, and nothing in it answers.
Every call is described in `include/lilyframe_embed.h`; the guide is https://github.com/Alexandre01Dev/LilyFrame/blob/main/docs/embedding.md.
Licences: `LICENSE` (LilyFrame) and `THIRD-PARTY-NOTICES.txt` (what the libraries hold of others).

**A page in Froglet**, instead of HTML: `frog embed hud.fletx --for c` puts this kit in place, and the page ready in its folder `page`: a
native library, which needs clang (`xcode-select --install`) on the machine that makes it and nothing on the one that runs it. Open
`lfe_view_open(page, "/…/page/hud.html")`. Its `extern "app" fun` are what your program defines.

**See it as you edit.** While you write the page, open its source instead: `LFE_VIEW_WATCH` in the options' `flags`, then `lfe_view_open(page, "/…/hud.fletx")`.
Each save is there in the running program, its values kept. `frog` is on the PATH, or named by `$LILYFRAME_FROG`. A save takes the seconds
clang needs, or half a second with a frog that comes with `libfletvm_dom`.

**Where to take the kit.** `frog embed --for c` brings these same files and checks them. Downloaded with a browser, macOS may refuse
the libraries: they are not signed with an Apple certificate yet. Compare the archive's SHA-256 with the one its page gives
(`shasum -a 256 <the .zip>`), then `xattr -dr com.apple.quarantine .` in this folder takes off the browser's mark.
`LILYFRAME_LOG=1` says which libraries a program took.
