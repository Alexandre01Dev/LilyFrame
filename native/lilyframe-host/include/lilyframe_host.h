/*
 * lilyframe_host.h: what a LilyFrame host does around the core, for a host in another language (host ABI 2).
 *
 * The same Rust FrogLight runs (native/lilyframe-host): a page opened from its bundle (.lfb, written by
 * `LilyFrameDesktop --site <folder> --bundle page.lfb`), laid out by the core, restyled by its precomputed CSS states,
 * scrolled as Chromium scrolls, its text selected and its fields edited, and drawn as a list of quads in CSS's painting
 * order. The host draws the quads (FrogEngine's `ui` shader: modes 2 rect, 3 ring, 0 image, 1 glyph) and hands its
 * engine calls in an `lfh_host` table. Everything is called on one thread. Statuses: LFH_OK and the others below.
 * No panic of the Rust side crosses this ABI: a function that returns a status returns LFH_PANIC, the others what they
 * return for a NULL view (0, NULL, *wake < 0), and the process goes on.
 *
 * ABI 2 (LILYFRAME_PLAN.md §2.3b, H4.1): the whole draw list, as FrogLight's renderer reads it: the layer marks below
 * (a layer's filter, blend mode and isolation in its LAYER_BEGIN's fields), the frame's matrices and filters, what the
 * list holds (lfh_frame_info), and the host's colour glyph pages (lfh_host.texture_is_color).
 */
#ifndef LILYFRAME_HOST_H
#define LILYFRAME_HOST_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LFH_ABI_VERSION 2u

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
#define LFH_ITEM_LAYER_BEGIN 4u   /* not a quad: what follows, to its LAYER_END, is one picture drawn at alpha = thickness;
                                     texture: 1 + its filter in lfh_view_filters (0 none); radius 1: isolated (a
                                     target whatever it holds); uv.x: its blend mode (0 normal, 1 multiply ... 15
                                     luminosity: CSS mix-blend-mode, the ui shader's mode 10) */
#define LFH_ITEM_LAYER_END 5u     /* not a quad: the layer opened last closes */
#define LFH_ITEM_LAYER_MASK 6u    /* not a quad: in a mask layer, what was drawn before is the mask (glyphs as coverage,
                                     a picture's alpha), what follows to LAYER_END shows only through it */
#define LFH_ITEM_BACKDROP 7u      /* not a quad: CSS backdrop-filter: what was drawn before under rect, through filter
                                     texture - 1, drawn back within rect (corners radius / bottom_radius) at alpha =
                                     thickness */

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
    uint32_t matrix;              /* offset 60: 1 + its matrix in lfh_view_matrices, 0 for none */
} lfh_draw_item;                  /* size 64 */

/* lfh_frame_info.flags */
#define LFH_FRAME_LAYERS 1u       /* the list holds a layer */
#define LFH_FRAME_BACKDROPS 2u    /* a backdrop: the host draws the page into a target of its own to read it back */
#define LFH_FRAME_BLENDS 4u       /* a layer blends with what is under it: the same */

/* What a frame's list holds besides its items and clips. */
typedef struct lfh_frame_info {
    uint32_t flags;               /* offset 0: LFH_FRAME_* */
    uint32_t matrix_count;        /* offset 4: entries of lfh_view_matrices */
    uint32_t filter_count;        /* offset 8: entries of lfh_view_filters */
    uint32_t filter_op_count;     /* offset 12: entries of lfh_view_filter_ops */
} lfh_frame_info;                 /* size 16 */

/* A 2D affine map: a point p is drawn at p * m (x' = m11 x + m21 y + m31, y' = m12 x + m22 y + m32). */
typedef struct lfh_matrix {
    float m11, m12, m21, m22, m31, m32;
} lfh_matrix;                     /* size 24 */

/* A layer's filter: op_count steps from first_op in lfh_view_filter_ops, applied in order. */
typedef struct lfh_filter {
    uint32_t first_op;
    uint32_t op_count;
} lfh_filter;                     /* size 8 */

/* LFH_FILTER_*: what a filter step does. */
#define LFH_FILTER_MATRIX 1u      /* colours through matrix: rows R, G, B of (r, g, b weights, offset), straight 0..1 */
#define LFH_FILTER_BLUR 2u        /* a Gaussian blur of standard deviation sigma */
#define LFH_FILTER_DROP_SHADOW 3u /* the picture's alpha blurred (sigma), tinted rgba, offset (dx, dy), laid under it */
#define LFH_FILTER_TEXT_SHADOW 4u /* as a drop shadow, without the picture: the layer's picture becomes its shadows */

typedef struct lfh_filter_op {
    uint32_t kind;                /* offset 0: LFH_FILTER_* */
    float matrix[12];             /* offset 4: MATRIX */
    float sigma;                  /* offset 52: BLUR, the shadows (CSS pixels) */
    float dx, dy;                 /* offset 56: the shadows' offset (CSS pixels) */
    uint32_t rgba;                /* offset 64: the shadows' colour, straight 0xRRGGBBAA */
} lfh_filter_op;                  /* size 68 */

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
    /* ABI 2: 1 when a glyph's texture is a colour page (an emoji's layers composed by the engine): drawn as an image at
     * the text's alpha, not as coverage in its colour. NULL: none is. */
    int32_t (*texture_is_color)(void *context, uint32_t texture);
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
/* ABI 2: what the last frame's list holds besides its items and clips; then its matrices, filters and filter steps,
 * valid until the next frame. */
uint32_t lfh_view_frame_info(const lfh_view *view, lfh_frame_info *out);
const lfh_matrix *lfh_view_matrices(const lfh_view *view);
const lfh_filter *lfh_view_filters(const lfh_view *view);
const lfh_filter_op *lfh_view_filter_ops(const lfh_view *view);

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
