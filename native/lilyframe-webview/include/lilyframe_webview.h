/*
 * LilyFrame's web view, native: the platform's web view off screen, its pictures as straight RGBA for the host's
 * texture, and the lazy life cycle that decides when it starts, sleeps and goes. Built by `cargo build --release` in
 * native/lilyframe-webview: lilyframe_webview.dll (with WebView2Loader.dll beside it), liblilyframe_webview.dylib,
 * liblilyframe_webview.so. Any host may use it: FrogEngine's C# host (a thin P/Invoke layer), FrogLight (Rust or C, no
 * .NET), a test program. No third-party code: WebView2's COM interfaces are called by hand from the SDK's WebView2.h.
 *
 * Backends: WebView2 on Windows (the runtime that ships with Edge; WebView2Loader.dll loaded at the first view). macOS
 * (WKWebView) and Linux (WebKitGTK) come next behind the same ABI; until then lfwv_unavailable says so there.
 *
 * Threads: every lfwv_view_* call comes from one thread (the host's render thread); the platform's view runs on a
 * thread of its own, and calls the wake function (lfwv_view_set_wake) from there when a picture or an event comes.
 * Strings are UTF-8, NUL-terminated on the way in.
 *
 * A view, the way a host drives it each frame:
 *   lfwv_view_resize(view, w, h, scale)            the box in CSS pixels, the screen's density
 *   lfwv_view_frame(view, rgba, capacity, &w, &h)  1: a new picture copied (device pixels, top row first)
 *   lfwv_view_poll(view, &event) until 0           what happened (LFWV_EVENT_*)
 *   lfwv_view_pointer / _key / _text               input, in CSS pixels from the view's top left corner
 *
 * The life cycle (lfwv_life_*): pure logic over the host's clock (seconds, any monotonic origin). The host tells it
 * each frame whether the view is shown (drawn on the last frame) and what happened; it answers with a command the host
 * carries out with its view:
 *   LFWV_DO_CREATE   lfwv_view_new + resize + load (the first time the view is shown: before, nothing is spent)
 *   LFWV_DO_SUSPEND  lfwv_view_suspend; note LFWV_LIFE_SUSPENDED or LFWV_LIFE_SUSPEND_FAILED from its answer
 *   LFWV_DO_RESUME   lfwv_view_resume
 *   LFWV_DO_UNLOAD   lfwv_life_remember(address, scroll) then lfwv_view_free; keep drawing the last picture
 *   LFWV_DO_RESTORE  lfwv_view_new + load the remembered address, then scroll back (window.scrollTo) once it loaded
 * Defaults: hidden 5 s -> suspended, hidden 60 s -> unloaded (its processes end; the profile keeps the session).
 */
#ifndef LILYFRAME_WEBVIEW_H
#define LILYFRAME_WEBVIEW_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LFWV_ABI_VERSION 1

typedef struct lfwv_view lfwv_view;
typedef struct lfwv_life lfwv_life;

uint32_t lfwv_abi_version(void);

/* Why no web view can start here (its runtime missing), NUL-terminated; NULL when one can. Starts nothing. */
const char *lfwv_unavailable(size_t *length);

/* ---- Views. ---- */

/* What a view shows: an address, a local file (with the folder it may read, served at https://lilyframe.site/), or
 * HTML given as text (its relative addresses starting in base_directory). Strings NULL for none. */
typedef struct lfwv_source {
    uint32_t abi; /* LFWV_ABI_VERSION */
    uint32_t no_scrolling; /* its viewport does not scroll (an iframe's scrolling="no") */
    uint32_t transparent;  /* transparent where the page has no background (an iframe); else white */
    uint32_t reserved;
    const char *url;
    const char *file;
    const char *html;
    const char *base_directory;
    const char *root;
} lfwv_source;

#define LFWV_EVENT_NAVIGATED 1 /* text: the address; flag: 1 loaded, 0 failed */
#define LFWV_EVENT_TITLE 2     /* text: the title */
#define LFWV_EVENT_MESSAGE 3   /* text: the page's window.chrome.webview.postMessage(value), as JSON */
#define LFWV_EVENT_SCRIPT 4    /* id: lfwv_view_execute's; flag: 1 ran; text: its result as JSON */
#define LFWV_EVENT_SUSPENDED 5 /* flag: 1 suspended, 0 refused */
#define LFWV_EVENT_HISTORY 6   /* flag: 1 can go back | 2 can go forward */
#define LFWV_EVENT_STARTED 7   /* text: the address; a view in a window only, as the two below */
#define LFWV_EVENT_COMMITTED 8 /* text: the address of the document that replaces the one before */
#define LFWV_EVENT_LINK 9      /* text: a web address the user asked for, not followed: the host's to load */

typedef struct lfwv_event {
    uint32_t kind;
    uint32_t flag;
    uint64_t id;
    const char *text; /* NUL-terminated, valid until the next poll or lfwv_view_free */
    size_t length;
} lfwv_event;

#define LFWV_POINTER_MOVE 0
#define LFWV_POINTER_DOWN 1
#define LFWV_POINTER_UP 2
#define LFWV_POINTER_WHEEL 3
#define LFWV_POINTER_LEAVE 4

#define LFWV_SHIFT 1
#define LFWV_CTRL 2
#define LFWV_ALT 4
#define LFWV_META 8

/* A new view, its platform's view started on a thread of its own (its browser processes start with it: create a view
 * only when it is shown). data_folder: the browser's profile (cookies, storage), kept across views; NULL for
 * LilyFrame's, under the temporary folder. Never NULL: without a web view, lfwv_view_error says why. */
lfwv_view *lfwv_view_new(const char *data_folder);
/* Ends it; its processes end shortly after. */
void lfwv_view_free(lfwv_view *view);
void lfwv_view_set_wake(lfwv_view *view, void (*wake)(uintptr_t user), uintptr_t user);

void lfwv_view_load(lfwv_view *view, const lfwv_source *source);
void lfwv_view_resize(lfwv_view *view, int32_t width, int32_t height, float scale);
/* 1: the newest picture copied (straight RGBA); 0: nothing new; -1: new but capacity too small (width, height set). */
int32_t lfwv_view_frame(lfwv_view *view, uint8_t *rgba, size_t capacity, int32_t *width, int32_t *height);
/* The page's scroll in CSS pixels, as of its last picture. */
void lfwv_view_scroll(lfwv_view *view, double *x, double *y);
void lfwv_view_pointer(lfwv_view *view, uint32_t kind, float x, float y, int32_t button, float wheel_x, float wheel_y,
                       uint32_t modifiers, int32_t clicks);
void lfwv_view_key(lfwv_view *view, uint32_t down, const char *key, const char *code, int32_t windows_key_code,
                   uint32_t modifiers, uint32_t repeat);
void lfwv_view_text(lfwv_view *view, const char *text);
void lfwv_view_reload(lfwv_view *view);
void lfwv_view_back(lfwv_view *view);
void lfwv_view_forward(lfwv_view *view);
void lfwv_view_execute(lfwv_view *view, uint64_t id, const char *script);
void lfwv_view_post_message(lfwv_view *view, const char *json);
void lfwv_view_suspend(lfwv_view *view);
void lfwv_view_resume(lfwv_view *view);
/* Pictures may still come (a load, a resize or input in the last 1.5 s, or one waiting): keep drawing frames. */
uint32_t lfwv_view_animating(lfwv_view *view);
/* Why it shows nothing, NUL-terminated; NULL while all is well. */
const char *lfwv_view_error(lfwv_view *view, size_t *length);
/* 1 when the oldest event not polled yet was put in event. */
uint32_t lfwv_view_poll(lfwv_view *view, lfwv_event *event);

typedef struct lfwv_process {
    uint32_t kind;
    int32_t pid;
    uint64_t memory;
    uint64_t cpu_ns;
} lfwv_process;

/* languages: an Accept-Language value, or NULL for the system's; appearance: 0 the system's, 1 light, 2 dark */
lfwv_view *lfwv_view_new_in_window(void *window, const char *languages);
void lfwv_view_set_appearance(lfwv_view *view, uint32_t appearance);
void lfwv_view_place(lfwv_view *view, double x, double y, double width, double height, uint32_t visible);
void lfwv_view_revisit(lfwv_view *view, const char *url);
uint32_t lfwv_view_processes(lfwv_view *view, lfwv_process *out, uint32_t capacity);
uint32_t lfwv_process_usage(int32_t pid, lfwv_process *out);

/* ---- The life cycle. ---- */

/* Delays in seconds; a negative one never happens. */
typedef struct lfwv_life_config {
    uint32_t abi; /* LFWV_ABI_VERSION */
    uint32_t keep_alive; /* never suspended nor unloaded */
    double suspend_after; /* hidden this long: suspended */
    double unload_after;  /* hidden this long: unloaded */
    double idle_after;    /* shown without input nor a new picture this long: suspended (-1 by default) */
} lfwv_life_config;

#define LFWV_STATE_COLD 0
#define LFWV_STATE_LIVE 1
#define LFWV_STATE_SUSPENDING 2
#define LFWV_STATE_SUSPENDED 3
#define LFWV_STATE_UNLOADED 4

#define LFWV_DO_NOTHING 0
#define LFWV_DO_CREATE 1
#define LFWV_DO_SUSPEND 2
#define LFWV_DO_RESUME 3
#define LFWV_DO_UNLOAD 4
#define LFWV_DO_RESTORE 5

#define LFWV_LIFE_INPUT 1          /* the user's pointer or keys reached it */
#define LFWV_LIFE_FRAME 2          /* a new picture came */
#define LFWV_LIFE_SUSPENDED 3      /* the suspension succeeded */
#define LFWV_LIFE_SUSPEND_FAILED 4 /* it failed: tried again later */
#define LFWV_LIFE_NAVIGATE 5       /* the host showed another page or called it (a script, a message): it must run */

typedef struct lfwv_life_counts {
    uint32_t created, suspended, suspend_failures, resumed, unloaded, restored;
} lfwv_life_counts;

void lfwv_life_defaults(lfwv_life_config *config);
/* NULL config: the defaults. NULL when config->abi is not this library's. */
lfwv_life *lfwv_life_new(const lfwv_life_config *config);
void lfwv_life_free(lfwv_life *life);
uint32_t lfwv_life_configure(lfwv_life *life, const lfwv_life_config *config);
/* The view at now, shown or not: the command to carry out now (LFWV_DO_*); call again until LFWV_DO_NOTHING. */
uint32_t lfwv_life_step(lfwv_life *life, double now, uint32_t visible);
void lfwv_life_note(lfwv_life *life, double now, uint32_t event);
uint32_t lfwv_life_state(lfwv_life *life);
/* When lfwv_life_step next has something to do if nothing changes; negative: nothing (wake the loop then). */
double lfwv_life_deadline(lfwv_life *life);
/* Non-zero while being shown must still be checked (it runs or sleeps). */
uint32_t lfwv_life_watching(lfwv_life *life);
void lfwv_life_remember(lfwv_life *life, const char *address, size_t length, double scroll_x, double scroll_y);
const char *lfwv_life_address(lfwv_life *life, size_t *length);
void lfwv_life_scroll(lfwv_life *life, double *x, double *y);
void lfwv_life_stats(lfwv_life *life, lfwv_life_counts *stats);

#ifdef __cplusplus
}
#endif

#endif
