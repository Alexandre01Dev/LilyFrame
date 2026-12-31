#ifndef LILYFRAME_UI_H
#define LILYFRAME_UI_H

#include <stddef.h>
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
 * content kind and key (16 bytes), so lf_ui_op is 536 bytes.
 * Document ABI 4: paint and text in the document, and its display list. lf_ui_style gains a border
 * color, corner radii and a text color (paint only: they never affect layout), and a text leaf
 * (LF_UI_CONTENT_TEXT): a string the document holds, set in one of its fonts (lf_ui_document_add_font)
 * and measured by the library itself with the text ABI's rules, without the measure callback. The
 * strings come from one UTF-8 buffer per batch passed to lf_ui_document_apply. lf_ui_style is 536
 * bytes and lf_ui_op 616. lf_ui_document_read_paint writes the display list a renderer draws (see
 * there).
 * Document ABI 5: input. Hit-testing follows the display list (clips, rounded corners, DISPLAY_NONE);
 * pointer events gain PRESS, RELEASE and CLICK, and bubbling events their propagation paths in a
 * second output buffer (lf_ui_pointer_event is 80 bytes, lf_ui_pointer_result 24); node states
 * (lf_ui_document_node_states).
 * Document ABI 6: focus and keyboard. lf_ui_style gains a semantic block (focus and tab index, role
 * and accessibility states, a label range reserved for ABI 7) under its own mask, lf_ui_op.semantics:
 * lf_ui_style is 560 bytes and lf_ui_op 648. Pointer batches report focus changes (a first button
 * down focuses); key batches (lf_ui_document_key_events) move focus and route keys to it.
 * Document ABI 7: accessibility. The label range names the node (LF_UI_SEMANTIC_LABEL) and
 * lf_ui_document_read_accessibility exports the accessibility tree.
 * Document ABI 8: positioning. LF_UI_POSITION_STATIC is in flow with its insets ignored and is not a
 * containing block: an absolute box is laid out in the padding box of its nearest ancestor that is not
 * static, or of the root.
 * Document ABI 9: scrollbars. lf_ui_style gains scrollbar_width at its end (568 bytes; lf_ui_op 656, its
 * semantics mask at 648), under LF_UI_FIELD_OVERFLOW.
 * Document ABI 10: block alignment. lf_ui_style's two reserved words become justify_items (offset 444,
 * under LF_UI_FIELD_ALIGN_ITEMS) and justify_self (offset 508, under LF_UI_FIELD_ALIGN_SELF);
 * LF_UI_DISPLAY_FLOW_ROOT is a block container that starts a formatting context. Structures are
 * unchanged.
 * Document ABI 11: text. lf_ui_style gains white_space (offset 568: LF_UI_WHITE_SPACE_*), text_align
 * (572: LF_UI_TEXT_ALIGN_*), line_height_unit (576: LF_UI_LINE_HEIGHT_*, so line height 0 is no longer
 * normal) and a reserved word, all under LF_UI_FIELD_CONTENT (584 bytes; lf_ui_op 672, its semantics
 * mask at 664); letter_spacing may be negative.
 * Document ABI 12: paint order. lf_ui_style's reserved word becomes z_index_kind (offset 580:
 * LF_UI_Z_INDEX_AUTO or _INTEGER) and gains z_index (584, int32) and a reserved word, both under
 * LF_UI_FIELD_POSITION (592 bytes; lf_ui_op 680, its semantics mask at 672). The display list and
 * hit-testing follow CSS 2 Appendix E: in a stacking context (the root; a positioned box, or a flex
 * item, with an integer z-index), its own box, then contexts with a negative z-index, then its
 * in-flow boxes that are not positioned, then positioned boxes with z-index auto or 0 in tree order,
 * then positive z-indexes, ascending; a box keeps every clip of its ancestors. The scene stays in
 * tree order.
 * Document ABI 13: inline formatting. LF_UI_DISPLAY_INLINE, _INLINE_BLOCK and _INLINE_FLEX make a box
 * inline-level: a block container (BLOCK or FLOW_ROOT) lays each run of its consecutive inline-level
 * children (out-of-flow ones may sit between them) out in line boxes, as an anonymous block box. In a
 * line, an INLINE text leaf's words flow and break; an INLINE box with children flows its own
 * inline-level children with them, its left and right margins, borders and padding taking room where
 * it starts and ends and its background and borders painted on each line it is on (its text fields
 * are its own font: its content area and its line box); an INLINE_BLOCK, an INLINE_FLEX, a MEASURED
 * leaf or an INLINE leaf with a size of its own (a width, a height or an aspect ratio: a replaced
 * element) is one unbreakable box on the baseline, its margin box in the line; an INLINE leaf without
 * one is an empty inline box, where the line puts it (on no line, where an empty line would start). LF_UI_CONTENT_BREAK is a forced
 * line break (<br>). A container's text fields (content NONE) are its strut and the alignment of its
 * lines: font (0 for no strut), font_size, line_height and its unit start every line it lays out
 * at the height of an empty line in that font, as CSS does, and text_align places its lines. A flex
 * container blockifies its items: INLINE, INLINE_BLOCK and INLINE_FLEX lay out there as BLOCK,
 * FLOW_ROOT and FLEX. Structures are unchanged.
 * Document ABI 14: vertical-align. lf_ui_style's reserved word becomes vertical_align (offset 588:
 * LF_UI_VERTICAL_ALIGN_*) and gains vertical_align_value (592, a double), both under
 * LF_UI_FIELD_ALIGN_SELF (600 bytes; lf_ui_op 688, its semantics mask at 680): an inline-level box's
 * place in its line (CSS 2.1 10.8.1). BASELINE (0, the initial value) puts its baseline on its parent's
 * (the inline box it is in, or the container); SUB and SUPER lower and raise it by a fifth and a
 * third of the parent's font size and a pixel; TEXT_TOP and TEXT_BOTTOM put its top (bottom) at the
 * top (bottom) of the parent's content area; MIDDLE puts its middle at the parent's baseline plus half
 * its x-height (half its font size); LENGTH raises it by vertical_align_value, PERCENT by that
 * percentage of its own line height (its strut's); TOP and BOTTOM put it, with what it holds, at its
 * line box's top (bottom) after the rest has set the line's height, growing the line if it is taller.
 * An inline box moves what it holds with it. The parent's font is its strut (the container's, or an
 * inline box's own; an inline box without one aligns its children to its parent's). Keywords take
 * vertical_align_value +0.0; a length or percentage is finite. white_space gains LF_UI_WHITE_SPACE_PRE,
 * _PRE_WRAP, _PRE_LINE and _BREAK_SPACES (CSS Text 3): PRE, PRE_WRAP and BREAK_SPACES keep spaces and
 * tabs (a tab is one space's advance for now), PRE_LINE collapses them; all four make each newline
 * (\n, \r\n, \r) a forced break, a newline at the very end starting no line, and give an empty text
 * one empty line (a text field's); PRE never wraps; kept spaces at a line's end hang in PRE_WRAP and
 * take room in PRE and BREAK_SPACES. A text leaf's display list still has one TEXT command a line,
 * empty lines included (no glyph); kept spaces have no glyph.
 * Document ABI 15: tables (CSS 2.1 17). LF_UI_DISPLAY_TABLE, _INLINE_TABLE, _TABLE_ROW_GROUP,
 * _TABLE_HEADER_GROUP, _TABLE_FOOTER_GROUP, _TABLE_ROW, _TABLE_CELL, _TABLE_CAPTION, _TABLE_COLUMN and
 * _TABLE_COLUMN_GROUP (7 to 16). lf_ui_style grows by 40 bytes (640; lf_ui_op 728, its semantics mask at
 * 720) with the table fields, under LF_UI_FIELD_DISPLAY: a table's table_layout (LF_UI_TABLE_LAYOUT_*),
 * border_collapse (LF_UI_BORDER_*) and border_spacing_x/_y (finite, >= 0); a caption's caption_side
 * (LF_UI_CAPTION_*); a cell's column_span and row_span (colspan and rowspan; a column's or column
 * group's span), 0 meaning 1, at most 1000 and 65534; and a reserved word. A cell's vertical_align
 * places its content in its row (BASELINE, TOP, MIDDLE, BOTTOM). Anonymous table boxes are the host's:
 * cells go in rows, rows in a table or a row group.
 * Document ABI 16: grids (CSS Grid 1). LF_UI_DISPLAY_GRID and _INLINE_GRID (17, 18); lf_ui_style grows
 * by 112 bytes (752; lf_ui_op 840, its semantics mask at 832) with the grid fields, under
 * LF_UI_FIELD_DISPLAY: a grid container's grid-template-columns, -rows, grid-template-areas,
 * grid-auto-columns and -rows as strings of the batch's text (offset and length, 0 and 0 for none;
 * the syntax below), its grid_auto_flow (LF_UI_GRID_FLOW_*), a reserved word, and a grid item's
 * grid-row-start, -end, grid-column-start and -end (lf_ui_grid_line). LF_UI_JUSTIFY_STRETCH: a
 * grid's justify-content: normal (its auto tracks share the free room); FLEX_START is start. The
 * strings, lengths resolved to pixels (a string the syntax refuses is LF_UI_INVALID_NODE; one outside
 * the batch's text, LF_UI_INVALID_TEXT):
 *   track list: none (or empty), else line names ([a b]), track sizes and repeat()s separated by
 *     white space; a track size is a breadth (<n>px, <n>%, <n>fr, auto, min-content, max-content; 0
 *     is 0px), minmax(<min>, <max>) (the minimum not in fr) or fit-content(<n>px or <n>%); a breadth or
 *     fit-content()'s argument may be (ABI 51) calc(<n>% + <n>px), min(<n>% + <n>px, <n>px), max() of the same
 *     or clamp(<n>px, <n>%, <n>px), each of their numbers with a minus sign or none;
 *     repeat(<count>, <names and sizes>) with a positive count, auto-fill or auto-fit: at most one
 *     automatic repeat, and then every size of the list fixed (a length or a percentage at one end);
 *   a subgrid's track list (ABI 31): subgrid, then line names ([a b], one list a line) and
 *     repeat(<count or auto-fill>, <line names>) (at most one auto-fill);
 *   auto tracks: one or more track sizes (empty: auto);
 *   template areas: none (or empty), else double-quoted rows of the same number of cells, a cell a
 *     name or a run of dots, each name covering a rectangle: "head head" "nav main";
 *   a name: a CSS identifier, not span nor auto. Numbers are decimal (12, 1.5, .5), never negative,
 *     never with an exponent. The grid layout: docs/rust-ui-grid.md.
 * Document ABI 17: cursors. lf_ui_style grows by 16 bytes (768; lf_ui_op 856, its semantics mask at 848)
 * with cursor (LF_UI_CURSOR_*: INHERIT, then CSS UI 4's keywords in its order), cursor_image (an image
 * the host registered, 0 for none; its keyword stands in for it, so it needs one), user_select
 * (LF_UI_USER_SELECT_*) and pointer (LF_UI_POINTER_* bits: EDITABLE content, pointer-events NONE),
 * under the new LF_UI_SEMANTIC_POINTER. A node's computed cursor is its own, else its nearest
 * ancestor's, else auto; lf_ui_document_cursor_at gives it at points, auto resolved as Chromium.
 * pointer-events: none keeps a node from being hit (hit-testing, pointer events, cursors); its
 * children still can be. Grids as large as Chromium's: repeat() takes any positive count and a grid
 * line any integer, clamped as Chromium (LF_UI_MAX_GRID_LINE, now 10000000; ABI 16 refused past 10000).
 * Document ABI 18: scrolling. lf_ui_document_set_scroll scrolls a scroll container (overflow hidden,
 * scroll or auto) to an offset, clamped to its scrollable overflow as Chromium clamps it; its
 * descendants are drawn moved up and left by it, its own box and clip stay. Hit-testing, cursors,
 * pointer events (their local positions), the display list and the accessibility tree's bounds see
 * the boxes where they are drawn; the scene keeps them where they are laid out. A batch clamps the
 * offsets again; a removed node's goes. lf_ui_document_scroll_states reads them. No structure changes.
 * Document ABI 19: LF_UI_POSITION_FIXED (3), CSS position: fixed with the root as the viewport: out of
 * flow, laid out in the root's padding box whatever its ancestors (insets, percentages; without insets
 * at its static position, as the layout puts it, whatever is scrolled), always a stacking context,
 * drawn and hit where it is laid out whatever its ancestors scroll, and clipped by none of them but the
 * root. No structure changes.
 * Document ABI 20: margin-trim. lf_ui_style grows by 8 bytes (776; lf_ui_op 864, its semantics mask at
 * 856) with margin_trim (LF_UI_MARGIN_TRIM_* bits, under LF_UI_FIELD_MARGIN) and a reserved zero word.
 * A block container trims its first in-flow children's block-start margins and its last ones'
 * block-end margins, with every margin collapsing with them (CSS Box 4 margin-trim, as Chromium); the
 * boxes collapsing through at a trimmed end sit at the content's end. The inline bits are kept and do
 * nothing yet (flex and grid containers).
 * Document ABI 21: floats. lf_ui_style grows by 8 bytes (784; lf_ui_op 872, its semantics mask at 864)
 * with float_side (LF_UI_FLOAT_*, CSS float) and clear (LF_UI_CLEAR_*), under LF_UI_FIELD_POSITION.
 * A float child of a block container is out of the flow at its left or right, at its shrink-to-fit
 * width, as high as it may and as far to its side as earlier floats leave room for (lower where it
 * does not fit); line boxes beside floats are shortened, formatting context roots and measured
 * content go beside them, clear puts a box below them, and a formatting context's root holds its
 * floats. A flex or grid item's float, and an absolute or fixed box's, does nothing.
 * Document ABI 22: LF_UI_DISPLAY_CONTENTS (19), CSS display: contents: the node has no box of its own;
 * its children are laid out, set in lines and painted in its place, as its parent's (flex items of a
 * flex parent, inline content of its block's lines). It stays in the tree for events, focus and the
 * accessibility tree, with an empty box at the origin (as Chromium's getBoundingClientRect); its own
 * box properties do nothing. A root that is one is laid out as a block. No structure changes.
 * Document ABI 23: the size keywords (CSS Sizing 3 §3.2, CSS Sizing 4 stretch) as lf_ui_length units,
 * value 0, for width, height, their min and max and the flex basis only (elsewhere malformed):
 * LF_UI_LENGTH_MIN_CONTENT and _MAX_CONTENT (the box's min-content or max-content width), _FIT_CONTENT
 * (its max-content width within the room its containing block leaves, never under its min-content one)
 * and _STRETCH (that room; -webkit-fill-available). In the block axis all but STRETCH (a definite
 * containing block's height less the margins) behave as auto, as in Chromium. As min-width or
 * max-width they limit the width; as a flex basis they size the base size. No structure changes.
 * Document ABI 24: LF_UI_ALIGN_NORMAL (6) for align_items and align_self, CSS normal: as STRETCH in a
 * flex line; in a grid area as STRETCH for a box without a ratio, else at the start (an explicit
 * STRETCH stretches a box with a ratio too, the other axis then from the ratio). No structure changes.
 * Document ABI 25: writing-mode. The style's word at offset 772 (reserved since ABI 20) is writing_mode
 * (LF_UI_WRITING_MODE_*, under LF_UI_FIELD_DISPLAY): a box lays its content out in its writing mode
 * (vertical-rl stacks blocks from the right and runs lines down; sideways-rl as vertical-rl;
 * sideways-lr runs lines up). A box whose writing mode is not its parent's is a formatting context of
 * its own (a block a flow root), sized and placed in its parent's axes: an orthogonal one's auto inline
 * size fits its content within its containing block's block size, else the viewport's. Percentages and
 * insets stay physical; margins and padding resolve against the inline size. Text is still painted
 * horizontally. No structure changes.
 * Document ABI 26: layout reads for a DOM the host emulates (CSSOM View): lf_ui_document_read_boxes
 * and lf_ui_document_read_styles, below. No structure changes.
 * Document ABI 27: CSS direction. The style's word at offset 636 (reserved since ABI 15) is
 * text_direction (LF_UI_TEXT_DIRECTION_LTR 0, _RTL 1, under LF_UI_FIELD_DISPLAY): rtl lays a box's
 * content out with its inline axis reversed (from the right; from the bottom in a vertical writing
 * mode): blocks, auto margins, flex lines, grid columns, static positions, inline-level boxes in their
 * lines. float and clear stay line-relative, insets physical. A box in another direction than its
 * parent's is placed in its parent's; its margins still collapse with its parent's. Text runs are not
 * reordered (no bidi): a line's content goes from the inline start. No structure changes.
 * Document ABI 28: LF_UI_ALIGN_LAST_BASELINE (7) for align_items and align_self, CSS last baseline: in
 * a flex row or a grid row, the items' last baselines meet (a box without lines synthesizes its own at
 * its border box's bottom), the group at the end, the line or row as tall as the largest distance
 * above that baseline plus the largest below; in a flex column or a wrap-reverse line, at the end. No
 * structure changes.
 * Document ABI 29: size containment. lf_ui_style grows by 40 bytes (824; lf_ui_op 912, its semantics mask
 * at 904) with contain (LF_UI_CONTAIN_* bits: CSS contain: size is both, inline-size the inline one), a
 * reserved zero word and contain_intrinsic_width and _height (CSS contain-intrinsic-size: POINTS, or
 * AUTO for none), all under LF_UI_FIELD_DISPLAY. A box contained in an axis sizes as if it had no
 * content there (its contain-intrinsic-size, else nothing, plus its padding and border), then lays its
 * children out in it; a block's width still fills its line.
 * Document ABI 30: LF_UI_POSITION_STICKY (4), CSS position: sticky: in flow and a containing block, as
 * RELATIVE, but its insets are not offsets: each set one keeps its border box that far inside its
 * nearest scrollport less its scroll container's padding (the root's box without one), its margin box
 * within its containing block (its parent's content box), as Edge 158 at a scroll of 0; scroll offsets
 * do not move it yet. No structure changes.
 * Document ABI 31: subgrids (CSS Grid 2 §9). A track list may be a subgrid's: subgrid, then line
 * names for its lines in order ([a] [] [b c], one list a line) and repeat()s of them (a positive count
 * or auto-fill, at most one auto-fill): a grid item whose list is subgrid lays out in its parent's
 * tracks in that axis (its items sized with them, its margin, border and padding and half its gap's
 * difference from its parent's as extra margins at its edges and gutters), its lines named by its own
 * names and its parent's; outside a grid, or across writing modes or directions, it is none. A gap
 * of LF_UI_LENGTH_AUTO (as an unset one) is normal: none, but in a subgridded axis the parent grid's
 * gap. No structure changes.
 * Document ABI 32: -webkit-line-clamp. The word at offset 788 (zero since ABI 29) is line_clamp, under
 * LF_UI_FIELD_DISPLAY: for display: -webkit-box with -webkit-box-orient: vertical (sent as a block
 * container, FLOW_ROOT) and -webkit-line-clamp: N, N; 0 for none. With an automatic height, the box
 * counts the line boxes of its formatting context in order (into the in-flow blocks of it, not into
 * independent formatting contexts nor inline-blocks): it ends after the Nth (its bottom padding and
 * border after it), and so does each block holding that line; the content after is laid out as
 * before (it overflows), as Edge 158. Standard line-clamp does nothing in Edge 158: hosts drop it.
 * Document ABI 33: LF_UI_WRAP_BALANCE (3), CSS flex-wrap: balance: as many lines as WRAP makes, the
 * items shared among them so that the squares of what each line leaves add up to the least (the last
 * line's too; a tie to the earlier lines' holding more), as Edge 158. No structure changes.
 * Document ABI 34: fonts can be removed and replaced (lf_ui_document_remove_font,
 * lf_ui_document_replace_font) while no committed node's text or strut names them (else
 * LF_UI_FONT_IN_USE); lf_ui_document_add_font gives a removed font's number out again first. No
 * structure changes.
 * Document ABI 35: LF_UI_CONTENT_REPLACED (4), a measured leaf that is a replaced element (an image,
 * a canvas, an iframe, an inline svg): measured as MEASURED, sized as CSS sizes replaced boxes. A
 * block-level one with an automatic width takes its natural width, not its line (CSS 2.1 §10.3.4); in
 * a grid, normal alignment does not stretch it. Any measured leaf with a ratio and an automatic height
 * takes its height from its used width through the ratio, the width's limits included (CSS 2.1
 * §10.4), whatever the measurer answered. No structure changes.
 * Document ABI 36: LF_UI_JUSTIFY_SELF_BASELINE (6) and LF_UI_JUSTIFY_SELF_LAST_BASELINE (7), CSS
 * justify-self / justify-items: baseline and last baseline. In a grid, a box parallel to it has no
 * baseline in its columns' axis but its border box's left edge: the items of a column so justified
 * share it, as far right as their largest left margin puts it (their contributions widened by it),
 * last baseline's group at the column's end; in block layout, as START (as Edge 158). No structure
 * changes.
 * Document ABI 37: transforms. lf_ui_style grows by 80 bytes (904; lf_ui_op 992, its semantics mask at
 * 984) with transform, ten doubles under LF_UI_FIELD_POSITION: a b c d e f ew fw eh fh, the map of the
 * points of the box's border box, relative to its top left corner, x' = a x + c y + e + ew w + eh h and
 * y' = b x + d y + f + fw w + fh h for a border box w by h (CSS transform with transform-origin,
 * translate, rotate and scale folded in by the host, 3D flattened); all zero, or the identity, for none.
 * A transformed box is a stacking context (as z-index: 0 when auto). The display list and hit-testing
 * draw it and everything inside it through its transformation when it only moves and scales along the
 * axes (b = c = 0, a and d positive): rectangles, radii, border widths, glyph positions and font sizes
 * come transformed; other transformations come as LF_UI_PAINT_PUSH_TRANSFORM (7: a b c d in radii top
 * left, top right, bottom right, bottom left, e f in rect.x, rect.y, x' = a x + c y + e and y' = b x +
 * d y + f, the ancestors' maps composed in) before the box's commands, drawn as laid out, and
 * LF_UI_PAINT_POP_TRANSFORM (8) after what is inside it. Layout does not change. Document
 * ABIs 1 to 36 are refused.
 * Document ABI 38: text-indent and word-spacing. lf_ui_style grows by 24 bytes (928; lf_ui_op 1016,
 * its semantics mask at 1008): text_indent (904, an lf_ui_length: AUTO for none, POINTS or PERCENT of
 * the container's width, any sign; a block container's, under CONTENT with its strut fields) moves the
 * first line of the run its content starts with in (CSS Text 3 §8.1), its min- and max-content widths
 * with it; word_spacing (920, TEXT, any sign) is added after each space and no-break space, kept or
 * collapsed (CSS Text 3 §7.2). Document ABIs 1 to 37 are refused.
 * Document ABI 39: font-kerning. lf_ui_style grows by 8 bytes (936; lf_ui_op 1024, its semantics
 * mask at 1016): font_kerning (928, TEXT: LF_UI_FONT_KERNING_AUTO, _NORMAL or _NONE; none sets text
 * without the font's kerning pairs, within its words and with the next text) and a reserved zero word
 * (932). Document ABIs 1 to 38 are refused.
 * Document ABI 40: a text's or strut's font_size may be 0 (CSS font-size: 0): its characters advance
 * by their letter and word spacing only, and a normal or numeric line height is 0. The text ABI still
 * refuses it (LF_UI_INVALID_TEXT_STYLE). No structure changes. Document ABIs 1 to 39 are refused.
 * Document ABI 41: calc() of a length and a percentage, LF_UI_LENGTH_CALC (7): the length in px in
 * value, the percentage (0..100) as an IEEE single's bits in reserved, both taken as floats (Chromium's
 * PixelsAndPercent): px + percent / 100 * the reference, in the 1/64 px layout unit, never below 0
 * for a size, a limit, the flex basis, a gap or padding. Wherever a length is taken but text_indent,
 * the vertical-align value and contain-intrinsic-size. The style's reserved word at 932 is text_flags
 * (TEXT, LF_UI_TEXT_FLAGS_*): overflow-wrap in its bits 0 and 1 (break-word: a word that does not fit a
 * line of its own breaks where it overflows; anywhere: also for min-content sizes), word-break in bits 2
 * and 3 (break-all: lines break between any two letters; keep-all; break-word: anywhere's), an inline
 * box's unicode-bidi in bits 4 to 6 (with its strut: in its direction, what RLE/LRE, RLI/LRI, RLO/LRO or
 * both an isolate and an override open for the bidi algorithm, from its start edge to its end edge),
 * the others zero. No structure changes. Document ABIs 1 to 40 are refused.
 * Document ABI 42 (MathML Core; 41 is the style's text_flags and calc lengths): LF_UI_DISPLAY_MATH (20)
 * and LF_UI_DISPLAY_INLINE_MATH (21), display: math (MathML Core §3.1), laid out by the node's
 * lf_ui_math. lf_ui_op's reserved word becomes extras (LF_UI_EXTRA_*: the fields beside the style an
 * INSERT or a PATCH sets) and lf_ui_op ends with an lf_ui_math (offset 1024, 64 bytes; lf_ui_op 1088
 * bytes): a MathML box's kind (LF_UI_MATH_*), LF_UI_MATH_FLAG_* flags and fourteen float parameters in
 * points, which the host resolved from the font's OpenType MATH table (it is all zero without
 * LF_UI_EXTRA_MATH). lf_ui_style is unchanged (936 bytes). Document ABIs 1 to 41 are refused.
 * Document ABI 43: a transform equal to the identity is a transformation (CSS transform: scale(1) or
 * translate(0) makes a stacking context and contains absolute and fixed boxes, as Chromium); only all
 * zero is none. The style's reserved word at 684 is paint_flags (LF_UI_PAINT_FLAG_*, under
 * LF_UI_FIELD_RGBA, paint only): a node with LF_UI_PAINT_FLAG_OUTLINE (CSS outline-style not none, or
 * auto) gets an LF_UI_PAINT_OUTLINE command (9: node, rect its border box; the host draws the ring with
 * its width, style, colour and offset) where Chromium paints it: a float, an atomic inline or a flex or
 * grid item gives its in-flow descendants' outlines, then its own, right after what is painted inside
 * it; the other in-flow boxes' come after all of their stacking context's in-flow boxes, in tree order,
 * then the context's own (a positioned box's after the in-flow boxes inside it), before the positioned
 * boxes and the contexts of z-index 0 and above. An outline is clipped by its ancestors' clips, not by
 * its own box's (which is popped around it and pushed again). No structure changes. Document ABIs 1 to
 * 42 are refused.
 * Document ABI 44: multi-column layout (CSS Multi-column Layout 1). lf_ui_op ends with an lf_ui_multicol
 * (offset 1088, 32 bytes; lf_ui_op 1120 bytes), set by an INSERT or a PATCH with LF_UI_EXTRA_MULTICOL
 * (all zero otherwise): a container's column_count (0 auto, at most 65535), column_width (points, 0
 * auto), LF_UI_MULTICOL_FILL_AUTO (column-fill: auto, else balance) and its rule (width in points, colour,
 * LF_UI_RULE_* style); a child's LF_UI_MULTICOL_SPAN_ALL, _AVOID_BREAK_INSIDE, _BREAK_BEFORE and
 * _BREAK_AFTER. column-gap is the style's column_gap (the host resolves normal, 1em). A block container
 * with a count or a width lays its in-flow block-level children out at the width of a column (count and
 * width as Blink's ResolveUsedColumnCount and ResolveUsedColumnInlineSize) and shares them out between
 * its columns, balanced as Blink balances them (column-fill: auto in a definite height: one after the
 * other, more columns overflowing in the inline direction); it is the root of a formatting context. This
 * step keeps every child whole (no child is split between two columns), and a container whose content is
 * inline-level is laid out as one column. Its intrinsic widths are Blink's (ComputeMinMaxSizes). The
 * display list gives LF_UI_PAINT_COLUMN_RULE (10) after the container's background and border, in the
 * middle of each gap between two columns that hold content: node the container, rect the rule, rgba its
 * colour, content its LF_UI_RULE_* style (the host draws it as one side of a border). Document ABIs 1 to
 * 43 are refused.
 * Document ABI 45: lf_ui_style grows to 976 bytes (lf_ui_op 1160: semantics 1016 -> 1056, extras 1020
 * -> 1060, math 1024 -> 1064, multicol 1088 -> 1128; lf_ui_paint_command 120). Elliptical corners:
 * radii_y (944, under LF_UI_FIELD_RADII), the vertical radii, radii the horizontal ones (CSS
 * border-radius: 10px / 20px); a corner's 0 in radii_y takes its horizontal radius, a circular corner as
 * before (a square corner is 0 in radii). The display list gives both: radii_y at 104 of FILL, BORDER and
 * PUSH_CLIP, a corner square when either of its radii is 0; a clip's are each horizontal radius less its
 * side's border, each vertical one less its top's or bottom's (CSS Backgrounds 3 §5.2; before, each
 * less the wider of the two), and hit-testing follows the ellipses. A clip's radii are not scaled to its
 * padding box: one corner taking a whole side keeps a radius longer than that side less the border (a
 * padding box 100 high, radii_y 102 at one corner): the clip is the ellipse cut by the box, and a host
 * must not take a clip's radius to be at most its side (the audit of document ABI 45, F3). Under a
 * transformation that flips an axis, radii are scaled by the axis's size: never negative. Under LF_UI_FIELD_DISPLAY: orphans and widows
 * (936, 938; CSS Fragmentation 3 §3.3, 0 for their initial 2, larger values clamped to 65535 by the
 * host), the fewest lines of a block container a column ends with before a break between its lines and
 * starts with after one, when the columns can keep them (as Blink's block fragmentation: otherwise the
 * break goes before the block, or violates them); and baseline_flags (940, LF_UI_BASELINE_*): where an
 * inline-level box finds its baseline in its line. LF_UI_BASELINE_IGNORES_OVERFLOW keeps its own
 * baseline (an inline-block's last line box's) whatever its overflow; LF_UI_BASELINE_EDGE_* is the edge
 * of its box the baseline is synthesized from when it has none, or its overflow hides it (margin, the
 * default, border or content). Blink's user agent style (@158) sets IGNORES_OVERFLOW | EDGE_CONTENT on
 * buttons (<button>, input type=button, submit, reset), IGNORES_OVERFLOW | EDGE_BORDER on checkboxes and
 * radios, IGNORES_OVERFLOW alone on file, text and date/time inputs and a select's inner box,
 * EDGE_BORDER alone on range inputs; other boxes zero. paint_flags gains LF_UI_PAINT_FLAG_STACKING_CONTEXT
 * (under LF_UI_FIELD_RGBA, paint and hit-testing only): the node is a stacking context for a reason the
 * core does not see, painted as a transformed box is (at its z-index, 0 for auto): isolation: isolate, a
 * mix-blend-mode other than normal, opacity below 1, a filter or backdrop-filter, a clip-path or a mask,
 * contain: paint, layout, strict or content, will-change of a property that would make one. A sticky box
 * is a stacking context too, as in Chromium.
 * Document ABIs 1 to 44 are refused.
 * Document ABI 46: lf_ui_box ends with the border box where it is drawn (drawn_x, drawn_y, drawn_width,
 * drawn_height at offset 232; lf_ui_box 264 bytes): through the box's transformation and those of its
 * ancestors, its scroll containers' offsets between them, as getBoundingClientRect and
 * IntersectionObserver read it (x, y, width and height stay the box as laid out, its size untransformed:
 * offsetWidth, ResizeObserver). Its edges stay within +-1e18 (its size within 2e18). Nothing else
 * changes. Document ABIs 1 to 45 are refused.
 * Document ABI 47: no member changes. It is 46 with the core's lot of ABI 45 as audited (its follow-ups: a
 * clip's radii, orphans and widows in balanced columns, the stacking-context marker's hit tests, the flipped
 * axis's radii), so that a host knows it has them. Document ABIs 1 to 46 are refused.
 * Document ABI 48 (the core's lot of fields): no size changes; values in free bits and values of existing words, 0 keeping their
 * meaning: text_align's bits 8 to 11 text-align-last (LF_UI_TEXT_ALIGN_LAST_*, read by the layout); overflow's bits 8
 * to 11 overflow-y plus one (LF_UI_OVERFLOW_Y_SHIFT; visible beside hidden, scroll or auto is malformed);
 * table_layout's bit 8 a collapsed track (LF_UI_TABLE_TRACK_COLLAPSED); LF_UI_ALIGN_SAFE on align_items,
 * align_self, align_content, justify_content; justify_content and align_content 7 and 8 (baseline, last baseline);
 * wrap's bits 16 to 31 flex-line-count; float_side's bits 8 to 31 initial-letter (LF_UI_INITIAL_LETTER_*). All but
 * text-align-last are decoded and kept: the layouts read them as they land. Document ABIs 1 to 47 are refused.
 * Document ABI 49: no size changes; contain's bit 8 (LF_UI_CONTAIN_COMPRESSIBLE) is no CSS value but a form control
 * whose inline size does not come from its content (Blink's text fields, text areas and menu lists): with a
 * percentage in its width, its min-content width is nothing and its min-content contribution its border and padding
 * (CSS Sizing 3 section 5.2.2; its max-content sizes and a percentage max-width are unchanged). A compiler gives such a
 * control inline-size containment and its intrinsic width as contain_intrinsic_width too. Document ABIs 1 to 48 are
 * refused.
 * Document ABI 50 (the core's second lot of fields): text_flags' bits 16 to 18 (text-orientation,
 * text-combine-upright: all); lf_ui_multicol grows to 40 bytes with column_height (lf_ui_op 1168), and its flags
 * take column-wrap (bits 5 and 6) and a child's break-before / break-after: avoid (bits 7 and 8); overflow's bits 12
 * to 31 (scrollbar-gutter, overflow-clip-margin's box and length); table_layout's bits 12 to 15 (border-style:
 * hidden sides); and text ABI 3 (lf_ui_font_metrics 48 bytes with x_height; text ABI 2 is refused). All decoded and
 * kept: the layouts read them as they land. Document ABIs 1 to 49 are refused.
 * Document ABI 51: no size changes; min(), max() and clamp() of a percentage and lengths (LF_UI_LENGTH_MIN, _MAX,
 * _CLAMP), wherever LF_UI_LENGTH_CALC is taken, evaluated in floats as Chromium does; a grid's track lists and auto
 * tracks take the four functions as breadths (ABI 16's syntax above). Document ABIs 1 to 50 are refused.
 * The layout recurses once per tree level: the deepest tree (LF_UI_MAX_DEPTH levels) needs about
 * 0.5 MB of stack in a release build of the library (about 1.4 MB in a debug build).
 */
#define LF_UI_DOCUMENT_ABI_VERSION 52u
#define LF_UI_MAX_OPERATIONS 10000u
/* Live nodes (and arena slots) of one document; LF_UI_MAX_NODES is the flat layout's. */
#define LF_UI_DOCUMENT_MAX_NODES 1048576u

/* Additional status codes (all calls also use LF_UI_OK, INVALID_ARGUMENT, INVALID_COUNT,
 * INVALID_TREE, INVALID_NODE for an invalid final style, DEPTH_LIMIT, GEOMETRY_LIMIT for a box
 * beyond +-LF_UI_MAX_COORDINATE, BUFFER_TOO_SMALL, PANIC and ALLOCATION_FAILED from above). */
#define LF_UI_ABI_MISMATCH 10u
#define LF_UI_MALFORMED_OPERATION 11u   /* unknown tag, missing/extra reference, nonzero unused or reserved field */
#define LF_UI_STALE_REVISION 12u        /* expected_revision is not the committed revision */
#define LF_UI_REVISION_EXHAUSTED 13u
#define LF_UI_DOCUMENT_EPOCH_EXHAUSTED 14u
#define LF_UI_NODE_LIMIT 15u            /* more than LF_UI_DOCUMENT_MAX_NODES live nodes or arena slots */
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
/* Shared with the text ABI below: LF_UI_INVALID_FONT (32) for a text leaf naming a font the document
 * does not hold (error_node) or a NULL font, LF_UI_INVALID_TEXT (33) for a batch text that is not
 * UTF-8 or a text leaf's range outside it or inside a character (error_operation). */
#define LF_UI_FONT_IN_USE 37u           /* a font to remove or replace is named by a node's text or strut (ABI 34) */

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
#define LF_UI_FIELD_RGBA (1u << 11)         /* background; paint only, as BORDER_RGBA, RADII, TEXT_RGBA */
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
#define LF_UI_FIELD_CONTENT (1u << 28)      /* content_kind, content and the text fields together */
#define LF_UI_FIELD_BORDER_RGBA (1u << 29)
#define LF_UI_FIELD_RADII (1u << 30)
#define LF_UI_FIELD_TEXT_RGBA (1u << 31)
#define LF_UI_FIELD_ALL 0xFFFFFFFFu

/* Semantic fields (lf_ui_op.semantics), one bit each. */
#define LF_UI_SEMANTIC_FOCUS (1u << 0)      /* focus and tab_index */
#define LF_UI_SEMANTIC_ROLE (1u << 1)       /* role and access */
#define LF_UI_SEMANTIC_LABEL (1u << 2)      /* label_offset and label_length */
#define LF_UI_SEMANTIC_POINTER (1u << 3)    /* ABI 17: cursor, cursor_image, user_select and pointer */
#define LF_UI_SEMANTIC_ALL 15u

/* CSS cursor (ABI 17): INHERIT takes the parent's (the root's is AUTO); then CSS UI 4's keywords, in order. */
#define LF_UI_CURSOR_INHERIT 0u
#define LF_UI_CURSOR_AUTO 1u
#define LF_UI_CURSOR_DEFAULT 2u
#define LF_UI_CURSOR_NONE 3u
#define LF_UI_CURSOR_CONTEXT_MENU 4u
#define LF_UI_CURSOR_HELP 5u
#define LF_UI_CURSOR_POINTER 6u
#define LF_UI_CURSOR_PROGRESS 7u
#define LF_UI_CURSOR_WAIT 8u
#define LF_UI_CURSOR_CELL 9u
#define LF_UI_CURSOR_CROSSHAIR 10u
#define LF_UI_CURSOR_TEXT 11u
#define LF_UI_CURSOR_VERTICAL_TEXT 12u
#define LF_UI_CURSOR_ALIAS 13u
#define LF_UI_CURSOR_COPY 14u
#define LF_UI_CURSOR_MOVE 15u
#define LF_UI_CURSOR_NO_DROP 16u
#define LF_UI_CURSOR_NOT_ALLOWED 17u
#define LF_UI_CURSOR_GRAB 18u
#define LF_UI_CURSOR_GRABBING 19u
#define LF_UI_CURSOR_ALL_SCROLL 20u
#define LF_UI_CURSOR_COL_RESIZE 21u
#define LF_UI_CURSOR_ROW_RESIZE 22u
#define LF_UI_CURSOR_N_RESIZE 23u
#define LF_UI_CURSOR_E_RESIZE 24u
#define LF_UI_CURSOR_S_RESIZE 25u
#define LF_UI_CURSOR_W_RESIZE 26u
#define LF_UI_CURSOR_NE_RESIZE 27u
#define LF_UI_CURSOR_NW_RESIZE 28u
#define LF_UI_CURSOR_SE_RESIZE 29u
#define LF_UI_CURSOR_SW_RESIZE 30u
#define LF_UI_CURSOR_EW_RESIZE 31u
#define LF_UI_CURSOR_NS_RESIZE 32u
#define LF_UI_CURSOR_NESW_RESIZE 33u
#define LF_UI_CURSOR_NWSE_RESIZE 34u
#define LF_UI_CURSOR_ZOOM_IN 35u
#define LF_UI_CURSOR_ZOOM_OUT 36u
/* CSS user-select (ABI 17); AUTO is the used value CSS UI 4 gives (contain on editable content, else the
 * parent's none or all, else text). */
#define LF_UI_USER_SELECT_AUTO 0u
#define LF_UI_USER_SELECT_NONE 1u
#define LF_UI_USER_SELECT_TEXT 2u
#define LF_UI_USER_SELECT_ALL 3u
#define LF_UI_USER_SELECT_CONTAIN 4u
/* lf_ui_style.pointer bits (ABI 17) */
#define LF_UI_POINTER_EDITABLE (1u << 0)    /* editable content with its subtree: its auto cursor is text */
#define LF_UI_POINTER_NONE (1u << 1)        /* pointer-events: none: never hit; its children still can be */

/* lf_ui_style.margin_trim (ABI 20, under LF_UI_FIELD_MARGIN): CSS margin-trim; block is both block bits. */
#define LF_UI_MARGIN_TRIM_BLOCK_START (1u << 0)
#define LF_UI_MARGIN_TRIM_INLINE_END (1u << 1)
#define LF_UI_MARGIN_TRIM_BLOCK_END (1u << 2)
#define LF_UI_MARGIN_TRIM_INLINE_START (1u << 3)
/* Not CSS margin-trim (document ABI 51, added to it): the html element of a quirks-mode document, or its body (Quirks
 * Mode 3.5, 3.6). With an auto height, its border box is at least its containing block's height (the html element's: the
 * room it fills itself when its own height is auto) less its margins as they collapse. */
#define LF_UI_MARGIN_FILLS (1u << 4)
/* Beside them, additive in ABI 52: a block of auto height in a quirks-mode document, through which the percentage heights
 * of what it holds go up to its containing block's (Quirks Mode 3.4). */
#define LF_UI_MARGIN_PASSES (1u << 5)
/* And a table cell of such a document: its height counts its padding and its borders (Quirks Mode 3.8). */
#define LF_UI_MARGIN_WHOLE_HEIGHT (1u << 6)
/* And an editing host (contenteditable) of auto height: at least one of its lines high when nothing in flow is in it. */
#define LF_UI_MARGIN_LINE_IF_EMPTY (1u << 7)
/* The same word's CSS text-box-trim and text-box-edge (document ABI 52). TRIM_*: the block's first line starts, its last
 * one ends, at the edge the block that has the line says; _CAP and _EX: over its text the font's cap height (lf_ui_font_metrics)
 * or x-height, not its ascent; _ALPHABETIC: under it the baseline, not its descent. */
#define LF_UI_TEXT_BOX_TRIM_START (1u << 8)
#define LF_UI_TEXT_BOX_TRIM_END (1u << 9)
#define LF_UI_TEXT_BOX_CAP (1u << 10)
#define LF_UI_TEXT_BOX_EX (1u << 11)
#define LF_UI_TEXT_BOX_ALPHABETIC (1u << 12)

/* lf_ui_style.focus. */
#define LF_UI_FOCUS_NONE 0u                 /* takes no focus; tab_index 0 */
#define LF_UI_FOCUS_FOCUSABLE 1u            /* takes focus; tab_index as HTML's tabindex */

/* lf_ui_style.role: accessibility roles, a subset of ARIA's. */
#define LF_UI_ROLE_NONE 0u                  /* a generic container, or presentation */
#define LF_UI_ROLE_BUTTON 1u
#define LF_UI_ROLE_CHECKBOX 2u
#define LF_UI_ROLE_RADIO 3u
#define LF_UI_ROLE_SWITCH 4u
#define LF_UI_ROLE_LINK 5u
#define LF_UI_ROLE_TEXT 6u                  /* static text */
#define LF_UI_ROLE_TEXT_FIELD 7u
#define LF_UI_ROLE_HEADING 8u
#define LF_UI_ROLE_IMAGE 9u
#define LF_UI_ROLE_LIST 10u
#define LF_UI_ROLE_LIST_ITEM 11u
#define LF_UI_ROLE_GROUP 12u
#define LF_UI_ROLE_DIALOG 13u
#define LF_UI_ROLE_SLIDER 14u
#define LF_UI_ROLE_PROGRESS_BAR 15u
#define LF_UI_ROLE_TAB 16u
#define LF_UI_ROLE_TAB_LIST 17u
#define LF_UI_ROLE_TAB_PANEL 18u
#define LF_UI_ROLE_MENU 19u
#define LF_UI_ROLE_MENU_ITEM 20u
#define LF_UI_ROLE_SCROLL_AREA 21u

/* lf_ui_style.access: accessibility state bits; any other bit is LF_UI_MALFORMED_OPERATION. */
#define LF_UI_ACCESS_DISABLED (1u << 0)     /* not operable; takes no focus */
#define LF_UI_ACCESS_CHECKED (1u << 1)
#define LF_UI_ACCESS_MIXED (1u << 2)        /* tri-state, between checked and unchecked */
#define LF_UI_ACCESS_SELECTED (1u << 3)
#define LF_UI_ACCESS_EXPANDABLE (1u << 4)
#define LF_UI_ACCESS_EXPANDED (1u << 5)
#define LF_UI_ACCESS_HIDDEN (1u << 6)       /* hidden from assistive technologies with its subtree */
#define LF_UI_ACCESS_READ_ONLY (1u << 7)
#define LF_UI_ACCESS_REQUIRED (1u << 8)
#define LF_UI_ACCESS_ALL 0x1FFu

/* Style tags, numbered as LilyFrame.Layout declares its enumerations. Any other value is
 * LF_UI_MALFORMED_OPERATION. */
#define LF_UI_DISPLAY_FLEX 0u
#define LF_UI_DISPLAY_BLOCK 1u
#define LF_UI_DISPLAY_NONE 2u
#define LF_UI_DISPLAY_FLOW_ROOT 3u /* a block that starts a formatting context (ABI 10) */
#define LF_UI_DISPLAY_INLINE 4u       /* inline-level (ABI 13): a text run, or an inline box its children flow in */
#define LF_UI_DISPLAY_INLINE_BLOCK 5u /* inline-level FLOW_ROOT: one unbreakable box in a line */
#define LF_UI_DISPLAY_INLINE_FLEX 6u  /* inline-level FLEX: one unbreakable box in a line */
#define LF_UI_DISPLAY_TABLE 7u                /* ABI 15: a table (CSS 2.1 17) */
#define LF_UI_DISPLAY_INLINE_TABLE 8u         /* an inline-level table: one unbreakable box in a line */
#define LF_UI_DISPLAY_TABLE_ROW_GROUP 9u      /* tbody */
#define LF_UI_DISPLAY_TABLE_HEADER_GROUP 10u  /* thead: its rows go first */
#define LF_UI_DISPLAY_TABLE_FOOTER_GROUP 11u  /* tfoot: its rows go last */
#define LF_UI_DISPLAY_TABLE_ROW 12u
#define LF_UI_DISPLAY_TABLE_CELL 13u          /* a block container that starts a formatting context */
#define LF_UI_DISPLAY_TABLE_CAPTION 14u
#define LF_UI_DISPLAY_TABLE_COLUMN 15u
#define LF_UI_DISPLAY_TABLE_COLUMN_GROUP 16u
#define LF_UI_DISPLAY_GRID 17u                /* ABI 16: a grid container (CSS Grid 1) */
#define LF_UI_DISPLAY_CONTENTS 19u            /* ABI 22: no box; its children in its place */
#define LF_UI_DISPLAY_INLINE_GRID 18u         /* an inline-level grid: one unbreakable box in a line */
#define LF_UI_DISPLAY_MATH 20u                /* ABI 42: display: block math (MathML Core), by its lf_ui_math */
#define LF_UI_DISPLAY_INLINE_MATH 21u         /* ABI 42: display: inline math, one unbreakable box in a line */
#define LF_UI_TABLE_LAYOUT_AUTO 0u
#define LF_UI_TABLE_LAYOUT_FIXED 1u
/* table_layout's bit 8, on a table-row, a row group, a table-column or a column group only (malformed elsewhere):
 * visibility: collapse, the track takes no room. Decoded and kept; the table layout does not read it yet. */
#define LF_UI_TABLE_TRACK_COLLAPSED 0x100u
/* table_layout's bits 12 to 15 (document ABI 50), on any box: border-style: hidden on that side, which wins every conflict of
 * collapsed borders and draws nothing. Decoded and kept. */
#define LF_UI_BORDER_HIDDEN_TOP (1u << 12)
#define LF_UI_BORDER_HIDDEN_RIGHT (1u << 13)
#define LF_UI_BORDER_HIDDEN_BOTTOM (1u << 14)
#define LF_UI_BORDER_HIDDEN_LEFT (1u << 15)
#define LF_UI_BORDER_SEPARATE 0u
#define LF_UI_BORDER_COLLAPSE 1u
#define LF_UI_CAPTION_TOP 0u
#define LF_UI_CAPTION_BOTTOM 1u
/* grid-auto-flow (ABI 16): ROW or COLUMN, DENSE or-ed */
#define LF_UI_GRID_FLOW_ROW 0u
#define LF_UI_GRID_FLOW_COLUMN 1u
#define LF_UI_GRID_FLOW_DENSE 2u
/* A grid item's line (lf_ui_grid_line.kind): AUTO (integer 0, no name); LINE, the integer-th line,
 * negative from the end, never 0 without a name (with a name: the integer-th line so named, 0 the name
 * alone); SPAN, integer tracks, at least 1 without a name (with a name: up to the integer-th line so
 * named, 0 meaning 1). Any integer (since ABI 17): the lines an item resolves to are clamped within
 * LF_UI_MAX_GRID_LINE of the explicit grid's first line, its spans to as many tracks, and the explicit
 * grid stops at as many tracks (Chromium's kGridMaxTracks); repeat() takes any positive count. */
#define LF_UI_GRID_LINE_AUTO 0u
#define LF_UI_GRID_LINE_LINE 1u
#define LF_UI_GRID_LINE_SPAN 2u
#define LF_UI_MAX_GRID_LINE 10000000
/* justify-self / justify-items of a block-level box in block layout (ABI 10), with LF_UI_JUSTIFY_SAFE */
#define LF_UI_JUSTIFY_SELF_AUTO 0u   /* justify-self: the parent's justify-items; justify-items: normal */
#define LF_UI_JUSTIFY_SELF_NORMAL 1u /* fill the line */
#define LF_UI_JUSTIFY_SELF_STRETCH 2u
#define LF_UI_JUSTIFY_SELF_START 3u  /* start, end, center: an auto width takes its content's width */
#define LF_UI_JUSTIFY_SELF_END 4u
#define LF_UI_JUSTIFY_SELF_CENTER 5u
#define LF_UI_JUSTIFY_SELF_BASELINE 6u      /* in a grid, a column's items share their left border edges (ABI 36) */
#define LF_UI_JUSTIFY_SELF_LAST_BASELINE 7u /* the same, the group at the end (ABI 36) */
#define LF_UI_JUSTIFY_SELF_SAFE 0x100u /* or-ed: fall back to the start when the box is wider than its line */
#define LF_UI_DIRECTION_ROW 0u
#define LF_UI_DIRECTION_ROW_REVERSE 1u
#define LF_UI_DIRECTION_COLUMN 2u
#define LF_UI_DIRECTION_COLUMN_REVERSE 3u
#define LF_UI_WRAP_NO_WRAP 0u
#define LF_UI_WRAP_WRAP 1u
#define LF_UI_WRAP_WRAP_REVERSE 2u
#define LF_UI_WRAP_BALANCE 3u      /* flex-wrap: balance (ABI 33) */
#define LF_UI_WRAP_BALANCE_REVERSE 4u /* flex-wrap: wrap-reverse balance (additive in ABI 52) */
/* Lot 48. LF_UI_ALIGN_SAFE, or-ed into align_items, align_self, align_content and justify_content: CSS safe (a box or
 * a content that overflows is aligned to the start). LF_UI_JUSTIFY_BASELINE / _LAST_BASELINE for justify_content and
 * LF_UI_ALIGN_CONTENT_BASELINE / _LAST_BASELINE for align_content: CSS baseline and last baseline content alignment.
 * wrap's bits 16 to 31 are flex-line-count (0 as 1; bits 8 to 15 are zero). All decoded and kept: the layouts read
 * the fallback alignments (start, end) and no line count until theirs land. */
#define LF_UI_ALIGN_SAFE 0x100u
/* CSS unsafe, written, or-ed into align_self and justify_self (document ABI 52): an absolute box that overflows between
 * its insets stays where it is aligned, instead of being moved back into its containing block. Or-ed into a block
 * container's align_content: a content higher than the container goes over its start. */
#define LF_UI_ALIGN_UNSAFE 0x200u
/* Lot 48. float_side above its low byte: CSS initial-letter on a ::first-letter's box, its size in 64ths of a line in
 * bits 8 to 23 (from 64; 0: none) and its sink in bits 24 to 31 (from 1: drop is the whole lines of the size, raise is
 * 1). Laid out from document ABI 52 on, on a float before the first line of a block: the box goes below the initial
 * letters before it, indented by the block's text-indent in the place of the line, and the line starts as many lines
 * lower as the size, rounded up, is more than the sink. The host gives the letter its font size, and as its top margin
 * how far below the block's first line it is. */
#define LF_UI_INITIAL_LETTER_SIZE_SHIFT 8u
#define LF_UI_INITIAL_LETTER_SINK_SHIFT 24u
#define LF_UI_JUSTIFY_BASELINE 7u
#define LF_UI_JUSTIFY_LAST_BASELINE 8u
#define LF_UI_ALIGN_CONTENT_BASELINE 7u
#define LF_UI_ALIGN_CONTENT_LAST_BASELINE 8u
#define LF_UI_FLEX_LINE_COUNT_SHIFT 16u
#define LF_UI_JUSTIFY_FLEX_START 0u
#define LF_UI_JUSTIFY_FLEX_END 1u
#define LF_UI_JUSTIFY_CENTER 2u
#define LF_UI_JUSTIFY_SPACE_BETWEEN 3u
#define LF_UI_JUSTIFY_SPACE_AROUND 4u
#define LF_UI_JUSTIFY_SPACE_EVENLY 5u
#define LF_UI_JUSTIFY_STRETCH 6u        /* ABI 16: a grid's normal; in a flex container, as FLEX_START */
#define LF_UI_ALIGN_AUTO 0u             /* align_self only: align_items AUTO is LF_UI_INVALID_NODE */
#define LF_UI_ALIGN_FLEX_START 1u
#define LF_UI_ALIGN_FLEX_END 2u
#define LF_UI_ALIGN_CENTER 3u
#define LF_UI_ALIGN_STRETCH 4u
#define LF_UI_ALIGN_BASELINE 5u         /* laid out as FLEX_END: there is no text baseline yet */
#define LF_UI_ALIGN_NORMAL 6u           /* ABI 24: STRETCH in a flex line; in a grid, STRETCH but for a box with a ratio */
#define LF_UI_ALIGN_LAST_BASELINE 7u
#define LF_UI_ALIGN_CONTENT_FLEX_START 0u
#define LF_UI_ALIGN_CONTENT_FLEX_END 1u
#define LF_UI_ALIGN_CONTENT_CENTER 2u
#define LF_UI_ALIGN_CONTENT_STRETCH 3u
#define LF_UI_ALIGN_CONTENT_SPACE_BETWEEN 4u
#define LF_UI_ALIGN_CONTENT_SPACE_AROUND 5u
#define LF_UI_ALIGN_CONTENT_SPACE_EVENLY 6u
#define LF_UI_POSITION_RELATIVE 0u /* in flow, offset by its insets; a containing block */
#define LF_UI_POSITION_ABSOLUTE 1u /* out of flow, in its containing block's padding box */
#define LF_UI_POSITION_STATIC 2u   /* in flow, insets ignored; not a containing block (ABI 8) */
#define LF_UI_POSITION_FIXED 3u    /* out of flow, in the root's padding box; moved by no scroll (ABI 19) */
#define LF_UI_POSITION_STICKY 4u   /* in flow, kept in its scrollport by its insets (ABI 30) */
/* lf_ui_style.float_side and clear (ABI 21, under LF_UI_FIELD_POSITION). */
#define LF_UI_FLOAT_NONE 0u
#define LF_UI_FLOAT_LEFT 1u
#define LF_UI_FLOAT_RIGHT 2u
#define LF_UI_CLEAR_NONE 0u
#define LF_UI_CLEAR_LEFT 1u
#define LF_UI_CLEAR_RIGHT 2u
#define LF_UI_CLEAR_BOTH 3u
#define LF_UI_CONTAIN_INLINE_SIZE (1u << 0)
#define LF_UI_CONTAIN_BLOCK_SIZE (1u << 1)
#define LF_UI_CONTAIN_SIZE 3u
/* Document ABI 52: a static box that is the containing block of the absolute boxes in it, of the fixed ones too, for a
 * reason the core does not see (a filter, will-change: transform, layout containment...); one with no baseline (contain:
 * layout). */
#define LF_UI_CONTAIN_HOLDS_ABSOLUTES (1u << 2)
#define LF_UI_CONTAIN_HOLDS_FIXED (1u << 3)
#define LF_UI_CONTAIN_NO_BASELINE (1u << 4)
/* An atomic inline that is a ruby column (document ABI 52): its negative block margins are how far its annotations reach
 * over and under its line, which goes down where they need more room than there is above it. Its inset, which places nothing
 * else, tells its line where to put its annotation, on one baseline with the others of the line: left, how far its base's
 * texts reach past the baseline on the annotation's side (auto: no text); right and top, how much of the annotation is
 * between its baseline and the base, and past it; bottom, from its baseline to its box's edge that faces the base. Its
 * basis: how far its base's texts reach on the other side (auto: as its strut's em). */
#define LF_UI_CONTAIN_RUBY_COLUMN (1u << 5)
/* Document ABI 52, no containment: a node of display none that its block's first line takes in place of the one before
 * it, a text (or the box around its runs) or a break, as CSS ::first-line changes them; with no content and first in its
 * box, what the box itself is on that line (its font, its colours, an inline box's edges). */
#define LF_UI_CONTAIN_FIRST_LINE (1u << 6)
/* Document ABI 52, no containment: an atomic inline that is a list item's marker; the white space after it collapses as
 * at the line's start. */
#define LF_UI_CONTAIN_SPACED (1u << 7)
/* Not CSS contain (document ABI 49): a compressible form control's percentage width (see above). */
#define LF_UI_CONTAIN_COMPRESSIBLE (1u << 8)
/* Nor this one (document ABI 51, added to it): an anonymous block a compiler puts around a box's content; percentage
 * heights in it refer to its own containing block's height. */
#define LF_UI_CONTAIN_ANONYMOUS (1u << 9)
/* Nor this one (document ABI 52, added to it): a box painted from a whole device pixel: its border box's corner is rounded
 * there (lf_ui_document_set_paint_scale) and all that is in it is painted from the rounded one, as Chromium paints a box of
 * paint containment, of content-visibility, or whose will-change names a transformation. Its layout does not change. */
#define LF_UI_CONTAIN_SETTLES (1u << 10)
#define LF_UI_TEXT_DIRECTION_LTR 0u
#define LF_UI_TEXT_DIRECTION_RTL 1u
#define LF_UI_WRITING_MODE_HORIZONTAL_TB 0u
#define LF_UI_WRITING_MODE_VERTICAL_RL 1u
#define LF_UI_WRITING_MODE_VERTICAL_LR 2u
#define LF_UI_WRITING_MODE_SIDEWAYS_RL 3u
#define LF_UI_WRITING_MODE_SIDEWAYS_LR 4u
#define LF_UI_OVERFLOW_VISIBLE 0u
#define LF_UI_OVERFLOW_HIDDEN 1u
#define LF_UI_OVERFLOW_SCROLL 2u
#define LF_UI_OVERFLOW_AUTO 3u
#define LF_UI_OVERFLOW_CLIP 4u
/* overflow's low byte is overflow-x (LF_UI_OVERFLOW_*); its bits 8 to 11 are overflow-y plus one, 0 for the same
 * value as overflow-x (every other bit is zero). The computed pair: visible and clip go only with each other
 * (CSS Overflow 3: visible beside a scrolling value computes to auto, clip to hidden), another pair is malformed.
 * The second axis is decoded and kept; the layout reads overflow-x for both until its per-axis layout lands. */
#define LF_UI_OVERFLOW_Y_SHIFT 8u
/* Document ABI 50, overflow's bits 12 to 31: scrollbar-gutter (STABLE, BOTH_EDGES with STABLE only), overflow-clip-margin's
 * box (bits 14 and 15: padding-box, content-box, border-box) and length in 64ths of a pixel (bits 16 to 31; a compiler
 * clamps a longer one). The layout reads scrollbar-gutter; the margin is decoded and kept. BAR_ON_RIGHT, in place of a
 * box and with no length: the vertical scrollbar is on the right even where the lines run right to left (a window's). */
#define LF_UI_OVERFLOW_GUTTER_STABLE (1u << 12)
#define LF_UI_OVERFLOW_GUTTER_BOTH_EDGES (1u << 13)
#define LF_UI_OVERFLOW_CLIP_MARGIN_CONTENT_BOX (1u << 14)
#define LF_UI_OVERFLOW_CLIP_MARGIN_BORDER_BOX (2u << 14)
#define LF_UI_OVERFLOW_CLIP_MARGIN_SHIFT 16u
#define LF_UI_OVERFLOW_BAR_ON_RIGHT (3u << 14)
#define LF_UI_BOX_SIZING_CONTENT_BOX 0u
#define LF_UI_BOX_SIZING_BORDER_BOX 1u
#define LF_UI_LENGTH_AUTO 0u
#define LF_UI_LENGTH_POINTS 1u
#define LF_UI_LENGTH_PERCENT 2u         /* 0..100, of the containing block (margins and padding: its width) */
#define LF_UI_LENGTH_MIN_CONTENT 3u     /* ABI 23, sizes only, value 0: the min-content size */
#define LF_UI_LENGTH_MAX_CONTENT 4u     /* the max-content size */
#define LF_UI_LENGTH_FIT_CONTENT 5u     /* the max-content size within the room, never under the min-content one */
#define LF_UI_LENGTH_STRETCH 6u         /* the room the containing block leaves (-webkit-fill-available) */
#define LF_UI_LENGTH_CALC 7u            /* ABI 41: calc(px + %): px in value, the percentage's float bits in reserved */
/* ABI 51, the percentage as LF_UI_LENGTH_CALC's; value's 64 bits are two floats of px: a in the low half, b in the high
 * one. */
#define LF_UI_LENGTH_MIN 8u             /* min(a + %, b) */
#define LF_UI_LENGTH_MAX 9u             /* max(a + %, b) */
#define LF_UI_LENGTH_CLAMP 10u          /* clamp(a, %, b) */
/* ABI 52, sizes and their limits only: calc-size() of a size keyword. The unit is LF_UI_LENGTH_SIZE, or-ed with
 * the keyword (bits 8 to 11: 0 auto, 1 min-content, 2 max-content, 3 fit-content, 4 stretch) and with a bound
 * (bits 12 to 15: 0 none, 1 min(), 2 max()); value's 64 bits are two floats, times in the low half and px in the
 * high one, reserved is a third, p. Of the size the keyword gives: size * times + px + p %, min(size * times + px,
 * p px) or max(size * times + px, p px), never below 0. */
#define LF_UI_LENGTH_SIZE 11u
#define LF_UI_CONTENT_NONE 0u           /* laid out by its style */
#define LF_UI_CONTENT_MEASURED 1u       /* a leaf the measure callback sizes; content is the host's key */
#define LF_UI_CONTENT_TEXT 2u           /* a text leaf: font, text range and text style; content zero */
#define LF_UI_CONTENT_BREAK 3u          /* a forced line break (ABI 13): a leaf; content zero, text fields its font */
#define LF_UI_CONTENT_REPLACED 4u       /* a replaced element (ABI 35): MEASURED, sized as CSS replaced boxes */
#define LF_UI_WHITE_SPACE_NORMAL 0u     /* spaces collapse; lines break at them */
#define LF_UI_WHITE_SPACE_NOWRAP 1u     /* spaces collapse; one line */
#define LF_UI_WHITE_SPACE_PRE 2u        /* ABI 14: spaces and tabs kept, newlines break lines; no wrapping */
#define LF_UI_WHITE_SPACE_PRE_WRAP 3u   /* kept as PRE, lines wrap; spaces at a line's end hang */
#define LF_UI_WHITE_SPACE_PRE_LINE 4u   /* spaces collapse, newlines break lines, lines wrap */
#define LF_UI_WHITE_SPACE_BREAK_SPACES 5u /* kept as PRE_WRAP, spaces at a line's end take room */
#define LF_UI_TEXT_ALIGN_START 0u       /* paint only: lines at the start (left) of the content box */
#define LF_UI_TEXT_ALIGN_END 1u
#define LF_UI_TEXT_ALIGN_CENTER 2u
#define LF_UI_TEXT_ALIGN_JUSTIFY 3u     /* every line but the last fills the width at its spaces */
/* text_align's bits 12 to 15 are CSS text-justify, or how a ruby column's lines share their room (ruby-align): where a
 * justified line is stretched, between the characters the shares fall at. Paint only, as text_align. */
#define LF_UI_TEXT_JUSTIFY_SHIFT 12u
#define LF_UI_TEXT_JUSTIFY_AUTO 0u       /* at the spaces, before and after each character of Chinese or Japanese */
#define LF_UI_TEXT_JUSTIFY_NONE 1u       /* nowhere: at the start */
#define LF_UI_TEXT_JUSTIFY_INTER_WORD 2u
#define LF_UI_TEXT_JUSTIFY_INTER_CHARACTER 3u
#define LF_UI_TEXT_JUSTIFY_RUBY_BETWEEN 4u /* as auto on any line, aligned as text-align says when it has no share */
#define LF_UI_TEXT_JUSTIFY_RUBY_AROUND 5u  /* the same, half a share more at each end */
/* text_align's bits 8 to 11 are CSS text-align-last (its low byte is text-align; its bits past 15 are zero):
 * where a block's last line goes, and each line a forced break ends. Paint only, as text_align. */
#define LF_UI_TEXT_ALIGN_LAST_SHIFT 8u
#define LF_UI_TEXT_ALIGN_LAST_AUTO 0u    /* as text-align, but a justified block's last line at the start */
#define LF_UI_TEXT_ALIGN_LAST_START 1u
#define LF_UI_TEXT_ALIGN_LAST_END 2u
#define LF_UI_TEXT_ALIGN_LAST_CENTER 3u
#define LF_UI_TEXT_ALIGN_LAST_JUSTIFY 4u /* the last line fills the width too (one without a space: the start) */
#define LF_UI_Z_INDEX_AUTO 0u           /* z_index zero */
#define LF_UI_Z_INDEX_INTEGER 1u        /* z_index: a stacking context's layer (positioned boxes, flex items) */
#define LF_UI_VERTICAL_ALIGN_BASELINE 0u    /* ABI 14: on the parent's baseline */
#define LF_UI_VERTICAL_ALIGN_SUB 1u
#define LF_UI_VERTICAL_ALIGN_SUPER 2u
#define LF_UI_VERTICAL_ALIGN_TEXT_TOP 3u
#define LF_UI_VERTICAL_ALIGN_TEXT_BOTTOM 4u
#define LF_UI_VERTICAL_ALIGN_MIDDLE 5u
#define LF_UI_VERTICAL_ALIGN_TOP 6u         /* the line box's top */
#define LF_UI_VERTICAL_ALIGN_BOTTOM 7u      /* the line box's bottom */
#define LF_UI_VERTICAL_ALIGN_LENGTH 8u      /* raised by vertical_align_value */
#define LF_UI_VERTICAL_ALIGN_PERCENT 9u     /* raised by vertical_align_value percent of its line height */
#define LF_UI_LINE_HEIGHT_NORMAL 0u     /* the font's ascent - descent + line gap; line_height +0.0 */
#define LF_UI_LINE_HEIGHT_NUMBER 1u     /* line_height times font_size (0: lines of no height) */
#define LF_UI_LINE_HEIGHT_LENGTH 2u     /* line_height itself */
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

/* A CSS length. AUTO: value and reserved zero. POINTS or PERCENT: reserved zero. CALC (document ABI 41):
 * the px part in value, the percentage part's float bits in reserved. */
typedef struct lf_ui_length {
    uint32_t unit;          /* offset 0: LF_UI_LENGTH_* */
    uint32_t reserved;      /* offset 4: zero, but the percentage's float bits for LF_UI_LENGTH_CALC to _SIZE */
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

/* Four corner radii of the border box along one axis, in points: finite, 0..LF_UI_MAX_COORDINATE (the
 * style's radii: the horizontal ones, a circular corner's; radii_y the vertical ones, document ABI 45). */
typedef struct lf_ui_corners {
    double top_left;        /* offset 0 */
    double top_right;       /* offset 8 */
    double bottom_right;    /* offset 16 */
    double bottom_left;     /* offset 24 */
} lf_ui_corners;            /* size 32 */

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
 * (margins and insets may be negative); aspect_ratio is 0 (none), positive, or negative: the ratio
 * without its sign, of the content box whatever box_sizing (a picture's natural one); align_items is not
 * AUTO; a MEASURED node has no children (L5: a measured node must be a leaf).
 * Content: NONE (content 0) or MEASURED with any 64-bit key naming the content for the host. The
 * document keeps the callback's answers for a leaf until its style or key changes: give changed
 * content a new key (a revision counter in some bits, for example). Or TEXT (content 0): font is a
 * document font (from 1), the string is text_length bytes at text_offset in the batch's text (on
 * character boundaries; the document copies it), set with font_size (>= 0, ABI 40), line_height (>= 0, as
 * line_height_unit says: LF_UI_LINE_HEIGHT_NORMAL with +0.0, a multiple of font_size, or a length),
 * letter_spacing (any sign), all at most LF_UI_MAX_COORDINATE in magnitude, white_space and
 * text_align (paint only: changing it alone lays nothing out again; in a line, its container's
 * alignment places it). A TEXT node has no children. Patching CONTENT with the same string changes
 * nothing. Or BREAK (ABI 13): a forced line break, a leaf with content zero and an empty text range; its
 * other text fields, when set, are its font (its line holds that font's line box, and its box is that
 * font's content area at the end of its line's text), as an inline box's. The text
 * fields are zero for MEASURED. For NONE, the text range is empty (offset and length 0) and the other
 * text fields are the container's strut and line alignment (ABI 13): font 0 (with every other field
 * zero, the usual case) is no strut, else a document font set with font_size (>= 0) and line_height
 * as for TEXT; letter_spacing is kept but changes nothing, white_space
 * says whether a line breaks between the boxes it holds (not of LF_UI_WHITE_SPACE_NOWRAP and PRE). reserved is zero.
 * Paint: rgba is the background, border_rgba colors every side of the border (its widths are the
 * layout's), radii round the border box, text_rgba colors a text leaf's glyphs.
 * Semantics (lf_ui_op.semantics, not lf_ui_op.fields): focus (LF_UI_FOCUS_*) with tab_index, as
 * HTML's tabindex (negative: focusable but skipped by Tab; 0: in tree order after the positives;
 * positive: first, by value then tree order); role (LF_UI_ROLE_*) and access (LF_UI_ACCESS_*).
 * label (LF_UI_SEMANTIC_LABEL): the accessible name, label_length bytes at label_offset in the
 * batch's text (on character boundaries; the document copies it); length 0 (and offset 0) is none.
 */
/* One end of a grid item's placement (ABI 16): LF_UI_GRID_LINE_*, an integer and a name in the
 * batch's text (offset and length; 0 and 0 for none). */
typedef struct lf_ui_grid_line {
    uint32_t kind;          /* offset 0: LF_UI_GRID_LINE_* */
    int32_t integer;        /* offset 4 */
    uint32_t name_offset;   /* offset 8 */
    uint32_t name_length;   /* offset 12 */
} lf_ui_grid_line;          /* size 16 */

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
    uint32_t justify_items;     /* offset 444: ALIGN_ITEMS: LF_UI_JUSTIFY_SELF_* | _SAFE */
    uint64_t content;           /* offset 448: the host's key for a MEASURED leaf; TEXT: lf_ui_hyphen's number;
                                 * zero otherwise */
    uint32_t border_rgba;       /* offset 456: straight 0xRRGGBBAA */
    uint32_t text_rgba;         /* offset 460 */
    lf_ui_corners radii;        /* offset 464 */
    uint32_t font;              /* offset 496: TEXT: a document font, from 1; NONE: the strut font, 0 for none */
    uint32_t text_offset;       /* offset 500: TEXT: the string's first byte in the batch's text */
    uint32_t text_length;       /* offset 504: TEXT: its length in bytes */
    uint32_t justify_self;      /* offset 508: ALIGN_SELF: LF_UI_JUSTIFY_SELF_* | _SAFE */
    double font_size;           /* offset 512: TEXT, NONE strut */
    double line_height;         /* offset 520: TEXT, NONE strut */
    double letter_spacing;      /* offset 528: TEXT */
    uint32_t focus;             /* offset 536: LF_UI_FOCUS_* */
    int32_t tab_index;          /* offset 540: FOCUSABLE: the sequential index; NONE: 0 */
    uint32_t role;              /* offset 544: LF_UI_ROLE_* */
    uint32_t access;            /* offset 548: LF_UI_ACCESS_* bits */
    uint32_t label_offset;      /* offset 552: LABEL: the name's first byte in the batch's text */
    uint32_t label_length;      /* offset 556: LABEL: its length; 0 is no label */
    double scrollbar_width;     /* offset 560: OVERFLOW: finite, >= 0. The scrollbars' width: overflow: scroll
                                   reserves it on both axes (the vertical bar's from the width, the horizontal
                                   bar's from the height), auto on an axis whose content overflows; 0 for none */
    uint32_t white_space;       /* offset 568: TEXT: LF_UI_WHITE_SPACE_* */
    uint32_t text_align;        /* offset 572: TEXT, NONE: LF_UI_TEXT_ALIGN_* (NONE: its lines) */
    uint32_t line_height_unit;  /* offset 576: TEXT, NONE strut: LF_UI_LINE_HEIGHT_* */
    uint32_t z_index_kind;      /* offset 580: POSITION: LF_UI_Z_INDEX_*; paint and hit-testing only */
    int32_t z_index;            /* offset 584: POSITION: the layer of an INTEGER z-index; zero for AUTO */
    uint32_t vertical_align;    /* offset 588: ALIGN_SELF: LF_UI_VERTICAL_ALIGN_* */
    double vertical_align_value; /* offset 592: ALIGN_SELF: LENGTH or PERCENT; +0.0 for the keywords */
    uint32_t table_layout;      /* offset 600: DISPLAY: a table's LF_UI_TABLE_LAYOUT_* */
    uint32_t border_collapse;   /* offset 604: DISPLAY: a table's LF_UI_BORDER_* */
    double border_spacing_x;    /* offset 608: DISPLAY: a table's border-spacing across, finite, >= 0 */
    double border_spacing_y;    /* offset 616: DISPLAY: down */
    uint32_t caption_side;      /* offset 624: DISPLAY: a caption's LF_UI_CAPTION_* */
    uint32_t column_span;       /* offset 628: DISPLAY: a cell's colspan, a column's span; 0 is 1, <= 1000 */
    uint32_t row_span;          /* offset 632: DISPLAY: a cell's rowspan; 0 is 1, <= 65534 */
    uint32_t text_direction;    /* offset 636: DISPLAY: LF_UI_TEXT_DIRECTION_* (ABI 27, CSS direction) */
    /* ABI 16, DISPLAY: a grid container's strings in the batch's text (offset, length; 0, 0 for none) */
    uint32_t grid_template_columns_offset; /* offset 640 */
    uint32_t grid_template_columns_length; /* offset 644 */
    uint32_t grid_template_rows_offset;    /* offset 648 */
    uint32_t grid_template_rows_length;    /* offset 652 */
    uint32_t grid_template_areas_offset;   /* offset 656 */
    uint32_t grid_template_areas_length;   /* offset 660 */
    uint32_t grid_auto_columns_offset;     /* offset 664 */
    uint32_t grid_auto_columns_length;     /* offset 668 */
    uint32_t grid_auto_rows_offset;        /* offset 672 */
    uint32_t grid_auto_rows_length;        /* offset 676 */
    uint32_t grid_auto_flow;               /* offset 680: LF_UI_GRID_FLOW_* */
    uint32_t paint_flags;                  /* offset 684: RGBA (ABI 43): LF_UI_PAINT_FLAG_* */
    lf_ui_grid_line grid_row_start;        /* offset 688: a grid item's lines */
    lf_ui_grid_line grid_row_end;          /* offset 704 */
    lf_ui_grid_line grid_column_start;     /* offset 720 */
    lf_ui_grid_line grid_column_end;       /* offset 736 */
    /* ABI 17, SEMANTIC_POINTER */
    uint32_t cursor;            /* offset 752: LF_UI_CURSOR_* */
    uint32_t cursor_image;      /* offset 756: the host's image, 0 for none (needs a keyword) */
    uint32_t user_select;       /* offset 760: LF_UI_USER_SELECT_* */
    uint32_t pointer;           /* offset 764: LF_UI_POINTER_* bits */
    /* ABI 20, FIELD_MARGIN */
    uint32_t margin_trim;       /* offset 768: LF_UI_MARGIN_TRIM_* bits */
    uint32_t writing_mode;      /* offset 772: LF_UI_WRITING_MODE_*, under LF_UI_FIELD_DISPLAY (ABI 25) */
    /* ABI 21, FIELD_POSITION */
    uint32_t float_side;        /* offset 776: LF_UI_FLOAT_* */
    uint32_t clear;             /* offset 780: LF_UI_CLEAR_* */
    /* ABI 29, FIELD_DISPLAY */
    uint32_t contain;           /* offset 784: LF_UI_CONTAIN_* bits (COMPRESSIBLE: ABI 49) */
    uint32_t line_clamp;        /* offset 788: lines, 0 for none (ABI 32, FIELD_DISPLAY) */
    lf_ui_length contain_intrinsic_width;  /* offset 792: POINTS, or AUTO for none */
    lf_ui_length contain_intrinsic_height; /* offset 808 */
    double transform[10];       /* offset 824: a b c d e f ew fw eh fh (ABI 37, FIELD_POSITION); zero for none
                                   (ABI 43: the identity is a transformation) */
    /* ABI 38, FIELD_CONTENT */
    lf_ui_length text_indent;   /* offset 904: a block container's text-indent: AUTO for none, POINTS or PERCENT, or CALC
                                   (additive in ABI 52) */
    double word_spacing;        /* offset 920: TEXT: added after each space and no-break space, any sign */
    /* ABI 39, FIELD_CONTENT */
    uint32_t font_kerning;      /* offset 928: TEXT: LF_UI_FONT_KERNING_* */
    uint32_t text_flags;        /* offset 932: TEXT (document ABI 41): LF_UI_TEXT_FLAGS_* */
    /* ABI 45, FIELD_DISPLAY */
    uint16_t orphans;           /* offset 936: a block container's orphans, 0 for the initial 2 */
    uint16_t widows;            /* offset 938: its widows, 0 for the initial 2 */
    uint32_t baseline_flags;    /* offset 940: an inline-level box's LF_UI_BASELINE_* */
    /* ABI 45, FIELD_RADII */
    lf_ui_corners radii_y;      /* offset 944: elliptical corners' vertical radii; 0 takes radii's */
} lf_ui_style;                  /* size 976 */

/* lf_ui_style.baseline_flags (document ABI 45): IGNORES_OVERFLOW, or-ed with one edge (bits 1 and 2;
 * both set is malformed) and, document ABI 52, one source (bits 3 and 4; both set is malformed): CSS
 * baseline-source, which of the box's baselines is on its line, whatever its overflow. AUTO: an inline-block's
 * last, any other box's first. A button laid out as an inline flex container takes LAST. */
#define LF_UI_BASELINE_IGNORES_OVERFLOW 1u
#define LF_UI_BASELINE_EDGE_MARGIN 0u
#define LF_UI_BASELINE_EDGE_BORDER 2u
#define LF_UI_BASELINE_EDGE_CONTENT 4u
#define LF_UI_BASELINE_SOURCE_AUTO 0u
#define LF_UI_BASELINE_SOURCE_FIRST 8u
#define LF_UI_BASELINE_SOURCE_LAST 16u

/* CSS font-kerning (document ABI 39): the font's kerning pairs apply but with NONE. */
#define LF_UI_FONT_KERNING_AUTO 0u
#define LF_UI_FONT_KERNING_NORMAL 1u
#define LF_UI_FONT_KERNING_NONE 2u
/* lf_ui_style.text_flags (document ABI 41): one overflow-wrap value, one word-break value and one unicode-bidi
 * value, or-ed. */
#define LF_UI_TEXT_FLAGS_OVERFLOW_WRAP_BREAK_WORD 1u
#define LF_UI_TEXT_FLAGS_OVERFLOW_WRAP_ANYWHERE 2u
#define LF_UI_TEXT_FLAGS_WORD_BREAK_BREAK_ALL 4u
#define LF_UI_TEXT_FLAGS_WORD_BREAK_KEEP_ALL 8u
#define LF_UI_TEXT_FLAGS_WORD_BREAK_BREAK_WORD 12u
#define LF_UI_TEXT_FLAGS_UNICODE_BIDI_EMBED 16u
#define LF_UI_TEXT_FLAGS_UNICODE_BIDI_ISOLATE 32u
#define LF_UI_TEXT_FLAGS_UNICODE_BIDI_BIDI_OVERRIDE 48u
#define LF_UI_TEXT_FLAGS_UNICODE_BIDI_ISOLATE_OVERRIDE 64u
#define LF_UI_TEXT_FLAGS_UNICODE_BIDI_PLAINTEXT 80u
/* plaintext on a block container whose text-align is left or right: its lines stay on that side whatever the
 * direction of their paragraph (with PLAINTEXT, text-align: start and end follow it). */
#define LF_UI_TEXT_FLAGS_UNICODE_BIDI_PLAINTEXT_ALIGNED 96u
/* Document ABI 50: text-orientation (inherited) in bits 16 and 17, text-combine-upright: all in bit 18. Decoded and kept. */
/* text-autospace: normal: an eighth of an em between an ideograph and a letter or a digit of another script, after the
 * first of the two, none where a line breaks between them. */
#define LF_UI_TEXT_FLAGS_AUTOSPACE (1u << 7)
/* A strut's, additive in ABI 52: the box gives its lines nothing of its own font's line box where they hold none of its
 * text (Quirks Mode 3.1, the line height calculation quirk). */
#define LF_UI_TEXT_FLAGS_HOLLOW (1u << 8)
/* text-fit, additive in ABI 52, on a block container: its lines are broken at the text's own size, then the text grows or
 * shrinks to fill their room: as the line that allows the least (neither of the two next bits), each line by itself but the
 * last one and those a forced break ends (PER_LINE), or each line (PER_LINE_ALL). Both bits of a pair are malformed. How far
 * it goes is in text_align's bits 16 to 31, in thousandths of the font size (0: no limit). A LF_UI_PAINT_TEXT's font_size is
 * then its line's. LETTER_PERCENT and WORD_PERCENT, on a text: its letter or word spacing is a percentage of its font size,
 * and follows it. */
#define LF_UI_TEXT_FLAGS_FIT_GROW (1u << 9)
#define LF_UI_TEXT_FLAGS_FIT_SHRINK (2u << 9)
#define LF_UI_TEXT_FLAGS_FIT_PER_LINE (1u << 11)
#define LF_UI_TEXT_FLAGS_FIT_PER_LINE_ALL (2u << 11)
#define LF_UI_TEXT_FLAGS_LETTER_PERCENT (1u << 13)
#define LF_UI_TEXT_FLAGS_WORD_PERCENT (1u << 14)
#define LF_UI_TEXT_FIT_LIMIT_SHIFT 16u
#define LF_UI_TEXT_FLAGS_TEXT_ORIENTATION_MIXED 0u
#define LF_UI_TEXT_FLAGS_TEXT_ORIENTATION_UPRIGHT (1u << 16)
#define LF_UI_TEXT_FLAGS_TEXT_ORIENTATION_SIDEWAYS (2u << 16)
/* `mixed` on a vertical line, its ideographs, kana and their punctuation upright (LF_UI_GLYPH_UPRIGHT); with _MIXED every
 * character lies on its side. Neither this nor _UPRIGHT is for a text on a horizontal line. */
#define LF_UI_TEXT_FLAGS_TEXT_ORIENTATION_MIXED_UPRIGHT (3u << 16)
#define LF_UI_TEXT_FLAGS_TEXT_COMBINE_UPRIGHT_ALL (1u << 18)
/* text-wrap-style (inherited) in bits 19 and 20, read on a block container: balance or pretty. 3 is malformed. */
#define LF_UI_TEXT_FLAGS_WRAP_BALANCE (1u << 19)
#define LF_UI_TEXT_FLAGS_WRAP_PRETTY (2u << 19)

/*
 * One mutation. Every field the kind does not use must be zero (doubles: +0.0 bit pattern).
 * INSERT: fields = LF_UI_FIELD_ALL, semantics = LF_UI_SEMANTIC_ALL and a complete style; target NONE; parent NONE only for the
 *         root of an empty document; before NONE (append) or a direct child of parent.
 * PATCH:  target; fields and semantics = any subsets (both 0 is a no-op); style members outside them zero.
 * MOVE:   target, parent, optional before; fields and semantics 0 and a zero style. The root cannot move; no cycles.
 * REMOVE_SUBTREE: target only. Removing the root empties the document.
 * Tags and reserved fields are checked per operation (LF_UI_MALFORMED_OPERATION); style values
 * are validated against the final tree of the batch, not per operation (LF_UI_INVALID_NODE).
 */
/* Document ABI 42: a MathML box's layout (MathML Core §3), in points; the kinds' parameters:
 * TOKEN, SURD: ink ascent, ink descent, italic correction, top accent attachment (with
 *   LF_UI_MATH_FLAG_TOP_ACCENT).
 * FRACTION: thickness, numerator shift (a stack's top shift), numerator gap (a stack's gap min),
 *   denominator shift (a stack's bottom shift), denominator gap, axis height.
 * SUB, SUP, SUBSUP: subscript shift down, subscript top max, subscript baseline drop min,
 *   superscript shift up, superscript bottom min, superscript baseline drop max, sub/superscript gap
 *   min, superscript bottom max with subscript, space after script, the base's italic correction.
 * UNDER, OVER, UNDEROVER: underscript shift min, gap, extra descender; overscript shift min, gap,
 *   extra ascender; accent base height; the base's italic correction; the overscript's top accent
 *   attachment.
 * SQRT, ROOT: vertical gap, rule thickness, extra ascender, kern before degree, kern after degree,
 *   degree bottom raise (a fraction of the radical's height).
 * SPACE: width, height, depth. PADDED: width, height, depth, lspace, voffset. TABLE (on an inline
 * table): axis height. ROW, BAR: none. A BAR child (a fraction's bar, a radical's overbar) and a SURD
 * child (a radical's sign) are sized and placed by their parent. */
#define LF_UI_EXTRA_MATH 1u
/* ABI 52: a float's shape-outside, its shape_offset and shape_length: only with LF_UI_FIELD_DISPLAY, a display set
 * without it having none. */
#define LF_UI_EXTRA_SHAPE 4u
/* ABI 52: what the node is to depth (CSS Transforms 2), its depth_offset and depth_length (empty: a flat box): numbers
 * apart by one space, finite. First flags: 1 it keeps the depth of the boxes in it (transform-style: preserve-3d as used),
 * 2 it shows nothing of itself seen from behind (backface-visibility: hidden), 4 it has a perspective, 8 no element made
 * it (1 and 4 of the box it is in reach the boxes in it). With 4, the perspective's length (from 0, taken as 1 below it)
 * and its origin: points and a fraction of the border box's width, then points and a fraction of its height. Then its
 * transformation when it leaves the box's plane, 22 numbers for each map of a product (at most 256), the last applied
 * first: sixteen of a 4 by 4 map of points about the border box's corner, row by row, and what each unit of the border
 * box's width, then of its height, adds to its translation (x, y, z). The style's transform then says where the box lies
 * alone: that map, flattened. */
#define LF_UI_EXTRA_DEPTH 8u
#define LF_UI_EXTRA_MULTICOL 2u      /* ABI 44: the operation's lf_ui_multicol */
#define LF_UI_MATH_ROW 1u
#define LF_UI_MATH_TOKEN 2u
#define LF_UI_MATH_FRACTION 3u
#define LF_UI_MATH_SUB 4u
#define LF_UI_MATH_SUP 5u
#define LF_UI_MATH_SUBSUP 6u
#define LF_UI_MATH_UNDER 7u
#define LF_UI_MATH_OVER 8u
#define LF_UI_MATH_UNDEROVER 9u
#define LF_UI_MATH_SQRT 10u
#define LF_UI_MATH_ROOT 11u
#define LF_UI_MATH_SPACE 12u
#define LF_UI_MATH_PADDED 13u
#define LF_UI_MATH_TABLE 14u
#define LF_UI_MATH_BAR 15u
#define LF_UI_MATH_SURD 16u
#define LF_UI_MATH_FLAG_STACK (1u << 0)
#define LF_UI_MATH_FLAG_LARGEOP_BASE (1u << 1)
#define LF_UI_MATH_FLAG_ACCENT (1u << 2)
#define LF_UI_MATH_FLAG_ACCENT_UNDER (1u << 3)
#define LF_UI_MATH_FLAG_UNDER_LIMIT (1u << 4)
#define LF_UI_MATH_FLAG_OVER_LIMIT (1u << 5)
#define LF_UI_MATH_FLAG_TOP_ACCENT (1u << 6)
#define LF_UI_MATH_FLAG_AUTO_WIDTH (1u << 7)
#define LF_UI_MATH_FLAG_AUTO_HEIGHT (1u << 8)
#define LF_UI_MATH_FLAG_AUTO_DEPTH (1u << 9)
#define LF_UI_MATH_FLAG_CENTER (1u << 10)
typedef struct lf_ui_math {
    uint32_t kind;          /* offset 0: LF_UI_MATH_* */
    uint32_t flags;         /* offset 4: LF_UI_MATH_FLAG_* */
    float params[14];       /* offset 8: finite */
} lf_ui_math;               /* size 64 */

/* lf_ui_multicol (document ABI 44): a multi-column container's columns, a box's place among them. */
#define LF_UI_MULTICOL_FILL_AUTO (1u << 0)
#define LF_UI_MULTICOL_SPAN_ALL (1u << 1)
#define LF_UI_MULTICOL_AVOID_BREAK_INSIDE (1u << 2)
#define LF_UI_MULTICOL_BREAK_BEFORE (1u << 3)
#define LF_UI_MULTICOL_BREAK_AFTER (1u << 4)
/* Document ABI 49: a container's column-wrap (neither: auto; both: malformed), and its column-height in lf_ui_multicol. */
#define LF_UI_MULTICOL_WRAP_NOWRAP (1u << 5)
#define LF_UI_MULTICOL_WRAP_WRAP (1u << 6)
/* A child's break-before and break-after: avoid or avoid-column (document ABI 50). Decoded and kept. */
#define LF_UI_MULTICOL_AVOID_BREAK_BEFORE (1u << 7)
#define LF_UI_MULTICOL_AVOID_BREAK_AFTER (1u << 8)
/* A box's box-decoration-break: clone: each of its fragments has its block-start and block-end border and padding. */
#define LF_UI_MULTICOL_DECORATION_CLONE (1u << 9)
#define LF_UI_MULTICOL_MAX_COUNT 65535u
#define LF_UI_RULE_NONE 0u
#define LF_UI_RULE_HIDDEN 1u
#define LF_UI_RULE_DOTTED 2u
#define LF_UI_RULE_DASHED 3u
#define LF_UI_RULE_SOLID 4u
#define LF_UI_RULE_DOUBLE 5u
#define LF_UI_RULE_GROOVE 6u
#define LF_UI_RULE_RIDGE 7u
#define LF_UI_RULE_INSET 8u
#define LF_UI_RULE_OUTSET 9u
typedef struct lf_ui_multicol {
    uint32_t column_count;  /* offset 0: 0 auto, <= LF_UI_MULTICOL_MAX_COUNT */
    uint32_t flags;         /* offset 4: LF_UI_MULTICOL_* */
    double column_width;    /* offset 8: points, finite, 0 to 1e9; 0 auto */
    double rule_width;      /* offset 16: points, finite, 0 to 1e9 */
    uint32_t rule_rgba;     /* offset 24: straight 0xRRGGBBAA */
    uint32_t rule_style;    /* offset 28: LF_UI_RULE_* */
    double column_height;   /* offset 32: points, finite, 0 to 1e9; 0 auto (document ABI 50) */
} lf_ui_multicol;           /* size 40 */

typedef struct lf_ui_op {
    uint32_t kind;          /* offset 0: LF_UI_OP_* */
    uint32_t fields;        /* offset 4: LF_UI_FIELD_* mask */
    lf_ui_node_ref target;  /* offset 8 */
    lf_ui_node_ref parent;  /* offset 32 */
    lf_ui_node_ref before;  /* offset 56 */
    lf_ui_style style;      /* offset 80 */
    uint32_t semantics;     /* offset 1056 (1016 before document ABI 45): LF_UI_SEMANTIC_* mask */
    uint32_t extras;        /* offset 1060: LF_UI_EXTRA_* (document ABI 42), zero for MOVE and REMOVE */
    lf_ui_math math;        /* offset 1064: with LF_UI_EXTRA_MATH, else zero */
    lf_ui_multicol multicol; /* offset 1128: with LF_UI_EXTRA_MULTICOL, else zero (document ABI 44) */
    uint32_t shape_offset;  /* offset 1168: with LF_UI_EXTRA_SHAPE, in the batch's text, else zero (document ABI 52) */
    uint32_t shape_length;  /* offset 1172 */
    uint32_t depth_offset;  /* offset 1176: with LF_UI_EXTRA_DEPTH, in the batch's text, else zero (document ABI 52) */
    uint32_t depth_length;  /* offset 1180 */
} lf_ui_op;                 /* size 1184 (document ABI 52: a shape and a depth; 1168 before) */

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
    uint32_t flags;         /* offset 52: LF_UI_SCENE_UNSEEN, else zero */
} lf_ui_scene_item;         /* size 56 */

/* The box is laid out but neither drawn nor hit: position-visibility hides it, or a box it is in (entry 9 of an anchor
 * record). */
#define LF_UI_SCENE_UNSEEN 1u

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

/* abi_version must equal LF_UI_DOCUMENT_ABI_VERSION; reserve is 0..LF_UI_DOCUMENT_MAX_NODES nodes of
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
 * text: text_length bytes of UTF-8 (at most LF_UI_MAX_TEXT_BYTES, else INVALID_COUNT; NULL when 0)
 * holding the strings of the batch's TEXT styles; not UTF-8 is INVALID_TEXT. Text leaves are measured
 * by the library: they never call measure.
 */
uint32_t lf_ui_document_apply(lf_ui_document *document, uint64_t expected_revision,
                              const lf_ui_op *operations, uint32_t operation_count,
                              const uint8_t *text, uint32_t text_length,
                              lf_ui_node_id *inserted, uint32_t inserted_capacity,
                              lf_ui_scene_command *commands, uint32_t command_capacity,
                              lf_ui_measure_fn measure, void *measure_context,
                              lf_ui_batch_result *out_result);

/* Copies the committed painter-ordered scene (for a first frame or a resynchronization). Writes
 * out_info for every status except INVALID_ARGUMENT; BUFFER_TOO_SMALL writes no item. */
uint32_t lf_ui_document_read_scene(lf_ui_document *document, lf_ui_scene_item *items,
                                   uint32_t item_capacity, lf_ui_scene_info *out_info);

/*
 * Hit-testing and batched pointer events (document ABI 5). Hit-testing reads the committed scene as
 * the display list draws it: a box contains (x, y) when x <= px < x + width and y <= py < y + height
 * (half-open) and the point is not outside one of its rounded corners. The topmost node is the last
 * one in the display list's (stacking) order whose box contains the point; children may overflow their parent, so a node
 * can be hit outside its parent's box, except that a node whose overflow is not VISIBLE clips its
 * descendants to its padding box (with the inner radii), and a DISPLAY_NONE subtree is never hit.
 * The target and all its ancestors are hovered, as in the DOM. Non-finite coordinates are
 * LF_UI_MALFORMED_INPUT.
 *
 * Each pointer (any host id, at most LF_UI_MAX_POINTERS at once) keeps its hover chain and pressed
 * buttons. Each input diffs the old and new chains by tree position: LEAVE for the old tail,
 * deepest first, then ENTER for the new tail, outermost first, then the input's own MOVE/DOWN/UP on
 * the new target (none when no box contains the point). A LEAVE input leaves the whole chain
 * and releases every button; a LEAVE for an unknown pointer is a no-op. Hover changes only on
 * inputs: after a batch of mutations, a host may resend the last position. A pointer with no
 * hovered node and no pressed button is forgotten. Events for a removed node carry
 * LF_UI_EVENT_TARGET_REMOVED and zero local coordinates.
 * Press: a pointer's first pressed button presses its hover chain (PRESS for each node, outermost
 * first, after the ENTERs and before the DOWN); the chain stays pressed (CSS :active) wherever the
 * pointer goes until its last button is released or it leaves, when RELEASE follows, deepest first
 * (a LEAVE input releases before it leaves). Releasing a button over a node fires CLICK, with that
 * button, on the deepest node that both the pressed chain and the new hover chain hold (the DOM's
 * nearest common ancestor of the down and up targets), after the UP and before the RELEASEs; none
 * when the pointer is over no node.
 * Bubbling: DOWN, UP, MOVE and CLICK carry their propagation path, path_length identities from
 * path_start in the paths buffer: the target first, then each ancestor up to the root. ENTER, LEAVE,
 * PRESS and RELEASE go to their node only (path_length 0).
 * All or nothing: on any status other than OK no pointer state changes and no event or path is
 * written; BUFFER_TOO_SMALL reports both required counts, and retrying with them gives the same
 * events.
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
#define LF_UI_EVENT_PRESS 6u
#define LF_UI_EVENT_RELEASE 7u
#define LF_UI_EVENT_CLICK 8u
#define LF_UI_EVENT_FOCUS_OUT 9u    /* the node lost the focus (a first button went down elsewhere) */
#define LF_UI_EVENT_FOCUS_IN 10u    /* the node took the focus: the deepest focusable node of the pressed chain */
#define LF_UI_EVENT_TARGET_REMOVED 1u

/* lf_ui_document_node_states bits. */
#define LF_UI_STATE_HOVERED 1u      /* a pointer is over the node or one of its descendants */
#define LF_UI_STATE_PRESSED 2u      /* a pointer pressed it (or a descendant) and holds a button */
#define LF_UI_STATE_FOCUSED 4u      /* the node is focused */
#define LF_UI_STATE_FOCUS_VISIBLE 8u /* focused and the focus is shown (moved by the keyboard) */
#define LF_UI_STATE_FOCUS_WITHIN 16u /* the node is focused or holds the focused node */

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
    uint32_t button;        /* offset 8: DOWN, UP and CLICK events; otherwise 0 */
    uint32_t input;         /* offset 12: index of the input that produced the event */
    lf_ui_node_id target;   /* offset 16 */
    double x;               /* offset 32: scene coordinates of the input (zero for LEAVE inputs) */
    double y;               /* offset 40 */
    double local_x;         /* offset 48: relative to the target's box origin */
    double local_y;         /* offset 56 */
    uint32_t flags;         /* offset 64: LF_UI_EVENT_TARGET_REMOVED */
    uint32_t buttons;       /* offset 68: pressed-button mask after the input */
    uint32_t path_start;    /* offset 72: DOWN, UP, MOVE, CLICK: first path entry; otherwise 0 */
    uint32_t path_length;   /* offset 76: the target, then each ancestor to the root; otherwise 0 */
} lf_ui_pointer_event;      /* size 80 */

typedef struct lf_ui_point {
    double x;
    double y;
} lf_ui_point;              /* size 16 */

typedef struct lf_ui_pointer_result {
    uint64_t scene_revision; /* offset 0: the committed scene the inputs were tested against */
    uint32_t count;          /* offset 8: OK: events/hits written; BUFFER_TOO_SMALL: required */
    uint32_t error_input;    /* offset 12: failing input or point, or LF_UI_NO_OPERATION */
    uint32_t path_count;     /* offset 16: pointer events: path entries written, or required */
    uint32_t reserved;       /* offset 20: zero */
} lf_ui_pointer_result;      /* size 24 */

/* 0..LF_UI_MAX_POINTER_INPUTS inputs, applied in order. Buffer and status rules as for apply. */
uint32_t lf_ui_document_pointer_events(lf_ui_document *document, const lf_ui_pointer_input *inputs,
                                       uint32_t input_count, lf_ui_pointer_event *events,
                                       uint32_t event_capacity, lf_ui_node_id *paths,
                                       uint32_t path_capacity, lf_ui_pointer_result *out_result);

/* The LF_UI_STATE_* bits of each node, from every pointer's committed state; 0 for an identity that
 * names no live node. state_capacity must be at least node_count (else BUFFER_TOO_SMALL with the
 * count). Buffer and status rules as for hit-testing. */
uint32_t lf_ui_document_node_states(lf_ui_document *document, const lf_ui_node_id *nodes,
                                    uint32_t node_count, uint32_t *states, uint32_t state_capacity,
                                    lf_ui_pointer_result *out_result);

/* One id per point (all zero where no node is hit); hit_capacity must be at least point_count. */
/* The cursor at a point (ABI 17): the node lf_ui_document_hit_test finds there (all zero for none) and
 * its computed cursor (its own, else its nearest ancestor's, else auto) with its image; auto resolved as
 * Chromium's EventHandler::SelectCursor: TEXT over editable content (LF_UI_POINTER_EDITABLE on it or an
 * ancestor) or over a text leaf whose used user-select is not NONE, else DEFAULT; DEFAULT over nothing. */
typedef struct lf_ui_cursor {
    lf_ui_node_id node;     /* offset 0 */
    uint32_t cursor;        /* offset 16: LF_UI_CURSOR_*, never INHERIT nor AUTO */
    uint32_t image;         /* offset 20: the image, 0 for none */
} lf_ui_cursor;             /* size 24 */

/* One cursor per point; cursor_capacity must be at least point_count. Buffer and status rules as for
 * hit-testing. */
uint32_t lf_ui_document_cursor_at(lf_ui_document *document, const lf_ui_point *points,
                                  uint32_t point_count, lf_ui_cursor *cursors, uint32_t cursor_capacity,
                                  lf_ui_pointer_result *out_result);

uint32_t lf_ui_document_hit_test(lf_ui_document *document, const lf_ui_point *points,
                                 uint32_t point_count, lf_ui_node_id *hits, uint32_t hit_capacity,
                                 lf_ui_pointer_result *out_result);

/* A node's scroll position (ABI 18; min_x and min_y since ABI 52): where to scroll it (its limits ignored), or where it is
 * scrolled and how far it scrolls: its scrollable overflow (its children's border boxes, the in-flow
 * ones with its end padding after them, and what their descendants reach while no box clips them)
 * past its scrollport (its padding box less its scrollbars), right and down (max_x, max_y, 0 or more), or left
 * and up on an axis whose content goes that way (min_x, min_y, 0 or less: direction rtl, vertical-rl, a reversed flex
 * container), never both; 0 for a box that is not a scroll container. */
typedef struct lf_ui_scroll {
    lf_ui_node_id node;     /* offset 0 */
    double x;               /* offset 16 */
    double y;               /* offset 24 */
    double max_x;           /* offset 32 */
    double max_y;           /* offset 40 */
    double min_x;           /* offset 48 */
    double min_y;           /* offset 56 */
} lf_ui_scroll;             /* size 64 */

/* Scroll each entry's node to its x and y, each clamped to how far it scrolls, in order,
 * and write one state per entry (all zero for an identifier naming no live node, which changes
 * nothing); state_capacity must be at least scroll_count. A non-finite offset is
 * LF_UI_MALFORMED_INPUT at its entry (out_result->error_input) and changes nothing. The host draws
 * the display list again. Buffer and status rules as for hit-testing. */
uint32_t lf_ui_document_set_scroll(lf_ui_document *document, const lf_ui_scroll *scrolls,
                                   uint32_t scroll_count, lf_ui_scroll *states, uint32_t state_capacity,
                                   lf_ui_pointer_result *out_result);

/* Each node's scroll state, all zero for an identifier naming no live node. */
uint32_t lf_ui_document_scroll_states(lf_ui_document *document, const lf_ui_node_id *nodes,
                                      uint32_t node_count, lf_ui_scroll *states, uint32_t state_capacity,
                                      lf_ui_pointer_result *out_result);

/*
 * Layout reads for a DOM the host emulates (document ABI 26), against the committed scene
 * (out_result->scene_revision changes whenever a box moves: a layout version for ResizeObserver
 * and IntersectionObserver). A node's boxes as the CSSOM View reads them, in scene coordinates;
 * all zero for an identifier naming no live node, and but for the node for a node without a box
 * (display: none on it or an ancestor, display: contents).
 */
#define LF_UI_BOX_LAID_OUT (1u << 0)    /* it has a box */
#define LF_UI_BOX_SCROLLS (1u << 1)     /* a scroll container (overflow hidden, scroll or auto) */
#define LF_UI_BOX_FIXED (1u << 2)       /* a fixed box or inside one: no scroll offset moves it */
#define LF_UI_BOX_INLINE (1u << 3)      /* an inline box: its client sizes are zero */
typedef struct lf_ui_box {
    lf_ui_node_id node;         /* offset 0 */
    uint32_t flags;             /* offset 16: LF_UI_BOX_* */
    uint32_t reserved;          /* offset 20: zero */
    double x;                   /* offset 24: the border box as laid out, moved by its scroll containers' */
    double y;                   /* offset 32:   offsets (its size as laid out: offsetWidth, ResizeObserver) */
    double width;               /* offset 40 */
    double height;              /* offset 48 */
    lf_ui_edges margin;         /* offset 56: used margins, physical (auto ones as distributed) */
    lf_ui_edges border;         /* offset 88: border widths (clientLeft, clientTop) */
    lf_ui_edges padding;        /* offset 120: used padding */
    double client_width;        /* offset 152: the padding box less the scrollbars (0 for an inline box) */
    double client_height;       /* offset 160 */
    double scroll_width;        /* offset 168: the client size plus how far it scrolls */
    double scroll_height;       /* offset 176 */
    double scroll_x;            /* offset 184: where it is scrolled (scrollLeft, scrollTop) */
    double scroll_y;            /* offset 192 */
    lf_ui_node_id offset_parent; /* offset 200: its nearest positioned ancestor, else (for a box that is
                                  * not positioned) its nearest table cell or table, else the root; zero for
                                  * the root and a fixed box (a host maps the root to body as it needs) */
    double offset_x;            /* offset 216: its border box from the offset parent's padding edge, as */
    double offset_y;            /* offset 224:   laid out (no scroll offset counts); from the origin without one */
    double drawn_x;             /* offset 232 (document ABI 46): the border box where it is drawn */
    double drawn_y;             /* offset 240:   (getBoundingClientRect, IntersectionObserver): through its */
    double drawn_width;         /* offset 248:   own and its ancestors' transformations, the scroll offsets */
    double drawn_height;        /* offset 256:   between them (the bounds of its corners); x, y, width and
                                 *   height when nothing transforms it; its edges within +-1e18, so its
                                 *   width and height at most 2e18 */
} lf_ui_box;                    /* size 264 */

/* One box per node; box_capacity must be at least node_count. Buffer and status rules as for
 * hit-testing. */
uint32_t lf_ui_document_read_boxes(lf_ui_document *document, const lf_ui_node_id *nodes,
                                   uint32_t node_count, lf_ui_box *boxes, uint32_t box_capacity,
                                   lf_ui_pointer_result *out_result);

/*
 * Whether a node's box is at a point, both as laid out (lf_ui_scene_item's coordinates; additive to document ABI 52:
 * absent from older libraries, resolve it explicitly): *out is 1 when its rectangle holds the point and, for an inline
 * box or a text that goes over several lines, one of them does, else 0. The rectangle of a wrapped link holds the text
 * beside its first and last lines too: a host that looks for a point in the scene asks this of the ones that hold it.
 * *out is written for LF_UI_OK alone. LF_UI_INVALID_ARGUMENT for a null or overlapping pointer or a point that is not
 * finite; LF_UI_WRONG_DOCUMENT or LF_UI_STALE_ID for an identifier that names no live node of the document;
 * LF_UI_STALE_REVISION while changes wait for their layout (lf_ui_document_hold_layout).
 */
uint32_t lf_ui_document_is_at(lf_ui_document *document, lf_ui_node_id node, double x, double y, uint32_t *out);

/*
 * A node's boxes where they are drawn, as getClientRects gives them (additive to document ABI 52: absent from older
 * libraries, resolve it explicitly): one for each line an inline box or a text is on, from the first, else its box
 * (lf_ui_box's drawn_x, drawn_y, drawn_width, drawn_height); none for a node without a box. rects takes four values a box:
 * x, y, width, height, for rect_capacity boxes, and may be null when that is 0. *out_count is how many there are, written
 * for LF_UI_OK and for LF_UI_BUFFER_TOO_SMALL (no box is written then). LF_UI_INVALID_ARGUMENT for a null or
 * overlapping pointer; LF_UI_WRONG_DOCUMENT or LF_UI_STALE_ID for an identifier that names no live node of the document;
 * LF_UI_STALE_REVISION while changes wait for their layout (lf_ui_document_hold_layout).
 */
uint32_t lf_ui_document_read_client_rects(lf_ui_document *document, lf_ui_node_id node, double *rects,
                                          uint32_t rect_capacity, uint32_t *out_count);

/*
 * The parts a transformed box the columns broke is drawn in (additive to document ABI 52: absent from older libraries, resolve
 * it explicitly): each of its fragments through the transformation about that one, with what is in it. A host that looks for a
 * point itself takes it back through each. parts takes four values for each, part_capacity of them at most: the fragment as
 * laid out (x, y, width, height). *out_count is how many there are, 64 at most and 0 for a box drawn at once. The rest, and
 * the errors, as lf_ui_document_read_client_rects.
 */
uint32_t lf_ui_document_read_parts(lf_ui_document *document, lf_ui_node_id node, double *parts, uint32_t part_capacity,
                                   uint32_t *out_count);

/*
 * Where each node's box is (additive to document ABI 51: absent from older libraries, resolve it explicitly): the
 * record of lf_ui_document_read_boxes with its flags, its border box as laid out and as drawn, its border widths and
 * its client size, every other member zero. For a host that asks thousands of boxes a frame: the rest of the record
 * costs a walk of each node's children.
 */
uint32_t lf_ui_document_read_places(lf_ui_document *document, const lf_ui_node_id *nodes,
                                   uint32_t node_count, lf_ui_box *boxes, uint32_t box_capacity,
                                   lf_ui_pointer_result *out_result);

/*
 * The containing block an inline box is for the absolute boxes in it (CSS 2.1 10.1; additive to document ABI 52:
 * absent from older libraries, resolve it explicitly): from the start padding edge of its first fragment to the end
 * one of its last, a negative size taken as zero, in lf_ui_document_read_boxes' coordinates. out takes four values:
 * x, y, width, height; it is written for LF_UI_OK alone. LF_UI_INVALID_ARGUMENT for a null or overlapping pointer;
 * LF_UI_INVALID_REFERENCE for a node that is no such block (not an inline box; neither positioned nor made to hold
 * absolute boxes; on no line; without such a box in it); LF_UI_WRONG_DOCUMENT or LF_UI_STALE_ID for an identifier
 * that names no live node of the document; LF_UI_STALE_REVISION while changes wait for their layout
 * (lf_ui_document_hold_layout).
 */
uint32_t lf_ui_document_inline_containing_block(lf_ui_document *document, lf_ui_node_id node, double *out);

/*
 * What a sticky box may move by as the window scrolls, for a host that scrolls it itself (CSS Positioned Layout 3 3.4;
 * additive to document ABI 52: absent from older libraries, resolve it explicitly). out takes ten values, across then
 * down: where the flow puts its border box (2), how far its margin box is from its containing block's edge before it
 * (2) and after it (2), then its left, top, right and bottom insets in pixels, a percentage taken of the root's box,
 * NaN for auto (4); in lf_ui_document_read_boxes' coordinates at a scroll of 0. LF_UI_INVALID_REFERENCE for a node
 * that is no sticky box or has no box; the other errors are lf_ui_document_inline_containing_block's.
 */
uint32_t lf_ui_document_sticky_room(lf_ui_document *document, lf_ui_node_id node, double *out);

/*
 * The number of a string of UTF-8 (length bytes) as a TEXT leaf's `content` says it: what the lines of the text that
 * break at a soft hyphen end with (CSS Text 4 6.3.1, hyphenate-character), 0 for "-", which is what 0 is without a call.
 * Its characters must be the leaf's font's (as the text's own). The process keeps 1,024 strings of 64 bytes: a longer
 * one is cut, one more is "-". Additive to document ABI 52: absent from older libraries, resolve it explicitly.
 */
uint32_t lf_ui_hyphen(const uint8_t *text, uint32_t length);

/* Each node's committed style as the host sent it (getComputedStyle's declared values; used sizes
 * and edges are read_boxes'), its string offsets zero (they named the batch's text; lengths are kept);
 * all zero for an identifier naming no live node. style_capacity must be at least node_count. */
uint32_t lf_ui_document_read_styles(lf_ui_document *document, const lf_ui_node_id *nodes,
                                    uint32_t node_count, lf_ui_style *styles, uint32_t style_capacity,
                                    lf_ui_pointer_result *out_result);

/*
 * Focus and keyboard (document ABI 6). A node takes focus when its focus is FOCUSABLE, it is not
 * LF_UI_ACCESS_DISABLED and neither it nor an ancestor is DISPLAY_NONE; at most one node is focused.
 * A pointer's first button down focuses the deepest node of its hover chain that takes focus, or
 * blurs when none does (FOCUS_OUT then FOCUS_IN pointer events, after the DOWN; such a focus is not
 * visible). Key batches move the focus and deliver keys:
 *   FOCUS_NEXT / FOCUS_PREVIOUS: the next or previous node of the sequential order (HTML's: positive
 *     indices by value then tree order, then index 0 in tree order; negative indices skipped),
 *     wrapping around; from a node outside the order, after its tree position. The library does not
 *     take Tab itself: send FOCUS_NEXT for a Tab the host's handlers left alone. Visible focus.
 *   FOCUS_NODE: focus node, which must take focus (else LF_UI_NOT_FOCUSABLE); visible with
 *     LF_UI_KEY_INPUT_FOCUS_VISIBLE.   BLUR: focus nothing.
 *   KEY_DOWN / KEY_UP (key and modifiers are the host's, passed through; REPEAT on a down) and TEXT
 *     (a Unicode scalar value) go to the focused node, or to the root when none is, and bubble: the
 *     event's path is the target then each ancestor up to the root.
 * Focus changes are FOCUS_OUT (the old node) then FOCUS_IN (the new one); they do not bubble. When
 * the focused node was removed or no longer takes focus, the next batch first reports its FOCUS_OUT
 * (TARGET_REMOVED if it is gone). All or nothing, as for pointer batches.
 */
#define LF_UI_NOT_FOCUSABLE 36u
#define LF_UI_MAX_KEY_INPUTS 10000u

#define LF_UI_KEY_DOWN 1u
#define LF_UI_KEY_UP 2u
#define LF_UI_KEY_TEXT 3u
#define LF_UI_KEY_FOCUS_NEXT 4u
#define LF_UI_KEY_FOCUS_PREVIOUS 5u
#define LF_UI_KEY_FOCUS_NODE 6u
#define LF_UI_KEY_BLUR 7u
#define LF_UI_KEY_INPUT_REPEAT 1u           /* KEY_DOWN only */
#define LF_UI_KEY_INPUT_FOCUS_VISIBLE 2u    /* FOCUS_NODE only */

#define LF_UI_KEY_EVENT_FOCUS_OUT 1u
#define LF_UI_KEY_EVENT_FOCUS_IN 2u
#define LF_UI_KEY_EVENT_KEY_DOWN 3u
#define LF_UI_KEY_EVENT_KEY_UP 4u
#define LF_UI_KEY_EVENT_TEXT 5u
#define LF_UI_KEY_EVENT_REPEAT 1u
#define LF_UI_KEY_EVENT_FOCUS_VISIBLE 2u    /* FOCUS_IN, and keys: the focus is shown */
#define LF_UI_KEY_EVENT_TARGET_REMOVED 4u   /* FOCUS_OUT of a node that no longer exists */

/* One input; the fields its kind does not use are zero (else LF_UI_MALFORMED_INPUT). */
typedef struct lf_ui_key_input {
    uint32_t kind;          /* offset 0: LF_UI_KEY_* */
    uint32_t key;           /* offset 4: KEY_DOWN, KEY_UP: the host's key code */
    uint32_t modifiers;     /* offset 8: KEY_DOWN, KEY_UP, TEXT: the host's modifier bits */
    uint32_t flags;         /* offset 12: LF_UI_KEY_INPUT_* */
    uint32_t codepoint;     /* offset 16: TEXT: a Unicode scalar value */
    uint32_t reserved;      /* offset 20: zero */
    lf_ui_node_id node;     /* offset 24: FOCUS_NODE */
} lf_ui_key_input;          /* size 40 */

typedef struct lf_ui_key_event {
    uint32_t kind;          /* offset 0: LF_UI_KEY_EVENT_* */
    uint32_t input;         /* offset 4: index of the input that produced it */
    uint32_t key;           /* offset 8: KEY_DOWN, KEY_UP */
    uint32_t modifiers;     /* offset 12: KEY_DOWN, KEY_UP, TEXT */
    uint32_t codepoint;     /* offset 16: TEXT */
    uint32_t flags;         /* offset 20: LF_UI_KEY_EVENT_* */
    lf_ui_node_id target;   /* offset 24 */
    uint32_t path_start;    /* offset 40: KEY_DOWN, KEY_UP, TEXT: first path entry */
    uint32_t path_length;   /* offset 44 */
} lf_ui_key_event;          /* size 48 */

/* 0..LF_UI_MAX_KEY_INPUTS inputs, applied in order. out_result as for pointer events (count, path_count,
 * error_input). Buffer and status rules as for apply. */
uint32_t lf_ui_document_key_events(lf_ui_document *document, const lf_ui_key_input *inputs,
                                   uint32_t input_count, lf_ui_key_event *events, uint32_t event_capacity,
                                   lf_ui_node_id *paths, uint32_t path_capacity,
                                   lf_ui_pointer_result *out_result);

/* The focused node (all zero when none) and whether its focus is visible (1) or not (0). */
uint32_t lf_ui_document_focused(lf_ui_document *document, lf_ui_node_id *out_node, uint32_t *out_visible);

void lf_ui_document_destroy(lf_ui_document *document);

/*
 * Experimental text-measurement ABI, versioned separately (lf_ui_text_abi_version); these additive
 * exports may be absent from older libraries. A host describes each font once (its line metrics
 * and glyph advances at a pixel size, as its rasterizer reports them: FrogEngine's FreeType gives
 * integer advances, ascent, descent and line gap) and measures text with it, typically from the
 * document's measure callback. The rules are the library's, the same on every host:
 * white-space: normal (spaces, tabs, line feeds, carriage returns and form feeds collapse into one
 * space; a space at a line's start or end takes no room), breaks at those spaces, at zero-width
 * spaces and after a hyphen or slash inside a word before a letter (UAX #14; a word wider than the
 * line overflows it), greedy lines, advances scaled from the font's pixel size to the
 * style's font size plus the letter spacing after every character, and lines of line_height times
 * the font size, or of the font's ascent - descent + line gap (scaled) when line_height is 0
 * (normal). For one line at the font's own size without letter spacing, the width is the sum of the
 * advances, as FrogEngine's font_measure_text computes it. Requests: UNDEFINED (max-content) is one
 * line; MIN_CONTENT is the widest word, with the lines that width needs; EXACTLY and AT_MOST wrap
 * at their size (AT_MOST reports the widest line). The height axis is ignored. Text with no word is
 * 0 x 0. A font is immutable: measuring with one font from several threads at once is safe.
 * Text ABI 2: kerning. lf_ui_text_font_create_kerned also takes a font's kerning pairs
 * (lf_ui_kern_pair: left and right codepoints, strictly increasing by left then right, and the
 * advance adjustment after left when right follows it, at the font's pixel size like the advances: a
 * host converts its 'kern' table's or GPOS pair adjustments' font units as units * pixel_size /
 * units_per_em). Text set in the font adds a pair's adjustment, scaled to the font size, between two
 * characters of a word, across a collapsed space (the pairs with U+0020) and across a break after a
 * hyphen or a slash; never across text runs or an inline box's edge. lf_ui_text_font_create is a font
 * with no pairs, which sets text as text ABI 1 did. Text ABI 1 is refused.
 */
/* Text ABI 3 (document ABI 50): lf_ui_font_metrics grows to 48 bytes, x_height at 40 (the lowercase x's height above the
 * baseline at pixel_size, >= 0; 0 when the host does not know it). Text ABI 2 is refused (document ABI 50). */
#define LF_UI_TEXT_ABI_VERSION 4u
#define LF_UI_MAX_KERN_PAIRS (1u << 22)
#define LF_UI_INVALID_FONT 32u          /* a metric, glyph or kerning pair out of range, unsorted glyphs or pairs, nonzero reserved */
#define LF_UI_INVALID_TEXT 33u          /* the text is not well-formed UTF-8 */
#define LF_UI_INVALID_TEXT_STYLE 34u    /* font_size not positive, a negative line height, NaN/Inf */
#define LF_UI_MALFORMED_REQUEST 35u     /* unknown mode, nonzero reserved, a size on UNDEFINED or MIN_CONTENT, NaN/Inf/negative */
#define LF_UI_MAX_TEXT_BYTES (1u << 24)

typedef struct lf_ui_text_font lf_ui_text_font;

/* A font's line metrics at pixel_size, FreeType's signs: descent is zero or negative. */
typedef struct lf_ui_font_metrics {
    double pixel_size;      /* offset 0: > 0 */
    double ascent;          /* offset 8: >= 0 */
    double descent;         /* offset 16: <= 0 */
    double line_gap;        /* offset 24: >= descent - ascent (a few fonts have a negative one) */
    double missing_advance; /* offset 32: >= 0, for a character with no glyph (0: FrogEngine skips it) */
    double x_height;        /* offset 40: >= 0, the lowercase x's height (text ABI 3; 0: unknown) */
    double cap_height;      /* offset 48: >= 0, the capitals' height (text ABI 4, 56 bytes; 0: unknown) */
} lf_ui_font_metrics;       /* size 48 */

typedef struct lf_ui_glyph_advance {
    uint32_t codepoint;     /* offset 0: a Unicode scalar value, strictly increasing along the table */
    uint32_t reserved;      /* offset 4: zero */
    double advance;         /* offset 8: >= 0, at the font's pixel size */
} lf_ui_glyph_advance;      /* size 16 */

typedef struct lf_ui_kern_pair {
    uint32_t left;          /* offset 0: a Unicode scalar value */
    uint32_t right;         /* offset 4: a Unicode scalar value; (left, right) strictly increasing along the table */
    double adjustment;      /* offset 8: finite, any sign, at the font's pixel size */
} lf_ui_kern_pair;          /* size 16 */

typedef struct lf_ui_text_style {
    double font_size;       /* offset 0: > 0 */
    double line_height;     /* offset 8: a multiple of font_size, or 0 for normal */
    double letter_spacing;  /* offset 16: any sign (a width that would be negative is 0) */
} lf_ui_text_style;         /* size 24 */

uint32_t lf_ui_text_abi_version(void);

/* abi_version must equal LF_UI_TEXT_ABI_VERSION (else LF_UI_ABI_MISMATCH). glyphs may be NULL when
 * glyph_count is 0; at most 0x110000 glyphs. Writes *out_font only on OK. */
uint32_t lf_ui_text_font_create(uint32_t abi_version, const lf_ui_font_metrics *metrics,
                                const lf_ui_glyph_advance *glyphs, uint32_t glyph_count,
                                lf_ui_text_font **out_font);

/* As lf_ui_text_font_create, with kerning pairs (text ABI 2). pairs may be NULL when pair_count is 0; at
 * most LF_UI_MAX_KERN_PAIRS (LF_UI_INVALID_COUNT otherwise). Unsorted pairs, an invalid codepoint or a
 * non-finite adjustment: LF_UI_INVALID_FONT. Writes *out_font only on OK. */
uint32_t lf_ui_text_font_create_kerned(uint32_t abi_version, const lf_ui_font_metrics *metrics,
                                       const lf_ui_glyph_advance *glyphs, uint32_t glyph_count,
                                       const lf_ui_kern_pair *pairs, uint32_t pair_count,
                                       lf_ui_text_font **out_font);

/* What a font has beside its metrics and glyphs. over, under: the height of the marks over and under the text set in it
 * (CSS text-emphasis) at pixel_size, >= 0. They are annotations, as a ruby's: they sit on the text's em box, outside a ruby
 * annotation on the same side; the font's ascent and descent and the line's box stay what they are, and a line goes down by
 * what its annotations need more than the room over it. em_ascent: how much of an em is over the baseline at pixel_size,
 * 0 to pixel_size (0: unknown, the em is then parted as the ascent and the descent). flags: LF_UI_FONT_*. upright: how far a
 * character that stands upright takes a vertical line on at pixel_size, >= 0 (0: unknown, as far as it is wide). */
typedef struct lf_ui_font_traits {
    double over;            /* offset 0 */
    double under;           /* offset 8 */
    double em_ascent;       /* offset 16 */
    uint32_t flags;         /* offset 24 */
    uint32_t reserved;      /* offset 28: zero */
    double upright;         /* offset 32 */
} lf_ui_font_traits;        /* size 40 */

/* Half of a pair's adjustment is in each of its two glyphs' advances (a kern or kerx table's pairs), not all of it in the
 * first one's. Kept with the font; the layout does not read it yet. */
#define LF_UI_FONT_SPLIT_KERNING 1u

/* As lf_ui_text_font_create_kerned (which has every trait at zero), with the font's traits (added to text ABI 3). A number
 * not finite or negative, a height over the layout's maximum, em_ascent over pixel_size, an unknown flag, reserved not zero:
 * LF_UI_INVALID_FONT. */
uint32_t lf_ui_text_font_create_with(uint32_t abi_version, const lf_ui_font_metrics *metrics,
                                     const lf_ui_glyph_advance *glyphs, uint32_t glyph_count,
                                     const lf_ui_kern_pair *pairs, uint32_t pair_count,
                                     const lf_ui_font_traits *traits, lf_ui_text_font **out_font);

/* Destroy each font exactly once, after its last use and before unloading the module; NULL is a no-op. */
void lf_ui_text_font_destroy(lf_ui_text_font *font);

/* The content box of length bytes of UTF-8 (at most LF_UI_MAX_TEXT_BYTES; text may be NULL when
 * length is 0) for request, whose node and content are ignored (pass the document's request as is).
 * Writes *out_size only on OK; out_size must not overlap an input. */
uint32_t lf_ui_text_measure(const lf_ui_text_font *font, const uint8_t *text, uint32_t length,
                            const lf_ui_text_style *style, const lf_ui_measure_request *request,
                            lf_ui_size *out_size);

/*
 * Display list (document ABI 4): what a renderer draws for the committed document, in painter order,
 * written by one call into caller buffers, allocating nothing. The renderer recomputes nothing:
 * rectangles are absolute (scene coordinates, as float), text is broken into lines and every glyph
 * placed. Boxes come in stacking order (document ABI 12, CSS 2 Appendix E; hit-testing's, backwards):
 * a stacking context (the root; a positioned box, or a flex item, with an INTEGER z-index) paints
 * its own box, then its contexts with a negative z-index from the lowest, then its in-flow boxes
 * that are not positioned in tree order, then its positioned boxes with z-index auto and its
 * contexts at 0 in tree order (each positioned box with the in-flow boxes inside it), then its
 * positive contexts from the lowest; a context paints what is inside it. A box painted away from
 * its ancestors keeps their clips: each clipping ancestor's PUSH_CLIP comes again around it. A
 * document whose boxes are all positioned or all static, without z-index, is painted in tree order.
 * For each box:
 *   FILL its border box with rgba when rgba's alpha is nonzero and the box is not empty;
 *   BORDER when a border width is positive and border_rgba visible: the band between the border box
 *     and the box moved in by border (left, top, right, bottom), outer corners rounded by radii and
 *     radii_y (elliptical, document ABI 45), the inner curves following from them as in CSS (a cell of a
 *     table whose borders collapse: its box grown by half its border on each side, the border centred on
 *     its edges);
 *   PUSH_CLIP its padding box (radii: each horizontal radius less its side's border, radii_y each
 *     vertical one less its top's or bottom's) when its overflow
 *     is not VISIBLE and it has children or content; everything up to the matching POP_CLIP is clipped
 *     to it, within the clips already pushed. An empty padding box hides everything inside but
 *     the fixed boxes (which no clip but the root's holds), and is then not written (nor the clip);
 *   its content: one TEXT per line of a text leaf whose text_rgba is visible (rect: the line box;
 *     baseline: the absolute y the glyphs sit on; glyph_count glyphs from first_glyph, each drawn with
 *     its origin at (x, baseline), in font at font_size), or CONTENT for a MEASURED leaf (rect: its
 *     content box; content: the host's key; the host draws it, an image for example);
 *   what is painted inside it, then POP_CLIP if it pushed one.
 * A DISPLAY_NONE node paints nothing, nor anything inside it. Radii are those of the border box,
 * scaled down together when adjacent radii overlap (CSS). Line breaking, white space and letter
 * spacing are the text ABI's rules; a missing glyph is still written (with no advance).
 * Versioning: rebuild the list when the document revision changes (the scene revision follows boxes
 * and paint but not, for example, a padding change that moves text without moving its box).
 */
#define LF_UI_PAINT_FILL 1u
#define LF_UI_PAINT_BORDER 2u
#define LF_UI_PAINT_TEXT 3u
#define LF_UI_PAINT_CONTENT 4u
#define LF_UI_PAINT_PUSH_CLIP 5u
#define LF_UI_PAINT_POP_CLIP 6u
#define LF_UI_PAINT_PUSH_TRANSFORM 7u  /* ABI 37: a b c d in radii, e f in rect.x, rect.y */
/* The flags of a LF_UI_PAINT_PUSH_TRANSFORM (document ABI 52); none for the matrix above. A plane seen in depth: the
 * commands up to its POP_TRANSFORM are of points (x, y), as laid out; with u = x - rect.width, v = y - rect.height,
 *   X = a u + c v + e, Y = b u + d v + f (a b c d in radii, e f in rect.x, rect.y, as a matrix's),
 *   W = border.left u + border.top v + border.right,
 *   Z = radii_y.top_left u + radii_y.top_right v + radii_y.bottom_right,
 * the point is drawn at (X / W, Y / W) where W > 0 and nowhere else, and of two points drawn at one place the one with the
 * greater Z / W is the nearer. INSIDE: in the 3D rendering context of the plane it comes in; its map already holds those of
 * the planes around it up to the context's first one (without INSIDE), and applies in place of theirs. The planes of a
 * context come in paint order, to be drawn from the farthest to the nearest, each with its own commands only. */
#define LF_UI_PAINT_PLANE 1u
#define LF_UI_PAINT_PLANE_INSIDE 2u
#define LF_UI_PAINT_POP_TRANSFORM 8u
#define LF_UI_PAINT_OUTLINE 9u         /* ABI 43: a node's outline, rect its border box */
#define LF_UI_PAINT_COLUMN_RULE 10u    /* ABI 44: rect the rule, rgba, content its LF_UI_RULE_* style */
/* lf_ui_style.paint_flags (document ABI 43, under LF_UI_FIELD_RGBA) */
#define LF_UI_PAINT_FLAG_OUTLINE (1u << 0)
#define LF_UI_PAINT_FLAG_STACKING_CONTEXT (1u << 1) /* ABI 45: a stacking context the core does not see */

typedef struct lf_ui_paint_rect {
    float x;                /* offset 0 */
    float y;                /* offset 4 */
    float width;            /* offset 8 */
    float height;           /* offset 12 */
} lf_ui_paint_rect;         /* size 16 */

typedef struct lf_ui_paint_corners {
    float top_left;         /* offset 0 */
    float top_right;        /* offset 4 */
    float bottom_right;     /* offset 8 */
    float bottom_left;      /* offset 12 */
} lf_ui_paint_corners;      /* size 16 */

typedef struct lf_ui_paint_edges {
    float left;             /* offset 0 */
    float top;              /* offset 4 */
    float right;            /* offset 8 */
    float bottom;           /* offset 12 */
} lf_ui_paint_edges;        /* size 16 */

/* One command; the fields its kind does not use are zero. */
typedef struct lf_ui_paint_command {
    uint32_t kind;              /* offset 0: LF_UI_PAINT_* */
    uint32_t rgba;              /* offset 4: FILL, BORDER, TEXT: straight 0xRRGGBBAA */
    lf_ui_node_id node;         /* offset 8: the node that painted it */
    lf_ui_paint_rect rect;      /* offset 24: FILL, BORDER: border box (BORDER of a collapsing table's
                                   cell: grown by half its border); TEXT: line box; CONTENT: content
                                   box; PUSH_CLIP: padding box */
    lf_ui_paint_corners radii;  /* offset 40: FILL, BORDER, PUSH_CLIP */
    lf_ui_paint_edges border;   /* offset 56: BORDER: widths */
    uint64_t content;           /* offset 72: CONTENT: the host's key */
    uint32_t font;              /* offset 80: TEXT: a document font */
    uint32_t first_glyph;       /* offset 84: TEXT */
    uint32_t glyph_count;       /* offset 88: TEXT */
    float font_size;            /* offset 92: TEXT */
    float baseline;             /* offset 96: TEXT: absolute y */
    uint32_t flags;             /* offset 100: PUSH_TRANSFORM: LF_UI_PAINT_PLANE* (ABI 52), else zero */
    lf_ui_paint_corners radii_y; /* offset 104: FILL, BORDER, PUSH_CLIP: the vertical radii (ABI 45) */
} lf_ui_paint_command;          /* size 120 */

typedef struct lf_ui_paint_glyph {
    uint32_t codepoint;     /* offset 0: a Unicode scalar value, with LF_UI_GLYPH_UPRIGHT or not */
    float x;                /* offset 4: absolute x of its origin; y is its line's baseline */
} lf_ui_paint_glyph;        /* size 8 */

/* It stands upright on a vertical line, in a TEXT whose matrix lays its text on its side: x is where its cell starts along
 * the line, and it is centred across it. Only where a text asks for it (LF_UI_TEXT_FLAGS_TEXT_ORIENTATION_UPRIGHT and
 * _MIXED_UPRIGHT). */
#define LF_UI_GLYPH_UPRIGHT (1u << 31)

typedef struct lf_ui_paint_info {
    uint64_t document_revision;  /* offset 0 */
    uint64_t scene_revision;     /* offset 8 */
    uint32_t command_count;      /* offset 16: OK: written; BUFFER_TOO_SMALL: required */
    uint32_t glyph_count;        /* offset 20: likewise */
    uint32_t clip_depth;         /* offset 24: the deepest clip nesting */
    uint32_t reserved;           /* offset 28: zero */
} lf_ui_paint_info;              /* size 32 */

/* Holds font for the document's text leaves and writes its number (from 1, at most 1024 fonts held at
 * once, then LF_UI_INVALID_FONT) to *out_font (0 on error): a removed font's number when there is one. The document shares the font: it may be destroyed
 * with lf_ui_text_font_destroy afterwards, the document keeps it until its own destruction. font must
 * come from this loaded library. NULL font: LF_UI_INVALID_FONT. */
uint32_t lf_ui_document_add_font(lf_ui_document *document, const lf_ui_text_font *font, uint32_t *out_font);

/* Stops holding the font numbered font (ABI 34): the document drops its share of it, and
 * lf_ui_document_add_font gives the number out again. No committed node's text or strut may name it
 * (LF_UI_FONT_IN_USE); LF_UI_INVALID_FONT when no font has that number. Between batches, as add_font. */
uint32_t lf_ui_document_remove_font(lf_ui_document *document, uint32_t font);

/* Holds replacement under the number of the font numbered font, dropping the document's share of the
 * one it held (ABI 34). No committed node's text or strut may name it (LF_UI_FONT_IN_USE): a host
 * recycles the numbers of fonts it no longer sets text in. LF_UI_INVALID_FONT when no font has that
 * number, or for a NULL replacement. */
uint32_t lf_ui_document_replace_font(lf_ui_document *document, uint32_t font,
                                     const lf_ui_text_font *replacement);

/* Writes the display list: commands and glyphs while the buffers have room (NULL when the capacity
 * is 0), and out_info for every status but INVALID_ARGUMENT. BUFFER_TOO_SMALL: out_info holds the
 * required counts and the buffers' contents are unspecified. */
uint32_t lf_ui_document_read_paint(lf_ui_document *document, lf_ui_paint_command *commands,
                                   uint32_t command_capacity, lf_ui_paint_glyph *glyphs,
                                   uint32_t glyph_capacity, lf_ui_paint_info *out_info);

/* Paints from then on only the in-flow boxes with in-flow content in the band from top to bottom of the
 * page's space (enabled 1), or everything (enabled 0): what the next lf_ui_document_read_paint writes. A
 * positioned, fixed, transformed box or a stacking context is always painted; a box clipping its content
 * vertically bounds it. A band not finite, or upside down, paints everything. */
uint32_t lf_ui_document_set_paint_window(lf_ui_document *document, uint32_t enabled, double top,
                                         double bottom);

/* The device pixels a point covers (1 in a new document): where the boxes of LF_UI_CONTAIN_SETTLES are painted from, and
 * hit, by the next lf_ui_document_read_paint and hit tests. INVALID_ARGUMENT, the scale unchanged, for one that is not
 * finite or not above 0. Added in version 52, no member changes. */
uint32_t lf_ui_document_set_paint_scale(lf_ui_document *document, double scale);

/* Leaves the layout of the next batches to the first after them that does not (held 1, then 0): a change
 * made of several batches is laid out once, by the last one or, held back to 0, by an empty one. Until
 * then the new nodes have no box, and the boxes and the paint are not to be read. */
uint32_t lf_ui_document_hold_layout(lf_ui_document *document, uint32_t held);

/* Whether the batches that follow write their scene commands (wanted 1, as a new document does) or none (0): for a
 * host that reads the boxes and the paint. With none, lf_ui_document_apply takes no command buffer (NULL, 0) and
 * counts no command; the scene's revision, the boxes and the paint are what they are with them. */
uint32_t lf_ui_document_want_scene(lf_ui_document *document, uint32_t wanted);

/* Whether a box past the coordinates stops at their bound, as a browser's lengths stop at their longest (bounded 1), or
 * refuses its batch with LF_UI_GEOMETRY_LIMIT (0, as in a new document): a page of the web is laid out whatever its author
 * wrote. A box that is no number is refused either way. Added in version 52, no member changes. */
uint32_t lf_ui_document_bound_boxes(lf_ui_document *document, uint32_t bounded);

/*
 * Anchor positioning (CSS Anchor Positioning 1; document ABI 52, no member changes). A node's anchor record: the
 * names it is an anchor by and how its anchors place it, read by the layout where its containing block lays out
 * an absolute box: each rule an inset (from the containing block's padding box), a size (the anchor's border
 * box's) or an axis in which the box is centered on its anchor (anchor-center: its inset-modified containing block
 * with an auto inset 0, its margin box centered on the anchor's point then kept inside that block when it fits there,
 * else inside the containing block when it fits there, else at its start; unsafe not moved back, safe only off the
 * start), the anchor the last box by that name in tree order laid out in that containing block; with fallbacks,
 * the first of its rules and of their flips that keeps its margin box in its inset-modified containing block.
 * A box whose default anchor is found in a scroll container (or the window) has all its in-flow content as its
 * containing block, not its scrollport.
 * Little-endian entries, each a tag then its fields:
 *   1 names: a count (1..LF_UI_MAX_ANCHOR_NAMES), then each name (uint32, not 0);
 *   2 the default anchor (position-anchor): a name;
 *   3 a rule: its property (uint8: 0 left, 1 top, 2 right, 3 bottom, 4 width, 5 height, 6 anchor-center in x,
 *     7 in y), its anchor's name (0: the default anchor), along (double: an edge's or a center's fraction of the
 *     anchor's axis, 0 its left or top; a size's axis, 0 width, 1 height) and an offset (double, pixels); one rule
 *     per property;
 *   4 a fallback: its flips (uint8: LF_UI_ANCHOR_FLIP_BLOCK, LF_UI_ANCHOR_FLIP_INLINE);
 *   5 a fallback that is an @position-try rule: its flips, its default anchor's name (0: none), its justify-self and
 *     its align-self (uint8 each: 1 start, 2 end, 3 center, 4 stretch, 5 normal, 0 as the style has it), a count
 *     (uint8) of lengths, each its property (uint8: 0 left, 1 top, 2 right, 3 bottom, 4 width, 5 height, 6 to 9 the
 *     left, top, right and bottom margins, 10 and 11 the minimum width and height, 12 and 13 the maximum ones) then 0 for auto or 1, pixels and a percentage of the containing block
 *     (doubles), a count (uint8) of rules, each as in 3 without its tag, its area as in 6 without its tag (all 0:
 *     none), and a count (uint8) of formulas, each as in 8 without its tag: they stand in place of the node's;
 *   6 its position-area, the node's containing block once its default anchor is found: the columns, then the rows it spans
 *     (uint8 each: a mask of 1 left or top, 2 center, 4 right or bottom), the insets the page left auto (uint8: a bit by
 *     property, 0 to 3) whatever the style has, and its ways (uint8: bits 0 and 1, justify-self and align-self are
 *     normal, whatever the style has; bits 2 and 3, the rules of the insets in x and in y are the area's own, for a host
 *     that places the node itself, and are not read);
 *   7 how far the window is scrolled, for a node fixed in it: across, then down (doubles, finite, not both 0): it
 *     is moved that much left and up with its default anchor, unless that is fixed. (Of the scroll containers in the page, the document knows:
 *     lf_ui_document_set_scroll.)
 *   8 a formula, the value of a property that no rule says: its property (uint8, one of the lengths' of 5, none a rule gives),
 *     a count (uint8, 1..LF_UI_MAX_ANCHOR_TERMS) of terms in postfix order that leave one value, each a tag then its fields:
 *     0 a length, pixels and a percentage of the containing block (doubles); 1 an anchor's edge, 2 an anchor's size, its name and
 *     its along as in 3, then how many of the next terms are its fallback (uint8): one value, read when the anchor is not
 *     found; without one, the property has its initial value; 3 add; 4 subtract; 5 multiply by a number (double); 6 the
 *     smaller; 7 the greater.
 *   9 what shows the node (uint8, a mask, not 0): 1 it shows wherever its default anchor is (position-visibility without
 *     anchors-visible); 2 it does not where it overflows its inset-modified containing block (no-overflow); 4 the node is
 *     itself not visible (visibility), for the nodes anchored to it. Without this entry, the initial anchors-visible: a node
 *     an edge or the center of its default anchor places does not show while that anchor is not visible, is in a node that does
 *     not show, or is scrolled out of a scroll container inside the containing block (LF_UI_SCENE_UNSEEN).
 *  10 the order its options are tried in (uint8, position-try-order): 1, of those that fit the one its insets leave the widest
 *     room; 2, the tallest; the first of them, its own rules before its fallbacks, where two leave as much. Without this entry,
 *     the first option that fits.
 * Names, the default anchor, the area, the window's scroll, what shows the node and that order at most once; at most LF_UI_MAX_ANCHOR_RULES rules and LF_UI_MAX_ANCHOR_FALLBACKS
 * fallbacks. The record is read whole before anything is kept: one cut short, with an unknown tag or a value out
 * of range is LF_UI_MALFORMED_OPERATION, one past the bounds (or longer than LF_UI_MAX_ANCHOR_RECORD bytes)
 * LF_UI_INVALID_COUNT, and the node keeps the record it had; LF_UI_WRONG_DOCUMENT or LF_UI_STALE_ID for an
 * identifier that names no live node of the document. length 0 takes the record away; a removed node's goes
 * with it. The next lf_ui_document_apply, of no operation too, lays the document out again.
 */
#define LF_UI_MAX_ANCHOR_NAMES 8u
#define LF_UI_MAX_ANCHOR_RULES 8u
#define LF_UI_MAX_ANCHOR_FALLBACKS 16u
#define LF_UI_MAX_ANCHOR_TERMS 48u
#define LF_UI_MAX_ANCHOR_RECORD 8192u
#define LF_UI_ANCHOR_FLIP_BLOCK 1u
#define LF_UI_ANCHOR_FLIP_INLINE 2u
uint32_t lf_ui_document_set_anchors(lf_ui_document *document, lf_ui_node_id node, const uint8_t *record,
                                    uint32_t length);

/*
 * Accessibility tree (document ABI 7): what a host hands to the platform. It holds the root, every
 * node with a role, every node that takes focus and every text leaf (role TEXT when it has none);
 * generic containers are left out (their children attach to the nearest node that is in), and so
 * are DISPLAY_NONE and LF_UI_ACCESS_HIDDEN subtrees and the descendants of roles whose children are
 * presentational (button, check box, radio, switch, image, slider, progress bar, tab). Names: the
 * label, a text leaf's string, or, for roles named from content (button, check box, radio, switch,
 * link, heading, tab, menu item, list item, text), the names of the descendants in tree order; white
 * space collapsed into single spaces and trimmed. States: the LF_UI_ACCESS_* bits plus FOCUSABLE and
 * FOCUSED. Entries are in tree order, each naming its parent's entry. One call writes entries and
 * name bytes while the buffers have room and out_info always (except INVALID_ARGUMENT);
 * BUFFER_TOO_SMALL: the counts needed, contents unspecified. Nothing is allocated. Re-read it when
 * the document revision changes or the focus moves.
 */
#define LF_UI_ACCESS_FOCUSABLE (1u << 16)
#define LF_UI_ACCESS_FOCUSED (1u << 17)

typedef struct lf_ui_access_node {
    lf_ui_node_id node;     /* offset 0 */
    uint32_t parent;        /* offset 16: the parent's entry, UINT32_MAX for the root */
    uint32_t depth;         /* offset 20: 0 for the root */
    uint32_t role;          /* offset 24: LF_UI_ROLE_* */
    uint32_t states;        /* offset 28: LF_UI_ACCESS_* */
    uint32_t name_start;    /* offset 32: UTF-8 bytes in the names buffer */
    uint32_t name_length;   /* offset 36 */
    lf_ui_paint_rect bounds; /* offset 40: the border box, scene coordinates */
} lf_ui_access_node;        /* size 56 */

typedef struct lf_ui_access_info {
    uint64_t document_revision; /* offset 0 */
    uint32_t node_count;        /* offset 8: written, or required */
    uint32_t name_bytes;        /* offset 12: written, or required */
    uint32_t focused;           /* offset 16: the focused node's entry, or UINT32_MAX */
    uint32_t reserved;          /* offset 20 */
} lf_ui_access_info;            /* size 24 */

uint32_t lf_ui_document_read_accessibility(lf_ui_document *document, lf_ui_access_node *nodes,
                                           uint32_t node_capacity, uint8_t *names, uint32_t name_capacity,
                                           lf_ui_access_info *out_info);

/*
 * The whole tree (additive, no document ABI change: absent from older libraries, resolve it explicitly): what an
 * inspector shows. Unlike the accessibility tree nothing is left out: every live node in tree (pre)order, each
 * naming its parent's entry, DISPLAY_NONE and DISPLAY_CONTENTS nodes among them (lf_ui_document_read_styles says
 * what they are). A node gives its role, LF_UI_TREE_TEXT for a text leaf with its string, LF_UI_TREE_LABEL with its
 * label, both as the host sent them (not collapsed), appended to one UTF-8 buffer. One call writes entries and bytes
 * while the buffers have room and out_info always (except INVALID_ARGUMENT); BUFFER_TOO_SMALL: the counts needed,
 * contents unspecified. Nothing is allocated. Re-read it when the document revision changes.
 */
#define LF_UI_TREE_TEXT (1u << 0)  /* a text leaf: text_start and text_length name its string */
#define LF_UI_TREE_LABEL (1u << 1) /* label_start and label_length name its label */

typedef struct lf_ui_tree_node {
    lf_ui_node_id node;     /* offset 0 */
    uint32_t parent;        /* offset 16: the parent's entry, UINT32_MAX for the root */
    uint32_t depth;         /* offset 20: 0 for the root */
    uint32_t role;          /* offset 24: LF_UI_ROLE_* */
    uint32_t flags;         /* offset 28: LF_UI_TREE_*; other bits zero */
    uint32_t text_start;    /* offset 32: UTF-8 bytes in the text buffer (0, 0 for none) */
    uint32_t text_length;   /* offset 36 */
    uint32_t label_start;   /* offset 40 */
    uint32_t label_length;  /* offset 44 */
} lf_ui_tree_node;          /* size 48 */

typedef struct lf_ui_tree_info {
    uint64_t document_revision; /* offset 0 */
    uint32_t node_count;        /* offset 8: written, or required */
    uint32_t text_bytes;        /* offset 12: written, or required */
} lf_ui_tree_info;              /* size 16 */

uint32_t lf_ui_document_read_tree(lf_ui_document *document, lf_ui_tree_node *nodes, uint32_t node_capacity,
                                  uint8_t *text, uint32_t text_capacity, lf_ui_tree_info *out_info);

/* ---- SVG images (src/ffi/svg.rs): LilyFrame's SVG engine, native/lilyframe-svg ----
 * The engine FrogLight links directly, exported for hosts that link only this core (the C# host), so that every host
 * draws a picture with one code. Stateless; safe to call from several threads at once. SVG ABI version 1.
 * Statuses: LF_UI_OK, LF_UI_INVALID_ARGUMENT (null, misaligned or overlapping ranges), LF_UI_BUFFER_TOO_SMALL,
 * LF_UI_PANIC, 33 (the text is not UTF-8), and: */
#define LF_SVG_NOT_SVG 48u      /* not an SVG document the engine reads (no svg root element, malformed XML) */
#define LF_SVG_NO_SIZE 49u      /* an SVG document with neither width and height nor a view box */
#define LF_SVG_INVALID_SIZE 50u /* a side of 0 or over 8192 pixels; a negative, NaN or infinite viewport */

uint32_t lf_svg_abi_version(void);

/* The natural size in CSS pixels: width and height, or with only a view box its ratio fitted in 300x150 (CSS Images 3
 * section 5.2). Writes the outputs only on LF_UI_OK; LF_SVG_NO_SIZE for an SVG with neither (it still draws). */
uint32_t lf_svg_natural_size(const uint8_t *svg, size_t svg_length, double *out_width, double *out_height);

/* Draws the image at width x height pixels into out_rgba (at least width * height * 4 bytes): straight RGBA, top row
 * first, fully transparent pixels given their visible neighbours' colour two pixels deep (no dark fringe when a GPU
 * filters it). A document with no view box nor size takes its user units from viewport_width x viewport_height (the
 * CSS pixels of the box it fills; 0 for the pixels). out_rgba is written only on LF_UI_OK. */
uint32_t lf_svg_render(const uint8_t *svg, size_t svg_length, uint32_t width, uint32_t height, double viewport_width,
                       double viewport_height, uint8_t *out_rgba, size_t out_length);

#ifdef __cplusplus
}
#endif

#endif
