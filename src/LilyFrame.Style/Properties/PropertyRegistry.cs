using System.Collections.Immutable;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Properties;

/// <summary>
/// The property registry: the single list of style properties LilyFrame supports. Everything else (the .moss
/// checker, CSS emission, the Studio property panel, the native renderer) reads it; nothing switches on property
/// names elsewhere.
/// </summary>
public static class PropertyRegistry
{
    private static readonly ImmutableArray<string> FLEX_ALIGN = ImmutableArray.Create(
        "flex-start", "flex-end", "center", "stretch", "baseline", "start", "end");

    private static readonly ImmutableArray<PropertyDefinition> ALL = Number(ImmutableArray.Create(
        Tier1("display", StyleValueKind.Keyword, Css("display"), "Box generation: flex container, block, or none.",
            "flex", "block", "none"),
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
        Tier1("grow", StyleValueKind.NonNegativeNumber, Css("flex-grow"), "Flex grow factor."),
        Tier1("shrink", StyleValueKind.NonNegativeNumber, Css("flex-shrink"), "Flex shrink factor."),
        Tier1("basis", StyleValueKind.LengthOrAuto, Css("flex-basis"), "Flex basis."),
        Tier1("width", StyleValueKind.LengthOrAuto, Css("width"), "Width.", transition: "width"),
        Tier1("height", StyleValueKind.LengthOrAuto, Css("height"), "Height.", transition: "height"),
        Tier1("minWidth", StyleValueKind.LengthOrAuto, Css("min-width"), "Minimum width."),
        Tier1("maxWidth", StyleValueKind.LengthOrNone, MaxSize("max-width"), "Maximum width (auto means none)."),
        Tier1("minHeight", StyleValueKind.LengthOrAuto, Css("min-height"), "Minimum height."),
        Tier1("maxHeight", StyleValueKind.LengthOrNone, MaxSize("max-height"), "Maximum height (auto means none)."),
        Tier1("background", StyleValueKind.Background, Css("background"),
            "Background: a colour or a linear-gradient().", transition: "background"),
        Tier1("border", StyleValueKind.Border, Css("border"), "Border on all sides: width [style] colour.",
            transition: "border"),
        Tier1("radius", StyleValueKind.Corners, Css("border-radius"), "Corner radii, CSS order (per corner).",
            transition: "border-radius"),
        Tier1("shadow", StyleValueKind.ShadowList, Css("box-shadow"), "Box shadows, comma-separated.",
            transition: "box-shadow"),
        Tier1("opacity", StyleValueKind.UnitInterval, Css("opacity"), "Opacity, 0 to 1.", transition: "opacity"),
        Tier1("overflow", StyleValueKind.Keyword, Css("overflow"), "Overflow handling.",
            "visible", "hidden", "scroll", "auto"),
        Tier1("cursor", StyleValueKind.Keyword, Css("cursor"), "Pointer cursor.",
            "default", "pointer", "text", "move", "grab", "grabbing", "not-allowed", "wait", "crosshair",
            "ew-resize", "ns-resize", "help") with { Inherited = true },
        Tier1("fontFamily", StyleValueKind.FontFamily, Css("font-family"), "Font family list.", inherited: true),
        Tier1("fontSize", StyleValueKind.Length, Css("font-size"), "Font size.", inherited: true,
            transition: "font-size"),
        Tier1("fontWeight", StyleValueKind.FontWeight, Css("font-weight"), "Font weight, 100 to 900.",
            inherited: true),
        Tier1("lineHeight", StyleValueKind.LineHeight, Css("line-height"), "Line height (number or length).",
            inherited: true),
        Tier1("letterSpacing", StyleValueKind.Length, Css("letter-spacing"), "Letter spacing.",
            inherited: true, transition: "letter-spacing") with { NegativeLengths = true, PercentLengths = false },
        Tier1("textAlign", StyleValueKind.Keyword, Css("text-align"), "Horizontal text alignment.",
            "left", "right", "center", "justify", "start", "end") with { Inherited = true },
        Tier1("color", StyleValueKind.Color, Css("color"), "Text colour.", inherited: true, transition: "color"),
        Tier1("ellipsis", StyleValueKind.Bool, EmitEllipsis,
            "Truncate a single line of text with an ellipsis. Not inherited as a whole: of its CSS longhands, " +
            "white-space inherits (descendants do not wrap either), overflow and text-overflow do not."),
        Tier1("outline", StyleValueKind.Outline, EmitOutline, "Focus ring: width [style] colour [offset length].",
            transition: "outline"),
        Tier1("transition", StyleValueKind.TransitionList, Css("transition"),
            "Transitions: property duration [easing] [delay], comma-separated."),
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
            "Keyframes animation: name duration [easing] [delay] [count|infinite] [direction] [fill]."),
        Tier2("grid", StyleValueKind.GridTemplate, Css("grid-template-columns"),
            "Grid column tracks: lengths, fr tracks, repeat() and minmax()."),
        Tier2("position", StyleValueKind.Keyword, Css("position"), "Positioning mode.",
            "static", "relative", "absolute", "fixed", "sticky")));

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
        TransitionAliases.Keys.Concat(ALL.Where(p => p.TransitionCssName is not null).Select(p => p.MossName));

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

    private static ImmutableArray<PropertyDefinition> Number(ImmutableArray<PropertyDefinition> definitions) =>
        definitions.Select((definition, index) => definition with { Order = index }).ToImmutableArray();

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

    private static ImmutableArray<CssDeclaration> EmitEllipsis(StyleValue value, CssEmitContext context)
    {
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

    private static ImmutableArray<CssDeclaration> EmitOutline(StyleValue value, CssEmitContext context)
    {
        StrokeValue stroke = (StrokeValue)value;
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
        AnimationValue animation = (AnimationValue)value;
        return ImmutableArray.Create(new CssDeclaration("animation",
            animation.ToCss(context.KeyframesName(animation.Keyframes))));
    }
}
