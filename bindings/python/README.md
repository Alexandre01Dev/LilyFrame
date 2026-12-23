# LilyFrame in Python

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, in a Python program: as pixels in memory,
or as a tkinter widget. `ctypes` only, nothing to compile, no dependency, Python 3.9 or later.

```python
import lilyframe

hud = lilyframe.Page.open("ui/hud.fletx", 300, 260, scale=2)      # its .moss styles come with it; "menu.html" opens too
hud.define("price", lambda item: PRICES[item])                    # its `extern "app" fun price(item: String): Int`
hud.define("use", bag.use)
hud.on_change("health", print)                                    # when the page changes it
hud.set("health", 73)                                             # the `store` of the page
hud.set("items", [{"name": "Sword", "count": 1, "rank": "rare"}]) # dicts or dataclasses
now = hud.call("heal", 10)                                        # its `export fun heal(amount: Int): Int`
hud.set_style("color.accent", "#2f9e44")                          # a MOSS token

while running:
    hud.update()                                  # its turn: your functions are called from here
    for x, y, width, height in hud.refresh():     # what changed in hud.picture since the last refresh
        texture.write(x, y, width, height, hud.picture.part((x, y, width, height)))
```

A wrong name or type is an error at the call: `the page has no value helth: health?`. The same page is
[`../examples/hud.fletx`](../examples/hud.fletx) and [`hud.moss`](../examples/hud.moss), 54 lines and 78.

**Froglet without a page**, for rules, tools and mods: `rules = lilyframe.Script.open("mods/rules.flet")`, then `define`, `set`,
`get` and `call` as above ([`examples/rules.py`](examples/rules.py)).

**Edit and see**: `Page.open(..., watch=True)` loads the page again when one of its files is saved, with the values it had. A
mistake is told in the terminal, with its file, line and column, and the page stays. Froglet's compiler `frog` does it, from the
`PATH`, `$LILYFRAME_FROG` or `lilyframe.init(frog=...)`. A program that is shipped needs none: ship what `frog embed --release ui`
makes.

**An HTML page** is bound the same way: `lilyframe.values`, `lilyframe.provide({heal})` and `await lilyframe.app.price("Sword")`
in its scripts, or `data-value="health"` and `data-call="use"` without a script.

**Input** goes in by `hud.pointer`, `wheel`, `key`, `text`, `compose`. **Pixels**: `picture.pixels` is a writable memoryview
(RGBA); `numpy.frombuffer(picture.pixels, "u1").reshape(picture.height, picture.width, 4)` shares it without a copy.
`lilyframe.View` is the same without the bindings: `load_file`, `load_folder`, `load_html`, `post` and the events.

In tkinter: `import lilyframe.tk`, `page = lilyframe.tk.Page(root, "ui/hud.fletx", width=300, height=260)`, then `page.pack()`
and `page.view.set("health", 73)`. In asyncio: `Page(..., threaded=True, wake=lambda: loop.call_soon_threadsafe(news.set))`.

- Examples: `python3 examples/bag.py` (Froglet, without a window), `examples/hud.py` (the same in a window), `examples/rules.py`
  (a script alone), `examples/window.py` (HTML)
- Check, without a window: `python3 check.py`
- A page's picture in a file: `python3 -m lilyframe hud.fletx --set health=73 --size 300x260 --scale 2 --out hud.png`

The library is looked for at the path given to `lilyframe.init`, or in `$LILYFRAME_EMBED` (one that is named is that one or
none), then in the package's folder, then in `../lib` of this repository. To ship a program, copy the two libraries of
`bindings/lib` in the package's folder.

## What was run

On 2026-12-23, on a Mac (Apple silicon, macOS 27), with the library's release build and Froglet's compiler written in Froglet:
`check.py` with Python 3.14.7 (Homebrew), 3.14.0 (python.org) and 3.9.6 (Xcode). One check in each fails: an error thrown by a
script that is not built ahead does not say its file and line yet. The tkinter widget is checked by the second Python alone, with
Tk 8.6.17, in a window that is never shown: mouse, wheel, size and clipboard by Tk's own events; the keyboard's handlers are
called with made-up events, since Tk gives keys to the active window alone. `examples/bag.py` and `rules.py` were run; the windows
of `hud.py` and `window.py` were not opened. Not run: Windows, Linux, Tk 9, a real input method, a package built from
`pyproject.toml`, a page built with `--release`.

## Limits

- A page belongs to the thread of its first `update` or `wait`: close its view there. A view that is forgotten gives a
  ResourceWarning, and is closed only if the garbage collector runs on that thread.
- Tk draws a Mac's window at one pixel a point: pages look less sharp there than in a native view. Tk takes about 6 ms to show
  a new picture of 800 by 600 pixels, less when a part of it changed.
- On Windows, Tk does not say where a key is, only which letter it types: `KeyboardEvent.code` is that of a US keyboard.
- The library's shared surfaces and its filling of OpenGL, Metal and Direct3D textures are not wrapped.
