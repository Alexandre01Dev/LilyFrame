# Text measurement in the Rust UI core

Document ABI 3 lets a host size measured leaves through a callback
([rust-ui-retained-abi.md](rust-ui-retained-abi.md#document-abi-3-measured-leaves-and-the-measure-callback-n1)). This
step gives hosts the measurer itself, so that the rules that turn a string into a content box live in the core and are
the same on every host: `lilyframe_ui::text` and its C ABI, over glyph metrics the host supplies.
A block container that mixes text runs with other inline-level boxes sets them in shared line boxes with the same
rules ([rust-ui-inline.md](rust-ui-inline.md), document ABI 13).

## Who owns what

- **The host owns fonts and their rasterizer.** FrogEngine loads fonts with FreeType in its native engine and exposes,
  per font and pixel size, integer glyph advances (`Font.GetGlyphInfo(c).Advance`), and ascent, descent and line gap
  (`Font.GetMetrics()`). It does no shaping: no kerning, no ligatures, no HarfBuzz (the plan rules HarfBuzz out).
- **The core owns the rules.** Line breaking, white space, min- and max-content, letter spacing and line height are
  decided once, in Rust, and are not reimplemented per host.

LilyFrame does not reference FrogEngine (AGENTS.md). The FrogEngine side is a short adapter that reads its font into
the description below; it lives in FrogEngine and is the next step (see the end).

## The rules

`white-space: normal` or `nowrap`, and `overflow-wrap: normal`, in short:

- runs of spaces, tabs, line feeds, carriage returns and form feeds collapse into one space, and a space at the start
  or end of a line takes no room;
- lines break at those spaces, at zero-width spaces, and inside a word after a hyphen or a slash that does not start
  it, before a letter (UAX #14's HY and SY: `well-known`, `and/or`, a URL's path, as Chromium breaks them); no
  hyphenation, no other break inside a word (a word wider than the line overflows it, and counts in a scroll
  container's scrollable overflow); `nowrap` never breaks;
- lines fill greedily, word after word, while they fit;
- a character's advance is the font's advance scaled from the font's pixel size to the style's font size, plus the
  letter spacing after every character (spaces included, as browsers add it; negative spacing narrows, and a word or
  a line narrower than nothing takes no room), and the word spacing (document ABI 38) after each space and no-break
  space, kept or collapsed; a character the font has no glyph for counts the font's `missing_advance`;
- a line is `normal` (the font's `ascent − descent + line_gap`, scaled), `line_height × font_size` tall, or a length
  (document ABI 11; the text ABI's `lf_ui_text_style` still reads a line height of 0 as `normal`);
- the glyphs sit in their line with the leading (line height minus content area) split as Chromium's LayoutNG splits
  it: the half above floored to a whole pixel, the rest below (an 18 px line of 17 px text has its content area at
  its top, not 0.5 px down);
- `text-align` (start, end, center, justify; document ABI 11) places each line in the width it is set in: justified
  lines but the last fill it at their collapsed spaces; a line wider than the width is at the start. Alignment is
  paint: it never changes a measurement.

`white-space: pre`, `pre-wrap`, `pre-line` and `break-spaces` (document ABI 14, CSS Text 3), for `<pre>`, text
areas and one-line fields:

| value | spaces and tabs | newlines | lines wrap | kept spaces at a line's end |
|---|---|---|---|---|
| `normal` | collapse | collapse (a space) | yes | — |
| `nowrap` | collapse | collapse | no | — |
| `pre` | kept | forced breaks | no | take room |
| `pre-wrap` | kept | forced breaks | yes, after spaces | hang (no room) |
| `pre-line` | collapse | forced breaks | yes | — |
| `break-spaces` | kept | forced breaks | yes | take room |

- A kept space takes a space's advance, a tab goes to the next tab stop, half a space on at least (`tab-size`): the stops
  are counted in the spaces of the block's own font, with its letter and word spacing. Kept spaces before a
  paragraph's first word indent it, and a line that wraps starts at its next word, the spaces before it hanging on
  the line before.
- Newlines (`\n`, `\r\n`, `\r`) split the text into paragraphs, each with lines of its own. A newline at the very end
  starts no line (`"a\n"` is one line, `"a\n\n"` two); an empty text is one empty line, as a text field or a text
  area shows one; in `pre-line`, collapsed white space after the last newline makes no line either. A justified
  paragraph's last line is not justified.
- An empty line is a line: `set` ends it (one `TEXT` command, no glyph), at the line's height. Kept spaces have no
  glyph, so a host that maps glyphs to characters does so per line, skipping white space.
- In a block container's lines (`rust-ui-inline.md`), a run keeps its spaces and newlines the same way: kept spaces
  never collapse and indent a line at the run's start or after a forced break; a newline is a forced break; an empty
  line holds the run (an empty word: the run's height, and a `TEXT` command for it).

Requests follow L5's measurer contract: `Undefined` (max-content) is one line; `MinContent` is the widest word, with
the lines that width needs; `Exactly` and `AtMost` wrap at their size, and `AtMost` reports the widest line. The height
axis is ignored: text takes the height its lines need. A text with no word is 0 × 0.

For one line at the font's own size without letter spacing, the width is the sum of the advances: exactly what
FrogEngine's `font_measure_text` returns (with `missing_advance` 0, since it skips a glyph it lacks). The height is a
deliberate difference: FrogEngine's `MeasureText` reports the tallest glyph bitmap, which is not a line box; layout
needs line boxes, so the core uses the font's line metrics, as CSS does.

Not yet: shaping beyond kerning pairs (ligatures, contextual kerning, complex scripts), bidirectional text, UAX #14 line breaking beyond spaces
(CJK, hyphens, `overflow-wrap: anywhere`), tabs past a line's start with `break-spaces`, `break-spaces` spaces at a soft wrap (they are
dropped there, as in `pre-wrap`, rather than taking room and wrapping), right-to-left start and end, `text-align-last`, several fonts or styles inside one leaf
(inline runs, `rust-ui-inline.md`).

## Kerning (text ABI 2)

A font may carry kerning pairs: (left codepoint, right codepoint, the advance adjustment after left when right
follows it), at the font's pixel size like its advances, strictly increasing by left then right. The host reads them
from the font file (its `kern` table, or GPOS pair adjustments, formats 1 and 2, expanded to codepoints through the
`cmap`) and converts font units as `units × pixel_size ÷ units_per_em`. Text set in the font adds a pair's adjustment,
scaled to the font size like the advances, between two characters of a word, across a collapsed space (the pairs
with U+0020: `a A` is `a`, its pair with the space, the space, the space's pair with `A`, then `A`), across kept
spaces likewise, and across a break after a hyphen or a slash (the two halves still touch). In an inline run, a text's
last character also kerns with the next text's first when nothing comes between them but inline box edges that take
no room and the next is set in the same font, size, letter and word spacing at the same place (Edge 158 shapes such
texts as one run: `P<span>A</span>` kerns P and A, the pair in P's advance, so the span starts that much sooner;
padding, a margin, a border, another font or spacing, or a `vertical-align` keeps them apart). `font-kerning: none`
(document ABI 39) sets a text without its font's pairs. A collapsible space at a text's end kerns with the
character before it (Edge 158 sets "A " before an inline-flex so), and with the next text's first character when that
text goes on right after it in the same font, size, spacing and place. Measuring, setting and inline runs all apply them, so a word's width and its glyphs'
positions agree. Lookups stop at a 128-bit mask of the ASCII characters that start a pair,
else binary-search the pairs; a font without pairs sets text exactly as before.

## C ABI (text ABI 2)

Additive exports with their own version (`lf_ui_text_abi_version`), so document ABI 3 is unchanged:

| Export | Role |
|---|---|
| `lf_ui_text_font_create(abi_version, metrics, glyphs, count, &font)` | A font from `lf_ui_font_metrics` (pixel size, ascent, descent, line gap, missing advance) and `lf_ui_glyph_advance` records (codepoint, reserved, advance) in strictly increasing codepoint order. |
| `lf_ui_text_font_create_kerned(abi_version, metrics, glyphs, count, pairs, pair_count, &font)` | The same with `lf_ui_kern_pair` records (left, right, adjustment; text ABI 2), at most `LF_UI_MAX_KERN_PAIRS` (2^22). |
| `lf_ui_text_measure(font, utf8, length, style, request, &size)` | The content box of the text for an `lf_ui_measure_request` (the document's, as the callback receives it: node and content are ignored), with an `lf_ui_text_style` (font size, line height, letter spacing). |
| `lf_ui_text_font_destroy(font)` | Exactly once, after the last use, before unloading. |

A font is immutable, so measuring with one font from several threads at once is safe. Validation fails closed and
writes nothing on error: another text ABI version is `LF_UI_ABI_MISMATCH` (text ABI 1 since kerning); a metric out of range, a glyph out of range
(a surrogate, beyond U+10FFFF, a negative or non-finite advance), glyphs out of order, a nonzero reserved word, kerning
pairs out of order, with an invalid codepoint or a non-finite adjustment are `LF_UI_INVALID_FONT` (32); text that is not UTF-8 is `LF_UI_INVALID_TEXT` (33); a style out of range is
`LF_UI_INVALID_TEXT_STYLE` (34); an unknown mode, a size on `Undefined` or `MinContent`, a reserved word, NaN or a
negative size is `LF_UI_MALFORMED_REQUEST` (35). Over 0x110000 glyphs or 16 MiB of text is `LF_UI_INVALID_COUNT`.

C#: `RustTextEngine` (loads the module, checks both versions, owns every font it creates and destroys them before
releasing the module), `RustTextFont`, `UiFontMetrics`, `UiGlyphAdvance`, `UiKernPair` (`CreateFont(metrics, glyphs, kerning, out font)`), `UiTextStyle`, `UiTextStatus`, and
`RustTextMeasurer`, an `IUiMeasurer` whose content keys name a text, a font and a style. Texts are encoded to UTF-8
once, strictly (a lone surrogate throws instead of becoming U+FFFD); measuring allocates nothing.

## Tests

- Rust (`text/tests.rs`): FrogEngine's one-line width (the sum of advances, a missing glyph skipped); collapsing and
  line-end spaces; greedy wrapping and an overflowing word; min-content; scaling, letter spacing and line heights;
  every invalid font, style and request; 300 seeded texts measured at every width from min- to max-content (lines
  never exceed the width unless a word does, never increase as the width grows, `Exactly` and `AtMost` agree on the
  lines); zero allocations; a document of paragraphs laid out with this measurer, every commit checked against the
  stateless engine by the commit verifier, through four resizes.
- Rust FFI (`ffi/text/tests.rs`): version refusal, strict fonts, text, styles and requests, nothing written on error,
  an output overlapping an input; a host that measures its document from the measure callback through
  `lf_ui_text_measure`, with zero native allocations over 400 resize batches and 1,000 direct measures.
- C# (`RustTextTests`): structure layouts; FrogEngine's one-line width; 200 seeded sentences measured in every mode at
  31 widths, equal to an independent C# implementation of the rules written with `string.Split`; a document of real
  text through `RustTextMeasurer`, box for box equal to `LayoutEngine` on the same tree (whose `ITextMeasurer` calls
  the same measure) through resizes and an edit, and a missing key rolled back and rethrown; invalid input; disposal;
  zero managed allocations.
- The C header compiles with MSVC (`/std:c11 /W4 /WX`) with the 48 static asserts of `c_abi_smoke.c`, which also
  measures a string through `dlsym` (it runs on macOS and Linux only).

## Next: the FrogEngine adapter

In FrogEngine, for a loaded `Core.Graphics.Fonts.Font` (FreeType, at its pixel size):

```csharp
FontMetrics m = font.GetMetrics();
UiFontMetrics metrics = new(font.FontSize, m.Ascent, m.Descent, m.LineGap, MissingAdvance: 0);
UiGlyphAdvance[] glyphs = codepoints // the characters the UI uses, in increasing order
    .Select(c => font.GetGlyphInfo(c) is { } glyph ? new UiGlyphAdvance(c, glyph.Advance) : (UiGlyphAdvance?)null)
    .OfType<UiGlyphAdvance>()
    .ToArray();
engine.CreateFont(metrics, glyphs, out RustTextFont? rustFont);
```

`GetGlyphInfo` needs the font loaded in a window's GL context, so this runs in the host, once per font and size; the
glyph table covers the characters the UI can show (the printable ASCII FrogEngine caches, plus what the content uses).
Then a `RustTextMeasurer` maps the document's content keys to the texts, and FrogEngine's `TextRenderer` draws the
lines the measurer laid out. Drawing text at the measured positions (line boxes in the display list) is part of the
renderer step (L6).
