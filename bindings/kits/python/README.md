# LilyFrame for Python

An HTML and CSS page inside your program. For a Mac with Apple silicon, macOS 13 or later, Python 3.9 or later; it needs no other
package and no network.
Tried on 31 December 2026 on an M1 Pro with macOS 27, with Python 3.9 (macOS's) and 3.14 (Homebrew's). Not tried: an older macOS, conda,
this example's own window.

In this folder:

    python3 -m venv .venv && .venv/bin/pip install lilyframe-*.whl && .venv/bin/python counter.py

`counter.py` opens `counter.html` and answers its button: in a window if your Python has tkinter, else in `counter.png`
(`--picture` asks for the picture). A page's picture without a program: `.venv/bin/python -m lilyframe counter.html --out page.png`.

The guide: https://github.com/Alexandre01Dev/LilyFrame/tree/main/bindings/python. Licences: `LICENSE` (LilyFrame) and
`THIRD-PARTY-NOTICES.txt` (what the libraries hold of others), also inside the wheel.

**A page in Froglet**, instead of HTML: `frog embed hud.fletx --for python` puts this kit in place, and the page ready in its folder `page`: a
native library, which needs clang (`xcode-select --install`) on the machine that makes it and nothing on the one that runs it. Open
`lilyframe.Page.open("page/hud.html", 320, 220)`. Its `extern "app" fun` are what your program defines.

**See it as you edit.** While you write the page, open its source instead: `lilyframe.Page.open("hud.fletx", 320, 220, watch=True)`.
Each save is there in the running program, its values kept. `frog` is on the PATH, or named by `$LILYFRAME_FROG`. A save takes the seconds
clang needs, or half a second with a frog that comes with `libfletvm_dom`.

**Where to take the kit.** `frog embed --for python` brings these same files and checks them. Downloaded with a browser, macOS may refuse
the libraries: they are not signed with an Apple certificate yet. Compare the archive's SHA-256 with the one its page gives
(`shasum -a 256 <the .zip>`), then `xattr -dr com.apple.quarantine .` in this folder takes off the browser's mark.
`LILYFRAME_LOG=1` says which libraries a program took.
