# MOSS on both targets: native styles and styled pages

One typed `.moss` source drives two targets with the same meaning:

- **web**: `StaticHtmlEmitter.EmitPage` writes the HTML of a `Node` tree, each node carrying the atomic classes of
  its style, and one external stylesheet (base rules, then the atomic MOSS classes). The browser lays the page out
  with its own CSS ([web-emitter.md](web-emitter.md#styled-pages)).
- **native**: `NativeStyleResolver` gives every node the `LilyFrame.Layout.LayoutStyle` that `LayoutEngine` (L5) and
  the Rust core (`UiStyle` mirrors it field for field) lay out, plus the paint a host draws: background, border,
  radii, shadows, opacity, outline, text colour, font, line height, letter spacing, alignment, cursor, transitions.

"The same meaning" is a tested claim, not an intention: see [Evidence](#evidence).

## Where the code lives

`src/LilyFrame.Style.Native` (namespace `LilyFrame.Style.Native`) references `LilyFrame.Style` and
`LilyFrame.Layout`. It is a separate project so that each existing project keeps its single job, which the
architecture tests now enforce:

- `LilyFrame.Layout` references no LilyFrame assembly (`layout-standalone`): it is the native layout and the oracle
  the Rust core is ported from.
- `LilyFrame.Model` and `LilyFrame.Style` never reference the layout engine or this project
  (`style-without-layout`): the MOSS compiler, CSS emission and editor tooling do not carry a layout engine.
- `LilyFrame.Web` never references `LilyFrame.Layout`, this project or the Rust interop (`web-without-native`): on the
  web the browser does the layout (D3).

What both targets must agree on lives in `LilyFrame.Style.Page`, read by both: `PageDefaults` (the inherited values
above the root and the `rem` size), `NodeRoles` (how each node kind takes part in layout) and `PageBaseStylesheet`
(the web rules that give each role the defaults the native resolver uses). The native meaning of each registry
property is one table, `NativePropertyMap`, keyed by registry name; it is checked against `PropertyRegistry` when it
loads: a Tier 1 property without a mapping is a programming error, and a Tier 2 property never gets one.

LilyFrame still never references FrogEngine. A FrogEngine host (`LilyFrame.FrogEngine`, in its own repository)
references this project and `LilyFrame.Layout`, and draws what they produce.

## Host API

```csharp
using LilyFrame.Layout;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Web;

MossCompilation moss = MossCompiler.Compile(mossText, "app.moss");
Node page = /* a Node tree; each node references at most one style: node.WithStyles("card") */;

// (a) Web: HTML plus one external stylesheet, written by the host at StylesheetHref.
HtmlPageResult web = StaticHtmlEmitter.EmitPage(page, moss,
    new HtmlPageOptions("Events") { Language = "en", StylesheetHref = "styles.css" });
if (web.IsSuccess) { File.WriteAllText("index.html", web.Html!); File.WriteAllText("styles.css", web.Css!); }

// (b) Native: one NativeNode per model node at a viewport, with states from the host.
NativeViewport viewport = new NativeViewport(1280, 720);
NativeStyleTree tree = NativeStyleResolver.ResolveTree(moss, page, viewport, new NativeStyleOptions
{
    States = (node, path) => hovered == path ? NativeStates.Hover : NativeStates.None,
    ZeroAdvance = font => fonts.ZeroAdvance(font.FontFamily, font.FontSize, font.FontWeight), // for `ch`
});
if (tree.IsSuccess)
{
    NativeNode root = tree.Root!;              // root.Style.Layout, root.Style.Box, root.Style.Text, …
    LayoutNode layout = NativeLayoutTree.Build(tree, node => /* IContentMeasurer for text and images */ null);
    LayoutBox boxes = LayoutEngine.Calculate(layout, NativeLayoutTree.Constraints(viewport));
}
```

- `NativeStyleResolver.ResolveTree(MossCompilation, Node, NativeViewport, NativeStyleOptions?)` returns a
  `NativeStyleTree`: `Root` (a `NativeNode` tree parallel to the model: `Node`, `Path`, `Role`, `StyleName`, `Style`,
  `Children`) or, on any error, `Diagnostics` and no tree. A failed MOSS compilation returns its diagnostics.
- `NativeStyleResolver.ResolveStyle(ResolvedStyleSheet, string, NativeViewport, NativeStates, NativeStyleOptions?)`
  resolves one named style as the style of a root Box, for tools and tests.
- `NativeStyleResolver.ActiveDeclarations(...)` lists the declarations that apply at a width and state set, in
  precedence order.
- `NativeStyle` is `Layout` (`LayoutStyle`), `Box` (`NativeBoxPaint`), `Text` (`NativeTextStyle`, with
  `ToTextStyle()` for `ITextMeasurer`), `Cursor` and `Transitions`. `NativeColors.ToRgba` packs a colour as
  `UiStyle.Rgba` does.
- `NativeLayoutTree.Build` wraps the root in the page box (`NativeStyleResolver.PageBox`, id `page`); Box nodes keep
  their children, text blocks and images are measured leaves, inline runs have no layout node. Layout node ids are
  node paths (`$`, `$[0]`, `$[0][2]`).
- `NativeStyleOptions.Defaults` and `HtmlPageOptions.Defaults` must be the same `PageDefaults`.

## Semantics

### Order of declarations

The atomic CSS of `AtomicCssEmitter` has one class per declaration: base and breakpoint rules are one class
(specificity 0,1,0), state rules a class and a pseudo-class (0,2,0); base rules come first, then state rules outside
breakpoints, then each breakpoint's rules. The resolver applies a style's blocks in the order the browser ends up
with: base, the breakpoint containing the viewport width, the active states outside breakpoints (`:hover`, `:focus`,
`:active`, `:disabled`), then the same states inside the breakpoint; within a block, registry order. Each mapping
writes the native fields of the CSS longhands its CSS writes, so the last writer wins field by field, as in the
browser. Consequences that tests pin: `@medium:hover` beats `:disabled`; `outline` does not reset an earlier
`outline-offset`; in one block `ellipsis: true` beats `overflow` (the emitter orders that shared atom by the later
registry property, whichever style registered it first).

Breakpoints use `Breakpoint.Contains(width)`; the web uses the media query, whose upper bound is 0.02px below the
next breakpoint, so a fractional width in that gap is the only place the two differ. CSS media `width` and `vw`
include a classic scrollbar; the native viewport is whatever the host passes.

### Inheritance and defaults

What CSS inherits, MOSS inherits, on both targets: `fontFamily`, `fontSize`, `fontWeight`, `lineHeight`,
`letterSpacing`, `textAlign`, `color` and `cursor` (`PropertyRegistry.InheritedNames`), and the `white-space` part of
`ellipsis` (`NativeTextStyle.NoWrap`: a node inside a non-wrapping one does not wrap either; its `overflow` and
`text-overflow` parts are not inherited). Children inherit computed values, as in CSS: a letter spacing in `em` is
inherited as the length it computed to, a unitless line height as a factor, a length or percentage line height as
its computed size, and `normal` as `normal` (`NativeLineHeight.Normal`: the font's metrics resolve it where the text is
laid out, as Chromium on Windows does: ascent, descent and line gap at the size, each rounded, summed). Above the root (`NativeStyleResolver.PageStyle`, the web's `html` rule) the font and colour come
from `PageDefaults` (16px `sans-serif`, line height 1.2, weight 400, black) and the others from their CSS initial
values (`letter-spacing: normal`, `text-align: start`, `white-space: normal`, `cursor: auto`). A link's own cursor is
a pointer, which its runs inherit.

| Role (`NodeRoles`) | Kinds | Web (`PageBaseStylesheet`) | Native |
|---|---|---|---|
| Box | Box, List, ListItem, Divider | `div`, `ul`/`ol`, `li`, `hr`: `display: flex` | `Display.Flex` container |
| TextBlock | Text, Heading, Paragraph, Link (outside text) | `display: block` | measured leaf, `Display.Block` |
| InlineRun | Text, Link inside a text-bearing node | `display: inline` | a run of the parent's text, no box |
| Image | Image | `display: block` | measured leaf |

Every element loses its user-agent margin, padding, border, heading size and weight, list markers and link colour,
is `position: relative` (every native node is a containing block) and `box-sizing: content-box`. `body` is the page
box, a block without margin: the root fills its width unless sized, `margin: 0 auto` centres it, and its height fits
its content; natively `PageBox` is `Display.Block`. Links keep their underline and pointer cursor on both targets
(`NativeTextStyle.Underline`, also on runs inside a link). Other kinds (Row, Column, Button, inputs…) have no shared
mapping yet (`LF4001`).

### Units

| Unit | Native |
|---|---|
| `px` | points (CSS pixels) |
| `%` | stays a percentage in layout lengths (L5 resolves it as CSS: sizes against the containing block, padding and margins against its width, gaps against the content box); in `font-size` of the parent font; in `line-height` of the node's font; in gradient stops a fraction of the gradient line; in `radius` an error (`LF1204`) |
| `em` | the node's font size; in `font-size`, the parent's |
| `rem` | `PageDefaults.FontSize` (the web writes it on `html`) |
| `vw`, `vh` | the viewport passed to the resolver |
| `ch` | `NativeStyleOptions.ZeroAdvance` for the node's font (the parent's in `font-size`); without it, `LF1205` |
| `fr` | rejected at build time outside grid tracks (`LF1102`) |

### Property by property

| MOSS | CSS emitted | Native |
|---|---|---|
| `display`, `direction`, `wrap` | `display`, `flex-direction`, `flex-wrap` | `Layout.Display`, `Direction`, `Wrap` |
| `gap` | `gap` | `Layout.RowGap`, `ColumnGap` |
| `padding`, `margin` | same | `Layout.Padding`, `Margin` (physical edges) |
| `justify` | `justify-content` | `Layout.JustifyContent`; `start`/`end` swap under `row-reverse`/`column-reverse` |
| `align`, `alignSelf` | `align-items`, `align-self` | `Layout.AlignItems`, `AlignSelf`; `start`/`end` swap under the container's `wrap-reverse` |
| `grow`, `shrink`, `basis` | `flex-grow`, `flex-shrink`, `flex-basis` | `Layout.Grow`, `Shrink`, `Basis` |
| `width` … `maxHeight` | same; a max size of `auto` is emitted `none` | `Layout.Width` …; a max of `none` is `Auto` |
| `background` | `background` | `Box.Background`: a colour or a `linear-gradient` with fixed-up stops |
| `border` | `border` | `Layout.Border` widths (zero when the style is none, as CSS computes) and `Box.Border` style and colour |
| `radius` | `border-radius` | `Box.Radius` (the host scales overlapping radii down, as browsers do) |
| `shadow` | `box-shadow` | `Box.Shadows` |
| `opacity` | `opacity` | `Box.Opacity`, applied to the subtree as a group |
| `overflow` | `overflow` | `Layout.Overflow` (L5 uses it for automatic minimum sizes; the host clips) |
| `cursor` | `cursor` | `Cursor` (inherited) |
| `fontFamily`, `fontSize`, `fontWeight`, `lineHeight`, `color` | same | `Text.*` (inherited) |
| `letterSpacing`, `textAlign` | `letter-spacing`, `text-align` | `Text.LetterSpacing`, `Text.Align` (inherited; left-to-right: start is left) |
| `ellipsis` | `overflow: hidden; text-overflow; white-space` | `Layout.Overflow = Hidden`, `Text.Ellipsis`, `Text.NoWrap` (only `NoWrap` inherits) |
| `outline` | `outline` (and `outline-offset` when given) | `Box.Outline` |
| `transition` | `transition` | `Transitions` (MOSS target, CSS name, duration, easing, delay) |
| Tier 2: `transform`, `filter`, `backdropFilter`, `mixBlendMode`, `animation`, `grid`, `position` | as before | `LF1201` |

Named colours (`red`, `rebeccapurple`…) take their CSS Color 4 values; `currentColor` is the parent's colour in
`color` and the node's own colour elsewhere.

## Diagnostics

Errors only; any error means no tree. Style diagnostics point at the declaration in the `.moss` source; tree
diagnostics name the node path.

| Code | Meaning |
|---|---|
| `LF1201` | A Tier 2 (web-only) property in a style a node uses |
| `LF1202` | A property other than font, line height, colour, letter spacing, cursor or transition on an inline run |
| `LF1203` | `display: flex` on a text node (the web would wrap its text in an anonymous flex item) |
| `LF1204` | A value without a native equivalent: `baseline` alignment, a percentage radius, an absolute gradient stop, a run-time value (`var()`, `env()`, `calc()` left to the browser, `inherit`), the `display` and cursor keywords and the intrinsic sizes added for the web (`NativePropertyMap.ReportedKeywords`) |
| `LF1205` | `ch` without host font metrics |
| `LF1207` | A condition only a browser evaluates: a structural or attribute condition, a pseudo-element, an ancestor term (`when in …`), a `page` rule. Reported, not approximated; see [moss.md](moss.md#natively) |
| `LF1206` | Retired. It rejected vertical margins in block containers while native layout stacked them without collapsing; `LilyFrame.Layout` and the Rust core now collapse them as CSS 2.1 §8.3.1 does ([rust-ui-layout-conformance.md](rust-ui-layout-conformance.md)) |
| `LF4001` | A node kind outside the shared mapping |
| `LF4002` | A style name the sheet does not declare |
| `LF4003` | More than one style on a node (compose them with `extends`) |
| `LF4004` | A malformed tree, or more than 128 levels or 100,000 nodes |

The checks are static: a style is checked under every condition, not only the active ones, so a diagnostic never
appears or disappears with the pointer or the window width.

## Evidence

- `MossNativeConsistencyTests`: for every native-supported property, several sample values; the CSS the emitter
  writes goes through `CssOracle`, a browser-like cascade with computed values written independently of the
  resolver, and must equal the native result longhand by longhand, defaults included (read from the base
  stylesheet). Interaction cases cover start/end under reversal, em chains, currentColor, ellipsis against
  overflow, stroke shorthands and state against breakpoint precedence; 900 seeded random styles sharing atoms are
  checked at widths around every breakpoint under random states. Inheritance is checked twice: every registry
  property must be inherited exactly when the CSS properties it emits are (against a CSS list written in the test),
  and for each inherited property (and `ellipsis`'s `white-space`) 40 seeded chains of four to six nested nodes set,
  override or leave it at random levels, under states and breakpoints and changing font sizes, and every level must
  match. The sample table is keyed by the registry: a new property without samples, or a web-only property without
  its `LF1201` case, fails the suite.
- `MossLayoutParityTests`: 30 pages laid out natively from their MOSS styles and compared with Chromium boxes: the
  19 shared `flex.json` fixtures MOSS can express (padding, border, gaps, grow/shrink/basis, min/max, wrap,
  alignment, auto margins, percentages, block margin collapsing), and `Fixtures/moss-parity.json` (units,
  breakpoints, the page box, user-agent resets, ellipsis, start/end, block stacking, max `auto`, and two text pages: a panel whose `text-align: center`
  reaches text two levels down, and rows whose inherited `letter-spacing` and non-wrapping `white-space` decide the
  width and line count of their text). Text pages record the advance of their monospace font (Courier New) so that
  the test, playing the host, measures text as the browser does. `Fixtures/moss-parity.golden.json` holds the exact
  pages `EmitPage` writes for them.
- `tests/LilyFrame.Tests/moss-parity-oracle.mjs` loads those golden pages in a headless Chromium (HTML as written,
  stylesheet as an external link) and measures every box. Run with Edge 158 on Windows: 30 pages, 105 boxes, maximum
  error 0 px (native lands within 1/64 px, Chromium's layout unit, on the text pages and exactly elsewhere). Run it
  after regenerating the golden file:
  `CHROMIUM_PATH=/path/to/chromium node tests/LilyFrame.Tests/moss-parity-oracle.mjs`.

## On the Rust core

`src/LilyFrame.Style.Core` (namespace `LilyFrame.Style.Core`) turns a resolved page into one insert batch for the Rust
core's retained document (`RustUiDocument`, document ABI 9). It references `LilyFrame.Style.Native` and
`LilyFrame.UI.Interop`; the architecture tests keep the others apart: `LilyFrame.Style.Native` never references the
interop or the bridge (`native-style-without-core`), `LilyFrame.Web` none of them (`web-without-native`), and
`LilyFrame.UI.Interop` no LilyFrame assembly (`interop-without-moss`).

```csharp
using LilyFrame.Style.Core;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.UI.Interop;

MossCompilation moss = MossCompiler.Compile(mossText, "app.moss");
NativeViewport viewport = new NativeViewport(1280, 720);
NativeStyleTree tree = NativeStyleResolver.ResolveTree(moss, page, viewport);

using RustUiDocument document = new RustUiDocument(libraryPath);
using RustTextEngine text = new RustTextEngine(libraryPath);
text.CreateFont(metrics, glyphs, out RustTextFont? inter);     // the host's font, as rust-ui-text.md describes
document.AddFont(inter ?? throw new InvalidOperationException("font refused"), out uint interNumber);

CoreBatch batch = NativeCoreBridge.BuildInsertBatch(tree, new CoreBridgeOptions
{
    Fonts = [new CoreFontFace("Inter", 400, interNumber), new CoreFontFace("Inter", 700, interBoldNumber)],
    ScrollbarWidth = 0,                                       // the platform's, when it has classic scrollbars
});
if (batch.IsSuccess)
{
    CoreDocumentMap map = batch.Apply(document, expectedRevision: 0, imageMeasurer);  // images by ContentKey
    map.TryGetId("$[0][2]", out UiNodeId id);                 // node path -> core identity
    map.TryGetNode(id, out CoreNodeEntry? entry);             // core identity -> NativeNode, path, content key
    foreach (CoreGap gap in batch.Gaps) { /* draw or handle what the core does not carry */ }
}
```

- `NativeCoreBridge.ToUiStyle(NativeStyle, scrollbarWidth)` maps every `LayoutStyle` field (the `Ui*` enumerations
  list L5's members in order, so they convert by number) and the paint the core draws: the background colour
  (`Rgba`; a gradient has none), the border colour (`BorderRgba`, the widths being the layout's), the corner radii
  (`Radii`) and the text colour (`TextRgba`). `PageBoxStyle(viewport)` is the page box at the viewport's width (the
  document lays its root out with no available size).
- `BuildInsertBatch` inserts the page box, then every node but inline runs in preorder. A text block is a text leaf:
  its text and its runs' text, its font size, its line height as a multiple of the font size (or `normal`) and its letter
  spacing, in the first of its families with a face of exactly its weight among `CoreBridgeOptions.Fonts` (no
  nearest-weight fallback, spec §4.4). An image is a measured leaf keyed by `CoreNodeEntry.ContentKey`, which the
  host sizes and paints (`UiPaintKind.Content`). Roles: Link, Heading, Text (Text and Paragraph), Image (not when
  decorative), List, ListItem, none for Box and Divider; a Link takes focus in tree order (tab index 0) and gets its
  `label`; an image gets its `alt`; `hidden` sets `UiAccess.Hidden`. Scroll containers reserve
  `CoreBridgeOptions.ScrollbarWidth` (0 by default, as `LayoutEngine`, which has no scrollbars, and the browser with
  overlay scrollbars).
- Fails closed: an error gives diagnostics and no operations. Values the core does not carry are listed in
  `CoreBatch.Gaps`, node by node, and summarized in `CoreBatch.Diagnostics` by field:

| Code | Severity | What |
|---|---|---|
| `LF4101` | error | Text the core sets differently: a run whose font, size, weight, line height, letter spacing or wrapping differ from its block's (since document ABI 11 a leaf carries `white-space: nowrap`, `text-align`, a line height of 0 and negative letter spacing) |
| `LF4102` | error | No registered face for a text leaf's families at its weight |
| `LF4103` | error | A Link inside text: no core node, so no focus and no role |
| `LF4104` | error | Deeper than the core's 128 levels, the page box included |
| `LF4110` | info, `HostDraws` | `outline`, `box-shadow`, a link's underline: the host draws them at the node's core box from `NativeNode.Style` |
| `LF4111` | info, `HostHandles` | `cursor`, `transition` |
| `LF4112` | warning, `NotCarried` | gradient backgrounds, dashed, dotted and double borders (stroked solid), `opacity`, scrolling (`overflow: scroll`/`auto` clip but do not scroll yet), `text-overflow` (the line is clipped, no ellipsis drawn), the colour of a run, a heading's level, the separator role |

### Numbers

`tests/LilyFrame.Style.Core.Tests` (outside the solution, like the interop tests: it loads the core) lays the 31
parity pages out with the release build of `lilyframe_ui` (document ABI 11) on Windows: all 31 through the core (the
nowrap page, refused with `LF4101` before ABI 11, included), every core box equal to `LayoutEngine`'s on the same
resolved tree (139 boxes, page boxes included, maximum difference 0 px) and to the box Chromium measured for the
emitted page (108 boxes, maximum difference 0.0098 px, under Chromium's 1/64 px unit; inline runs have no core box). The text pages use a monospace font of Courier New's advance
(1229/2048 em), which the core's text engine and the tests' host measurer set alike. A round trip through the core
reads back the fill and border colours, radii and widths, the text colour, font, size and glyph advances (letter
spacing included), the image's content key, the roles, focusability and names, and Tab moving focus to the link.

```sh
cargo build --release --offline --manifest-path native/lilyframe-ui/Cargo.toml
LILYFRAME_RUST_UI_LIBRARY=<absolute path to lilyframe_ui.dll/.so/.dylib> dotnet test tests/LilyFrame.Style.Core.Tests
```

## Not covered yet

Text is measured by the host: the resolver gives the font, size, weight, line height and letter spacing, but text
shaping, line breaking, baselines and rich-text runs are the host's (and not compared with the browser). Images are
measured leaves whose intrinsic sizing the host must make follow CSS replaced-element rules. On the web `:disabled`
only matches form controls, which the page emitter does not produce yet. Removing list markers can make some screen
readers (Safari VoiceOver) stop announcing a list. Several styles per node, Row/Column/Stack, controls, scrolling
and painting itself are future work.
