# LilyFrame in Froglet

Two things, apart from each other:

- **A page in a Froglet program**: the package `lilyframe.embed` (`package/`), over the C interface of
  [lilyframe_embed.h](../../native/lilyframe-embed/include/lilyframe_embed.h).
- **A page whose own logic is Froglet** (`page/`), shown by any application of any language that gives the view
  `LFE_GRANT_NATIVE_LOGIC`.

```froglet
import lilyframe.embed.{View, Picture, PageEvent};

using var view = View(480, 400, 2.0) {
    view.loadFolder("/absolute/folder/of/the/page");
    Picture picture = Picture();
    // Each turn of the application:
    view.click(100.0, 130.0);
    view.update();
    for (said in view.events()) { /* PageEvent.Message(json) => … */ }
    if (view.pixels(picture)) { /* a new picture: picture.pixels[y * picture.width + x] */ }
}
```

`./check.sh` builds the library's copy, the logic of the page and the example, runs it as a native program without a
window, and reads what it prints. `FROG=<path>` names the frog to use.

## In your project

`project.pad` names the package and the library of your platform, which must be inside the project:

```
native lilyframe_embed { osx-arm64 = "native/liblilyframe_embed.dylib" }
dependencies { lilyframe.embed { path = "…/bindings/froglet/package" } }
```

The package calls native code, so frog asks for your yes: `frog install --allow-capability ffi`. With frog 0.1.2, a
native program also needs the folder of the library in `LIBRARY_PATH` (to link) and `DYLD_LIBRARY_PATH` (to run).

## In a game of FrogEngine

`frogengine/page_texture.flet` puts a page on an OpenGL texture through the engine's own `texture_create_from_pixels`; no
pixel passes through Froglet. The engine has no function that rewrites a texture's pixels: each new picture is a new
texture.

## A page whose logic is Froglet

```html
<script type="application/froglet" src="logic.flet"></script>
```

`frog build --lib logic.flet -o .lily/froglet` builds it, in the page's folder. It is **native code with the
application's own powers**: grant it to pages you ship, never to a page you did not write. `send(channel, payload)` in the
page is the application's message `{"channel": …, "payload": …}`, and the same shape posted reaches its `onMessage`; any
other JSON arrives on the channel `message`.

## Limits

- `wake` cannot be given: Froglet hands no function to C. Call `update` each turn; without news it costs microseconds.
- A page's Froglet library runs in one view at a time in a process, and its page has no JavaScript.
- `package/lilyframe_embed_raw.flet` is generated from the header: `frog bind --out .` in a folder with `bind.rules`.
- Run with frog 0.1.2 on macOS (Apple silicon). Not run on Linux or Windows.
