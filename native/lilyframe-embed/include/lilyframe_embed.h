/*
 * lilyframe_embed.h: a LilyFrame page inside any application or engine (embed ABI 1).
 *
 * The library lays a page out, runs it and draws it. The application gets a finished picture (pixels in its own memory,
 * its own texture filled, or a surface the graphics card shares), shows it where it likes, and passes on the mouse, the
 * keys, the text and the size. Nothing is assumed of what is around: no window, no event loop, no graphics interface, no
 * allocator (neither side ever frees the other's memory) and, unless it is asked for, no thread that runs the page (its
 * pictures are decoded, and its own workers run, on threads of the library's).
 *
 *     lfe_view view;
 *     lfe_view_options options = { sizeof options };
 *     options.width = 800; options.height = 600; options.scale = 2;
 *     lfe_view_create(LFE_ABI_VERSION, &options, &view);
 *     lfe_view_open(view, "/path/to/ui/hud.fletx");                               or an .html page
 *     lfe_view_set_int(view, "health", 73);                                       a value of the page's
 *     at each frame of the engine:
 *         lfe_view_update(view, NULL);                                        the page's turn, on this thread, now
 *         while (lfe_view_poll(view, &event, text, sizeof text) == LFE_OK) ... what the page says
 *         if (lfe_view_copy_pixels(view, &frame, pixels, sizeof pixels) == LFE_OK) ... frame.dirty changed
 *     lfe_view_destroy(view);
 *
 * Who runs the page. By default the application does: a page lives only inside lfe_view_update (and lfe_view_wait),
 * always called from the same thread; the engine decides when, and how often. With LFE_VIEW_THREADED a thread of the
 * library's own runs it, at its own pace, and a game's frame never waits for a page's: the last whole picture is given.
 * Every other function may be called from any thread, in both cases, and returns at once (lfe_view_destroy: once the page
 * has ended; lfe_view_define, lfe_view_allow and another page for a site's: once the lfe_function they take back has returned;
 * a picture read on one thread while lfe_view_update draws on another: once it is whole, the first time only).
 * One page runs at a time in a program, in turn: an update waits 2 ms at most for another view's page.
 *
 * Views are numbers, never given twice: a view destroyed, or a number made up, is LFE_INVALID_VIEW and nothing worse.
 *
 * Coordinates are CSS pixels from the page's top left corner (points on a Mac); pictures and their rectangles are in the
 * picture's own pixels: a page of 800 by 600 at scale 2 is a picture of 1600 by 1200.
 *
 * Statuses: LFE_OK is 0. lfe_last_error gives a sentence for this thread's last call that failed.
 * Structures start with their size, set by the caller: a later version adds fields at their end, never elsewhere.
 * Texts are UTF-8. No panic crosses this interface. The longest, in bytes: a name, a path or why something failed 32 KiB, text
 * typed at once 1 MiB, a JSON 8 MiB, a page or a file given as text 64 MiB; longer is LFE_INVALID_ARGUMENT. 4096 events wait
 * at most, or 32 MiB of them: more of what a page says is lost, and one console line tells it. An own page has 4096 values at
 * most, and what it writes in them, their names too, 64 MB together: a console line tells of one that is not kept.
 *
 * A page is not trusted: it reads its own folder and nothing else of the disk; the network, the clipboard and the rest are
 * closed until the application opens them (lfe_view_options.grants). Only a page the application opens as its own
 * (lfe_view_open) runs the Froglet program it was built with. A page of the web (lfe_view_open with an address) runs in a
 * process of its own, which the system keeps from the user's files, the network and the application.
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
#define LFE_PANIC 8u              /* a fault inside the library, stopped here: that view is dead, the others go on */
#define LFE_TOO_MANY 9u           /* too many views, pictures held, or too much input waiting */
#define LFE_ABI_MISMATCH 10u      /* the library is of another ABI than the header */
#define LFE_ALREADY_SET 11u       /* lfe_init: called before, or a view exists already */
#define LFE_WRONG_THREAD 12u      /* the page runs on the thread of its first lfe_view_update, and this is another */
#define LFE_BUSY 13u              /* the page is running already, or this is called from inside a wake or an lfe_function */
#define LFE_CALL_FAILED 14u       /* the page's function that was called failed: lfe_last_error says why, and where */

/* ---- The library ---- */

typedef struct lfe_library_options {
    uint32_t size;                /* offset 0: sizeof(lfe_library_options) */
    uint32_t flags;               /* offset 4: 0 */
    const char *scripts_library;  /* offset 8: the JavaScript library (liblilyframe_jsbridge), an absolute path; NULL: looked
                                     for beside this library, then in $LILYFRAME_JSBRIDGE */
    const char *data_folder;      /* offset 16: where pages granted LFE_GRANT_STORAGE keep it, absolute, a folder for each
                                     site; NULL: in memory */
    const char *frog;             /* offset 24: Froglet's compiler, which builds the pages lfe_view_open finds changed, an
                                     absolute path; NULL: $LILYFRAME_FROG, else the PATH's; "": none (a release) */
    const char *page_host;        /* offset 32: the folder of the program that shows pages of the web (froglight, its engine and
                                     their libraries), an absolute path; NULL: `web`, beside this library */
    const void *reserved[3];      /* offset 40: NULL */
} lfe_library_options;            /* size 64 on 64-bit */

/* How a picture can be had, besides a copy in memory, which always works: one bit a kind (lfe_machine.surfaces). */
#define LFE_SURFACE_PIXELS 0u
#define LFE_SURFACE_IOSURFACE 1u       /* macOS: an IOSurfaceRef, BGRA: Metal, OpenGL, Vulkan (MoltenVK) and Core Animation
                                          read it */
#define LFE_SURFACE_METAL_TEXTURE 2u   /* macOS: an id<MTLTexture> of the engine's own device, over that surface */

/* Textures of the engine's that the library fills (lfe_view_fill): one bit a kind (lfe_machine.targets). */
#define LFE_TARGET_OPENGL 1u
#define LFE_TARGET_METAL 2u
#define LFE_TARGET_D3D11 4u

/* What this library can do on this machine. */
typedef struct lfe_machine {
    uint32_t size;                /* offset 0 */
    uint32_t abi;                 /* offset 4: LFE_ABI_VERSION of the library */
    uint32_t surfaces;            /* offset 8: LFE_SURFACE_* bits */
    uint32_t targets;             /* offset 12: LFE_TARGET_* bits */
    uint32_t scripts;             /* offset 16: 1 when pages can run their scripts */
    uint32_t max_side;            /* offset 20: the longest side of a picture, in its pixels */
    uint64_t max_pixels;          /* offset 24: the most pixels of a picture */
    uint32_t max_views;           /* offset 32 */
    uint32_t web;                 /* offset 36: 1 when lfe_view_open shows addresses (else LFE_UNSUPPORTED, and why) */
} lfe_machine;                    /* size 40 */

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
#define LFE_VIEW_TRANSPARENT 1u   /* what the page does not paint stays transparent (else white) */
#define LFE_VIEW_NO_SCRIPTS 2u    /* the page's scripts do not run */
#define LFE_VIEW_THREADED 4u      /* a thread of the library's runs the page: no lfe_view_update */
#define LFE_VIEW_WATCH 8u         /* development: what lfe_view_open opened is loaded again when its files are saved, its values
                                     and the styles given kept; a build that fails leaves the page there and says why
                                     (LFE_EVENT_DIAGNOSTIC). A page that did not come comes once its files are mended, unless
                                     another was asked for since */

/* lfe_view_options.format */
#define LFE_FORMAT_BGRA 0u        /* bytes B, G, R, A */
#define LFE_FORMAT_RGBA 1u        /* bytes R, G, B, A */
/* Both are 8 bits a channel, sRGB, the top row first, premultiplied by alpha as they are stored (not in linear light): over
 * a scene, result = page + scene * (1 - page's alpha), on the stored values (a texture without the sRGB flag). */

/* lfe_view_options.grants: what the page may reach beyond its folder. Nothing by default. */
#define LFE_GRANT_NETWORK 1u          /* the web: pictures, fonts, styles, fetch, sockets */
#define LFE_GRANT_CLIPBOARD_WRITE 2u  /* a script writes the clipboard during the user's gesture (LFE_EVENT_CLIPBOARD) */
#define LFE_GRANT_STORAGE 4u          /* IndexedDB kept in lfe_library_options.data_folder (else gone with the page) */
#define LFE_GRANT_NATIVE_LOGIC 8u     /* a page whose logic is Froglet (<script type="application/froglet" src="logic.flet">)
                                         runs it from the native library its folder was built with (.lily/froglet): native
                                         code, with the application's own powers: only for pages the application ships. Its
                                         messages are {"channel": text, "payload": text}, both ways */

/* lfe_view_options.color_scheme */
#define LFE_SCHEME_LIGHT 0u
#define LFE_SCHEME_DARK 1u

/* Something is there: an event or a picture to take, or (a page the application runs) a reason to update it. Called from
 * any thread, this one too, inside a call that gives the view something; at most once until the application polls, updates
 * or takes a picture. Only tell the application's own loop here: an update, a wait or a destroy from inside it is LFE_BUSY,
 * and a lock held around the calls of this interface must not be taken. */
typedef void (*lfe_wake)(void *context, lfe_view view);

typedef struct lfe_view_options {
    uint32_t size;                /* offset 0: sizeof(lfe_view_options) */
    uint32_t flags;               /* offset 4: LFE_VIEW_* */
    uint32_t width, height;       /* offset 8: CSS pixels, at least 1 */
    float scale;                  /* offset 16: the picture's pixels per CSS pixel, 0.25 to 8; 0: 1 */
    uint32_t format;              /* offset 20: LFE_FORMAT_* */
    uint32_t grants;              /* offset 24: LFE_GRANT_* */
    uint32_t color_scheme;        /* offset 28: LFE_SCHEME_* */
    uint32_t max_fps;             /* offset 32: LFE_VIEW_THREADED: pictures a second at most while the page moves; 0: 60 */
    uint32_t draw_threads;        /* offset 36: how many threads may draw a picture together, the page's own included; 0: one,
                                     up to four with LFE_VIEW_THREADED */
    lfe_wake wake;                /* offset 40: may be NULL: the application polls */
    void *context;                /* offset 48: given to wake */
    const void *reserved[4];      /* offset 56: NULL */
} lfe_view_options;               /* size 88 on 64-bit */

/* A view without a page. abi: LFE_ABI_VERSION. */
LFE_API uint32_t lfe_view_create(uint32_t abi, const lfe_view_options *options, lfe_view *out);
/* The view, its page and its pictures end; a picture held (lfe_view_acquire) stays readable until its release. When it
 * returns, wake is not running and will not be called again. A page the application runs is destroyed from the thread
 * that runs it (LFE_WRONG_THREAD otherwise: nothing is destroyed), or from any once that thread has ended: the memory and the
 * workers that page had there are then kept until the program ends. */
LFE_API uint32_t lfe_view_destroy(lfe_view view);

/* A page to show, in place of the one there. They return once the arguments are checked; the page is read and compiled at
 * its next turn: LFE_EVENT_LOADED or LFE_EVENT_LOAD_FAILED tells how it went, for the page asked for last: of one that another
 * overtook, neither (but the first, after the other, when it is the one that stays). What is set, called or posted right after
 * is the new page's, in order; what the page before it was not given yet is dropped.
 * When the new page does not come, an own page that is still there goes on as it was: with its values, with those set since,
 * and with what was called or posted since. What it says meanwhile waits, up to 4096 words or 8 MB, and comes after
 * LFE_EVENT_LOAD_FAILED. (A call that a Froglet page waits for on the spot is answered at once by its lfe_function.) The calls
 * it had made to the application and that had no answer when the new page was asked for have failed; those the application had
 * made to it are answered. (Of a page of the web, lfe_view_allow says what it has then.) */
/* A page or a script of the application's own, by its absolute path:
 *   hud.fletx    a Froglet page with its .moss styles
 *   rules.flet   a Froglet script, which shows nothing: rules, tools, mods (Froglet embedded as Lua is)
 *   menu.html    a page of HTML, CSS and JavaScript
 *   a folder     its app.fletx, index.fletx, index.html or main.flet
 * Froglet's are built by `frog embed` when their files changed since the last build, on another thread; without frog, the
 * build found beside them (.lily) is opened as it is: that is what an application ships. Errors name the file, the line and
 * the column (LFE_EVENT_DIAGNOSTIC, and LFE_EVENT_LOAD_FAILED for them all). LFE_LOAD_FAILED at once: nothing is there.
 * Or an address, https://... or http://...: a page of the web, in a process of its own (lfe_machine.web), which has nothing of
 * the application's but what lfe_view_allow gives its site: from another, LFE_EVENT_MESSAGE, _VALUE and _CALL do not come, and
 * what is set, called or posted for it is refused with a console line. Its cookies and storage are in memory and go with the
 * view. An own page that was there ends at once, a page of the web when the new one has come; in both cases the last picture
 * stays until the first of the new one.
 * LFE_UNSUPPORTED: no page of the web is shown here, or the view has LFE_VIEW_NO_SCRIPTS; LFE_INVALID_ARGUMENT: it has
 * LFE_GRANT_NATIVE_LOGIC. */
LFE_API uint32_t lfe_view_open(lfe_view view, const char *path);
/* The same with the files given as texts: the first is the page or the script. */
typedef struct lfe_source {
    const char *name;             /* offset 0: "hud.fletx", "icons/sword.svg" */
    const char *text;             /* offset 8 */
    uint32_t length;              /* offset 16: bytes */
    uint32_t reserved;            /* offset 20: 0 */
} lfe_source;                     /* size 24 on 64-bit */
LFE_API uint32_t lfe_view_open_sources(lfe_view view, const lfe_source *sources, uint32_t count);
/* folder: the site, absolute: the page reads that folder and nothing above it. page: "index.html", "docs/a.html?x=1#y". */
LFE_API uint32_t lfe_view_load_folder(lfe_view view, const char *folder, const char *page);
/* An HTML file, absolute: its own folder is the site. */
LFE_API uint32_t lfe_view_load_file(lfe_view view, const char *path);
/* A page given as text. It has no folder: only what the text holds (data: addresses, inline styles and scripts). */
LFE_API uint32_t lfe_view_load_html(lfe_view view, const char *html, uint32_t length);

/* The page's turn, on this thread: what was asked since the last one (a load, input, a size), its scripts, its timers, its
 * animations, and a picture drawn when something of it changed. *wake (may be NULL): in how many seconds it wants its next
 * turn: 0 with the screen's next picture (something moves), below 0 when nothing but input or `wake` will change it.
 * Calling it more often costs next to nothing; less often, the page is slower.
 * The thread needs a stack of 1 MiB for the application's own pages (lfe_view_open), of 2 MiB for others with their scripts.
 * LFE_NOTHING: the picture is the same (or other views' pages are at work: *wake says when to come back).
 * LFE_UNSUPPORTED: a LFE_VIEW_THREADED view, or too little stack. */
LFE_API uint32_t lfe_view_update(lfe_view view, double *wake);

/* As the options' width, height and scale. The picture of the new size comes with the page's next turn; until then the last
 * one is given, at its own size. */
LFE_API uint32_t lfe_view_resize(lfe_view view, uint32_t width, uint32_t height, float scale);
/* The keyboard is the page's (1, as a new view is) or not (0): keys held go up. (What the page has in focus stays so: its
 * caret and its focus styles are still drawn.) */
LFE_API uint32_t lfe_view_focus(lfe_view view, uint32_t focused);
/* Hidden (0), a page draws nothing and its animations wait. */
LFE_API uint32_t lfe_view_visible(lfe_view view, uint32_t visible);
LFE_API uint32_t lfe_view_color_scheme(lfe_view view, uint32_t scheme);

/* ---- What the page and the application share ---- */

/* A Froglet page shares what it declares: its `store` values, its `export fun` functions, the `extern "app" fun` it wants of
 * the application, its MOSS tokens. Names and types are checked at the call: LFE_INVALID_ARGUMENT, and a sentence that names
 * the nearest one. A page of HTML shares what its script gives (lilyframe.values, provide, app) and its attributes
 * (data-value, data-show, data-call); nothing of it is checked here. Values are JSON: a record is an object, an enum its
 * name, null an absent one. */

/* A value of the page's. LFE_VIEW_WATCH keeps it over a reload. */
LFE_API uint32_t lfe_view_set(lfe_view view, const char *name, const char *json, uint32_t length);
LFE_API uint32_t lfe_view_set_int(lfe_view view, const char *name, int64_t value);
LFE_API uint32_t lfe_view_set_number(lfe_view view, const char *name, double value);
LFE_API uint32_t lfe_view_set_bool(lfe_view view, const char *name, uint32_t value);
LFE_API uint32_t lfe_view_set_text(lfe_view view, const char *name, const char *text, uint32_t length);
/* The last one, the application's or the page's (LFE_EVENT_VALUE tells when the page changes it): at once, from any thread.
 * It may be newer than the one of an event not taken yet.
 * LFE_NOTHING: no such value, or the page has not started. LFE_INVALID_ARGUMENT: a Froglet page declares no such value.
 * LFE_BUFFER_TOO_SMALL: *length says what is needed, plus one for the NUL. */
LFE_API uint32_t lfe_view_get(lfe_view view, const char *name, char *json, uint32_t capacity, uint32_t *length);
LFE_API uint32_t lfe_view_get_int(lfe_view view, const char *name, int64_t *value);     /* (a Bool is 0 or 1) */
LFE_API uint32_t lfe_view_get_number(lfe_view view, const char *name, double *value);
LFE_API uint32_t lfe_view_get_text(lfe_view view, const char *name, char *text, uint32_t capacity, uint32_t *length);

/* Calls a function of the page's at its next turn. arguments: a JSON array, "[10]"; empty for none. *call numbers it for
 * lfe_view_result (it may be NULL: then only a failure is told, on the console). */
LFE_API uint32_t lfe_view_call(lfe_view view, const char *function, const char *arguments, uint32_t length, uint32_t *call);
/* Its answer in JSON, taken once. milliseconds 0: only looks (LFE_TIMEOUT: not there yet; LFE_EVENT_RETURN tells when);
 * more: waits, and updates here a page the application runs (LFE_BUSY from inside an lfe_function). After LFE_TIMEOUT the call
 * goes on, and its answer may still be taken: past 4096 calls whose answer is not, more are LFE_TOO_MANY. LFE_CALL_FAILED: the
 * function failed. */
LFE_API uint32_t lfe_view_result(lfe_view view, uint32_t call, uint32_t milliseconds, char *json, uint32_t capacity,
                                 uint32_t *length);

/* Gives up a call's result, even if it is already waiting. Idempotent. Does not stop the page's function.
 * After a final timeout: lfe_view_abandon(view, call). Keep the number instead if the result will be read later. */
LFE_API uint32_t lfe_view_abandon(lfe_view view, uint32_t call);

/* A function of the application's that the page calls by its name. It runs inside the page's turn, on that thread (it must
 * not wait for another that is inside this library), and answers through `reply` before it returns; without an answer it
 * answers null. `arguments` is a JSON array and ends with a NUL, which `length` does not count. Views may be set and called
 * from inside it; an update, a wait or a destroy is LFE_BUSY. It serves whatever page of the application's the view shows, and
 * the sites lfe_view_allow names it for. */
typedef struct lfe_reply lfe_reply;
typedef void (*lfe_function)(void *context, const char *name, const char *arguments, uint32_t length, lfe_reply *reply);
/* function NULL takes it back: it is not running (but when it is what calls this), nor called again, once this returns.
 * LFE_BUSY: it is not called again, but it runs now, on another thread, and this was called from inside a wake or another
 * lfe_function, where nothing can be waited for: its context stays until another try is LFE_OK. A call to a name without a
 * function is an LFE_EVENT_CALL, or an error in the page when it needs the answer at once. */
LFE_API uint32_t lfe_view_define(lfe_view view, const char *name, lfe_function function, void *context);
LFE_API uint32_t lfe_reply_json(lfe_reply *reply, const char *json, uint32_t length);
/* An error, thrown where the page called. Why may name a file or a person: a page of the web is told no more than "use failed",
 * and the application has the rest as an LFE_EVENT_CONSOLE. (A reason that is for the site is an answer: {"error": "sold out"}.) */
LFE_API uint32_t lfe_reply_error(lfe_reply *reply, const char *why);
/* The answer will come by lfe_view_answer(*ask), from any thread. LFE_UNSUPPORTED: the page waits for it, give it now. */
LFE_API uint32_t lfe_reply_later(lfe_reply *reply, uint32_t *ask);
/* error NULL: the answer is `json`; else as lfe_reply_error. LFE_INVALID_ARGUMENT: the page does not wait for it: it is gone, it
 * was answered, or another page was asked for since. */
LFE_API uint32_t lfe_view_answer(lfe_view view, uint32_t ask, const char *json, uint32_t length, const char *error);

/* A style of the page while it runs: a MOSS token ("color.accent") or a CSS custom property ("--accent"), and its CSS value;
 * NULL or "" gives it back its own. */
LFE_API uint32_t lfe_view_style(lfe_view view, const char *name, const char *value);

/* ---- A page of the web ---- */

/* Opening an address binds nothing. This binds a site to the view: its pages have the `lilyframe` object of an own page
 * (app, values, watch, provide, postMessage, onmessage), for the names given here and no other. It counts for the page there
 * and for those to come; the last call for an origin counts. Once it returns, nothing that is not given any more runs or
 * comes, the events nobody took yet included (LFE_BUSY: as lfe_view_define). What a page was told of a value it knows, and it
 * is told no more.
 *   origin     "https://docs.example.com", "http://localhost:5173" (http for localhost, 127.0.0.1 and [::1] only), or https://
 *              and "*.example.com": every site under that one, and not that one. Nothing after the port. A page's is that of the
 *              address the library fetched it from, after its redirects; of two that fit, the longest counts.
 *   functions  those of lfe_view_define it may call (or of LFE_EVENT_CALL), by their names with a space between: "a b" is two
 *              (a binding that takes a list refuses a name with a space in it). "": none, only messages and styles; NULL:
 *              nothing any more, and the calls it has not answered fail.
 *   values     those of lfe_view_set each of its pages is given, and may write; NULL or "": none. What it writes comes as
 *              LFE_EVENT_VALUE and is read by lfe_view_get while that page is there; the application's own stays as it was set,
 *              for the pages the user goes to from there. (lfe_view_open forgets them, as for an own page: set them after it.)
 * Never bound, whatever its address: a frame inside the page; a document that is not text/html or application/xhtml+xml, that
 * its server shuts in a sandbox (Content-Security-Policy) without both allow-scripts and allow-same-origin, or that came by
 * http from another machine at any step.
 * lfe_view_call reaches only what the site gives to lilyframe.provide; the attributes data-call and data-value are not read.
 * What a site sends is as untrue as the site wants, and any script it loads speaks for it: give it small functions, and check
 * what they are given as any text of the web's.
 * What is said to a page (call, post, style, run) goes to the one whose address the application knows: the last
 * LFE_EVENT_ADDRESS it took, or the origin of the address it just opened; when that one does not come, the page still there,
 * once LFE_EVENT_LOAD_FAILED is taken. (What was said for the one that did not come is lost, with a console line; the values
 * set are given to the one there.) When another page is there, a call fails ("the page was replaced", also in the moment before
 * the address of that one can be taken) and a message or a style is dropped with a console line. An answer goes to the page
 * that asked, or nowhere.
 * Once lfe_view_open or lfe_view_load_* returns, no LFE_EVENT_MESSAGE, _VALUE or _CALL of the site there comes any more, nor
 * its address, and no lfe_function runs for it (from inside a wake or an lfe_function: one that runs on another thread goes
 * on). What it says while another page is asked for is lost, and its calls are refused. When that page does not come, the
 * address is told after LFE_EVENT_LOAD_FAILED if it had not been taken; the calls the page there had no answer to have failed,
 * and those the application had made to it are answered.
 * Limits: 256 origins, 1024 names each. Of what a page says, 1024 messages or 8 MB wait at most, then its postMessage throws a
 * RangeError and its calls fail; a turn takes 256 of them, or 10 ms, and leaves the rest for the next; 1024 of its calls wait
 * for an answer, more fail, as those whose event finds no room; its values have 8 MB together. What it nests past 128 levels
 * is not taken: a call fails, the rest is a console line. A page that does not take what it is sent is not heard while 1024
 * answers or 8 MB of them wait for it, and what is said to it (set, call, post, style, run, answer) is LFE_TOO_MANY past 4096:
 * another page, a step, a size and input are asked of the view all the same.
 * LFE_INVALID_ARGUMENT: no such origin or name; LFE_UNSUPPORTED: as lfe_view_open. */
LFE_API uint32_t lfe_view_allow(lfe_view view, const char *origin, const char *functions, const char *values);
/* Runs a script in the page of the web there, once its own have run; no lfe_view_allow is needed. origin: the site it is for,
 * as in lfe_view_allow; when the page is another's: LFE_NOTHING, and it is not run. NULL: whatever page of the web is there,
 * which can read the script: nothing secret in it. *call (may be NULL): the script's last value, awaited, by lfe_view_result,
 * as untrue as the site wants. */
LFE_API uint32_t lfe_view_run(lfe_view view, const char *origin, const char *script, uint32_t length, uint32_t *call);

#define LFE_GO_BACK 1u
#define LFE_GO_FORWARD 2u
#define LFE_GO_RELOAD 3u          /* also when the page's process ended, or the address opened last did not come */
#define LFE_GO_STOP 4u            /* the page on its way is given up: LFE_EVENT_LOAD_FAILED, and the one there stays */
/* The user's buttons, for pages of the web. LFE_NOTHING: nowhere to go. The view keeps the addresses of the last 64 documents
 * it fetched, and only those: each is asked for again, a form's answer without the form; an own page is not among them, and
 * opening one forgets them. (The steps a page makes inside itself, by pushState, are its own.) A step counts from the page on
 * its way when that is one of them: back three times is three pages back. A load, as lfe_view_open: LFE_EVENT_LOADED or
 * LFE_EVENT_LOAD_FAILED follows, for the last one asked for. */
LFE_API uint32_t lfe_view_go(lfe_view view, uint32_t where);

/* What a Froglet page or script shares, in JSON (names, types, comments): what `frog embed --types` writes bindings from.
 * LFE_NOTHING: not known yet, or no Froglet. */
LFE_API uint32_t lfe_view_describe(lfe_view view, char *json, uint32_t capacity, uint32_t *length);

/* ---- Pictures ---- */

typedef struct lfe_rect {
    uint32_t x, y, width, height;
} lfe_rect;                       /* size 16 */

#define LFE_MAX_DIRTY 8

typedef struct lfe_frame {
    uint32_t size;                /* offset 0: sizeof(lfe_frame), set by the caller */
    uint32_t kind;                /* offset 4: lfe_view_acquire: the LFE_SURFACE_* wanted, set by the caller */
    uint64_t since;               /* offset 8: the number of the picture of this view the caller has, set by it; 0: none */
    void *device;                 /* offset 16: LFE_SURFACE_METAL_TEXTURE: the engine's id<MTLDevice>, set by the caller */
    uint64_t number;              /* offset 24: written from here on: this picture's number, larger for a later one */
    uint32_t width, height;       /* offset 32: its pixels */
    uint32_t stride;              /* offset 40: bytes from a row to the next */
    uint32_t format;              /* offset 44: LFE_FORMAT_* (surfaces are always BGRA) */
    float scale;                  /* offset 48: its pixels per CSS pixel */
    uint32_t dirty_count;         /* offset 52: 1 to LFE_MAX_DIRTY */
    lfe_rect dirty[LFE_MAX_DIRTY]; /* offset 56: what changed since `since`; the whole picture when its size changed */
    const uint8_t *pixels;        /* offset 184: lfe_view_acquire, LFE_SURFACE_PIXELS: height rows of stride bytes; else NULL */
    void *surface;                /* offset 192: lfe_view_acquire, another kind: what it says; else NULL */
    uint64_t token;               /* offset 200: lfe_view_release's; 0 when there is nothing to give back */
} lfe_frame;                      /* size 208 on 64-bit */

/* The newest picture, copied into the caller's memory (a mapped upload buffer of D3D12 or Vulkan is such memory).
 * frame->since names the picture that `pixels` holds: only what changed since is written. frame->stride is given by the
 * caller (0: width * 4). LFE_NOTHING: none newer, nothing written. LFE_BUFFER_TOO_SMALL: frame->width, height and stride
 * say what is needed (pixels NULL and capacity 0 ask for it). */
LFE_API uint32_t lfe_view_copy_pixels(lfe_view view, lfe_frame *frame, uint8_t *pixels, uint64_t capacity);

/* The newest picture without a copy, of the kind asked for. LFE_NOTHING: none newer than `since`.
 * Who waits for what: nobody. The picture is whole when it is given, and it does not change until lfe_view_release(token),
 * whatever the page does. The engine gives it back once its graphics card has finished reading it (a completed command
 * buffer), not when the draw is recorded. Hold one or two at a time: past four, LFE_TOO_MANY.
 * A METAL_TEXTURE is retained until its release; an engine that keeps it longer retains it. */
LFE_API uint32_t lfe_view_acquire(lfe_view view, lfe_frame *frame);
/* Gives a picture back, from any thread, also after its view's end. LFE_INVALID_ARGUMENT for a token given back already. */
LFE_API uint32_t lfe_view_release(uint64_t token);

/* A function of the current OpenGL context by its name (glfwGetProcAddress, SDL_GL_GetProcAddress, eglGetProcAddress). */
typedef void *(*lfe_gl_function)(const char *name);

/* A texture the engine made, of the picture's size (lfe_view_copy_pixels tells it), 8 bits a channel, one level. */
typedef struct lfe_target {
    uint32_t size;                /* offset 0: sizeof(lfe_target) */
    uint32_t kind;                /* offset 4: LFE_TARGET_* */
    uint32_t width, height;       /* offset 8: the texture's; LFE_BUFFER_TOO_SMALL when they are not the picture's */
    uint64_t texture;             /* offset 16: OPENGL: its name (GL_TEXTURE_2D, GL_RGBA8); METAL: id<MTLTexture>, BGRA8Unorm
                                     or RGBA8Unorm as the view's format; D3D11: ID3D11Texture2D*, usage DEFAULT, likewise */
    void *context;                /* offset 24: D3D11: the immediate ID3D11DeviceContext*; else NULL */
    lfe_gl_function gl;           /* offset 32: OPENGL: finds the functions; NULL: the system's OpenGL (macOS) */
    const void *reserved[3];      /* offset 40: NULL */
} lfe_target;                     /* size 64 on 64-bit */

/* Writes into the engine's texture what changed since frame->since, on this thread, with the engine's own context.
 * Who waits for what:
 *   OPENGL  the context is current on this thread (OpenGL, or ES 3, which takes LFE_FORMAT_RGBA fastest). The writes are
 *           commands of that context: what is drawn after sees them. The bindings and pixel store settings it touches are
 *           put back.
 *   D3D11   the same, on the immediate context given (from the thread that owns it).
 *   METAL   the texture is written at once by the processor (replaceRegion): the engine makes sure that no command buffer
 *           still reads it: one texture for each frame in flight, or lfe_view_acquire, which needs none of that. */
LFE_API uint32_t lfe_view_fill(lfe_view view, const lfe_target *target, lfe_frame *frame);

/* Whether the last picture has something at a point: *alpha is its opacity there, 0 to 255 (0 outside). For a page over a
 * scene: the pointer is the page's where it is not 0. */
LFE_API uint32_t lfe_view_alpha_at(lfe_view view, float x, float y, uint32_t *alpha);

/* ---- What the page says ---- */

#define LFE_EVENT_FRAME 1u        /* a picture is ready; value: 1 while the page moves on its own, 0 once it is still */
#define LFE_EVENT_LOADED 2u       /* the page asked for last is there; text: its title; value: 1 when it is there again, its files
                                     saved. (After LFE_EVENT_LOAD_FAILED: the one that stays, which was not told of before.) */
#define LFE_EVENT_LOAD_FAILED 3u  /* the page asked for last does not come, and the one there, if any, stays; text: why. Or the
                                     process of a page of the web ended: its last picture stays */
#define LFE_EVENT_TITLE 4u        /* text: another title than LFE_EVENT_LOADED's */
#define LFE_EVENT_CURSOR 5u       /* text: the pointer's look, as CSS names it ("default", "pointer", "text"...) */
#define LFE_EVENT_MESSAGE 6u      /* text: the JSON the page posted (lilyframe.postMessage) */
#define LFE_EVENT_NAVIGATE 7u     /* text: the address in its site the page goes to: loaded by the view itself; for a page of the
                                     web the whole address */
#define LFE_EVENT_OPEN 8u         /* text: a web or mail address the user asked to open: the application decides */
#define LFE_EVENT_CLIPBOARD 9u    /* text: what the user copied or cut: for the system's clipboard */
#define LFE_EVENT_CARET 10u       /* value 1: a field is being typed in; x, y, width, height: its caret, CSS pixels (where an
                                     input method shows its window); value 0: none (hide the screen keyboard) */
#define LFE_EVENT_CONSOLE 11u     /* text: a line of the page's console; value: 0 log, 1 warning, 2 error */
#define LFE_EVENT_DEAD 12u        /* a fault ended the page; text: which. Destroy the view */
#define LFE_EVENT_VALUE 13u       /* the page changed a value; text: "health=83", its name and its JSON (the last one, when it
                                     changed several times before this is taken) */
#define LFE_EVENT_CALL 14u        /* the page calls a function no lfe_view_define gives; text: "use=[\"Sword\"]"; value: the ask
                                     lfe_view_answer takes, 0 when it wants no answer */
#define LFE_EVENT_RETURN 15u      /* value: the lfe_view_call whose answer is there */
#define LFE_EVENT_DIAGNOSTIC 16u  /* what the build of a page says; value: 1 warning, 2 error; text: JSON {"severity", "code",
                                     "message", "file", "line", "column", "help"} */
#define LFE_EVENT_ADDRESS 17u     /* text: the address of the page of the web in the picture: show it to the user; "": a page of
                                     the application's own took its place (also one that ended before its first picture).
                                     value, bits: 1 lfe_view_go can go back, 2 forward */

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

#define LFE_WAIT_LOADED 1u        /* the page asked for last is there and drawn once; LFE_LOAD_FAILED when it is not */
#define LFE_WAIT_IDLE 2u          /* the same, all input is answered and nothing more is about to change the picture (never so
                                     while a button is held) */
/* Waits, for scripts, captures and tests; not for an engine's loop. A page the application runs is updated here, on this
 * thread. Not from wake (LFE_BUSY). */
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
/* key: from lfe_key_from_name (GLFW's numbers): the key's place, named as on a US keyboard; 0 when it is not known.
 * text: what the key types with these modifiers (NULL: nothing), typed in the field unless the page takes the key; with
 * Control or Command held, the key's letter ("c"), which says what shortcut it is on the user's own keyboard. A system that
 * gives the text apart from the key: lfe_view_text, right after (a page that takes the key takes its character too). */
LFE_API uint32_t lfe_view_key(lfe_view view, uint32_t action, uint32_t key, uint32_t mods, const char *text);
/* Text typed, pasted or dictated, without a key. */
LFE_API uint32_t lfe_view_text(lfe_view view, const char *text, uint32_t length);
/* An input method's text being composed, shown underlined at the caret: start and end, its selection, in bytes of it.
 * length 0 takes it away. The final text comes by lfe_view_text, which replaces it. */
LFE_API uint32_t lfe_view_compose(lfe_view view, const char *text, uint32_t length, uint32_t start, uint32_t end);
/* The text the next paste takes. The library never reads the system's clipboard: the application calls this when the user
 * asks to paste, before it passes the paste key on. */
LFE_API uint32_t lfe_view_clipboard(lfe_view view, const char *text, uint32_t length);

/* A key's number by its name on the web (KeyboardEvent.code: "KeyA", "Digit1", "Enter", "ArrowLeft", "F5"), or by the
 * character on it ("a", "/"); 0 for none. */
LFE_API uint32_t lfe_key_from_name(const char *name);

/* ---- Messages ---- */

/* JSON for the page: its lilyframe.onmessage gets the value. Given in order with the input, once the page's scripts have
 * started. LFE_INVALID_ARGUMENT: not JSON, or nested past 128 levels.
 * LFE_UNSUPPORTED for a view without scripts. (Values and calls, above, are shorter for most uses.) */
LFE_API uint32_t lfe_view_post(lfe_view view, const char *json, uint32_t length);

#ifdef __cplusplus
}
#endif

#endif
