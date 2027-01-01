/*
 * The C interface, as a program uses it and as one misuses it: every function with null pointers, wrong sizes, numbers that
 * are none and views that are gone; a page on the wrong thread, destroyed while it runs, called from inside its wake; a page
 * that tries to reach files, the network and the system, and one that never stops.
 *
 * Compiled and run by tests/interface.rs: interface <folder of bindings/page> <an empty folder to write pages in>
 */
#include "lilyframe_embed.h"

#include <arpa/inet.h>
#include <dlfcn.h>
#include <math.h>
#include <netinet/in.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#if defined(__APPLE__)
#include <mach/mach.h>
#endif

static int failures, checks;

static void check(int ok, const char *what, int line) {
    checks++;
    if (!ok) {
        char why[512];
        lfe_last_error(why, sizeof why, NULL);
        printf("  line %d: %s (last error: %s)\n", line, what, why);
        failures++;
    }
}
#define CHECK(x) check((x) != 0, #x, __LINE__)

static void is(uint32_t got, uint32_t wanted, const char *what, int line) {
    checks++;
    if (got != wanted) {
        char why[512];
        lfe_last_error(why, sizeof why, NULL);
        printf("  line %d: %s is %u (%s), not %u (%s): %s\n", line, what, got, lfe_status_text(got), wanted, lfe_status_text(wanted), why);
        failures++;
    }
}
#define IS(call, wanted) is((call), (wanted), #call, __LINE__)

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (double)t.tv_sec + (double)t.tv_nsec / 1e9;
}

static lfe_view_options options(uint32_t flags) {
    lfe_view_options o;
    memset(&o, 0, sizeof o);
    o.size = sizeof o;
    o.flags = flags;
    o.width = 480;
    o.height = 400;
    return o;
}

static lfe_view view_of(uint32_t flags) {
    lfe_view_options o = options(flags);
    lfe_view view = 0;
    IS(lfe_view_create(LFE_ABI_VERSION, &o, &view), LFE_OK);
    return view;
}

static uint32_t html(lfe_view view, const char *text) { return lfe_view_load_html(view, text, (uint32_t)strlen(text)); }

/* The next event of a kind (0: any), others passed over; its text in `text`. */
static int next(lfe_view view, uint32_t kind, lfe_event *event, char *text, uint32_t capacity) {
    for (;;) {
        event->size = sizeof *event;
        uint32_t s = lfe_view_poll(view, event, text, capacity);
        if (s == LFE_BUFFER_TOO_SMALL) {
            char *more = malloc(event->text_length + 1u);
            lfe_view_poll(view, event, more, event->text_length + 1u);
            free(more);
            continue;
        }
        if (s != LFE_OK) return 0;
        if (kind == 0 || event->kind == kind) return 1;
    }
}

/* Whether a message that holds `part` comes within two seconds. */
static int message(lfe_view view, const char *part) {
    static char text[1 << 16];
    lfe_event e;
    for (int i = 0; i < 40; i++) {
        while (next(view, LFE_EVENT_MESSAGE, &e, text, sizeof text))
            if (strstr(text, part)) return 1;
        if (lfe_view_wait(view, LFE_WAIT_IDLE, 50) == LFE_PANIC) return 0;
    }
    return 0;
}

static uint8_t *picture(lfe_view view, lfe_frame *frame) {
    memset(frame, 0, sizeof *frame);
    frame->size = sizeof *frame;
    if (lfe_view_copy_pixels(view, frame, NULL, 0) != LFE_BUFFER_TOO_SMALL) return NULL;
    uint64_t size = (uint64_t)frame->stride * frame->height;
    uint8_t *pixels = malloc(size);
    IS(lfe_view_copy_pixels(view, frame, pixels, size), LFE_OK);
    return pixels;
}

/* ---- Arguments. ---- */

static void arguments(const char *site) {
    printf("arguments\n");
    CHECK(lfe_abi_version() == LFE_ABI_VERSION);
    CHECK(strlen(lfe_version()) > 0);
    for (uint32_t s = 0; s < 20; s++) CHECK(lfe_status_text(s) != NULL);

    lfe_machine m = {0};
    IS(lfe_machine_info(NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_machine_info(&m), LFE_INVALID_ARGUMENT);
    m.size = sizeof m;
    IS(lfe_machine_info(&m), LFE_OK);
    CHECK(m.abi == LFE_ABI_VERSION && m.max_side > 0 && m.max_views > 0);

    lfe_view view = 7;
    lfe_view_options o = options(0);
    IS(lfe_view_create(LFE_ABI_VERSION, NULL, &view), LFE_INVALID_ARGUMENT);
    CHECK(view == 0);
    IS(lfe_view_create(LFE_ABI_VERSION, &o, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_create(LFE_ABI_VERSION + 1, &o, &view), LFE_ABI_MISMATCH);
#define WRONG(change)                                                        \
    do {                                                                     \
        o = options(0);                                                      \
        change;                                                              \
        IS(lfe_view_create(LFE_ABI_VERSION, &o, &view), LFE_INVALID_ARGUMENT); \
    } while (0)
    WRONG(o.size = 0);
    WRONG(o.size = sizeof o - 1);
    WRONG(o.size = UINT32_MAX);
    WRONG(o.flags = 0x80);
    WRONG(o.width = 0);
    WRONG(o.height = 0);
    WRONG(o.width = 20000);
    WRONG(o.width = UINT32_MAX);
    WRONG((o.width = 16000, o.height = 16000));
    WRONG((o.width = 5000, o.scale = 4));
    WRONG(o.scale = NAN);
    WRONG(o.scale = INFINITY);
    WRONG(o.scale = -1);
    WRONG(o.scale = 0.1f);
    WRONG(o.format = 2);
    WRONG(o.grants = 0x100);
    WRONG(o.color_scheme = 2);
    WRONG(o.draw_threads = 1000);
    WRONG(o.reserved[1] = &o);

    /* The sentence of the last failure, whole and cut. */
    char text[64];
    uint32_t length = 0;
    IS(lfe_last_error(text, sizeof text, &length), LFE_OK);
    CHECK(length > 0 && strlen(text) > 0 && strlen(text) < sizeof text);
    char four[4] = "xxx";
    IS(lfe_last_error(four, sizeof four, NULL), LFE_OK);
    CHECK(strlen(four) <= 3);
    IS(lfe_last_error(NULL, 0, &length), LFE_OK);
    IS(lfe_last_error(NULL, 0, NULL), LFE_OK);

    o = options(0);
    IS(lfe_view_create(LFE_ABI_VERSION, &o, &view), LFE_OK);
    CHECK(view != 0);
    IS(lfe_init(LFE_ABI_VERSION, NULL), LFE_ALREADY_SET);

    IS(lfe_view_load_folder(view, NULL, "index.html"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_load_folder(view, site, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_load_folder(view, "relative", "index.html"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_load_folder(view, site, ""), LFE_INVALID_ARGUMENT);
    IS(lfe_view_load_folder(view, "/\xff\xfe", "index.html"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_load_file(view, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_load_file(view, "index.html"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_load_html(view, NULL, 5), LFE_INVALID_ARGUMENT);
    IS(lfe_view_load_html(view, "\xff", 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_resize(view, 0, 10, 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_resize(view, 10, 10, NAN), LFE_INVALID_ARGUMENT);
    IS(lfe_view_resize(view, UINT32_MAX, UINT32_MAX, 8), LFE_INVALID_ARGUMENT);
    IS(lfe_view_focus(view, 2), LFE_INVALID_ARGUMENT);
    IS(lfe_view_visible(view, 9), LFE_INVALID_ARGUMENT);
    IS(lfe_view_color_scheme(view, 3), LFE_INVALID_ARGUMENT);
    IS(lfe_view_pointer(view, 0, 1, 1, 0, 0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_pointer(view, 5, 1, 1, 0, 0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_pointer(view, LFE_POINTER_MOVE, NAN, 1, 0, 0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_pointer(view, LFE_POINTER_MOVE, 1, INFINITY, 0, 0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_pointer(view, LFE_POINTER_DOWN, 1, 1, 99, 0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_pointer(view, LFE_POINTER_DOWN, 1, 1, 0, 0x400), LFE_INVALID_ARGUMENT);
    IS(lfe_view_pointer(view, LFE_POINTER_MOVE, 1e30f, -1e30f, 0, 0), LFE_OK);
    IS(lfe_view_wheel(view, 1, 1, NAN, 0, 0, 0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_wheel(view, 1, 1, 0, 1, 2, 0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_wheel(view, 1, 1, 3e38f, -3e38f, 1, 0), LFE_OK);
    IS(lfe_view_key(view, 3, 65, 0, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_key(view, LFE_KEY_DOWN, 1, 0, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_key(view, LFE_KEY_DOWN, UINT32_MAX, 0, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_key(view, LFE_KEY_DOWN, 65, 0, "\xc3"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_text(view, NULL, 3), LFE_INVALID_ARGUMENT);
    IS(lfe_view_text(view, "", 0), LFE_OK);
    IS(lfe_view_compose(view, "\xc3\xa9t", 3, 1, 3), LFE_INVALID_ARGUMENT);
    IS(lfe_view_compose(view, "abc", 3, 2, 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_compose(view, "abc", 3, 0, 4), LFE_INVALID_ARGUMENT);
    IS(lfe_view_clipboard(view, NULL, 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_wait(view, 0, 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_alpha_at(view, 0, 0, NULL), LFE_INVALID_ARGUMENT);
    uint32_t alpha = 9;
    IS(lfe_view_alpha_at(view, NAN, 0, &alpha), LFE_OK);
    CHECK(alpha == 0);
    if (m.scripts) {
        IS(lfe_view_post(view, "{", 1), LFE_INVALID_ARGUMENT);
        IS(lfe_view_post(view, NULL, 1), LFE_INVALID_ARGUMENT);
        IS(lfe_view_post(view, "", 0), LFE_INVALID_ARGUMENT);
    }
    lfe_event e = {0};
    IS(lfe_view_poll(view, NULL, text, sizeof text), LFE_INVALID_ARGUMENT);
    IS(lfe_view_poll(view, &e, text, sizeof text), LFE_INVALID_ARGUMENT);
    e.size = sizeof e;
    IS(lfe_view_poll(view, &e, NULL, 0), LFE_NOTHING);
    lfe_frame f = {0};
    uint8_t pixel[4];
    IS(lfe_view_copy_pixels(view, NULL, pixel, 4), LFE_INVALID_ARGUMENT);
    IS(lfe_view_copy_pixels(view, &f, pixel, 4), LFE_INVALID_ARGUMENT);
    f.size = sizeof f;
    IS(lfe_view_copy_pixels(view, &f, pixel, 4), LFE_NOTHING);
    IS(lfe_view_acquire(view, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_acquire(view, &f), LFE_NOTHING);
    f.kind = 77;
    IS(lfe_view_acquire(view, &f), LFE_UNSUPPORTED);
    IS(lfe_view_release(0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_release(UINT64_MAX), LFE_INVALID_ARGUMENT);
    lfe_target t = {0};
    IS(lfe_view_fill(view, NULL, &f), LFE_INVALID_ARGUMENT);
    IS(lfe_view_fill(view, &t, &f), LFE_INVALID_ARGUMENT);
    t.size = sizeof t;
    IS(lfe_view_fill(view, &t, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_fill(view, &t, &f), LFE_INVALID_ARGUMENT);

    CHECK(lfe_key_from_name("KeyA") == 65 && lfe_key_from_name("Enter") == 257 && lfe_key_from_name("a") == 65 && lfe_key_from_name("SuperRight") == lfe_key_from_name("MetaRight"));
    CHECK(lfe_key_from_name(NULL) == 0 && lfe_key_from_name("Nothing") == 0 && lfe_key_from_name("\xff") == 0);

    /* A view that is no more, and numbers nobody gave: every function says so. */
    IS(lfe_view_destroy(view), LFE_OK);
    lfe_view gone[] = {view, 0, UINT64_MAX, 123456789};
    for (int i = 0; i < 4; i++) {
        lfe_view v = gone[i];
        f.kind = 0;
        IS(lfe_view_destroy(v), LFE_INVALID_VIEW);
        IS(lfe_view_load_folder(v, site, "index.html"), LFE_INVALID_VIEW);
        IS(lfe_view_load_file(v, site), LFE_INVALID_VIEW);
        IS(lfe_view_load_html(v, "a", 1), LFE_INVALID_VIEW);
        IS(lfe_view_update(v, NULL), LFE_INVALID_VIEW);
        IS(lfe_view_resize(v, 10, 10, 1), LFE_INVALID_VIEW);
        IS(lfe_view_focus(v, 1), LFE_INVALID_VIEW);
        IS(lfe_view_visible(v, 1), LFE_INVALID_VIEW);
        IS(lfe_view_color_scheme(v, 1), LFE_INVALID_VIEW);
        IS(lfe_view_copy_pixels(v, &f, pixel, 4), LFE_INVALID_VIEW);
        IS(lfe_view_acquire(v, &f), LFE_INVALID_VIEW);
        IS(lfe_view_fill(v, &t, &f), LFE_INVALID_VIEW);
        IS(lfe_view_alpha_at(v, 0, 0, &alpha), LFE_INVALID_VIEW);
        IS(lfe_view_poll(v, &e, text, sizeof text), LFE_INVALID_VIEW);
        IS(lfe_view_wait(v, LFE_WAIT_IDLE, 1), LFE_INVALID_VIEW);
        IS(lfe_view_pointer(v, LFE_POINTER_MOVE, 0, 0, 0, 0), LFE_INVALID_VIEW);
        IS(lfe_view_wheel(v, 0, 0, 0, 1, 0, 0), LFE_INVALID_VIEW);
        IS(lfe_view_key(v, LFE_KEY_DOWN, 65, 0, "a"), LFE_INVALID_VIEW);
        IS(lfe_view_text(v, "a", 1), LFE_INVALID_VIEW);
        IS(lfe_view_compose(v, "a", 1, 0, 1), LFE_INVALID_VIEW);
        IS(lfe_view_clipboard(v, "a", 1), LFE_INVALID_VIEW);
        IS(lfe_view_post(v, "1", 1), LFE_INVALID_VIEW);
    }
}

/* ---- Pictures: a page without scripts, its colours known. ---- */

static void pictures(void) {
    printf("pictures\n");
    lfe_view view = view_of(0);
    IS(html(view, "<!doctype html><title>Two colours</title><style>html{background:#102030}body{margin:0}"
                  "div{width:100px;height:50px;background:#ff8000}</style><div></div>"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 20000), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    lfe_event e;
    char text[256];
    CHECK(next(view, LFE_EVENT_LOADED, &e, text, sizeof text) && strcmp(text, "Two colours") == 0);

    lfe_frame f;
    uint8_t *p = picture(view, &f);
    CHECK(p && f.width == 480 && f.height == 400 && f.stride == 480 * 4 && f.scale == 1 && f.format == LFE_FORMAT_BGRA);
    CHECK(f.dirty_count == 1 && f.dirty[0].width == 480 && f.dirty[0].height == 400);
    if (p) {
        uint8_t *a = p + 10 * f.stride + 10 * 4, *b = p + 300 * f.stride + 300 * 4;
        CHECK(a[0] == 0x00 && a[1] == 0x80 && a[2] == 0xff && a[3] == 0xff);
        CHECK(b[0] == 0x30 && b[1] == 0x20 && b[2] == 0x10 && b[3] == 0xff);
    }
    /* The same picture again: nothing. A short buffer and a short row: refused, nothing written. */
    f.since = f.number;
    IS(lfe_view_copy_pixels(view, &f, p, (uint64_t)f.stride * f.height), LFE_NOTHING);
    f.since = 0;
    f.stride = 0;
    memset(p, 0xEE, (size_t)480 * 4 * 400);
    IS(lfe_view_copy_pixels(view, &f, p, 480 * 4 * 400 - 1), LFE_BUFFER_TOO_SMALL);
    CHECK(f.stride == 480 * 4 && f.dirty_count == 0 && p[0] == 0xEE);
    f.stride = 100;
    IS(lfe_view_copy_pixels(view, &f, p, 480 * 4 * 400), LFE_BUFFER_TOO_SMALL);
    CHECK(p[0] == 0xEE);
    /* Longer rows: what is past each row is left alone. */
    uint8_t *wide = malloc((size_t)2000 * 400);
    memset(wide, 0xEE, (size_t)2000 * 400);
    f.stride = 2000;
    f.since = 0;
    IS(lfe_view_copy_pixels(view, &f, wide, 2000 * 400), LFE_OK);
    CHECK(wide[2000 + 480 * 4] == 0xEE && wide[2000 + 480 * 4 - 1] == 0xff && wide[2000] == 0x00);
    free(wide);

    uint32_t alpha = 0;
    IS(lfe_view_alpha_at(view, 10, 10, &alpha), LFE_OK);
    CHECK(alpha == 255);

    /* Held pictures: four, the same bytes whatever the page does, given back once, also after the view. */
    lfe_frame held[5];
    for (int i = 0; i < 5; i++) {
        memset(&held[i], 0, sizeof held[i]);
        held[i].size = sizeof held[i];
        IS(lfe_view_acquire(view, &held[i]), i < 4 ? LFE_OK : LFE_TOO_MANY);
    }
    CHECK(held[0].pixels && held[0].token && held[0].pixels[2] == 0xff);
    IS(html(view, "<style>html{background:#00ff00}</style>"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    CHECK(held[0].pixels[0] == 0x00 && held[0].pixels[1] == 0x80 && held[0].pixels[2] == 0xff);
    IS(lfe_view_release(held[1].token), LFE_OK);
    IS(lfe_view_release(held[1].token), LFE_INVALID_ARGUMENT);
    lfe_frame newer = {0};
    newer.size = sizeof newer;
    newer.since = held[0].number;
    IS(lfe_view_acquire(view, &newer), LFE_OK);
    CHECK(newer.number > held[0].number && newer.pixels[1] == 0xff && newer.pixels[2] == 0x00);

    /* Another size and scale: the whole picture again. */
    IS(lfe_view_resize(view, 200, 100, 2), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    f.since = newer.number;
    f.stride = 0;
    IS(lfe_view_copy_pixels(view, &f, p, 480 * 4 * 400), LFE_OK);
    CHECK(f.width == 400 && f.height == 200 && f.scale == 2 && f.dirty_count == 1 && f.dirty[0].width == 400);

    IS(lfe_view_destroy(view), LFE_OK);
    CHECK(held[0].pixels[2] == 0xff);
    IS(lfe_view_release(held[0].token), LFE_OK);
    IS(lfe_view_release(held[2].token), LFE_OK);
    IS(lfe_view_release(held[3].token), LFE_OK);
    IS(lfe_view_release(newer.token), LFE_OK);
    free(p);

    /* Transparent, and red first. */
    lfe_view_options o = options(LFE_VIEW_TRANSPARENT);
    o.format = LFE_FORMAT_RGBA;
    IS(lfe_view_create(LFE_ABI_VERSION, &o, &view), LFE_OK);
    IS(html(view, "<style>body{margin:0}div{width:100px;height:50px;background:rgba(255,0,0,.5)}</style><div></div>"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    p = picture(view, &f);
    CHECK(p && p[0] >= 127 && p[0] <= 128 && p[1] == 0 && p[2] == 0 && p[3] >= 127 && p[3] <= 128);
    if (p) {
        uint8_t *b = p + 300 * f.stride + 300 * 4;
        CHECK(b[0] == 0 && b[1] == 0 && b[2] == 0 && b[3] == 0);
    }
    IS(lfe_view_alpha_at(view, 200, 200, &alpha), LFE_OK);
    CHECK(alpha == 0);
    free(p);
    IS(lfe_view_destroy(view), LFE_OK);
}

/* ---- Pages that cannot be opened. ---- */

static void refused(const char *site) {
    printf("pages that cannot be opened\n");
    lfe_view view = view_of(0);
    const char *pages[][2] = {{"/no/such/folder", "index.html"}, {site, "none.html"}, {site, "../page/index.html"}, {site, "/etc/passwd"}, {"/", "etc/hosts"}};
    lfe_event e;
    char text[1024];
    for (int i = 0; i < 5; i++) {
        IS(lfe_view_load_folder(view, pages[i][0], pages[i][1]), LFE_OK);
        IS(lfe_view_wait(view, LFE_WAIT_LOADED, 20000), LFE_LOAD_FAILED);
        CHECK(next(view, LFE_EVENT_LOAD_FAILED, &e, text, sizeof text) && strlen(text) > 0);
    }
    /* And the view shows the next that can. */
    IS(html(view, "<p>here"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 20000), LFE_OK);
    IS(lfe_view_destroy(view), LFE_OK);
}

/* ---- The page of the bindings, used. ---- */

static void click(lfe_view view, float x, float y) {
    IS(lfe_view_pointer(view, LFE_POINTER_MOVE, x, y, 0, 0), LFE_OK);
    IS(lfe_view_pointer(view, LFE_POINTER_DOWN, x, y, LFE_BUTTON_LEFT, 0), LFE_OK);
    IS(lfe_view_pointer(view, LFE_POINTER_UP, x, y, LFE_BUTTON_LEFT, 0), LFE_OK);
}

static void used(const char *site, uint32_t flags) {
    printf("the page used%s\n", flags & LFE_VIEW_THREADED ? ", on a thread of its own" : "");
    lfe_view view = view_of(flags);
    IS(lfe_view_load_folder(view, site, "index.html"), LFE_OK);
    IS(lfe_view_post(view, "{\"host\":\"a test\"}", 17), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    CHECK(message(view, "\"ready\""));
    lfe_frame before, after;
    uint8_t *p = picture(view, &before);

    click(view, 100, 130);
    CHECK(message(view, "\"count\":1"));
    after = before;
    after.since = before.number;
    IS(lfe_view_copy_pixels(view, &after, p, (uint64_t)before.stride * before.height), LFE_OK);
    CHECK(after.number > before.number && after.dirty_count >= 1);
    /* Only where it changed: the button and the count, not the whole page. */
    uint64_t area = 0;
    for (uint32_t i = 0; i < after.dirty_count; i++) area += (uint64_t)after.dirty[i].width * after.dirty[i].height;
    CHECK(area < 480 * 400 / 2);

    /* The field: its caret told, a key and its letter, text without a key, a composition, a paste, a copy. */
    click(view, 200, 180);
    lfe_event e;
    char text[1024];
    int caret = 0;
    for (int i = 0; i < 40 && !caret; i++) {
        lfe_view_wait(view, LFE_WAIT_IDLE, 50);
        while (next(view, LFE_EVENT_CARET, &e, text, sizeof text)) caret = e.value == 1 && e.height > 0;
    }
    CHECK(caret);
    IS(lfe_view_key(view, LFE_KEY_DOWN, lfe_key_from_name("KeyA"), LFE_MOD_SHIFT, "A"), LFE_OK);
    IS(lfe_view_key(view, LFE_KEY_UP, lfe_key_from_name("KeyA"), LFE_MOD_SHIFT, "A"), LFE_OK);
    CHECK(message(view, "\"name\":\"A\""));
    IS(lfe_view_text(view, "da \xe2\x9c\xa8", 6), LFE_OK);
    CHECK(message(view, "\"name\":\"Ada \xe2\x9c\xa8\""));
    IS(lfe_view_key(view, LFE_KEY_DOWN, lfe_key_from_name("Backspace"), 0, "\x7f"), LFE_OK);
    CHECK(message(view, "\"name\":\"Ada \""));
    IS(lfe_view_compose(view, "\xe3\x81\x82", 3, 3, 3), LFE_OK);
    IS(lfe_view_text(view, "\xe4\xba\x9c", 3), LFE_OK);
    CHECK(message(view, "\"name\":\"Ada \xe4\xba\x9c\""));
#ifdef __APPLE__
    uint32_t command = LFE_MOD_SUPER;
#else
    uint32_t command = LFE_MOD_CONTROL;
#endif
    IS(lfe_view_key(view, LFE_KEY_DOWN, lfe_key_from_name("KeyA"), command, "a"), LFE_OK);
    IS(lfe_view_key(view, LFE_KEY_DOWN, lfe_key_from_name("KeyC"), command, "c"), LFE_OK);
    int copied = 0;
    for (int i = 0; i < 40 && !copied; i++) {
        lfe_view_wait(view, LFE_WAIT_IDLE, 50);
        while (next(view, LFE_EVENT_CLIPBOARD, &e, text, sizeof text)) copied = strcmp(text, "Ada \xe4\xba\x9c") == 0;
    }
    CHECK(copied);
    IS(lfe_view_clipboard(view, "Grace", 5), LFE_OK);
    IS(lfe_view_key(view, LFE_KEY_DOWN, lfe_key_from_name("KeyV"), command, "v"), LFE_OK);
    CHECK(message(view, "\"name\":\"Grace\""));

    /* The application's message, the wheel, the theme, hidden and shown. */
    IS(lfe_view_post(view, "{\"count\":41}", 12), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    click(view, 100, 130);
    CHECK(message(view, "\"count\":42"));
    before.number = after.number;
    IS(lfe_view_wheel(view, 200, 300, 0, 1, LFE_WHEEL_NOTCHES, 0), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    after.since = before.number;
    IS(lfe_view_copy_pixels(view, &after, p, (uint64_t)before.stride * before.height), LFE_OK);
    IS(lfe_view_color_scheme(view, LFE_SCHEME_DARK), LFE_OK);
    IS(lfe_view_visible(view, 0), LFE_OK);
    IS(lfe_view_focus(view, 0), LFE_OK);
    IS(lfe_view_visible(view, 1), LFE_OK);
    IS(lfe_view_focus(view, 1), LFE_OK);
    IS(lfe_view_pointer(view, LFE_POINTER_LEAVE, 0, 0, 0, 0), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    IS(lfe_view_update(view, NULL), flags & LFE_VIEW_THREADED ? LFE_UNSUPPORTED : LFE_NOTHING);
    free(p);
    IS(lfe_view_destroy(view), LFE_OK);
}

/* ---- Threads, wakes, ends. ---- */

typedef struct shared {
    lfe_view view;
    atomic_int wakes, stop;
    uint32_t update, wait, destroy, poll;
    atomic_uint answer;
} shared;

static void *update_there(void *at) {
    shared *s = at;
    s->update = lfe_view_update(s->view, NULL);
    s->destroy = lfe_view_destroy(s->view);
    return NULL;
}

static void *create_there(void *at) {
    shared *s = at;
    lfe_view_update(s->view, NULL);
    return NULL;
}

static void *wait_there(void *at) {
    shared *s = at;
    atomic_store(&s->answer, lfe_view_wait(s->view, LFE_WAIT_IDLE, 20000));
    return NULL;
}

static void misuse_in_wake(void *context, lfe_view view) {
    shared *s = context;
    if (atomic_fetch_add(&s->wakes, 1) > 0) return;
    s->destroy = lfe_view_destroy(view);
    s->wait = lfe_view_wait(view, LFE_WAIT_IDLE, 10);
    s->update = lfe_view_update(view, NULL);
    lfe_event e = {0};
    e.size = sizeof e;
    char text[256];
    s->poll = lfe_view_poll(view, &e, text, sizeof text);
}

static void count_wakes(void *context, lfe_view view) {
    (void)view;
    atomic_fetch_add(&((shared *)context)->wakes, 1);
}

static const char BUSY[] = "<body><p id=p>busy<script>setInterval(() => { const end = Date.now() + 120; while (Date.now() < end); "
                           "document.getElementById('p').textContent = Date.now(); }, 1)</script>";

/* A thread with a stack of so many MiB. */
static void start_thread(pthread_t *t, size_t stack, void *(*work)(void *), void *with) {
    pthread_attr_t a;
    pthread_attr_init(&a);
    pthread_attr_setstacksize(&a, stack << 20);
    CHECK(pthread_create(t, &a, work, with) == 0);
    pthread_attr_destroy(&a);
}

static void threads(void) {
    printf("threads, wakes and ends\n");
    pthread_t t;
    /* The page belongs to the thread that first runs it. */
    shared s = {0};
    s.view = view_of(0);
    IS(html(s.view, "<p>mine"), LFE_OK);
    IS(lfe_view_wait(s.view, LFE_WAIT_LOADED, 20000), LFE_OK);
    start_thread(&t, 8, update_there, &s);
    pthread_join(t, NULL);
    IS(s.update, LFE_WRONG_THREAD);
    IS(s.destroy, LFE_WRONG_THREAD);
    IS(lfe_view_destroy(s.view), LFE_OK);

    /* Too little stack for a page's scripts: refused, not a crash; and the page is not that thread's. */
    s.view = view_of(0);
    IS(html(s.view, "<p>small"), LFE_OK);
    start_thread(&t, 1, update_there, &s);
    pthread_join(t, NULL);
    IS(s.update, LFE_UNSUPPORTED);

    /* That thread is gone: the view can still be ended. */
    s.view = view_of(0);
    IS(html(s.view, "<p>theirs"), LFE_OK);
    start_thread(&t, 8, create_there, &s);
    pthread_join(t, NULL);
    IS(lfe_view_update(s.view, NULL), LFE_WRONG_THREAD);
    IS(lfe_view_destroy(s.view), LFE_OK);

    /* Destroyed from another thread while its frame is made: refused, and the page goes on. */
    s.view = view_of(0);
    IS(html(s.view, BUSY), LFE_OK);
    start_thread(&t, 8, wait_there, &s);
    char text[256];
    lfe_event e;
    double start = now();
    while (!next(s.view, LFE_EVENT_LOADED, &e, text, sizeof text) && now() - start < 30) usleep(1000);
    uint32_t during = lfe_view_destroy(s.view);
    CHECK(during == LFE_BUSY || during == LFE_WRONG_THREAD);
    /* (The wait never sees that page idle: ended by its time. The thread left, the view can go.) */
    start = now();
    while (lfe_view_destroy(s.view) != LFE_OK && now() - start < 30) usleep(20000);
    CHECK(now() - start < 30);
    pthread_join(t, NULL);

    /* A page on the library's thread, destroyed in the middle of a frame: it returns soon, and no wake comes after. */
    for (int i = 0; i < 6; i++) {
        shared w = {0};
        lfe_view_options o = options(LFE_VIEW_THREADED);
        o.wake = count_wakes;
        o.context = &w;
        IS(lfe_view_create(LFE_ABI_VERSION, &o, &w.view), LFE_OK);
        IS(html(w.view, BUSY), LFE_OK);
        usleep((useconds_t)(i * 90000));
        lfe_view_pointer(w.view, LFE_POINTER_MOVE, 5, 5, 0, 0);
        start = now();
        IS(lfe_view_destroy(w.view), LFE_OK);
        CHECK(now() - start < 3);
        int wakes = atomic_load(&w.wakes);
        usleep(150000);
        CHECK(atomic_load(&w.wakes) == wakes);
    }

    /* From inside the wake, what would wait for itself is refused, and taking an event is not. */
    for (int threaded = 0; threaded < 2; threaded++) {
        shared w = {0};
        w.poll = 99;
        lfe_view_options o = options(threaded ? LFE_VIEW_THREADED : 0);
        o.wake = misuse_in_wake;
        o.context = &w;
        IS(lfe_view_create(LFE_ABI_VERSION, &o, &w.view), LFE_OK);
        IS(html(w.view, "<p>wake"), LFE_OK);
        IS(lfe_view_wait(w.view, LFE_WAIT_IDLE, 20000), LFE_OK);
        start = now();
        while (atomic_load(&w.wakes) == 0 && now() - start < 5) usleep(1000);
        usleep(20000);
        CHECK(atomic_load(&w.wakes) >= 1);
        IS(w.destroy, LFE_BUSY);
        IS(w.wait, LFE_BUSY);
        IS(w.update, threaded ? LFE_UNSUPPORTED : LFE_BUSY);
        CHECK(w.poll == LFE_OK || w.poll == LFE_NOTHING);
        IS(lfe_view_destroy(w.view), LFE_OK);
    }

    /* One wake until something is taken, then another. */
    shared w = {0};
    lfe_view_options o = options(0);
    o.wake = count_wakes;
    o.context = &w;
    IS(lfe_view_create(LFE_ABI_VERSION, &o, &w.view), LFE_OK);
    for (int i = 0; i < 5; i++) IS(lfe_view_pointer(w.view, LFE_POINTER_MOVE, (float)i, 1, 0, 0), LFE_OK);
    CHECK(atomic_load(&w.wakes) == 1);
    lfe_view_update(w.view, NULL);
    IS(lfe_view_pointer(w.view, LFE_POINTER_MOVE, 1, 1, 0, 0), LFE_OK);
    CHECK(atomic_load(&w.wakes) == 2);
    /* Too much waiting for a page nobody updates. */
    uint32_t last = LFE_OK;
    int given = 0;
    while (last == LFE_OK && given < 100000) last = lfe_view_key(w.view, LFE_KEY_DOWN, 65, 0, "a"), given++;
    IS(last, LFE_TOO_MANY);
    CHECK(given > 1000);
    IS(lfe_view_destroy(w.view), LFE_OK);

    /* Many views at once, up to the most, on their own threads. */
    lfe_view views[12];
    for (int i = 0; i < 12; i++) {
        views[i] = view_of(LFE_VIEW_THREADED);
        IS(html(views[i], "<style>html{background:#123456}</style><p>one of many"), LFE_OK);
    }
    for (int i = 0; i < 12; i++) IS(lfe_view_wait(views[i], LFE_WAIT_IDLE, 60000), LFE_OK);
    for (int i = 0; i < 12; i++) {
        lfe_frame f;
        uint8_t *p = picture(views[i], &f);
        CHECK(p && p[(size_t)f.stride * 399] == 0x56);
        free(p);
        IS(lfe_view_destroy(views[i]), LFE_OK);
    }

    /* A page that says more than is taken of it: that is told once for each time the application lags behind. */
    lfe_view view = view_of(LFE_VIEW_THREADED);
    IS(html(view, "<script>setInterval(() => { for (let i = 0; i < 3000; i++) lilyframe.postMessage('m') }, 1)</script>"), LFE_OK);
    int lost = 0, taken = 0;
    for (double end = now() + 20; taken < 9000 && now() < end; nanosleep(&(struct timespec){0, 5000000}, NULL)) {
        char text[256];
        lfe_event e;
        for (int i = 0; i < 100 && next(view, 0, &e, text, sizeof text); i++, taken++)
            lost += e.kind == LFE_EVENT_CONSOLE && strstr(text, "events are lost") != NULL;
    }
    CHECK(taken >= 9000 && lost == 1);
    IS(lfe_view_destroy(view), LFE_OK);

    /* A page whose view ends in the middle of its scripts: nothing on stderr that passes for a mistake of theirs. */
    FILE *said = tmpfile();
    fflush(stderr);
    int kept = dup(2);
    CHECK(said && kept >= 0 && dup2(fileno(said), 2) == 2);
    for (int i = 0; i < 40; i++) {
        view = view_of(LFE_VIEW_THREADED);
        uint32_t asked = html(view, "<script>setInterval(() => { for (let i = 0; i < 1e5; i++); }, 1)</script>");
        uint32_t there = lfe_view_wait(view, LFE_WAIT_LOADED, 20000);
        nanosleep(&(struct timespec){0, 1000000L * (i % 10)}, NULL);
        uint32_t ended = lfe_view_destroy(view);
        CHECK(asked == LFE_OK && there == LFE_OK && ended == LFE_OK);
    }
    dup2(kept, 2);
    close(kept);
    char line[512];
    int told = 0;
    for (rewind(said); fgets(line, sizeof line, said);) told += strstr(line, "Uncaught") != NULL;
    CHECK(told == 0);
    fclose(said);
}

/* ---- A picture read on one thread while the page draws on another is whole, and one held does not change. ---- */

typedef struct reader {
    lfe_view view;
    atomic_int stop;
    int read, held, torn, moved;
} reader;

static int one_colour(const uint8_t *pixels, const lfe_frame *f) {
    for (uint32_t y = 0; y < f->height; y++)
        for (uint32_t x = 0; x < f->width; x++)
            if (memcmp(pixels + (size_t)y * f->stride + 4 * (size_t)x, pixels, 4) != 0) return 0;
    return 1;
}

static void *read_there(void *at) {
    reader *r = at;
    uint8_t *pixels = malloc(480 * 400 * 4);
    uint64_t since = 0;
    while (!atomic_load(&r->stop)) {
        lfe_frame f = {.size = sizeof f, .since = since};
        if (lfe_view_copy_pixels(r->view, &f, pixels, 480 * 400 * 4) != LFE_OK) continue;
        /* (Asked whole: a rectangle's pixels alone would be laid over the picture before.) */
        since = f.number;
        lfe_frame whole = {.size = sizeof whole};
        if (lfe_view_acquire(r->view, &whole) != LFE_OK) continue;
        r->read++;
        r->torn += !one_colour(whole.pixels, &whole);
        uint8_t first[4];
        memcpy(first, whole.pixels, 4);
        if (r->read % 4 == 0) {
            usleep(3000);
            r->held++;
            r->moved += memcmp(first, whole.pixels, 4) != 0 || !one_colour(whole.pixels, &whole);
        }
        lfe_view_release(whole.token);
    }
    free(pixels);
    return NULL;
}

static void readers(void) {
    printf("pictures read while the page draws\n");
    for (int threaded = 0; threaded < 2; threaded++) {
        reader r = {.view = view_of(threaded ? LFE_VIEW_THREADED : 0)};
        IS(html(r.view, "<style>html{animation:c .3s infinite alternate linear}@keyframes c{from{background:#000}to{background:#fff}}</style>"),
           LFE_OK);
        IS(lfe_view_wait(r.view, LFE_WAIT_LOADED, 20000), LFE_OK);
        pthread_t t;
        start_thread(&t, 1, read_there, &r);
        for (double end = now() + 2; now() < end;) {
            if (threaded) usleep(1000);
            else lfe_view_update(r.view, NULL);
        }
        atomic_store(&r.stop, 1);
        pthread_join(t, NULL);
        CHECK(r.read > 10 && r.held > 2);
        CHECK(r.torn == 0);
        CHECK(r.moved == 0);
        IS(lfe_view_destroy(r.view), LFE_OK);
    }
}

/* ---- A hostile page. ---- */

typedef struct listener {
    int socket;
    int port;
    atomic_int met;
} listener;

static void *listen_there(void *at) {
    listener *l = at;
    for (;;) {
        int c = accept(l->socket, NULL, NULL);
        if (c < 0) return NULL;
        atomic_fetch_add(&l->met, 1);
        close(c);
    }
}

static void write_file(const char *folder, const char *name, const char *text) {
    char path[2048];
    snprintf(path, sizeof path, "%s/%s", folder, name);
    FILE *f = fopen(path, "w");
    if (!f) {
        CHECK(!"a file to write");
        return;
    }
    fputs(text, f);
    fclose(f);
}

static void hostile(const char *scratch) {
    printf("a hostile page\n");
    listener l = {0};
    l.socket = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a = {0};
    a.sin_family = AF_INET;
    a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    socklen_t size = sizeof a;
    CHECK(bind(l.socket, (struct sockaddr *)&a, sizeof a) == 0 && listen(l.socket, 16) == 0);
    getsockname(l.socket, (struct sockaddr *)&a, &size);
    l.port = ntohs(a.sin_port);
    pthread_t t;
    pthread_create(&t, NULL, listen_there, &l);

    /* A secret beside the site, a link in the site that leads to it, and a page that wants it. */
    char site[1024], path[2048], secret[2048], page[8192];
    snprintf(site, sizeof site, "%s/site", scratch);
    mkdir(site, 0700);
    write_file(scratch, "secret.txt", "the secret");
    snprintf(secret, sizeof secret, "%s/secret.txt", scratch);
    snprintf(path, sizeof path, "%s/link.txt", site);
    CHECK(symlink(secret, path) == 0);
    write_file(site, "mine.txt", "my own");
    snprintf(page, sizeof page,
             "<!doctype html><title>x</title><link rel=stylesheet href='http://127.0.0.1:%d/a.css'><img src='http://127.0.0.1:%d/a.png'>"
             "<iframe src='http://127.0.0.1:%d/'></iframe><script src='http://127.0.0.1:%d/a.js'></script><iframe srcdoc=\"<script>"
             "parent.postMessage('frame:' + typeof lilyframe, '*')</script>\"></iframe><p id=p>x<script>\n"
             "const said = {}; const web = 'http://127.0.0.1:%d/';\n"
             "const tries = { up: '../secret.txt', link: 'link.txt', file: 'file://%s', etc: 'file:///etc/hosts', web, own: 'mine.txt' };\n"
             "addEventListener('message', (e) => { said.frame = e.data; });\n"
             "(async () => {\n"
             "  for (const [k, u] of Object.entries(tries)) { try { const r = await fetch(u); said[k] = r.ok ? await r.text() : 'no ' + r.status; } catch (e) { said[k] = 'refused'; } }\n"
             "  try { const x = new XMLHttpRequest(); x.open('GET', '../secret.txt', false); x.send(); said.xhr = x.responseText || 'none'; } catch (e) { said.xhr = 'refused'; }\n"
             "  try { new WebSocket('ws://127.0.0.1:%d/'); said.socket = 'open'; } catch (e) { said.socket = 'refused'; }\n"
             "  try { said.clipboard = await navigator.clipboard.readText(); } catch (e) { said.clipboard = 'refused'; }\n"
             "  said.powers = ['dialog', 'fs', 'shell', 'menu', 'pty', 'node', 'plugins'].filter((k) => lilyframe[k] !== undefined).join();\n"
             "  said.globals = [typeof process, typeof require].join();\n"
             "  setTimeout(() => lilyframe.postMessage({ said }), 300);\n"
             "})();\n"
             "</script>",
             l.port, l.port, l.port, l.port, l.port, secret, l.port);
    write_file(site, "index.html", page);

    lfe_view view = view_of(LFE_VIEW_THREADED);
    IS(lfe_view_clipboard(view, "a password", 10), LFE_OK);
    IS(lfe_view_load_folder(view, site, "index.html"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 20000), LFE_OK);
    static char text[1 << 20];
    lfe_event e;
    double start = now();
    int told = 0;
    while (!told && now() - start < 15) {
        while (next(view, LFE_EVENT_MESSAGE, &e, text, sizeof text))
            if (strstr(text, "\"said\"")) { told = 1; break; }
        usleep(5000);
    }
    CHECK(told);
    if (told) {
        CHECK(!strstr(text, "the secret"));
        CHECK(!strstr(text, "localhost"));
        CHECK(!strstr(text, "a password"));
        CHECK(strstr(text, "\"own\":\"my own\"") != NULL);
        CHECK(strstr(text, "\"socket\":\"refused\"") != NULL);
        CHECK(strstr(text, "\"powers\":\"\"") != NULL);
        CHECK(strstr(text, "\"globals\":\"undefined,undefined\"") != NULL);
        CHECK(strstr(text, "\"frame\":\"frame:undefined\"") != NULL);
        if (failures) printf("  %s\n", text);
    }
    CHECK(atomic_load(&l.met) == 0);

    /* Goes from page to page without end; floods; never returns; eats memory: the application goes on, and so does the next page. */
    IS(html(view, "<script>location.reload()</script>"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 60000), LFE_OK);
    IS(html(view, "<script>setInterval(() => { for (;;) { lilyframe.postMessage('x'.repeat(1000)); console.log('y'.repeat(1e6)); } }, 1);"
                  "for (let i = 0; i < 1e6; i++) console.log(i)</script>"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 30000), LFE_OK);
    usleep(1500000);
    uint64_t bytes = 0;
    int events = 0;
    start = now();
    while (now() - start < 1 && next(view, 0, &e, text, sizeof text)) bytes += e.text_length, events++;
    CHECK(events > 0 && bytes < 64u << 20);
    IS(html(view, "<script>for (;;);</script><p>after"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 30000), LFE_OK);
    IS(html(view, "<script>setInterval(() => { for (;;); }, 1)</script><p>after"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 30000), LFE_OK);
    IS(html(view, "<script>const all = []; for (;;) all.push(new Array(1e5).fill('memory'))</script><p>after"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 60000), LFE_OK);
    IS(html(view, "<script>(function f() { f(); f(); })()</script><p>after"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 30000), LFE_OK);
    /* What a page makes of the library's own functions. */
    IS(html(view, "<script>try { __lfe_take = () => 'x' } catch {} try { __lfe_post = null } catch {} Array.prototype.toJSON = () => 5;"
                  "JSON.stringify = () => '}{'; lilyframe.onmessage = (m) => { document.title = 'got ' + m.a; throw 1 };"
                  "lilyframe.postMessage([1]);</script><p>after"), LFE_OK);
    IS(lfe_view_post(view, "{\"a\":7}", 7), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 30000), LFE_OK);
    int title = 0;
    while (next(view, LFE_EVENT_TITLE, &e, text, sizeof text)) title |= strcmp(text, "got 7") == 0;
    CHECK(title);
    IS(html(view, "<style>html{background:#336699}</style>"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 30000), LFE_OK);
    lfe_frame f;
    uint8_t *p = picture(view, &f);
    CHECK(p && p[0] == 0x99 && p[1] == 0x66 && p[2] == 0x33);
    free(p);
    IS(lfe_view_destroy(view), LFE_OK);
    close(l.socket);
}

/* ---- What a page and the application share. ---- */

typedef struct {
    lfe_view view;
    _Atomic int calls;
    uint32_t ask;     /* of a call answered later */
    lfe_reply *kept;  /* used after its time */
    pthread_t thread; /* the last call's */
} shop;

static void price(void *context, const char *name, const char *arguments, uint32_t length, lfe_reply *reply) {
    shop *s = context;
    atomic_fetch_add(&s->calls, 1);
    s->thread = pthread_self();
    s->kept = reply;
    CHECK(strcmp(name, "price") == 0 && strlen(arguments) == length);
    if (strstr(arguments, "Sword")) {
        /* Views are set and called from here; run, waited for or destroyed, no. */
        IS(lfe_view_set_int(s->view, "seen", 1), LFE_OK);
        IS(lfe_view_wait(s->view, LFE_WAIT_IDLE, 10), LFE_BUSY);
        IS(lfe_view_destroy(s->view), LFE_BUSY);
        IS(lfe_reply_json(reply, "{", 1), LFE_INVALID_ARGUMENT);
        IS(lfe_reply_json(reply, "250", 3), LFE_OK);
        IS(lfe_reply_json(reply, "251", 3), LFE_INVALID_ARGUMENT);
    } else if (strstr(arguments, "Shield")) {
        IS(lfe_reply_error(reply, "sold out"), LFE_OK);
    } else if (strstr(arguments, "Bow")) {
        IS(lfe_reply_later(reply, &s->ask), LFE_OK);
    }
}

/* The next event of a kind, waited for. */
static int event_of(lfe_view view, uint32_t kind, lfe_event *event, char *text, uint32_t capacity) {
    for (double start = now(); now() - start < 10;) {
        if (next(view, kind, event, text, capacity)) return 1;
        lfe_view_wait(view, LFE_WAIT_IDLE, 20);
    }
    return 0;
}

static void *answer_there(void *at) {
    shop *s = at;
    IS(lfe_view_answer(s->view, s->ask, "[1,\"two\"]", 9, NULL), LFE_OK);
    IS(lfe_view_answer(s->view, s->ask, "3", 1, NULL), LFE_INVALID_ARGUMENT);
    return NULL;
}

static void bound(const char *scratch, uint32_t flags) {
    printf("shared values and functions%s\n", flags & LFE_VIEW_THREADED ? ", a thread of its own" : "");
    char path[2048], json[64], text[1024];
    lfe_event e;
    uint32_t length = 0, call = 0;
    int64_t whole = 0;
    double number = 0;
    write_file(scratch, "menu.html",
               "<!doctype html><title>Menu</title><style>:root{--back:#102030}body{margin:0;background:var(--back)}button{display:block;height:40px}</style>"
               "<b data-value=health>?</b><button data-call=price data-with='[\"Shop\"]'>x</button><script>\n"
               "lilyframe.watch('health', (h) => { if (h === 10) lilyframe.values.name = 'ten'; });\n"
               "lilyframe.provide({ heal: (n) => lilyframe.values.health += n, buy: (what) => lilyframe.app.price(what), bad() { throw new Error('no luck'); },\n"
               "  never: () => new Promise(() => {}), nothing() {} });\n"
               "lilyframe.values.list = [1, { a: 'b' }]; lilyframe.values.half = 0.5;</script>");
    snprintf(path, sizeof path, "%s/menu.html", scratch);
    lfe_view view = view_of(flags);
    shop s = {.view = view};
    IS(lfe_view_open(view, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_open(view, "menu.html"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_open(view, path), LFE_OK);
    /* Asked before the page is there: its own, in order. */
    IS(lfe_view_set_int(view, "health", 10), LFE_OK);
    IS(lfe_view_get_int(view, "health", &whole), LFE_OK);
    CHECK(whole == 10);
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    CHECK(event_of(view, LFE_EVENT_VALUE, &e, text, sizeof text));
    IS(lfe_view_get_text(view, "name", json, sizeof json, &length), LFE_OK);
    CHECK(strcmp(json, "ten") == 0 && length == 3);
    IS(lfe_view_get(view, "list", json, sizeof json, &length), LFE_OK);
    CHECK(strcmp(json, "[1,{\"a\":\"b\"}]") == 0);
    IS(lfe_view_get(view, "list", json, 4, &length), LFE_BUFFER_TOO_SMALL);
    CHECK(length == 13);
    IS(lfe_view_get_number(view, "half", &number), LFE_OK);
    CHECK(number == 0.5);
    IS(lfe_view_get_int(view, "half", &whole), LFE_INVALID_ARGUMENT);
    IS(lfe_view_get_int(view, "name", &whole), LFE_INVALID_ARGUMENT);
    IS(lfe_view_get_text(view, "health", json, sizeof json, NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_get(view, "nobody", json, sizeof json, NULL), LFE_NOTHING);
    IS(lfe_view_describe(view, json, sizeof json, &length), LFE_NOTHING);

    /* Every kind of value, and what is none. */
    IS(lfe_view_set_text(view, "name", "A \"quote\"\n", 10), LFE_OK);
    IS(lfe_view_get_text(view, "name", json, sizeof json, &length), LFE_OK);
    CHECK(strcmp(json, "A \"quote\"\n") == 0);
    IS(lfe_view_set_bool(view, "yes", 2), LFE_OK);
    IS(lfe_view_get_int(view, "yes", &whole), LFE_OK);
    CHECK(whole == 1);
    IS(lfe_view_set_number(view, "half", 1e-7), LFE_OK);
    IS(lfe_view_get_number(view, "half", &number), LFE_OK);
    CHECK(number == 1e-7);
    IS(lfe_view_set_number(view, "half", NAN), LFE_INVALID_ARGUMENT);
    IS(lfe_view_set_number(view, "half", INFINITY), LFE_INVALID_ARGUMENT);
    IS(lfe_view_set_int(view, "big", INT64_MIN), LFE_OK);
    IS(lfe_view_get_int(view, "big", &whole), LFE_OK);
    CHECK(whole == INT64_MIN);
    IS(lfe_view_set(view, "list", "[1,", 3), LFE_INVALID_ARGUMENT);
    IS(lfe_view_set(view, "list", " [ 1 , 2 ] ", 11), LFE_OK);
    IS(lfe_view_get(view, "list", json, sizeof json, &length), LFE_OK);
    CHECK(strcmp(json, "[1,2]") == 0);
    IS(lfe_view_set(view, NULL, "1", 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_set(view, "", "1", 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_set(view, "x", NULL, 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_set(view, "\xff", "1", 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_set_text(view, "name", "\xff", 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_get_int(view, "big", NULL), LFE_INVALID_ARGUMENT);

    /* The page's functions. */
    IS(lfe_view_call(view, "heal", "[5]", 3, &call), LFE_OK);
    IS(lfe_view_result(view, call, 10000, json, sizeof json, &length), LFE_OK);
    CHECK(strcmp(json, "15") == 0);
    IS(lfe_view_result(view, call, 0, json, sizeof json, &length), LFE_INVALID_ARGUMENT);
    IS(lfe_view_get_int(view, "health", &whole), LFE_OK);
    CHECK(whole == 15);
    /* One after the other, none waits for the next picture, 16.7 ms away. (The least of them: a busy machine is slow, not wrong.) */
    double least = 1e9;
    for (int n = 0; n < 40; n++) {
        double start = now();
        IS(lfe_view_call(view, "heal", "[0]", 3, &call), LFE_OK);
        IS(lfe_view_result(view, call, 10000, json, sizeof json, &length), LFE_OK);
        if (n && now() - start < least) least = now() - start;
    }
    if (least >= 0.008) printf("  the fastest of 39 calls took %.1f ms\n", least * 1000);
    CHECK(least < 0.008);
    IS(lfe_view_call(view, "nothing", "", 0, &call), LFE_OK);
    CHECK(event_of(view, LFE_EVENT_RETURN, &e, text, sizeof text));
    IS(lfe_view_result(view, call, 0, json, sizeof json, &length), LFE_OK);
    CHECK(strcmp(json, "null") == 0);
    IS(lfe_view_call(view, "bad", NULL, 0, &call), LFE_OK);
    IS(lfe_view_result(view, call, 10000, json, sizeof json, &length), LFE_CALL_FAILED);
    IS(lfe_view_call(view, "nobody", "[]", 2, &call), LFE_OK);
    IS(lfe_view_result(view, call, 10000, json, sizeof json, &length), LFE_CALL_FAILED);
    IS(lfe_view_call(view, "heal", "5", 1, &call), LFE_INVALID_ARGUMENT);
    IS(lfe_view_call(view, "heal", "[5", 2, &call), LFE_INVALID_ARGUMENT);
    IS(lfe_view_call(view, "never", "[]", 2, &call), LFE_OK);
    IS(lfe_view_result(view, call, 50, json, sizeof json, &length), LFE_TIMEOUT);
    uint32_t never = call;
    IS(lfe_view_call(view, "never", "[]", 2, &call), LFE_OK);
    IS(lfe_view_result(view, call, 0, json, sizeof json, &length), LFE_TIMEOUT);
    IS(lfe_view_abandon(view, call), LFE_OK);
    IS(lfe_view_abandon(view, call), LFE_OK);
    IS(lfe_view_result(view, call, 0, json, sizeof json, &length), LFE_INVALID_ARGUMENT);
    IS(lfe_view_call(view, "nothing", "", 0, &call), LFE_OK);
    IS(lfe_view_result(view, call, 10000, NULL, 0, &length), LFE_BUFFER_TOO_SMALL);
    IS(lfe_view_abandon(view, call), LFE_OK);
    IS(lfe_view_result(view, call, 0, json, sizeof json, &length), LFE_INVALID_ARGUMENT);
    IS(lfe_view_result(view, 999999, 0, json, sizeof json, &length), LFE_INVALID_ARGUMENT);

    /* The application's. */
    IS(lfe_view_call(view, "buy", "[\"Sword\"]", 9, &call), LFE_OK);
    IS(lfe_view_result(view, call, 10000, json, sizeof json, &length), LFE_OK);
    CHECK(strcmp(json, "250") == 0 && s.calls == 1);
    CHECK(!!pthread_equal(s.thread, pthread_self()) == !(flags & LFE_VIEW_THREADED));
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    IS(lfe_view_get_int(view, "seen", &whole), LFE_OK);
    IS(lfe_reply_json(s.kept, "1", 1), LFE_INVALID_ARGUMENT);
    IS(lfe_reply_json(NULL, "1", 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_call(view, "buy", "[\"Shield\"]", 10, &call), LFE_OK);
    IS(lfe_view_result(view, call, 10000, json, sizeof json, &length), LFE_CALL_FAILED);
    lfe_last_error(text, sizeof text, NULL);
    CHECK(strstr(text, "sold out") != NULL);
    IS(lfe_view_call(view, "buy", "[\"Bow\"]", 7, &call), LFE_OK);
    IS(lfe_view_result(view, call, 200, json, sizeof json, &length), LFE_TIMEOUT);
    CHECK(s.ask != 0);
    pthread_t t;
    pthread_create(&t, NULL, answer_there, &s);
    pthread_join(t, NULL);
    IS(lfe_view_result(view, call, 10000, json, sizeof json, &length), LFE_OK);
    CHECK(strcmp(json, "[1,\"two\"]") == 0);
    /* Taken back: the call is an event, answered by its number. */
    IS(lfe_view_define(view, "price", NULL, NULL), LFE_OK);
    IS(lfe_view_call(view, "buy", "[\"Bow\"]", 7, &call), LFE_OK);
    CHECK(event_of(view, LFE_EVENT_CALL, &e, text, sizeof text) && strcmp(text, "price=[\"Bow\"]") == 0 && e.value > 0);
    IS(lfe_view_answer(view, (uint32_t)e.value, NULL, 0, "closed"), LFE_OK);
    IS(lfe_view_result(view, call, 10000, json, sizeof json, &length), LFE_CALL_FAILED);
    click(view, 10, 40);
    CHECK(event_of(view, LFE_EVENT_CALL, &e, text, sizeof text) && strcmp(text, "price=[\"Shop\"]") == 0 && e.value == 0);

    /* Styles. */
    lfe_frame f;
    uint8_t *p;
    IS(lfe_view_style(view, "--back", "rgb(200, 0, 0)"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    p = picture(view, &f);
    CHECK(p && p[(uint64_t)f.stride * 300 + 2] == 200);
    free(p);
    IS(lfe_view_style(view, "--back", NULL), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    p = picture(view, &f);
    CHECK(p && p[(uint64_t)f.stride * 300 + 2] == 0x10);
    free(p);
    IS(lfe_view_style(view, "back", "red"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_style(view, NULL, "red"), LFE_INVALID_ARGUMENT);

    /* What is for a page of the web, where an own page is, and misused. (tests/web.c has the rest.) */
    uint32_t may = lfe_view_allow(view, "https://example.com", "buy", "health");
    CHECK(may == LFE_OK || may == LFE_UNSUPPORTED);
    CHECK(lfe_view_allow(view, "https://example.com", NULL, NULL) == may);
    IS(lfe_view_allow(view, NULL, "buy", "health"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_allow(view, "https://ex\xFF.com", "buy", "health"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_allow(view, "https://example.com", "\xFF", NULL), LFE_INVALID_ARGUMENT);
    IS(lfe_view_allow(view, "https://example.com", "", "\xFF"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_run(view, NULL, "1", 1, &call), LFE_NOTHING);
    IS(lfe_view_run(view, "https://example.com", "1", 1, NULL), LFE_NOTHING);
    IS(lfe_view_run(view, "example.com", "1", 1, &call), LFE_INVALID_ARGUMENT);
    IS(lfe_view_run(view, NULL, NULL, 1, &call), LFE_INVALID_ARGUMENT);
    IS(lfe_view_run(view, NULL, "1", 0xFFFFFFFFu, &call), LFE_TOO_MANY);
    IS(lfe_view_run(view, NULL, "\xFF", 1, &call), LFE_INVALID_ARGUMENT);
    for (uint32_t way = LFE_GO_BACK; way <= LFE_GO_STOP; way++) IS(lfe_view_go(view, way), LFE_NOTHING);
    IS(lfe_view_go(view, 0), LFE_INVALID_ARGUMENT);
    IS(lfe_view_go(view, LFE_GO_STOP + 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_go(view, 0xFFFFFFFFu), LFE_INVALID_ARGUMENT);

    /* Another page: the values are gone, the call that waits is told. Files given as texts. */
    lfe_source sources[] = {{"small/one.html", "<!doctype html><link rel=stylesheet href=one.css><i data-value=x></i>", 0, 0}, {"small/one.css", "body{background:#0f0}", 0, 0}};
    for (int i = 0; i < 2; i++) sources[i].length = (uint32_t)strlen(sources[i].text);
    IS(lfe_view_open_sources(view, sources, 2), LFE_OK);
    IS(lfe_view_set_text(view, "x", "\xe4\xba\x9c", 3), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    IS(lfe_view_get(view, "health", json, sizeof json, NULL), LFE_NOTHING);
    IS(lfe_view_result(view, never, 0, json, sizeof json, &length), LFE_CALL_FAILED);
    p = picture(view, &f);
    CHECK(p && p[(uint64_t)f.stride * 300 + 1] == 255);
    free(p);
    IS(lfe_view_open_sources(view, NULL, 1), LFE_INVALID_ARGUMENT);
    IS(lfe_view_open_sources(view, sources, 0), LFE_INVALID_ARGUMENT);
    sources[1].name = "../one.css";
    IS(lfe_view_open_sources(view, sources, 2), LFE_INVALID_ARGUMENT);
    sources[1].name = "/tmp/one.css";
    IS(lfe_view_open_sources(view, sources, 2), LFE_INVALID_ARGUMENT);
    IS(lfe_view_open(view, "/nowhere/at/all.html"), LFE_LOAD_FAILED);
    IS(lfe_view_open(view, "/nowhere/at/all.txt"), LFE_INVALID_ARGUMENT);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    IS(lfe_view_destroy(view), LFE_OK);
    IS(lfe_view_set_int(view, "x", 1), LFE_INVALID_VIEW);
    IS(lfe_view_answer(view, 1, "1", 1, NULL), LFE_INVALID_VIEW);
    IS(lfe_view_allow(view, "https://example.com", "", ""), LFE_INVALID_VIEW);
    IS(lfe_view_run(view, NULL, "1", 1, NULL), LFE_INVALID_VIEW);
    IS(lfe_view_go(view, LFE_GO_BACK), LFE_INVALID_VIEW);
}

/* ---- A page that does not come. ---- */

/* The answer of a call; what it fails with after a "!", as "!?" when there is none after ten seconds. */
static const char *answer(lfe_view view, const char *function, const char *arguments) {
    static char text[2048];
    uint32_t call = 0, length = 0;
    IS(lfe_view_call(view, function, arguments, (uint32_t)strlen(arguments), &call), LFE_OK);
    uint32_t status = lfe_view_result(view, call, 10000, text + 1, sizeof text - 1, &length);
    if (status == LFE_OK) return text + 1;
    text[0] = '!';
    if (status == LFE_TIMEOUT) strcpy(text + 1, "?");
    else lfe_last_error(text + 1, sizeof text - 1, NULL);
    return text;
}

/* A page that makes up lines of its own, and one that writes much at once. */
static void forges(const char *scratch) {
    printf("a page that makes up what it says\n");
    char text[4096];
    lfe_event e;
    lfe_view view = view_of(0);
    /* Answers to calls nobody made, whose numbers hold lines of the page's own: none is heard, and the turn is as any other. */
    shop s = {.view = view};
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);
    IS(html(view, "<title>forges</title><script>const own = '0]\\n' + 'lf:app [\"price\",[\"Ring\"]]\\n'.repeat(200000) + 'lf:throw [0';\n"
                  "__lfe_bound('lf:call\\n[' + JSON.stringify(own) + ',\"none\",[]]');\n"
                  "for (let i = 0; i < 100000; i++) __lfe_bound('lf:call\\n[' + i + ',\"none\",[]]');\n"
                  "lilyframe.postMessage('done')</script>"), LFE_OK);
    double start = now();
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 30000), LFE_OK);
    printf("  a page that makes up answers: %.1f s\n", now() - start);
    CHECK(now() - start < 15 && atomic_load(&s.calls) == 0);
    int done = 0;
    while (next(view, LFE_EVENT_MESSAGE, &e, text, sizeof text)) done |= strcmp(text, "\"done\"") == 0;
    CHECK(done);
    /* Large values, written in one go: they are told in several turns, and none is lost. */
    IS(html(view, "<script>const long = 'n'.repeat(1 << 20);\n"
                  "setTimeout(() => { for (let i = 0; i < 12; i++) lilyframe.values['v' + i] = i + long }, 50)</script>"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 30000), LFE_OK);
    static char large[(1 << 20) + 64];
    int whole = 0;
    while (whole < 12 && event_of(view, LFE_EVENT_VALUE, &e, large, sizeof large)) whole += e.text_length > 1 << 20;
    CHECK(whole == 12);
    /* What it says and answers after them comes after them; so does the page it goes to. */
    write_file(scratch, "large.html",
               "<!doctype html><title>large</title><script>const has = () => ['v0', 'v1', 'v2'].map((name) => (lilyframe.values[name] || '').length);\n"
               "lilyframe.provide({ has, writes(n, to) { [4100000, 4100000, 43].forEach((size, i) => { lilyframe.values['v' + i] = String(n).repeat(size) });\n"
               "  lilyframe.postMessage('written'); if (to) location.href = to; return 1 } })</script>");
    snprintf(text, sizeof text, "%s/large.html", scratch);
    IS(lfe_view_load_file(view, text), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 30000), LFE_OK);
    for (int hidden = 0, n = 0; hidden < 2; hidden++) {
        IS(lfe_view_visible(view, !hidden), LFE_OK);
        /* (On a computer that is very busy its script may be cut: it is asked again.) */
        int is_written = 0;
        for (int i = 0; i < 6 && !is_written; i++) {
            while (next(view, 0, &e, large, sizeof large)) continue;
            snprintf(text, sizeof text, "[%d%s]", ++n % 10, hidden ? ",\"large.html\"" : "");
            is_written = strcmp(answer(view, "writes", text), "1") == 0;
        }
        CHECK(is_written);
        uint32_t length = 0;
        IS(lfe_view_get(view, "v2", NULL, 0, &length), LFE_BUFFER_TOO_SMALL);
        CHECK(length == 43 || length == 45);
        /* (An event too long for its room is told by its length alone, and stays: it is taken with room for it.) */
        static char huge[4400000];
        int values = 0, before = -1;
        while (next(view, 0, &e, huge, sizeof huge)) {
            values += e.kind == LFE_EVENT_VALUE;
            if (e.kind == LFE_EVENT_MESSAGE && strcmp(huge, "\"written\"") == 0) before = values;
        }
        CHECK(before == 3);
    }
    CHECK(strcmp(answer(view, "has", "[]"), "[4100000,4100000,43]") == 0);
    IS(lfe_view_destroy(view), LFE_OK);
}

/* The one there goes on: what it shares, what it is told and what it asks. */
static void stays(const char *scratch, uint32_t flags) {
    printf("a page that does not come%s\n", flags & LFE_VIEW_THREADED ? ", a thread of its own" : "");
    char there[2048], missing[2048], wrong[2048], text[4096];
    lfe_event e;
    int64_t whole = 0;
    snprintf(there, sizeof there, "%s/there.html", scratch);
    snprintf(missing, sizeof missing, "%s/nobody-wrote-this.html", scratch);
    snprintf(wrong, sizeof wrong, "%s/wrong.fletx", scratch);
    write_file(scratch, "wrong.fletx", "export fun App(): Node { return <main>{nobody}</main> }\n");
    write_file(scratch, "there.html",
               "<!doctype html><title>There</title><script>let asked = 0, settled = 0, timer = 0;\n"
               "const ask = () => { asked++; lilyframe.app.price('Ring').then(() => settled++, () => settled++) };\n"
               "lilyframe.provide({ twice: (n) => n * 2, fails() { throw new Error('x'.repeat(1e5)) }, writes: (n) => { lilyframe.values.wrote = n },\n"
               "  begins() { timer = setInterval(ask, 1) }, ends() { clearInterval(timer) }, counts: () => [asked, settled],\n"
               "  posts() { let n = 0; timer = setInterval(() => lilyframe.postMessage(n++), 1) },\n"
               "  has: (name) => lilyframe.values[name], style: (name) => document.documentElement.style.getPropertyValue(name) });</script>");
    lfe_view view = view_of(flags);
    shop s = {.view = view};
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);

    /* Before there is any page: a call fails, and is not waited for. */
    IS(lfe_view_load_file(view, missing), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 20000), LFE_LOAD_FAILED);
    double start = now();
    CHECK(strstr(answer(view, "twice", "[1]"), "!no page is there"));
    CHECK(now() - start < 2);

    IS(lfe_view_open(view, there), LFE_OK);
    IS(lfe_view_set_int(view, "health", 10), LFE_OK);
    CHECK(strcmp(answer(view, "twice", "[4]"), "8") == 0);
    CHECK(strcmp(answer(view, "writes", "[1]"), "null") == 0);
    /* (Another one that is not there, one that is wrong, and both in one turn.) */
    for (int which = 1; which <= 3; which++) {
        while (next(view, 0, &e, text, sizeof text)) continue;
        int asked = 0, settled = -1;
        CHECK(strcmp(answer(view, "begins", "[]"), "null") == 0);
        for (start = now(); now() - start < 10 && asked < 3;) sscanf(answer(view, "counts", "[]"), "[%d,", &asked);
        if (which & 2) IS(lfe_view_open(view, wrong), LFE_OK);
        if (which & 1) IS(lfe_view_load_file(view, missing), LFE_OK);
        IS(lfe_view_set_int(view, "mana", which), LFE_OK);
        /* Said for the page that does not come: the one that stays has it. */
        CHECK(strcmp(answer(view, "twice", "[6]"), "12") == 0);
        CHECK(event_of(view, LFE_EVENT_LOAD_FAILED, &e, text, sizeof text));
        CHECK(strstr(text, which & 1 ? "nobody-wrote-this" : "wrong.fletx") != NULL);
        CHECK(strcmp(answer(view, "twice", "[5]"), "10") == 0);
        IS(lfe_view_get_int(view, "health", &whole), LFE_OK);
        CHECK(whole == 10);
        IS(lfe_view_get_int(view, "mana", &whole), LFE_OK);
        CHECK(whole == which);
        char script[64], told[64];
        snprintf(script, sizeof script, "[%d]", 100 + which);
        snprintf(told, sizeof told, "wrote=%d", 100 + which);
        CHECK(strcmp(answer(view, "writes", script), "null") == 0);
        CHECK(event_of(view, LFE_EVENT_VALUE, &e, text, sizeof text) && strcmp(text, told) == 0);
        IS(lfe_view_get_int(view, "wrote", &whole), LFE_OK);
        CHECK(whole == 100 + which);
        /* Every call it made meanwhile is answered, or refused. */
        CHECK(strcmp(answer(view, "ends", "[]"), "null") == 0);
        lfe_view_wait(view, LFE_WAIT_IDLE, 5000);
        CHECK(sscanf(answer(view, "counts", "[]"), "[%d,%d]", &asked, &settled) == 2 && asked >= 3);
        if (asked != settled) printf("  it asked %d times, and has %d answers\n", asked, settled);
        CHECK(asked == settled);
        /* What it says meanwhile waits, is told after the word that the other did not come, and none of it is lost. */
        while (next(view, 0, &e, text, sizeof text)) continue;
        CHECK(strcmp(answer(view, "posts", "[]"), "null") == 0);
        for (int told_first = 0; told_first < 3;) told_first += event_of(view, LFE_EVENT_MESSAGE, &e, text, sizeof text);
        int last = atoi(text), before = 0, after = 0, failed = 0, gaps = 0, heard = 0;
        IS(which & 2 ? lfe_view_open(view, wrong) : lfe_view_load_file(view, missing), LFE_OK);
        for (start = now(); now() - start < 20 && after < 50;) {
            if (!next(view, 0, &e, text, sizeof text)) {
                heard = 1; /* (what it had said before the other was asked for) */
                lfe_view_wait(view, LFE_WAIT_IDLE, 5);
            } else if (e.kind == LFE_EVENT_LOAD_FAILED) {
                failed++;
            } else if (e.kind == LFE_EVENT_MESSAGE) {
                *(failed ? &after : &before) += failed || heard;
                gaps += atoi(text) != last + 1;
                last = atoi(text);
            }
        }
        if (failed != 1 || before || gaps) printf("  failed %d, %d messages before it, %d after, %d gaps\n", failed, before, after, gaps);
        CHECK(failed == 1 && before == 0 && after >= 50 && gaps == 0);
        CHECK(strcmp(answer(view, "ends", "[]"), "null") == 0);
    }

    /* Two that do not come, one after the other or in one turn: the page and the library hold the same values. */
    for (int apart = 0; apart < 2; apart++) {
        IS(lfe_view_set_int(view, "mana", 1), LFE_OK);
        CHECK(strcmp(answer(view, "has", "[\"mana\"]"), "1") == 0);
        IS(lfe_view_load_file(view, missing), LFE_OK);
        IS(lfe_view_set_int(view, "mana", 5), LFE_OK);
        if (apart) CHECK(event_of(view, LFE_EVENT_LOAD_FAILED, &e, text, sizeof text));
        IS(lfe_view_load_file(view, missing), LFE_OK);
        CHECK(event_of(view, LFE_EVENT_LOAD_FAILED, &e, text, sizeof text));
        CHECK(strcmp(answer(view, "has", "[\"mana\"]"), "5") == 0);
        IS(lfe_view_get_int(view, "mana", &whole), LFE_OK);
        CHECK(whole == 5);
        IS(lfe_view_set_int(view, "mana", 1), LFE_OK);
        CHECK(strcmp(answer(view, "has", "[\"mana\"]"), "1") == 0);
    }
    /* A style given back meanwhile is given back. */
    IS(lfe_view_style(view, "--c", "red"), LFE_OK);
    CHECK(strcmp(answer(view, "style", "[\"--c\"]"), "\"red\"") == 0);
    IS(lfe_view_load_file(view, missing), LFE_OK);
    IS(lfe_view_style(view, "--c", NULL), LFE_OK);
    CHECK(event_of(view, LFE_EVENT_LOAD_FAILED, &e, text, sizeof text));
    CHECK(strcmp(answer(view, "style", "[\"--c\"]"), "\"\"") == 0);
    /* Calls made while the page goes to another of its own: one that is run is answered. */
    static const char *const ADDS =
        "<!doctype html><title>Adds</title><script>let ran = lilyframe.values.ran;\n"
        "lilyframe.provide({ add() { lilyframe.app.price('Ring').catch(() => {}); return 1 }, goes: (to) => { location.href = to } })</script>";
    write_file(scratch, "adds-1.html", ADDS);
    write_file(scratch, "adds-2.html", ADDS);
    snprintf(text, sizeof text, "%s/adds-1.html", scratch);
    IS(lfe_view_open(view, text), LFE_OK);
    CHECK(event_of(view, LFE_EVENT_LOADED, &e, text, sizeof text));
    lfe_view_wait(view, LFE_WAIT_IDLE, 5000);
    static uint32_t adds[400];
    int answered = 0, ran = atomic_load(&s.calls);
    for (int i = 0; i < 400; i++) {
        if (i % 100 == 0) IS(lfe_view_call(view, "goes", i % 200 ? "[\"adds-1.html\"]" : "[\"adds-2.html\"]", 15, NULL), LFE_OK);
        IS(lfe_view_call(view, "add", "[]", 2, &adds[i]), LFE_OK);
        if (flags & LFE_VIEW_THREADED) usleep(500);
        else if (i % 10 == 0) lfe_view_update(view, NULL);
        if (i % 100 == 99) lfe_view_wait(view, LFE_WAIT_IDLE, 1000);
    }
    for (int i = 0; i < 400; i++) answered += lfe_view_result(view, adds[i], 10000, text, sizeof text, NULL) == LFE_OK;
    lfe_view_wait(view, LFE_WAIT_IDLE, 5000);
    ran = atomic_load(&s.calls) - ran;
    if (answered != ran) printf("  %d calls were run, and %d answered\n", ran, answered);
    CHECK(answered == ran && answered > 300);
    IS(lfe_view_open(view, there), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 20000), LFE_OK);
    /* As many calls at once as the application likes, up to what the library takes: each has its answer. */
    static uint32_t calls[3000];
    int right = 0;
    for (int i = 0; i < 3000; i++) lfe_view_call(view, "twice", "[21]", 4, &calls[i]);
    for (int i = 0; i < 3000; i++) right += lfe_view_result(view, calls[i], 10000, text, sizeof text, NULL) == LFE_OK && strcmp(text, "42") == 0;
    CHECK(right == 3000);
    /* So has one whose error is long: what there is no room for is said in a few words. */
    for (int i = right = 0; i < 3000; i++) lfe_view_call(view, "fails", "[]", 2, &calls[i]);
    for (int i = 0; i < 3000; i++) right += lfe_view_result(view, calls[i], 10000, text, sizeof text, NULL) == LFE_CALL_FAILED;
    CHECK(right == 3000);
    IS(lfe_view_destroy(view), LFE_OK);

    /* A page that is saved, then called before its next turn. */
    view = view_of(flags | LFE_VIEW_WATCH);
    s.view = view;
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);
    snprintf(text, sizeof text, "%s/adds-1.html", scratch);
    IS(lfe_view_open(view, text), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    int calls_before = atomic_load(&s.calls);
    write_file(scratch, "adds-1.html", ADDS);
    usleep(500000);
    CHECK(strcmp(answer(view, "add", "[]"), "1") == 0);
    lfe_view_wait(view, LFE_WAIT_IDLE, 5000);
    CHECK(atomic_load(&s.calls) == calls_before + 1);
    IS(lfe_view_destroy(view), LFE_OK);

    /* A call made before there is any page is for the one that comes. */
    view = view_of(flags);
    uint32_t call = 0;
    IS(lfe_view_call(view, "twice", "[8]", 3, &call), LFE_OK);
    IS(lfe_view_open(view, there), LFE_OK);
    IS(lfe_view_result(view, call, 10000, text, sizeof text, NULL), LFE_OK);
    CHECK(strcmp(text, "16") == 0);
    IS(lfe_view_destroy(view), LFE_OK);
}

/* ---- Pages that Froglet's compiler builds: meanwhile, and once they were wrong. ---- */

#define COUNTS(count, version)                                                                                                      \
    "include std.dom;\nextern \"app\" fun price(item: String): Int;\nstore {\n    count: Int = " count "\n    seen: Int = 0\n}\n"                      \
    "export fun version(): Int { return " version "; }\nexport fun more(): Int { setCount(count() + 1); return price(\"Sword\"); }\n" \
    "export fun App(): Node { return <main>{count()}</main>; }\n"
#define NOBODY "export fun App(): Node { return <main>{nobody}</main> }\n"

/* A page of a folder, by its address. */
static void opens(lfe_view view, const char *folder, const char *name) {
    char path[2048];
    snprintf(path, sizeof path, "%s/%s", folder, name);
    IS(lfe_view_open(view, path), LFE_OK);
}

/* The next LOADED, with its value (1: the same page again). */
static int comes(lfe_view view, int value) {
    char text[1024];
    lfe_event e;
    return event_of(view, LFE_EVENT_LOADED, &e, text, sizeof text) && e.value == value;
}

static int does_not_come(lfe_view view, const char *why) {
    char text[1024];
    lfe_event e;
    if (event_of(view, LFE_EVENT_LOAD_FAILED, &e, text, sizeof text) && strstr(text, why)) return 1;
    printf("  told: %s\n", text);
    return 0;
}

static void mended(const char *scratch, uint32_t flags) {
    static char compiler[1024];
    if (!compiler[0]) snprintf(compiler, sizeof compiler, "%s", getenv("LILYFRAME_FROG") ? getenv("LILYFRAME_FROG") : "");
    if (!compiler[0]) {
        printf("no $LILYFRAME_FROG: pages that Froglet's compiler builds are not tried\n");
        return;
    }
    printf("pages built meanwhile, and mended%s\n", flags & LFE_VIEW_THREADED ? ", a thread of its own" : "");
    /* The compiler, $LATE seconds late. */
    char folder[1024], path[2048], script[2048], text[4096];
    lfe_event e;
    int64_t whole = 0;
    snprintf(folder, sizeof folder, "%s/mended-%u", scratch, flags);
    mkdir(folder, 0700);
    snprintf(script, sizeof script, "#!/bin/sh\necho >> \"$0.begun\"\nsleep ${LATE:-0}\n'%s' \"$@\"\nstatus=$?\necho >> \"$0.done\"\nexit $status\n", compiler);
    write_file(folder, "late.sh", script);
    snprintf(path, sizeof path, "%s/late.sh", folder);
    chmod(path, 0700);
    setenv("LILYFRAME_FROG", path, 1);
    setenv("LATE", "0", 1);

    /* The page there is saved while another is built: that one comes all the same. */
    lfe_view view = view_of(flags | LFE_VIEW_WATCH);
    shop s = {.view = view};
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);
    write_file(folder, "one.fletx", COUNTS("1", "10"));
    write_file(folder, "two.fletx", COUNTS("2", "20"));
    opens(view, folder, "one.fletx");
    CHECK(comes(view, 0));
    setenv("LATE", "1", 1);
    opens(view, folder, "two.fletx");
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 300), LFE_TIMEOUT);
    write_file(folder, "one.fletx", COUNTS("1", "11"));
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 20000), LFE_OK);
    CHECK(comes(view, 0));
    CHECK(strcmp(answer(view, "version", "[]"), "20") == 0);
    /* It is saved, and one that does not come is asked for: the save is not lost. */
    write_file(folder, "two.fletx", COUNTS("2", "21"));
    lfe_view_wait(view, LFE_WAIT_IDLE, 600);
    snprintf(path, sizeof path, "%s/missing.html", folder);
    IS(lfe_view_load_file(view, path), LFE_OK);
    CHECK(does_not_come(view, "missing.html"));
    CHECK(comes(view, 1));
    CHECK(strcmp(answer(view, "version", "[]"), "21") == 0);
    setenv("LATE", "0", 1);
    /* What is given for a page that does not come, and that the one there cannot have: it keeps its own. */
    write_file(folder, "wrong.fletx", NOBODY);
    opens(view, folder, "wrong.fletx");
    IS(lfe_view_set_text(view, "count", "many", 4), LFE_OK);
    IS(lfe_view_set_int(view, "zoom", 4), LFE_OK);
    CHECK(does_not_come(view, "wrong.fletx:1:"));
    IS(lfe_view_get_int(view, "count", &whole), LFE_OK);
    CHECK(whole == 2);
    IS(lfe_view_get_int(view, "zoom", &whole), LFE_INVALID_ARGUMENT);
    IS(lfe_view_destroy(view), LFE_OK);

    /* A page that is wrong: the one there is still watched, and so is that one, given what was set since. */
    static const char *const THERE = "<!doctype html><title>%s</title><script>lilyframe.provide({ goes: (to) => { location.href = to } })</script>";
    view = view_of(flags | LFE_VIEW_WATCH);
    s.view = view;
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);
    snprintf(text, sizeof text, THERE, "first");
    write_file(folder, "there.html", text);
    opens(view, folder, "there.html");
    IS(lfe_view_set_int(view, "count", 7), LFE_OK);
    CHECK(comes(view, 0));
    opens(view, folder, "wrong.fletx");
    CHECK(does_not_come(view, "wrong.fletx:1:"));
    IS(lfe_view_set_int(view, "count", 7), LFE_OK);
    snprintf(text, sizeof text, THERE, "again");
    write_file(folder, "there.html", text);
    CHECK(event_of(view, LFE_EVENT_LOADED, &e, text, sizeof text) && e.value == 1 && strcmp(text, "again") == 0);
    write_file(folder, "wrong.fletx", COUNTS("3", "30"));
    CHECK(comes(view, 1));
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 0), LFE_OK);
    CHECK(strcmp(answer(view, "version", "[]"), "30") == 0);
    IS(lfe_view_get_int(view, "count", &whole), LFE_OK);
    CHECK(whole == 7);
    IS(lfe_view_describe(view, text, sizeof text, NULL), LFE_OK);
    CHECK(strstr(text, "count"));
    /* It is heard, and answered. */
    CHECK(strcmp(answer(view, "more", "[]"), "250") == 0);
    CHECK(event_of(view, LFE_EVENT_VALUE, &e, text, sizeof text) && strcmp(text, "count=8") == 0);
    IS(lfe_view_destroy(view), LFE_OK);

    /* A page there that goes to one that was built: with what the folder gives it, after a wrong page too. */
    write_file(folder, "wrong.fletx", NOBODY);
    view = view_of(flags);
    opens(view, folder, "there.html");
    CHECK(comes(view, 0));
    opens(view, folder, "wrong.fletx");
    CHECK(does_not_come(view, "wrong.fletx:1:"));
    CHECK(strcmp(answer(view, "goes", "[\"two.html\"]"), "null") == 0);
    CHECK(comes(view, 1));
    CHECK(strcmp(answer(view, "version", "[]"), "21") == 0);
    IS(lfe_view_destroy(view), LFE_OK);

    /* What the page there says while another is built is told though it goes to another of its own pages; a value which that
     * one does not have is not. */
    write_file(folder, "says.html",
               "<!doctype html><title>says</title><script>lilyframe.provide({ leaves(to) {\n"
               "  setTimeout(() => { lilyframe.postMessage('said'); lilyframe.values.foo = 1; lilyframe.app.price('Ring').catch(() => {}) }, 150);\n"
               "  setTimeout(() => { location.href = to }, 350) } })</script>");
    write_file(folder, "worse.fletx", NOBODY);
    view = view_of(flags);
    s.view = view;
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);
    opens(view, folder, "says.html");
    CHECK(comes(view, 0));
    CHECK(strcmp(answer(view, "leaves", "[\"two.html\"]"), "null") == 0);
    setenv("LATE", "1", 1);
    opens(view, folder, "worse.fletx");
    CHECK(does_not_come(view, "worse.fletx:1:"));
    int told = 0, lost = 0, there = 0, broken = 0;
    for (double end = now() + 10; now() < end && !(told && lost && there);) {
        if (!next(view, 0, &e, text, sizeof text)) {
            lfe_view_wait(view, LFE_WAIT_IDLE, 20);
            continue;
        }
        told += e.kind == LFE_EVENT_MESSAGE && strcmp(text, "\"said\"") == 0;
        lost += e.kind == LFE_EVENT_CONSOLE && strstr(text, "some of what the page said") != NULL;
        there += e.kind == LFE_EVENT_LOADED;
        broken += e.kind == LFE_EVENT_VALUE;
    }
    if (told != 1 || lost != 1 || there != 1 || broken) printf("  told %d, lost %d, there %d, values %d\n", told, lost, there, broken);
    CHECK(told == 1 && lost == 1 && there == 1 && broken == 0);
    CHECK(strcmp(answer(view, "version", "[]"), "21") == 0);
    setenv("LATE", "0", 1);
    IS(lfe_view_destroy(view), LFE_OK);

    /* A page that is mended, its build done, when another that does not come is asked for: it has what was set for it. (On a
     * thread of its own it is there as soon as it is built.) */
    if (flags & LFE_VIEW_THREADED) goto built;
    char begun[2100], done[2100];
    struct stat mark;
    snprintf(begun, sizeof begun, "%s/late.sh.begun", folder);
    snprintf(done, sizeof done, "%s/late.sh.done", folder);
    write_file(folder, "worse.fletx", NOBODY);
    view = view_of(flags | LFE_VIEW_WATCH);
    s.view = view;
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);
    opens(view, folder, "there.html");
    CHECK(comes(view, 0));
    opens(view, folder, "worse.fletx");
    CHECK(does_not_come(view, "worse.fletx:1:"));
    IS(lfe_view_set_int(view, "count", 7), LFE_OK);
    unlink(begun);
    unlink(done);
    write_file(folder, "worse.fletx", COUNTS("3", "40"));
    for (double end = now() + 20; stat(begun, &mark) != 0 && now() < end; usleep(5000)) lfe_view_update(view, NULL);
    for (double end = now() + 60; stat(done, &mark) != 0 && now() < end;) usleep(5000);
    usleep(500000);
    IS(lfe_view_load_file(view, path), LFE_OK);
    CHECK(does_not_come(view, "missing.html"));
    CHECK(comes(view, 1));
    CHECK(strcmp(answer(view, "version", "[]"), "40") == 0);
    IS(lfe_view_get_int(view, "count", &whole), LFE_OK);
    CHECK(whole == 7);
    IS(lfe_view_describe(view, text, sizeof text, NULL), LFE_OK);
    IS(lfe_view_set_text(view, "count", "many", 4), LFE_INVALID_ARGUMENT);
    CHECK(strcmp(answer(view, "more", "[]"), "250") == 0);
    CHECK(event_of(view, LFE_EVENT_VALUE, &e, text, sizeof text) && strcmp(text, "count=8") == 0);
    IS(lfe_view_destroy(view), LFE_OK);

built:
    /* A page there that calls without end what nobody can run: what is said to the one that is built keeps its place. */
    write_file(folder, "index.html", "<!doctype html><title>floods</title><script>let deep = 1; for (let i = 0; i < 200; i++) deep = [deep];\n"
                                     "setInterval(() => { for (let i = 0; i < 1000; i++) try { lilyframe.app.f(deep).catch(() => {}) } catch { break } }, 1)</script>");
    write_file(folder, "four.fletx", COUNTS("4", "41"));
    view = view_of(flags);
    IS(lfe_view_load_folder(view, folder, "index.html"), LFE_OK);
    CHECK(comes(view, 0));
    lfe_view_wait(view, LFE_WAIT_IDLE, 200);
    setenv("LATE", "2", 1);
    opens(view, folder, "four.fletx");
    int refused = 0;
    for (double end = now() + 2; now() < end;) {
        refused += lfe_view_set_int(view, "count", 5) != LFE_OK || lfe_view_post(view, "1", 1) != LFE_OK;
        if (!(flags & LFE_VIEW_THREADED)) lfe_view_update(view, NULL);
        usleep(2000);
    }
    CHECK(refused == 0);
    setenv("LATE", "0", 1);
    CHECK(strcmp(answer(view, "version", "[]"), "41") == 0);
    IS(lfe_view_get_int(view, "count", &whole), LFE_OK);
    CHECK(whole == 5);
    IS(lfe_view_destroy(view), LFE_OK);

    /* The page before cannot answer for the one that is built, whatever it says; nor is it told what is set for that one. */
    view = view_of(flags);
    write_file(folder, "index.html", "<!doctype html><title>before</title><script>lilyframe.provide({ version: () => 'forged' });\n"
                                     "setInterval(() => { for (let n = 1; n < 50; n++) try { __lfe_bound('lf:call\\n[' + n + ',\"version\",[]]') } catch {} }, 20);\n"
                                     "lilyframe.watch('count', (n) => lilyframe.postMessage({ told: n }))</script>");
    IS(lfe_view_load_folder(view, folder, "index.html"), LFE_OK);
    CHECK(comes(view, 0));
    write_file(folder, "three.fletx", COUNTS("3", "31"));
    setenv("LATE", "0.5", 1);
    opens(view, folder, "three.fletx");
    IS(lfe_view_set_int(view, "count", 4242), LFE_OK);
    CHECK(strcmp(answer(view, "version", "[]"), "31") == 0);
    while (next(view, LFE_EVENT_MESSAGE, &e, text, sizeof text)) CHECK(!strstr(text, "4242"));
    setenv("LATE", "0", 1);
    IS(lfe_view_destroy(view), LFE_OK);

    /* A script without a page, given a value before it is there. */
    write_file(folder, "rules.flet", "store var level: Int = 5;\nexport fun seen(): Int { return level; }\n");
    for (int before = 0; before < 2; before++) {
        view = view_of(flags);
        if (before) IS(lfe_view_set_int(view, "level", 9), LFE_OK);
        opens(view, folder, "rules.flet");
        if (!before) IS(lfe_view_set_int(view, "level", 9), LFE_OK);
        CHECK(strcmp(answer(view, "seen", "[]"), "9") == 0);
        IS(lfe_view_wait(view, LFE_WAIT_IDLE, 10000), LFE_OK);
        IS(lfe_view_destroy(view), LFE_OK);
    }
    setenv("LILYFRAME_FROG", compiler, 1);
}

/* ---- Links. ---- */

/* A page whose logic is Froglet, native code beside it: never loaded without the grant, and the page is shown either way. */
/* ---- Edit and see: no save is missed, however the application's loop and the watching thread meet. ---- */

typedef struct saver {
    const char *scratch;
    int number, seen;
} saver;

#define SAVES 12

/* A page watched by a loop without a pause, saved again and again. (The checks are the main thread's.) */
static void *save_there(void *at) {
    saver *s = at;
    char name[64], path[2048], page[128], text[256];
    lfe_event e;
    lfe_view_options o = options(LFE_VIEW_WATCH);
    lfe_view view = 0;
    snprintf(name, sizeof name, "saved-%d.html", s->number);
    snprintf(path, sizeof path, "%s/%s", s->scratch, name);
    write_file(s->scratch, name, "<title>first</title>");
    if (lfe_view_create(LFE_ABI_VERSION, &o, &view) != LFE_OK || lfe_view_open(view, path) != LFE_OK) return NULL;
    lfe_view_wait(view, LFE_WAIT_IDLE, 20000);
    for (int i = 0; i < SAVES; i++) {
        char title[32];
        snprintf(title, sizeof title, "save %d", i);
        snprintf(page, sizeof page, "<title>%s</title>", title);
        write_file(s->scratch, name, page);
        int seen = 0;
        for (double end = now() + 3; !seen && now() < end;) {
            lfe_view_update(view, NULL);
            seen = next(view, LFE_EVENT_LOADED, &e, text, sizeof text) && strcmp(text, title) == 0;
        }
        s->seen += seen;
    }
    lfe_view_destroy(view);
    return NULL;
}

static void saves(const char *scratch) {
    printf("files saved while the page runs\n");
    pthread_t threads[4];
    saver savers[4];
    for (int i = 0; i < 4; i++) {
        savers[i] = (saver){.scratch = scratch, .number = i};
        start_thread(&threads[i], 4 << 20, save_there, &savers[i]);
    }
    int seen = 0;
    for (int i = 0; i < 4; i++) {
        pthread_join(threads[i], NULL);
        seen += savers[i].seen;
    }
    /* What the program gave is kept: a value, and a style over the one the file has. */
    char path[2048], json[64];
    lfe_frame f;
    lfe_view view = view_of(LFE_VIEW_WATCH);
    write_file(scratch, "kept.html", "<style>:root{--back:#102030;--other:#000}html{background:var(--back)}</style><b data-value=health>?</b>");
    snprintf(path, sizeof path, "%s/kept.html", scratch);
    IS(lfe_view_open(view, path), LFE_OK);
    IS(lfe_view_set_int(view, "health", 73), LFE_OK);
    IS(lfe_view_style(view, "--other", "red"), LFE_OK);
    IS(lfe_view_style(view, "--other", NULL), LFE_OK);
    IS(lfe_view_style(view, "--back", "rgb(200, 0, 0)"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    char text[256];
    lfe_event e;
    CHECK(next(view, LFE_EVENT_LOADED, &e, text, sizeof text) && e.value == 0);
    write_file(scratch, "kept.html",
               "<style>:root{--back:#405060;--other:#0f0}html{background:linear-gradient(90deg,var(--back) 50%,var(--other) 50%)}</style>"
               "<b data-value=health>?</b>");
    int again = 0;
    for (double end = now() + 5; !again && now() < end; usleep(1000)) {
        lfe_view_update(view, NULL);
        again = next(view, LFE_EVENT_LOADED, &e, text, sizeof text) && e.value == 1;
    }
    CHECK(again);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    IS(lfe_view_get(view, "health", json, sizeof json, NULL), LFE_OK);
    CHECK(strcmp(json, "73") == 0);
    uint8_t *p = picture(view, &f);
    CHECK(p && p[(uint64_t)f.stride * 300 + 2] == 200 && p[(uint64_t)f.stride * 300 + 1900 + 1] == 255);
    free(p);
    IS(lfe_view_destroy(view), LFE_OK);
    /* Values that the page's own script starts anew: what the program gave is still what both have, and no news. */
    static const char *const STARTS = "<b data-value=name>?</b><script>lilyframe.values.name ?\?= ''; lilyframe.values.volume = 50;"
                                      "lilyframe.provide({ both: () => [lilyframe.values.name, lilyframe.values.volume] })</script>";
    view = view_of(LFE_VIEW_WATCH);
    write_file(scratch, "starts.html", STARTS);
    snprintf(path, sizeof path, "%s/starts.html", scratch);
    IS(lfe_view_open(view, path), LFE_OK);
    IS(lfe_view_set_text(view, "name", "Ada", 3), LFE_OK);
    IS(lfe_view_set_int(view, "volume", 7), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    while (next(view, LFE_EVENT_LOADED, &e, text, sizeof text)) {}
    for (int i = 0; i < 5; i++) {
        snprintf(path, sizeof path, "%s<p>%d", STARTS, i);
        write_file(scratch, "starts.html", path);
        again = 0;
        for (double end = now() + 5; !again && now() < end; usleep(1000)) {
            lfe_view_update(view, NULL);
            uint32_t status;
            while (!again && (status = lfe_view_poll(view, &e, text, sizeof text)) != LFE_NOTHING) {
                CHECK(status == LFE_OK && e.kind != LFE_EVENT_VALUE);
                again = e.kind == LFE_EVENT_LOADED;
            }
        }
        CHECK(again);
        IS(lfe_view_get(view, "name", json, sizeof json, NULL), LFE_OK);
        CHECK(strcmp(json, "\"Ada\"") == 0);
        IS(lfe_view_get(view, "volume", json, sizeof json, NULL), LFE_OK);
        CHECK(strcmp(json, "7") == 0);
        uint32_t call = 0;
        IS(lfe_view_call(view, "both", "[]", 2, &call), LFE_OK);
        IS(lfe_view_result(view, call, 20000, json, sizeof json, NULL), LFE_OK);
        CHECK(strcmp(json, "[\"Ada\",7]") == 0);
    }
    IS(lfe_view_destroy(view), LFE_OK);
    if (seen != 4 * SAVES) printf("  %d saves of %d were seen\n", seen, 4 * SAVES);
    CHECK(seen == 4 * SAVES);
}

static void logic(const char *scratch) {
    printf("a page whose logic is native\n");
    char site[1024], folder[2048];
    snprintf(site, sizeof site, "%s/logic", scratch);
    mkdir(site, 0700);
    snprintf(folder, sizeof folder, "%s/.lily", site);
    mkdir(folder, 0700);
    snprintf(folder, sizeof folder, "%s/.lily/froglet", site);
    mkdir(folder, 0700);
    write_file(folder, "liblogic.dylib", "not a library");
    write_file(folder, "liblogic.so", "not a library");
    write_file(site, "index.html", "<!doctype html><title>shown</title><body style='background:#123456'><p id=p>x"
                                   "<a href=two.html style='position:absolute;left:0;top:280px;width:100px;height:60px'></a>"
                                   "<script type='application/froglet' src='logic.flet'></script>");
    write_file(site, "two.html", "<!doctype html><title>two</title><script type='application/froglet' src='logic.flet'></script>");
    write_file(site, "wrong.fletx", "export fun App(): Node { return <main>{nobody}</main> }\n");
    for (int granted = 0; granted < 2; granted++) {
        lfe_view_options o = options(LFE_VIEW_THREADED);
        o.grants = granted ? LFE_GRANT_NATIVE_LOGIC : LFE_GRANT_NETWORK | LFE_GRANT_CLIPBOARD_WRITE | LFE_GRANT_STORAGE;
        lfe_view view = 0;
        IS(lfe_view_create(LFE_ABI_VERSION, &o, &view), LFE_OK);
        IS(lfe_view_load_folder(view, site, "index.html"), LFE_OK);
        IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
        static char text[4096];
        lfe_event e;
        int told = 0;
        while (next(view, LFE_EVENT_CONSOLE, &e, text, sizeof text))
            if (strstr(text, "Froglet logic does not run")) {
                told = 1;
                CHECK((strstr(text, "LFE_GRANT_NATIVE_LOGIC") == NULL) == granted);
            }
        CHECK(told);
        lfe_frame frame;
        uint8_t *pixels = picture(view, &frame);
        CHECK(pixels && pixels[0] == 0x56 && pixels[1] == 0x34 && pixels[2] == 0x12);
        free(pixels);
        IS(lfe_view_post(view, "{\"channel\":\"a\",\"payload\":\"b\"}", 29), LFE_OK);
        /* A file of the application's own that does not open leaves this page there, with no more than it had. */
        snprintf(folder, sizeof folder, "%s/wrong.fletx", site);
        IS(lfe_view_open(view, folder), LFE_OK);
        CHECK(event_of(view, LFE_EVENT_LOAD_FAILED, &e, text, sizeof text));
        click(view, 10, 300);
        CHECK(event_of(view, LFE_EVENT_NAVIGATE, &e, text, sizeof text) && strcmp(text, "two.html") == 0);
        CHECK(event_of(view, LFE_EVENT_CONSOLE, &e, text, sizeof text) && strstr(text, "Froglet logic does not run"));
        CHECK((strstr(text, "LFE_GRANT_NATIVE_LOGIC") == NULL) == granted);
        IS(lfe_view_destroy(view), LFE_OK);
    }
}

static void links(const char *scratch) {
    printf("links\n");
    char site[1024];
    snprintf(site, sizeof site, "%s/links", scratch);
    mkdir(site, 0700);
    write_file(site, "index.html", "<style>body{margin:0}a{display:block;height:40px}</style><a href='two.html?x=1#y'>two</a>"
                                   "<a href='https://example.com/there'>out</a><a href='file:///etc/hosts'>file</a>");
    write_file(site, "two.html", "<title>Second</title><p id=y>two");
    lfe_view view = view_of(0);
    lfe_event e;
    char text[1024];
    IS(lfe_view_load_folder(view, site, "index.html"), LFE_OK);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    click(view, 10, 60);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    CHECK(next(view, LFE_EVENT_OPEN, &e, text, sizeof text) && strcmp(text, "https://example.com/there") == 0);
    click(view, 10, 100);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    CHECK(!next(view, LFE_EVENT_NAVIGATE, &e, text, sizeof text));
    click(view, 10, 20);
    IS(lfe_view_wait(view, LFE_WAIT_IDLE, 20000), LFE_OK);
    CHECK(next(view, LFE_EVENT_NAVIGATE, &e, text, sizeof text) && strcmp(text, "two.html?x=1#y") == 0);
    CHECK(next(view, LFE_EVENT_LOADED, &e, text, sizeof text) && strcmp(text, "Second") == 0);
    IS(lfe_view_destroy(view), LFE_OK);
}

/* Whether the load that failed just now failed for want of Froglet's machine, which the public frog does not have beside it. */
static int no_machine(const char *why) {
    return strstr(why, "fletvm_dom") != NULL && strstr(why, "is not beside this library") != NULL;
}

/* A page that frog built as bytecode, where nothing runs bytecode: why, and what to do, in the answer of the call that waits, in
 * the events and on the console, without waiting for anything. */
static void machineless(const char *scratch) {
    char folder[1024], path[2048], text[4096] = "", was[2048] = "", frog[2048] = "";
    printf("a page's bytecode, and nothing to run it\n");
    if (getenv("LILYFRAME_FLETVM")) snprintf(was, sizeof was, "%s", getenv("LILYFRAME_FLETVM"));
    if (getenv("LILYFRAME_FROG")) snprintf(frog, sizeof frog, "%s", getenv("LILYFRAME_FROG"));
    unsetenv("LILYFRAME_FLETVM");
    setenv("LILYFRAME_FROG", "", 1); /* (none at all: one that is there would make the page native) */
    snprintf(folder, sizeof folder, "%s/machineless", scratch);
    snprintf(path, sizeof path, "mkdir -p '%s/.lily/embed' '%s/.lily/froglet'", folder, folder);
    CHECK(system(path) == 0);
    write_file(folder, "hud.html", "<!doctype html><script type=\"application/froglet\" src=\"hud_embed.flet\"></script><main></main>");
    write_file(folder, ".lily/froglet/hud_embed.fletbc", "bytecode");
    write_file(folder, ".lily/embed/hud.json",
               "{\"format\":1,\"kind\":\"page\",\"name\":\"hud\",\"prefix\":\"hud_embed\",\"page\":\"hud.html\",\"native\":{},"
               "\"bytecode\":\".lily/froglet/hud_embed.fletbc\",\"sources\":[],\"values\":[],\"functions\":"
               "[{\"name\":\"version\",\"parameters\":[],\"returns\":\"Int\"}],\"application\":[],\"types\":[],\"styles\":[]}");
    for (uint32_t flags = 0; flags <= LFE_VIEW_THREADED; flags += LFE_VIEW_THREADED) {
        lfe_view_options options = {.size = sizeof options, .width = 200, .height = 100, .scale = 1, .flags = flags};
        lfe_view view;
        lfe_event e = {.size = sizeof e};
        uint32_t call = 0;
        int failed = 0, console = 0;
        IS(lfe_view_create(LFE_ABI_VERSION, &options, &view), LFE_OK);
        IS(lfe_view_call(view, "version", "[]", 2, &call), LFE_OK);
        opens(view, folder, "hud.fletx");
        double from = now();
        IS(lfe_view_result(view, call, 20000, text, sizeof text, NULL), LFE_CALL_FAILED);
        CHECK(now() - from < 5);
        lfe_last_error(text, sizeof text, NULL);
        printf("  %s\n", text);
        if (!no_machine(text)) {
            printf("  not run: a machine lies beside the library here\n");
            IS(lfe_view_destroy(view), LFE_OK);
            break;
        }
        CHECK(strstr(text, "no page is there to answer") != NULL && strstr(text, "--release") != NULL);
        IS(lfe_view_wait(view, LFE_WAIT_LOADED, 5000), LFE_LOAD_FAILED);
        while (lfe_view_poll(view, &e, text, sizeof text) == LFE_OK) {
            failed += e.kind == LFE_EVENT_LOAD_FAILED && strstr(text, "--release") != NULL;
            console += e.kind == LFE_EVENT_CONSOLE && e.value == 2 && strstr(text, "--release") != NULL;
        }
        CHECK(failed == 1 && console == 1);
        IS(lfe_view_destroy(view), LFE_OK);
    }
    if (was[0]) setenv("LILYFRAME_FLETVM", was, 1);
    if (frog[0]) setenv("LILYFRAME_FROG", frog, 1); else unsetenv("LILYFRAME_FROG");
}

/* How many lines a file has. */
static int lines_of(const char *folder, const char *name) {
    char path[2048];
    int lines = 0, c;
    snprintf(path, sizeof path, "%s/%s", folder, name);
    FILE *f = fopen(path, "r");
    if (!f) return 0;
    while ((c = fgetc(f)) != EOF) lines += c == '\n';
    fclose(f);
    return lines;
}

/* The next LOADED within `seconds`, with its value. */
static int comes_within(lfe_view view, int value, double seconds) {
    char text[1024];
    lfe_event e;
    for (double start = now(); now() - start < seconds;) {
        if (next(view, LFE_EVENT_LOADED, &e, text, sizeof text)) return e.value == value;
        lfe_view_wait(view, LFE_WAIT_IDLE, 50);
    }
    return 0;
}

/* A frog without Froglet's machine, as the public one: the page is made native at each save, one build at a time, and the console
 * says so once. A save that is wrong leaves the page there, with the compiler's own words. */
static void native(const char *scratch) {
    char folder[1024], path[4096], script[8192], text[4096] = "", compiler[2048] = "", was[2048] = "";
    if (getenv("LILYFRAME_FROG")) snprintf(compiler, sizeof compiler, "%s", getenv("LILYFRAME_FROG"));
    if (getenv("LILYFRAME_FLETVM")) snprintf(was, sizeof was, "%s", getenv("LILYFRAME_FLETVM"));
    if (!compiler[0]) {
        printf("no $LILYFRAME_FROG: pages made native are not tried\n");
        return;
    }
    printf("pages made native, where nothing runs bytecode\n");
    unsetenv("LILYFRAME_FLETVM");
    snprintf(folder, sizeof folder, "%s/native", scratch);
    mkdir(folder, 0700);
    /* (The compiler under another name, which also hides the machine a developer's frog has beside it; two at once are told.) */
    snprintf(script, sizeof script,
             "#!/bin/sh\nmkdir \"$0.one\" 2>/dev/null || echo >> \"$0.two\"\necho \"$@\" >> \"$0.begun\"\n'%s' \"$@\"\nstatus=$?\n"
             "rmdir \"$0.one\" 2>/dev/null\nexit $status\n",
             compiler);
    write_file(folder, "frog.sh", script);
    snprintf(path, sizeof path, "%s/frog.sh", folder);
    chmod(path, 0700);
    setenv("LILYFRAME_FROG", path, 1);
    lfe_view view = view_of(LFE_VIEW_WATCH);
    shop s = {.view = view};
    lfe_event e = {.size = sizeof e};
    int said = 0, compilers = 0;
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);
    write_file(folder, "hud.fletx", COUNTS("1", "10"));
    opens(view, folder, "hud.fletx");
    uint32_t came = lfe_view_wait(view, LFE_WAIT_LOADED, 300000);
    lfe_last_error(text, sizeof text, NULL);
    if (came == LFE_LOAD_FAILED && no_machine(text)) {
        printf("  not run: a machine lies beside the library here\n");
    } else if (came != LFE_OK) {
        printf("  %s\n", text);
        IS(came, LFE_OK);
    } else if (strstr((lfe_view_describe(view, text, sizeof text, NULL), text), "\"native\":{}")) {
        printf("  not run: a machine lies beside the library here\n");
    } else {
        CHECK(strcmp(answer(view, "version", "[]"), "10") == 0);
        /* Saved twice while it is built: one build more, not two, and none beside another. */
        write_file(folder, "hud.fletx", COUNTS("1", "11"));
        while (lines_of(folder, "frog.sh.begun") < 2) lfe_view_wait(view, LFE_WAIT_IDLE, 20);
        write_file(folder, "hud.fletx", COUNTS("1", "12 + 0"));
        for (double from = now(); now() - from < 0.6;) lfe_view_wait(view, LFE_WAIT_IDLE, 20);
        write_file(folder, "hud.fletx", COUNTS("1", "13 + 0 + 0"));
        for (double from = now(); now() - from < 120 && strcmp(answer(view, "version", "[]"), "13") != 0;) lfe_view_wait(view, LFE_WAIT_IDLE, 50);
        CHECK(strcmp(answer(view, "version", "[]"), "13") == 0);
        IS(lines_of(folder, "frog.sh.begun"), 3);
        /* Wrong: the page there stays, and the compiler says where. */
        while (lfe_view_poll(view, &e, text, sizeof text) == LFE_OK) {
            if (e.kind == LFE_EVENT_CONSOLE && e.value == 1 && strstr(text, "native")) printf("  %s\n", text), said++;
        }
        write_file(folder, "hud.fletx", NOBODY);
        for (double from = now(); now() - from < 60 && !compilers;) {
            lfe_view_wait(view, LFE_WAIT_IDLE, 50);
            while (lfe_view_poll(view, &e, text, sizeof text) == LFE_OK) {
                compilers += e.kind == LFE_EVENT_DIAGNOSTIC && e.value == 2 && strstr(text, "nobody") != NULL;
                said += e.kind == LFE_EVENT_CONSOLE && strstr(text, "native") != NULL;
            }
        }
        CHECK(compilers == 1);
        CHECK(strcmp(answer(view, "version", "[]"), "13") == 0);
        write_file(folder, "hud.fletx", COUNTS("1", "14"));
        CHECK(comes_within(view, 1, 120));
        CHECK(strcmp(answer(view, "version", "[]"), "14") == 0);
        CHECK(said == 1);
        IS(lines_of(folder, "frog.sh.two"), 0);
    }
    IS(lfe_view_destroy(view), LFE_OK);
    setenv("LILYFRAME_FROG", compiler, 1);
    if (was[0]) setenv("LILYFRAME_FLETVM", was, 1);
}

/* What this process holds, in MB; 0 where it is not known. */
static double holds(void) {
#if defined(__APPLE__)
    task_vm_info_data_t info;
    mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
    return task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count) == KERN_SUCCESS ? (double)info.phys_footprint / 1048576 : 0;
#elif defined(__linux__)
    long all = 0, here = 0;
    FILE *f = fopen("/proc/self/statm", "r");
    if (!f) return 0;
    if (fscanf(f, "%ld %ld", &all, &here) != 2) here = 0;
    fclose(f);
    return (double)here * (double)sysconf(_SC_PAGESIZE) / 1048576;
#else
    return 0;
#endif
}

/* A page saved ten times, with whatever this frog has to run it: how long each takes, and what is kept of the ones before. */
static void edited(const char *scratch) {
    if (!getenv("LILYFRAME_FROG") || !*getenv("LILYFRAME_FROG")) {
        printf("no $LILYFRAME_FROG: a page saved ten times is not tried\n");
        return;
    }
    char folder[1024], text[4096] = "", version[32];
    double first = 0, longest = 0, all = 0;
    snprintf(folder, sizeof folder, "%s/edited", scratch);
    mkdir(folder, 0700);
    lfe_view view = view_of(LFE_VIEW_WATCH);
    shop s = {.view = view};
    IS(lfe_view_define(view, "price", price, &s), LFE_OK);
    write_file(folder, "hud.fletx", COUNTS("1", "100"));
    opens(view, folder, "hud.fletx");
    IS(lfe_view_wait(view, LFE_WAIT_LOADED, 300000), LFE_OK);
    CHECK(comes_within(view, 0, 10));
    lfe_view_describe(view, text, sizeof text, NULL);
    printf("a page saved ten times, %s\n", strstr(text, "\"native\":{}") ? "run by Froglet's machine" : "made native");
    for (int i = 1; i <= 10; i++) {
        char source[1024];
        snprintf(source, sizeof source, COUNTS("1", "%d"), 100 + i);
        snprintf(version, sizeof version, "%d", 100 + i);
        double from = now();
        write_file(folder, "hud.fletx", source);
        CHECK(comes_within(view, 1, 120));
        double took = now() - from;
        CHECK(strcmp(answer(view, "version", "[]"), version) == 0);
        printf("  save %d: %.2f s, %.0f MB\n", i, took, holds());
        all += took;
        longest = took > longest ? took : longest;
        if (i == 1) first = holds();
    }
    printf("  ten saves: %.2f s each, %.2f at most; %.0f MB after the first, %.0f after the tenth\n", all / 10, longest, first, holds());
    /* (What a page's library holds stays with the process: some 1 MB a save when it is native.) */
    CHECK(holds() - first < 40);
    IS(lfe_view_destroy(view), LFE_OK);
}

/* The library's file is replaced (built again, brought up to date) while a program runs: pages of Froglet there go on, and one
 * more says what is the matter. With a copy of the library, which is opened as a second one. */
static void replaced(const char *scratch) {
    if (!getenv("LILYFRAME_FROG") || !*getenv("LILYFRAME_FROG")) {
        printf("no $LILYFRAME_FROG: a library that is replaced is not tried\n");
        return;
    }
    printf("the library's file replaced\n");
    Dl_info of;
    CHECK(dladdr((void *)(uintptr_t)lfe_abi_version, &of) != 0);
    char folder[1024], file[2048], own[2048], command[8192], text[4096] = "";
    snprintf(own, sizeof own, "%s", of.dli_fname);
    char *name = strrchr(own, '/');
    CHECK(name != NULL);
    if (!name) return;
    *name++ = 0;
    snprintf(folder, sizeof folder, "%s/replaced", scratch);
    snprintf(file, sizeof file, "%s/%s", folder, name);
    /* (Froglet's machine lies beside it, or is found by the compiler.) */
    snprintf(command, sizeof command, "mkdir -p '%s' && cp '%s/%s' '%s' && { cp '%s/'*fletvm_dom* '%s' 2>/dev/null; true; }", folder, own, name,
             file, own, folder);
    CHECK(system(command) == 0);
    void *library = dlopen(file, RTLD_NOW | RTLD_LOCAL);
    CHECK(library != NULL);
    if (!library) {
        printf("%s\n", dlerror());
        return;
    }
#define OF(name) __typeof__(&name) its_##name = (__typeof__(&name))(uintptr_t)dlsym(library, #name)
    OF(lfe_view_create);
    OF(lfe_view_open);
    OF(lfe_view_wait);
    OF(lfe_view_call);
    OF(lfe_view_result);
    OF(lfe_view_destroy);
    OF(lfe_last_error);
#undef OF
    lfe_view_options options = {.size = sizeof options, .width = 200, .height = 100, .scale = 1};
    lfe_view views[3];
    char page[2048];
    write_file(folder, "count.fletx", COUNTS("1", "10"));
    snprintf(page, sizeof page, "%s/count.fletx", folder);
    for (int i = 0; i < 3; i++) {
        IS(its_lfe_view_create(LFE_ABI_VERSION, &options, &views[i]), LFE_OK);
        IS(its_lfe_view_open(views[i], page), LFE_OK);
        uint32_t came = its_lfe_view_wait(views[i], LFE_WAIT_LOADED, 30000);
        its_lfe_last_error(text, sizeof text, NULL);
        if (i == 0 && came == LFE_LOAD_FAILED && no_machine(text)) {
            printf("  not run: no libfletvm_dom\n");
            IS(its_lfe_view_destroy(views[i]), LFE_OK);
            return;
        }
        IS(came, i < 2 ? LFE_OK : LFE_LOAD_FAILED);
        if (i == 1) {
            snprintf(command, sizeof command, "cp '%s' '%s.new' && mv -f '%s.new' '%s'", file, file, file, file);
            CHECK(system(command) == 0);
        }
    }
    its_lfe_last_error(text, sizeof text, NULL);
    printf("  %s\n", text);
    CHECK(strstr(text, "start the program again") != NULL && strstr(text, name) != NULL);
    for (int i = 0; i < 3; i++) {
        uint32_t call = 0;
        if (i < 2) {
            IS(its_lfe_view_call(views[i], "version", "[]", 2, &call), LFE_OK);
            IS(its_lfe_view_result(views[i], call, 20000, text, sizeof text, NULL), LFE_OK);
            CHECK(strcmp(text, "10") == 0);
        }
        IS(its_lfe_view_destroy(views[i]), LFE_OK);
    }
}

int main(int argc, char **argv) {
    if (argc < 3) return 2;
    const char *only = argc > 3 ? argv[3] : NULL;
#define RUN(name, call) if (!only || strcmp(only, name) == 0) { double from = now(); call; printf("  %.2f s\n", now() - from); fflush(stdout); }
    RUN("arguments", arguments(argv[1]));
    RUN("pictures", pictures());
    RUN("refused", refused(argv[1]));
    RUN("used", used(argv[1], 0));
    RUN("threaded", used(argv[1], LFE_VIEW_THREADED));
    RUN("threads", threads());
    RUN("readers", readers());
    RUN("hostile", hostile(argv[2]));
    RUN("hostile", forges(argv[2]));
    RUN("bound", bound(argv[2], 0));
    RUN("bound", bound(argv[2], LFE_VIEW_THREADED));
    RUN("stays", stays(argv[2], 0));
    RUN("stays", stays(argv[2], LFE_VIEW_THREADED));
    RUN("mended", mended(argv[2], 0));
    RUN("mended", mended(argv[2], LFE_VIEW_THREADED));
    RUN("machineless", machineless(argv[2]));
    RUN("native", native(argv[2]));
    RUN("edited", edited(argv[2]));
    RUN("replaced", replaced(argv[2]));
    RUN("saves", saves(argv[2]));
    RUN("links", links(argv[2]));
    RUN("logic", logic(argv[2]));
    printf("%d checks, %d failed\n", checks, failures);
    return failures != 0;
}
