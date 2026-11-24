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
_Static_assert(offsetof(lfh_host, texture_is_color) == 5 * sizeof(void *), "host.texture_is_color");
int main(void) { return LFH_ABI_VERSION == 2 ? 0 : 1; }
