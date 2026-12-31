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

Downloaded with a browser, macOS may refuse the libraries: they are not signed with an Apple certificate yet. In this folder, before the
line above: `xattr -dr com.apple.quarantine .` takes off the mark the browser put on them. `LILYFRAME_LOG=1` says which libraries are used.
