/* The core's style record as the hosts' compilers write it (compiler-rs ui_gen.rs, the C# UiStyle): the members of
 * document ABIs 41, 43 and 45 where lilyframe_ui.h puts them, with the values the compilers send. Compiled by
 * tests/abi41_43.rs with the system's C compiler (skipped without one). */
#include <stddef.h>
#include <stdint.h>
#include "lilyframe_ui.h"

_Static_assert(LF_UI_DOCUMENT_ABI_VERSION == 52u, "document ABI 52");
_Static_assert(sizeof(lf_ui_style) == 976, "lf_ui_style");
_Static_assert(sizeof(lf_ui_length) == 16, "lf_ui_length");
_Static_assert(offsetof(lf_ui_length, reserved) == 4 && offsetof(lf_ui_length, value) == 8, "calc: percent bits, then px");
_Static_assert(offsetof(lf_ui_style, width) == 88 && offsetof(lf_ui_style, basis) == 72, "sizes");
_Static_assert(offsetof(lf_ui_style, row_gap) == 184 && offsetof(lf_ui_style, column_gap) == 200, "gaps");
_Static_assert(offsetof(lf_ui_style, padding) == 216 && offsetof(lf_ui_style, margin) == 280 && offsetof(lf_ui_style, inset) == 344, "edges");
_Static_assert(offsetof(lf_ui_style, paint_flags) == 684, "paint_flags (ABI 43)");
_Static_assert(offsetof(lf_ui_style, transform) == 824, "transform");
_Static_assert(offsetof(lf_ui_style, text_indent) == 904, "text_indent");
_Static_assert(offsetof(lf_ui_style, font_kerning) == 928, "font_kerning");
_Static_assert(offsetof(lf_ui_style, text_flags) == 932, "text_flags (ABI 41)");
_Static_assert(offsetof(lf_ui_style, orphans) == 936 && offsetof(lf_ui_style, widows) == 938, "orphans, widows (ABI 45)");
_Static_assert(offsetof(lf_ui_style, baseline_flags) == 940, "baseline_flags (ABI 45)");
_Static_assert(offsetof(lf_ui_style, radii_y) == 944, "radii_y (ABI 45)");
_Static_assert(LF_UI_PAINT_FLAG_STACKING_CONTEXT == 2u, "stacking context (ABI 45)");
_Static_assert(LF_UI_BASELINE_IGNORES_OVERFLOW == 1u && LF_UI_BASELINE_EDGE_MARGIN == 0u && LF_UI_BASELINE_EDGE_BORDER == 2u
    && LF_UI_BASELINE_EDGE_CONTENT == 4u, "baselines (ABI 45)");
_Static_assert(LF_UI_LENGTH_CALC == 7u, "calc unit");
_Static_assert(LF_UI_LENGTH_MIN == 8u && LF_UI_LENGTH_MAX == 9u && LF_UI_LENGTH_CLAMP == 10u, "min, max and clamp units (ABI 51)");
_Static_assert(LF_UI_PAINT_FLAG_OUTLINE == 1u && LF_UI_PAINT_OUTLINE == 9u, "outline");
_Static_assert(LF_UI_TEXT_FLAGS_OVERFLOW_WRAP_BREAK_WORD == 1u && LF_UI_TEXT_FLAGS_OVERFLOW_WRAP_ANYWHERE == 2u, "overflow-wrap");
_Static_assert(LF_UI_TEXT_FLAGS_WORD_BREAK_BREAK_ALL == 4u && LF_UI_TEXT_FLAGS_WORD_BREAK_KEEP_ALL == 8u
    && LF_UI_TEXT_FLAGS_WORD_BREAK_BREAK_WORD == 12u, "word-break");
_Static_assert(LF_UI_TEXT_FLAGS_UNICODE_BIDI_EMBED == 16u && LF_UI_TEXT_FLAGS_UNICODE_BIDI_ISOLATE == 32u
    && LF_UI_TEXT_FLAGS_UNICODE_BIDI_BIDI_OVERRIDE == 48u && LF_UI_TEXT_FLAGS_UNICODE_BIDI_ISOLATE_OVERRIDE == 64u
    && LF_UI_TEXT_FLAGS_UNICODE_BIDI_PLAINTEXT == 80u, "unicode-bidi");

int main(void) { return 0; }
