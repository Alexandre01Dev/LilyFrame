/*
 * lilyframe_embed.h: a LilyFrame page inside any application (embed ABI 1).
 *
 * The library lays a page out, runs it and draws it. The application gets a finished picture (pixels in memory, or a
 * surface the graphics card shares where the system has one), shows it as a texture, and passes on the mouse, the keys,
 * the text and the size. Nothing here opens a window.
 *
 *     lfe_view view;
 *     lfe_view_options options = { sizeof options };
 *     options.width = 800; options.height = 600; options.scale = 2;
 *     lfe_view_create(LFE_ABI_VERSION, &options, &view);
 *     lfe_view_load_folder(view, "/path/to/site", "index.html");
 *     each turn of the application's own loop:
 *         while (lfe_view_poll(view, &event, text, sizeof text) == LFE_OK) ...
 *         if (lfe_view_copy_pixels(view, &frame, pixels, sizeof pixels) == LFE_OK) ... give frame.dirty to the texture
 *     lfe_view_destroy(view);
 *
 * Threads. Every page runs on one thread of the library's own, with the stack it needs. Every function may be called
 * from any thread, returns at once (lfe_view_wait aside) and never runs the application's code, `wake` aside. A game's
 * frame never waits for a page's: the last whole picture is given.
 *
 * Views are numbers, never given twice: a view destroyed, or a number made up, is LFE_INVALID_VIEW and nothing else.
 *
 * Coordinates are in CSS pixels from the page's top left corner (points on a Mac); pictures and their rectangles are in
 * the picture's own pixels: a page of 800 by 600 at scale 2 is a picture of 1600 by 1200.
 *
 * Statuses: LFE_OK is 0. lfe_last_error gives a sentence for the last call of this thread that failed.
 * Structures start with their size, set by the caller: a later version adds fields at their end and reads what is there.
 * Texts are UTF-8. No panic crosses this interface.
 *
 * A page is not trusted. It reads its own folder and nothing else of the disk; the network, the clipboard and the rest
 * are closed until the application grants them (lfe_view_options.grants).
 */
#ifndef LILYFRAME_EMBED_H
#define LILYFRAME_EMBED_H

#include <stdint.h>

#if defined(_WIN32) && !defined(LFE_STATIC)
#define LFE_API __declspec(dllimport)
#else
#define LFE_API
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define LFE_ABI_VERSION 1u

/* ---- Statuses ---- */

#define LFE_OK 0u
#define LFE_INVALID_ARGUMENT 1u   /* a null pointer, a size out of bounds, a number that is not one, text that is not UTF-8 */
#define LFE_BUFFER_TOO_SMALL 2u   /* the length needed is written; nothing is taken */
#define LFE_NOTHING 3u            /* no event to take, no picture newer than the one named */
#define LFE_TIMEOUT 4u            /* lfe_view_wait: the time given has passed */
#define LFE_INVALID_VIEW 5u       /* no view has this number (never made, or destroyed) */
#define LFE_UNSUPPORTED 6u        /* this machine or this build does not have it (lfe_machine_info says what it has) */
#define LFE_LOAD_FAILED 7u        /* the page could not be read or compiled */
#define LFE_PANIC 8u              /* a fault inside the library, stopped here: the view is dead, the others go on */
#define LFE_TOO_MANY 9u           /* too many views, or too much input waiting */
#define LFE_ABI_MISMATCH 10u      /* the library is of another ABI than the header */
#define LFE_ALREADY_SET 11u       /* lfe_init: called before, or a view exists already */

/* ---- The library ---- */

/* lfe_library_options.flags */
#define LFE_NO_GPU 1u             /* never load the graphics engine: pictures are drawn by the processor */

typedef struct lfe_library_options {
    uint32_t size;                /* offset 0: sizeof(lfe_library_options) */
    uint32_t flags;               /* offset 4: LFE_NO_GPU */
    const char *scripts_library;  /* offset 8: the JavaScript library (liblilyframe_jsbridge), an absolute path; NULL: looked
                                     for beside this library, then in $LILYFRAME_JSBRIDGE */
    const char *engine_library;   /* offset 16: the graphics engine (Engine.dylib, Engine.dll), an absolute path; NULL:
                                     beside this library, then in $LILYFRAME_ENGINE */
    const char *data_folder;      /* offset 24: where pages granted LFE_GRANT_STORAGE keep it, absolute; NULL: in memory */
    const void *reserved[4];      /* offset 32: NULL */
} lfe_library_options;            /* size 64 on 64-bit */

/* lfe_machine.surfaces and lfe_frame.surface_kind: one bit a kind. */
#define LFE_SURFACE_NONE 0u
#define LFE_SURFACE_IOSURFACE 1u      /* macOS, iOS: an IOSurfaceRef (Metal, OpenGL and Core Animation read it) */
#define LFE_SURFACE_D3D11_HANDLE 2u   /* Windows: a shared handle of a D3D11 texture */
#define LFE_SURFACE_DMABUF 4u         /* Linux: a dma-buf file descriptor */

/* What this library can do on this machine. */
typedef struct lfe_machine {
    uint32_t size;                /* offset 0 */
    uint32_t abi;                 /* offset 4: LFE_ABI_VERSION of the library */
    uint32_t surfaces;            /* offset 8: the kinds of shared surfaces it gives, LFE_SURFACE_* bits */
    uint32_t scripts;             /* offset 12: 1 when pages can run their scripts */
    uint32_t gpu;                 /* offset 16: 1 when the graphics engine draws, 0 when the processor does */
    uint32_t max_side;            /* offset 20: the longest side of a picture, in its pixels */
    uint32_t max_views;           /* offset 24 */
    uint32_t reserved0;
} lfe_machine;                    /* size 32 */

/* The ABI the library was built with: compare it with LFE_ABI_VERSION. */
LFE_API uint32_t lfe_abi_version(void);
/* The library's version, "0.1.0": a constant. */
LFE_API const char *lfe_version(void);
/* What a status means, in English: a constant, never NULL. */
LFE_API const char *lfe_status_text(uint32_t status);
/* The sentence of this thread's last failure. *length (may be NULL) is its length; it is cut to capacity - 1 bytes and
 * ends with a NUL. */
LFE_API uint32_t lfe_last_error(char *buffer, uint32_t capacity, uint32_t *length);
/* Optional, once, before the first view. options NULL: the defaults. */
LFE_API uint32_t lfe_init(uint32_t abi, const lfe_library_options *options);
LFE_API uint32_t lfe_machine_info(lfe_machine *out);

/* ---- A view ---- */

typedef uint64_t lfe_view;        /* 0 is no view */

/* lfe_view_options.flags */
#define LFE_VIEW_TRANSPARENT 1u   /* what the page does not paint stays transparent (else white, or the scheme's dark) */
#define LFE_VIEW_NO_SCRIPTS 2u    /* the page's scripts do not run */
#define LFE_VIEW_TOUCH 4u         /* the pointer is a finger (pointer: coarse) */

/* lfe_view_options.format */
#define LFE_FORMAT_BGRA 0u        /* bytes B, G, R, A */
#define LFE_FORMAT_RGBA 1u        /* bytes R, G, B, A */
/* Both are premultiplied by alpha, 8 bits a channel, sRGB, the top row first. */

/* lfe_view_options.renderer */
#define LFE_RENDERER_AUTO 0u
#define LFE_RENDERER_CPU 1u
#define LFE_RENDERER_GPU 2u       /* LFE_UNSUPPORTED where there is none */

/* lfe_view_options.grants: what the page may reach beyond its folder. Nothing by default. */
#define LFE_GRANT_NETWORK 1u          /* the web: pictures, fonts, styles, fetch, sockets */
#define LFE_GRANT_CLIPBOARD_WRITE 2u  /* a script writes the clipboard during the user's gesture (LFE_EVENT_CLIPBOARD) */
#define LFE_GRANT_STORAGE 4u          /* localStorage and the like kept in lfe_library_options.data_folder */

/* lfe_view_options.color_scheme */
#define LFE_SCHEME_LIGHT 0u
#define LFE_SCHEME_DARK 1u

/* Something is there to take (an event, a picture): called from the library's thread, at most once until the
 * application polls. Only tell the application's own loop here; calling the library back is allowed. */
typedef void (*lfe_wake)(void *context, lfe_view view);

typedef struct lfe_view_options {
    uint32_t size;                /* offset 0: sizeof(lfe_view_options) */
    uint32_t flags;               /* offset 4: LFE_VIEW_* */
    uint32_t width, height;       /* offset 8: CSS pixels, at least 1 */
    float scale;                  /* offset 16: the picture's pixels per CSS pixel, 0.25 to 8; 0: 1 */
    uint32_t format;              /* offset 20: LFE_FORMAT_* */
    uint32_t renderer;            /* offset 24: LFE_RENDERER_* */
    uint32_t grants;              /* offset 28: LFE_GRANT_* */
    uint32_t color_scheme;        /* offset 32: LFE_SCHEME_* */
    uint32_t max_fps;             /* offset 36: pictures a second at most while the page moves; 0: 60 */
    lfe_wake wake;                /* offset 40: may be NULL: the application polls */
    void *context;                /* offset 48: given to wake */
    const void *reserved[4];      /* offset 56: NULL */
} lfe_view_options;               /* size 88 on 64-bit */

/* A view without a page. abi: LFE_ABI_VERSION. */
LFE_API uint32_t lfe_view_create(uint32_t abi, const lfe_view_options *options, lfe_view *out);
/* The view, its page and its pictures end. A picture still held (lfe_view_acquire) stays readable until its release.
 * When it returns, wake is not running and will not be called again (called from wake itself: once wake returns). */
LFE_API uint32_t lfe_view_destroy(lfe_view view);

/* A page to show, in place of the one there. They return once the arguments are checked; the page is then read and
 * compiled on the library's thread: LFE_EVENT_LOADED or LFE_EVENT_LOAD_FAILED tells how it went. */
/* folder: the site, absolute: the page reads that folder and nothing above it. page: "index.html", "docs/a.html?x=1#y". */
LFE_API uint32_t lfe_view_load_folder(lfe_view view, const char *folder, const char *page);
/* An HTML file, absolute: its own folder is the site. */
LFE_API uint32_t lfe_view_load_file(lfe_view view, const char *path);
/* A page given as text. It has no folder: only what the text holds (data: addresses, inline styles and scripts). */
LFE_API uint32_t lfe_view_load_html(lfe_view view, const char *html, uint32_t length);

LFE_API uint32_t lfe_view_resize(lfe_view view, uint32_t width, uint32_t height, float scale);
/* The keyboard is the page's (1) or not (0): its caret blinks, its focus styles show. */
LFE_API uint32_t lfe_view_focus(lfe_view view, uint32_t focused);
/* Hidden (0), a page draws nothing and its animations wait. */
LFE_API uint32_t lfe_view_visible(lfe_view view, uint32_t visible);
LFE_API uint32_t lfe_view_color_scheme(lfe_view view, uint32_t scheme);

/* ---- Pictures ---- */

typedef struct lfe_rect {
    uint32_t x, y, width, height;
} lfe_rect;                       /* size 16 */

#define LFE_MAX_DIRTY 8

typedef struct lfe_frame {
    uint32_t size;                /* offset 0: sizeof(lfe_frame), set by the caller */
    uint32_t surface_kind;        /* offset 4: lfe_view_acquire: the kind wanted, LFE_SURFACE_NONE for pixels */
    uint64_t since;               /* offset 8: set by the caller: the number of the picture it has already, 0 for none */
    uint64_t number;              /* offset 16: written from here on: this picture's number, larger for a later one */
    uint32_t width, height;       /* offset 24: its pixels */
    uint32_t stride;              /* offset 32: bytes from a row to the next */
    uint32_t format;              /* offset 36: LFE_FORMAT_* */
    float scale;                  /* offset 40: its pixels per CSS pixel */
    uint32_t dirty_count;         /* offset 44: 1 to LFE_MAX_DIRTY */
    lfe_rect dirty[LFE_MAX_DIRTY]; /* offset 48: what changed since `since`; the whole picture when its size changed */
    const uint8_t *pixels;        /* offset 176: lfe_view_acquire, pixels: height rows of stride bytes; else NULL */
    void *surface;                /* offset 184: lfe_view_acquire, a surface: what its kind says; else NULL */
    uint64_t token;               /* offset 192: lfe_view_release's */
} lfe_frame;                      /* size 200 on 64-bit */

/* The newest picture, copied into the caller's memory. frame->since names the picture that `pixels` holds: only what
 * changed since is written. frame->stride is given by the caller (0: width * 4).
 * LFE_NOTHING: none newer, nothing written. LFE_BUFFER_TOO_SMALL: frame->width, height and stride say what is needed
 * (pixels NULL and capacity 0 ask for it). */
LFE_API uint32_t lfe_view_copy_pixels(lfe_view view, lfe_frame *frame, uint8_t *pixels, uint64_t capacity);
/* The newest picture without a copy: its pixels, or a shared surface of the kind asked for. It does not change until
 * lfe_view_release(token), whatever the page does; hold one or two at a time. LFE_NOTHING: none newer than `since`. */
LFE_API uint32_t lfe_view_acquire(lfe_view view, lfe_frame *frame);
/* Gives a picture back, also after its view's end. LFE_INVALID_ARGUMENT for a token given back already. */
LFE_API uint32_t lfe_view_release(uint64_t token);

/* ---- What the page says ---- */

#define LFE_EVENT_FRAME 1u        /* a picture is ready; value: 1 while the page moves on its own */
#define LFE_EVENT_LOADED 2u       /* the page is there; text: its title */
#define LFE_EVENT_LOAD_FAILED 3u  /* text: why */
#define LFE_EVENT_TITLE 4u        /* text: the title */
#define LFE_EVENT_CURSOR 5u       /* value: LFE_CURSOR_*; text: its CSS keyword ("pointer") */
#define LFE_EVENT_MESSAGE 6u      /* text: the JSON the page posted (lilyframe.postMessage) */
#define LFE_EVENT_NAVIGATE 7u     /* text: the address in its site the page goes to: loaded by the view itself */
#define LFE_EVENT_OPEN 8u         /* text: a web or mail address the user asked to open: the application decides */
#define LFE_EVENT_CLIPBOARD 9u    /* text: what the user copied or cut: for the system's clipboard */
#define LFE_EVENT_CARET 10u       /* x, y, width, height: the caret of the field being typed in, CSS pixels; value 0: no
                                     field has the keyboard (hide the screen keyboard, place no input method) */
#define LFE_EVENT_CONSOLE 11u     /* text: a line of the page's console; value: 0 log, 1 warning, 2 error */
#define LFE_EVENT_DEAD 12u        /* a fault ended the page; text: which. Load another, or destroy the view */

typedef struct lfe_event {
    uint32_t size;                /* offset 0: sizeof(lfe_event), set by the caller */
    uint32_t kind;                /* offset 4: LFE_EVENT_* */
    int32_t value;                /* offset 8 */
    float x, y, width, height;    /* offset 12 */
    uint32_t text_length;         /* offset 28: bytes, the NUL not counted */
} lfe_event;                      /* size 32 */

/* Takes the oldest event. Its text is copied into `text` and ends with a NUL. LFE_NOTHING: none.
 * LFE_BUFFER_TOO_SMALL: text_length says what is needed (plus one for the NUL) and the event stays. */
LFE_API uint32_t lfe_view_poll(lfe_view view, lfe_event *event, char *text, uint32_t capacity);

/* lfe_view_wait */
#define LFE_WAIT_LOADED 1u        /* the page asked for last is there and drawn once; LFE_LOAD_FAILED when it is not */
#define LFE_WAIT_IDLE 2u          /* the same, all input is answered and nothing more is about to change the picture */
/* Waits, for scripts, captures and tests; not for an application's loop. Not from wake (LFE_INVALID_ARGUMENT). */
LFE_API uint32_t lfe_view_wait(lfe_view view, uint32_t what, uint32_t milliseconds);

/* ---- Input ---- */

/* Modifier keys, as bits. */
#define LFE_MOD_SHIFT 1u
#define LFE_MOD_CONTROL 2u
#define LFE_MOD_ALT 4u
#define LFE_MOD_SUPER 8u          /* Command, the Windows key */

#define LFE_POINTER_MOVE 1u
#define LFE_POINTER_DOWN 2u
#define LFE_POINTER_UP 3u
#define LFE_POINTER_LEAVE 4u      /* the pointer left the view: nothing is hovered */

#define LFE_BUTTON_LEFT 0u
#define LFE_BUTTON_RIGHT 1u
#define LFE_BUTTON_MIDDLE 2u

LFE_API uint32_t lfe_view_pointer(lfe_view view, uint32_t kind, float x, float y, uint32_t button, uint32_t mods);

#define LFE_WHEEL_NOTCHES 0u      /* a mouse wheel's notches */
#define LFE_WHEEL_PIXELS 1u       /* a trackpad's CSS pixels */
/* Positive dy: towards the page's end; positive dx: towards its right. */
LFE_API uint32_t lfe_view_wheel(lfe_view view, float x, float y, float dx, float dy, uint32_t unit, uint32_t mods);

#define LFE_KEY_UP 0u
#define LFE_KEY_DOWN 1u
#define LFE_KEY_REPEAT 2u
/* key: LFE_KEY_* below, or lfe_key_from_name. text: what the key types with these modifiers (NULL for none): it is typed
 * in the field unless the page takes the key. An application whose system gives the text apart calls lfe_view_text. */
LFE_API uint32_t lfe_view_key(lfe_view view, uint32_t action, uint32_t key, uint32_t mods, const char *text);
/* Text typed, pasted or dictated, without a key. */
LFE_API uint32_t lfe_view_text(lfe_view view, const char *text, uint32_t length);
/* An input method's text being composed, shown underlined at the caret: start and end, its selection, in bytes of it.
 * length 0 takes it away. The final text comes by lfe_view_text, which replaces it. */
LFE_API uint32_t lfe_view_compose(lfe_view view, const char *text, uint32_t length, uint32_t start, uint32_t end);
/* The text the next paste takes. The library never reads the system's clipboard: the application calls this when the
 * user asks to paste, before it passes the paste key on. */
LFE_API uint32_t lfe_view_clipboard(lfe_view view, const char *text, uint32_t length);
/* What a menu's Copy, Cut, Paste, Select all, Undo and Redo do. */
#define LFE_COMMAND_COPY 1u
#define LFE_COMMAND_CUT 2u
#define LFE_COMMAND_PASTE 3u
#define LFE_COMMAND_SELECT_ALL 4u
#define LFE_COMMAND_UNDO 5u
#define LFE_COMMAND_REDO 6u
LFE_API uint32_t lfe_view_command(lfe_view view, uint32_t command);

/* A key's number by its name on the web (KeyboardEvent.code: "KeyA", "Digit1", "Enter", "ArrowLeft", "F5"), or the
 * character on it ("a", "/"); 0 for none. */
LFE_API uint32_t lfe_key_from_name(const char *name);

/* ---- Messages ---- */

/* JSON for the page: its `lilyframe.onmessage` and the listeners of `lilyframe.addEventListener("message", ...)` get the
 * value. Given in order, once the page's scripts have started. LFE_UNSUPPORTED for a view without scripts. */
LFE_API uint32_t lfe_view_post(lfe_view view, const char *json, uint32_t length);

#ifdef __cplusplus
}
#endif

#endif
