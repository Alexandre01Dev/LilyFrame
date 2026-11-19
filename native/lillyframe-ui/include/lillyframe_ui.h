#ifndef LILLYFRAME_UI_H
#define LILLYFRAME_UI_H

#include <stdint.h>

#if UINTPTR_MAX != UINT64_MAX
#error "The experimental LillyFrame UI ABI requires a 64-bit target"
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* Experimental ABI 1. Native-endian; default C packing, IEEE 754 binary64, 8-byte struct alignment. */
#define LF_UI_ABI_VERSION 1u
#define LF_UI_ROOT UINT32_MAX
#define LF_UI_ROW 0u
#define LF_UI_COLUMN 1u
#define LF_UI_MAX_NODES 10000u
#define LF_UI_MAX_DEPTH 128u /* Includes the root. */
#define LF_UI_MAX_COORDINATE 1000000000.0

#define LF_UI_OK 0u
#define LF_UI_INVALID_ARGUMENT 1u
#define LF_UI_INVALID_COUNT 2u
#define LF_UI_INVALID_TREE 3u
#define LF_UI_INVALID_NODE 4u
#define LF_UI_DEPTH_LIMIT 5u
#define LF_UI_GEOMETRY_LIMIT 6u
#define LF_UI_BUFFER_TOO_SMALL 7u
#define LF_UI_PANIC 8u
#define LF_UI_ALLOCATION_FAILED 9u /* reusable context scratch reservation failed */

typedef struct lf_ui_node {
    uint32_t parent_index; /* offset 0: first node only uses LF_UI_ROOT; otherwise < this node's index */
    uint32_t direction;    /* offset 4: LF_UI_ROW or LF_UI_COLUMN for this node's children */
    double width;          /* offset 8: positive fixed border-box width */
    double height;         /* offset 16: positive fixed border-box height */
    double padding;        /* offset 24: uniform on all four sides, nonnegative */
    double gap;            /* offset 32: between successive direct children only, nonnegative */
    uint32_t rgba;         /* offset 40: straight 0xRRGGBBAA, as an integer */
    uint32_t reserved;     /* offset 44: must be zero */
} lf_ui_node;              /* size 48 */

typedef struct lf_ui_rect {
    double x;              /* offset 0: absolute scene coordinate, rightward */
    double y;              /* offset 8: absolute scene coordinate, downward */
    double width;          /* offset 16 */
    double height;         /* offset 24 */
    uint32_t rgba;         /* offset 32 */
    uint32_t node_index;   /* offset 36: index in the input array */
} lf_ui_rect;              /* size 40 */

/* C calling convention. The version is checked once before first use of a loaded module. */
uint32_t lf_ui_abi_version(void);

/*
 * Caller owns all buffers. For a valid count (1..LF_UI_MAX_NODES), nodes must be non-null and
 * readable for node_count initialized elements. rects must be non-null and writable for
 * rect_capacity elements when capacity is nonzero (initialization not required); for capacity
 * zero it is ignored and can be NULL. out_count must point to a writable uint32_t slot.
 * All used ranges must be naturally aligned, live, contained in one allocation each, and mutually
 * disjoint. No one may mutate nodes or access rects/out_count during the call. Concurrent calls may
 * share immutable input but must have separate writable ranges. Native retains no pointers.
 * Nullness, alignment, size/address overflow and numeric overlap are checked without dereferencing
 * the pointers. These checks cannot establish accessibility, allocation extent, provenance or
 * lifetime; arbitrary non-null addresses are not safe.
 *
 * On OK, writes exactly node_count rects in input/painter order and sets *out_count to node_count.
 * On BUFFER_TOO_SMALL, sets *out_count to the required size only after the scene validates.
 * INVALID_ARGUMENT and INVALID_COUNT leave even *out_count untouched; other errors set it to zero.
 * No non-OK status writes any rect. Valid rects fit their parent's padded content box; there is no clipping,
 * shrink or wrapping. See docs/rust-ui-spike.md for precision and full subset details.
 * An unexpected Rust unwind during computation becomes PANIC; aborts (including possible OOM or
 * panic=abort builds) and invalid memory are not recoverable through this API.
 */
uint32_t lf_ui_layout_batch(const lf_ui_node *nodes, uint32_t node_count,
                           lf_ui_rect *rects, uint32_t rect_capacity, uint32_t *out_count);

/*
 * Separately opt-in experimental reusable scratch, not a retained tree or invalidation API.
 * These additive exports may be absent from older ABI 1 libraries; resolve them explicitly.
 * create reserves for 0..LF_UI_MAX_NODES nodes. On success it writes a newly owned context;
 * on error the writable, aligned out_context slot is untouched. Allocation failure returns
 * LF_UI_ALLOCATION_FAILED where fallible reservation permits; allocation aborts remain possible.
 * Destroy the context exactly once, before unloading its module. NULL destroy is harmless.
 * The caller MUST serialize every call and destroy on a given context; destroy must never race use.
 * Independent contexts can run concurrently. No caller buffer or callback is retained.
 *
 * Batch has the stateless batch contract/status precedence, plus checks that used ranges do not
 * overlap the context object. Scratch allocation failure can precede tree validation. Callers must
 * also ensure no buffer overlaps context-owned storage.
 * Numeric shape checks cannot establish whether a context or buffer pointer is valid or live.
 * An error leaves rects untouched; ALLOCATION_FAILED sets count to zero. A context is reusable
 * after any reported error, including PANIC (aborts are not recoverable).
 */
typedef struct lf_ui_context lf_ui_context;
uint32_t lf_ui_context_create(uint32_t reserve, lf_ui_context **out_context);
uint32_t lf_ui_context_layout_batch(lf_ui_context *context, const lf_ui_node *nodes,
                                    uint32_t node_count, lf_ui_rect *rects, uint32_t rect_capacity,
                                    uint32_t *out_count);
void lf_ui_context_destroy(lf_ui_context *context);

#ifdef __cplusplus
}
#endif

#endif
