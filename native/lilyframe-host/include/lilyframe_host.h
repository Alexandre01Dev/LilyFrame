/*
 * lilyframe_host.h: what a LilyFrame host does around the core, for a host in another language (host ABI 1).
 *
 * The same Rust FrogLight runs (native/lilyframe-host): a page opened from its bundle (.lfb, written by
 * `LilyFrameDesktop --site <folder> --bundle page.lfb`), laid out by the core, restyled by its precomputed CSS states,
 * scrolled as Chromium scrolls, its text selected and its fields edited, and drawn as a list of quads in CSS's painting
 * order. The host draws the quads (FrogEngine's `ui` shader: modes 2 rect, 3 ring, 0 image, 1 glyph) and hands its
 * engine calls in an `lfh_host` table. Everything is called on one thread. Statuses: LFH_OK and the others below.
 */
#ifndef LILYFRAME_HOST_H
#define LILYFRAME_HOST_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LFH_ABI_VERSION 1u

#define LFH_OK 0u
#define LFH_INVALID_ARGUMENT 1u
#define LFH_PANIC 8u
#define LFH_ABI_MISMATCH 10u
#define LFH_OPEN_FAILED 40u   /* the bundle could not be read, or the core refused its page */
#define LFH_CORE_FAILED 41u   /* the core refused a batch while laying the page out */

typedef struct lfh_view lfh_view;

/* A rectangle in logical pixels, top-left origin. */
typedef struct lfh_rect {
    float x, y, w, h;
} lfh_rect;                       /* size 16 */

/* LFH_ITEM_*: what a quad is. */
#define LFH_ITEM_RECT 0u          /* a rounded rectangle: radius at the top, bottom_radius at the bottom */
#define LFH_ITEM_RING 1u          /* a rounded ring `thickness` wide inside rect */
#define LFH_ITEM_IMAGE 2u         /* an RGBA texture tinted by rgba */
#define LFH_ITEM_GLYPH 3u         /* a glyph: the texture's red channel is its coverage */
#define LFH_ITEM_LAYER_BEGIN 4u   /* not a quad: what follows, to its LAYER_END, is one picture drawn at alpha = thickness */
#define LFH_ITEM_LAYER_END 5u     /* not a quad: the layer opened last closes */

typedef struct lfh_draw_item {
    uint32_t kind;                /* offset 0: LFH_ITEM_* */
    uint32_t rgba;                /* offset 4: straight 0xRRGGBBAA */
    lfh_rect rect;                /* offset 8 */
    lfh_rect uv;                  /* offset 24: IMAGE, GLYPH */
    float radius;                 /* offset 40 */
    float bottom_radius;          /* offset 44 */
    float thickness;              /* offset 48: RING */
    uint32_t texture;             /* offset 52: IMAGE, GLYPH: the host's texture */
    int32_t clip;                 /* offset 56: index into the frame's clips, -1 for none */
    uint32_t matrix;              /* offset 60: 1 + the index of the matrix it is drawn through, 0 for none */
} lfh_draw_item;                  /* size 64 */

/* A glyph as the host rasterized it, in logical pixels. */
typedef struct lfh_glyph {
    uint32_t texture;             /* offset 0: its atlas */
    float width, height;          /* offset 4 */
    float bearing_x, bearing_y;   /* offset 12: from the pen and the baseline (up) */
    lfh_rect uv;                  /* offset 20 */
} lfh_glyph;                      /* size 36 */

/* The host's engine calls. Strings are NUL-terminated UTF-8, valid for the call only. */
typedef struct lfh_host {
    void *context;
    /* A glyph of a font file at a pixel size: 1 with *out written, 0 when the font has none. */
    int32_t (*glyph)(void *context, const char *font_file, int32_t size, uint32_t codepoint, lfh_glyph *out);
    /* Uploads straight RGBA, top row first, and returns its texture (0 on failure). key names it (an image's address). */
    uint32_t (*texture)(void *context, const char *key, uint32_t width, uint32_t height, const uint8_t *rgba);
    void (*clipboard_set)(void *context, const char *utf8);
    /* Copies the clipboard into buffer (NUL-terminated when it fits) and returns its length in bytes. */
    uint32_t (*clipboard_get)(void *context, char *buffer, uint32_t capacity);
} lfh_host;

uint32_t lfh_abi_version(void);

/* Opens a bundle; on LFH_OK writes a view the caller destroys. abi must be LFH_ABI_VERSION. */
uint32_t lfh_view_open(uint32_t abi, const char *bundle_path, lfh_view **out);
void lfh_view_destroy(lfh_view *view);

/* Lays the page out in (x, y, w, h) at `scale` physical pixels per logical one and draws a frame: then
 * lfh_view_items and lfh_view_clips hold item_count items and clip_count clips until the next frame. */
uint32_t lfh_view_frame(lfh_view *view, const lfh_host *host, float x, float y, float w, float h, float scale,
                        uint32_t *item_count, uint32_t *clip_count);
const lfh_draw_item *lfh_view_items(const lfh_view *view);
const lfh_rect *lfh_view_clips(const lfh_view *view);

/* Pointer: kind 1 move, 2 down, 3 up, 4 wheel (notches positive scroll down); button 0 left, 1 right, 2 middle. */
uint32_t lfh_view_pointer(lfh_view *view, const lfh_host *host, uint32_t kind, float x, float y, uint32_t button,
                          float notches, uint32_t shift);
/* A key as GLFW reports it (key code, action 0 release / 1 press / 2 repeat, modifier bits), then the characters it typed. */
uint32_t lfh_view_key(lfh_view *view, const lfh_host *host, int32_t key, int32_t action, int32_t mods);
uint32_t lfh_view_text(lfh_view *view, const lfh_host *host, uint32_t codepoint);

/* The pointer's look: 0 the arrow, else LF_UI_CURSOR_* (FrogEngine's frog_cursor_css keyword). */
uint32_t lfh_view_cursor(const lfh_view *view);
/* 1 while something moves on its own (draw again); *wake (when not NULL): seconds until the next frame wanted, < 0 none. */
uint32_t lfh_view_animating(const lfh_view *view, double *wake);
float lfh_view_scroll_y(const lfh_view *view);
void lfh_view_set_scroll_y(lfh_view *view, float y);

#ifdef __cplusplus
}
#endif

#endif
