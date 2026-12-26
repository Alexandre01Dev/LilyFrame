# LilyFrame in Froglet

Two things, apart from each other:

- **A page in a Froglet program**: the package `lilyframe.embed` (`package/`), over the C interface of
  [lilyframe_embed.h](../../native/lilyframe-embed/include/lilyframe_embed.h).
- **A page whose own logic is Froglet**, in any program of any language: [`../examples/hud.fletx`](../examples/hud.fletx), and
  every README of [`bindings`](..).

```froglet
import lilyframe.embed.{View, Picture, PageEvent};

using var hud = View(300, 260, 2.0, true) {
    hud.open("/absolute/path/of/hud.fletx");          // or an .html page, or a script: rules.flet
    hud.setInt("health", 73);                         // a value of the page's store
    String now = hud.call("heal", "[10]");            // a function it exports: "83"
    hud.setStyle("color.accent", "#2f9e44");          // a token of its style
    Picture picture = Picture();
    // Each turn of the application:
    hud.click(40.0, 80.0);
    hud.update();
    for (said in hud.events()) { /* PageEvent.Call(name, arguments, ask) => …, PageEvent.Value(name, json) => … */ }
    if (hud.pixels(picture)) { /* a new picture: picture.pixels[y * picture.width + x] */ }
}
```

`./check.sh` copies the library, builds the logic of a page and the examples (`example/bound.flet`, `example/main.flet`,
`example/site.flet`, `example/bound_site.flet`), runs them as native programs without a window, and reads what they print.
`FROG=<path>` names the frog to use: the one written in Froglet (0.1.0-selfhost or later); `LILYFRAME_EMBED=<path>` another
library than the one of `bindings/lib`.

## A page of the web

```froglet
using var site = View(900, 600, 2.0) {
    site.open("https://example.com");                 // the same call: an address instead of a path
    site.settle();
    for (said in site.events()) {
        match (said) { PageEvent.Address(where) => print("the page is at ${where}"), _ => {} }   // whose page it is: show it
    }
}
```

Where no page of the web can be shown, the Error of `open` says what is missing: for now they are shown on macOS on Apple silicon
only, and need the folder `web` beside the library (`native/web`), which `check.sh` copies when it is there.
[`example/site.flet`](example/site.flet) makes a picture of one. From `example`, once `check.sh` has put the library there:

```sh
LIBRARY_PATH="$PWD/native" DYLD_LIBRARY_PATH="$PWD/native" frog run site.flet -- https://example.com    # out/site.bmp
```

It runs in a process of its own and has nothing of the program's but what `allow` gives its site:

```froglet
site.allow("https://docs.example.com", ["open"], ["theme"]);
site.open("https://docs.example.com/start");          // there: await lilyframe.app.open("Ball"): PageEvent.Call, then `answer`
site.setText("theme", "dark");                        // there: lilyframe.values.theme
site.call("highlight", "[12]");                       // what the site gives to lilyframe.provide
String title = site.run("document.title", "https://docs.example.com");    // a script, for that site alone
if (site.canGoBack) { site.go(Go.Back); }
site.disallow("https://docs.example.com");            // all is taken back
```

Any script the site loads speaks for it: give it small functions, check what they are given, and refuse by `fail` (the site hears
only `open failed`: a reason meant for it is an answer). A value it writes is as true as it wants: what counts stays in the program
([`example/bound_site.flet`](example/bound_site.flet), run as `site.flet` is, with the address of [`../site`](../site)). What the
program says goes to the page whose address was in the last list of `events`: a list ends where the user went to another page, so
call it at each turn.

## In your project

`project.pad` names the package and the library of your platform, which must be inside the project:

```
native lilyframe_embed { osx-arm64 = "native/liblilyframe_embed.dylib" }
dependencies { lilyframe.embed { path = "…/bindings/froglet/package" } }
```

The package calls native code, so frog asks for your yes: `frog install --allow-capability ffi`. The program also needs the
folder of the library in `LIBRARY_PATH` (to link) and `DYLD_LIBRARY_PATH` (to run). A program calls its own `main();`.

## In a game of FrogEngine

`frogengine/page_texture.flet` puts a page on an OpenGL texture through the engine's own `texture_create_from_pixels`; no
pixel passes through Froglet. The engine has no function that rewrites a texture's pixels: each new picture is a new
texture.

## A page of HTML whose logic is Froglet

```html
<script type="application/froglet" src="logic.flet"></script>
```

`frog build --lib logic.flet -o .lily/froglet` builds it, in the page's folder ([`page/`](page)); the application grants
`LFE_GRANT_NATIVE_LOGIC`. It is **native code with the application's own powers**: grant it to pages you ship, never to a page
you did not write. `send(channel, payload)` in the page is the application's message `{"channel": …, "payload": …}`, and the
same shape posted reaches its `onMessage`; any other JSON arrives on the channel `message`. A `.fletx` page needs none of this.

## Limits

- Froglet hands no function to C yet. So `wake` cannot be given: call `update` each turn, without news it costs microseconds.
  And what a page calls comes as an event, answered by `answer`: an `extern "app" fun` that returns a value wants it at once, so
  such a page (the bag of `hud.fletx` asks `price`) throws in a Froglet program. A function without a result works, and so does
  every call of an HTML page.
- A page's Froglet library runs in one view at a time in a process, and its page has no JavaScript.
- `package/lilyframe_embed_raw.flet` was first generated from the header (`package/bind.rules`), and is kept in step by hand.
- `check.sh` was run on 2026-12-24 with frog 0.1.0-selfhost on macOS (Apple silicon), with a library that shows pages of the web
  and with one that does not. Its sites are on the machine itself: no page of the internet was opened. The picture of
  `bound_site.flet` was looked at. Not run on Linux or Windows, where the check leaves pages of the web out. `frogengine/` was not
  run.
