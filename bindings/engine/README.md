# A page over your own engine's scene

A health bar and a bag, written in Froglet (`.fletx`) and MOSS (`.moss`), over a 3D scene of the engine's: a gem whose size and
colour are the player's health. The health and the bag are plain C data of the program's ([`game.h`](game.h)). A click on a slot
of the page uses the item, the health changes, and the scene and the page both follow. A click beside the page drags the gem.

Two programs show the two ways of running a page and of taking its picture:

| | [`gl.c`](gl.c): C11, SDL3, OpenGL 3.3 core | [`metal.mm`](metal.mm): Objective-C++, AppKit, Metal |
| --- | --- | --- |
| The page runs | in the frame, inside `lfe_view_update` | on the library's thread (`LFE_VIEW_THREADED`) |
| Its picture | what changed is written in the engine's texture: `lfe_view_fill` | is a Metal texture, without a copy: `lfe_view_acquire` |
| Its input | [`sdl_page.h`](sdl_page.h) | [`appkit_page.h`](appkit_page.h) |

## The shortest listing

```c
#include "lilyframe_load.h"

static lfe_view hud;
static lfe_target target = {.size = sizeof target, .kind = LFE_TARGET_OPENGL}; /* .gl: your GetProcAddress; NULL on a Mac */
static uint64_t picture; /* the one the texture holds */

/* The page's `extern "app" fun use(item: String);`: arguments is ["Potion"], a JSON array. */
static void use(void *game, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    game_use_item(game, arguments);
}

/* And its `extern "app" fun price(item: String): Int;`, which it asks for as it draws: the answer is JSON too. */
static void price(void *game, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    char coins[16];
    snprintf(coins, sizeof coins, "%d", game_price_of(game, arguments));
    LFE(reply_json(reply, coins, (uint32_t)strlen(coins)));
}

/* page: "/.../ui/hud.fletx", an absolute path. Its .moss styles come with it; a "menu.html" opens too. */
int hud_open(const char *program_folder, const char *page, GLuint texture, float scale, struct game *game) {
    char why[4096];
    if (!lfe_load(NULL, program_folder, why, sizeof why)) return puts(why), 0;
    lfe_view_options options = {.size = sizeof options, .flags = LFE_VIEW_TRANSPARENT, .width = 292, .height = 300, .scale = scale};
    target.texture = texture;
    return LFE(view_create(LFE_ABI_VERSION, &options, &hud)) && LFE(view_open(hud, page))
        && LFE(view_define(hud, "use", use, game)) && LFE(view_define(hud, "price", price, game));
}

/* When the game changes: the `store` of the page. */
void hud_show(int health, const char *items) {
    LFE(view_set_int(hud, "health", health));
    LFE(view_set(hud, "items", items, (uint32_t)strlen(items))); /* [{"name": "Potion", "count": 3, "rank": "common"}] */
}

/* Once a frame, before the drawing. `use` is called from inside lfe_view_update. */
void hud_frame(void) {
    LFE(view_update(hud, NULL));
    lfe_frame frame = {.size = sizeof frame, .since = picture};
    if (lfe.view_fill(hud, &target, &frame) == LFE_BUFFER_TOO_SMALL) {
        target.width = frame.width;
        target.height = frame.height;
        glBindTexture(GL_TEXTURE_2D, (GLuint)target.texture);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, (GLsizei)frame.width, (GLsizei)frame.height, 0, GL_BGRA, GL_UNSIGNED_BYTE, NULL);
        frame.since = 0;
        lfe.view_fill(hud, &target, &frame);
    }
    if (frame.number) picture = frame.number;
}

void hud_close(void) { LFE(view_destroy(hud)); } /* from the thread of hud_frame */
```

The page is [`../examples/hud.fletx`](../examples/hud.fletx) and [`hud.moss`](../examples/hud.moss), 54 lines and 78.

## What to copy

- [`lilyframe_load.h`](lilyframe_load.h) finds the library while the program runs, and gives its functions as `lfe.view_update`,
  `lfe.view_fill`... `LFE(view_update(hud, NULL))` is the same call, which tells why it failed. An engine that links the library
  calls `lfe_view_update`... and needs none of it.
- [`sdl_page.h`](sdl_page.h) or [`appkit_page.h`](appkit_page.h): the mouse, the keys, the text, the input method, the cursor and
  the clipboard of a page that covers a part of the window. `sdl_page_event(&hud, &event)` says whether the event was the page's.

`scene.h` and the drawing stand for your engine's.

## The loop

1. The window's events. A press where `lfe_view_alpha_at` is not 0 is the page's, and the pointer stays the page's until the
   button is let go. Any other press is the scene's. The keyboard goes where the last press went.
2. A new size or density: `lfe_view_resize`. The last picture is given, at its own size, until the new one is there.
3. `lfe_view_update`: the page's turn, on the thread that draws; it calls your functions. (A threaded view has no such call: it
   calls your functions on its own thread, and `metal.mm` hands `use` to the main one.)
4. `lfe_view_poll` until it says `LFE_NOTHING`: cursor, caret, clipboard, mistakes.
5. The page's picture. OpenGL: `lfe_view_fill`, before the drawing that reads the texture. Metal: `lfe_view_acquire`.
6. The scene.
7. The page, one quad, no depth test, blending `ONE, ONE_MINUS_SRC_ALPHA`: its colours are premultiplied.
8. The frame is shown. Metal: `lfe_view_release` in the command buffer's completed handler, not before.

The blending is on stored sRGB values: a texture and a target without the sRGB flag. An engine that draws in linear light
puts the page over its finished picture, after its tone mapping.

**Edit and see.** `LFE_VIEW_WATCH`, which both programs give, loads the page again when `hud.fletx` or `hud.moss` is saved, with
the game's values and the styles it gave (`lfe_view_style`). A mistake is told on the standard error, with its file, line and
column, and the page stays.

**What ships**: the folder that `frog embed --release ui` makes of the pages, the library `lilyframe_embed`, and
`lilyframe_jsbridge` beside it for pages that have JavaScript. No compiler, and no `LFE_VIEW_WATCH`.

## Run

`bash check.sh` builds both programs in `build/`, checks them without a window and answers 0 or 1. Then `build/gl` and
`build/metal` open the window: click a slot, drag the gem, save `../examples/hud.moss`. The page needs Froglet's compiler,
`frog` on the `PATH` or `$LILYFRAME_FROG`. The library is looked for at `--library <file>`, in `$LILYFRAME_EMBED`, beside the
program, in `bindings/lib`. The commands for other systems are at the top of each file.

The check compares every pixel of a frame with page + scene * (1 - alpha), at scales 1 and 2. It uses items by clicks, and looks
at the game, at the page's values and at the bar's colour. It starts a drag on each side and through the page, saves a style,
then opens `menu.html` in the same view for the keys, the text, a composition, the wheel and a new size. It ends with a folder
that does not exist and a view that is gone. OpenGL has no error; Metal runs with its validation.

## Run where

`check.sh` passed on 2026-12-23 on an M1 Pro, macOS 27, clang 21, SDL 3.4, with Froglet's compiler written in Froglet; the
pictures it leaves were looked at, and the listing above was compiled and run. Not run, on any system: the windows themselves, so
a real mouse, trackpad, keyboard and input method, the display link, the clipboard, the cursors on the screen, and a change of
theme. In `metal.mm` the check gives text to AppKit's `insertText:` and presses only Backspace: a letter's key was not tried. Not
compiled: Windows and Linux, for which `gl.c` was only written with care (MSVC needs 17.9, for `__typeof__`). A page built with
`--release` was not tried.

## Limits

- `metal.mm` needs macOS 14, for its display link. `appkit_page.h` does not swap the two keys an ISO Mac keyboard has the other
  way round, `Backquote` and `IntlBackslash`.
- SDL does not tell a trackpad from a wheel: on a Mac `sdl_page.h` takes a part of a notch for a trackpad's pixels.
- C reads no JSON: `game.h` compares the arguments of a call with the ones it knows. An engine with a JSON library uses it.
