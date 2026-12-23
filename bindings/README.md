# LilyFrame in other languages, toolkits and engines

A page of a program's own, in the program: a panel in a window, a health bar over a game. The page is written in
[Froglet](examples/hud.fletx) with a [MOSS](examples/hud.moss) style, or in [HTML and CSS](examples/menu.html); the program gives
it values, calls its functions, and gives it functions to call. In Python:

```python
hud = lilyframe.Page.open("examples/hud.fletx", 300, 260)
hud.set("health", 73)                                 # a value of the page's store
hud.define("use", lambda item: inventory.use(item))   # what `extern "app" fun use(item: String);` calls
hud.call("heal", 10)                                  # what the page exports
```

The same calls exist in each language; each folder has a short README and examples that show the pages of [`examples/`](examples):

| File | What it is |
|---|---|
| [`hud.fletx`](examples/hud.fletx), [`hud.moss`](examples/hud.moss) | a health bar and a bag, in Froglet: values, a list, a function each way |
| [`rules.flet`](examples/rules.flet) | the rules of a fight, in Froglet, without a page: Froglet as a program's scripting language |
| [`menu.html`](examples/menu.html), `menu.css`, `menu.js` | a settings menu in HTML, CSS and JavaScript, bound the same way |

`bash bindings/run.sh` lists the examples and starts one: `bash bindings/run.sh python hud`.

One native library does the work: [`lilyframe_embed.h`](../native/lilyframe-embed/include/lilyframe_embed.h) is its whole
interface, and a home-made engine can call it alone. What each adapter does, what was run and what was not:
[`docs/embedding.md`](../docs/embedding.md).

`bash bindings/build.sh` builds the library and puts it in `bindings/lib/`, with the one that runs the pages' scripts. Every
adapter looks for it in this order: the path it is given, `$LILYFRAME_EMBED` (the library's file), beside itself, `bindings/lib/`.
A `.fletx` page is built by Froglet's compiler while a program is being made (`frog` of the PATH, or `$LILYFRAME_FROG`), and
ahead for the program that is shipped, which holds no compiler. HTML pages need none.
