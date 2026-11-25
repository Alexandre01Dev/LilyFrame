# The display list (document ABI 4)

The renderer-facing output of the Rust UI core (plan §2.3): what a host draws for a committed document, written by one
call into caller buffers, in painter order. The renderer recomputes nothing: rectangles are absolute, text is broken
into lines and every glyph placed. FrogEngine's `desktop-managed` host draws it; a later FrogLight host will too.

## What moved into the document

Document ABI 4 adds to each node's style, beside its flexbox layout style:

- **paint**, which never affects layout: the background (`rgba`, as before), a border color (`border_rgba`, every
  side; the widths are the layout's `border`), corner radii of the border box (`radii`, circular, in points) and a
  text color (`text_rgba`);
- **text leaves** (`LF_UI_CONTENT_TEXT`): a string the document holds, set in one of its fonts with a font size, a
  line height (0 for `normal`) and a letter spacing. The document measures them itself with the text ABI's rules
  ([rust-ui-text.md](rust-ui-text.md)), without the measure callback, which stays for host content (images, a host's
  own text).

Fonts come from the text ABI: `lf_ui_document_add_font(document, font, &number)` shares an `lf_ui_text_font` with the
document (an `Arc` inside: the host may destroy its handle afterwards, the document keeps the font until it is
destroyed itself) and gives it a number from 1, which styles name. At most 1,024 fonts per document.

Strings travel in one UTF-8 buffer per batch: `lf_ui_document_apply` gains `text, text_length` after the operations,
and a text style names its string by `text_offset` and `text_length` in it. The document copies the string into the
node's slot. Each slot keeps its string's storage across changes, staged and committed like the styles, so a string
no longer than the slot's longest one changes without allocating, and a rolled-back batch restores the old string.
Patching the content with the same string changes nothing (no revision, no measurement); a new string gives the style
a new serial, so the leaf is measured again.

`lf_ui_style` grows from 456 to 536 bytes and `lf_ui_op` from 536 to 616; document ABIs 1, 2 and 3 are refused.
Document ABI 5 (input, [rust-ui-input.md](rust-ui-input.md)) keeps every structure of this page unchanged, and makes
hit-testing follow the display list (its clips, rounded corners and hidden subtrees).

```c
    /* lf_ui_style, after content (offset 448): */
    uint32_t border_rgba;       /* offset 456 */
    uint32_t text_rgba;         /* offset 460 */
    lf_ui_corners radii;        /* offset 464: top_left, top_right, bottom_right, bottom_left (double) */
    uint32_t font;              /* offset 496: TEXT: a document font, from 1 */
    uint32_t text_offset;       /* offset 500: TEXT: the string's first byte in the batch's text */
    uint32_t text_length;       /* offset 504 */
    uint32_t text_reserved;     /* offset 508: zero, whatever the mask */
    double font_size;           /* offset 512: TEXT, > 0 */
    double line_height;         /* offset 520: TEXT, 0 (normal) or a multiple of font_size */
    double letter_spacing;      /* offset 528: TEXT, >= 0 */
} lf_ui_style;                  /* size 536 */
```

Field mask bits 29, 30 and 31 are `BORDER_RGBA`, `RADII` and `TEXT_RGBA`; `CONTENT` (28) carries the content kind, the
key and the text fields together; `LF_UI_FIELD_ALL` is now `0xFFFFFFFF`. Strict decoding as before: unmasked fields
and the reserved words are zero, text fields are zero unless the kind is `TEXT`, a `TEXT` content has no key.
Validation of the final tree: radii finite and in `0..LF_UI_MAX_COORDINATE`; a text leaf has no children, no host key,
a held font (`LF_UI_INVALID_FONT` 32, naming the node) and a text style in range (`LF_UI_INVALID_STYLE`); a range
outside the batch's text or inside a character is `LF_UI_INVALID_TEXT` (33, naming the operation), and so is a batch
text that is not UTF-8. Statuses 32 and 33 are shared with the text ABI.

## The display list

```c
uint32_t lf_ui_document_read_paint(lf_ui_document *document,
                                   lf_ui_paint_command *commands, uint32_t command_capacity,
                                   lf_ui_paint_glyph *glyphs, uint32_t glyph_capacity,
                                   lf_ui_paint_info *out_info);
```

Commands and glyphs are written while the buffers have room; `out_info` always says how many there are, so
`LF_UI_BUFFER_TOO_SMALL` tells the capacities to retry with (the buffers' contents are then unspecified). Nothing is
allocated. Geometry is `float`: what a GPU renderer takes.

```c
typedef struct lf_ui_paint_command {
    uint32_t kind;              /* offset 0: LF_UI_PAINT_* */
    uint32_t rgba;              /* offset 4: FILL, BORDER, TEXT: straight 0xRRGGBBAA */
    lf_ui_node_id node;         /* offset 8: the node that painted it */
    lf_ui_paint_rect rect;      /* offset 24: x, y, width, height (float) */
    lf_ui_paint_corners radii;  /* offset 40: top_left, top_right, bottom_right, bottom_left (float) */
    lf_ui_paint_edges border;   /* offset 56: left, top, right, bottom (float) */
    uint64_t content;           /* offset 72: CONTENT: the host's key */
    uint32_t font;              /* offset 80: TEXT: a document font */
    uint32_t first_glyph;       /* offset 84: TEXT */
    uint32_t glyph_count;       /* offset 88: TEXT */
    float font_size;            /* offset 92: TEXT */
    float baseline;             /* offset 96: TEXT: absolute y */
    uint32_t reserved;          /* offset 100: zero */
} lf_ui_paint_command;          /* size 104 */

typedef struct lf_ui_paint_glyph {
    uint32_t codepoint;         /* offset 0 */
    float x;                    /* offset 4: absolute x of its origin; y is its line's baseline */
} lf_ui_paint_glyph;            /* size 8 */

typedef struct lf_ui_paint_info {
    uint64_t document_revision; /* offset 0 */
    uint64_t scene_revision;    /* offset 8 */
    uint32_t command_count;     /* offset 16 */
    uint32_t glyph_count;       /* offset 20 */
    uint32_t clip_depth;        /* offset 24: the deepest clip nesting */
    uint32_t reserved;          /* offset 28 */
} lf_ui_paint_info;             /* size 32 */
```

| Kind | Value | Uses | Draw |
|---|---|---|---|
| `FILL` | 1 | `rect` (border box), `radii`, `rgba` | a rounded rectangle |
| `BORDER` | 2 | `rect` (border box; a collapsing table's cell: grown by half `border` on each side), `radii`, `border`, `rgba` | the band between `rect` and `rect` moved in by `border`; outer corners `radii`, inner curves following from them (CSS) |
| `TEXT` | 3 | `rect` (line box), `baseline`, `font`, `font_size`, `rgba`, `first_glyph`, `glyph_count` | each glyph of the range with its origin at (`x`, `baseline`) |
| `CONTENT` | 4 | `rect` (content box), `content` | the host's own content for that key (an image) |
| `PUSH_CLIP` | 5 | `rect` (padding box), `radii` (inner) | clip what follows to it, within the clips already pushed |
| `POP_CLIP` | 6 | (`node`) | end the innermost clip |
| `PUSH_TRANSFORM` | 7 | `radii` (a b c d), `rect.x`, `rect.y` (e f) | draw what follows through that matrix (ABI 37) |
| `POP_TRANSFORM` | 8 | (`node`) | end the innermost transformation |
| `OUTLINE` | 9 | `rect` (border box) | the node's outline ring around it, as the host styles it (ABI 43) |
| `COLUMN_RULE` | 10 | `rect` (the rule), `rgba`, `content` (its `LF_UI_RULE_*` style) | a rule between two columns of the multi-column container `node`, drawn as one side of a border (ABI 44) |

Boxes come in stacking order (document ABI 12, CSS 2 Appendix E), which hit-testing follows backwards. A stacking
context is the root, or a positioned box (not static) or a flex item with an integer `z-index`; it paints its own box,
then its contexts with a negative `z-index` from the lowest, then its in-flow boxes that are not positioned in tree
order, then its positioned boxes with `z-index` auto and its contexts at 0 in tree order (each positioned box with the
in-flow boxes inside it), then its positive contexts from the lowest. Outlines (ABI 43, `OUTLINE` for a node with `LF_UI_PAINT_FLAG_OUTLINE`) come
where Chromium paints them: an atomically painted box's (float, atomic inline, flex or grid item) with its content,
the other in-flow boxes' after all of the context's in-flow boxes, then the context's own, before its positioned
boxes; clipped by their ancestors' clips, not their own (`rust-ui-retained-abi.md`). A box painted away from its ancestors keeps their
clips: each clipping ancestor's `PUSH_CLIP` comes again around it, and only when something is painted there. A
document whose boxes are all positioned (the core's initial `position` is relative) or all static, without
`z-index`, is painted in tree order, as before ABI 12; the scene stays in tree order. For each box: `FILL` if the background is visible (alpha
nonzero) and the box not empty; `BORDER` if a width is positive and the border color visible; `PUSH_CLIP` if its
overflow is not `visible` and it has children or content (an empty padding box hides everything inside, which is not
written); its content (one `TEXT` per line of a text leaf with a visible text color, or `CONTENT`); what is painted
inside it; then `POP_CLIP`. `display: none` paints nothing, nor anything inside. Radii are scaled down together when adjacent ones
overlap (CSS); a clip's radii are the inner ones, each radius less the wider adjacent border. Text lines follow the
text ABI's rules at the content box's width; a line box is `line_height` tall and its baseline sits half the leading
plus the scaled ascent below its top (CSS's inline box model). A missing glyph is still written (with no advance).

**Versioning.** The display list belongs to the document revision: rebuild it when `document_revision` changes. The
scene revision follows boxes and paint (colors, radii, content), but not every layout field the list reads: a
percentage padding that moves a fixed box's text without moving the box changes the document revision only.

**Deltas or rebuild.** This step rebuilds: a read walks the committed arena and sets every text line again from the
committed boxes. It costs about 7 ns per glyph (below), cheap enough for a frame after a change, and a host skips the
read entirely while the document revision stands still (`UiDisplayList.Refresh`, 40-55 ns). Deltas (the scene
commands already exist for boxes) or lines cached per leaf at commit are left for when a profile asks for them.

Scroll offsets (document ABI 18, `rust-ui-retained-abi.md`): a scroll container's descendants are drawn moved up and
left by its offset, and by those of the scroll containers it is in; its own fill, border and clip stay. The painter
moves each command as it writes it (its frames carry how far their children are moved), so a document never scrolled
pays nothing. A fixed box (document ABI 19) is moved by none of them and drawn out of every clip but the root's: the
painter pops the clips open on its path down to the root's (or to the nearest fixed box's), paints it, and pushes them
again; clips pending above it are never pushed inside it.

## C#

- `UiStyle` gains `BorderRgba`, `TextRgba`, `Radii` (`UiCorners`), the text fields and `SetText(font, range, style)`;
  `UiStyleFields` gains `BorderRgba`, `Radii`, `TextRgba` (`All` is every bit); `UiContentKind.Text`.
- `UiBatchText`: the batch's UTF-8, appended string by string (strict: a lone surrogate throws), into a buffer kept
  across batches; `Append` returns the `UiTextRange` a style names. `RustUiDocument.Apply(revision, operations, text,
  inserted, commands, measurer, out result)` passes it; the older overloads pass no text.
- `RustUiDocument.AddFont(RustTextFont, out number)`: the font's engine must have loaded the same library file (else
  `ArgumentException`); the document keeps the font after it is disposed.
- `RustUiDocument.ReadPaint(commands, glyphs, out info)` and the structures `UiPaintCommand` (104 bytes),
  `UiPaintGlyph`, `UiPaintInfo`, `UiPaintRect`, `UiPaintCorners`, `UiPaintEdges`, `UiPaintKind`.
- `UiDisplayList`, the reader a host keeps: `Refresh(document)` reads only when the document revision changed (an
  empty `ReadScene` probes it), `Read` grows its buffers on `BufferTooSmall`, `Commands`, `Glyphs` and
  `GlyphsOf(textCommand)` are spans over them. A steady-state read allocates nothing.

```csharp
if (list.Refresh(document))
{
    foreach (ref readonly UiPaintCommand command in list.Commands)
    {
        switch (command.Kind)
        {
            case UiPaintKind.Fill: /* rounded rect */ break;
            case UiPaintKind.Text:
                foreach (UiPaintGlyph glyph in list.GlyphsOf(command)) { /* glyph at (glyph.X, command.Baseline) */ }
                break;
            /* Border, Content, PushClip, PopClip */
        }
    }
}
```

## Tests

- Rust (`retained/paint/tests.rs`): the exact command list of a rounded, bordered, clipping panel; overlapping radii
  and inner radii; `display: none` subtrees and empty clips; a text leaf's lines, baselines and every glyph position,
  with padding, letter spacing, a line height multiple and a scaled font; text changes in transactions (the same
  string changes nothing; a failed batch keeps the old string; a color is paint only, no layout); every refusal (fonts,
  ranges, text styles, a text leaf with a key or children, radii, the font limit); 12 seeded random documents through
  30 random patches each, equal command for command and glyph for glyph to an independent recursive painter over the
  stateless engine's boxes, paddings and borders (which checks the resolution of percentage paddings); painting a
  200-row list allocates nothing.
- Rust FFI (`ffi/document/paint_tests.rs`): fonts, a text leaf from the batch's text, the raw commands equal to the
  Rust list, `BUFFER_TOO_SMALL` with the counts, a font destroyed by the host and still used by the document, a
  missing glyph, every refusal (bad UTF-8, ranges, unknown fonts, null and oversized text, bad buffers), no allocation
  over 50 reads, and `REENTRANT_CALL` from inside the measure callback.
- The C header compiles with MSVC (`/std:c11 /W4 /WX`) with the 59 static asserts of `c_abi_smoke.c`, which also adds
  a font to a document and reads the display list of a text leaf (it runs on macOS and Linux).
- C# (`RustUiPaintTests`): structure layouts; a rounded clipped panel of text, command by command; 120 seeded sentences
  (font sizes, line heights, letter spacing, widths) whose every glyph is where an independent C# setter puts it;
  `Refresh` and a paint-only patch; zero managed allocations over 50 reads and refreshes; refusals; a font kept after
  its disposal; a font from another loaded copy of the library refused.

## Measured costs

Windows 11, x64, release library, `examples/RustUiRetainedBench` (20 calls, 15 samples), through the C# binding:
rounded, bordered cards of two-line text in clipping panels.

| Document | Commands | Glyphs | Read the whole list | Refresh, unchanged |
|---|---|---|---|---|
| 51 nodes | 150 | 1,901 | 12.5 µs | 0.040 µs |
| 501 nodes | 1,500 | 19,010 | 136 µs | 0.040 µs |
| 4,951 nodes | 14,850 | 192,560 | 1,333 µs | 0.055 µs |

No managed byte is allocated by either. The cost is linear and dominated by setting text (about 7 ns per glyph).

## Not yet

Shadows, opacity (and the stacking context it makes), gradients, images other than host content, transforms, floats
and inline content in the stacking order (flex items are painted as in-flow boxes, not as atomic inline-blocks),
text decorations (text
alignment came with document ABI 11), several styles inside one text leaf, and deltas.

## FrogEngine host

The `desktop-managed` host on FrogEngine's `lf-lily-desktop-host` draws this list: `FILL` and `BORDER` as rounded
rectangles, `TEXT` glyph by glyph with FrogEngine's own font at the same size (the same advances the document set the
lines with), `PUSH_CLIP`/`POP_CLIP` as nested scissor or stencil clips, `CONTENT` as the host's images. The earlier
rectangle proof (`examples/RustPaintScene`, format `lily-paint-rects`, read by FrogEngine's `lf/native-paint-host`)
stays as it was.
