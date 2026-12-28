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

A page of the web opens with the same call, `Page.open("https://example.com")`, and has nothing of the program's but what
`allow` gives its site (on a Mac with Apple silicon, for now).

The same calls exist in each language; each folder has a short README and examples that show the pages of [`examples/`](examples):

| File | What it is |
|---|---|
| [`hud.fletx`](examples/hud.fletx), [`hud.moss`](examples/hud.moss) | a health bar and a bag, in Froglet: values, a list, a function each way |
| [`rules.flet`](examples/rules.flet) | the rules of a fight, in Froglet, without a page: Froglet as a program's scripting language |
| [`menu.html`](examples/menu.html), `menu.css`, `menu.js` | a settings menu in HTML, CSS and JavaScript, bound the same way |
| [`site/shop.html`](site/shop.html) | a site, a small shop, that a program binds: its purse and its prices are the program's |

`bash bindings/run.sh` lists the examples and starts one: `bash bindings/run.sh python hud`.

One native library does the work: [`lilyframe_embed.h`](../native/lilyframe-embed/include/lilyframe_embed.h) is its whole
interface, and a home-made engine can call it alone. What each adapter does, what was run and what was not:
[`docs/embedding.md`](../docs/embedding.md).

`bash bindings/build.sh` builds the library and puts it in `bindings/lib/`, with the one that runs the pages' scripts.
`bash bindings/web.sh` adds the folder `web`, which shows pages of the web: on a Mac with Apple silicon, with FrogEngine's
`Engine.dylib` (`$FROG_ENGINE`, else FrogEngine-CPP's own build).

An adapter that loads the library while the program runs looks for it at the path it is given, in `$LILYFRAME_EMBED` (the library's
file), beside itself or the program, then in `bindings/lib/` (Rust and Swift: in a debug build only). Godot and Unity look in their
own package. C, C++ and Froglet link it.

A `.fletx` page is built by Froglet's compiler while a program is being made (`frog` of the PATH, or `$LILYFRAME_FROG`), and
ahead for the program that is shipped, which holds no compiler. HTML pages need none. The frog must know `frog embed` (`frog help`
lists it). While a page is written, the library `fletvm_dom` runs it: it is looked for beside `lilyframe_embed`, in
`$LILYFRAME_FLETVM`, then in the folder `fletvm` of frog's own installation.

## License

LilyFrame offers [AGPL-3.0-only](../LICENSES/AGPL-3.0-only.txt), [Community](../LICENSES/Community.md) for eligible proprietary applications, or [Enterprise](../LICENSES/Enterprise.md) by written agreement. Check the [exclusions](../LICENSES/EXCLUSIONS.md) before redistributing a build.

The [Froglet binding](froglet/package/README.md) carries a standalone notice. Check the separate terms of each native library you bundle.
