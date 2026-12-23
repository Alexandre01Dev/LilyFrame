#include "lilyframe_ui.h"

#include <dlfcn.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

_Static_assert(sizeof(lf_ui_node) == 48 && _Alignof(lf_ui_node) == 8, "node size/alignment");
_Static_assert(offsetof(lf_ui_node, parent_index) == 0, "parent_index offset");
_Static_assert(offsetof(lf_ui_node, direction) == 4, "direction offset");
_Static_assert(offsetof(lf_ui_node, width) == 8, "node width offset");
_Static_assert(offsetof(lf_ui_node, height) == 16, "node height offset");
_Static_assert(offsetof(lf_ui_node, padding) == 24, "padding offset");
_Static_assert(offsetof(lf_ui_node, gap) == 32, "gap offset");
_Static_assert(offsetof(lf_ui_node, rgba) == 40, "node rgba offset");
_Static_assert(offsetof(lf_ui_node, reserved) == 44, "reserved offset");
_Static_assert(sizeof(lf_ui_rect) == 40 && _Alignof(lf_ui_rect) == 8, "rect size/alignment");
_Static_assert(offsetof(lf_ui_rect, x) == 0, "x offset");
_Static_assert(offsetof(lf_ui_rect, y) == 8, "y offset");
_Static_assert(offsetof(lf_ui_rect, width) == 16, "rect width offset");
_Static_assert(offsetof(lf_ui_rect, height) == 24, "rect height offset");
_Static_assert(offsetof(lf_ui_rect, rgba) == 32, "rect rgba offset");
_Static_assert(offsetof(lf_ui_rect, node_index) == 36, "node_index offset");
_Static_assert(sizeof(lf_ui_node_id) == 16 && _Alignof(lf_ui_node_id) == 8, "node id size/alignment");
_Static_assert(offsetof(lf_ui_node_id, slot) == 8 && offsetof(lf_ui_node_id, generation) == 12, "node id fields");
_Static_assert(sizeof(lf_ui_node_ref) == 24 && offsetof(lf_ui_node_ref, id) == 8, "node ref layout");
_Static_assert(sizeof(lf_ui_length) == 16 && offsetof(lf_ui_length, value) == 8, "length layout");
_Static_assert(sizeof(lf_ui_edge_lengths) == 64 && sizeof(lf_ui_edges) == 32, "edges layout");
_Static_assert(sizeof(lf_ui_style) == 976 && _Alignof(lf_ui_style) == 8, "style size/alignment");
_Static_assert(offsetof(lf_ui_style, radii_y) == 944 && sizeof(lf_ui_paint_command) == 120 && offsetof(lf_ui_paint_command, radii_y) == 104, "elliptical corners (document ABI 45)");
_Static_assert(offsetof(lf_ui_style, orphans) == 936 && offsetof(lf_ui_style, widows) == 938 && offsetof(lf_ui_style, baseline_flags) == 940 && LF_UI_BASELINE_IGNORES_OVERFLOW == 1u && LF_UI_BASELINE_EDGE_BORDER == 2u && LF_UI_BASELINE_EDGE_CONTENT == 4u && LF_UI_PAINT_FLAG_STACKING_CONTEXT == 2u, "orphans, widows, baselines and stacking contexts (document ABI 45)");
_Static_assert(offsetof(lf_ui_style, transform) == 824 && LF_UI_PAINT_PUSH_TRANSFORM == 7u && LF_UI_PAINT_POP_TRANSFORM == 8u, "transforms (document ABI 37)");
_Static_assert(LF_UI_PAINT_PLANE == 1u && LF_UI_PAINT_PLANE_INSIDE == 2u, "planes (document ABI 52)");
_Static_assert(offsetof(lf_ui_style, font_kerning) == 928 && offsetof(lf_ui_style, text_flags) == 932 && LF_UI_FONT_KERNING_NONE == 2u, "font-kerning (document ABI 39), text flags (41)");
_Static_assert(offsetof(lf_ui_style, text_indent) == 904 && offsetof(lf_ui_style, word_spacing) == 920, "text-indent and word-spacing (document ABI 38)");
_Static_assert(offsetof(lf_ui_style, contain) == 784 && offsetof(lf_ui_style, contain_intrinsic_width) == 792 && offsetof(lf_ui_style, contain_intrinsic_height) == 808 && LF_UI_CONTAIN_SIZE == 3u, "size containment (document ABI 29)");
_Static_assert(offsetof(lf_ui_style, line_clamp) == 788, "line clamp (document ABI 32)");
_Static_assert(LF_UI_WRAP_BALANCE == 3u, "balanced flex lines (document ABI 33)");
_Static_assert(LF_UI_WRAP_BALANCE_REVERSE == 4u, "balanced flex lines in reverse (document ABI 52)");
_Static_assert(LF_UI_CONTENT_REPLACED == 4u, "replaced elements (document ABI 35)");
_Static_assert(LF_UI_JUSTIFY_SELF_LAST_BASELINE == 7u, "justified baselines (document ABI 36)");
_Static_assert(LF_UI_DISPLAY_CONTENTS == 19u, "display: contents (document ABI 22)");
_Static_assert(LF_UI_LENGTH_MIN_CONTENT == 3u && LF_UI_LENGTH_STRETCH == 6u, "size keywords (document ABI 23)");
_Static_assert(LF_UI_ALIGN_NORMAL == 6u, "align normal (document ABI 24)");
_Static_assert(sizeof(lf_ui_box) == 264 && offsetof(lf_ui_box, drawn_x) == 232 && offsetof(lf_ui_box, drawn_height) == 256 && offsetof(lf_ui_box, x) == 24 && offsetof(lf_ui_box, margin) == 56 && offsetof(lf_ui_box, client_width) == 152 && offsetof(lf_ui_box, offset_parent) == 200 && offsetof(lf_ui_box, offset_y) == 224 && LF_UI_BOX_INLINE == 8u, "CSSOM boxes (document ABI 26), drawn (46)");
_Static_assert(LF_UI_ALIGN_LAST_BASELINE == 7u, "last baseline (document ABI 28)");
_Static_assert(LF_UI_POSITION_STICKY == 4u, "sticky position (document ABI 30)");
_Static_assert(offsetof(lf_ui_style, text_direction) == 636 && LF_UI_TEXT_DIRECTION_RTL == 1u, "direction (document ABI 27)");
_Static_assert(LF_UI_WRITING_MODE_VERTICAL_RL == 1u && LF_UI_WRITING_MODE_SIDEWAYS_LR == 4u, "writing modes (document ABI 25)");
_Static_assert(offsetof(lf_ui_style, float_side) == 776 && offsetof(lf_ui_style, clear) == 780 && LF_UI_FLOAT_RIGHT == 2u && LF_UI_CLEAR_BOTH == 3u, "floats (document ABI 21)");
_Static_assert(offsetof(lf_ui_style, margin_trim) == 768 && offsetof(lf_ui_style, writing_mode) == 772 && LF_UI_MARGIN_TRIM_BLOCK_START == 1u && LF_UI_MARGIN_TRIM_INLINE_END == 2u && LF_UI_MARGIN_TRIM_BLOCK_END == 4u && LF_UI_MARGIN_TRIM_INLINE_START == 8u, "margin-trim (document ABI 20)");
_Static_assert(offsetof(lf_ui_style, cursor) == 752 && offsetof(lf_ui_style, pointer) == 764 && sizeof(lf_ui_cursor) == 24 && offsetof(lf_ui_cursor, image) == 20 && LF_UI_CURSOR_ZOOM_OUT == 36u && LF_UI_USER_SELECT_CONTAIN == 4u && LF_UI_POINTER_NONE == 2u && LF_UI_SEMANTIC_ALL == 15u, "cursors (document ABI 17)");
_Static_assert(LF_UI_MAX_GRID_LINE == 10000000, "grid lines as far as Chromium's (document ABI 17)");
_Static_assert(offsetof(lf_ui_style, grid_template_columns_offset) == 640 && offsetof(lf_ui_style, grid_auto_rows_length) == 676 && offsetof(lf_ui_style, grid_auto_flow) == 680 && offsetof(lf_ui_style, grid_row_start) == 688 && offsetof(lf_ui_style, grid_column_end) == 736 && sizeof(lf_ui_grid_line) == 16 && offsetof(lf_ui_grid_line, name_offset) == 8 && LF_UI_DISPLAY_INLINE_GRID == 18u && LF_UI_GRID_FLOW_DENSE == 2u && LF_UI_GRID_LINE_SPAN == 2u && LF_UI_JUSTIFY_STRETCH == 6u, "grids (document ABI 16)");
_Static_assert(offsetof(lf_ui_style, table_layout) == 600 && offsetof(lf_ui_style, border_spacing_x) == 608 && offsetof(lf_ui_style, caption_side) == 624 && offsetof(lf_ui_style, row_span) == 632 && LF_UI_DISPLAY_TABLE_COLUMN_GROUP == 16u && LF_UI_BORDER_COLLAPSE == 1u, "tables (document ABI 15)");
_Static_assert(offsetof(lf_ui_style, scrollbar_width) == 560, "style scrollbars (document ABI 9)");
_Static_assert(offsetof(lf_ui_style, focus) == 536 && offsetof(lf_ui_style, label_length) == 556, "style semantics");
_Static_assert(sizeof(lf_ui_key_input) == 40 && offsetof(lf_ui_key_input, node) == 24, "key input layout");
_Static_assert(sizeof(lf_ui_key_event) == 48 && offsetof(lf_ui_key_event, target) == 24, "key event layout");
_Static_assert(sizeof(lf_ui_access_node) == 56 && offsetof(lf_ui_access_node, bounds) == 40, "access node layout");
_Static_assert(sizeof(lf_ui_access_info) == 24 && offsetof(lf_ui_access_info, focused) == 16, "access info layout");
_Static_assert(sizeof(lf_ui_tree_node) == 48 && offsetof(lf_ui_tree_node, label_length) == 44, "tree node layout");
_Static_assert(sizeof(lf_ui_tree_info) == 16 && offsetof(lf_ui_tree_info, text_bytes) == 12, "tree info layout");
_Static_assert(LF_UI_POSITION_STATIC == 2u && LF_UI_DOCUMENT_ABI_VERSION == 52u && LF_UI_LENGTH_CALC == 7u && offsetof(lf_ui_style, text_flags) == 932 && LF_UI_TEXT_FLAGS_WORD_BREAK_BREAK_WORD == 12u && LF_UI_TEXT_FLAGS_UNICODE_BIDI_PLAINTEXT == 80u, "static position (document ABI 8), calc() lengths and text flags (41), math (42)");
_Static_assert(offsetof(lf_ui_style, paint_flags) == 684 && LF_UI_PAINT_FLAG_OUTLINE == 1u && LF_UI_PAINT_OUTLINE == 9u, "outlines (document ABI 43)");
_Static_assert(LF_UI_POSITION_FIXED == 3u, "fixed position (document ABI 19)");
_Static_assert(sizeof(lf_ui_scroll) == 64 && offsetof(lf_ui_scroll, x) == 16 && offsetof(lf_ui_scroll, max_y) == 40 && offsetof(lf_ui_scroll, min_x) == 48 && offsetof(lf_ui_scroll, min_y) == 56, "scroll states (document ABI 18, 52)");
_Static_assert(LF_UI_DISPLAY_INLINE == 4u && LF_UI_DISPLAY_INLINE_BLOCK == 5u && LF_UI_DISPLAY_INLINE_FLEX == 6u && LF_UI_CONTENT_BREAK == 3u, "inline formatting (document ABI 13)");
_Static_assert(offsetof(lf_ui_style, vertical_align) == 588 && offsetof(lf_ui_style, vertical_align_value) == 592 && LF_UI_VERTICAL_ALIGN_MIDDLE == 5u && LF_UI_VERTICAL_ALIGN_PERCENT == 9u, "vertical-align (document ABI 14)");
_Static_assert(LF_UI_WHITE_SPACE_PRE == 2u && LF_UI_WHITE_SPACE_PRE_WRAP == 3u && LF_UI_WHITE_SPACE_PRE_LINE == 4u && LF_UI_WHITE_SPACE_BREAK_SPACES == 5u, "white-space (document ABI 14)");
_Static_assert(offsetof(lf_ui_style, z_index_kind) == 580 && offsetof(lf_ui_style, z_index) == 584 && LF_UI_Z_INDEX_INTEGER == 1u, "paint order (document ABI 12)");
_Static_assert(offsetof(lf_ui_style, white_space) == 568 && offsetof(lf_ui_style, text_align) == 572 && offsetof(lf_ui_style, line_height_unit) == 576 && LF_UI_WHITE_SPACE_NOWRAP == 1u && LF_UI_TEXT_ALIGN_JUSTIFY == 3u && LF_UI_LINE_HEIGHT_LENGTH == 2u, "text (document ABI 11)");
_Static_assert(LF_UI_TEXT_ALIGN_LAST_SHIFT == 8u && LF_UI_TEXT_ALIGN_LAST_AUTO == 0u && LF_UI_TEXT_ALIGN_LAST_START == 1u && LF_UI_TEXT_ALIGN_LAST_END == 2u && LF_UI_TEXT_ALIGN_LAST_CENTER == 3u && LF_UI_TEXT_ALIGN_LAST_JUSTIFY == 4u, "text-align-last in text_align");
_Static_assert(LF_UI_OVERFLOW_Y_SHIFT == 8u && LF_UI_TABLE_TRACK_COLLAPSED == 0x100u, "overflow-y and collapsed tracks (lot 48)");
_Static_assert(LF_UI_LENGTH_MIN == 8u && LF_UI_LENGTH_MAX == 9u && LF_UI_LENGTH_CLAMP == 10u, "min(), max() and clamp() lengths (document ABI 51)");
_Static_assert(LF_UI_MULTICOL_AVOID_BREAK_BEFORE == 128u && LF_UI_MULTICOL_AVOID_BREAK_AFTER == 256u, "avoid breaks (document ABI 50)");
_Static_assert(LF_UI_ALIGN_SAFE == 0x100u && LF_UI_JUSTIFY_BASELINE == 7u && LF_UI_JUSTIFY_LAST_BASELINE == 8u && LF_UI_ALIGN_CONTENT_BASELINE == 7u && LF_UI_ALIGN_CONTENT_LAST_BASELINE == 8u && LF_UI_FLEX_LINE_COUNT_SHIFT == 16u, "safe, content baselines, flex-line-count (lot 48)");
_Static_assert(LF_UI_INITIAL_LETTER_SIZE_SHIFT == 8u && LF_UI_INITIAL_LETTER_SINK_SHIFT == 24u, "initial-letter in float_side (lot 48)");
_Static_assert(LF_UI_CONTAIN_FIRST_LINE == 0x40u && LF_UI_CONTAIN_SPACED == 0x80u, "the first line's nodes and the markers (document ABI 52)");
_Static_assert(LF_UI_CONTAIN_COMPRESSIBLE == 0x100u && (LF_UI_CONTAIN_COMPRESSIBLE & LF_UI_CONTAIN_SIZE) == 0u, "a compressible form control (document ABI 49)");
_Static_assert(offsetof(lf_ui_style, justify_items) == 444 && LF_UI_JUSTIFY_SELF_CENTER == 5u && LF_UI_JUSTIFY_SELF_SAFE == 0x100u && LF_UI_DISPLAY_FLOW_ROOT == 3u, "block alignment (document ABI 10)");
_Static_assert(offsetof(lf_ui_style, border_rgba) == 456 && offsetof(lf_ui_style, radii) == 464, "style paint");
_Static_assert(offsetof(lf_ui_style, font) == 496 && offsetof(lf_ui_style, justify_self) == 508, "style text");
_Static_assert(offsetof(lf_ui_style, font_size) == 512 && offsetof(lf_ui_style, letter_spacing) == 528, "style text style");
_Static_assert(sizeof(lf_ui_corners) == 32, "corners layout");
_Static_assert(LF_UI_FONT_IN_USE == 37u, "font in use (document ABI 34)");
_Static_assert(sizeof(lf_ui_paint_command) == 120 && _Alignof(lf_ui_paint_command) == 8, "paint command size/alignment (120 since document ABI 45)");
_Static_assert(offsetof(lf_ui_paint_command, rect) == 24 && offsetof(lf_ui_paint_command, radii) == 40, "paint command boxes");
_Static_assert(offsetof(lf_ui_paint_command, border) == 56 && offsetof(lf_ui_paint_command, content) == 72, "paint command border/content");
_Static_assert(offsetof(lf_ui_paint_command, font) == 80 && offsetof(lf_ui_paint_command, glyph_count) == 88, "paint command text");
_Static_assert(offsetof(lf_ui_paint_command, baseline) == 96 && offsetof(lf_ui_paint_command, flags) == 100, "paint command tail");
_Static_assert(sizeof(lf_ui_paint_glyph) == 8 && offsetof(lf_ui_paint_glyph, x) == 4, "paint glyph layout");
_Static_assert(sizeof(lf_ui_paint_info) == 32 && offsetof(lf_ui_paint_info, clip_depth) == 24, "paint info layout");
_Static_assert(offsetof(lf_ui_style, rgba) == 44 && offsetof(lf_ui_style, grow) == 48, "style scalars");
_Static_assert(offsetof(lf_ui_style, basis) == 72 && offsetof(lf_ui_style, column_gap) == 200, "style lengths");
_Static_assert(offsetof(lf_ui_style, padding) == 216 && offsetof(lf_ui_style, inset) == 344, "style edges");
_Static_assert(offsetof(lf_ui_style, border) == 408, "style border offset");
_Static_assert(offsetof(lf_ui_style, content_kind) == 440 && offsetof(lf_ui_style, content) == 448, "style content");
_Static_assert(sizeof(lf_ui_measure_axis) == 16 && offsetof(lf_ui_measure_axis, size) == 8, "measure axis layout");
_Static_assert(sizeof(lf_ui_measure_request) == 56 && offsetof(lf_ui_measure_request, width) == 24, "measure request layout");
_Static_assert(offsetof(lf_ui_measure_request, content) == 16 && offsetof(lf_ui_measure_request, height) == 40, "measure request tail");
_Static_assert(sizeof(lf_ui_size) == 16, "size layout");
_Static_assert(sizeof(lf_ui_op) == 1184 && _Alignof(lf_ui_op) == 8, "op size/alignment");
_Static_assert(offsetof(lf_ui_op, shape_offset) == 1168 && LF_UI_EXTRA_SHAPE == 4u && offsetof(lf_ui_op, depth_offset) == 1176 && offsetof(lf_ui_op, depth_length) == 1180 && LF_UI_EXTRA_DEPTH == 8u, "op strings (document ABI 52)");
_Static_assert(offsetof(lf_ui_op, multicol) == 1128 && sizeof(lf_ui_multicol) == 40 && offsetof(lf_ui_multicol, column_height) == 32 && LF_UI_MULTICOL_WRAP_WRAP == 64u && offsetof(lf_ui_multicol, column_width) == 8 && offsetof(lf_ui_multicol, rule_style) == 28 && LF_UI_EXTRA_MULTICOL == 2u && LF_UI_PAINT_COLUMN_RULE == 10u && LF_UI_RULE_OUTSET == 9u && LF_UI_MULTICOL_BREAK_AFTER == 16u, "columns (document ABI 44)");
_Static_assert(offsetof(lf_ui_op, extras) == 1060 && offsetof(lf_ui_op, math) == 1064 && sizeof(lf_ui_math) == 64, "op math (document ABI 42; 45 moved it)");
_Static_assert(offsetof(lf_ui_op, semantics) == 1056, "op semantics");
_Static_assert(offsetof(lf_ui_op, target) == 8 && offsetof(lf_ui_op, parent) == 32, "op refs");
_Static_assert(offsetof(lf_ui_op, before) == 56 && offsetof(lf_ui_op, style) == 80, "op before/style");
_Static_assert(sizeof(lf_ui_scene_command) == 88 && offsetof(lf_ui_scene_command, x) == 56, "command layout");
_Static_assert(offsetof(lf_ui_scene_command, last) == 24 && offsetof(lf_ui_scene_command, after) == 40, "command ids");
_Static_assert(sizeof(lf_ui_scene_item) == 56 && offsetof(lf_ui_scene_item, rgba) == 48, "scene item layout");
_Static_assert(sizeof(lf_ui_batch_result) == 48 && offsetof(lf_ui_batch_result, inserted_count) == 32, "result layout");
_Static_assert(offsetof(lf_ui_batch_result, placed_count) == 44, "result placed offset");
_Static_assert(sizeof(lf_ui_scene_info) == 24 && offsetof(lf_ui_scene_info, item_count) == 16, "info layout");
_Static_assert(sizeof(lf_ui_pointer_input) == 32 && offsetof(lf_ui_pointer_input, x) == 16, "input layout");
_Static_assert(sizeof(lf_ui_pointer_event) == 80 && offsetof(lf_ui_pointer_event, target) == 16, "event layout");
_Static_assert(offsetof(lf_ui_pointer_event, path_start) == 72 && offsetof(lf_ui_pointer_event, path_length) == 76, "event path");
_Static_assert(offsetof(lf_ui_pointer_event, local_x) == 48 && offsetof(lf_ui_pointer_event, flags) == 64, "event tail");
_Static_assert(sizeof(lf_ui_point) == 16 && sizeof(lf_ui_pointer_result) == 24, "point/result layout");
_Static_assert(offsetof(lf_ui_pointer_result, path_count) == 16, "pointer result path count");
_Static_assert(offsetof(lf_ui_pointer_result, count) == 8, "pointer result count offset");
_Static_assert(sizeof(lf_ui_font_metrics) == 56 && offsetof(lf_ui_font_metrics, missing_advance) == 32 && offsetof(lf_ui_font_metrics, x_height) == 40, "font metrics layout (text ABI 4)");
_Static_assert(sizeof(lf_ui_glyph_advance) == 16 && offsetof(lf_ui_glyph_advance, advance) == 8, "glyph advance layout");
_Static_assert(sizeof(lf_ui_kern_pair) == 16 && offsetof(lf_ui_kern_pair, right) == 4 && offsetof(lf_ui_kern_pair, adjustment) == 8 && LF_UI_TEXT_ABI_VERSION == 4u, "kerning pair layout (since text ABI 3)");
_Static_assert(LF_UI_TEXT_FLAGS_TEXT_ORIENTATION_SIDEWAYS == 0x20000u && LF_UI_TEXT_FLAGS_TEXT_COMBINE_UPRIGHT_ALL == 0x40000u, "text-orientation, text-combine-upright (lot 48)");
_Static_assert(LF_UI_OVERFLOW_GUTTER_STABLE == 0x1000u && LF_UI_OVERFLOW_CLIP_MARGIN_SHIFT == 16u && LF_UI_BORDER_HIDDEN_LEFT == 0x8000u, "gutter, clip margin, hidden borders (lot 48)");
_Static_assert(sizeof(lf_ui_text_style) == 24 && offsetof(lf_ui_text_style, letter_spacing) == 16, "text style layout");

static int same_rect(lf_ui_rect a, lf_ui_rect b)
{
    return a.x == b.x && a.y == b.y && a.width == b.width && a.height == b.height
        && a.rgba == b.rgba && a.node_index == b.node_index;
}

static int check_batch(void *module)
{
    // POSIX dlsym loads the exact library path supplied by the script. Clang/GCC __typeof__ derives
    // pointer types from the real C header rather than duplicating the function declarations here.
    __typeof__(&lf_ui_abi_version) abi_version =
        (__typeof__(&lf_ui_abi_version))dlsym(module, "lf_ui_abi_version");
    __typeof__(&lf_ui_layout_batch) layout_batch =
        (__typeof__(&lf_ui_layout_batch))dlsym(module, "lf_ui_layout_batch");
    if (abi_version == NULL || layout_batch == NULL || abi_version() != LF_UI_ABI_VERSION) {
        fputs("C11 smoke: missing export or incompatible ABI version\n", stderr);
        return 1;
    }

    const lf_ui_node nodes[] = {
        { .parent_index = LF_UI_ROOT, .direction = LF_UI_ROW, .width = 40, .height = 30,
          .padding = 2, .gap = 3, .rgba = 0x11223344u },
        { .parent_index = 0, .direction = LF_UI_COLUMN, .width = 8, .height = 10,
          .rgba = 0x55667788u },
        { .parent_index = 0, .direction = LF_UI_ROW, .width = 4, .height = 6,
          .rgba = 0x99aabbccu },
    };
    const lf_ui_rect sentinel = { -1, -2, -3, -4, 0xdeadbeefu, UINT32_MAX };
    lf_ui_rect rects[] = { sentinel, sentinel, sentinel, sentinel };
    uint32_t count = 0;
    if (layout_batch(nodes, 3, rects, 2, &count) != LF_UI_BUFFER_TOO_SMALL || count != 3
        || !same_rect(rects[0], sentinel) || !same_rect(rects[1], sentinel)
        || !same_rect(rects[2], sentinel) || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: insufficient capacity did not preserve the output or report the required count\n", stderr);
        return 1;
    }
    if (layout_batch(nodes, 3, rects, 4, &count) != LF_UI_OK || count != 3
        || !same_rect(rects[0], (lf_ui_rect){ 0, 0, 40, 30, 0x11223344u, 0 })
        || !same_rect(rects[1], (lf_ui_rect){ 2, 2, 8, 10, 0x55667788u, 1 })
        || !same_rect(rects[2], (lf_ui_rect){ 13, 2, 4, 6, 0x99aabbccu, 2 })
        || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: unexpected rectangle, count or unused tail\n", stderr);
        return 1;
    }
    return 0;
}

static int check_context(void *module)
{
    __typeof__(&lf_ui_context_create) create =
        (__typeof__(&lf_ui_context_create))dlsym(module, "lf_ui_context_create");
    __typeof__(&lf_ui_context_layout_batch) layout =
        (__typeof__(&lf_ui_context_layout_batch))dlsym(module, "lf_ui_context_layout_batch");
    __typeof__(&lf_ui_context_destroy) destroy =
        (__typeof__(&lf_ui_context_destroy))dlsym(module, "lf_ui_context_destroy");
    if (create == NULL || layout == NULL || destroy == NULL) {
        fputs("C11 smoke: missing context export\n", stderr);
        return 1;
    }

    lf_ui_context *context = NULL;
    if (create(LF_UI_MAX_NODES + 1u, &context) != LF_UI_INVALID_COUNT || context != NULL
        || create(1, &context) != LF_UI_OK || context == NULL) {
        fputs("C11 smoke: context creation failed\n", stderr);
        return 1;
    }

    lf_ui_node nodes[] = {
        { .parent_index = LF_UI_ROOT, .direction = LF_UI_ROW, .width = 40, .height = 30,
          .padding = 2, .gap = 3, .rgba = 0x11223344u },
        { .parent_index = 0, .direction = LF_UI_COLUMN, .width = 8, .height = 10,
          .rgba = 0x55667788u },
        { .parent_index = 0, .direction = LF_UI_ROW, .width = 4, .height = 6,
          .rgba = 0x99aabbccu },
    };
    const lf_ui_rect sentinel = { -1, -2, -3, -4, 0xdeadbeefu, UINT32_MAX };
    lf_ui_rect rects[] = { sentinel, sentinel, sentinel, sentinel };
    uint32_t count = 0;
    int result = 1;
    if (layout(context, nodes, 3, rects, 2, &count) != LF_UI_BUFFER_TOO_SMALL || count != 3
        || !same_rect(rects[0], sentinel) || !same_rect(rects[1], sentinel)
        || !same_rect(rects[2], sentinel) || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: context capacity error modified output or count\n", stderr);
        goto done;
    }
    nodes[2].parent_index = 2;
    if (layout(context, nodes, 3, rects, 4, &count) != LF_UI_INVALID_TREE || count != 0
        || !same_rect(rects[0], sentinel) || !same_rect(rects[1], sentinel)
        || !same_rect(rects[2], sentinel) || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: context validation error modified output or count\n", stderr);
        goto done;
    }
    nodes[2].parent_index = 0;
    if (layout(context, nodes, 3, rects, 4, &count) != LF_UI_OK || count != 3
        || !same_rect(rects[0], (lf_ui_rect){ 0, 0, 40, 30, 0x11223344u, 0 })
        || !same_rect(rects[1], (lf_ui_rect){ 2, 2, 8, 10, 0x55667788u, 1 })
        || !same_rect(rects[2], (lf_ui_rect){ 13, 2, 4, 6, 0x99aabbccu, 2 })
        || !same_rect(rects[3], sentinel)) {
        fputs("C11 smoke: context failed after errors or modified the unused tail\n", stderr);
        goto done;
    }
    result = 0;
done:
    destroy(context);
    return result;
}

static lf_ui_length points(double value)
{
    lf_ui_length length = { .unit = LF_UI_LENGTH_POINTS, .value = value };
    return length;
}

/* A box of exactly width by height (border box, no shrink, no stretch) with zero margins. */
static lf_ui_op insert_op(lf_ui_node_ref parent, double width, double height, uint32_t rgba)
{
    lf_ui_op op = { .kind = LF_UI_OP_INSERT, .fields = LF_UI_FIELD_ALL, .semantics = LF_UI_SEMANTIC_ALL,
        .parent = parent };
    op.style.align_items = LF_UI_ALIGN_FLEX_START;
    op.style.box_sizing = LF_UI_BOX_SIZING_BORDER_BOX;
    op.style.rgba = rgba;
    op.style.width = points(width);
    op.style.height = points(height);
    op.style.row_gap = points(0);
    op.style.column_gap = points(0);
    op.style.padding.left = op.style.padding.top = op.style.padding.right = op.style.padding.bottom = points(0);
    op.style.margin.left = op.style.margin.top = op.style.margin.right = op.style.margin.bottom = points(0);
    return op;
}

static int same_id(lf_ui_node_id a, lf_ui_node_id b)
{
    return a.document == b.document && a.slot == b.slot && a.generation == b.generation;
}

/* A one-line text 6 points wide (whatever its key) and 12 tall; counts its calls in *context. */
static uint32_t smoke_measure(void *context, const lf_ui_measure_request *requests, uint32_t count,
                              lf_ui_size *sizes)
{
    for (uint32_t index = 0; index < count; index++) {
        const lf_ui_measure_axis width = requests[index].width;
        sizes[index].width = width.mode == LF_UI_MEASURE_EXACTLY ? width.size : 6.0;
        sizes[index].height = 12.0;
        *(uint32_t *)context += 1u;
    }
    return count;
}

/* A rule entry of an anchor record at `at`: tag 3, `property`, the default anchor (name 0), along 0.5, offset 0. */
static size_t anchor_rule(uint8_t *at, uint8_t property)
{
    const double along = 0.5, offset = 0.0;
    at[0] = 3;
    at[1] = property;
    memset(at + 2, 0, 4);
    memcpy(at + 6, &along, sizeof along);
    memcpy(at + 14, &offset, sizeof offset);
    return 22;
}

static int check_document(void *module)
{
    __typeof__(&lf_ui_document_abi_version) version =
        (__typeof__(&lf_ui_document_abi_version))dlsym(module, "lf_ui_document_abi_version");
    __typeof__(&lf_ui_document_create) create =
        (__typeof__(&lf_ui_document_create))dlsym(module, "lf_ui_document_create");
    __typeof__(&lf_ui_document_apply) apply =
        (__typeof__(&lf_ui_document_apply))dlsym(module, "lf_ui_document_apply");
    __typeof__(&lf_ui_document_read_scene) read_scene =
        (__typeof__(&lf_ui_document_read_scene))dlsym(module, "lf_ui_document_read_scene");
    __typeof__(&lf_ui_document_destroy) destroy =
        (__typeof__(&lf_ui_document_destroy))dlsym(module, "lf_ui_document_destroy");
    if (version == NULL || create == NULL || apply == NULL || read_scene == NULL || destroy == NULL
        || version() != LF_UI_DOCUMENT_ABI_VERSION) {
        fputs("C11 smoke: missing document export or incompatible document ABI version\n", stderr);
        return 1;
    }
    lf_ui_document *document = NULL;
    if (create(LF_UI_DOCUMENT_ABI_VERSION + 1u, 0, &document) != LF_UI_ABI_MISMATCH || document != NULL
        || create(1u, 0, &document) != LF_UI_ABI_MISMATCH || document != NULL
        || create(2u, 0, &document) != LF_UI_ABI_MISMATCH || document != NULL
        || create(LF_UI_DOCUMENT_ABI_VERSION, LF_UI_DOCUMENT_MAX_NODES + 1u, &document) != LF_UI_INVALID_COUNT
        || document != NULL
        || create(LF_UI_DOCUMENT_ABI_VERSION, 4, &document) != LF_UI_OK || document == NULL) {
        fputs("C11 smoke: document creation did not check the ABI version\n", stderr);
        return 1;
    }

    const lf_ui_node_ref none = { 0 };
    const lf_ui_node_ref first_insert = { .kind = LF_UI_REF_INSERTED, .operation = 0 };
    lf_ui_op ops[] = {
        insert_op(none, 40, 30, 0x11223344u),
        insert_op(first_insert, 8, 10, 0x55667788u),
        insert_op(first_insert, 4, 6, 0x99aabbccu),
    };
    lf_ui_node_id ids[3];
    lf_ui_scene_command commands[6];
    lf_ui_scene_item items[3];
    lf_ui_batch_result result;
    lf_ui_scene_info info;
    int status = 1;
    if (apply(document, 0, ops, 3, NULL, 0, ids, 3, commands, 5, NULL, NULL, &result) != LF_UI_BUFFER_TOO_SMALL
        || result.inserted_count != 3 || result.command_count != 6 || result.document_revision != 0) {
        fputs("C11 smoke: a too-small command buffer committed or misreported sizes\n", stderr);
        goto done;
    }
    if (apply(document, 0, ops, 3, NULL, 0, ids, 3, commands, 6, NULL, NULL, &result) != LF_UI_OK
        || result.document_revision != 1 || result.command_count != 6
        || commands[0].kind != LF_UI_SCENE_INSERT || commands[3].kind != LF_UI_SCENE_UPDATE
        || !same_id(commands[2].after, ids[1]) || commands[5].x != 8 || commands[5].y != 0) {
        fputs("C11 smoke: unexpected batch result or commands\n", stderr);
        goto done;
    }
    if (read_scene(document, items, 3, &info) != LF_UI_OK || info.item_count != 3
        || !same_id(items[2].id, ids[2]) || items[2].x != 8 || items[1].rgba != 0x55667788u) {
        fputs("C11 smoke: unexpected committed scene\n", stderr);
        goto done;
    }
    lf_ui_op patch = { .kind = LF_UI_OP_PATCH, .fields = LF_UI_FIELD_RGBA, .style = { .rgba = 0xffffffffu },
                       .target = { .kind = LF_UI_REF_EXISTING, .id = ids[2] } };
    if (apply(document, 0, &patch, 1, NULL, 0, NULL, 0, commands, 6, NULL, NULL, &result) != LF_UI_STALE_REVISION
        || apply(document, 1, &patch, 1, NULL, 0, NULL, 0, commands, 6, NULL, NULL, &result) != LF_UI_OK
        || result.command_count != 1 || commands[0].kind != LF_UI_SCENE_UPDATE
        || !same_id(commands[0].node, ids[2]) || commands[0].rgba != 0xffffffffu) {
        fputs("C11 smoke: patch did not produce exactly one update\n", stderr);
        goto done;
    }
    patch.kind = 99u;
    if (apply(document, 2, &patch, 1, NULL, 0, NULL, 0, commands, 6, NULL, NULL, &result) != LF_UI_MALFORMED_OPERATION
        || result.error_operation != 0 || result.document_revision != 2) {
        fputs("C11 smoke: malformed operation was not rejected\n", stderr);
        goto done;
    }
    __typeof__(&lf_ui_document_pointer_events) pointer_events =
        (__typeof__(&lf_ui_document_pointer_events))dlsym(module, "lf_ui_document_pointer_events");
    __typeof__(&lf_ui_document_hit_test) hit_test =
        (__typeof__(&lf_ui_document_hit_test))dlsym(module, "lf_ui_document_hit_test");
    if (pointer_events == NULL || hit_test == NULL) {
        fputs("C11 smoke: missing pointer export\n", stderr);
        goto done;
    }
    /* Root 40x30 holds ids[1] at (0,0) 8x10 and ids[2] at (8,0) 4x6. */
    const lf_ui_pointer_input inputs[] = {
        { .kind = LF_UI_POINTER_MOVE, .pointer = 7, .x = 9, .y = 1 },
        { .kind = LF_UI_POINTER_DOWN, .pointer = 7, .button = 0, .x = 9, .y = 1 },
    };
    lf_ui_pointer_event events[8];
    lf_ui_node_id paths[8];
    lf_ui_pointer_result pointer_result;
    /* Enter root, Enter ids[2], Move, Press root, Press ids[2], Down; Move and Down bubble to the root. */
    if (pointer_events(document, inputs, 2, events, 8, paths, 8, &pointer_result) != LF_UI_OK
        || pointer_result.count != 6 || pointer_result.path_count != 4 || events[0].kind != LF_UI_EVENT_ENTER
        || !same_id(events[1].target, ids[2]) || events[2].kind != LF_UI_EVENT_MOVE
        || events[3].kind != LF_UI_EVENT_PRESS || events[5].kind != LF_UI_EVENT_DOWN
        || events[5].buttons != 1u || events[5].local_x != 1 || events[5].path_length != 2
        || !same_id(paths[events[5].path_start], ids[2])
        || !same_id(paths[events[5].path_start + 1u], ids[0])) {
        fputs("C11 smoke: unexpected pointer events\n", stderr);
        goto done;
    }
    const lf_ui_point points[] = { { 1, 1 }, { 50, 1 } };
    lf_ui_node_id hits[2];
    if (hit_test(document, points, 2, hits, 2, &pointer_result) != LF_UI_OK || pointer_result.count != 2
        || !same_id(hits[0], ids[1]) || hits[1].document != 0) {
        fputs("C11 smoke: unexpected hit test\n", stderr);
        goto done;
    }
    /* A measured leaf: refused without a callback, then sized by one (after the two boxes, 6x12). */
    lf_ui_op text = insert_op(none, 0, 0, 0x01020304u);
    text.parent.kind = LF_UI_REF_EXISTING;
    text.parent.id = ids[0];
    text.style.width.unit = text.style.height.unit = LF_UI_LENGTH_AUTO;
    text.style.width.value = text.style.height.value = 0;
    text.style.content_kind = LF_UI_CONTENT_MEASURED;
    text.style.content = 42u;
    uint32_t calls = 0;
    lf_ui_node_id text_id;
    if (apply(document, 2, &text, 1, NULL, 0, &text_id, 1, commands, 6, NULL, NULL, &result)
            != LF_UI_MEASUREMENT_FAILED
        || apply(document, 2, &text, 1, NULL, 0, &text_id, 1, commands, 6, smoke_measure, &calls, &result)
            != LF_UI_OK
        || calls == 0 || result.command_count != 2 || commands[1].kind != LF_UI_SCENE_UPDATE
        || commands[1].x != 12 || commands[1].width != 6 || commands[1].height != 12) {
        fputs("C11 smoke: the measured leaf was not sized by the callback\n", stderr);
        goto done;
    }
    /* Text measurement: a font of 6-point letters and 3-point spaces, "ab cd" on one line. */
    __typeof__(&lf_ui_text_abi_version) text_version =
        (__typeof__(&lf_ui_text_abi_version))dlsym(module, "lf_ui_text_abi_version");
    __typeof__(&lf_ui_text_font_create) font_create =
        (__typeof__(&lf_ui_text_font_create))dlsym(module, "lf_ui_text_font_create");
    __typeof__(&lf_ui_text_measure) text_measure =
        (__typeof__(&lf_ui_text_measure))dlsym(module, "lf_ui_text_measure");
    __typeof__(&lf_ui_text_font_destroy) font_destroy =
        (__typeof__(&lf_ui_text_font_destroy))dlsym(module, "lf_ui_text_font_destroy");
    if (text_version == NULL || font_create == NULL || text_measure == NULL || font_destroy == NULL
        || text_version() != LF_UI_TEXT_ABI_VERSION) {
        fputs("C11 smoke: missing text export or incompatible text ABI version\n", stderr);
        goto done;
    }
    const lf_ui_font_metrics metrics = { .pixel_size = 12, .ascent = 9, .descent = -3, .line_gap = 1 };
    const lf_ui_glyph_advance glyphs[] = {
        { .codepoint = ' ', .advance = 3 }, { .codepoint = 'a', .advance = 6 }, { .codepoint = 'b', .advance = 6 },
        { .codepoint = 'c', .advance = 6 }, { .codepoint = 'd', .advance = 6 },
    };
    lf_ui_text_font *font = NULL;
    const lf_ui_text_style text_style = { .font_size = 12 };
    const lf_ui_measure_request max_content = { .width = { .mode = LF_UI_MEASURE_UNDEFINED } };
    lf_ui_size size = { 0 };
    if (font_create(LF_UI_TEXT_ABI_VERSION, &metrics, glyphs, 5, &font) != LF_UI_OK || font == NULL) {
        fputs("C11 smoke: could not create a font\n", stderr);
        goto done;
    }
    const uint32_t measured = text_measure(font, (const uint8_t *)"ab cd", 5, &text_style, &max_content, &size);
    /* The document shares the font, then sets and paints "ab cd" in a text leaf: one line, 4 glyphs. */
    __typeof__(&lf_ui_document_add_font) add_font =
        (__typeof__(&lf_ui_document_add_font))dlsym(module, "lf_ui_document_add_font");
    __typeof__(&lf_ui_document_read_paint) read_paint =
        (__typeof__(&lf_ui_document_read_paint))dlsym(module, "lf_ui_document_read_paint");
    uint32_t font_number = 0;
    const uint32_t added = add_font != NULL ? add_font(document, font, &font_number) : LF_UI_INVALID_ARGUMENT;
    font_destroy(font);
    if (measured != LF_UI_OK || size.width != 27 || size.height != 13) {
        fputs("C11 smoke: unexpected text measurement\n", stderr);
        goto done;
    }
    if (added != LF_UI_OK || font_number != 1 || read_paint == NULL) {
        fputs("C11 smoke: could not add a font to the document\n", stderr);
        goto done;
    }
    lf_ui_op leaf = text;
    leaf.style.content_kind = LF_UI_CONTENT_TEXT;
    leaf.style.content = 0;
    leaf.style.font = font_number;
    leaf.style.text_offset = 2;
    leaf.style.text_length = 5;
    leaf.style.font_size = 12;
    leaf.style.text_rgba = 0x000000ffu;
    const char batch_text[] = "  ab cd";
    lf_ui_paint_command paint[16];
    lf_ui_paint_glyph placed[8];
    lf_ui_paint_info paint_info = { 0 };
    if (apply(document, result.document_revision, &leaf, 1, (const uint8_t *)batch_text, 7, &text_id, 1,
              commands, 6, NULL, NULL, &result) != LF_UI_OK
        || read_paint(document, paint, 0, placed, 0, &paint_info) != LF_UI_BUFFER_TOO_SMALL
        || read_paint(document, paint, 16, placed, 8, &paint_info) != LF_UI_OK || paint_info.glyph_count != 4
        || paint[paint_info.command_count - 1u].kind != LF_UI_PAINT_TEXT
        || paint[paint_info.command_count - 1u].glyph_count != 4 || paint[paint_info.command_count - 1u].rect.width != 27
        || placed[3].codepoint != 'd' || placed[3].x != paint[paint_info.command_count - 1u].rect.x + 21) {
        fputs("C11 smoke: unexpected display list for a text leaf\n", stderr);
        goto done;
    }
    /* Anchor records (document ABI 52): read whole or refused, the node keeping its own; an empty batch lays the
     * document out after one changed. Eight rules, each property once (anchor-center's 6 and 7 included), are read;
     * a ninth, or a property past 7, refuses the record. */
    __typeof__(&lf_ui_document_set_anchors) set_anchors =
        (__typeof__(&lf_ui_document_set_anchors))dlsym(module, "lf_ui_document_set_anchors");
    const uint8_t named[] = { 1, 1, 7, 0, 0, 0 };
    uint8_t crowded[2 + 4 * (LF_UI_MAX_ANCHOR_NAMES + 1)] = { 1, LF_UI_MAX_ANCHOR_NAMES + 1 };
    for (uint32_t index = 0; index <= LF_UI_MAX_ANCHOR_NAMES; index++) {
        crowded[2 + 4 * index] = (uint8_t)(index + 1);
    }
    uint8_t ruled[22 * (LF_UI_MAX_ANCHOR_RULES + 1u)];
    size_t ruled_length = 0;
    for (uint32_t property = 0; property <= LF_UI_MAX_ANCHOR_RULES; property++) {
        ruled_length += anchor_rule(ruled + ruled_length, (uint8_t)(property % LF_UI_MAX_ANCHOR_RULES));
    }
    uint8_t unknown[22];
    anchor_rule(unknown, 8);
    /* A try (an @position-try rule): its flips, default anchor and alignment, one length (left: 3px), no rule, no area and no formula; cut
     * anywhere it refuses the record; at most LF_UI_MAX_ANCHOR_FALLBACKS of them. */
    uint8_t tried[33 * (LF_UI_MAX_ANCHOR_FALLBACKS + 1u)];
    memset(tried, 0, sizeof tried);
    for (uint32_t index = 0; index <= LF_UI_MAX_ANCHOR_FALLBACKS; index++) {
        const double left = 3.0;
        tried[33 * index] = 5;
        tried[33 * index + 8] = 1;
        tried[33 * index + 10] = 1;
        memcpy(tried + 33 * index + 11, &left, sizeof left);
    }
    /* A position-area: right of the anchor and below it, every inset automatic, both alignments normal; one of no column. */
    const uint8_t area[5] = {6, 4, 4, 15, 15};
    const uint8_t no_area[5] = {6, 0, 4, 15, 15};
    /* The window scrolled by 120 down, for a fixed box; not scrolled at all, which is no entry. */
    uint8_t scrolled[17] = {7};
    const uint8_t unscrolled[17] = {7};
    const double down = 120.0;
    memcpy(scrolled + 9, &down, sizeof down);
    /* A formula: left: calc(anchor(left) * 2), of the anchor named 7; one that leaves no value. */
    uint8_t formula[26] = {8, 0, 2, 1, 7};
    const double twice = 2.0;
    formula[16] = 0;
    formula[17] = 5;
    memcpy(formula + 18, &twice, sizeof twice);
    const uint8_t no_value[4] = {8, 0, 1, 3};
    int cut_tries_refused = set_anchors != NULL;
    for (uint32_t length = 1; cut_tries_refused && length < 33; length++) {
        /* In a buffer of its length, so that a read past it is one past the allocation. */
        uint8_t *cut = malloc(length);
        if (cut == NULL) {
            goto done;
        }
        memcpy(cut, tried, length);
        cut_tries_refused = set_anchors(document, text_id, cut, length) == LF_UI_MALFORMED_OPERATION;
        free(cut);
    }
    lf_ui_node_id stale = text_id;
    stale.generation += 1;
    const uint64_t revision = result.document_revision;
    if (set_anchors == NULL || set_anchors(document, text_id, named, 5) != LF_UI_MALFORMED_OPERATION
        || set_anchors(document, text_id, crowded, sizeof crowded) != LF_UI_INVALID_COUNT
        || set_anchors(document, text_id, ruled, 22u * LF_UI_MAX_ANCHOR_RULES) != LF_UI_OK
        || set_anchors(document, text_id, ruled, (uint32_t)ruled_length) != LF_UI_INVALID_COUNT
        || set_anchors(document, text_id, unknown, sizeof unknown) != LF_UI_MALFORMED_OPERATION
        || !cut_tries_refused
        || set_anchors(document, text_id, area, sizeof area) != LF_UI_OK
        || set_anchors(document, text_id, area, sizeof area - 1u) != LF_UI_MALFORMED_OPERATION
        || set_anchors(document, text_id, no_area, sizeof no_area) != LF_UI_MALFORMED_OPERATION
        || set_anchors(document, text_id, formula, sizeof formula) != LF_UI_OK
        || set_anchors(document, text_id, formula, sizeof formula - 1u) != LF_UI_MALFORMED_OPERATION
        || set_anchors(document, text_id, no_value, sizeof no_value) != LF_UI_MALFORMED_OPERATION
        || set_anchors(document, text_id, scrolled, sizeof scrolled) != LF_UI_OK
        || set_anchors(document, text_id, scrolled, sizeof scrolled - 1u) != LF_UI_MALFORMED_OPERATION
        || set_anchors(document, text_id, unscrolled, sizeof unscrolled) != LF_UI_MALFORMED_OPERATION
        || set_anchors(document, text_id, tried, 33u * LF_UI_MAX_ANCHOR_FALLBACKS) != LF_UI_OK
        || set_anchors(document, text_id, tried, sizeof tried) != LF_UI_INVALID_COUNT
        || set_anchors(document, text_id, named, LF_UI_MAX_ANCHOR_RECORD + 1u) != LF_UI_INVALID_COUNT
        || set_anchors(document, stale, named, 6) != LF_UI_STALE_ID
        || set_anchors(document, text_id, named, 6) != LF_UI_OK
        || apply(document, revision, NULL, 0, NULL, 0, NULL, 0, commands, 6, smoke_measure, &calls, &result) != LF_UI_OK
        || result.document_revision != revision + 1u || set_anchors(document, text_id, NULL, 0) != LF_UI_OK) {
        fputs("C11 smoke: anchor records were not checked whole\n", stderr);
        goto done;
    }
    /* The containing block an inline box is: two boxes 10 wide, 2 of padding on each side, and an absolute box. */
    __typeof__(&lf_ui_document_inline_containing_block) inline_block =
        (__typeof__(&lf_ui_document_inline_containing_block))dlsym(module, "lf_ui_document_inline_containing_block");
    lf_ui_op line[5] = { insert_op(none, 100, 100, 1u), insert_op(none, 0, 0, 2u), insert_op(none, 10, 10, 3u),
        insert_op(none, 10, 10, 3u), insert_op(none, 1, 1, 4u) };
    lf_ui_node_id line_ids[5];
    line[0].style.display = LF_UI_DISPLAY_BLOCK;
    line[0].parent = text.parent;
    line[1].style.display = LF_UI_DISPLAY_INLINE;
    line[1].style.width.unit = line[1].style.height.unit = LF_UI_LENGTH_AUTO;
    line[1].style.padding.left.value = line[1].style.padding.right.value = 2;
    line[2].style.display = line[3].style.display = LF_UI_DISPLAY_INLINE_BLOCK;
    line[4].style.position = LF_UI_POSITION_ABSOLUTE;
    for (uint32_t index = 1; index < 5; index++) {
        line[index].parent.kind = LF_UI_REF_INSERTED;
        line[index].parent.operation = index == 1 ? 0 : 1;
    }
    lf_ui_scene_command line_commands[32];
    double block[4] = { -7, -7, -7, -7 };
    if (inline_block == NULL
        || apply(document, result.document_revision, line, 5, NULL, 0, line_ids, 5, line_commands, 32, smoke_measure,
                 &calls, &result) != LF_UI_OK
        || inline_block(document, line_ids[1], NULL) != LF_UI_INVALID_ARGUMENT
        || inline_block(document, line_ids[0], block) != LF_UI_INVALID_REFERENCE
        || inline_block(document, stale, block) != LF_UI_STALE_ID || block[2] != -7
        || inline_block(document, line_ids[1], block) != LF_UI_OK || block[2] != 24) {
        fputs("C11 smoke: unexpected containing block of an inline box\n", stderr);
        goto done;
    }
    status = 0;
done:
    destroy(document);
    return status;
}

int main(int argc, char **argv)
{
    if (argc != 2 || argv[1][0] != '/') {
        fputs("C11 smoke: supply the absolute path of the compiled host library\n", stderr);
        return 2;
    }
    void *module = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (module == NULL) {
        fprintf(stderr, "C11 smoke: could not load %s: %s\n", argv[1], dlerror());
        return 1;
    }
    int result = check_batch(module);
    if (result == 0) {
        result = check_context(module);
    }
    if (result == 0) {
        result = check_document(module);
    }
    if (dlclose(module) != 0) {
        fputs("C11 smoke: dlclose failed\n", stderr);
        return 1;
    }
    if (result == 0) {
        printf("C11 ABI smoke passed against %s\n", argv[1]);
    }
    return result;
}
