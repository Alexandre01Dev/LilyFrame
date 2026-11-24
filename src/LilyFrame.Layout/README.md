# LilyFrame.Layout

A deterministic, pure C# layout library for LilyFrame's native renderer. It has no dependency on LilyFrame.Model,
Skia, a window system, font packages, global state, or browser APIs. It does **not** claim complete CSS Flexbox
conformance. Inputs are resolved styles and an immutable tree; painting, clipping, hit-testing, cascade, and text
shaping belong to host layers.

## Basic use

```csharp
using LilyFrame.Layout;

LayoutNode card = new(new LayoutStyle {
    Direction = FlexDirection.Row,
    Wrap = FlexWrap.Wrap,
    ColumnGap = Length.Points(12),
    RowGap = Length.Points(8),
    Padding = EdgeLengths.All(Length.Points(16)),
    AlignItems = Align.Center,
}, [
    new LayoutNode(new LayoutStyle { Basis = Length.Percent(40), Grow = 1, MinWidth = Length.Zero }, id: "text"),
    new LayoutNode(new LayoutStyle { Width = Length.Points(48), Height = Length.Points(48) }, id: "icon"),
], id: "card");

LayoutBox result = LayoutEngine.Calculate(card, new LayoutConstraints(320, 640));
LayoutRect icon = result.Children[1].Bounds; // coordinates relative to the card's border-box origin
```

Sizes and gap, padding, border, inset, and margin lengths use points (1 CSS px = 0.75 points is a host
conversion choice; this library does not convert units). `Length.Percent(25)` means `25%`; a percentage is
unresolved when its containing dimension is indefinite and behaves as `auto` where appropriate. A resolved length is
in Chromium's layout unit, as the Rust core's: truncated to 1/64 point toward zero, a percentage taken in floats
(`Length.LayoutUnit`; `33.999` is `33.984375`). Percent padding
and margin, including vertical edges, resolve against the containing inline width, as in CSS. The default length
is `auto`. Width/height/basis/min/max use `BoxSizing`; results always report border-box dimensions. Physical
edges and horizontal LTR coordinates are used; x increases rightward and y downward.

`IContentMeasurer` is the intrinsic content seam for non-text and text leaves; a node with a measurer must be a
leaf. It receives max-content, min-content, exact, and at-most requests, and is re-invoked after flex sizing so a
host can wrap text at its final width. Implementations must be deterministic and return finite, nonnegative
content-box sizes. `ITextMeasurer` plus `TextContent` adapts a host text shaper (planned HarfBuzz integration)
without imposing a font dependency here. The engine is not thread-affine; the host controls any state in a
measurer.

`LayoutConstraints.Width` and `.Height` are containing-block references, not forced root dimensions. An auto
root fills a definite available width (minus root margins) and fits its content height; percentages on the root
can resolve against the supplied dimensions. A result's `Bounds` is relative to its parent's border-box origin;
`ContentBounds` is local to the node. `Margins` contains used values, including distributed auto margins.

## Implemented behavior

- Flex and simple block flow; row/column and reverse directions; stable `order`; no-wrap, wrap and wrap-reverse;
  row/column gaps; flex-start/end, center, space-between/around/evenly justification; align-items/self,
  align-content and stretch.
- Flex base / hypothetical main sizes; grow and scaled-shrink distribution; fractional flex-factor rules;
  min/max clamping and freeze-and-redistribute; content-based automatic main-axis minimum sizes and overflow
  exceptions; flex-basis and percentage resolution; wrapping from hypothetical sizes.
- Main/cross-axis auto margins (including negative cross overflow); definite/indefinite points, percent and
  auto width/height/min/max; content-box and border-box; padding and borders; negative margins; aspect ratio;
  deterministic intrinsic requests and final-width remeasurement.
- Relative offsets that do not affect flow; `Position.Static` (in flow, insets ignored, not a containing block);
  absolute positioning in the padding box of the nearest ancestor that is not static (or the root), insets,
  percentages, auto size/shrink-to-fit and two-inset sizing, and flex/block static positions measured in the
  parent (in a block container, where the box would have been in the flow); display:none.
- Block flow with vertical margin collapsing (CSS 2.1 §8.3.1): adjoining sibling margins, a box's top and bottom
  margins with its first and last child's (unless border, padding, a height or a scroll container separates
  them), and margins collapsing through empty boxes. As in Chromium, a minimum or maximum height that changes a
  box's height drops its last child's bottom margin (neither inside the box nor after it). The root, flex items,
  scroll containers and
  blocks with an `align-content` other than normal (`stretch`) start formatting contexts of their own; such an
  `align-content` moves the content as a whole within the free space (safe; distributed values fall back to start
  or center).

An optional shared fixture runner and dependency-free Chromium CDP oracle are in
`tests/LilyFrame.Layout.Tests/`. From the repository root:

```sh
dotnet build src/LilyFrame.Layout/LilyFrame.Layout.csproj -c Release
dotnet test tests/LilyFrame.Layout.Tests/LilyFrame.Layout.Tests.csproj
node tests/LilyFrame.Layout.Tests/oracle.mjs
```

The oracle requires Node 22+ and a local Chromium, Chrome, or Brave. Set `CHROMIUM_PATH` to select one. It uses
an isolated temporary browser profile, never a user's signed-in profile.

## Deliberate deviations and remaining work

- This is a useful L5 native baseline, **not all of CSS Flexbox §9**. It uses physical edges and horizontal LTR;
  writing modes, RTL/direction-sensitive margin resolution, floats, anonymous flex items, fragmentation, and
  browser-specific rounding are not modeled.
- Baseline alignment is approximated as cross-end alignment here. There is no font baseline/first-line baseline
  metric in the measurement contract yet, and no multi-baseline groups. (The Rust core aligns baselines; its
  random comparisons with this engine do not use baseline alignment.)
- Block flow has no floats, clearance, inline formatting or line boxes (text is a measured leaf). Intrinsic
  block sizes of block containers still add their children's margins without collapsing them.
- An absolute box without a positioned ancestor uses the root's padding box, not a viewport; relative boxes (the
  initial value) are containing blocks, as before. Static-position corner cases, direction-dependent
  overconstraint, and all CSS 10.1/10.3 details remain incomplete. Negative free space with absolute auto margins is a known
  fidelity debt.
- `Overflow` participates in flex automatic minimum-size behavior. Clipping, scroll containers, scrollbars,
  paint overflow, and hit-testing are not implemented here.
- Aspect ratio covers the common preferred/transferred-size path, transferred minimum and maximum sizes (the
  other axis's limits through the ratio bound an automatic size first), a block box's ratio height growing to
  fit its content, and the ratio giving an absolute box's height between four insets; not every
  replaced-element/content-box corner case, nor a ratio on a flex container sized by its content. Intrinsic measurement is only as faithful as the host's measurer. Percentages in indefinite
  dimensions use the documented auto-like fallback rather than a full browser layout dependency algorithm.
- Coordinates are doubles; there is no device-scale rounding. Grid is not implemented. Transforms, min/max
  content sizing edge cases, and full CSS Flexbox/Web Platform Test coverage remain future work.

The supplied Chromium run (Chrome 157 on macOS, Nov 2026) compared 27 shared fixtures / 80 boxes with 0.5 px
tolerance: **27 passed, 0 failed, max difference 0 px; 1 deliberate block-margin-collapse deviation skipped**.
Block margins now collapse, so that fixture is checked too: Edge 158 on Windows (Nov 2026) compared 36 shared
fixtures / 120 boxes: **36 passed, 0 failed, max difference 0 px, none skipped**.
The 96 native xUnit tests include the fixture table, sizing/measurement validation, alignment distribution,
flex freeze/re-distribution and 500 seeded grow/shrink conservation cases. Oracle agreement is limited to these
fixtures; it is not a claim of browser conformance.
