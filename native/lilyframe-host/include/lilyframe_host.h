/*
 * lilyframe_host.h: what a LilyFrame host does around the core, for a host in another language (host ABI 3).
 *
 * The same Rust FrogLight runs (native/lilyframe-host): a page opened from its bundle (.lfb, written by
 * `LilyFrameDesktop --site <folder> --bundle page.lfb`), or (ABI 3) a site's page compiled in the process with its
 * scripts running; laid out by the core, restyled by its CSS states, scrolled as Chromium scrolls, its text selected
 * and its fields edited, and drawn as a list of quads in CSS's painting order. The host draws the quads (FrogEngine's
 * `ui` shader: modes 2 rect, 3 ring, 0 image, 1 glyph) and hands its engine calls in an `lfh_host` table.
 * Statuses: LFH_OK and the others below.
 * No panic of the Rust side crosses this ABI: a function that returns a status returns LFH_PANIC, the others what they
 * return for a NULL view (0, NULL, *wake < 0), and the process goes on.
 *
 * ABI 2 (LILYFRAME_PLAN.md §2.3b, H4.1): the whole draw list, as FrogLight's renderer reads it: the layer marks below
 * (a layer's filter, blend mode and isolation in its LAYER_BEGIN's fields), the frame's matrices and filters, what the
 * list holds (lfh_frame_info), and the host's colour glyph pages (lfh_host.texture_is_color).
 *
 * ABI 3 (H4.3): a live page. lfh_view_open_site compiles a site's page here; the JS bridge the host names runs its
 * scripts (the user's input reaches them first; what they cancel does not reach the view); its iframes run in worlds
 * of their own. The page's world gets what the host grants in lfh_site_options.capabilities and nothing else: no
 * capability is inferred from the site's path or from a manifest beside it, and none is inherited by an iframe.
 * Tables the host fills carry their size (and reserved slots: NULL). The engine's font fallback and emoji shaping are
 * installed once for the process (lfh_install_engine). An app's window (the second part below): its title bar.
 *
 * Calls. A view is called from the thread that opened it (else LFH_WRONG_THREAD), never from inside another call on it
 * (a callback of the host's that calls it gets LFH_BUSY, and lfh_view_destroy then frees it when that call ends), and
 * after a panic caught in it only lfh_view_destroy is taken (LFH_POISONED). Pointers the library returns (items,
 * clips, matrices, filters) are valid until the view's next frame.
 * A site's page is compiled on the calling thread (lfh_view_open_site, and again as its scripts change it, in
 * lfh_view_frame and the input calls): call from a thread with a large stack, 64 MB as FrogLight's main thread (the
 * compiler bounds its recursion; this is the safety net). The core refuses a tree deeper than 128 levels: the page
 * then fails to open (LFH_OPEN_FAILED) or to lay out (LFH_CORE_FAILED), nothing panics.
 * The least: 1 MiB of stack on the calling thread (a .NET main thread's 1.5 MiB passes; tested at 512 KiB and at
 * 1 MiB). A page's scripts are given half of what the thread has left when its world is made (lfh_view_open_site, an
 * iframe's at its first frame), 1 MiB at most, so a script that recurses without end gets a RangeError and the host
 * goes on; with less than 192 KiB left the page runs no script. Call a view from the same depth of the same thread:
 * a call made with much less stack left than when the page was opened has only what is left.
 *
 * The parts. 1. The page (open, frame, draw list, input, scroll, scripts' requests): the shared host's.
 *            2. An app's window (lfh_view_app, lfh_view_title_regions, lfh_view_set_window): the window controls
 *               overlay and title bar of an installed app (lily/window-controls), FrogLight's --app.
 *            3. Reserved: lfh_host.reserved (media: the video branch, then what comes next), NULL until an ABI names it.
 *            4. The inspector of a lilyframe-ui document the host draws itself (lfh_inspect_*): its endpoint, its
 *               agents, its overlay (docs/inspector.md, milestone 2).
 */
#ifndef LILYFRAME_HOST_H
#define LILYFRAME_HOST_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LFH_ABI_VERSION 3u

#define LFH_OK 0u
#define LFH_INVALID_ARGUMENT 1u
#define LFH_BUFFER_TOO_SMALL 2u      /* ABI 3: the length needed is written; nothing is taken */
#define LFH_PANIC 8u
#define LFH_POISONED 9u              /* ABI 3: a panic was caught in an earlier call: only lfh_view_destroy is taken */
#define LFH_ABI_MISMATCH 10u
#define LFH_BUSY 11u                 /* ABI 3: the view is in a call already (a callback of the host's called it) */
#define LFH_WRONG_THREAD 12u         /* ABI 3: the view belongs to the thread that opened it */
#define LFH_ALREADY_SET 13u          /* ABI 3: set once for the process, and set already */
#define LFH_OPEN_FAILED 40u          /* the bundle or the site could not be read, or the core refused its page */
#define LFH_CORE_FAILED 41u          /* the core refused a batch while laying the page out */
#define LFH_CAPABILITIES_REFUSED 42u /* ABI 3: the capabilities are malformed or name what cannot be granted */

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
#define LFH_FRAME_SETTLING 8u     /* H4.4, lfh_frame only: settling (a scroll easing, a raster made on a worker): a capture waits */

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

/* ABI 3: a picture the host made (an iframe it shows itself). */
typedef struct lfh_image {
    uint32_t texture, width, height;
} lfh_image;                      /* size 12 */

/* ABI 3: the pointer over an iframe the host shows itself: kind as lfh_view_pointer's, window coordinates in CSS
 * pixels, GLFW's button and modifier bits. */
typedef struct lfh_pointer {
    uint32_t kind;
    float x, y;
    uint32_t button;
    float notches;
    uint32_t mods;
} lfh_pointer;                    /* size 24 */

#define LFH_HOST_RESERVED 7

/* H4.4: a glyph's variant as the host rasterized it: the glyph in logical pixels, and its face's flags. */
typedef struct lfh_glyph_variant {
    lfh_glyph glyph;
    uint32_t flags;               /* offset 36: LFH_GLYPH_* */
} lfh_glyph_variant;              /* size 40 */
#define LFH_GLYPH_COLOR 1u        /* a colour page (an emoji's): drawn as an image at the text's alpha */
#define LFH_GLYPH_QUARTER_PENS 2u /* the face places glyphs at quarter-pixel pens (the pen plus an eighth, its quarter) */
#define LFH_GLYPH_CORRECTED 4u    /* the face's text is drawn corrected: turned text at twice its size, grayscale variants */
#define LFH_VARIANT_GRAYSCALE 4u  /* glyph_variant's variant: 0-3 the pen's quarter, plus this for the grayscale glyph */
#define LFH_HOST_BLURS_LAYERS 1u  /* lfh_host.flags: the host's renderer blurs a layer's picture */

/* The host's engine calls. Strings are NUL-terminated UTF-8, valid for the call only. A callback may call this library
 * for another view; for the view being called it gets LFH_BUSY. */
typedef struct lfh_host {
    uint32_t size;                /* offset 0: ABI 3: sizeof(lfh_host) */
    uint32_t flags;               /* H4.4: LFH_HOST_* (0 before; unknown bits ignored) */
    void *context;                /* offset 8 */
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
    /* ABI 3: an iframe the host shows itself (data-lily-webview, a web address without a page of ours): 1 with its
     * picture for its content box (window coordinates, CSS pixels; scale the device's) written, 0 for none. NULL: none. */
    int32_t (*frame_texture)(void *context, uint32_t node, const lfh_rect *content, float scale, lfh_image *out);
    /* ABI 3: the pointer over such an iframe: 1 when the host's iframe took it. */
    int32_t (*frame_pointer)(void *context, uint32_t node, const lfh_pointer *pointer);
    /* H4.4: a glyph at the page's size (fractional) in a variant (the pen's quarter 0-3, plus LFH_VARIANT_GRAYSCALE): 1
     * with *out written, 0 when the face has none. Asked once a glyph and variant; given, used instead of glyph, and the
     * glyphs placed as the face's flags say (at a quarter-pixel pen, or on the device's pixels at the frame's scale). */
    int32_t (*glyph_variant)(void *context, const char *font_file, float size, uint32_t codepoint, uint32_t variant, lfh_glyph_variant *out);
    /* Part 3, reserved (media, then what comes next): NULL. */
    void *reserved[LFH_HOST_RESERVED];
} lfh_host;                       /* size 136 on 64-bit */

/* ABI 3: FrogEngine's text functions of the same names (engine_font.h), for every view of the process. */
typedef struct lfh_engine {
    uint32_t size;                /* sizeof(lfh_engine) */
    uint32_t reserved0;
    /* Font fallback by character for the pages compiled here (FrogEngine-CPP lf-font-fallback). */
    int32_t (*font_fallback_runs)(const uint16_t *text, int32_t length, const char *primary_file, const char *families,
                                  const char *first_family, int32_t weight, int32_t italic, int32_t monospace,
                                  const char *locale, int32_t *run_lengths, uint8_t *run_families,
                                  int32_t run_families_capacity, int32_t max_runs);
    /* Emoji sequences as their face shapes them (FrogEngine-CPP lf-emoji-sequences). */
    int32_t (*font_shape_clusters)(const char *face_file, const uint16_t *text, int32_t length, uint16_t *out);
    int32_t (*font_cluster_advance)(const char *face_file, uint32_t codepoint, float *em);
    void *reserved[4];            /* NULL */
} lfh_engine;                     /* size 64 on 64-bit */

/* lfh_site_options.flags */
#define LFH_SITE_APP 1u           /* shown as an installed app: its manifest's display mode; with a Window Controls
                                     Overlay, compiled for the title bar area the window's buttons leave (part 2) */
#define LFH_SITE_OVERLAY 2u       /* with LFH_SITE_APP: the host gives the window a title bar the page draws (it takes
                                     the decorations away and hit-tests lfh_view_title_regions); without, an app asking
                                     for the overlay is shown standalone, the system's title bar kept */

/* ABI 3: a site's page to open. Strings NUL-terminated UTF-8. */
typedef struct lfh_site_options {
    uint32_t size;                /* offset 0: sizeof(lfh_site_options) */
    uint32_t flags;               /* offset 4: LFH_SITE_* */
    const char *folder;           /* offset 8: the site's folder, absolute */
    const char *page;             /* offset 16: the page in it ("index.html", "docs/a.html?x=1#y") */
    float width, height;          /* offset 24: the window in CSS pixels, which the page is compiled for */
    const char *jsbridge;         /* offset 32: the JS bridge's library, an absolute path the host trusts; NULL: the
                                     page's scripts do not run */
    /* offset 40: what the page's world is granted beyond the DOM, the JS bridge's manifest lines, exactly
     * capabilities_length bytes; NULL or 0 bytes: nothing.
     *   capability fs <absolute folder>...   files in those folders only (each must exist; no share, no device path)
     *   capability pty                       programs on pseudo-terminals, the process's environment
     *   capability clipboard-read            a script reads the clipboard during the user's gesture
     *   capability clipboard-write           a script writes it during the user's gesture
     *   capability trusted-bytecode          the content's precompiled bytecode is run (else its sources)
     *   capability open-external             web and mail addresses opened without the user's gesture
     *   capability net <origins>...          the bridge's own (fetch, WebSocket to other origins), as are storage and
     *   capability storage                   the next ones: given to it as written
     * A later line for a capability replaces an earlier one; "capability <name> off" takes it away; other lines are
     * ignored. JSON is refused here. */
    const char *capabilities;
    uint32_t capabilities_length; /* offset 48 */
    uint32_t reserved0;           /* 0 */
    void *reserved[4];            /* offset 56: NULL */
} lfh_site_options;               /* size 88 on 64-bit */

/* lfh_info.flags */
#define LFH_VIEW_SITE 1u          /* a site's page compiled here (not a bundle) */
#define LFH_VIEW_SCRIPTS 2u       /* a world of the JS bridge runs its scripts */
#define LFH_VIEW_STARTED 4u       /* they started (after the view's first frame) */
#define LFH_VIEW_APP 8u           /* shown as an installed app */
#define LFH_VIEW_CAPABILITIES_REFUSED 16u /* the bridge refused the capabilities: the world has none */

/* lfh_info.granted */
#define LFH_GRANT_FS 1u
#define LFH_GRANT_PTY 2u
#define LFH_GRANT_CLIPBOARD_READ 4u
#define LFH_GRANT_CLIPBOARD_WRITE 8u
#define LFH_GRANT_TRUSTED_BYTECODE 16u
#define LFH_GRANT_OPEN_EXTERNAL 32u
#define LFH_GRANT_NODE 64u

/* ABI 3: what a view is. */
typedef struct lfh_info {
    uint32_t flags;               /* LFH_VIEW_* */
    uint32_t granted;             /* LFH_GRANT_*: what its page's world was granted */
    uint32_t node_count;
    uint32_t frames;              /* frames drawn */
    float viewport_width, viewport_height; /* the size it was made for, CSS pixels */
} lfh_info;                       /* size 24 (lfh_view_info is the function) */

uint32_t lfh_abi_version(void);
/* ABI 3: installs the engine's text functions before the first view opens; the first call counts (LFH_ALREADY_SET). */
uint32_t lfh_install_engine(uint32_t abi, const lfh_engine *engine);
/* Opt in on the view's thread before opening a view. Idempotent. Only for a host
 * whose glyph callback draws complete UTF-16 sequences with its selected face. */
uint32_t lfh_enable_emoji_sequences(void);
/* Called from glyph_variant with its file and code point. 0: ordinary glyph,
 * -1: continuation (skip), positive: UTF-16 units required (at most 64).
 * No terminator. Nothing written if out is NULL or capacity is too small.
 * U+FE0E requests text. Set LFH_GLYPH_COLOR for actual colour textures. */
int32_t lfh_emoji_sequence(const char *file, uint32_t codepoint, uint16_t *out, uint32_t capacity);
/* ABI 3: prefers-color-scheme for every page the process compiles or restyles from now on: 0 the system's, 1 light,
 * 2 dark (FrogLight's --color-scheme). */
uint32_t lfh_set_color_scheme(uint32_t scheme);
/* ABI 3 (added): the device pages compiled from now on are shown on (docs/mobile.md): platform android, ios, windows,
 * macos, linux or web, form_factor mobile, tablet or desktop (case ignored; NULL keeps the current one); touch 1 for a
 * finger's pointer (pointer: coarse, hover: none); marks_root 1 for data-platform and data-form-factor on the root. */
uint32_t lfh_set_device(const char *platform, const char *form_factor, uint32_t touch, uint32_t marks_root);
/* ABI 3 (added): env(safe-area-inset-*) in CSS px for pages compiled from now on (viewport-fit=cover); negative or
   non-finite is 0, past 10000 is LFH_INVALID_ARGUMENT with nothing changed. */
uint32_t lfh_set_safe_area(double top, double right, double bottom, double left);

/* ABI 3 (added): what the memory budget saw, in bytes and counts; size set by the caller to sizeof(lfh_memory_info).
 * The struct is named lfh_memory_info, not after the function that fills it (lfh_memory_stats): C refuses one name for
 * both, and the function's name is the exported symbol. */
typedef struct lfh_memory_info {
    uint32_t size;
    uint32_t reserved;
    uint64_t budget, usage, peak, soft_limit;
    uint64_t soft_overs, hard_overs, released, pressure_events;
} lfh_memory_info;                /* size 72 */
#define LFH_MAX_MEMORY_BUDGET_MB (1ull << 20)
/* ABI 3 (added): the memory budget of the process's pages in MB (frog-memory); 0 turns it off. The first call makes
 * it on the caller's thread, which alone may call lfh_memory_* after (LFH_WRONG_THREAD elsewhere) until it ends (the
 * budget then gone, another thread may make one); past LFH_MAX_MEMORY_BUDGET_MB is LFH_INVALID_ARGUMENT with nothing
 * changed. Going past it never stops a page. */
uint32_t lfh_set_memory_budget(uint64_t budget_mb);
/* ABI 3 (added): between two frames, on the budget's thread: the accounts pushed, a pass when one was asked. Nothing
 * wakes the host for it: call it also while no frame is drawn (every 250 ms to 1 s), or the system's memory pressure
 * waits for the next frame. */
uint32_t lfh_memory_govern(void);
/* ABI 3 (added): what the budget saw (all 0 with none made); out->size at least sizeof(lfh_memory_info). */
uint32_t lfh_memory_stats(lfh_memory_info *out);

/* Opens a bundle; on LFH_OK writes a view the caller destroys. abi must be LFH_ABI_VERSION. */
uint32_t lfh_view_open(uint32_t abi, const char *bundle_path, lfh_view **out);
/* ABI 3: compiles a site's page here, its scripts run with what the options grant; on LFH_OK writes a view. */
uint32_t lfh_view_open_site(uint32_t abi, const lfh_site_options *options, lfh_view **out);
/* LFH_OK freed; LFH_BUSY from inside a call on it: freed when that call ends; LFH_WRONG_THREAD: not freed. */
uint32_t lfh_view_destroy(lfh_view *view);
uint32_t lfh_view_info(const lfh_view *view, lfh_info *out);

/* Lays the page out in (x, y, w, h) at `scale` physical pixels per logical one and draws a frame: then
 * lfh_view_items and lfh_view_clips hold item_count items and clip_count clips until the next frame. A site's page has
 * its scripts' turn first: their timers, the new size, their start after the first frame. */
uint32_t lfh_view_frame(lfh_view *view, const lfh_host *host, float x, float y, float w, float h, float scale,
                        uint32_t *item_count, uint32_t *clip_count);
const lfh_draw_item *lfh_view_items(const lfh_view *view);
const lfh_rect *lfh_view_clips(const lfh_view *view);
/* ABI 2: what the last frame's list holds besides its items and clips; then its matrices, filters and filter steps,
 * valid until the next frame. */
uint32_t lfh_view_frame_info(const lfh_view *view, lfh_frame_info *out);
/* (A matrix of a plane seen in depth, `perspective` on the page, is the flat map nearest to it about its middle.) */
const lfh_matrix *lfh_view_matrices(const lfh_view *view);
const lfh_filter *lfh_view_filters(const lfh_view *view);
const lfh_filter_op *lfh_view_filter_ops(const lfh_view *view);

/* Pointer: kind 1 move, 2 down, 3 up, 4 wheel (notches positive scroll down), 5 pixels; button 0 left, 1 right,
 * 2 middle; ABI 3: mods GLFW's modifier bits (1 shift, 2 control, 4 alt, 8 super). The page's scripts have it first. */
uint32_t lfh_view_pointer(lfh_view *view, const lfh_host *host, uint32_t kind, float x, float y, uint32_t button,
                          float notches, uint32_t mods);
/* A key as GLFW reports it (key code, action 0 release / 1 press / 2 repeat, modifier bits); ABI 3: the character it
 * types when the host knows it (GLFW gives it right after the key; 0 none) and *taken (may be NULL) = 1 when the
 * page's scripts took it: its character, given next by lfh_view_text, is then not typed. */
uint32_t lfh_view_key(lfh_view *view, const lfh_host *host, int32_t key, int32_t action, int32_t mods, uint32_t typed,
                      uint32_t *taken);
uint32_t lfh_view_text(lfh_view *view, const lfh_host *host, uint32_t codepoint);
/* ABI 3: the system's theme changed (dark 1): the page restyled, its scripts told (matchMedia's change events). */
uint32_t lfh_view_set_color_scheme(lfh_view *view, const lfh_host *host, uint32_t dark);

/* The pointer's look: 0 the arrow, else LF_UI_CURSOR_* (FrogEngine's frog_cursor_css keyword). */
uint32_t lfh_view_cursor(const lfh_view *view);
/* 1 while something moves on its own (draw again); *wake (when not NULL): seconds until the next frame wanted (its
 * animations', iframes' and, ABI 3, scripts' timers), < 0 none. */
uint32_t lfh_view_animating(const lfh_view *view, double *wake);
float lfh_view_scroll_y(const lfh_view *view);
void lfh_view_set_scroll_y(lfh_view *view, float y);
/* H4.5: how much a pinch magnifies the view (LFH_EVENT_PINCH): out[0] the scale (1 when it does not), out[1], out[2]
 * the corner of the part shown, in the window's units before magnification. The host draws the frame's list out[0]
 * larger from its window's corner (the list already moved for it). LFH_INVALID_ARGUMENT when out is NULL. Additive in
 * ABI 3: a host finds it by its export. */
uint32_t lfh_view_pinch(const lfh_view *view, float *out);

/* H4.4: a frame in one call (a host's frame: at most three calls, none per element). The host sets size; the library
 * writes the rest. The tables are valid until the view's next frame; picture changes only when the list, its clips,
 * matrices and filters do (a host keeps what it submitted for an unchanged picture). */
typedef struct lfh_frame {
    uint32_t size;                /* offset 0: sizeof(lfh_frame), set by the host */
    uint32_t status;              /* offset 4: the frame's: LFH_OK, LFH_CORE_FAILED */
    uint32_t flags;               /* offset 8: LFH_FRAME_* */
    uint32_t cursor;              /* offset 12: as lfh_view_cursor */
    const lfh_draw_item *items;   /* offset 16 */
    const lfh_rect *clips;        /* offset 24 */
    const lfh_matrix *matrices;   /* offset 32 */
    const lfh_filter *filters;    /* offset 40 */
    const lfh_filter_op *filter_ops; /* offset 48 */
    uint32_t item_count, clip_count, matrix_count, filter_count, filter_op_count; /* offset 56 */
    uint32_t animating;           /* offset 76: 1 while something moves on its own */
    double wake;                  /* offset 80: seconds until the next frame wanted, < 0 none */
    float scroll_y;               /* offset 88 */
    uint32_t reserved0;
    uint64_t picture;             /* offset 96: the same as the last frame's for the same picture */
} lfh_frame;                      /* size 104 on 64-bit */
/* Lays the page out and draws a frame, as lfh_view_frame, everything in *out. Returns the call's status. */
uint32_t lfh_view_render(lfh_view *view, const lfh_host *host, float x, float y, float w, float h, float scale, lfh_frame *out);

/* lfh_event.kind */
#define LFH_EVENT_POINTER 1u      /* code: its kind as lfh_view_pointer's (1-5); action: the button; x, y, notches */
#define LFH_EVENT_KEY 2u          /* code: GLFW's key; action: 0 release, 1 press, 2 repeat; typed: its character or 0 */
#define LFH_EVENT_TEXT 3u         /* code: the code point typed */
/* H4.5: a step of a trackpad's pinch. code: its phase bits (1 began, 2 changed, 4 ended, at least one); notches: the
 * step's scale, finite and above 0 (1 for none); x, y: where the fingers are. The page hears it first (a wheel with Ctrl
 * held); one it does not take magnifies the view, its layout kept: see lfh_view_pinch. */
#define LFH_EVENT_PINCH 4u
#define LFH_MAX_EVENTS 4096u

typedef struct lfh_event {
    uint32_t kind, code, action;
    uint32_t mods;                /* GLFW's modifier bits */
    float x, y, notches;
    uint32_t typed;
} lfh_event;                      /* size 32 */
/* H4.4: a batch of input in one call, given in order as the single calls give theirs; taken (may be NULL, count bytes)
 * = 1 for each key the page's scripts took. A batch holding an event that is not one is refused whole. */
uint32_t lfh_view_events(lfh_view *view, const lfh_host *host, const lfh_event *events, uint32_t count, uint8_t *taken);
/* H4.4: the view keeps the host's glyphs (asked once a face file, whole size and code point); forgets them when the
 * host's atlas changed (a font given back, a scale changed): they are asked again as drawn. */
uint32_t lfh_view_forget_glyphs(lfh_view *view);
/* H4.4: the view's clock for its transitions and animations: on = 1, a frame a 60th of a second whatever the machine's
 * speed (a capture's, a test's); 0, the real time (the default). Another value: LFH_INVALID_ARGUMENT. */
uint32_t lfh_view_set_virtual_clock(lfh_view *view, uint32_t on);
/* H4.4: the site a bundle's view belongs to, named by its host (never inferred from the bundle): where its iframes
 * find their pages. folder: an absolute local folder that exists (no share, no device path); page: a relative path in
 * it. LFH_INVALID_ARGUMENT otherwise. */
uint32_t lfh_view_set_site(lfh_view *view, const char *folder, const char *page);

/* ABI 3: what the page's scripts asked of the host, taken once: *length 0 when nothing; LFH_BUFFER_TOO_SMALL with the
 * length needed (the request kept). A page of its own site to go to (location), its path in the site's folder with
 * its query or fragment, for the host to open with lfh_view_open_site in its place; an address to open outside the
 * app (on the user's gesture or with open-external; only http, https and mailto ever), for the host to hand the system. */
uint32_t lfh_view_take_navigation(lfh_view *view, char *buffer, uint32_t capacity, uint32_t *length);
uint32_t lfh_view_take_opened(lfh_view *view, char *buffer, uint32_t capacity, uint32_t *length);
/* ABI 3: the window's title: the page's document.title as a title bar may show it, else an app's name; *length 0 when none. */
uint32_t lfh_view_title(const lfh_view *view, char *buffer, uint32_t capacity, uint32_t *length);

/* ---- Part 2: an app's window (lfh_site_options.flags LFH_SITE_APP) ---- */

/* lfh_app_info.flags */
#define LFH_APP_WINDOW 1u         /* the page is shown as an installed app */
#define LFH_APP_OVERLAY 2u        /* a Window Controls Overlay: the host takes its window's decorations away and gives
                                     it the title bar regions (lfh_view_title_regions) */
#define LFH_APP_BUTTONS_DRAWN 4u  /* the view draws the window's buttons at the end of its list (not on macOS) */

/* An app's window, CSS pixels at the last frame's width. */
typedef struct lfh_app_info {
    uint32_t flags;               /* offset 0: LFH_APP_* */
    uint32_t frame_rgba;          /* offset 4: the title bar's colour, straight 0xRRGGBBAA */
    lfh_rect titlebar;            /* offset 8: the title bar area the page draws in (env(titlebar-area-*)); 0 without */
    float button_width, button_height;     /* offset 24 */
    float controls_left, controls_right;   /* offset 32: the room the buttons take on the left (macOS), the right */
} lfh_app_info;                   /* size 40 */

/* A region of an app's title bar, window coordinates in CSS pixels: kind 0 a part the page keeps inside a drag
 * region, 1 a drag region, 2 minimise, 3 maximise, 4 close (FrogEngine's window_set_title_regions kinds). */
typedef struct lfh_title_region {
    lfh_rect rect;
    uint32_t kind;
} lfh_title_region;               /* size 20 */

/* lfh_window_state.flags */
#define LFH_WINDOW_MAXIMIZED 1u
#define LFH_WINDOW_ACTIVE 2u
#define LFH_WINDOW_SCREEN 4u      /* screen is given */

/* The window as the host sees it. */
typedef struct lfh_window_state {
    uint32_t size;                /* sizeof(lfh_window_state) */
    uint32_t flags;               /* LFH_WINDOW_* */
    uint32_t hovered, pressed;    /* the title bar button hovered, pressed (2, 3, 4; 0 none: window_title_button_state) */
    float screen[6];              /* the screen it is on, CSS pixels: width, height, then the work area's x, y, w, h */
} lfh_window_state;               /* size 40 */

uint32_t lfh_view_app(const lfh_view *view, lfh_app_info *out);
/* The page's regions then the buttons'; *count written; LFH_BUFFER_TOO_SMALL (none written) when over capacity. */
uint32_t lfh_view_title_regions(const lfh_view *view, lfh_title_region *regions, uint32_t capacity, uint32_t *count);
/* The buttons' states, maximised, focused, the screen: drawn so at the next frame, the page's scripts told of the screen. */
uint32_t lfh_view_set_window(lfh_view *view, const lfh_host *host, const lfh_window_state *state);

/* ---- Part 4: the inspector of a document the host draws itself (docs/inspector.md, milestone 2) ----
 *
 * A host that builds a lilyframe-ui retained document (lf_ui_document) and draws its paint list itself gets the
 * inspector FrogLight's pages get: the same endpoint (tree, describe, paint, pick, the MCP bridge), the same UI in a
 * window of its own (another FrogLight, `froglight --inspector-window`, connected back to the endpoint), and an overlay
 * the host draws over the document (the highlighted node's boxes, pick mode's hover).
 *
 *   lfh_inspect_start     once: binds 127.0.0.1:<port> (0 for any) and writes agent.json where the MCP bridge looks.
 *   lfh_inspect_frame     once a frame, after the host drew the document: answers what came over the endpoint
 *                         against the document as drawn (x, y, zoom), sends the events, and hands back the overlay's
 *                         draw items (as a view's: lfh_draw_item, lfh_rect clips, lfh_matrix matrices) to draw on top.
 *   lfh_inspect_pointer   while LFH_INSPECT_PICKING: the pointer goes here first; *taken 1, the host ignores it.
 *   lfh_inspect_stop      the endpoint closed, the window let go.
 *
 * Agents are answered from lfh_inspect_frame whether the window is open or not, so a host that never opens it is
 * still inspected by agents; their highlights show in the overlay. Nothing is drawn but the overlay: the host draws
 * its document from its own paint list as before. The document is read, never changed, and only during the call it
 * is passed to (from the thread that started the inspector, as every call on it: LFH_WRONG_THREAD, LFH_BUSY and
 * LFH_POISONED as for a view, lfh_inspect_stop taken after a panic).
 *
 * Which core reads the document. The documents must be read by the copy of the core that made them. This library
 * carries the core's lf_ui_* exports: a host that makes its documents with them passes reader NULL. A host that loaded
 * a lilyframe_ui library of its own (the C# host's liblilyframe_ui) passes that library's exports of the names below in
 * an lfh_document_reader; its document ABI must be this library's (LFH_ABI_MISMATCH otherwise).
 */
typedef struct lfh_inspector lfh_inspector;
struct lf_ui_document;

/* A function of the core's, cast: (lfh_core_function)lf_ui_document_read_tree. */
typedef void (*lfh_core_function)(void);

typedef struct lfh_document_reader {
    uint32_t size;                /* offset 0: sizeof(lfh_document_reader) */
    uint32_t reserved0;
    lfh_core_function abi_version; /* offset 8: lf_ui_document_abi_version */
    lfh_core_function read_tree;  /* offset 16: lf_ui_document_read_tree */
    lfh_core_function read_boxes; /* offset 24: lf_ui_document_read_boxes */
    lfh_core_function read_styles; /* offset 32: lf_ui_document_read_styles */
    lfh_core_function hit_test;   /* offset 40: lf_ui_document_hit_test */
    lfh_core_function read_paint; /* offset 48: lf_ui_document_read_paint */
} lfh_document_reader;            /* size 56 */

#define LFH_INSPECT_STILL 1u           /* the overlay neither glides nor fades (less motion) */
#define LFH_INSPECT_NO_INFO 2u         /* no agent.json: agents get the address otherwise (inspector-mcp.py --url) */
#define LFH_INSPECT_OPEN_WINDOW 4u     /* the inspector's window opens at start */

/* Strings NUL-terminated UTF-8, NULL for the default. */
typedef struct lfh_inspect_options {
    uint32_t size;                /* offset 0: sizeof(lfh_inspect_options) */
    uint32_t flags;               /* offset 4: LFH_INSPECT_STILL, _NO_INFO, _OPEN_WINDOW */
    uint32_t port;                /* offset 8: on 127.0.0.1, 0 for any free one */
    uint32_t reserved0;
    const char *host;             /* offset 16: the UI's header: the application ("Embedded document") */
    const char *title;            /* offset 24: its window's title */
    const char *url;              /* offset 32: the document's address, if it has one */
    const char *info_folder;      /* offset 40: agent.json and the UI's settings; NULL: the user's cache, where
                                     FrogLight keeps its own and the bridge looks first (the last started wins) */
    const char *froglight;        /* offset 48: shows the window; NULL: $LILY_FROGLIGHT, else froglight on the PATH */
    uint32_t window_width;        /* offset 56: logical pixels; 0: 460 */
    uint32_t window_height;       /* offset 60: 0: 720 */
    const lfh_document_reader *reader; /* offset 64: NULL: this library's core */
    void *reserved[4];            /* offset 72: NULL */
} lfh_inspect_options;            /* size 104 */

/* lfh_inspect_overlay.flags, written. */
#define LFH_INSPECT_WINDOW 1u          /* the inspector's window is connected */
#define LFH_INSPECT_WINDOW_STARTING 2u /* its process started and has not connected yet */
#define LFH_INSPECT_OPEN_FAILED 4u     /* the window was asked for (the UI, an agent) and could not be started */
#define LFH_INSPECT_PICKING 8u         /* pick mode: the pointer goes to lfh_inspect_pointer first */
#define LFH_INSPECT_MOVING 16u         /* the overlay is still moving: draw another frame soon */

/* The host sets size and where it drew the document (its coordinates, origin top left); the frame writes the rest.
 * The tables are valid until the next lfh_inspect_frame or lfh_inspect_stop. */
typedef struct lfh_inspect_overlay {
    uint32_t size;                /* offset 0: sizeof(lfh_inspect_overlay), set by the host */
    uint32_t flags;               /* offset 4: LFH_INSPECT_*, written */
    float x, y, width, height;    /* offset 8: the document's place: the overlay is clipped to it */
    float zoom;                   /* offset 24: host units per document unit (not > 0: 1) */
    float scale;                  /* offset 28: device pixels per host unit (hairlines snapped to them) */
    double frame_ms;              /* offset 32: the host's last frame time, for the UI's performance pane (0: unknown) */
    const lfh_draw_item *items;   /* offset 40: the overlay, written */
    const lfh_rect *clips;        /* offset 48 */
    const lfh_matrix *matrices;   /* offset 56 */
    uint32_t item_count;          /* offset 64 */
    uint32_t clip_count;
    uint32_t matrix_count;
    uint32_t answered;            /* offset 76: requests (or batches) answered by this frame */
    uint32_t agents;              /* offset 80: agents connected, the window not counted */
    uint32_t reserved0;
} lfh_inspect_overlay;              /* size 88 */

/* LFH_OPEN_FAILED: the port is taken, or the window asked for could not be started (nothing started). */
uint32_t lfh_inspect_start(uint32_t abi, const lfh_inspect_options *options, lfh_inspector **out);
/* ws://127.0.0.1:<port>/inspector?token=...: what an agent connects to (inspector-mcp.py --url). */
uint32_t lfh_inspect_url(lfh_inspector *inspector, char *buffer, uint32_t capacity, uint32_t *length);
/* The same with &name=window: LILY_INSPECTOR_REMOTE of a froglight --inspector-window started by hand. */
uint32_t lfh_inspect_window_url(lfh_inspector *inspector, char *buffer, uint32_t capacity, uint32_t *length);
/* The agent.json written, empty when none was. */
uint32_t lfh_inspect_info_file(lfh_inspector *inspector, char *buffer, uint32_t capacity, uint32_t *length);
/* host NULL: the overlay's tag is left out (no glyphs); document NULL: none shown, every request refused. */
uint32_t lfh_inspect_frame(lfh_inspector *inspector, const lfh_host *host, struct lf_ui_document *document,
                           lfh_inspect_overlay *overlay);
uint32_t lfh_inspect_pointer(lfh_inspector *inspector, struct lf_ui_document *document, float x, float y,
                             uint32_t press, uint32_t *taken);
uint32_t lfh_inspect_set_pick(lfh_inspector *inspector, uint32_t on);
uint32_t lfh_inspect_open_window(lfh_inspector *inspector);
/* The window and what it showed over the document closed; agents stay connected and answered. */
uint32_t lfh_inspect_close_window(lfh_inspector *inspector);
uint32_t lfh_inspect_stop(lfh_inspector *inspector);

#ifdef __cplusplus
}
#endif

#endif
