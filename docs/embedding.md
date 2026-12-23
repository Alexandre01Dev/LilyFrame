# LilyFrame in any application: `lilyframe-embed`

One native library shows a LilyFrame page inside an application written in any language, over any toolkit or engine. The
application gets a finished picture and shows it where it likes; it passes on the mouse, the keys, the text and the size.

- The interface: [`lilyframe_embed.h`](../native/lilyframe-embed/include/lilyframe_embed.h), 31 C functions. It is the
  reference: every rule is written there once.
- The library: [`native/lilyframe-embed`](../native/lilyframe-embed), Rust, over the engine's own host crate. No .NET, no
  Froglet, no window, no graphics interface needed.
- The adapters: [`bindings/`](../bindings), one folder each, with a README and an example.

`bash bindings/build.sh` builds the library and puts it in `bindings/lib/`.

## Languages, toolkits and engines

| Language or engine | State | How | Limits |
|---|---|---|---|
| C, C++ | Run on macOS | the header; [below](#in-your-own-engine) | |
| Froglet | Run on macOS | [`bindings/froglet`](../bindings/froglet): the package `lilyframe.embed` | No callback: the program calls `update` |
| Python, Rust, C#, Avalonia, Unity, Godot, Unreal Engine 5, Java, Node, Swift | Being written | | |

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
`tests/interface.c`, which uses the interface and misuses it, and the listing above.
