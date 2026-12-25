# The C# compiler, file by file

Reference: FrogEngine-Csharp `lf-lily-unified` 3b738d28 (`lily/froglight-bundle` fast-forwarded to it: the C# host's
ABIs 38 to 40 at 5c5d5bcb), the core at document ABI 40 (text-indent and word-spacing at 38, font-kerning at 39,
font-size 0 at 40; `lily/css-transforms` f7e5e0e: transforms, rotations drawn; justify-self baseline at 36; direction, size containment, sticky, last
baseline, subgrids, line clamping, flex-wrap balance since ABI 33; writing modes since ABI 25). Pages are
compiled as Edge shows them: scripting on (a noscript not rendered), prefers-color-scheme from the platform (the
Windows apps' theme, `site::platform_dark`). Oracle: `LilyFrameDesktop --site <dir> --size 1000x1000 --bundle x.lfb` (bundle
format 13: the core's 936-byte style (904 before ABI 38), a text's font size a double, a replaced element's natural size as tag 28, a
gauge as tag 29, a list box's, option's, checkbox's, radio button's or drop-down list's choice as tag 30, an iframe as
tag 31, a radio button's group as tag 32, a label's for as tag 33, an element's transitions as tag 34 and animations
as tag 35, with the lengths they move since 11 and the keyframes' fonts since 12, an element's group opacity as tag 36
and a text leaf's fixed line height as FLAGS 16 since 12, every background layer chained under an image since 13), built
with `LILYFRAME_ROOT` at this worktree and its `native/lilyframe-ui` built in release (the .NET build copies that
`lilyframe_ui.dll`, it does not build it).

| C# | Rust | State |
|---|---|---|
| `Html/HtmlDocument.cs` | `html.rs` | ported |
| `Html/HtmlEntities.cs` | `entities.rs` (WHATWG's 2 231 names: a copy of the JS bridge's table, which the C# one is generated from) | ported |
| `Html/XhtmlReader.cs` | `xhtml.rs` | ported |
| `LilyFilters.cs`, FrogUI's `UIColorMatrix.cs` | `filter.rs` | ported |
| `Css/CssParser.cs` | `css_parser.rs` | ported |
| `Css/CssSelector.cs` | `selector.rs` (thread-local match state for the C# `[ThreadStatic]` fields) | ported |
| `Css/CssCascade.cs`, `Css/CssCascade.States.cs` | `cascade.rs` (regexes written by hand) | ported |
| `Css/CssColor.cs` (CSS Color 4 and 5) | `css_color.rs` (.NET's Math.Max, Min, Sign kept) | ported |
| `LilyColorScheme.cs` (the platform's scheme) | `site::platform_dark` (the registry read by hand) | ported |
| `CssValidity.cs` | `validity.rs` | ported |
| `Css/UserAgentStylesheet.cs` | `ua.rs` (copied by the port's script) | ported |
| `UiStyle.cs` (interop) | `ui.rs`, `ui_gen.rs` (generated) | ported |
| `HtmlCssCompiler.cs` | `compiler/{mod,build,compute,apply,finish}.rs`, `values.rs`, `computed.rs` | ported |
| `HtmlCssCompiler.Paint.cs`, `.Grid.cs`, `.Hints.cs`, `.PseudoElements.cs` | `compiler/{paint,grid,hints,pseudo}.rs` | ported |
| `HtmlCssCompiler.States.cs` (restyling for states and the viewport) | `compiler/states.rs` (`CompiledPage::apply_states`, `resize`, `media_breaks`) | ported (the restyled elements ordered by their path of child indices, as lf-lily-desktop-host 7b326284) |
| `StaticSite.cs`, `PlatformFonts`, `TrueTypeMetrics` | `site.rs`, `truetype.rs` (FrogLight's) | ported |
| `Woff.cs` (a site's @font-face WOFF 1.0 decoded to its sfnt, cached by FNV-1a of its bytes) | `woff.rs` (inflate: `zlib.rs`) | ported (same bytes, same cache path; WOFF 2.0 not read) |
| `Woff2.cs` (WOFF 2.0: directory, glyf/loca and hmtx transforms, checksums; .NET's BrotliDecoder) | `woff2.rs`, `brotli.rs` (RFC 7932 in Rust, dictionary and transforms the reference library's) | ported (same sfnt bytes: KaTeX's 20 and the corpus's 5 fonts; collections not read) |
| `LilyNode.cs` and the node's parts | `node.rs` | ported |
| `LilyBundle.cs` (records, NODE section) | `record.rs` | ported |
| `LilyBundle.cs` (STAT and MDIA sections) | `states.rs`, `zlib.rs` (MDIA in stored blocks; the C# packs with .NET's zlib) | ported (a delta by the nodes patched: a state of animations alone kept, `lily/froglight-bundle` with FrogLight) |
| `HtmlCssCompiler.MathML.cs` | `compiler/mathml.rs` | ported |
| `LilyMathFont.cs` (OpenType MATH) | `math_font.rs` | ported |
| `LilyMathOperators.cs`, `.Data.cs` | `math_operators.rs`, `math_operators_data.rs` (generated from the same measurements, `gen-operators.js`) | ported |

## Written: border-shape, CSS Values 4's math functions, var() cycles, Rust only (bundle prop 59, no core ABI change)

`values::resolve_math` reads all of CSS Values 4's math functions (`MATH_FUNCTIONS`: round() with its strategies,
mod(), rem(), sin() to atan2(), pow(), sqrt(), hypot(), log(), exp(), abs(), sign()), the constants e, pi, infinity
and NaN, angles (deg, grad, rad, turn) and a value over one of its kind (`10px / 2px`); what is not finite or whose
types do not match stays as written. `values::math_length` gives a clip-path's points any of them. `apply::expand`
finds cycles of custom properties (CSS Variables 1 §2.3): each one of the cycle invalid, a var() of one from outside it
taking its fallback; a custom property that cannot be substituted makes a var() of it take its fallback. `clip_path`
reads `polygon(round <length>, …)` (kind `ROUND_POLYGON`, 6: the radius first) and `border-shape` with one shape
(`BorderShape`, the node's `border_shape`, record prop `BORDER_SHAPE` 59): the host draws the element as a layer through
the shape and its stroke, and the shape's stroke, in its half-border-box, in place of its border (lilyframe-host
`View::paint_border_shape`). Not done: two shapes (the border filled between them), a box keyword other than
half-border-box, shape(), the C# compiler's copy. Tests: `tests/modern_css.rs`, `values::tests`.

Then: two shapes (the border filled between the outer and the inner one, through an SVG mask), each shape's box keyword
(half-border-box, border-box, padding-box; content-box read as padding-box), box-shadow cast by the shape, outer under
it and inset inside it (`BorderShape::shadow_svg`, `View::paint_shape_shadows`; a negative outer spread read as 0), and
FrogLight's CPU renderer composing mask layers (`cpu.rs` `draw_in`). BORDER_SHAPE's body now carries the boxes, the four
border widths and the inner shape.

Then: shape() (CSS Shapes 2 §3.2) in clip-path and border-shape, `ClipPath` kind SHAPE (7): move, line, hline, vline,
curve, smooth, arc and close, `to` or `by`, its commands as SVG letters in the path bytes the host now reads for kind 7
too. corner-shape (CSS Borders 4 §6) and its physical and logical longhands, keywords and superellipse(K): a rounded
corner that is not round makes its element a two-shape border-shape (kind CORNERS, 8: radii and K, each corner sampled
on |x|^n + |y|^n = 1, n = 2^K), so it reuses the same layer path. Limits: a logical longhand is mapped as in
horizontal-tb left to right; the inner radii's percentages are taken of the padding box; a :hover that changes only
corner-shape is not patched by a state delta (the shape is built per node, not per computed style); an element with
both border-shape and corner-shape keeps border-shape (the spec does the same: corner-shape needs border-radius,
which border-shape ignores).

Then: container queries (CSS Conditional 5). container-type (inline-size, size: size containment and no layout
containment, so no stacking context), container-name, container; @container `[<name>] <condition>` with width,
height, inline-size, block-size, aspect-ratio, orientation (ranges, min-/max-, and/or/not); the units cqw, cqh, cqi,
cqb, cqmin, cqmax. Answered at compile time from a first size: a container's content box as its style and its
ancestors' give it (`Compilation::query_box`: px, percentages of the containing block from the viewport down, auto as a
block in flow takes the width less its margins, borders and padding, min/max-width; a size container's auto height 0),
and every element of a page with @container rules is compiled again as the viewport changes. Then from the laid-out one
(`compiler/containers.rs`): after a layout that moved boxes the host gives the size of each container's content box
(`View::lay_out`); one of another size than what it holds is styled for (1/64 px and more, a flex or grid item, a float…)
has that styled again, only what asks its size, and the page is laid out again, 8 rounds at most in one layout; a
container that took them all keeps its last styles until it has a size it did not go through. What was never laid out at
its container's size starts no transition. A page without a container, or whose first sizes are right, is laid out once.
Limits: a query's em is the container's font size, rem 16 px; a height query on an inline-size container is false (not
unknown, so `not` does not turn it true); logical features as in horizontal-tb.

Then: color-scheme (inherited; normal, light, dark, only) and light-dark() in any value, var() results included,
picked by the element's used scheme (dark offered and preferred, or dark alone); an element that used one is restyled
when the page's scheme changes (`Compilation::scheme_elements`, `set_dark`). The small, large and dynamic viewports
(`CompileOptions::small_viewport`, `large_viewport`; None: the viewport): sv*, lv* (and the UA-default v*), dv*, with
i, b, min and max. Limits: no host sets the small and large viewports yet (a desktop window has no dynamic parts, so
they are equal); the canvas's own colours (the root's background when none is given, form controls) do not follow
color-scheme.

Then: @property (CSS Properties and Values API 1; `registered.rs`, `Rule::Property`): syntax (the universal one,
<length>, <number>, <integer>, <percentage>, <length-percentage>, <angle>, <time>, <color>, <custom-ident>, keywords,
`|`, `+`, `#`; <image>, <url>, <string>, <transform-*>, <resolution> taken as written), inherits, initial-value
(computationally independent); an invalid rule is dropped. A registered property's value is computed at its element
(lengths in px at its font, angles in deg, colours rgb()), invalid at computed-value time when not of its syntax (its
parent's value where it inherits, else its initial one); one that does not inherit starts from its initial value on
each element. An animation moves one of an interpolating syntax (a single length, number, integer, percentage, angle,
time or colour) by applying again the element's declarations that read it at each keyframe; keyframes of such
properties alone are sampled 16 times an interval, so what reads them follows them. Limits: transitions of
registered properties do not run; the universal syntax and lists do not animate (no discrete flip); a registration
by script (CSS.registerProperty) is not read; what the host cannot interpolate (a gradient's angle, a background
image) does not move.

Then: logical properties (CSS Logical 1) already mapped through the writing mode and the direction
(`values::logical_to_physical_in`); now a corner's two sides both turn in a vertical writing mode
(border-start-end-radius in vertical-rl is the bottom right, not a name the core does not know), corner-shape's
logical longhands are mapped as the radii are, and overflow-inline and overflow-block are overflow-x and -y (swapped
in a vertical mode). Limit: the core lays text out horizontally whatever the writing mode (the box's sides follow it,
its lines do not).

Then: @starting-style (CSS Transitions 2 §3.2): its style rules (inside an @media that holds or a @layer too) give an
element the values its first style transitions from: for each transition timing, an animation from them to its
values, filling backwards through the delay (`\u{1}starting-style<n>`). Limit: only the page's first style; an element
shown later by a script or a state (display: none to block) does not run it again. text-wrap: balance and pretty
(CSS Text 4 §6.2) reach the core in `text_flags` bits 19 and 20 of a block container (no ABI bump: the bits were
refused before, so an older core refuses such a style; the C# interop names them). The core breaks the lines in a
narrower width and aligns them in the whole one: balance, the narrowest width keeping the line count (2 to 6 lines,
as Chromium); pretty, the least narrowing (a fifth of the width at most) that gives company to a last line shorter
than a third of it. Neither beside floats.

Then: anchor positioning (CSS Anchor Positioning 1), out of validity.rs's refusal for the insets and sizes:
anchor-name, position-anchor, position-try-fallbacks (and position-try) and anchor()/anchor-size() in top, right,
bottom, left, width and height (alone or in a calc() sum with lengths) are kept as the element's rules (`anchor.rs`,
RECORD prop ANCHOR 61); the declaration compiles the function's fallback, else auto. The host resolves the rules once
the page is laid out (`View::resolve_anchors`): each inset from the containing block's padding box (the nearest
positioned ancestor's, the viewport for a fixed box), each size the anchor's, and with fallbacks the first of the given
rules and their flips (flip-block, flip-inline) that keeps the box inside its containing block; then lays the page out
again. The anchor a name points to is the last element in tree order by that name, outside the anchored element.
Limits: no position-area, no anchor-center, no flip-start; margins and the other insets are
not flipped; anchor() elsewhere (margins, inset shorthands) is still dropped; a scrolled containing block is not
accounted for; the anchors' order and acceptability (CSS Anchor 1 §3.2) are not checked.

## Written: a state's cursor on the texts under its element, Rust only (no ABI change)

A text leaf carries its element's cursor (`build.rs`), and the host asks the core for the cursor at the pointer, which
stops at the leaf over a text. A state's patch (`states.rs` `patch_one`) left the leaf's cursor as it was built, and
the elements under the restyled one were kept (`inherits_same` did not compare the cursor, an inherited property): a
`:hover { cursor: pointer }` showed the arrow over the element's text and over its children's. Now the leaf takes its
element's cursor in the patch, and `inherits_same` compares it, as Blink's text has its element's style. Tests:
`tests/cursor_states.rs` (a leaf of the hovered element, the texts of a span under it; both gave Auto before). The
host's side (lilyframe-host c1451c75): the core told a node's new cursor, `user-select`, field and `pointer-events`
(`Page::assign`), and the cursor worked out again where the pointer rests at each frame (`View::update_cursor`). Not
done: the C# compiler's copy.

## Written: `z-index` from a math function, Rust only (no ABI change)

`paint::z_index` reads `z-index` as Blink does (longhands_custom.cc's ZIndex::ParseSingleValue takes
css_parsing_utils::ConsumeInteger, a math function of the number type included): an integer literal as before, or a
`calc()`, `min()`, `max()` or `clamp()` that `values::resolve_math` reduces to a number, rounded to the nearest integer
(CSSMathFunctionValue::ComputeInteger) and held in an i32. One with a length or a percentage is no integer. Before, only
the literal was read: Tailwind's `-z-[1]` (`z-index: calc(1 * -1)`) left the box at auto, so the layer a button keeps
its fill in under its label (claude.ai's cookie banner, `isolate` buttons) was painted over the label. Tests:
`tests/z_index_math.rs`, and the host's `negative_z_under_content.rs` (the paint order of a negative layer in each kind
of stacking context, and out of a positioned box that is none). Not done: the C# compiler's copy; `opacity` and the
other number properties of `apply_paint` still read a literal only.

## Written: document ABI 49, Rust only (`lily/fix-filter-input-overflow`: the core, the Rust host, this compiler, the C# interop's constant and `UiContain.Compressible`)

No size changes: the style's `contain` word's bit 8, `LF_UI_CONTAIN_COMPRESSIBLE` (no CSS value), is a form control
whose inline size does not come from its content (`flex::Style::compressible`): with a percentage in its width, its
min-content width is nothing and its min-content contribution its border and padding (CSS Sizing 3 §5.2.2; Blink
`LayoutTextControl::ComputeIntrinsicLogicalWidths`, whose minimum is 0 for a percentage or calc width, and
`LayoutMenuList`). Its max-content sizes and a percentage maximum width are unchanged (unlike a replaced element's).

- `build::intrinsic_inline_size`: a text field (`field_of`: text, password, email, search, url, tel, number), a text
  area and a menu list (`compute::replaced`, not a list box) get `contain: inline-size` with their intrinsic content
  width as `contain-intrinsic-width` (the field's `size`, the text area's `cols` and scrollbar, the menu list's widest
  option; unless the page contains that axis itself) and the flag. Their value, placeholder or option no longer size
  them: VS Code's Problems filter (`<input style="width: 100%">` in `flex: 1` boxes) kept its placeholder's width as
  its automatic minimum and ran under the panel's icons. Horizontal controls only; buttons and list boxes untouched.
- On macOS (`build::mac_field_char_widths`, with a platform naming `macos` and the page's `text_width` and
  `font_ascent`), that width is Blink's: `size` average characters (the `x` glyph's advance, rounded up if it rounds
  up) plus the rounded ascent less one average (Blink's "maximum" character, which `SimpleFontData::PlatformInit` sets
  from the ascent before the average is known), rounded up; a text area's is `cols` averages rounded up and 16 for its
  scrollbar, overlay or not. A family Blink does not trust for its average (`INVALID_AVERAGE_WIDTH_FAMILIES`, or a
  name starting with `.`), named first, takes its `0` glyph's width and no extra room. Measured in Brave 1.100
  (Chromium 158): 43 families, 3 sizes, 330 widths, every one exact (`mod mac` in the compiler's test, and against
  this Mac's fonts). Elsewhere, and for a face it cannot measure, the old fixed proportions of a 13.333 px Arial field
  stay: Windows and Linux are not measured. `system-ui` (San Francisco's optical sizes) is not modelled.
- Tests: `tests/compressible_controls.rs` (here and the host's, the latter laid out by the real core against Chromium
  158's widths), the core's `flex::tests::a_compressible_*` and `the_compressible_flag_round_trips_through_the_abi`.
- Not ported to the C# compiler (FrogEngine-Csharp's `HtmlCssCompiler.FieldOf` and the menu list's sizing): a C# page
  compiles as before (no flag, its text sizing its fields), which the core takes at 49 unchanged.

## Written: document ABI 48 (compiler-rs on `lily/compilers-abi48`, the C# on `lf-lily-compilers-abi48`; the core's `lily/core-abi48` 8f87d8c)

No size changes: each field in free bits of an existing word, 0 keeping its meaning. Bundle format 15 (the host's
reader `VERSION`, the C# `LilyBundle.Version`); the host still reads 6 to 14. Tests: `tests/abi48.rs`, the C#
`Abi48Tests` (the same cases); the host's `tests/lot48.rs` (the real core takes every field, the view reads each axis).

- `text-align-last` (`text_align` bits 8 to 11, `LF_UI_TEXT_ALIGN_LAST_*`): inherited, one keyword of `auto start end
  left right center justify` (`match-parent` is behind a flag that is off in Edge 158: invalid, ignored); `left` and
  `right` resolved with the element's direction; written wherever `text_align` is (a container, its text leaves, a
  button's content box, a pseudo-element): `build::text_align_of` / `TextAlignOf`.
- `overflow-y` (`overflow` bits 8 to 11, plus one, 0 when it is `overflow-x`): the computed pair as Blink 158's
  `StyleAdjuster::AdjustOverflow` with `SingleAxisScrollContainers` (stable): `overlay` is `auto`; `visible` beside
  `hidden`, `scroll` or `auto` is `auto`; `clip` beside one STAYS `clip`; on a table (or inline table) with a
  scrolling axis, only `hidden` stays, and a conflicting pair is `visible` on both (a table's `overflow: auto` is
  visible now, as in Edge). No pair is refused any more. The viewport takes each axis of the html element (of the body
  when the html element is visible on both), `visible` as `auto`, `clip` as `hidden`.
- A collapsed track (`table_layout` bit 8, `LF_UI_TABLE_TRACK_COLLAPSED`): `visibility: collapse` is hidden (nothing
  refused any more) and inherited; the bit goes on a box whose final display is `table-row`, a row group,
  `table-column` or `table-column-group` (a row of a collapsed group inherits it; a row set back to `visible` has none;
  a cell, a block or a blockified row none).
- `safe` (`LF_UI_ALIGN_SAFE` 0x100 in `align_items`, `align_self`, `align_content`, `justify_content`), as Blink 158
  parses them (`css_parsing_utils.cc`: `ConsumeSelfPositionOverflowPosition`, `ConsumeContentDistributionOverflowPosition`;
  `validity::alignment_valid`): `safe` or `unsafe` only before a position (`safe` alone, before `stretch`, `normal`, a
  distribution or `auto`, or `align-items: safe left`, is invalid and ignored); `unsafe` writes a bit
  (0x200) on a block container's `align-content` only, where no word is `safe`. The place-*
  shorthands take each value whole (`place-content: safe center` is both). Or-ed in after the logical alignment.
- Content baselines: `align-content: baseline` and `first baseline` are `LF_UI_ALIGN_CONTENT_BASELINE` (7);
  `align-content: last baseline` is INVALID in Blink 158 (`ConsumeFirstBaseline` takes `first` only) and every
  baseline on `justify-content` (`JustifyContent::ParseSingleValue`): no compiler writes 8, nor 7 or 8 in
  `justify_content`. `place-content: baseline` is align-content's baseline, justify-content `start`.
- `flex-line-count` (`wrap` bits 16 to 31): not inherited, an integer from 1 (`+` taken, no fraction, no exponent; a
  `uint16_t` in Blink, clamped to 65 535), 1 written as 0; `calc()` not taken here.
- `initial-letter` (`float_side` bits 8 to 23 the size in 64ths of a line, 24 to 31 the sink): on a `::first-letter`
  that does not float only (Blink's `LayoutBlockFlow::IsInitialLetterBox`), sent as a float from document ABI 52 on,
  its font size, its line height and its top margin set for that size and sink (`set_initial_letter`), parsed
  as `ConsumeInitialLetter`: a number from 1 and a sink, `drop` or omitted the size rounded up, `raise` 1, or an
  integer from 1; at most 65 535 and 255. Whatever tests whether a box floats reads the low byte (`UiStyle::floats`).
- Not in 48 (the core's `wip/core-lot49-fields`, unfinished): `text-orientation`, `text-combine-upright`,
  `column-height` / `column-wrap` (`lf_ui_multicol` 40 bytes), `scrollbar-gutter`, `overflow-clip-margin`, the
  `hidden` border sides, the fonts' x-height: none is written, the core of 48 refusing their bits.

## To write: document ABI 50 (the core's `lily/core-lot49`)

- `text_flags` bits 16 and 17: `text-orientation` (0 mixed, 1 upright, 2 sideways; inherited); bit 18:
  `text-combine-upright: all`.
- `lf_ui_multicol` is 40 bytes and `lf_ui_op` 1168: `column_height` (double at 32, points, 0 auto);
  `LF_UI_MULTICOL_WRAP_NOWRAP` / `_WRAP` (bits 5 and 6) in `flags` for `column-wrap`;
  `LF_UI_MULTICOL_AVOID_BREAK_BEFORE` / `_AFTER` (bits 7 and 8) for `break-before` / `break-after: avoid` (or
  `avoid-column`).
- `overflow` bits 12 and 13: `scrollbar-gutter: stable` and `both-edges` (with `stable` only); bits 14 and 15:
  `overflow-clip-margin`'s box (padding, content, border); bits 16 to 31: its length in 64ths of a pixel (clamp
  past 1 023.98 px).
- `table_layout` bits 12 to 15: `border-style: hidden` on the top, right, bottom, left side (any box).
- Text ABI 3: `lf_ui_font_metrics` is 48 bytes, `x_height` at 40 (from `OS/2.sxHeight` when its version is 2 or
  more, else the ink height of "x"; 0 when unknown). Text ABI 2 is refused with document ABI 50.

## Written: document ABI 51 (the Rust compiler alone)

`min()`, `max()` and `clamp()` of a percentage and lengths are `UiLength::Min`, `Max` and `Clamp` (units 8 to 10), kept
through every step of a `calc()` by `MathValue`'s `least` and `most`; what the units do not hold is refused as invalid
(`values.rs`, `bounded_as`). A grid's tracks take the canonical text of the four functions (`compiler/grid.rs`, `math`).
The C# interop reads the units (`UiLength.Bounded`); its compiler writes none.

## Written: document ABI 47 (compiler-rs on `lily/compilers-abi45`, the C# on `lf-lily-compilers-abi45`; the core's `lily/core-abi47`; it was numbered 45)

The core reads four new members of `lf_ui_style` (976 bytes; `lf_ui_op` 1160: `semantics` 1056, `extras` 1060,
`math` 1064, `multicol` 1128) and a new paint flag; see `lilyframe_ui.h`. Until a compiler writes them, the Rust host
reads the bundles' 936-byte styles zero-extended: the initial values, circular corners and no marker, as before. Each
compiler (compiler-rs first, then its C# copy: `UiStyle.cs`, `HtmlCssCompiler`) writes them in a new bundle format
whose style is 976 bytes; the host takes a 976-byte style as one whose compiler marks the stacking contexts
(`Node::contexts_marked`), and only then lifts a `z-index` below 0 out of a positioned box with `z-index: auto`.

- `orphans` (936, u16) and `widows` (938, u16), under `LF_UI_FIELD_DISPLAY`: the computed values, inherited
  (integers from 1, clamped to 65 535; 0 is the initial 2, and 2 may be written as 0). The restyle's display patch
  when they change.
- `baseline_flags` (940, u32), under `LF_UI_FIELD_DISPLAY`, from Blink 158's user agent style (the form controls'
  `AdjustStyle`), not settable by authors: `<button>` and `<input type=button|submit|reset>`:
  `LF_UI_BASELINE_IGNORES_OVERFLOW | LF_UI_BASELINE_EDGE_CONTENT` (5; `html_button_element.cc:78`); a checkbox or a
  radio with its native appearance: `IGNORES_OVERFLOW | EDGE_BORDER` (3; `layout_theme.cc`); `<input type=file>`, the
  text inputs (text, search, url, tel, email, password, number) and the date and time inputs, a select's inner box:
  `IGNORES_OVERFLOW` (1); `<input type=range>`: `EDGE_BORDER` (2); every other box 0. From document ABI 52 the author's
  `baseline-source` is or-ed in: `LF_UI_BASELINE_SOURCE_FIRST` (8) or `_LAST` (16, also a button's of the user agent).
- `radii_y` (944, an `lf_ui_corners`: top-left, top-right, bottom-right, bottom-left, doubles), under
  `LF_UI_FIELD_RADII` with `radii`: each corner's vertical radius, `radii` keeping the horizontal ones. From
  `border-radius` with a slash (`10px / 20px`, `50% / 25%`) and the longhands' two values
  (`border-top-left-radius: 10px 20px`); and every percentage on a box that is not square: a horizontal percentage is
  of the border box's width, a vertical one of its height (CSS Backgrounds 3 §5.1), so that `border-radius: 50%` on a
  rectangle is an ellipse, not the circle of its smaller side. A circular corner may write 0 (it takes the horizontal
  radius) or the same value; a corner square on one axis is 0 in `radii` (both may be 0). Percentages travel as today
  in bundle prop 17 (`RADII_PERCENT`, resolved by the host's view in `Node::radii_in` against the box's smaller side):
  the vertical ones need a prop of their own, and `radii_in` resolving each axis against its own side (the host's
  part). Nothing is scaled down by the compilers: the core scales overlapping radii (CSS Backgrounds 3 §5.5) on each
  axis. A state or a transition that changes them patches RADII.
- `paint_flags` bit 1, `LF_UI_PAINT_FLAG_STACKING_CONTEXT` (2), under `LF_UI_FIELD_RGBA` beside the outline (bit 0):
  every box that is a stacking context for a reason the core does not see (it sees a positioned box or a flex item
  with an integer `z-index`, a fixed, sticky or transformed box): `isolation: isolate`; a `mix-blend-mode` other than
  `normal`; `opacity` below 1; a `filter` or a `backdrop-filter` other than `none`; a `clip-path`, a `mask` or a
  `mask-image` other than `none`; `contain: paint`, `layout`, `strict` or `content`; `container-type: size` or
  `inline-size`; a `perspective` other than `none`; `transform-style: preserve-3d`; a `view-transition-name`;
  `will-change` naming any property that would make one (`opacity`, `transform`, `filter`, `isolation`,
  `mix-blend-mode`, `clip-path`, `mask`, `backdrop-filter`, `perspective`, `contain`, and `z-index` on a positioned
  box). A state that changes one of them (a hover's opacity) patches the background's field.
- For the hosts' renderers: a PUSH_CLIP's radii may be longer than its rectangle's sides (the clip is the border's
  ellipse less the border, cut by the padding box; FILL's and BORDER's never are): clamp when drawing, or intersect the
  ellipse with the box. Radii are never negative.
- The columns' balancing with `orphans` and `widows` is bounded: 16 stretching passes, then a search of the 1/64 px
  lattice of at most 54 fills, a break that violates them counting as a column that does not fit (the commit 58ca41b
  said "at most 256 passes": a cap the merge with main replaced by that search).
- The hosts: the C# host's interop (`lf_ui_style` 976 bytes, `lf_ui_op` 1160, `lf_ui_paint_command` 120 with
  `radii_y` at 104, `LF_UI_DOCUMENT_ABI_VERSION` 47 (45 before the renumbering); the Rust host takes them on `lily/core-abi45`, and its view
  still draws each corner's horizontal radius on both axes until its renderer reads `radii_y`: releve-h4-froglight's
  analytic shapes).

### What the compilers write (written here first, then the C#)

- Bundle format 14 (the host's reader `VERSION`, the C# `LilyBundle.Version`), the style 976 bytes. The C# interop
  follows: `UiStyle` (`Orphans`, `Widows`, `BaselineFlags`, `RadiiY`), `UiPaintFlags.StackingContext`,
  `UiPaintCommand.RadiiY`, `EXPECTED_DOCUMENT_ABI_VERSION` 45.
- `orphans` and `widows`: `finish` / `Finish` writes the computed values on every element and pseudo-element (text
  leaves 0), 2 as 0. 0, negatives and fractions are invalid. `calc()` is not taken here, though Blink takes it.
- `baseline_flags`: `finish::baseline_flags_of` / `BaselineFlagsOf`, as listed above. A drop-down select is one
  replaced box here, with no inner box: it takes `IGNORES_OVERFLOW` itself, which changes nothing for a leaf.
- The marker: `finish::stacking_context` / `StackingContext`, with `Computed::context_reasons` for what no other
  computed value keeps. It follows Blink 158 (`CalculateIsStackingContextWithoutContainment`, `IsStackingContext`;
  read, not copied) where the list above differs:
  - `container-type: size` and `inline-size` are style containment only in Blink 158 (`EffectiveContainment`), so no
    context and no marker;
  - `content-visibility: auto` applies layout and paint containment, so it is marked;
  - containment counts on a box eligible for it only (not an inline box, a table row, row group, column or column
    group);
  - `will-change` takes Blink's longhands and what sets them (`position`, `translate`, `rotate`, `scale`,
    `offset-path`, `offset-position`, `transform-style`, `view-transition-name` too), and `z-index` where z-index
    applies (a positioned box, a flex or grid item);
  - an animated opacity marks the box;
  - `plus-lighter` and `plus-darker` (reported) do not.
  `contain`'s wide keywords now reset it, and `-webkit-perspective` and `-webkit-transform-style` are aliases.
- `radii_y`:
  - from the slash and the longhands' second value (`paint::set_corner` / `SetCorner`); a corner zero on either axis
    is square, zero on both;
  - `radii_y` px is 0 for a circular corner;
  - the vertical percentages go in bundle prop 52, `RADII_Y_PERCENT` (four doubles, written when one is not 0),
    beside `RADII_PERCENT`;
  - the hosts' `radii_xy_in` / `RadiiXyIn` resolve each axis against its own side: a vertical px 0 takes the
    horizontal px when its percentage is the horizontal one's;
  - `radii_in` / `RadiiIn` draw the smaller of the two until the renderers read both.
- Not done: a transition of `border-radius` moves `radii` only (`radii_y` the end's); the C# host's renderer draws
  circular corners.

## Checked (document ABI 44 sent, with the C# host's `lf-lily-hosts-abi44` f43e9f52)

- Written here first, then the C#: `paint::apply_multicol` / `ApplyMulticol` (columns, column-count, column-width,
  column-fill, column-span, column-rule and its longhands, break-*, page-break-*: Blink's parsing, widths bounded at
  1e9), `finish::multicol_of` / `MulticolOf` and `node.multicol` / `LilyNode.Multicol`, `column-gap: normal` as 1em in a
  block container with a count or a width (`column_gap_normal` / `ColumnGapNormal`), bundle prop MULTICOL (51, after
  MATH), the restyle's display patch for a changed record.
- Against LilyFrameDesktop of the C# branch (`compile_site --like-csharp`): a page of every case (counts, widths, fill,
  each rule style, span, breaks, a :hover and a media query changing the columns), the ABI 41/43 case page, bs5-album,
  h5up-stellar (columns in its CSS), h5up-editorial: NODE, STAT and MDIA identical.
- Tests: `tests/multicol.rs` (the C# `MulticolTests`, the same cases).

## Transformations in depth (CSS Transforms 2; document ABI 52)

- `compiler::spatial::Spatial` is a 4 by 4 map whose translation follows the box's size. A list that leaves its plane
  (`TransformSource::is_flat` is false) is folded in depth, then flattened: `rotateX(45deg) translateZ(10px)` moves the
  box along the page. `TransformSource::factors` is the whole map, for what sees it.
- TRANSFORM_SOURCE gains the z of its functions and of its origin, `matrix3d()` whole and `perspective()`'s distance
  (codes 10 to 14); a flat transformation is written as before.
- DEPTH (69): `transform-style: preserve-3d` as used (flat with a grouping property), `backface-visibility: hidden`,
  `perspective` and `perspective-origin`. A box with none of them has none: `translateZ(0)`, `translate3d(x, y, 0)` and
  `will-change: transform` record nothing.
- `getComputedStyle` answers `matrix3d()` and the origin's z.
- The host sends the core what each box is to depth (`Node::depth_text`, `LF_UI_EXTRA_DEPTH`) once a box of the page leaves
  its plane (`Document::is_deep`), and nothing before; the core finds the planes (`retained::space`).
- Tests: `tests/depth.rs`; the host's `tests/planes.rs`; the core's `retained::space`.

## Transformations interpolated as Chromium does (written here first: the C# runners still mix matrices)

- Keyframes and transitions of `transform`, `translate`, `rotate` and `scale` interpolate their functions, as Blink
  does, and no longer the ten numbers of their matrices. With the matrices, a spinner (`@keyframes spin { to {
  transform: rotate(360deg) } }`, Tailwind's `animate-spin`) did not turn: it went between two identities. A rotation
  shrank its box on the way, and a chevron turned about its centre drifted half its size off on the way.
  - The lists use `TransformOperations::Blend` (platform/transforms/transform_operations.cc, `transform::blend_list`).
    Functions match by primitive (translateX and translate are one, skewX and skew two), and the shorter list is
    padded with identities. The rest of both lists is blended as one matrix. A function or a rest that does not blend
    (a singular matrix) switches the whole list halfway, or only the rest when it depends on the box's size.
  - Rotations use `Rotation::Slerp`. About a common axis (or from a zero angle) the angles are mixed, so 0 to 360deg
    turns once; otherwise the quaternions are slerped. `translate`, `rotate` and `scale` each start from their own
    none, and are composed translate, rotate, scale, then the list, about `transform-origin`.
  - Matrices alone (an older record, or a transition that interrupts one run by matrices) are blended as
    `gfx::Transform::Blend` blends them: `Decompose2d`, then the translation, scale and skew are mixed and the
    rotation's quaternion slerped (`transform::blend_matrices`, `motion::interpolate_transform`).
  - A transition's transform-origin moves with it only when a transition names `transform-origin` (or `all`), as
    Blink transitions it as a property of its own. An interrupted transition starts the next from its functions of
    that moment (`TransformSource::blend`). Two lists that draw one matrix are still two values: rotate(0) to
    rotate(360deg) transitions and turns once.
  - At an animation's first keyframe the values are interpolated too (at 0): an animation from none gives an identity
    transform, not none, as each cycle starts. The box keeps its stacking context, as in Blink.
- Records:
  - ANIMATION_TRANSFORMS (54), after ANIMATIONS, carries each keyframe's functions.
  - TRANSFORM_SOURCE (55) carries an element's own functions, written only when they draw the element's very matrix.
  - Both are written with `TransformSource::encode`. An older reader skips them and mixes the matrices.
- Not as in Chromium:
  - 3D functions are flattened before a rest is blended as a matrix (Chrome decomposes the rest in 3D: a rest with a
    rotateX differs).
  - `perspective()` draws nothing.
  - `transform-origin` changing alone is not transitioned (it is not one of the kinds a transition moves).
  - A reversed transition's shortening compares the ends' matrices, not their lists.
- Tests:
  - `tests/transform_animation.rs`: a spinner turns; functions blend by primitive and rotate about their axis;
    matrices blend by decomposition; the records carry the functions.
  - The unit tests in `compiler::transform`.
  - `lilyframe_host::motion`'s `a_transformation_transitions_by_its_functions`: a chevron turns about its centre,
    there and back, and rotate(0) to rotate(360deg) turns.
  - `lilyframe_host::page`'s record round trips.

## Animations and transitions beyond transforms, as Chromium runs them (Rust only: the C# runners do none of this)

- Now as Blink:
  - `visibility` (`CSSVisibilityInterpolationType`), in transitions and keyframes: every point strictly between visible
    and hidden is visible, its ends are its ends (an overshooting easing too), hidden and collapse switch at 0.5. The
    compiler folds visibility into colours, so it holds what is drawn (`visibility_held`,
    `CompiledPage::animate_visibility`) and the host asks for it (`visibility_wanted`). Keyframes carry it
    (`ANIMATION_VISIBILITY`, 57; `VISIBILITY`, 56). An animation naming visibility records a visible element's colours,
    and its runner fades them where it draws the element hidden.
  - `box-shadow` (`ShadowListInterpolationType`, `ListInterpolationFunctions::kPadToLargest`,
    `ShadowInterpolationFunctions::ShadowsAreCompatible`), in transitions and keyframes (`ANIMATION_SHADOWS`, 58). Lists
    are padded with transparent zero shadows of the other's inset, colours are premultiplied, and blur stays at 0 or
    more. An inset mismatch does not transition, and in keyframes it is discrete at 0.5. See `motion::mix_shadows`.
  - An unregistered custom property in keyframes switches at 0.5 of each interval, as a script's discrete properties do
    (`motion::Discrete`; `ANIMATION_CUSTOM`, 70). The host has the element restyled at a switch only, and keyframes of
    one that no rule, keyframe or attribute under the element reads record nothing (`Compilation::custom_keys`).
  - Each property has its own keyframes, those that give it (`0%{left:0} 50%{opacity:.5} 100%{left:9px}` moves `left` through
    half way), and an end that none gives is neutral: what the animations before this one, a script's over CSS ones, make of
    the element at that time, not its own value (`fadeIn 1s both, fadeOut 1s 3s forwards`). A transition is not under them:
    Chromium 152 starts from where it goes. What each keyframe leaves out is recorded when one does (`motion::Gap`;
    `ANIMATION_GAPS`, 72), and read again over the values below only when an animation under it moves the same one
    (`Animation::at_over`). Not yet: `translate`, `rotate`, `scale` and `transform` are one value here, `commitStyles` reads
    the element's own values for a neutral end, and a registered custom property's neutral ends are its own values.
  - Scroll snapping (CSS Scroll Snap 1; the C# ignores it): `scroll-snap-*`, `scroll-margin` and `scroll-padding` computed to
    physical sides and recorded where a box snaps or is snapped to (`compiler/snap.rs`; `SCROLL_SNAP`, 71). The host finds
    where a container rests (`snap.rs`), as Chromium 152 does.
  - `outline-color` (`CSSColorInterpolationType`) in transitions. The host paints it. `outline`, `all` and `opacity` name
    it too.
  - Opacity is clamped to [0,1] after an overshooting easing (Blink's style builder).
  - A transition of 0 s with a delay waits for its delay (combined duration > 0).
- Not yet, documented rather than faked:
  - `filter` / `backdrop-filter` (`CSSFilterListInterpolationType`, `FilterInterpolationFunctions`). The record holds
    merged colour matrices and steps (`Filter::parse_with` merges adjacent colour functions), so the functions are
    lost. Doing this needs a record of the function list (a new tag) and the host to rebuild steps, layers and opacity
    each frame. Lists would be matched by function and padded with initial values (0 for grayscale, sepia, invert,
    hue-rotate and blur; 1 for brightness, contrast, opacity and saturate). A mismatch is discrete.
  - `text-shadow`: recorded as filter ops on text leaves; same plan.
  - `text-decoration-color` (host-drawn, `TextStyle::decoration_rgba`, 0 = the text's colour) has no transition kind.
    It needs a text-leaf kind resolving 0 to the colour at each end.
  - `outline-color` in keyframes, or when an outline appears or goes (no colour to move from). Inset, outset, groove and
    ridge outlines also switch at once, because their sides' shades are the compiler's. `outline-width` and
    `outline-offset` are not interpolated.
  - `fill` / `stroke`: SVG is rasterised by lilyframe-svg as an image, with no node to move.
  - Discrete properties at 50% (`transition-behavior: allow-discrete`, `display`, `@starting-style`): no runner.
    `display` changes at once.
  - Bundled pages (no compilation in the process) switch `visibility` at once: nothing can draw what they hold.
- Tests:
  - `tests/visibility_transition.rs`, `tests/visibility_animation.rs`, `tests/interpolation.rs` (opacity clamp, shadow
    lists, keyframe shadows).
  - `lilyframe_host::motion`'s `a_visibility_transitions_as_blink_draws_it`,
    `a_zero_duration_transition_waits_for_its_delay`, `a_keyframe_animation_gives_visibility_as_blink_draws_it`,
    `a_box_shadow_transitions_as_blink_draws_it`, `a_keyframe_animation_moves_box_shadows`,
    `an_overshooting_easing_keeps_opacity_within_0_and_1`, `an_outline_colour_transitions_as_blink_draws_it`.

## Web Animations (`Element.animate`), as Chromium runs them (the Rust host and the JS bridge; checked on V8)

- How it is split: the timing state machine is the bridge's (`lilyframe-jsbridge/src/dom/js/0867-animations.js`, after
  Blink's `animation.cc`, `keyframe_effect.cc`, `effect_input.cc`, `timing_input.cc`); the interpolation is the host's
  alone. The bridge sends `anim` records (`set`: keyframes, timing, time state; `state`: start time, hold time, rate;
  `cancel`). The host compiles the keyframes for the element's node with the `@keyframes` builder
  (`CompiledPage::script_effect`) and runs them after the CSS animations, in creation order (Blink's composite order).
- Now as Blink:
  - `Animation`, `KeyframeEffect`, `AnimationEffect`, `AnimationTimeline`, `DocumentTimeline`,
    `AnimationPlaybackEvent`: both keyframe forms, offsets, per-keyframe easing, the timing dictionary in WebIDL order
    with Chromium's errors; play, pause, reverse, finish, cancel, updatePlaybackRate, currentTime and startTime,
    playState, pending, ready and finished (AbortError on cancel), the finish, cancel and remove events, replaceState,
    persist, commitStyles; `getAnimations()` on elements (`{subtree}`), shadow roots and the document;
    `document.timeline`.
  - `CSSAnimation` and `CSSTransition` (CSS Animations 2, CSS Transitions 2): `getAnimations()` lists the host's CSS
    animations and transitions (the `anim.list` op: each with its uid, `a<n>` or `t<n>`, its owning element, its name or
    property, its place in `animation-name` or its generation, its timing and its time) before the script animations,
    in Blink's composite order (`Animation::HasLowerCompositeOrdering`: transitions by owning element in tree order,
    generation, then property name; CSS animations by owning element, then place in `animation-name`), the same object
    each time, with `animationName` and `transitionProperty`; their constructors throw (`Illegal constructor`).
    `playState` and `pending` flush the style first. Their effect is a `KeyframeEffect` on the owning element with the
    CSS timing (a transition fills backwards; both ease linearly, their keyframes carrying the timing function).
  - A script controls them: play, pause, reverse, finish, `currentTime`, `startTime`, `playbackRate` and
    `updatePlaybackRate` send the time as `state` records of their uid, which the host's runner then keeps (its
    `animation-play-state` no longer moves the animation, as Blink's `ignore_css_play_state_`); `cancel()` sends a
    `cancel` record: animationcancel or transitioncancel, the values taken away (a transition's element at what it
    computes, with no transitionend), and a cancelled CSS animation stays idle while its element lists its name. One
    the host stops listing that no script set is cancelled (its style took it away), unless finished.
  - Web Animations 1 §4.6 to §4.10 timing (`Animation::sample`): iterationStart, endDelay, the effect easing with the
    before flag. An overshooting easing interpolates past the first and last keyframes.
  - A property the runner cannot interpolate is applied discretely, never dropped: flipped at the eased half of its
    interval, through the cascade's animations origin (`CompiledPage::animate_declarations`: over normal declarations,
    under important ones; layout and `var()` follow).
  - A transition skips a property an animation writes, and no transition starts on an animated property
    (css-transitions-1 §3, Blink's `CalculateTransitionActiveInterpolations`).
  - Events are dispatched in enqueue order (Chromium's), after a microtask checkpoint, before the rAF callbacks.
  - `document.startViewTransition` is a skipped transition: the callback runs as a task, `ready` rejects with an
    AbortError (marked handled), `updateCallbackDone` and `finished` follow the callback.
- Not yet, documented rather than faked:
  - A `CSSAnimation`'s or `CSSTransition`'s `getKeyframes()` is empty, and a change of its effect by script (timing,
    keyframes, target) is not drawn: the host runs its style's. Seeking one or changing its rate also stops its
    `animation-play-state` from moving it (Blink lets play-state go on after a seek). The colours of a transition of
    several properties (a border's four sides) are one running transition in the host: listed once per property
    (`t<n>.<i>`), their time is shared. A CSS animation reversed by script sends no CSS events, and one paused by
    script at its end stays in the runner (finished, its fill drawn).
  - `composite: 'add'` and `'accumulate'` are read and given back, but drawn as `'replace'`.
  - No real view transition (no capture, no `::view-transition` pseudo-elements). No scroll or view timelines.
  - A `pseudoElement` target is kept but not drawn.
  - Properties Blink interpolates that the runner does not (`filter`, `text-shadow`, `font-weight`, `z-index`,
    `clip-path`, `background-position`, ...) are discrete.
  - Keyframe values are read back as given, not re-serialised.
  - `commitStyles` commits this animation's values only (not the effect stack under it). Between keyframes, a
    transform is given as `matrix()` and a property the runner neither interpolates nor serialises as the discrete
    flip's keyframe text.
  - Replacement compares property names as written, not their longhands.
  - The end of a running animation is found by a timer at its expected end, not by a frame at vsync.
  - Pages without a compilation in the process (bundles) draw no script animation.
- Tests: `tests/web_animations.rs` here; `lilyframe-host/tests/script_animations.rs` (a fake world, and the real
  bridge with `LFH_JSBRIDGE`); `lilyframe_host::motion`'s script animation tests and
  `a_css_animation_and_a_transition_paused_and_seeked_by_script`; `lilyframe-jsbridge`'s `src/tests/web_animations.rs`
  (`get_animations_orders_transitions_css_animations_then_scripts`).

## Checked (document ABIs 41 and 43 sent, with the C# host's `lf-lily-hosts-abi43` 007a6bb4)

- Written here first, then the C# (H4: compiler-rs is the implementation, the C# its copy): `values::box_length` /
  `BoxLength` (calc() of px and % as `UiLength::Calc`, floats; sizes, limits, flex basis, gaps, padding, margins,
  insets; never text-indent, vertical-align, contain-intrinsic-size; a part a float cannot hold refused),
  `values::length_parts` / `LengthParts` (shorthands split outside parentheses), `build::text_wrap_of` / `TextWrapOf`
  (text flags bits 0 to 3; `word-wrap` renamed `overflow-wrap` in `apply`, as one property), `paint::unicode_bidi` /
  `UnicodeBidiOf` and `finish::inline_box_only` / `InlineBoxOnly` (bits 4 to 6 on an inline box only), Blink 158's bidi
  rules in `ua.rs` (both sheets the same text), `CssTransform::to_ui` / `ToUi` keeping the identity,
  `motion::interpolate_transform` / `LilyTransitionRunner.Interpolate` none only between two nones, the outline's
  `UiPaintFlags::Outline` beside `node.outline`, `states::changes` / `Changes` (paint flags under RGBA, text flags under
  CONTENT).
- Against LilyFrameDesktop of 007a6bb4 (`compile_site --like-csharp`): a page of every case (calc() in each property
  and shorthand, the text flags, every unicode-bidi source, identity transforms, outlines, :hover, :focus, a media
  query, an animation of scale(1)), bs5-album, bulma-landing, h5up-editorial: NODE, STAT and MDIA identical. agency and
  bootstrap-cheatsheet: NODE identical, STAT and MDIA differ by FLAGS bit 32 as before (the same report on LilyFrame main
  against FrogEngine master). `restyle_props`: the case page, bulma, h5up-e and mdl as on main (prop 7, a hidden field's
  value, on bulma-forum and the two h5up-editorial pages only, as on main).
- Tests: `tests/abi41_43.rs` (the C# `Abi41And43Tests`, the same cases), `compiler::states::tests`.

## Checked before (with the C# host's `lf-lily-depth-bounds`: untrusted depths and fonts, audit of 2026-11-25 E5, E6, E7, M11)

- The parser nests the tree no deeper than Chromium's 512 (`html::MAX_DEPTH`, html_construction_site.h): past it an
  element goes to the current node's parent (`html::parent_for`), html and body counted when implied; the XHTML
  reader the same. `build` keeps a small frame a level (`build_open` and `build_close` own the element's work, their
  values in a box: 14 KiB a level before, 70 nested divs overflowed 1 MiB), `build_math` likewise, past 1,024 below the
  root (a tree scripts made) nothing is built (`TOO_DEEP`); `patch` works from a list; MathML's `space_like` and
  `core_operator` stop at that depth; `text_content` walks a stack.
- Selectors (`selector::MAX_NESTING`) and rules (`css_parser::MAX_NESTING`) nest at most 64: a deeper selector is
  invalid (a forgiving :is() drops it), a deeper block dropped.
- Costs that grew with a list of siblings: `selector::matches` made the element's sibling lists for every
  pseudo-class (10,000 sibling divs: 3.4 s, now 0.28 s); `ancestor_keys` stopped at a sibling combinator (the MathML
  sheet's `… > mprescripts ~ :nth-child(even)` was tried on every element).
- Fonts: a WOFF decodes to at most 30 MiB and 100 times its file (`woff::decoded_limit`), `zlib` stops at its limit,
  the cache keeps 256 MiB (`woff::trim_cache`, the fonts used longest ago out first; the C#'s Woff.TrimCache), a
  format 12 cmap is looked up by halving (`CharacterMap` of native/lilyframe-truetype, the reader lilyframe-host and lilyframe-svg share).
- Measured on a thread of 1 MiB (`examples/depth_probe`): 100,000 nested divs compile in 3.6 s, restyle and write in
  15.6 s; spans 21.9 s; tables (500,000 nodes) 70 s; lists 89 s; svg 1.8 s. MathML stays slow past the parser's depth
  (10,000 nested mrow: 119 s, its rows' children checked again at each level): open.
- Tests: `tests/untrusted_depth.rs`, `tests/untrusted_fonts.rs` (the C# UntrustedDepthTests, UntrustedFontTests).
  `examples/restyle_props` unchanged (171 pages, no tree differs, the 33 hidden fields).

## Checked before (with the C# host's `lf-lily-host-gaps`: a table's anonymous objects, broken images, phrasing defaults)

- White space alone directly in a table, a row group or a row (`build::table_white_space`): no box unless a text is
  before it, floats, absolutes and hidden boxes passed over, a line break counting where breaks are kept; the texts of
  an element that has only texts dropped up to the first other one. As Edge 158 on 30 measured cases (CSS2
  table-anonymous-objects-201/-202), white-space: pre included.
- What is no part of a table in a table or a row group (`build::anonymous_rows`): into the anonymous row open before it,
  as Blink's LayoutTable adds a child; a row, a group, a caption or a column ends it; hidden and absolute boxes open
  none. A table holding no part of a table keeps its content (the core's anonymous cell). Wikipedia's figures (an image
  beside a `table-caption`) were 0 by 0 in a table as wide as its caption.
- A broken image (`compute::fallback_image`): no address, or one this host does not reach, never `loading="lazy"`; with
  both sizes (or a ratio and one) and no alt a replaced box as before, else an inline box: empty (an inline-block of no
  size) or `#broken-image-icon` (16 by 16, an inline-block at the top of the line) and its alt (else title).
- The browser's sheet (`ua.rs`): italics, small/big/sub/sup, u/ins/s/strike/del/abbr[title], as Chromium's html.css.
- `examples/compile_site --oracle` warns when it has no per-character fallback (no `FROG_ENGINE`): fx-media-queries'
  " ▾" was one text here and a run box in the C# for that alone (553 nodes against 568); with the engine both split it
  as Edge does (Segoe UI Semibold, then Cambria Math), NODE, STAT and MDIA identical.
- Tests: `tests/table_anonymous_objects.rs`, `tests/broken_images.rs`, `tests/ua_phrasing.rs` (the C#
  AnonymousTableTests, BrokenImageTests, UserAgentPhrasingTests). `examples/restyle_props` on 171 pages: no tree
  differs, the 33 hidden fields as before.
## Checked before (at 47b5b4a2: MathML stretching along the inline axis)

- munder, mover and munderover stretch their inline-stretchy operator children as Blink does (lf-lily-mathml
  47b5b4a2): `math_operators::inline_axis` and `inline_stretchy` (Blink's inline-axis list and its dictionary's
  categories A and I, the form from the element siblings with Blink's fallback), `stretch_inline` and `inline_stretchy`
  (`StretchInline`, `InlineStretchyChild`); a base stretched along the inline axis gets the StretchStack constants as
  limits. The widths a stretch reaches are the core's, at compile time (`math_widths`: `text_width_of`,
  `width_of_math`, `box_extra`; the C# `mathWidths`, `TextWidthOf`, `WidthOfMath`, `BoxExtra`), the row's widths added
  from 0 as LINQ does (Rust's float sum starts at -0). Tests: `tests/mathml.rs` (an arrow over a row, stretchy="false",
  a stretch stack, with texts measured half an em a character), `math_operators::tests`. lily-tests/mathml,
  mathml-stretch and a 13-case probe: NODE, STAT and MDIA identical with `compile_site --like-csharp`.

## Checked before (at 4b83a8b2: MathML glyph assemblies)

- Stretchy glyphs as Blink's StretchyOperatorShaper takes them (lf-lily-mathml 4b83a8b2): the character's glyph then
  its variants by their ink, else its GlyphAssembly (`math_font::assembly`, `min_connector_overlap`; `assemble` is
  `Assemble` in the same float arithmetic, Blink's GetAssemblyParameters), else the largest variant. An assembly's
  first glyph is the operator's text, each further one a `#part` token no wide placed by margins in whole 64ths
  (`snapped_width` is the core's `text::shaped` then `ceil_unit`; `unit` rounds half away from zero as the C#'s
  `MidpointRounding.AwayFromZero`). `MathBuilt` keeps an `mo`'s computed values for its parts' text leaves (the C#
  reads them from `mathBuilt`). Tests: `tests/mathml.rs` (Cambria Math's assemblies, an 8-row parenthesis assembled, a
  3-row one not, a radical over 6 rows: the C# MathMLTests). `lily-tests/mathml-stretch` (new) and `lily-tests/mathml`:
  NODE, STAT and MDIA identical with `compile_site --like-csharp` against LilyFrameDesktop at 4b83a8b2.
## Checked before (at 7cbbc082: MathML Core, document ABI 42)

- MathML Core (lf-lily-mathml 784065a2 to 7cbbc082): `math` and its MathML descendants are MathML boxes
  (`UiDisplay::Math`, `InlineMath`: display `math`, `inline math`, `block math`, blockified to block math) laid out by
  the core from their node's `math` (`UiMath`: a kind, flags and fourteen parameters, a zero always positive), written
  as bundle prop MATH (49: a byte, a u16, fourteen f32, after BLEND 46 and before ANIMATIONS as the C# writes it).
  `compiler/mathml.rs` is `BuildMath` and what it calls: tokens (white space collapsed, the invisible operators
  dropped, a single letter of an `mi` in its italic form, a display large operator's variant), containers (fractions
  and their `#bar`, scripts, under/over and their accents and limits, `msqrt`/`mroot` and their `#radical` sign and
  `#bar`, `mspace`, `mpadded`, `mtable`, rows), the metrics a parent's fences stretch to (`metrics_of`, .NET's Math.Max
  and LINQ's Max kept), embellished operators spaced by their margins (the dictionary's eighteenths of an em on the em
  in whole pixels, truncated to a 64th: 6b85a640), fences stretched to their row's ink and as wide as their widest
  variant (a variant as its glyph code point U+100000 + glyph). What each element built is kept as its node's display
  and layout (`MathBuilt`): a restyling pass reads a kept child as the C# reads its node (a pass's nodes are dropped).
- `math_font.rs` reads a face's MATH constants, cmap 12 and 4, glyf boxes, hmtx, italic corrections, top accents,
  MathVariants constructions and the OS/2 x-height, a collection's face as `path#index`, once per file
  (`CompileOptions::math_font`, `site::platform_math_font` by default for a site). CSS: math-depth (auto-add, add(n),
  an integer), math-style and math-shift, inherited and applied before the font (`font-size: math` scales by the
  font's script percentages); MathML's attributes as hints (displaystyle, scriptlevel, mathcolor, mathbackground,
  mathsize, mathvariant="normal"); `font-family: math` is Cambria Math; `ex` is the math font's x-height; the browser's
  MathML rules (`ua.rs`); text-transform: math-auto compiled; `math` no longer a replaced element.
- Fonts: the platform's collections are read (`site::collection_faces`: each face by its full name as
  `path#index`, `cambria math` is `C:\Windows\Fonts\cambria.ttc#1`), `TrueType` reads a collection's face, a glyph
  code point has its glyph's advance, and `site::text_width` adds advances by code point (the C# `PlatformFonts.Width`).
- Tests: `tests/mathml.rs` (the C# MathMLTests: a tree of distinct nodes, a fraction and its bar, the dictionary's
  spacing at 14.4, 16, 18 and 10 px; Cambria Math's table), `math_operators::tests`, `compiler::mathml::tests`.
- Against LilyFrameDesktop at 6b85a640, its bundles' MATH props renumbered 48 to 49 as 7cbbc082 writes them (that commit
  changes the number alone): `lily-tests/mathml` and a second page
  (display and inline sums, integrals, products, stretched parentheses, braces, bars and angle brackets around
  fractions, a table and a radical, radicals nested and empty, accents, line thicknesses, displaystyle, scriptlevel,
  mathsize, lspace/rspace/form, mspace, mpadded, mmultiscripts, a :hover resizing its tokens, a media query) NODE,
  STAT and MDIA identical with `compile_site --like-csharp` (FLAGS bits 32 and 64 left out, as before: an `mphantom`
  is visibility: hidden). big-wikipedia-earth (its Hill radius) and big-wikipedia-ja-earth: every MathML node
  identical; both pages differed before this port and still do by what is not ported (font fallback runs by
  character, prop 47 text-overflow, a language's generic families on the Japanese page, FLAGS 32).

## Checked (at 5c1ef83f, lf-lily-emoji-sequences)

- A default ignorable takes no room whatever the font gives it (5c1ef83f): `truetype.rs` (both copies)
  `default_ignorable` and `advance`, the C# `TrueTypeMetrics.DefaultIgnorable` (Segoe UI Emoji's VS16 is 21.97 px wide).
- FrogLight: `lilyframe-host` `clusters` (the C# `LilyClusters`: emoji sequences as stand-ins of their shaped width,
  the engine's `font_shape_clusters` and `font_cluster_advance`, installed by `froglight/src/engine.rs`), `document.rs`
  `core_text` and the stand-ins' advances. The bundle keeps the leaves' own text: nothing of this is written to it.
- Tests: `lilyframe-host/tests/clusters.rs`.
- Against LilyFrameDesktop at 5c1ef83f merged with master 1dfc25fb (FROG_ENGINE: FrogEngine-CPP lf-emoji-sequences
  b77b3e1): a page of 32 sequences, typo-emoji, typo-cjk and the counter styles page NODE, STAT and MDIA identical.

## Checked before (with the C# host's 9c0e2153, `lf-lily-restyle-exact`)

- A restyle can give the page compiled in that state or at that width (`CompiledPage::set_restructures`, the C#
  Restructures; false by default here: the bundle writer's tree is the compiled page's, and the host's live states
  patch its nodes by their places, compiling the page again when a resize leaves boxes unapplied): boxes added are
  adopted, those gone taken out of the tree (`rearrange`, `rebased`; the C# Rearrange, Rebased), and an element whose
  box is another thing to its parent's (`outer_kind`) has its parent built again (`parents_built_again`): the spaces
  between list items inline-block, a button's content box, a hidden button's spaces. The tree then keeps the pass's
  nodes (unused ones with them) until a DOM change compacts it.
- Restructuring or not: children between elements paired skipping old boxes of another kind (`pair_between`); a
  field's text in the field's look and its colours followed (`field_rearranged` when its children change); what only a
  shown box has patched (address, tab order, control, gauge, options, shadows, line break, cursor, selectable, a text
  leaf's pointer flags); `changes()` covers float, clear, writing mode, containment, line clamp, table and grid
  placement fields, margin-trim; a style differing only outside them taken; a ::before's or ::after's viewport units
  register its element (`generated`).
- `examples/restyle_props.rs`: each page of a sites folder compiled at 1000x700, resized (restructuring) through 390,
  768, 1280, 1920 and 1000 px, each node's record against the page compiled there. Conformance sites (171, big- left
  out): no tree differs; the records differ only in a hidden field keeping its field (33 nodes: its value kept, as a
  hidden input's). `compile_site --restructure` for one page and width.
- Tests: `tests/changing_boxes.rs` (9; the C# ChangingBoxesTests, 8).
- Hidden table parts get their anonymous boxes too (`build`: `anonymous_table_boxes` no longer only outside hidden
  subtrees; the C# host's de39bbcf): the core takes no table cell outside a row, shown or not. fx-media-queries under
  768 px (rows and cells blocks, thead hidden, its th still cells) was refused by the core compiled there, and resized
  to it. Test: `a_hidden_tables_cells_outside_a_row_get_their_anonymous_boxes`.

## Checked before (at e85a4016, lf-lily-font-fallback)

- Font fallback by character as Edge 158 picks it on Windows (e85a4016): `fallback.rs` (the C# `LilyFontFallback`:
  `FallbackRequest`, `FallbackRun`, `script_of`, `generic`, `standard`; the engine's `font_fallback_runs`, installed by
  FrogLight from its Engine.dll, else loaded from `FROG_ENGINE`; `CompileOptions::font_fallback`, set by
  `desktop_options`), `Computed::lang` (inherited, the element's lang or xml:lang), `family_of` by the language's
  script, `font_group`, `fallback_runs`, `fallback_face`, `width_of` (a marker measured run by run), `text_leaf_split`
  (a "#text-runs" inline box of no strut holding a leaf a run; an editable field's value in one leaf). `site.rs`: a
  collection's faces (.ttc, .otc) each as "path#index" (`collection_faces`), widths by code point; `truetype.rs` (both
  copies): `split_face`, `parse_face`.
- FrogLight: `froglight/src/engine.rs` installs `font_fallback_runs`; `lilyframe-host` `document.rs` (`text_key`: a run
  of an explicit line height keyed "face\u{1}element face", its element's metrics; glyphs beyond the BMP),
  `view.rs` (astral glyphs drawn).
- Tests: `tests/font_fallback.rs` (the C# FontFallbackTests).
- Against LilyFrameDesktop at e85a4016 (FROG_ENGINE: FrogEngine-CPP lf-font-fallback f276ccd): the counter styles
  page, typo-cjk and typo-emoji NODE, STAT and MDIA identical; big-wikipedia-ja-earth differs by FLAGS bit 32 alone
  (1,750 nodes, `no_pointer`, the known Rust-only output).

## Checked before (at 4469254f)

- text-overflow (6453d461, ccb989f2): not inherited, clip or ellipsis (another value invalid); `node.text_overflow` on a
  block container that clips its overflow (not inline, not contents); TEXT_OVERFLOW 47 (46 is BLEND), no payload, after
  BACKGROUND_CLIP; restyles carry it; no longer an ignored property.
- srcset chosen again on resize (84973f1a): an image whose choice follows the viewport (a source's media, width
  descriptors) is recorded with the viewport-dependent elements (`chosen_by_viewport`); restyles patch a replaced
  element's natural size; sizes' viewport units no longer mark the element on their own.
- `lily/unified` 299712d merged (date inputs with Edge's own icons and Chromium's widths, 900a6f25).
- Tests: `tests/text_overflow.rs` (the C# TextOverflowTests), `tests/picture.rs` (a resize chooses again).
- Against LilyFrameDesktop at 4469254f: an ellipsis page, the external-link page, orig-forms-complex and html5-test-page
  (date inputs) and every earlier page NODE, STAT and MDIA identical (the usual exceptions); WPT 15,208 identical, none
  differs.

## Checked before (at 349dd915, lf-lily-clip-backdrop)

- srcset with width descriptors and sizes (324aa4bc): `image_choice` (a <picture>'s source, else the img's srcset with
  its src a 1x candidate where it counts, else its src), `srcset_candidates` (HTML's parser: w, x, h), `source_size` and
  `size_length` (px, vw, vh, vmin, vmax, em, rem; 100vw without), Chromium's SelectionLogic at a scale of 1; the
  natural size the file's over the chosen density.
- clip-path shapes (9f49e900): `clip_path.rs`, the C# LilyClipPath (polygon, circle, ellipse, inset, xywh, rect, path),
  `resolve_shape_units` (the C# ShapeLengthUnits regex); CLIP_PATH 44 before FILTER.
- backdrop-filter and -webkit-backdrop-filter (db85b9ba): `node.backdrop`, a fill marker on a transparent box, BACKDROP 45
  after the filter's props (the steps writer shared with FILTER_STEPS).
- mix-blend-mode (75fb4adb, 41466609, 349dd915): BLEND 46 after BACKDROP, on pseudo-elements too.
- Tests: `tests/clip_backdrop_blend.rs` (the C# ClipPathTests, BackdropFilterTests, MixBlendModeTests), `tests/picture.rs`.
- Against LilyFrameDesktop at 349dd915: lily-tests clippath, backdrop and blend, fx-clip-mask, orig-portfolio-masonry,
  tw3-ecommerce, tw3-saas-landing and every earlier page NODE, STAT and MDIA identical (the two big pages' STAT and
  h5up-stellar's icons as before; lily/unified's FrogLight-only outputs left out); WPT 15,208 identical, none differs.

## Checked before (at 72060ac9)

- @counter-style (72060ac9): `Rule::CounterStyle`, `Cascade::counter_styles` (the last of a name wins, in its place;
  none, decimal, disc and the CSS-wide keywords passed over); `compiler/counter_styles.rs` as the C#
  HtmlCssCompiler.CounterStyles (`represent`: the page's rule, else cjk-decimal, else the predefined styles; systems
  cyclic, fixed, symbolic, alphabetic, numeric, additive, extends; symbols, additive-symbols, negative, prefix, suffix,
  range, pad, fallback). A marker is prefix + representation + suffix, counter() the representation alone. pad counts
  text elements as characters, a combining mark with the one before it (.NET's StringInfo also joins other clusters).
- content: a token ends at a string outside its parentheses; content: url() in ::before and ::after is an inline-block of
  the image's natural size among the generated text ("::before image", its picture its background).
- `lily/unified` d34cfaf merged (date and time inputs, the core's N1 fixes).
- Tests: `tests/counter_styles.rs` (the C# CounterStyleTests, and content: url()).
- Against LilyFrameDesktop at 72060ac9: a counters page (every system, a negative sign, a style named in another case,
  counter() in a custom style, Wikipedia's " ("counter(list-item)"\a0 ", a breadcrumb of url() chevrons, a clearfix
  with an image), orig-forms-complex (date inputs) and every earlier page NODE, STAT and MDIA identical (the two big
  pages' STAT and h5up-stellar's icons as before; lily/unified's FrogLight-only outputs left out); WPT 15,208 identical,
  none differs.

## Checked before (at d3979b61)

- The canvas (d3979b61, CSS Backgrounds 3 §2.11): the root element's background, or the body's when the root's is none
  (`Compilation::viewport`: a colour that is not the fill marker, or images). Its colour is the viewport's (never the
  marker); its images move to the root element (its fill the marker); `viewport_inputs` keep the background (a
  structure patch fails when it changed), and restyles and structure patches keep a canvas node's images in place.
- An inline svg with a view box alone and an auto size: width stretch, its ratio, a natural size of 0 by 0; every outer
  svg counts as sized.
- The font shorthand's size and line height may be calc(), clamp(), min() or max() (`math_function_end`); the line
  height is taken only when the family can follow it, as the regex backtracks.
- Tests: `tests/root_background_and_svg.rs` (the C# RootBackgroundTests and InlineSvgSizeTests).
- Against LilyFrameDesktop at d3979b61: body and html gradient pages, a short page repeating a vertical gradient,
  view-box svgs (block, inline-block, flex, grid, absolute, table, float), font math, tw2-landing-page, h5up-stellar,
  sb-admin2-login, orig-error-404, mdl-dashboard and every earlier page NODE, STAT and MDIA identical (the two big
  pages' STAT as before; lily/unified's FrogLight-only outputs left out, as at 8df79e55), except h5up-stellar's icons:
  'Font Awesome 5 Free' here, Times New Roman in C# (as before this change). WPT 15,202 identical, none differs.

## Checked before (with the C# host's 9cdf4e0b and 5e2e2055, `lf-lily-unapplied`)

- A restyle's children paired, not zipped (`compiler/states.rs` `pair_children`, `pair_between`, `withdraw`; the C#
  PairChildren, PairBetween, Withdraw): an element's node by its element (`key_of_old`, `key_of_fresh` of
  `structure.rs`), text and generated or anonymous boxes in order between elements; pairs patched, an old box with no
  pair taken out of the layout (display none, `withdrawn`; a field's own text never), a fresh one with none counted in
  `unapplied`. bootstrap-cheatsheet's h2 text is 32 px from 1200 px (it kept 30.2 px: the h2 gains a ::before there).
- An element whose display: none above it came or went builds what is under it again both ways (`build`:
  `hidden_elements.contains(&element) != hidden`, as before 43ee119, now the C# host's too): a navbar's collapsed items
  hidden as the page compiled at that width builds them, shown again as at rest, whatever widths came before.
- Counters noted at each element and its ::after while the page is first built (`counters_at_place`; the C#
  CountersAt), a rebuild starting from them: big-wikipedia-earth's cite notes and list items no longer count on at each
  restyle.
- Tests: `tests/changing_boxes.rs` (the C# ChangingBoxesTests).
- Against LilyFrameDesktop at a1e6cc76 with the same fix (this machine): a test page of both defects and bs5-album
  identical (NODE, STAT, MDIA) before and after; on pages that already differ here (html5-test-page,
  bootstrap-cheatsheet, agency, bulma-admin) the differences are the same before and after.

## Checked before (at 8df79e55)

- <picture> and srcset (c3bb5009): a <picture> is an inline box around its img, no longer a replaced element (nor
  reported); the img's address, for its natural size and its picture, is `Compilation::image_source`: in a <picture>,
  the first <source> before it whose media holds and whose type is decoded (WebP, AVIF, JPEG XL, HEIC passed over), by
  its srcset (a .webp, .avif or .jxl candidate passed over); else its src (trimmed); else its own srcset
  (`srcset_candidate`: the 1x candidate, else the first; a data: URL whole).
- `lily/unified` df369b7 merged: text-decoration-style (DECORATION_STYLE 43, written after TEXT_SHADOW 42 as the C#
  writes them) and the rounded borders of several colours (7c2d2d9a, a1e6cc76).
- Tests: `tests/picture.rs` (the C# PictureTests, and srcset candidates).
- Against LilyFrameDesktop at 8df79e55 (lf-lily-unified: c3bb5009, paint-styles, bundle speed): a picture page (media
  sources, AVIF/WebP passed over, srcset in x and w, an empty src, SVG sources, an inline picture), a decoration styles
  page, fx-media-queries, media-images, media-svg and every earlier page NODE, STAT and MDIA identical (the two big
  pages' STAT as before); WPT 15,171 pages identical, none differs. All this with three outputs of \`lily/unified\`
  the C# writer does not have left out: FLAGS bit 32 (\`no_pointer\`, 929c201) and bit 64 (\`page_look\`, 82577ac), and a
  canvas's fill marker (dfdc8af). With them, 19 pages and 133 WPT pages differ by those alone (pointer-events: none,
  visibility: hidden, appearance: none, canvas).

## Checked before (at f0f72ca6)

- Gradients dithered as Edge's GPU raster dithers them (4baaf022, a host's raster; the bundle unchanged):
  `Gradient::render_dithered` (`resolve_all` keeps the stops premultiplied, a hint's mixed as floats; `Ramp` as the
  C# Ramp, positions rounded ties-even to 1e-9), `raster_tiles`, `tile_coordinate`, `next_tile`, `dither_phase` and
  `dither_indices` (the C# LilyImagePainter.Phase and LilyGradient.Dither), `dither_at` (Skia's make_dither_lut).
- Tests: `tests/gradient_dither.rs` (the C# LilyGradientTests' three, on Edge's pixels, and the tiles and table).
- Against LilyFrameDesktop at f0f72ca6, hidden captures (bundle and `--site`): a dither page (ramps fast and slow,
  angled, three stops, a hint, radial, conic, translucent, repeated tiles, repeating stripes, a gradient 700 px tall
  across the tiles) 100 % at 1000×600 and 1000×1200, 99.99 % scrolled 650 (50 px of the scrollbar's thumb, as before);
  lily-tests gradients 100 %; fx-gradients-backgrounds scrolled 1500 100 %. The corpus at 1000×1000 as close dithered
  as not (fx-gradients-backgrounds 76.5 %, sb-grayscale 99.89 %, orig-pricing 94.7 %: rounded boxes with a box-shadow).
## Checked before (at ef0ca364)

- text-shadow (bc2aa088, b9074c47, d1c4ea8b): inherited, posed on each text leaf (`TextStyle::shadow`, a `NodeFilter` of
  text shadow steps: offset, standard deviation half the blur radius, the colour or the text's, faded as the text, the
  transparent ones left out); compared by states with what children inherit; bundle prop TEXT_SHADOW (42) after
  DECORATION_RGBA. `FilterOpKind::TextShadow` (4) and the reach of text shadows next to one another (the farthest).
- text-transform: capitalize (59e1c552): each word's first letter in upper case (punctuation passed over, a digit first
  leaving the word); "list-item markers" not reported for a list item in visibility: hidden.
- ::first-letter (c3519fa1): the first letter of the first line (the leading punctuation and its marks with it) in a box
  of its own, "::first-letter", styled by the element's rules (`Compilation::first_letter`, before the marker is placed):
  inline unless floated, a float before the outermost inline box holding it; "::first-letter styles" no longer reported.
  Characters classed as .NET 10 classes them (`unicode_classes`, generated from char.IsPunctuation, IsLetterOrDigit,
  IsLetter, IsDigit and the combining marks).
- File inputs (ef0ca364): the platform's button ("::file-selector-button") 4 px before its text, both in the interface's
  language (`site::ui_language`: French, German, Spanish, English), side by side on their baseline; the UA sheet's rule.
- Tests: `tests/text_effects.rs` (TextShadowTests, TextTransformTests, FirstLetterTests).
- Against LilyFrameDesktop at ef0ca364: a text effects page (drop caps, capitalize, sharp, soft and stacked shadows) and
  the corpus's pages NODE, STAT and MDIA identical (the two big pages' STAT as before); WPT 15,170 pages identical, none
  differs (380 more compiled on both sides: ::first-letter is drawn).

## Checked before (at 63d40d8b)

- CSS filter's steps (d44241af, 11e49de4): `filter::Filter` keeps its steps left to right (colour matrices next to one
  another one, blur() its standard deviation, drop-shadow() its offset, standard deviation and colour, before or after
  its lengths), lengths in the element's units (`Compilation::units`), `drawn` when it lists a function the view draws;
  the node's `filter` a `NodeFilter` (FrogUI's UIFilter: identity matrices and blurs of 0 dropped, matrices merged;
  currentcolor the element's colour; an empty one for brightness(1) or opacity() alone). Bundle: FILTER (37) the colour
  matrices multiplied when there is one, FILTER_STEPS (40) when the filter has a blur or a shadow. "filter: blur()" and
  "filter: drop-shadow()" no longer reported.
- list-style-image (1cd87641): inherited, from the longhand or the shorthand's url() (the shorthand without one clears
  it); the marker is the picture at its natural size (`resolve_image`, `image_size`) as a background image, 7 px before
  the content edge outside, 7 px before the text inside; list-style without a type is disc. No longer reported.
- clip-path that leaves nothing (9f85adda): inset() whose percentages leave no width or height, a polygon whose points
  are one: the group opacity 0 (`clip_path_empty`); other shapes reported "clip-path".
- background-clip: text (3fd9d1de): BACKGROUND_CLIP 3, no longer reported; -webkit-text-fill-color (inherited) over the
  colour for a text leaf; transparent text in a text-clipped element an alpha of 1, the mask's.
- mask-image (188d523e, ahead of its relay): mask-image, -webkit-mask-image, mask-size, -position, -repeat and the mask
  shorthands' first layer give the node its `mask` (an image, from its border box); bundle prop MASK (41).
- Tests: `filter.rs`'s and `tests/filter.rs` (the C# FilterTests), `tests/background_clip.rs`,
  `tests/clip_path_and_list_image.rs` (ClipPathTests, list-style-image, MaskTests).
- Against LilyFrameDesktop at 63d40d8b: a blur and drop-shadow page, an effects page (clip-path, list-style-image, background-clip: text,
  -webkit-text-fill-color, masks) and the corpus's other pages, lily-tests layerblur and textshadow included, NODE, STAT
  and MDIA identical (the two big pages' STAT as before); WPT 14,790 pages identical, none differs.

## Checked before (at 529e75d5)

- What the core asked of the host (529e75d5): a line height given as a length is sent with LF_UI_LINE_HEIGHT_LENGTH
  (the box's and the text leaf's `line_height_unit`; the host sends ratio × size); border widths snapped as Edge at a
  device pixel ratio of 1 (≤ 0 is 0, under 1 is 1, more floored); an absolute or fixed box that was inline or
  inline-block goes as inline-block (before blockification); justify-content left and right in a right-to-left row
  (left the end, right the start; right the start in a vertical writing mode), justify-items' and justify-self's left
  and right against the container's direction (`justify_items_side`, `justify_self_side`; start in a vertical writing
  mode, safe kept). Tests: `tests/core_requests.rs`.
- Against LilyFrameDesktop at 529e75d5, both on the core of lily/unified cf042cc: the corpus's 65 pages NODE, STAT and MDIA identical (the two big pages' STAT as before); WPT 14,790 pages
  identical, none differs.

## Checked before (at e44dbf9b)

- Arabic shaping (365e63fc): a text leaf's text goes through `arabic::shape` first (before text-transform): with a
  character of U+0600-U+06FF, each letter takes its presentation form (Forms-B, Forms-A for the Persian and Urdu
  letters), isolated, final, initial or medial as it joins its neighbours (the transparent marks skipped; tatweel and ZWJ
  join both ways), lam then alef their ligature (final when the lam joins the letter before; the marks between kept
  after it). Other text unchanged (borrowed); fields untouched; still in logical order. Tests: `arabic.rs`'s (the C#
  ArabicShapingTests' cases), `tests/text_decoration.rs` (a compiled Arabic text).
- Text decorations (e44dbf9b): overline and line-through propagate as underline (Computed's `overline_own`,
  `overline_inherited`, `line_through_own`, `line_through_inherited`, compared by states with underline), no longer
  reported; text-decoration-color and its -webkit- alias are paint (`decoration_color`, None for currentcolor; the
  shorthand takes its colour or currentcolor); `decoration_inherited_rgba` the decorating box's colour; a text leaf's
  `TextStyle::{overline, line_through, decoration_rgba}` (its own lines' colour, else the inherited one, faded as its
  text; 0 when it is the text's). Bundle: the text style's line byte bits (1 under, 2 over, 4 through), prop
  DECORATION_RGBA (39) after TEXT_STYLE when not 0. Tests: `tests/text_decoration.rs` (the C# TextDecorationTests).
- Against LilyFrameDesktop at e44dbf9b: a text decoration page (the three lines in Arial, Times New Roman, Segoe UI and Georgia from 14 to 32 px,
  colours, the -webkit- shorthand, a decorated box's colour over a span, opacity, links, a :hover), an Arabic page
  (Arabic, Persian, Urdu, lam-alef, marks, mixed text) and the corpus's 63 other pages NODE, STAT and MDIA identical (the
  two big pages' STAT as before); WPT 14,790 pages identical, none differs.

## Checked before (at cb1285f7)

- List markers (CSS Lists 3, as Chromium lays out ::marker): a list item's marker compiled into its first line, a node
  named "::marker", not selectable. disc, circle and square are shapes: an inline-block (offset + 1) / 2 wide, offset
  two thirds of the face's rounded ascent (`CompileOptions::font_ascent`, the site's from the face's file,
  `site::font_ascent`; else 0.9 em), outside offset + 7 before the content edge and of no advance, its bottom margin on
  the baseline; a circle a ring of 1 px, its margins half a pixel out. Numbers in their counter style with ". ", a quoted
  type and a ::marker content as text, ending at the content edge outside; inside, the first box of the line (a shape
  then offset + 13 wide with its margins). ::marker declarations over the item's (colour, font); content none drops it.
  The list-item counter: ol, ul, menu and dir reset it (start, reversed: their li children's count, a step of -1), unless
  their counter-reset names it; a list item steps it unless its counter-increment names it; li value sets it in an ol.
  `place_marker`: before the first in-flow box of the item, or of its first block (li > p, a nested list), the spaces
  at the line's start out of its first text; a flex, grid, table or replaced box first is reported ("list-item markers
  (the item's first line is not in its lines)"), an unknown type too ("list-style-type: name"). list-style,
  list-style-type and list-style-position are paint (the type keeps a string's case and spaces); the UA sheet's list
  types (nested circle and square, the type attributes). "::marker content" no longer refused.
  Tests: `tests/list_markers.rs` (the C# ListMarkerTests' compiled boxes).
- Against LilyFrameDesktop at cb1285f7: a lists page (discs at three sizes and two faces, nested circles and squares,
  ol start, reversed and value, the type attributes, ::marker colour and content, a string type, inside, the shorthand,
  none, li > p, an empty item, a flex first, rtl) and the corpus's 61 other pages NODE, STAT and MDIA identical (the
  two big pages' STAT differing as before: `--states off` against `--no-states`); WPT 14,790 pages identical, none
  differs (35 more compiled on both sides: list-style-position is no longer refused).

## Checked before (at 89a4d633)

- background-clip and -webkit-background-clip are paint: the bottom layer's value (border-box, padding-box,
  content-box, text; another invalid, the earlier declaration standing; the wide keywords inherit, else none); the
  background shorthand's bottom layer's box keywords (one the origin and the clip, two the origin then the clip, none
  back to border-box); text not drawn ("background-clip: text"), as border-box. The node's `background_clip` (0, 1, 2),
  copied by states with the filter; the record's BACKGROUND_CLIP (38), a byte unless border-box, right before FILTER.
  Tests: `tests/background_clip.rs` (the C# BackgroundClipTests).
- Against LilyFrameDesktop at 89a4d633: a background-clip page (padding-box, content-box, the shorthand, rounded
  corners, a thick border, images, a percentage padding, text, a :hover, carousel indicators), bs5-carousel,
  bootstrap-cheatsheet, bs5-product and bs5-checkout NODE, STAT and MDIA identical.

## Checked before (at 5e096178)

- CSS filter (`filter.rs`): not inherited; the wide keywords and none no filter; an invalid list (an unknown function,
  a negative amount, a length for an amount, an angle without unit but 0, an unclosed parenthesis) an invalid
  declaration. invert, brightness, contrast, grayscale, sepia, saturate and hue-rotate one 3×4 matrix, left to right,
  Filter Effects 1 §13's, in single precision as FrogUI's (an identity none); opacity() multiplied into the group
  opacity; blur(), drop-shadow() and url() not drawn ("filter: blur()", distinct, joined by ", "). The node's `filter`;
  states copy it at once. Record: FILTER (37), twelve f32, right after GROUP_OPACITY (format 13). Tests: `filter::tests`
  and `tests/filter.rs` (the C# FilterTests).
- Against LilyFrameDesktop at 5e096178: a filter page (every colour function, chains through var(), opacity(), blur
  and drop-shadow, an invalid list, none, a :hover, nested filters, a translucent filtered layer of overlapping boxes),
  fx-filters-shadows, bootstrap-cheatsheet, bs5-modals and bs5-album NODE, STAT and MDIA identical.

## Checked before (at b09b54a9 and 41f7bb51)

- A font shorthand with a var() is no longer dropped: `expand` keeps it whole; `apply_declarations` splits it right
  after the custom properties (`compute::font_longhands`, shared with `expand`), in its place in the cascade, so a
  longhand after it still wins; `apply` splits one it is given; invalid at computed-value time, it is unset. Logical
  corner radii (`border-start-start-radius`…) are their physical corners, rtl swapping them. Tests:
  `tests/font_shorthand_var.rs` (the C# FontShorthandVarTests).
- Against LilyFrameDesktop at 41f7bb51: a page of logical radii (ltr, rtl, vertical-rl) and font shorthands with var(),
  fx-variables-colors, orig-chat, orig-docs-code, orig-blog-longread, bulma-admin and bulma-kanban NODE, STAT and MDIA
  identical.

## Checked before (at 3b967bbd)

- The browser's sheet (`ua.rs`) has HTML §15.3.5's `[dir]:dir(ltr), bdi:dir(ltr) { direction: ltr }` and the rtl rule:
  dir="rtl" gives direction: rtl, not only :dir() selectors. `text-align: -webkit-match-parent` takes the parent's
  alignment, its start and end in the parent's direction. `-webkit-text-decoration` and `-webkit-text-decoration-line`
  read as `text-decoration(-line)`, the four prefixed properties ignored for layout. Tests: `tests/direction.rs` (the
  C# HtmlCssBestEffortTests' two cases).
- Against LilyFrameDesktop at 3b967bbd: typo-rtl, bs5-album-rtl, bs5-blog-rtl, bs5-cheatsheet-rtl and bs5-checkout-rtl
  NODE, STAT and MDIA identical; bs5-dashboard-rtl's MDIA differs as bs5-dashboard's (the mobile buttons shown again
  under 768 px, the C# host's to fix).

## Checked before (at b233c516)

- `compiler::compute::inline_svg` resolves `var()` in an inline svg's attributes and its CSS fill with the svg's custom
  properties (the C# InlineSvg's `Resolved`, 0e5a24f9); "not drawn: inline <svg> pictures" is no longer noted (b233c516).
  Tests: `tests/inline_svg.rs` (the C# InlineSvgTests' compiler cases).
- Against LilyFrameDesktop at b233c516: bs5-carousel, bs4-album, bs5-album, bs5-album-rtl, bs5-masonry and bs5-blog
  NODE, STAT and MDIA identical.

## Checked before (at 497f28bf)

- An installed family's weights matched as DirectWrite does on Windows (`CompileOptions::weight_matching`,
  `WeightMatching::DirectWrite` by default there, `Css` elsewhere): the nearest weight, on a tie the lighter below 400
  and the heavier from it (Segoe UI 500 is Semibold, 750 Bold). Tests: the C# FontWeightTests' cases
  (`tests/font_weight.rs`).
- Against LilyFrameDesktop at 497f28bf: a page of Segoe UI's weights from 1 to 1000 (system-ui, Arial and Georgia
  between their faces), bootstrap-cheatsheet, bs5-checkout and bs5-pricing NODE, STAT and MDIA identical.
- bs5-dashboard's MDIA differs, NODE and STAT identical: its navbar's mobile buttons (under `d-md-none`, built hidden at
  1000 px) shown again under 768 px are built again here (their strut, their icons' size), where the C# host's width
  pass keeps the hidden nodes (LilyFrameDesktop compiled at 1000 px and narrowed to 600 px loses them; compiled at 600
  px it has them). The C# host's to fix (rebuild what is under an element shown again, as `build` does here).

## Checked before (at 500e0526, lf-lily-unified 1f8a37c9)

- Character references as the HTML Standard reads them (`html::decode`, `decode_with` for attributes; §13.2.5.72-80):
  the longest name of WHATWG's table, legacy names without their semicolon except in an attribute before a letter, a
  digit or `=`, numbers with an optional semicolon, Windows-1252's characters for 0x80-0x9F, U+FFFD for 0, surrogates
  and past U+10FFFF. Tests: the C# HtmlCharacterReferenceTests' 18 cases (`html::tests`).
- Against LilyFrameDesktop at 1f8a37c9: a character reference page (names old and new, legacy ones in text and in
  attributes, numbers, astral and invisible characters, a selector naming an attribute with one) and bs5-masonry
  (`&lcub;`, `&rcub;`) NODE, STAT and MDIA identical.

## Checked before (at a7577b4c, lf-lily-unified a3397ec2)

- XHTML (`.xht`, `.xhtml`: `site::is_xhtml`, a file iframe too, a srcdoc never) read as XML (`xhtml.rs`): the tree as
  written, `/>` closing any element, a style's or script's text its character data (entities decoded, CDATA as
  written, comments out), attribute values normalized; elements outside XHTML, SVG and MathML foreign (`Element::tag`
  `{ns}local`, `local_name`, `namespace`): type selectors, the rule index and the ancestor filter read the local name,
  the browser's stylesheet and the style attribute skip them; a pre's first line break kept. Tables: a display: none
  child no longer ends a run of anonymous cells or rows, text directly in a table, row or row group collapsed as in a
  line. Tests: `xhtml::tests` (3).
- Against LilyFrameDesktop at a3397ec2: an XHTML test page (a doctype with an internal subset, entities and CDATA in
  style sheets, an XML comment in one, a foreign element with a style attribute, one in no namespace, prefixed SVG, an
  empty div that does not close its paragraph, a script between two cells, text in a table, a pre's first line break,
  normalized attributes) NODE, STAT and MDIA identical.

## Checked before (at 5c5d5bcb, document ABI 40)

- `UiStyle` at 936 bytes (`text_indent`, `word_spacing`, `font_kerning`, `text_reserved`). text-indent on every box
  (`compiler::build::text_indent_of`: points or a percentage, any sign; a calc() or a keyword refused), word-spacing on
  text leaves (`word_spacing_of`: pixels; a percentage refused), font-kerning inherited with its keywords valid, reset
  by the font shorthand, none on a leaf as `UiFontKerning::None`; a font size of 0 sent as it is (leaf and strut);
  states count the three under Content. Tests: `tests/text_spacing.rs`.
- Against LilyFrameDesktop at 3b738d28 (bundles with 936-byte styles): 15 sites, 19 lily-tests pages and a text
  spacing page (indents in px, em inherited, %, negative, calc; word spacing in px, em, negative, %, no-break spaces,
  pre; kerning none, normal, reset by font; font-size 0 between inline-blocks; a :hover changing all three) NODE, STAT
  and MDIA identical; the two big pages NODE identical.

## Checked before (at 1a33e6d0, document ABI 37)

- A rotation, a skew or a flip is drawn (no longer reported as drawn untransformed); `lily-tests/rotate` NODE, STAT and
  MDIA identical.

## Checked before (at 421d29ed, document ABI 36)

- `LilyGradient.cs` is `gradient.rs` (read for the compiler, drawn by the host); `Backdrop` and `LayerImage` are
  `compiler::compute::backdrop` and `layer_image`. `StaticSite.cs`'s macOS fonts (PlatformFonts.ReadMac) are not ported:
  the Rust compiler reads Windows' fonts.
- `CssTransform.cs` is `compiler/transform.rs`; `LilyTransitions.cs` and `LilyAnimations.cs` are `motion.rs` for what
  the compiler builds (transition specs, timing functions, animation lists, keyframes computed as the element with
  their declarations over it) and `lilyframe_host::motion` for the runners.
- The 7 sites, iframe, media-video-iframe and iframe-dynamic: NODE, STAT and MDIA identical; the two big pages NODE
  identical; `lily-tests/transforms`, `transitions` and `animations` NODE, STAT and MDIA identical.
- WPT: CSS2 8,165, css-flexbox 1,191, css-grid 2,067, css-tables 192, css-overflow 664, css-sizing 636, css-display 294
  tests identical (13,209: 26 more compiled with their transforms), none differs.

## Checked before (at a8137a7c, document ABI 33)

- The 7 sites, iframe, media-video-iframe and iframe-dynamic: NODE, STAT and MDIA identical; big-bootstrap-docs-navbar
  and big-wikipedia-earth NODE identical (their oracles are written without states: the C# writes empty state maps a
  node each, this port none).
- WPT: CSS2 8,165, css-flexbox 1,189, css-grid 2,066, css-tables 192, css-overflow 641, css-sizing 636, css-display
  294 tests identical (13,183), none differs.
- One more .NET trait: the C# shares equal styles while it compiles a page (`LilyNode.SharingStyles`), by .NET's
  equality, where -0.0 equals 0.0: a node whose style differs from an earlier one's only by a zero's sign carries the
  earlier one's. `compile_dom` does the same once the page is built (`UiStyle::zeroes_positive`, generated);
  `syntax/signed-numbers-002` needs it.

## Checked before (at 46cc14d1, document ABI 26)

- Sites: `cargo run --release --example compile_site -- <site> --oracle <bundle.lfb>`: the NODE section of states,
  borders, forms, tables, html5-test-page, agency and bootstrap-cheatsheet at 1000x1000 identical, byte for byte; their
  STAT sections identical too (every node hovered, pressed, focused from the keyboard and otherwise: 30, 79 and 520
  deltas on states, agency and bootstrap-cheatsheet), and their MDIA sections once unpacked (262 width ranges on agency
  and bootstrap-cheatsheet, sampled for their viewport units). The states of bootstrap-cheatsheet take 18-31 s here
  (the C# bundle writer 38-59 s in all), nearly all of it the 262 ranges' resizes.
- WPT: `examples/compile_wpt <wpt> css/<suite> <records>` against `LilyFrameConformance --wpt … --records <folder>`:
  CSS2 7,886, css-flexbox 1,042, css-grid 1,475, css-tables 184, css-overflow 564, css-sizing 602, css-display 291
  tests identical (12,044), none differs; the rest is compiled on neither side. big-bootstrap-docs-navbar (14,833
  nodes) and big-wikipedia-earth (26,913) identical too.
- What it took beyond the port: .NET's invariant casing (`casing.rs`, dumped from the runtime: simple mappings, no
  Turkish i), a negative zero kept (`-0pt` is -0px), File.ReadAllText's byte order marks.

## In memory (the Rust's own)

- A node's style is shared (`node::SharedStyle`, copied when a node writes it) and its rare parts (field, strut,
  outline, grid and placement, media, border sides, images, counter, natural size, gauge) are boxed: a `Node` is 536
  bytes, not 2,528. The computed values share their style the same way.
- A page kept for its states interns the styles of its nodes and of the computed values it keeps
  (`Tree::intern_styles`), and keeps no room it does not use (the computed values' table shrunk once the leaves are
  dropped, the viewport's node one more place in the tree). On big-wikipedia-earth (28,061 nodes, 6,239 computed values
  kept) what stays for the states is about 40 MB instead of about 100: the tree 16.5 MB, the computed values 12, the
  DOM 6, the cascade 4.5 (live heap, counted by a counting allocator). The records, and so every check above, are
  unchanged.
- The cascade's rule indexes and its invalidation index keep every name's list in one array (`cascade::Lists`), not
  a `Vec` a name; a rule keeps its selectors' text, its style sheet's name shared (diagnostics still name it
  `<sheet>: <selectors>`). VS Code's workbench sheet (13,431 entries) holds 1.95 MB less, its rule index 43 blocks
  instead of 4,274 (a counting allocator; `docs/electron-compat.md`, "The window's malloc"). The records are unchanged.

## Not ported yet

- An iframe's own page: its box is sized and filled as the C# does, and its `LilyIframe` (`node::Iframe`: src, the
  site's file or web address it names, srcdoc, name, title, scripts under a sandbox, scrolling="no", loading="lazy",
  data-lily-webview) written as the IFRAME record (tag 31, format 7: a byte of which strings and delays follow, a byte of
  flags, then them); its page is compiled by the host (`site::page_options` for its folder, `site::viewport_root_in`
  for its box: FrogLight's `lilyframe_host::frames`).
