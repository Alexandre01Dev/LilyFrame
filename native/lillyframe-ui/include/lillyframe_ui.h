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

/*
 * Experimental retained-document ABI, versioned separately from the stateless ABI above. These
 * additive exports may be absent from older libraries; resolve them explicitly. Callers check
 * lf_ui_document_abi_version() once after loading AND pass the version they were built for to
 * lf_ui_document_create, which refuses any other value with LF_UI_ABI_MISMATCH.
 *
 * One call applies one whole batch of mutations and writes everything a renderer needs into
 * caller-owned, reusable buffers: the identifiers of inserted nodes and a stream of display-list
 * edits. Native retains no caller pointer and never calls back. A document is not thread-safe:
 * callers MUST serialize every call and destroy on one document; independent documents may run
 * concurrently. Destroy each document exactly once, before unloading the module.
 */
#define LF_UI_DOCUMENT_ABI_VERSION 1u
#define LF_UI_MAX_OPERATIONS 10000u

/* Additional status codes (all calls also use LF_UI_OK, INVALID_ARGUMENT, INVALID_COUNT,
 * INVALID_TREE, INVALID_NODE for an invalid final style, DEPTH_LIMIT, GEOMETRY_LIMIT,
 * BUFFER_TOO_SMALL, PANIC and ALLOCATION_FAILED from above). */
#define LF_UI_ABI_MISMATCH 10u
#define LF_UI_MALFORMED_OPERATION 11u   /* unknown tag, missing/extra reference, nonzero unused field */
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

#define LF_UI_OP_INSERT 1u
#define LF_UI_OP_PATCH 2u
#define LF_UI_OP_MOVE 3u
#define LF_UI_OP_REMOVE_SUBTREE 4u

#define LF_UI_REF_NONE 0u
#define LF_UI_REF_EXISTING 1u
#define LF_UI_REF_INSERTED 2u

#define LF_UI_FIELD_WIDTH 1u
#define LF_UI_FIELD_HEIGHT 2u
#define LF_UI_FIELD_PADDING 4u
#define LF_UI_FIELD_GAP 8u
#define LF_UI_FIELD_DIRECTION 16u
#define LF_UI_FIELD_RGBA 32u
#define LF_UI_FIELD_ALL 63u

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

/*
 * One mutation. Every field the kind does not use must be zero (doubles: +0.0 bit pattern).
 * INSERT: fields = LF_UI_FIELD_ALL and every style value; target NONE; parent NONE only for the
 *         root of an empty document; before NONE (append) or a direct child of parent.
 * PATCH:  target; fields = any subset (0 is a no-op); values outside fields zero.
 * MOVE:   target, parent, optional before; no style. The root cannot move; no cycles.
 * REMOVE_SUBTREE: target only. Removing the root empties the document.
 * Style values are validated against the final tree of the batch, not per operation.
 */
typedef struct lf_ui_op {
    uint32_t kind;          /* offset 0: LF_UI_OP_* */
    uint32_t fields;        /* offset 4: LF_UI_FIELD_* mask */
    uint32_t direction;     /* offset 8: LF_UI_ROW or LF_UI_COLUMN */
    uint32_t rgba;          /* offset 12: straight 0xRRGGBBAA */
    lf_ui_node_ref target;  /* offset 16 */
    lf_ui_node_ref parent;  /* offset 40 */
    lf_ui_node_ref before;  /* offset 64 */
    double width;           /* offset 88 */
    double height;          /* offset 96 */
    double padding;         /* offset 104 */
    double gap;             /* offset 112 */
} lf_ui_op;                 /* size 120 */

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
    uint32_t placed_count;       /* offset 44: nodes whose box this batch computed */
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
 * STALE_REVISION, operation errors (in order), final validation errors, BUFFER_TOO_SMALL.
 * BUFFER_TOO_SMALL reports both required capacities; retrying the same batch with them succeeds.
 * PANIC poisons the document (committed state is kept but every later call but destroy fails).
 */
uint32_t lf_ui_document_apply(lf_ui_document *document, uint64_t expected_revision,
                              const lf_ui_op *operations, uint32_t operation_count,
                              lf_ui_node_id *inserted, uint32_t inserted_capacity,
                              lf_ui_scene_command *commands, uint32_t command_capacity,
                              lf_ui_batch_result *out_result);

/* Copies the committed painter-ordered scene (for a first frame or a resynchronization). Writes
 * out_info for every status except INVALID_ARGUMENT; BUFFER_TOO_SMALL writes no item. */
uint32_t lf_ui_document_read_scene(lf_ui_document *document, lf_ui_scene_item *items,
                                   uint32_t item_capacity, lf_ui_scene_info *out_info);

/*
 * Hit-testing and batched pointer events (document ABI 1). Hit-testing reads the committed scene: a
 * box contains (x, y) when x <= px < x + width and y <= py < y + height (half-open). The topmost
 * node is found by descending from the root into the last child, in painter order, containing the
 * point; every node on that path is hovered. Non-finite coordinates are LF_UI_MALFORMED_INPUT.
 *
 * Each pointer (any host id, at most LF_UI_MAX_POINTERS at once) keeps its hover chain and pressed
 * buttons. Each input diffs the old and new chains by tree position: LEAVE for the old tail,
 * deepest first, then ENTER for the new tail, outermost first, then the input's own MOVE/DOWN/UP on
 * the new target (none when the point is outside the root). A LEAVE input leaves the whole chain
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

#ifdef __cplusplus
}
#endif

#endif
