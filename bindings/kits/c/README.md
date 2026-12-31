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

Downloaded with a browser, macOS may refuse the libraries: they are not signed with an Apple certificate yet. In this folder, before the
line above: `xattr -dr com.apple.quarantine .` takes off the mark the browser put on them. `LILYFRAME_LOG=1` says which libraries are used.
