#ifndef LILYFRAME_UI_H
#define LILYFRAME_UI_H

#include <stdint.h>

#if UINTPTR_MAX != UINT64_MAX
#error "The experimental LilyFrame UI ABI requires a 64-bit target"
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

/*
 * Experimental retained-document ABI, versioned separately from the stateless ABI above. These
 * additive exports may be absent from older libraries; resolve them explicitly. Callers check
 * lf_ui_document_abi_version() once after loading AND pass the version they were built for to
 * lf_ui_document_create, which refuses any other value with LF_UI_ABI_MISMATCH.
 *
 * One call applies one whole batch of mutations and writes everything a renderer needs into
 * caller-owned, reusable buffers: the identifiers of inserted nodes and a stream of display-list
 * edits. Native retains no caller pointer, and calls back only into the measure callback passed to
 * lf_ui_document_apply, during that call (see lf_ui_measure_fn). A document is not thread-safe:
 * callers MUST serialize every call and destroy on one document; independent documents may run
 * concurrently. Destroy each document exactly once, before unloading the module.
 *
 * Document ABI 2: each node carries a flexbox style (lf_ui_style) and the document is laid out by
 * the library's flex engine, a port of LilyFrame.Layout (CSS Flexbox, block stacking without
 * margin collapse, relative and absolute positioning), with the same results. The root is laid out
 * with an indefinite available size (an auto root fits its content); boxes are absolute scene
 * coordinates. Children may overflow their parent.
 * Document ABI 3: a node can be a measured leaf (text, an image) whose content box the host sizes
 * through a measure callback, as LilyFrame.Layout's IContentMeasurer: lf_ui_style gains its
 * content kind and key (16 bytes), so lf_ui_op is 536 bytes. Document ABIs 1 (fixed boxes) and 2
 * (flexbox without measured leaves) are refused.
 * The layout recurses once per tree level: the deepest tree (LF_UI_MAX_DEPTH levels) needs about
 * 0.5 MB of stack in a release build of the library (about 1.4 MB in a debug build).
 */
#define LF_UI_DOCUMENT_ABI_VERSION 3u
#define LF_UI_MAX_OPERATIONS 10000u

/* Additional status codes (all calls also use LF_UI_OK, INVALID_ARGUMENT, INVALID_COUNT,
 * INVALID_TREE, INVALID_NODE for an invalid final style, DEPTH_LIMIT, GEOMETRY_LIMIT for a box
 * beyond +-LF_UI_MAX_COORDINATE, BUFFER_TOO_SMALL, PANIC and ALLOCATION_FAILED from above). */
#define LF_UI_ABI_MISMATCH 10u
#define LF_UI_MALFORMED_OPERATION 11u   /* unknown tag, missing/extra reference, nonzero unused or reserved field */
#define LF_UI_STALE_REVISION 12u        /* expected_revision is not the committed revision */
#define LF_UI_REVISION_EXHAUSTED 13u
#define LF_UI_DOCUMENT_EPOCH_EXHAUSTED 14u
#define LF_UI_NODE_LIMIT 15u            /* more than LF_UI_MAX_NODES live nodes or arena slots */
#define LF_UI_WORK_LIMIT 16u            /* cumulative per-batch traversal budget exceeded */
#define LF_UI_INVALID_REFERENCE 17u     /* a temporary reference to a non-earlier or non-insert op */
#define LF_UI_WRONG_DOCUMENT 18u        /* an identifier from another document */
#define LF_UI_STALE_ID 19u              /* a removed node, or a reused slot's old generation */
#define LF_UI_INVALID_PARENT 20u
#define LF_UI_INVALID_ANCHOR 21u        /* "before" is not a direct child of the parent */
#define LF_UI_ROOT_OPERATION 22u        /* second root, moving the root, or a parentless child */
#define LF_UI_CYCLE 23u                 /* moving a node below itself */
#define LF_UI_GENERATION_EXHAUSTED 24u
#define LF_UI_DOCUMENT_POISONED 25u     /* an earlier PANIC; only destroy remains valid */
/* 26..28 are the pointer statuses below. */
#define LF_UI_MEASUREMENT_FAILED 29u    /* a measured leaf had to be laid out and no callback was given,
                                           or the callback did not answer every request; error_node */
#define LF_UI_INVALID_MEASUREMENT 30u   /* the callback answered a non-finite or negative size; error_node */
#define LF_UI_REENTRANT_CALL 31u        /* a call on this document from inside its own measure callback */

#define LF_UI_OP_INSERT 1u
#define LF_UI_OP_PATCH 2u
#define LF_UI_OP_MOVE 3u
#define LF_UI_OP_REMOVE_SUBTREE 4u

#define LF_UI_REF_NONE 0u
#define LF_UI_REF_EXISTING 1u
#define LF_UI_REF_INSERTED 2u

/* lf_ui_style fields, one bit each (lf_ui_op.fields). */
#define LF_UI_FIELD_DISPLAY (1u << 0)
#define LF_UI_FIELD_DIRECTION (1u << 1)
#define LF_UI_FIELD_WRAP (1u << 2)
#define LF_UI_FIELD_JUSTIFY_CONTENT (1u << 3)
#define LF_UI_FIELD_ALIGN_ITEMS (1u << 4)
#define LF_UI_FIELD_ALIGN_SELF (1u << 5)
#define LF_UI_FIELD_ALIGN_CONTENT (1u << 6)
#define LF_UI_FIELD_POSITION (1u << 7)
#define LF_UI_FIELD_OVERFLOW (1u << 8)
#define LF_UI_FIELD_BOX_SIZING (1u << 9)
#define LF_UI_FIELD_ORDER (1u << 10)
#define LF_UI_FIELD_RGBA (1u << 11)         /* the only field that never affects layout */
#define LF_UI_FIELD_GROW (1u << 12)
#define LF_UI_FIELD_SHRINK (1u << 13)
#define LF_UI_FIELD_ASPECT_RATIO (1u << 14)
#define LF_UI_FIELD_BASIS (1u << 15)
#define LF_UI_FIELD_WIDTH (1u << 16)
#define LF_UI_FIELD_HEIGHT (1u << 17)
#define LF_UI_FIELD_MIN_WIDTH (1u << 18)
#define LF_UI_FIELD_MIN_HEIGHT (1u << 19)
#define LF_UI_FIELD_MAX_WIDTH (1u << 20)
#define LF_UI_FIELD_MAX_HEIGHT (1u << 21)
#define LF_UI_FIELD_ROW_GAP (1u << 22)
#define LF_UI_FIELD_COLUMN_GAP (1u << 23)
#define LF_UI_FIELD_PADDING (1u << 24)
#define LF_UI_FIELD_MARGIN (1u << 25)
#define LF_UI_FIELD_INSET (1u << 26)
#define LF_UI_FIELD_BORDER (1u << 27)
#define LF_UI_FIELD_CONTENT (1u << 28)      /* content_kind and content together */
#define LF_UI_FIELD_ALL ((1u << 29) - 1u)

/* Style tags, numbered as LilyFrame.Layout declares its enumerations. Any other value is
 * LF_UI_MALFORMED_OPERATION. */
#define LF_UI_DISPLAY_FLEX 0u
#define LF_UI_DISPLAY_BLOCK 1u
#define LF_UI_DISPLAY_NONE 2u
#define LF_UI_DIRECTION_ROW 0u
#define LF_UI_DIRECTION_ROW_REVERSE 1u
#define LF_UI_DIRECTION_COLUMN 2u
#define LF_UI_DIRECTION_COLUMN_REVERSE 3u
#define LF_UI_WRAP_NO_WRAP 0u
#define LF_UI_WRAP_WRAP 1u
#define LF_UI_WRAP_WRAP_REVERSE 2u
#define LF_UI_JUSTIFY_FLEX_START 0u
#define LF_UI_JUSTIFY_FLEX_END 1u
#define LF_UI_JUSTIFY_CENTER 2u
#define LF_UI_JUSTIFY_SPACE_BETWEEN 3u
#define LF_UI_JUSTIFY_SPACE_AROUND 4u
#define LF_UI_JUSTIFY_SPACE_EVENLY 5u
#define LF_UI_ALIGN_AUTO 0u             /* align_self only: align_items AUTO is LF_UI_INVALID_NODE */
#define LF_UI_ALIGN_FLEX_START 1u
#define LF_UI_ALIGN_FLEX_END 2u
#define LF_UI_ALIGN_CENTER 3u
#define LF_UI_ALIGN_STRETCH 4u
#define LF_UI_ALIGN_BASELINE 5u         /* laid out as FLEX_END: there is no text baseline yet */
#define LF_UI_ALIGN_CONTENT_FLEX_START 0u
#define LF_UI_ALIGN_CONTENT_FLEX_END 1u
#define LF_UI_ALIGN_CONTENT_CENTER 2u
#define LF_UI_ALIGN_CONTENT_STRETCH 3u
#define LF_UI_ALIGN_CONTENT_SPACE_BETWEEN 4u
#define LF_UI_ALIGN_CONTENT_SPACE_AROUND 5u
#define LF_UI_ALIGN_CONTENT_SPACE_EVENLY 6u
#define LF_UI_POSITION_RELATIVE 0u
#define LF_UI_POSITION_ABSOLUTE 1u
#define LF_UI_OVERFLOW_VISIBLE 0u
#define LF_UI_OVERFLOW_HIDDEN 1u
#define LF_UI_OVERFLOW_SCROLL 2u
#define LF_UI_OVERFLOW_AUTO 3u
#define LF_UI_OVERFLOW_CLIP 4u
#define LF_UI_BOX_SIZING_CONTENT_BOX 0u
#define LF_UI_BOX_SIZING_BORDER_BOX 1u
#define LF_UI_LENGTH_AUTO 0u
#define LF_UI_LENGTH_POINTS 1u
#define LF_UI_LENGTH_PERCENT 2u         /* 0..100, of the containing block (margins and padding: its width) */
#define LF_UI_CONTENT_NONE 0u           /* laid out by its style */
#define LF_UI_CONTENT_MEASURED 1u       /* a leaf the measure callback sizes; content is the host's key */
#define LF_UI_MEASURE_UNDEFINED 0u      /* max-content */
#define LF_UI_MEASURE_EXACTLY 1u        /* exactly size */
#define LF_UI_MEASURE_AT_MOST 2u        /* at most size */
#define LF_UI_MEASURE_MIN_CONTENT 3u    /* the smallest unbreakable contribution */

#define LF_UI_SCENE_INSERT 1u
#define LF_UI_SCENE_REMOVE 2u
#define LF_UI_SCENE_MOVE 3u
#define LF_UI_SCENE_UPDATE 4u

#define LF_UI_NO_OPERATION UINT32_MAX

/* A node identity, stable while the node lives. All-zero means "no node"; document and generation
 * of a real node are never zero. Identities do not survive unloading the module. */
typedef struct lf_ui_node_id {
    uint64_t document;     /* offset 0: process-unique document epoch */
    uint32_t slot;         /* offset 8 */
    uint32_t generation;   /* offset 12 */
} lf_ui_node_id;           /* size 16 */

typedef struct lf_ui_node_ref {
    uint32_t kind;         /* offset 0: LF_UI_REF_* */
    uint32_t operation;    /* offset 4: REF_INSERTED: index of an earlier INSERT op in this batch; else 0 */
    lf_ui_node_id id;      /* offset 8: REF_EXISTING: a committed node; else all zero */
} lf_ui_node_ref;          /* size 24 */

/* A CSS length. AUTO: value and reserved zero. POINTS or PERCENT: reserved zero. */
typedef struct lf_ui_length {
    uint32_t unit;          /* offset 0: LF_UI_LENGTH_* */
    uint32_t reserved;      /* offset 4: zero */
    double value;           /* offset 8 */
} lf_ui_length;             /* size 16 */

typedef struct lf_ui_edge_lengths {
    lf_ui_length left;      /* offset 0 */
    lf_ui_length top;       /* offset 16 */
    lf_ui_length right;     /* offset 32 */
    lf_ui_length bottom;    /* offset 48 */
} lf_ui_edge_lengths;       /* size 64 */

typedef struct lf_ui_edges {
    double left;            /* offset 0 */
    double top;             /* offset 8 */
    double right;           /* offset 16 */
    double bottom;          /* offset 24 */
} lf_ui_edges;              /* size 32 */

/*
 * A node's resolved flexbox style and color: the fields of LilyFrame.Layout's LayoutStyle. A
 * zero-filled record is NOT the initial style (a zeroed length is AUTO, so its margins are auto,
 * its shrink 0 and its align_items AUTO, which is invalid). The CSS initial style is: display
 * FLEX, direction ROW, wrap NO_WRAP, justify FLEX_START, align_items STRETCH, align_self AUTO,
 * align_content STRETCH, position RELATIVE, overflow VISIBLE, box_sizing CONTENT_BOX, order 0,
 * grow 0, shrink 1, aspect_ratio none (0), basis/width/height/min/max AUTO, gaps 0, padding 0,
 * margin 0, inset AUTO, border 0.
 * Validity, checked on the final tree of the batch as L5 checks it (LF_UI_INVALID_NODE otherwise):
 * every double is finite; grow, shrink, border, padding, gaps and every size are nonnegative
 * (margins and insets may be negative); aspect_ratio is 0 (none) or positive; align_items is not
 * AUTO; a MEASURED node has no children (L5: a measured node must be a leaf).
 * Content: NONE (content 0) or MEASURED with any 64-bit key naming the content for the host. The
 * document keeps the callback's answers for a leaf until its style or key changes: give changed
 * content a new key (a revision counter in some bits, for example).
 */
typedef struct lf_ui_style {
    uint32_t display;           /* offset 0: LF_UI_DISPLAY_* */
    uint32_t direction;         /* offset 4: LF_UI_DIRECTION_* */
    uint32_t wrap;              /* offset 8: LF_UI_WRAP_* */
    uint32_t justify_content;   /* offset 12: LF_UI_JUSTIFY_* */
    uint32_t align_items;       /* offset 16: LF_UI_ALIGN_* */
    uint32_t align_self;        /* offset 20: LF_UI_ALIGN_* */
    uint32_t align_content;     /* offset 24: LF_UI_ALIGN_CONTENT_* */
    uint32_t position;          /* offset 28: LF_UI_POSITION_* */
    uint32_t overflow;          /* offset 32: LF_UI_OVERFLOW_* */
    uint32_t box_sizing;        /* offset 36: LF_UI_BOX_SIZING_* */
    int32_t order;              /* offset 40 */
    uint32_t rgba;              /* offset 44: straight 0xRRGGBBAA; never affects layout */
    double grow;                /* offset 48 */
    double shrink;              /* offset 56 */
    double aspect_ratio;        /* offset 64: width / height; the +0.0 bit pattern means none */
    lf_ui_length basis;         /* offset 72 */
    lf_ui_length width;         /* offset 88 */
    lf_ui_length height;        /* offset 104 */
    lf_ui_length min_width;     /* offset 120 */
    lf_ui_length min_height;    /* offset 136 */
    lf_ui_length max_width;     /* offset 152 */
    lf_ui_length max_height;    /* offset 168 */
    lf_ui_length row_gap;       /* offset 184 */
    lf_ui_length column_gap;    /* offset 200 */
    lf_ui_edge_lengths padding; /* offset 216 */
    lf_ui_edge_lengths margin;  /* offset 280 */
    lf_ui_edge_lengths inset;   /* offset 344 */
    lf_ui_edges border;         /* offset 408 */
    uint32_t content_kind;      /* offset 440: LF_UI_CONTENT_* */
    uint32_t content_reserved;  /* offset 444: zero, whatever the mask */
    uint64_t content;           /* offset 448: the host's key for a MEASURED leaf; zero for NONE */
} lf_ui_style;                  /* size 456 */

/*
 * One mutation. Every field the kind does not use must be zero (doubles: +0.0 bit pattern).
 * INSERT: fields = LF_UI_FIELD_ALL and a complete style; target NONE; parent NONE only for the
 *         root of an empty document; before NONE (append) or a direct child of parent.
 * PATCH:  target; fields = any subset (0 is a no-op); style members outside fields zero.
 * MOVE:   target, parent, optional before; fields 0 and a zero style. The root cannot move; no cycles.
 * REMOVE_SUBTREE: target only. Removing the root empties the document.
 * Tags and reserved fields are checked per operation (LF_UI_MALFORMED_OPERATION); style values
 * are validated against the final tree of the batch, not per operation (LF_UI_INVALID_NODE).
 */
typedef struct lf_ui_op {
    uint32_t kind;          /* offset 0: LF_UI_OP_* */
    uint32_t fields;        /* offset 4: LF_UI_FIELD_* mask */
    lf_ui_node_ref target;  /* offset 8 */
    lf_ui_node_ref parent;  /* offset 32 */
    lf_ui_node_ref before;  /* offset 56 */
    lf_ui_style style;      /* offset 80 */
} lf_ui_op;                 /* size 536 */

/* One axis of a measure request: LF_UI_MEASURE_*; size is set for EXACTLY and AT_MOST, else 0. */
typedef struct lf_ui_measure_axis {
    uint32_t mode;          /* offset 0: LF_UI_MEASURE_* */
    uint32_t reserved;      /* offset 4: zero */
    double size;            /* offset 8: the content-box size (padding and border excluded) */
} lf_ui_measure_axis;       /* size 16 */

/* What the document asks of its host: the content box of a measured leaf, for one constraint. */
typedef struct lf_ui_measure_request {
    lf_ui_node_id node;     /* offset 0: the measured leaf */
    uint64_t content;       /* offset 16: its content key */
    lf_ui_measure_axis width;  /* offset 24 */
    lf_ui_measure_axis height; /* offset 40 */
} lf_ui_measure_request;    /* size 56 */

typedef struct lf_ui_size {
    double width;           /* offset 0 */
    double height;          /* offset 8 */
} lf_ui_size;               /* size 16 */

/*
 * The host's measurer, passed to lf_ui_document_apply with an opaque context. Called only during
 * that call, synchronously on the calling thread, zero or more times, each time for the requests
 * the document has not answered before for that content (answers are kept). It writes `count`
 * content-box sizes (finite, nonnegative; EXACTLY and AT_MOST are enforced by the document, as L5
 * does) and returns how many it wrote: anything but `count` is LF_UI_MEASUREMENT_FAILED. The
 * pointers are valid for the call only. It must be deterministic for a content key, return
 * normally (no longjmp or unwinding across it), and not call this document: every such call
 * returns LF_UI_REENTRANT_CALL with an empty result (destroy is ignored). count is 1 today; the
 * array form lets a later version batch independent requests without changing this signature.
 */
typedef uint32_t (*lf_ui_measure_fn)(void *context, const lf_ui_measure_request *requests,
                                     uint32_t count, lf_ui_size *sizes);

/*
 * One display-list edit. Replaying a batch's commands in order onto the previous painter-ordered
 * list (a node then its descendants, children in order) yields the new list. Structural commands
 * come first, in operation order, and describe each intermediate step:
 *   INSERT node after `after` (all-zero after: at the front);
 *   REMOVE the run node..last (a whole subtree, contiguous in painter order);
 *   MOVE the run node..last to just after `after`, which is never inside the run.
 * UPDATE commands follow: the complete new box and color of a live node that is new or whose box or
 * color changed. Unchanged nodes are not emitted. The relative order of UPDATEs is unspecified.
 * A batch emits no command exactly when its scene revision does not advance.
 */
typedef struct lf_ui_scene_command {
    uint32_t kind;          /* offset 0: LF_UI_SCENE_* */
    uint32_t rgba;          /* offset 4: UPDATE */
    lf_ui_node_id node;     /* offset 8 */
    lf_ui_node_id last;     /* offset 24: REMOVE and MOVE */
    lf_ui_node_id after;    /* offset 40: INSERT and MOVE */
    double x;               /* offset 56: UPDATE, absolute scene coordinates */
    double y;               /* offset 64 */
    double width;           /* offset 72 */
    double height;          /* offset 80 */
} lf_ui_scene_command;      /* size 88 */

typedef struct lf_ui_scene_item {
    lf_ui_node_id id;       /* offset 0 */
    double x;               /* offset 16 */
    double y;               /* offset 24 */
    double width;           /* offset 32 */
    double height;          /* offset 40 */
    uint32_t rgba;          /* offset 48 */
    uint32_t reserved;      /* offset 52: zero */
} lf_ui_scene_item;         /* size 56 */

typedef struct lf_ui_batch_result {
    uint64_t document_revision;  /* offset 0: committed revision after the call */
    uint64_t scene_revision;     /* offset 8 */
    lf_ui_node_id error_node;    /* offset 16: node whose final style/geometry failed, else zero */
    uint32_t inserted_count;     /* offset 32: OK: ids written; BUFFER_TOO_SMALL: required */
    uint32_t command_count;      /* offset 36: OK: commands written; BUFFER_TOO_SMALL: required */
    uint32_t error_operation;    /* offset 40: failing op index, or LF_UI_NO_OPERATION */
    uint32_t placed_count;       /* offset 44: nodes whose layout this batch computed (results reused
                                    from earlier batches are not counted; a color change computes none) */
} lf_ui_batch_result;            /* size 48 */

typedef struct lf_ui_scene_info {
    uint64_t document_revision;  /* offset 0 */
    uint64_t scene_revision;     /* offset 8 */
    uint32_t item_count;         /* offset 16: live nodes (required capacity) */
    uint32_t reserved;           /* offset 20: zero */
} lf_ui_scene_info;              /* size 24 */

typedef struct lf_ui_document lf_ui_document;

uint32_t lf_ui_document_abi_version(void);

/* abi_version must equal LF_UI_DOCUMENT_ABI_VERSION; reserve is 0..LF_UI_MAX_NODES nodes of
 * storage. On success writes a newly owned document; on error the out slot is untouched. */
uint32_t lf_ui_document_create(uint32_t abi_version, uint32_t reserve, lf_ui_document **out_document);

/*
 * Applies operation_count (0..LF_UI_MAX_OPERATIONS) operations as one transaction against
 * expected_revision. All or nothing: on any status other than OK the committed document, its
 * identifiers and revisions are unchanged and no id or command is written.
 * On OK, writes inserted_count ids in insert-operation order (all-zero for a node inserted and
 * removed in the same batch) and command_count commands.
 * Buffers with zero capacity (or zero operations) may be NULL. Every used range must be naturally
 * aligned, live, in one allocation, disjoint from every other range and from the document, and not
 * accessed by anyone else during the call. Shape and overlap are checked numerically without
 * dereferencing; these checks cannot prove a pointer valid.
 * out_result is written for every status except INVALID_ARGUMENT, which writes nothing. Status
 * precedence: INVALID_ARGUMENT, DOCUMENT_POISONED, INVALID_COUNT, MALFORMED_OPERATION,
 * STALE_REVISION, operation errors (in order), final validation errors (MEASUREMENT_FAILED and
 * INVALID_MEASUREMENT among them, found while laying out), BUFFER_TOO_SMALL.
 * measure (NULL when the batch needs no measurement) and measure_context: see lf_ui_measure_fn.
 * A batch that has to lay out a measured leaf without an answer it can reuse calls measure;
 * without one it fails with MEASUREMENT_FAILED. A call from inside measure returns REENTRANT_CALL.
 * BUFFER_TOO_SMALL reports both required capacities; retrying the same batch with them succeeds.
 * PANIC poisons the document (committed state is kept but every later call but destroy fails).
 */
uint32_t lf_ui_document_apply(lf_ui_document *document, uint64_t expected_revision,
                              const lf_ui_op *operations, uint32_t operation_count,
                              lf_ui_node_id *inserted, uint32_t inserted_capacity,
                              lf_ui_scene_command *commands, uint32_t command_capacity,
                              lf_ui_measure_fn measure, void *measure_context,
                              lf_ui_batch_result *out_result);

/* Copies the committed painter-ordered scene (for a first frame or a resynchronization). Writes
 * out_info for every status except INVALID_ARGUMENT; BUFFER_TOO_SMALL writes no item. */
uint32_t lf_ui_document_read_scene(lf_ui_document *document, lf_ui_scene_item *items,
                                   uint32_t item_capacity, lf_ui_scene_info *out_info);

/*
 * Hit-testing and batched pointer events (document ABI 2). Hit-testing reads the committed scene: a
 * box contains (x, y) when x <= px < x + width and y <= py < y + height (half-open). The topmost
 * node is the last one in painter order whose box contains the point; children may overflow their
 * parent, so a node can be hit outside its parent's box. The target and all its ancestors are
 * hovered, as in the DOM. Non-finite coordinates are LF_UI_MALFORMED_INPUT.
 *
 * Each pointer (any host id, at most LF_UI_MAX_POINTERS at once) keeps its hover chain and pressed
 * buttons. Each input diffs the old and new chains by tree position: LEAVE for the old tail,
 * deepest first, then ENTER for the new tail, outermost first, then the input's own MOVE/DOWN/UP on
 * the new target (none when no box contains the point). A LEAVE input leaves the whole chain
 * and releases every button; a LEAVE for an unknown pointer is a no-op. Hover changes only on
 * inputs: after a batch of mutations, a host may resend the last position. A pointer with no
 * hovered node and no pressed button is forgotten. Events for a removed node carry
 * LF_UI_EVENT_TARGET_REMOVED and zero local coordinates.
 * All or nothing: on any status other than OK no pointer state changes and no event is written;
 * BUFFER_TOO_SMALL reports the required count, and retrying with it gives the same events.
 */
#define LF_UI_MAX_POINTERS 16u
#define LF_UI_MAX_POINTER_INPUTS 10000u
#define LF_UI_MALFORMED_INPUT 26u   /* unknown kind, nonzero reserved, button misuse, NaN/Inf */
#define LF_UI_POINTER_LIMIT 27u     /* a new pointer while LF_UI_MAX_POINTERS are tracked */
#define LF_UI_POINTER_SEQUENCE 28u  /* DOWN of a pressed button or UP of a released one */

#define LF_UI_POINTER_MOVE 1u
#define LF_UI_POINTER_DOWN 2u
#define LF_UI_POINTER_UP 3u
#define LF_UI_POINTER_LEAVE 4u      /* left the surface or cancelled; x and y must be +0.0 */

#define LF_UI_EVENT_ENTER 1u
#define LF_UI_EVENT_LEAVE 2u
#define LF_UI_EVENT_DOWN 3u
#define LF_UI_EVENT_UP 4u
#define LF_UI_EVENT_MOVE 5u
#define LF_UI_EVENT_TARGET_REMOVED 1u

typedef struct lf_ui_pointer_input {
    uint32_t kind;          /* offset 0: LF_UI_POINTER_* */
    uint32_t pointer;       /* offset 4: host pointer id */
    uint32_t button;        /* offset 8: DOWN/UP: 0..31; otherwise 0 */
    uint32_t reserved;      /* offset 12: zero */
    double x;               /* offset 16: scene coordinates */
    double y;               /* offset 24 */
} lf_ui_pointer_input;      /* size 32 */

typedef struct lf_ui_pointer_event {
    uint32_t kind;          /* offset 0: LF_UI_EVENT_* */
    uint32_t pointer;       /* offset 4 */
    uint32_t button;        /* offset 8: DOWN/UP events; otherwise 0 */
    uint32_t input;         /* offset 12: index of the input that produced the event */
    lf_ui_node_id target;   /* offset 16 */
    double x;               /* offset 32: scene coordinates of the input (zero for LEAVE inputs) */
    double y;               /* offset 40 */
    double local_x;         /* offset 48: relative to the target's box origin */
    double local_y;         /* offset 56 */
    uint32_t flags;         /* offset 64: LF_UI_EVENT_TARGET_REMOVED */
    uint32_t buttons;       /* offset 68: pressed-button mask after the input */
} lf_ui_pointer_event;      /* size 72 */

typedef struct lf_ui_point {
    double x;
    double y;
} lf_ui_point;              /* size 16 */

typedef struct lf_ui_pointer_result {
    uint64_t scene_revision; /* offset 0: the committed scene the inputs were tested against */
    uint32_t count;          /* offset 8: OK: events/hits written; BUFFER_TOO_SMALL: required */
    uint32_t error_input;    /* offset 12: failing input or point, or LF_UI_NO_OPERATION */
} lf_ui_pointer_result;      /* size 16 */

/* 0..LF_UI_MAX_POINTER_INPUTS inputs, applied in order. Buffer and status rules as for apply. */
uint32_t lf_ui_document_pointer_events(lf_ui_document *document, const lf_ui_pointer_input *inputs,
                                       uint32_t input_count, lf_ui_pointer_event *events,
                                       uint32_t event_capacity, lf_ui_pointer_result *out_result);

/* One id per point (all zero where no node is hit); hit_capacity must be at least point_count. */
uint32_t lf_ui_document_hit_test(lf_ui_document *document, const lf_ui_point *points,
                                 uint32_t point_count, lf_ui_node_id *hits, uint32_t hit_capacity,
                                 lf_ui_pointer_result *out_result);

void lf_ui_document_destroy(lf_ui_document *document);

/*
 * Experimental text-measurement ABI, versioned separately (lf_ui_text_abi_version); these additive
 * exports may be absent from older libraries. A host describes each font once (its line metrics
 * and glyph advances at a pixel size, as its rasterizer reports them: FrogEngine's FreeType gives
 * integer advances, ascent, descent and line gap) and measures text with it, typically from the
 * document's measure callback. The rules are the library's, the same on every host:
 * white-space: normal (spaces, tabs, line feeds, carriage returns and form feeds collapse into one
 * space; a space at a line's start or end takes no room), breaks at those spaces only (a word wider
 * than the line overflows it), greedy lines, advances scaled from the font's pixel size to the
 * style's font size plus the letter spacing after every character, and lines of line_height times
 * the font size, or of the font's ascent - descent + line gap (scaled) when line_height is 0
 * (normal). For one line at the font's own size without letter spacing, the width is the sum of the
 * advances, as FrogEngine's font_measure_text computes it. Requests: UNDEFINED (max-content) is one
 * line; MIN_CONTENT is the widest word, with the lines that width needs; EXACTLY and AT_MOST wrap
 * at their size (AT_MOST reports the widest line). The height axis is ignored. Text with no word is
 * 0 x 0. A font is immutable: measuring with one font from several threads at once is safe.
 */
#define LF_UI_TEXT_ABI_VERSION 1u
#define LF_UI_INVALID_FONT 32u          /* a metric or glyph out of range, unsorted glyphs, nonzero reserved */
#define LF_UI_INVALID_TEXT 33u          /* the text is not well-formed UTF-8 */
#define LF_UI_INVALID_TEXT_STYLE 34u    /* font_size not positive, a negative line height or letter spacing, NaN/Inf */
#define LF_UI_MALFORMED_REQUEST 35u     /* unknown mode, nonzero reserved, a size on UNDEFINED or MIN_CONTENT, NaN/Inf/negative */
#define LF_UI_MAX_TEXT_BYTES (1u << 24)

typedef struct lf_ui_text_font lf_ui_text_font;

/* A font's line metrics at pixel_size, FreeType's signs: descent is zero or negative. */
typedef struct lf_ui_font_metrics {
    double pixel_size;      /* offset 0: > 0 */
    double ascent;          /* offset 8: >= 0 */
    double descent;         /* offset 16: <= 0 */
    double line_gap;        /* offset 24: >= 0 */
    double missing_advance; /* offset 32: >= 0, for a character with no glyph (0: FrogEngine skips it) */
} lf_ui_font_metrics;       /* size 40 */

typedef struct lf_ui_glyph_advance {
    uint32_t codepoint;     /* offset 0: a Unicode scalar value, strictly increasing along the table */
    uint32_t reserved;      /* offset 4: zero */
    double advance;         /* offset 8: >= 0, at the font's pixel size */
} lf_ui_glyph_advance;      /* size 16 */

typedef struct lf_ui_text_style {
    double font_size;       /* offset 0: > 0 */
    double line_height;     /* offset 8: a multiple of font_size, or 0 for normal */
    double letter_spacing;  /* offset 16: >= 0 (negative spacing is not supported yet) */
} lf_ui_text_style;         /* size 24 */

uint32_t lf_ui_text_abi_version(void);

/* abi_version must equal LF_UI_TEXT_ABI_VERSION (else LF_UI_ABI_MISMATCH). glyphs may be NULL when
 * glyph_count is 0; at most 0x110000 glyphs. Writes *out_font only on OK. */
uint32_t lf_ui_text_font_create(uint32_t abi_version, const lf_ui_font_metrics *metrics,
                                const lf_ui_glyph_advance *glyphs, uint32_t glyph_count,
                                lf_ui_text_font **out_font);

/* Destroy each font exactly once, after its last use and before unloading the module; NULL is a no-op. */
void lf_ui_text_font_destroy(lf_ui_text_font *font);

/* The content box of length bytes of UTF-8 (at most LF_UI_MAX_TEXT_BYTES; text may be NULL when
 * length is 0) for request, whose node and content are ignored (pass the document's request as is).
 * Writes *out_size only on OK; out_size must not overlap an input. */
uint32_t lf_ui_text_measure(const lf_ui_text_font *font, const uint8_t *text, uint32_t length,
                            const lf_ui_text_style *style, const lf_ui_measure_request *request,
                            lf_ui_size *out_size);

#ifdef __cplusplus
}
#endif

#endif
