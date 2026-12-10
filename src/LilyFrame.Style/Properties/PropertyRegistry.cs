using System.Collections.Immutable;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Properties;

/// <summary>
/// The property registry: the single list of style properties LilyFrame supports. Everything else (the .moss
/// checker, CSS emission, the Studio property panel, the native renderer) reads it; nothing switches on property
/// names elsewhere.
/// <para>
/// Order matters: emission orders the rules of a block by it, so a property declared with one it overlaps wins when
/// it comes later. A part therefore comes after its whole (<c>margin-top</c> after <c>margin</c>,
/// <c>font-size</c> after <c>font</c>), and says so in <see cref="PropertyDefinition.Refines"/>.
/// </para>
/// </summary>
public static class PropertyRegistry
{
    private static readonly ImmutableArray<string> FLEX_ALIGN = ImmutableArray.Create(
        "flex-start", "flex-end", "center", "stretch", "baseline", "start", "end");

    /// <summary>Size keywords that depend on the content (CSS Sizing 3), extras of the size properties.</summary>
    private static readonly ImmutableArray<string> INTRINSIC_SIZES = ImmutableArray.Create(
        "max-content", "min-content", "fit-content");

    private static readonly string[] LINE_STYLES =
    {
        "none", "hidden", "solid", "dashed", "dotted", "double", "groove", "ridge", "inset", "outset",
    };

    private static readonly string[] OVERFLOW = { "visible", "hidden", "scroll", "auto", "clip" };

    private static readonly ImmutableArray<PropertyDefinition> ALL = Number(ImmutableArray.Create(
        Tier1("display", StyleValueKind.Keyword, Css("display"),
            "Box generation: flex or grid container, block, inline forms, contents, or none.",
            "flex", "block", "none", "inline-block", "inline-flex", "grid", "inline", "inline-grid", "contents"),
        Tier1("direction", StyleValueKind.Keyword, Css("flex-direction"), "Main axis of a flex container.",
            "row", "column", "row-reverse", "column-reverse"),
        Tier1("wrap", StyleValueKind.Keyword, Css("flex-wrap"), "Whether flex items wrap onto several lines.",
            "nowrap", "wrap", "wrap-reverse"),
        Tier1("gap", StyleValueKind.Gap, Css("gap"), "Space between flex items (row gap, column gap)."),
        Tier1("padding", StyleValueKind.Edges, Css("padding"), "Inner spacing, CSS order.", transition: "padding"),
        Tier1("margin", StyleValueKind.EdgesOrAuto, Css("margin"), "Outer spacing, CSS order.", transition: "margin")
            with { NegativeLengths = true },
        Tier1("justify", StyleValueKind.Keyword, Css("justify-content"), "Main-axis distribution of flex items.",
            "flex-start", "flex-end", "center", "space-between", "space-around", "space-evenly", "start", "end"),
        Tier1("align", StyleValueKind.Keyword, Css("align-items"), "Cross-axis alignment of flex items.",
            FLEX_ALIGN.ToArray()),
        Tier1("alignSelf", StyleValueKind.Keyword, Css("align-self"), "Cross-axis alignment of this item.",
            FLEX_ALIGN.Insert(0, "auto").ToArray()),
        // Before its longhands (grow, shrink, basis), which refine it.
        Tier2("flex", StyleValueKind.Flex, Css("flex"),
            "Flex shorthand: none, auto, or grow [shrink] [basis] (`flex: 1` is `1 1 0`, as in CSS).",
            transition: "flex"),
        Tier1("grow", StyleValueKind.NonNegativeNumber, Css("flex-grow"), "Flex grow factor.")
            with { Refines = Parts("flex") },
        Tier1("shrink", StyleValueKind.NonNegativeNumber, Css("flex-shrink"), "Flex shrink factor.")
            with { Refines = Parts("flex") },
        Tier1("basis", StyleValueKind.LengthOrAuto, Css("flex-basis"), "Flex basis.")
            with { Refines = Parts("flex"), Keywords = INTRINSIC_SIZES },
        Tier1("width", StyleValueKind.LengthOrAuto, Css("width"), "Width.", transition: "width")
            with { Keywords = INTRINSIC_SIZES },
        Tier1("height", StyleValueKind.LengthOrAuto, Css("height"), "Height.", transition: "height")
            with { Keywords = INTRINSIC_SIZES },
        Tier1("minWidth", StyleValueKind.LengthOrAuto, Css("min-width"), "Minimum width.")
            with { Keywords = INTRINSIC_SIZES },
        Tier1("maxWidth", StyleValueKind.LengthOrNone, MaxSize("max-width"), "Maximum width (auto means none).")
            with { Keywords = INTRINSIC_SIZES },
        Tier1("minHeight", StyleValueKind.LengthOrAuto, Css("min-height"), "Minimum height.")
            with { Keywords = INTRINSIC_SIZES },
        Tier1("maxHeight", StyleValueKind.LengthOrNone, MaxSize("max-height"), "Maximum height (auto means none).")
            with { Keywords = INTRINSIC_SIZES },
        Tier1("background", StyleValueKind.Background, Css("background"),
            "Background: a colour, a linear-gradient(), or none.", transition: "background"),
        Tier1("border", StyleValueKind.Border, Css("border"),
            "Border on all sides: width [style] colour, none, or 0.", transition: "border"),
        Tier1("radius", StyleValueKind.Corners, Css("border-radius"), "Corner radii, CSS order (per corner).",
            transition: "border-radius"),
        Tier1("shadow", StyleValueKind.ShadowList, Css("box-shadow"), "Box shadows, comma-separated.",
            transition: "box-shadow"),
        Tier1("opacity", StyleValueKind.UnitInterval, Css("opacity"), "Opacity, 0 to 1.", transition: "opacity"),
        Tier1("overflow", StyleValueKind.Keyword, Css("overflow"), "Overflow handling.",
            "visible", "hidden", "scroll", "auto"),
        Tier1("cursor", StyleValueKind.Keyword, Css("cursor"), "Pointer cursor (the CSS UI 4 keywords).",
            "default", "pointer", "text", "move", "grab", "grabbing", "not-allowed", "wait", "crosshair",
            "ew-resize", "ns-resize", "help", "auto", "none", "context-menu", "progress", "cell", "vertical-text",
            "alias", "copy", "no-drop", "e-resize", "n-resize", "ne-resize", "nw-resize", "s-resize", "se-resize",
            "sw-resize", "w-resize", "nesw-resize", "nwse-resize", "col-resize", "row-resize", "all-scroll",
            "zoom-in", "zoom-out") with { Inherited = true },
        // The font shorthand, before its longhands (font-family, font-size, font-weight, line-height…), which
        // refine it. MOSS form: `font: [style] [weight] size [line-height] family, family…`
        //   style        normal | italic | oblique
        //   weight       normal | bold | bolder | lighter | a whole number from 1 to 1000
        //   size         a length or a percentage
        //   line-height  a plain number or a length, written after the size and a space
        //   families     as in `font-family`
        // CSS writes `size/line-height`; in MOSS `/` is a division evaluated at build time (`13px/1.4` would be
        // 9.2857px), so the line height follows the size after a space. `font: 600 13px 1.4 Inter, sans-serif`
        // emits `font: 600 13px/1.4 Inter, sans-serif`. Each part may be a run-time value (`var(mono)` as the
        // family list); a run-time value after the size is the line height unless it ends the first family.
        Tier2("font", StyleValueKind.Font, Css("font"),
            "Font shorthand: [style] [weight] size [line-height] family, family… (no `/` before the line height).")
            with { InheritedInCss = true },
        Tier1("fontFamily", StyleValueKind.FontFamily, Css("font-family"), "Font family list.", inherited: true)
            with { Refines = Parts("font") },
        Tier1("fontSize", StyleValueKind.Length, Css("font-size"), "Font size.", inherited: true,
            transition: "font-size") with { Refines = Parts("font") },
        Tier1("fontWeight", StyleValueKind.FontWeight, Css("font-weight"),
            "Font weight: normal, bold, or a whole number from 1 to 1000.", inherited: true)
            with { Refines = Parts("font") },
        Tier1("lineHeight", StyleValueKind.LineHeight, Css("line-height"), "Line height (normal, number or length).",
            inherited: true) with { Refines = Parts("font") },
        Tier1("letterSpacing", StyleValueKind.Length, Css("letter-spacing"), "Letter spacing.",
            inherited: true, transition: "letter-spacing") with { NegativeLengths = true, PercentLengths = false },
        Tier1("textAlign", StyleValueKind.Keyword, Css("text-align"), "Horizontal text alignment.",
            "left", "right", "center", "justify", "start", "end") with { Inherited = true },
        Tier1("color", StyleValueKind.Color, Css("color"), "Text colour.", inherited: true, transition: "color"),
        Tier1("ellipsis", StyleValueKind.Bool, EmitEllipsis,
            "Truncate a single line of text with an ellipsis. Not inherited as a whole: of its CSS longhands, " +
            "white-space inherits (descendants do not wrap either), overflow and text-overflow do not.")
            with { RunTimeValues = RunTimeValueSupport.None },
        Tier1("outline", StyleValueKind.Outline, EmitOutline, "Focus ring: width [style] colour [offset length].",
            transition: "outline"),
        Tier1("transition", StyleValueKind.TransitionList, Css("transition"),
            "Transitions: property duration [easing] [delay], comma-separated, or none."),
        Tier2("transform", StyleValueKind.Transform, Css("transform"),
            "Transform functions: translate, rotate, scale, skew.", transition: "transform"),
        Tier2("filter", StyleValueKind.Filter, Css("filter"), "Filter functions: blur, brightness, saturate…",
            transition: "filter"),
        Tier2("backdropFilter", StyleValueKind.Filter, EmitBackdropFilter, "Backdrop filter functions.",
            transition: "backdrop-filter"),
        Tier2("mixBlendMode", StyleValueKind.Keyword, Css("mix-blend-mode"), "Blend mode with the backdrop.",
            "normal", "multiply", "screen", "overlay", "darken", "lighten", "color-dodge", "color-burn",
            "hard-light", "soft-light", "difference", "exclusion"),
        Tier2("animation", StyleValueKind.Animation, EmitAnimation,
            "Keyframes animation: name duration [easing] [delay] [count|infinite] [direction] [fill], or none.")
            with { RunTimeValues = RunTimeValueSupport.CssWideKeywordsOnly },
        Tier2("grid", StyleValueKind.GridTemplate, Css("grid-template-columns"),
            "Grid column tracks: lengths, fr tracks, repeat() and minmax()."),
        Tier2("position", StyleValueKind.Keyword, Css("position"), "Positioning mode.",
            "static", "relative", "absolute", "fixed", "sticky"),

        // Parts of the shorthands above, and the web-only properties added for hand-written sheets. Every one is
        // Tier 2: it has no native mapping yet, and the native resolver reports it (LF1201).
        Web("rowGap", StyleValueKind.Length, Css("row-gap"), "Space between rows (flex lines, grid rows).",
            transition: "row-gap", refines: Parts("gap")),
        Web("columnGap", StyleValueKind.Length, Css("column-gap"), "Space between columns.",
            transition: "column-gap", refines: Parts("gap")),
        Web("paddingTop", StyleValueKind.Length, Css("padding-top"), "Inner spacing, top side.",
            transition: "padding-top", refines: Parts("padding")),
        Web("paddingRight", StyleValueKind.Length, Css("padding-right"), "Inner spacing, right side.",
            transition: "padding-right", refines: Parts("padding")),
        Web("paddingBottom", StyleValueKind.Length, Css("padding-bottom"), "Inner spacing, bottom side.",
            transition: "padding-bottom", refines: Parts("padding")),
        Web("paddingLeft", StyleValueKind.Length, Css("padding-left"), "Inner spacing, left side.",
            transition: "padding-left", refines: Parts("padding")),
        Web("marginTop", StyleValueKind.LengthOrAuto, Css("margin-top"), "Outer spacing, top side.",
            transition: "margin-top", refines: Parts("margin")) with { NegativeLengths = true },
        Web("marginRight", StyleValueKind.LengthOrAuto, Css("margin-right"), "Outer spacing, right side.",
            transition: "margin-right", refines: Parts("margin")) with { NegativeLengths = true },
        Web("marginBottom", StyleValueKind.LengthOrAuto, Css("margin-bottom"), "Outer spacing, bottom side.",
            transition: "margin-bottom", refines: Parts("margin")) with { NegativeLengths = true },
        Web("marginLeft", StyleValueKind.LengthOrAuto, Css("margin-left"), "Outer spacing, left side.",
            transition: "margin-left", refines: Parts("margin")) with { NegativeLengths = true },
        // The three all-sides longhands of `border`, then its per-side shorthands, then the per-side widths: each
        // group refines the ones before it.
        Web("borderWidth", StyleValueKind.Edges, Css("border-width"), "Border widths, CSS side order.",
            transition: "border-width", refines: Parts("border")) with { PercentLengths = false },
        Web("borderStyle", StyleValueKind.EdgeKeywords, Css("border-style"), "Border line styles, CSS side order.",
            refines: Parts("border"), keywords: LINE_STYLES),
        Web("borderColor", StyleValueKind.EdgeColors, Css("border-color"), "Border colours, CSS side order.",
            transition: "border-color", refines: Parts("border")),
        Web("borderTop", StyleValueKind.Border, Css("border-top"), "Top border: width [style] colour, none, or 0.",
            transition: "border-top", refines: Parts("border", "borderWidth", "borderStyle", "borderColor")),
        Web("borderRight", StyleValueKind.Border, Css("border-right"),
            "Right border: width [style] colour, none, or 0.",
            transition: "border-right", refines: Parts("border", "borderWidth", "borderStyle", "borderColor")),
        Web("borderBottom", StyleValueKind.Border, Css("border-bottom"),
            "Bottom border: width [style] colour, none, or 0.",
            transition: "border-bottom", refines: Parts("border", "borderWidth", "borderStyle", "borderColor")),
        Web("borderLeft", StyleValueKind.Border, Css("border-left"),
            "Left border: width [style] colour, none, or 0.",
            transition: "border-left", refines: Parts("border", "borderWidth", "borderStyle", "borderColor")),
        Web("borderTopWidth", StyleValueKind.Length, Css("border-top-width"), "Top border width.",
            transition: "border-top-width", refines: Parts("border", "borderWidth", "borderTop"))
            with { PercentLengths = false },
        Web("borderRightWidth", StyleValueKind.Length, Css("border-right-width"), "Right border width.",
            transition: "border-right-width", refines: Parts("border", "borderWidth", "borderRight"))
            with { PercentLengths = false },
        Web("borderBottomWidth", StyleValueKind.Length, Css("border-bottom-width"), "Bottom border width.",
            transition: "border-bottom-width", refines: Parts("border", "borderWidth", "borderBottom"))
            with { PercentLengths = false },
        Web("borderLeftWidth", StyleValueKind.Length, Css("border-left-width"), "Left border width.",
            transition: "border-left-width", refines: Parts("border", "borderWidth", "borderLeft"))
            with { PercentLengths = false },
        Web("borderCollapse", StyleValueKind.Keyword, Css("border-collapse"),
            "Whether a table's cells share their borders.", keywords: new[] { "separate", "collapse" })
            with { InheritedInCss = true },
        Web("backgroundClip", StyleValueKind.Keyword, Css("background-clip"),
            "The box the background is painted in.", refines: Parts("background"),
            keywords: new[] { "border-box", "padding-box", "content-box", "text" }),
        Web("boxSizing", StyleValueKind.Keyword, Css("box-sizing"), "Whether width and height include padding " +
            "and border.", keywords: new[] { "content-box", "border-box" }),
        // A compound like `ellipsis`: after `display` and `overflow`, so that in one block its CSS wins over theirs.
        Web("lineClamp", StyleValueKind.PositiveInteger, EmitLineClamp,
            "Cut a block of text after a number of lines, with an ellipsis, or none. Stands for " +
            "`display: -webkit-box`, `-webkit-box-orient: vertical`, `-webkit-line-clamp` and `overflow: hidden`; " +
            "`none` for `-webkit-line-clamp: none` alone.", keywords: new[] { "none" })
            with { RunTimeValues = RunTimeValueSupport.None },
        // After `overflow`, `ellipsis` and `line-clamp`, whose CSS they refine.
        Web("overflowX", StyleValueKind.Keyword, Css("overflow-x"), "Horizontal overflow handling.",
            refines: Parts("overflow", "ellipsis", "lineClamp"), keywords: OVERFLOW),
        Web("overflowY", StyleValueKind.Keyword, Css("overflow-y"), "Vertical overflow handling.",
            refines: Parts("overflow", "ellipsis", "lineClamp"), keywords: OVERFLOW),
        Web("whiteSpace", StyleValueKind.Keyword, Css("white-space"), "White space collapsing and line wrapping.",
            refines: Parts("ellipsis"),
            keywords: new[] { "normal", "nowrap", "pre", "pre-wrap", "pre-line", "break-spaces" })
            with { InheritedInCss = true },
        Web("textOverflow", StyleValueKind.Keyword, Css("text-overflow"), "How overflowing text is cut.",
            refines: Parts("ellipsis"), keywords: new[] { "clip", "ellipsis" }),
        Web("textTransform", StyleValueKind.Keyword, Css("text-transform"), "Letter case of the rendered text.",
            keywords: new[] { "none", "uppercase", "lowercase", "capitalize" }) with { InheritedInCss = true },
        Web("fontStyle", StyleValueKind.Keyword, Css("font-style"), "Upright, italic or oblique text.",
            refines: Parts("font"), keywords: new[] { "normal", "italic", "oblique" })
            with { InheritedInCss = true },
        Web("fontVariantNumeric", StyleValueKind.KeywordSet, Css("font-variant-numeric"),
            "Digit forms: normal, or a set such as `tabular-nums slashed-zero`.", refines: Parts("font"),
            keywords: new[] { "normal" }) with
        {
            InheritedInCss = true,
            KeywordGroups = ImmutableArray.Create(
                ImmutableArray.Create("lining-nums", "oldstyle-nums"),
                ImmutableArray.Create("proportional-nums", "tabular-nums"),
                ImmutableArray.Create("diagonal-fractions", "stacked-fractions"),
                ImmutableArray.Create("ordinal"),
                ImmutableArray.Create("slashed-zero")),
        },
        Web("wordBreak", StyleValueKind.Keyword, Css("word-break"), "Where lines may break inside words.",
            keywords: new[] { "normal", "break-all", "keep-all", "break-word" }) with { InheritedInCss = true },
        Web("overflowWrap", StyleValueKind.Keyword, Css("overflow-wrap"),
            "Whether an unbreakable word may be broken to avoid overflow.",
            keywords: new[] { "normal", "break-word", "anywhere" }) with { InheritedInCss = true },
        Web("verticalAlign", StyleValueKind.LengthOrKeyword, Css("vertical-align"),
            "Vertical alignment of an inline box or a table cell: a keyword, or a shift above the baseline.",
            transition: "vertical-align", keywords: new[]
            {
                "baseline", "sub", "super", "text-top", "text-bottom", "middle", "top", "bottom",
            }) with { NegativeLengths = true },
        Web("outlineOffset", StyleValueKind.Length, Css("outline-offset"),
            "Space between the outline and the border edge (also the `offset` part of `outline`).",
            transition: "outline-offset", refines: Parts("outline"))
            with { NegativeLengths = true, PercentLengths = false },
        Web("top", StyleValueKind.LengthOrAuto, Css("top"), "Offset from the top edge of the containing block.",
            transition: "top") with { NegativeLengths = true },
        Web("right", StyleValueKind.LengthOrAuto, Css("right"), "Offset from the right edge of the containing " +
            "block.", transition: "right") with { NegativeLengths = true },
        Web("bottom", StyleValueKind.LengthOrAuto, Css("bottom"), "Offset from the bottom edge of the containing " +
            "block.", transition: "bottom") with { NegativeLengths = true },
        Web("left", StyleValueKind.LengthOrAuto, Css("left"), "Offset from the left edge of the containing block.",
            transition: "left") with { NegativeLengths = true },
        Web("zIndex", StyleValueKind.Integer, Css("z-index"), "Stack level: a whole number, or auto.",
            transition: "z-index", keywords: new[] { "auto" }),
        Web("transformOrigin", StyleValueKind.Position, Css("transform-origin"),
            "The point transforms turn and scale around: x [y [z]], lengths or side keywords.",
            transition: "transform-origin"),
        Web("pointerEvents", StyleValueKind.Keyword, Css("pointer-events"),
            "Whether the element is a target of pointer events.", keywords: new[] { "auto", "none" })
            with { InheritedInCss = true },
        Web("userSelect", StyleValueKind.Keyword, Prefixed("user-select"), "Whether the text can be selected.",
            keywords: new[] { "auto", "none", "text", "all", "contain" }),
        Web("appRegion", StyleValueKind.Keyword, Prefixed("app-region"),
            "Whether the element drags the window (Electron, FrogLight).", keywords: new[] { "drag", "no-drag" }),
        Web("colorScheme", StyleValueKind.Keyword, Css("color-scheme"),
            "The colour schemes the element is drawn for (form controls, scrollbars).", keywords: new[]
            {
                "normal", "light", "dark", "light dark", "dark light", "only light", "only dark", "light only",
                "dark only",
            }) with { InheritedInCss = true },
        Web("content", StyleValueKind.StringOrKeyword, Css("content"),
            "Generated content of a pseudo-element: a string, none, or normal.",
            keywords: new[] { "none", "normal" }),
        Web("listStyle", StyleValueKind.Keyword, Css("list-style"),
            "List markers: one keyword, the marker's type (none, disc, circle, square, decimal) or its position " +
            "(inside, outside); the shorthand's other parts take their initial values.",
            keywords: new[] { "none", "disc", "circle", "square", "decimal", "inside", "outside" })
            with { InheritedInCss = true },
        // The decoration shorthand, then its colour, which refines it.
        Web("textDecoration", StyleValueKind.Keyword, Css("text-decoration"),
            "Lines drawn on the text: none, underline, line-through or overline.",
            keywords: new[] { "none", "underline", "line-through", "overline" }),
        Web("textDecorationColor", StyleValueKind.Color, Css("text-decoration-color"),
            "Colour of the text's decoration lines.", transition: "text-decoration-color",
            refines: Parts("textDecoration")),
        Web("textUnderlineOffset", StyleValueKind.LengthOrAuto, Css("text-underline-offset"),
            "Distance of an underline from its usual place: a length, or auto.",
            transition: "text-underline-offset") with { NegativeLengths = true, InheritedInCss = true },
        Web("textDecorationThickness", StyleValueKind.LengthOrKeyword, Css("text-decoration-thickness"),
            "Thickness of the text's decoration lines: a length, auto, or from-font.",
            transition: "text-decoration-thickness", refines: Parts("textDecoration"),
            keywords: new[] { "auto", "from-font" }),
        Web("fontFeatureSettings", StyleValueKind.StringOrKeyword, Css("font-feature-settings"),
            "OpenType features of the font: normal, or one quoted feature tag turned on (`\"tnum\"`); the font shorthand resets it.",
            refines: Parts("font"), keywords: new[] { "normal" }) with { InheritedInCss = true },
        Web("clip", StyleValueKind.ClipRect, Css("clip"),
            "The visible part of an absolutely positioned box: auto, or rect(top right bottom left) with four " +
            "lengths, space-separated (`rect(0 0 0 0)` hides it while it stays readable to assistive technology)."),
        Web("order", StyleValueKind.Integer, Css("order"),
            "Position of a flex or grid item among its siblings: a whole number, negative allowed."),
        Web("textSizeAdjust", StyleValueKind.PercentageOrKeyword, Prefixed("text-size-adjust"),
            "Whether mobile browsers enlarge the text: auto, none, or a percentage.",
            keywords: new[] { "auto", "none" }) with { InheritedInCss = true },
        Web("fontSmoothing", StyleValueKind.Keyword, Css("-webkit-font-smoothing"),
            "Glyph antialiasing on macOS (emitted as `-webkit-font-smoothing` only).",
            keywords: new[] { "auto", "none", "antialiased", "subpixel-antialiased" })
            with { InheritedInCss = true },
        Web("scrollPaddingTop", StyleValueKind.LengthOrAuto, Css("scroll-padding-top"),
            "Space kept at the top of a scroll container when it scrolls an element into view: a length, or auto."),
        // SVG painting (an svg element's shapes and text): what fills them and outlines them.
        Web("fill", StyleValueKind.Paint, Css("fill"), "Paint inside an SVG shape or text: a colour, or none.",
            transition: "fill", keywords: new[] { "none" }) with { InheritedInCss = true },
        Web("fillOpacity", StyleValueKind.UnitInterval, Css("fill-opacity"), "Opacity of the fill, 0 to 1.",
            transition: "fill-opacity") with { InheritedInCss = true },
        Web("stroke", StyleValueKind.Paint, Css("stroke"), "Paint along an SVG shape's outline: a colour, or none.",
            transition: "stroke", keywords: new[] { "none" }) with { InheritedInCss = true },
        Web("strokeWidth", StyleValueKind.Length, Css("stroke-width"), "Width of the SVG outline.",
            transition: "stroke-width") with { InheritedInCss = true },
        Web("strokeOpacity", StyleValueKind.UnitInterval, Css("stroke-opacity"), "Opacity of the outline, 0 to 1.",
            transition: "stroke-opacity") with { InheritedInCss = true },
        Web("strokeDasharray", StyleValueKind.DashArray, Css("stroke-dasharray"),
            "Dashes of the outline: none, or dash and gap lengths (plain numbers are user units).",
            keywords: new[] { "none" }) with { InheritedInCss = true },
        Web("paintOrder", StyleValueKind.Keyword, Css("paint-order"),
            "What an SVG shape or text paints first: normal (fill, stroke, markers), or the parts to paint first.",
            keywords: new[]
            {
                "normal", "fill", "stroke", "markers", "fill stroke", "fill markers", "stroke fill",
                "stroke markers", "markers fill", "markers stroke",
            }) with { InheritedInCss = true }));

    private static readonly ImmutableDictionary<string, PropertyDefinition> BY_NAME =
        ALL.ToImmutableDictionary(p => p.Name, StringComparer.Ordinal);

    private static readonly ImmutableDictionary<string, PropertyDefinition> BY_MOSS_NAME =
        ALL.ToImmutableDictionary(p => p.MossName, StringComparer.Ordinal);

    /// <summary>
    /// Extra transition targets that are CSS longhands of a registry property (for example <c>border-color</c>),
    /// so that a border colour can animate without its width.
    /// </summary>
    public static ImmutableSortedDictionary<string, string> TransitionAliases { get; } =
        new Dictionary<string, string>
        {
            ["all"] = "all",
            ["background-color"] = "background-color",
            ["border-color"] = "border-color",
            ["outline-color"] = "outline-color",
        }.ToImmutableSortedDictionary(StringComparer.Ordinal);

    public static ImmutableArray<PropertyDefinition> All => ALL;

    /// <summary>
    /// The inherited properties, in registry order: exactly the registry properties whose CSS property inherits in
    /// browsers (font family, size, weight, line height, letter spacing, text alignment, colour, cursor), so that
    /// both targets inherit what CSS inherits. <c>ellipsis</c> is not one of them as a whole, but its
    /// <c>white-space</c> longhand inherits, as in CSS.
    /// </summary>
    public static ImmutableArray<string> InheritedNames { get; } =
        ALL.Where(property => property.Inherited).Select(property => property.Name).ToImmutableArray();

    /// <summary>Lookup by registry (camelCase) name.</summary>
    public static PropertyDefinition? Find(string name) => BY_NAME.GetValueOrDefault(name);

    /// <summary>Lookup by .moss (kebab-case) name.</summary>
    public static PropertyDefinition? FindByMossName(string mossName) => BY_MOSS_NAME.GetValueOrDefault(mossName);

    /// <summary>CSS property name for a transition target written in .moss, or null.</summary>
    public static string? TransitionTarget(string mossName)
    {
        if (TransitionAliases.TryGetValue(mossName, out string? alias))
        {
            return alias;
        }

        return FindByMossName(mossName)?.TransitionCssName;
    }

    public static IEnumerable<string> TransitionTargetNames =>
        TransitionAliases.Keys.Concat(ALL.Where(p => p.TransitionCssName is not null).Select(p => p.MossName))
            .Distinct(StringComparer.Ordinal);

    /// <summary>camelCase → kebab-case (<c>minWidth</c> → <c>min-width</c>).</summary>
    public static string ToKebab(string name)
    {
        System.Text.StringBuilder builder = new System.Text.StringBuilder(name.Length + 4);
        foreach (char c in name)
        {
            if (char.IsUpper(c))
            {
                builder.Append('-').Append(char.ToLowerInvariant(c));
            }
            else
            {
                builder.Append(c);
            }
        }

        return builder.ToString();
    }

    private static ImmutableArray<PropertyDefinition> Number(ImmutableArray<PropertyDefinition> definitions)
    {
        // A part is emitted after its whole only if it comes later here: a misplaced entry is a programming error.
        for (int index = 0; index < definitions.Length; index++)
        {
            foreach (string whole in definitions[index].Refines)
            {
                int position = definitions.Select(definition => definition.Name).ToList().IndexOf(whole);
                if (position < 0 || position >= index)
                {
                    throw new InvalidOperationException($"Registry property `{definitions[index].Name}` refines " +
                        $"`{whole}`, which must be declared before it.");
                }
            }
        }

        return definitions.Select((definition, index) => definition with { Order = index }).ToImmutableArray();
    }

    private static ImmutableArray<string> Parts(params string[] wholes) => ImmutableArray.Create(wholes);

    private static PropertyDefinition Tier1(string name, StyleValueKind kind, CssEmitter emit, string description,
        params string[] keywords) =>
        Define(name, kind, emit, description, PropertyTier.Tier1, false, null, keywords);

    private static PropertyDefinition Tier1(string name, StyleValueKind kind, CssEmitter emit, string description,
        bool inherited = false, string? transition = null) =>
        Define(name, kind, emit, description, PropertyTier.Tier1, inherited, transition, Array.Empty<string>());

    private static PropertyDefinition Tier2(string name, StyleValueKind kind, CssEmitter emit, string description,
        params string[] keywords) =>
        Define(name, kind, emit, description, PropertyTier.Tier2, false, null, keywords);

    private static PropertyDefinition Tier2(string name, StyleValueKind kind, CssEmitter emit, string description,
        string transition) =>
        Define(name, kind, emit, description, PropertyTier.Tier2, false, transition, Array.Empty<string>());

    /// <summary>A web-only (Tier 2) property that may be a transition target and a part of other properties.
    /// </summary>
    private static PropertyDefinition Web(string name, StyleValueKind kind, CssEmitter emit, string description,
        string? transition = null, ImmutableArray<string> refines = default, string[]? keywords = null) =>
        Define(name, kind, emit, description, PropertyTier.Tier2, false, transition,
            keywords ?? Array.Empty<string>()) with
        {
            Refines = refines.IsDefault ? ImmutableArray<string>.Empty : refines,
        };

    private static PropertyDefinition Define(string name, StyleValueKind kind, CssEmitter emit, string description,
        PropertyTier tier, bool inherited, string? transition, string[] keywords) =>
        new PropertyDefinition(name, ToKebab(name), kind, inherited, tier, emit, tier == PropertyTier.Tier1,
            description)
        {
            Keywords = ImmutableArray.Create(keywords),
            TransitionCssName = transition,
        };

    private static CssEmitter Css(string cssName) =>
        (value, _) => ImmutableArray.Create(new CssDeclaration(cssName, value.ToCss()));

    // CSS max-width/max-height have no `auto`; a browser would drop that declaration and keep a lower one. MOSS
    // accepts `auto` as a synonym of `none` (no maximum), so it is emitted as `none`.
    private static CssEmitter MaxSize(string cssName) =>
        (value, _) => ImmutableArray.Create(new CssDeclaration(cssName,
            value is LengthValue { Length.IsAuto: true } ? "none" : value.ToCss()));

    /// <summary>The standard declaration preceded by its <c>-webkit-</c> twin, for engines that only know the
    /// prefixed name (<c>-webkit-app-region</c> in Electron, <c>-webkit-user-select</c> in Safari).</summary>
    private static CssEmitter Prefixed(string cssName) =>
        (value, _) => ImmutableArray.Create(
            new CssDeclaration("-webkit-" + cssName, value.ToCss()),
            new CssDeclaration(cssName, value.ToCss()));

    private static ImmutableArray<CssDeclaration> EmitEllipsis(StyleValue value, CssEmitContext context)
    {
        if (value is not BoolValue)
        {
            // The grammar gives a boolean only (RunTimeValueSupport.None); anything else has no CSS here.
            return ImmutableArray<CssDeclaration>.Empty;
        }

        bool on = value is BoolValue { Value: true };
        return on
            ? ImmutableArray.Create(
                new CssDeclaration("overflow", "hidden"),
                new CssDeclaration("text-overflow", "ellipsis"),
                new CssDeclaration("white-space", "nowrap"))
            : ImmutableArray.Create(
                new CssDeclaration("text-overflow", "clip"),
                new CssDeclaration("white-space", "normal"));
    }

    /// <summary>
    /// <c>line-clamp: N</c> is the prefixed multi-line clamp every engine implements: a vertical
    /// <c>-webkit-box</c> cut after N lines, with its overflow hidden. <c>none</c> lifts the clamp alone and leaves
    /// display and overflow to the other declarations.
    /// </summary>
    private static ImmutableArray<CssDeclaration> EmitLineClamp(StyleValue value, CssEmitContext context) =>
        value switch
        {
            NumberValue lines => ImmutableArray.Create(
                new CssDeclaration("display", "-webkit-box"),
                new CssDeclaration("-webkit-box-orient", "vertical"),
                new CssDeclaration("-webkit-line-clamp", lines.ToCss()),
                new CssDeclaration("overflow", "hidden")),
            KeywordValue keyword => ImmutableArray.Create(new CssDeclaration("-webkit-line-clamp", keyword.Keyword)),
            // The grammar gives a number or `none` only (RunTimeValueSupport.None); anything else has no CSS here.
            _ => ImmutableArray<CssDeclaration>.Empty,
        };

    private static ImmutableArray<CssDeclaration> EmitOutline(StyleValue value, CssEmitContext context)
    {
        // A run-time value (`2px solid var(ring)`, `inherit`) is the `outline` shorthand alone: it has no offset.
        if (value is not StrokeValue stroke)
        {
            return ImmutableArray.Create(new CssDeclaration("outline", value.ToCss()));
        }

        if (stroke.Offset is { } offset)
        {
            return ImmutableArray.Create(
                new CssDeclaration("outline", stroke.ToCss()),
                new CssDeclaration("outline-offset", offset.ToCss()));
        }

        return ImmutableArray.Create(new CssDeclaration("outline", stroke.ToCss()));
    }

    private static ImmutableArray<CssDeclaration> EmitBackdropFilter(StyleValue value, CssEmitContext context) =>
        ImmutableArray.Create(
            new CssDeclaration("-webkit-backdrop-filter", value.ToCss()),
            new CssDeclaration("backdrop-filter", value.ToCss()));

    private static ImmutableArray<CssDeclaration> EmitAnimation(StyleValue value, CssEmitContext context)
    {
        // `none` and the CSS-wide keywords name no keyframes.
        if (value is not AnimationValue animation)
        {
            return ImmutableArray.Create(new CssDeclaration("animation", value.ToCss()));
        }

        return ImmutableArray.Create(new CssDeclaration("animation",
            animation.ToCss(context.KeyframesName(animation.Keyframes))));
    }
}
