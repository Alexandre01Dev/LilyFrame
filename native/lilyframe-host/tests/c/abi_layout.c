/* lilyframe_host.h as a C compiler lays it out: the sizes and offsets the Rust side asserts (src/ffi.rs). Built and
 * run by tests/header.rs with the system C compiler (cc). */
#include <stddef.h>
#include "lilyframe_host.h"
_Static_assert(sizeof(lfh_draw_item) == 64, "item");
_Static_assert(offsetof(lfh_draw_item, matrix) == 60, "item.matrix");
_Static_assert(sizeof(lfh_frame_info) == 16, "info");
_Static_assert(offsetof(lfh_frame_info, filter_op_count) == 12, "info.ops");
_Static_assert(sizeof(lfh_matrix) == 24, "matrix");
_Static_assert(sizeof(lfh_filter) == 8, "filter");
_Static_assert(sizeof(lfh_filter_op) == 68, "op");
_Static_assert(offsetof(lfh_filter_op, sigma) == 52, "op.sigma");
_Static_assert(offsetof(lfh_filter_op, dx) == 56, "op.dx");
_Static_assert(offsetof(lfh_filter_op, rgba) == 64, "op.rgba");
/* ABI 3 */
_Static_assert(sizeof(lfh_image) == 12, "image");
_Static_assert(sizeof(lfh_pointer) == 24, "pointer");
_Static_assert(offsetof(lfh_host, context) == 8, "host.context");
_Static_assert(offsetof(lfh_host, texture_is_color) == 8 + 5 * sizeof(void *), "host.texture_is_color");
_Static_assert(offsetof(lfh_host, frame_pointer) == 8 + 7 * sizeof(void *), "host.frame_pointer");
_Static_assert(offsetof(lfh_host, glyph_variant) == 8 + 8 * sizeof(void *), "host.glyph_variant");
_Static_assert(offsetof(lfh_host, reserved) == 8 + 9 * sizeof(void *), "host.reserved");
_Static_assert(sizeof(lfh_glyph_variant) == 40, "glyph_variant");
_Static_assert(sizeof(lfh_memory_stats) == 72, "memory_stats");
_Static_assert(offsetof(lfh_memory_stats, budget) == 8, "memory_stats.budget");
_Static_assert(offsetof(lfh_memory_stats, pressure_events) == 64, "memory_stats.pressure_events");
_Static_assert(sizeof(lfh_host) == 8 + (9 + LFH_HOST_RESERVED) * sizeof(void *), "host");
_Static_assert(sizeof(lfh_engine) == 8 + 7 * sizeof(void *), "engine");
_Static_assert(offsetof(lfh_site_options, width) == 8 + 2 * sizeof(void *), "site.width");
_Static_assert(offsetof(lfh_site_options, capabilities_length) == 16 + 4 * sizeof(void *), "site.capabilities_length");
_Static_assert(sizeof(lfh_site_options) == 24 + 8 * sizeof(void *), "site");
_Static_assert(sizeof(lfh_info) == 24, "info");
_Static_assert(sizeof(lfh_app_info) == 40, "app_info");
_Static_assert(offsetof(lfh_app_info, controls_right) == 36, "app_info.controls_right");
_Static_assert(sizeof(lfh_title_region) == 20, "title_region");
_Static_assert(sizeof(lfh_window_state) == 40, "window_state");
_Static_assert(offsetof(lfh_window_state, screen) == 16, "window_state.screen");
_Static_assert(sizeof(lfh_frame) == 16 + 5 * sizeof(void *) + 48, "frame");
_Static_assert(offsetof(lfh_frame, items) == 16, "frame.items");
_Static_assert(offsetof(lfh_frame, wake) == 80, "frame.wake");
_Static_assert(offsetof(lfh_frame, picture) == 96, "frame.picture");
_Static_assert(sizeof(lfh_event) == 32, "event");
/* Part 4: the inspector of a document the host draws */
_Static_assert(sizeof(lfh_document_reader) == 8 + 6 * sizeof(void *), "document_reader");
_Static_assert(offsetof(lfh_document_reader, read_paint) == 8 + 5 * sizeof(void *), "document_reader.read_paint");
_Static_assert(sizeof(lfh_inspect_options) == 24 + 10 * sizeof(void *), "inspect_options");
_Static_assert(offsetof(lfh_inspect_options, host) == 16, "inspect_options.host");
_Static_assert(offsetof(lfh_inspect_options, window_width) == 16 + 5 * sizeof(void *), "inspect_options.window_width");
_Static_assert(offsetof(lfh_inspect_options, reader) == 24 + 5 * sizeof(void *), "inspect_options.reader");
_Static_assert(offsetof(lfh_inspect_overlay, frame_ms) == 32, "inspect_overlay.frame_ms");
_Static_assert(offsetof(lfh_inspect_overlay, items) == 40, "inspect_overlay.items");
_Static_assert(offsetof(lfh_inspect_overlay, item_count) == 40 + 3 * sizeof(void *), "inspect_overlay.item_count");
_Static_assert(offsetof(lfh_inspect_overlay, agents) == 56 + 3 * sizeof(void *), "inspect_overlay.agents");
_Static_assert(sizeof(void *) != 8 || sizeof(lfh_inspect_overlay) == 88, "inspect_overlay");
int main(void) { return LFH_ABI_VERSION == 3 ? 0 : 1; }
