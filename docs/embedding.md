# LilyFrame in any application: `lilyframe-embed`

One native library shows a LilyFrame page inside an application written in any language, over any toolkit or engine. The
application gets a finished picture and shows it where it likes; it passes on the mouse, the keys, the text and the size.

- The interface: [`lilyframe_embed.h`](../native/lilyframe-embed/include/lilyframe_embed.h), C functions and plain structures.
  It is the reference: every rule is written there once.
- The library: [`native/lilyframe-embed`](../native/lilyframe-embed), Rust, over the engine's own host crate. No .NET, no
  window, no graphics interface needed.
- The adapters: [`bindings/`](../bindings), one folder each, with a README and examples, all over the pages of
  [`bindings/examples`](../bindings/examples).

`bash bindings/build.sh` builds the library and puts it in `bindings/lib/`.

## A page bound to a program

A page is written in Froglet with a MOSS style, or in HTML, CSS and JavaScript. Both open with the same call and are bound the
same way:

| | In a Froglet page | In an HTML page | In the program (Python; C) |
|---|---|---|---|
| A value the program gives and reads | `store { health: Int = 100 }` | `lilyframe.values.health`, `data-value="health"` | `page.set("health", 73)`, `page.get("health")`; `lfe_view_set_int`, `lfe_view_get` |
| The page changed it | `setHealth(80)` | `lilyframe.values.health = 80` | `page.on_change("health", f)`; `LFE_EVENT_VALUE` |
| The program calls the page | `export fun heal(amount: Int): Int` | `lilyframe.provide({ heal })` | `page.call("heal", 10)`; `lfe_view_call`, `lfe_view_result` |
| The page calls the program | `extern "app" fun use(item: String);` | `lilyframe.app.use(item)`, `data-call="use"` | `page.define("use", f)`; `lfe_view_define` |
| A colour, a size | `tokens { color.accent: #e5484d }` | `:root { --accent: #2f6fde }` | `page.set_style("color.accent", "#2f9e44")`; `lfe_view_style` |

**How a click reaches a library.** The page never sees the library; the program stands between them:

```text
the window gives the click to the program ─ page.pointer(DOWN, x, y)
  the page finds what is under it        ─ onClick={fun(e: Event): Void { use(item.name); }}
    `use` is the program's               ─ page.define("use", lambda item: inventory.use(item))
      the program calls its library      ─ inventory.use("Sword")
        and gives the page what changed  ─ page.set("items", inventory.items)
```

The function of the program's can answer: `extern "app" fun price(item: String): Int;`. (An HTML page that writes
`await lilyframe.app.price(item)` lets it answer later.) In a toolkit or an engine the adapter gives the clicks itself. A mistake
is said where it is: `page.set("helth", 1)` is "the page has no value helth: health?", and a wrong type is refused before
anything runs.

**Froglet without a page.** `lilyframe.Script.open("rules.flet")` loads a module as a program would load a Lua script: its
functions are called, its `store` values read and set, and it calls the program's functions. No picture, no view.

**By the names it has.** `frog embed --types python,csharp,cpp,rust hud.fletx` writes the page as a type of the language's: `page.set("health",
73)` becomes `page.health = 73`, an enum of the page's an enum of the program's, and a wrong name or a wrong type an error of your
compiler's. [`bindings/typed`](../bindings/typed) is one program in the four languages. A page in HTML says no types, and has none of this.

**Edit and see.** With `watch=True` (`LFE_VIEW_WATCH`), a `.fletx`, a `.moss`, a `.flet` or an HTML page that is saved is there
again in the running program, the values of its `store` and the styles the program gave kept (the state of its components and the
scroll are not). A build that fails leaves the page there and says why, with the file, the line and the column.
A call that never ends is ended after 100,000,000 turns of its loops (6 to 13 s here), one that would hold more than 512 MB at once,
with the file and the line; the next call is answered. (`$FLETVM_STEPS` and `$FLETVM_MEMORY` set other bounds, 0 none. Pages built
with `--release` are native code and have none.)

**What ships.** `frog embed --release ui` builds the pages of a folder ahead. The shipped program holds that folder,
`lilyframe_embed`, and `lilyframe_jsbridge` when a page has JavaScript: no compiler. A program without Froglet needs none of this.

## Languages, toolkits and engines

| Language or engine | State | How | Limits |
|---|---|---|---|
| C, C++ | Run on macOS | the header, and [`lilyframe.hpp`](../bindings/c) for a bound page; [below](#in-your-own-engine) | |
| An engine of one's own | Run on macOS, in Metal and in OpenGL | [`bindings/engine`](../bindings/engine): a page over a 3D scene | D3D and Vulkan: pixels, not tried |
| Python | Run on macOS | [`bindings/python`](../bindings/python), and a tkinter widget | |
| Rust | Run on macOS | [`bindings/rust`](../bindings/rust): a safe crate, no dependency | |
| C# | Run on macOS | [`bindings/csharp`](../bindings/csharp): two source files, .NET Standard 2.0 and later | |
| Avalonia 11.2 | Run on macOS | [`bindings/avalonia`](../bindings/avalonia): a control, bound to a view model | The whole control is drawn again at each picture |
| Godot 4.8 | Run on macOS, .NET edition | [`bindings/godot`](../bindings/godot): a node, for C# and GDScript | Not the edition without .NET; no exported game tried |
| Unity 2021.3 and later | **Not run in Unity**: compiled against a player's assemblies, its logic run on stand-ins | [`bindings/unity`](../bindings/unity): a package, for a Canvas or a mesh | |
| Unreal Engine 5.3 and later | **Not run in Unreal**, nor compiled by it: its logic run on stand-in headers | [`bindings/unreal`](../bindings/unreal): a plugin, for the viewport, UMG and a screen in the world | |
| Java | Run on macOS | [`bindings/java`](../bindings/java), and a Swing component | |
| Node, Deno | Run on macOS | [`bindings/node`](../bindings/node) | Node's own FFI is still an option to turn on |
| Swift | Run on macOS | [`bindings/swift`](../bindings/swift): SwiftUI and AppKit | |
| Froglet | Run on macOS | [`bindings/froglet`](../bindings/froglet): the package `lilyframe.embed` | No callback: the program calls `update` |

**Windows and Linux: nothing was compiled nor run there yet**, the library included. `bash bindings/run.sh` lists the examples and
starts one. In each folder, "What was run" and "Limits" say the rest.

## What the library does

| | |
|---|---|
| Pictures | Pixels in memory (BGRA or RGBA, premultiplied), always, with the rectangles that changed. macOS: an `IOSurface` or a Metal texture of the engine's own device, without a copy. The engine's own OpenGL, Metal or D3D11 texture, filled. `lfe_machine_info` says which this machine has. |
| Page | A folder, a file, or HTML given as text. Navigation inside the folder. CSS pixels at any scale from 0.25 to 8. Light and dark. |
| Input | Pointer, wheel and trackpad, keys, typed text, an input method's text being composed. The page tells its cursor, its caret's place, what was copied, which address the user asked to open. |
| Messages | JSON both ways: `lilyframe.postMessage` and `lilyframe.onmessage` in the page, `LFE_EVENT_MESSAGE` and `lfe_view_post` in the application. |
| Threads | The application runs the page (`lfe_view_update`), or a thread of the library's does (`LFE_VIEW_THREADED`). |
| Scripts | JavaScript, with `liblilyframe_jsbridge` beside the library. Without it a page is shown, its scripts do not run. A page's logic may be Froglet instead ([below](#a-page-whose-logic-is-froglet)). |

### What a page may do

A page is not trusted. It reads its own folder and nothing above it; no link in the folder leads out. The network, writing
the clipboard, and storage kept on disk are each closed until the application grants them. The library never reads the
system's clipboard: the application gives the text when the user asks to paste. A script that never returns is stopped
after 1.5 s; a page that floods its application with messages or console lines loses the oldest. A fault inside the library
ends that view alone (`LFE_EVENT_DEAD`).

## In your own engine

Nothing is assumed of the engine. The calls, in order:

1. `lfe_abi_version`: the library is the header's.
2. `lfe_view_create`: a size in CSS pixels, a scale, `LFE_VIEW_TRANSPARENT` for a page over a scene.
3. `lfe_view_load_folder` (or `_file`, `_html`).
4. `lfe_view_pointer`, `_wheel`, `_key`, `_text`: the input, when it is the page's. `lfe_view_alpha_at` says whether the page
   has something under the pointer: where it answers 0, the click is the scene's.
5. `lfe_view_update`: the page's turn, once a frame, always from the same thread. It costs microseconds when nothing changed.
6. `lfe_view_poll`, until `LFE_NOTHING`: the messages, the cursor, the text copied.
7. `lfe_view_post`: a message for the page.
8. The picture, one of three ways (next table).
9. Draw a rectangle with it: result = page + scene × (1 − page's alpha), on the stored values.
10. `lfe_view_resize` when the size or the scale changes, `lfe_view_destroy` at the end.

| The picture | Call | Who waits for what |
|---|---|---|
| In the engine's memory: any engine, any graphics interface | `lfe_view_copy_pixels`, then upload `frame.dirty` | Nobody: the memory is the engine's. A mapped upload buffer of D3D12 or Vulkan is such memory. |
| In a texture the engine made: OpenGL, D3D11, Metal | `lfe_view_fill` | OpenGL, D3D11: the writes are commands of the engine's context; what is drawn after sees them. Metal: the engine makes sure no command buffer still reads the texture (one texture for each frame in flight). |
| Shared, without a copy: macOS | `lfe_view_acquire`, then `lfe_view_release` | Nobody: the picture is whole when it is given and does not change until its release. Release it once the graphics card has finished reading (the command buffer's completion handler). |

Pixels work everywhere; start there. A texture of 8 bits a channel **without** the sRGB flag gives the colours of a browser.

The complete program below runs as it is, without a window; the tests compile and run it from this page.

```c
/* own_engine.c <site> [picture.ppm]: a page over a scene, in an engine that draws in its own memory. No window, no
 * graphics interface: `scene`, `input`, `blend` and `show` are the engine's. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "lilyframe_embed.h"

enum { WIDTH = 480, HEIGHT = 400, FRAMES = 120 };
static uint8_t screen[HEIGHT][WIDTH][4], page[HEIGHT][WIDTH][4]; /* B, G, R, A */

static void must(uint32_t status) {
    char why[512];
    if (status == LFE_OK || status == LFE_NOTHING) return;
    lfe_last_error(why, sizeof why, NULL);
    fprintf(stderr, "lilyframe: %s\n", why);
    exit(1);
}

/* The engine's own picture: something that moves. */
static void scene(int frame) {
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++) {
            uint8_t *p = screen[y][x];
            p[0] = (uint8_t)(x + frame), p[1] = (uint8_t)(y / 2), p[2] = 40, p[3] = 255;
        }
}

/* The engine's input. The pointer is the page's where the page has something, the scene's elsewhere. */
static void input(lfe_view view, int frame) {
    float x = 100, y = 130;
    uint32_t alpha = 0;
    if (frame != 60) return;
    must(lfe_view_alpha_at(view, x, y, &alpha));
    if (alpha == 0) { must(lfe_view_pointer(view, LFE_POINTER_LEAVE, x, y, 0, 0)); return; }
    must(lfe_view_pointer(view, LFE_POINTER_MOVE, x, y, LFE_BUTTON_LEFT, 0));
    must(lfe_view_pointer(view, LFE_POINTER_DOWN, x, y, LFE_BUTTON_LEFT, 0));
    must(lfe_view_pointer(view, LFE_POINTER_UP, x, y, LFE_BUTTON_LEFT, 0));
}

/* The page over the scene: its colours are multiplied by its alpha already. */
static void blend(void) {
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++)
            for (int c = 0; c < 3; c++)
                screen[y][x][c] = (uint8_t)(page[y][x][c] + screen[y][x][c] * (255 - page[y][x][3]) / 255);
}

static void show(const char *path) {
    FILE *file = fopen(path, "wb");
    if (!file) return;
    fprintf(file, "P6 %d %d 255\n", WIDTH, HEIGHT);
    for (int i = 0; i < WIDTH * HEIGHT; i++) {
        const uint8_t *p = &screen[0][0][0] + i * 4;
        fputc(p[2], file), fputc(p[1], file), fputc(p[0], file);
    }
    fclose(file);
}

int main(int argc, char **argv) {
    if (argc < 2 || lfe_abi_version() != LFE_ABI_VERSION) return 2;       /* 1. the library is the header's */

    lfe_view_options options = { .size = sizeof options };                        /* 2. a view, transparent */
    options.flags = LFE_VIEW_TRANSPARENT;
    options.width = WIDTH, options.height = HEIGHT, options.scale = 1;
    options.format = LFE_FORMAT_BGRA;
    lfe_view view;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &view));
    must(lfe_view_load_folder(view, argv[1], "index.html"));              /* 3. its page: this folder and nothing above */
    must(lfe_view_focus(view, 1));

    lfe_frame picture = { .size = sizeof picture };
    for (int frame = 0; frame < FRAMES; frame++) {
        scene(frame);
        input(view, frame);                                               /* 4. the mouse, the keys, the text */
        must(lfe_view_update(view, NULL));                                /* 5. the page's turn, on this thread */

        lfe_event event = { .size = sizeof event };                               /* 6. what the page says */
        char text[4096];
        uint32_t status;
        while ((status = lfe_view_poll(view, &event, text, sizeof text)) == LFE_OK) {
            if (event.kind == LFE_EVENT_MESSAGE) printf("message: %s\n", text);
            if (event.kind == LFE_EVENT_CURSOR) printf("cursor: %s\n", text);
            if (event.kind == LFE_EVENT_LOAD_FAILED) printf("not loaded: %s\n", text);
        }
        must(status);
        if (frame == 30) must(lfe_view_post(view, "{\"host\":\"my engine\"}", 20)); /* 7. what the engine says */

        picture.since = picture.number;                                   /* 8. its picture: only what changed is written */
        status = lfe_view_copy_pixels(view, &picture, page[0][0], sizeof page);
        must(status);
        if (status == LFE_OK)
            for (uint32_t i = 0; i < picture.dirty_count; i++) {
                lfe_rect r = picture.dirty[i];                            /* (glTexSubImage2D, UpdateSubresource... of r) */
                printf("frame %d: %ux%u at %u,%u\n", frame, r.width, r.height, r.x, r.y);
            }
        blend();                                                          /* 9. the page over the scene */
    }
    show(argc > 2 ? argv[2] : "own_engine.ppm");
    must(lfe_view_destroy(view));                                         /* 10. on the thread that updated it */
    return 0;
}
```

```bash
cc -std=c11 -I native/lilyframe-embed/include own_engine.c -L bindings/lib -llilyframe_embed -Wl,-rpath,"$PWD/bindings/lib" -o own_engine
```

[`bindings/engine`](../bindings/engine) has the same loop with a window, a 3D scene and a graphics interface.

### Threads and frames

- A page that the application runs lives on the thread of its first `lfe_view_update`: another thread gets
  `LFE_WRONG_THREAD`. Every other function takes any thread and returns at once.
- A game whose frame must never wait takes `LFE_VIEW_THREADED`: the page runs at its own pace, and the last whole picture is
  given.
- `wake` tells that something is there. Set a flag or post to your loop from it, nothing more: an update, a wait or a destroy
  from inside it is `LFE_BUSY`.
- `lfe_view_wait` is for tests and captures, not for a loop.

### A page whose logic is Froglet

```html
<script type="application/froglet" src="logic.flet"></script>
```

`frog build --lib logic.flet -o .lily/froglet`, in the page's folder, builds the native library the page runs. It needs no
JavaScript and no Froglet on the user's machine. Any application shows such a page once it gives the view
`LFE_GRANT_NATIVE_LOGIC`; without the grant the page is shown and its logic does not run (a console event says so). It is
**native code with the application's own powers**: for pages the application ships, never for a page it did not write. What
the page sends is `{"channel": …, "payload": …}`, and the same shape posted reaches its `onMessage`. One view at a time in a
process runs a given page's library. [`bindings/froglet/page`](../bindings/froglet/page) is one.

**Why the library itself is not in Froglet.** It was tried, with frog 0.1.2 (Apple silicon, 2026-12-23). A Froglet library
is called from C at 6 ns a call and needs no .NET, but:

- it cannot have this interface: a Froglet library takes no structure by pointer, no function pointer, and wants its
  runtime as each function's first argument: a layer of C or Rust stays in front;
- one runtime a library, one call at a time: four threads calling at once crashed three times out of three, so every
  function would wait for the page's turn, where the header promises that it returns at once;
- pixels: blending 1600 × 1200 takes 8.8 ms against 1.33 ms in C (6.6 times as long); no raw memory is written, so a
  picture is copied once more.

What could be Froglet is the part that decides (checks of options, the queue of events, the names of keys): it was built
and it works, at the price of a lock, 645 KB of runtime source in the repository and a second language to debug. The core
stays in Rust, as the engine it drives.

## Tests and measures

`cargo test --release` in `native/lilyframe-embed` runs the tests of the drawing and of the glyphs, then two C programs:
`tests/interface.c`, which uses the interface and misuses it, and the listing above. On 2026-12-23, on the Mac named below: 96
tests, and 869 checks of the C interface with the release library, none failed.

The measures below are of 2026-12-23, on a Mac (Apple silicon, 16 GB, macOS 27) that other work kept partly busy (a load of 12 to
17). The memory is what the system counts as the process's own: what it wrote, compressed and swapped pages included.

### What a small interface costs, and the usual ways beside it

A health bar and a bag of two things, written once as a page of Froglet and MOSS and again the usual way of a few toolkits, at 300
by 260 and scale 2. `bash bindings/measures/run.sh` runs them one after the other; [`bindings/measures`](../bindings/measures) has
the sources. "A change" gives the health another value and ends with the finished picture in memory: the median of 300, in three
runs. The first run after a build is not kept.

| | Open | A change, all drawn again | Memory | Characters written |
|---|---|---|---|---|
| LilyFrame, Froglet and MOSS built ahead (what ships) | 46 to 52 ms | 0.52 to 0.55 ms | 12 MB | 2,003 |
| LilyFrame, HTML, CSS and JavaScript | 208 to 231 ms | 0.52 to 0.54 ms | 32 MB | 2,097 |
| SwiftUI | 79 to 84 ms | 1.30 to 1.36 ms | 15 MB | 1,576 |
| Avalonia 11.2.8 (.NET 10) | 389 to 553 ms | 0.38 to 0.59 ms | 62 to 63 MB | 3,387 |
| Swing (Java 25, its start included) | 338 to 439 ms | 0.66 to 0.91 ms | 73 to 74 MB | 3,237 |

LilyFrame draws again only what changed, and says where. The number and the bar alone, 544 by 64 pixels, take 0.12 ms with
Froglet built ahead, 0.15 to 0.24 ms with JavaScript, and 0.41 to 0.44 ms in development, where Froglet's bytecode is interpreted
and the whole page function runs again (taken on 2026-12-24 at a load of 47; 3.6 to 3.9 ms in the same minutes with the library of the day before,
which let Froglet's collector look at every value after each call: it now waits until enough of them may be cycles). A turn when nothing changes takes less than a microsecond.

What these figures do not say:

- All of it is drawn by the processor, in memory. In a real window SwiftUI and Avalonia draw with the graphics card, and Avalonia
  and Swing too draw only what changed: their own applications would not pay the times above.
- Froglet is not shorter to write here than HTML, and SwiftUI is a quarter shorter than both. The characters leave out comments,
  spaces and line breaks; types and the text's names are in them.
- The memory of LilyFrame and of SwiftUI was taken again that evening, side by side, four runs each: 12.2 to 12.4 MB and 14.6 to
  14.7. The times are the earlier ones: the Mac was busier then (a load of 25 to 40), and both were slower.
- LilyFrame held 25 MB that morning. Three things were in it for nothing: all of the system's font (`SFNS.ttf`, 7.9 MB), read for
  a few kilobytes; a copy of that font's kerning tables, 2.4 MB, now read from the file; and a second copy of the picture, 1.2 MB
  here and 33 MB for a screen of 3840 by 2160. A page the application runs now draws in the picture it gives. One with
  `LFE_VIEW_THREADED`, in `LFE_FORMAT_RGBA`, or read on another thread than the one that updates it, still draws apart. The first
  program to draw a weight of the system's font reads the file whole, once: what it makes of it is kept on the disk.
- JavaScript costs about 20 MB: a page in HTML with scripts takes twice SwiftUI's memory.
- One interface, one Mac. Unity, Godot and Unreal are not installed here: nothing is claimed of their own interfaces.

### A Mac application can take less memory still

Most of what a page holds at rest is not in use: macOS keeps memory in blocks for each processor core, with holes between them. Two
settings, read by the system before the program starts, change that. They hold for the whole application, so only the application
can choose them; a library cannot. In its `Info.plist`:

```xml
<key>LSEnvironment</key>
<dict>
    <key>MallocMaxMagazines</key><string>1</string>
    <key>MallocSpaceEfficient</key><string>1</string>
</dict>
```

| At rest, 300 by 260, scale 1: memory written | As usual | With the two settings | In use |
|---|---|---|---|
| The health bar and bag, in Froglet, built ahead | 9.2 MB | 6.8 MB | 2.7 MB |
| In HTML, without scripts | 7.9 MB | 5.6 MB | 2.1 MB |
| In HTML, with scripts | 28.4 MB | 12.7 MB | 9.0 MB |

macOS 27.0, 23 December 2026, three runs each, 0.2 MB apart at most; "in use" is what the program had asked of `malloc` and not given
back. A change took as long either way: 0.16 ms in Froglet (five runs each), 0.19 to 0.25 ms in HTML (three runs each). What to know:

- "Written" is the pages dirty and swapped, by `vmmap -summary`. The usual figure, the process footprint, reads too low with these
  settings (5.1 MB for the page with scripts, which has 9.0 MB in use): do not compare it.
- `LSEnvironment` is read when the application is opened as one (Finder, `open`): it was tried so, with a small application. Started
  from a terminal, a program takes the settings from its environment instead.
- Apple does not document them (`man malloc` has neither): they are in the sources it publishes of its `malloc`, and a later macOS may
  ignore them. The page then takes its usual memory, nothing else.
- One block of memory serves all processor cores: an application whose threads all ask for memory at once may be slower. Measure it.
- SwiftUI gains as well: 14.8 to 12.6 MB for the interface of the table above, by its footprint.
- macOS only. Not tried on another version of it.

An allocator of the library's own was written and measured, and is not kept: 1.1 MB less at rest, for 1,000 lines of unsafe code in the
programs of others. The rest belongs to the system: a program that only draws a few letters with CoreText holds 4.8 MB.

### Small devices

A page needs no graphics card: the picture is drawn by the processor, behind one Rust module (`paint`). The figures are the Mac's
above; no board was tried, and no build for one exists.

| To ship | Size | Compressed (gzip) |
|---|---|---|
| `lilyframe_embed`, symbols removed | 14.0 MB | 6.5 MB |
| `lilyframe_jsbridge`, for pages with JavaScript | 4.8 MB | 1.9 MB |
| The Froglet page of the table above, built ahead | 0.65 MB | |

| At rest, 300 by 260, scale 1 (the process alone: 2.2 MB) | With scripts | Without (`LFE_VIEW_NO_SCRIPTS`) |
|---|---|---|
| A coloured box | 27 MB | 6.3 MB |
| A line of text | 28 MB | 8 MB |
| The health bar and bag, in HTML | 29 MB | 8.1 MB |
| The same in Froglet, built ahead | 9.5 MB | |

The JavaScript engine is about 20 MB of it. A build for such a device would also leave out the HTML and CSS compiler, the inspector
and WebGL: today `lilyframe_host` depends on `lilyframe_compiler`, so a page compiled beforehand cannot be opened alone. That
needs, in the host: a feature that takes the compiler out, and an entry that opens a compiled page.
