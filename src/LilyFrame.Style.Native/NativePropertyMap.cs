using System.Collections.Immutable;
using LilyFrame.Layout;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;
using LayoutLength = LilyFrame.Layout.Length;
using MossLength = LilyFrame.Style.Values.Length;

namespace LilyFrame.Style.Native;

/// <summary>Where a property lands natively.</summary>
public enum NativeChannel
{
    /// <summary>The layout style (<see cref="LayoutStyle"/>).</summary>
    Layout,

    /// <summary>Box paint (<see cref="NativeBoxPaint"/>); <c>border</c> also sets the layout border widths and
    /// <c>overflow</c> lives in the layout style, which uses it for automatic minimum sizes.</summary>
    Box,

    /// <summary>Text paint and metrics (<see cref="NativeTextStyle"/>).</summary>
    Text,

    /// <summary>Interaction: cursor and transitions.</summary>
    Interaction,
}

/// <summary>The native meaning of one registry property.</summary>
/// <param name="Name">Registry (camelCase) name.</param>
/// <param name="Channel">Where it lands.</param>
/// <param name="OnInlineRun">Whether it applies to an inline run (a Text or Link inside text).</param>
public sealed record NativePropertyMapping(string Name, NativeChannel Channel, bool OnInlineRun)
{
    internal NativeApply Apply { get; init; } = (_, _, _) => { };
}

internal delegate void NativeApply(NativeStyleBuilder builder, StyleValue value, NativeLengths lengths);

/// <summary>
/// The native side of the property registry: one mapping per native-supported (Tier 1) property, keyed by registry
/// name. Every mapping writes exactly the fields that correspond to the CSS longhands
/// <see cref="PropertyDefinition.EmitCss"/> writes, so that applying declarations in CSS precedence order gives
/// the browser's result field by field (for example <c>ellipsis: true</c> writes <c>overflow</c> as CSS does).
/// The table is checked against the registry when the type loads: a Tier 1 property without a mapping, or a
/// mapping without a Tier 1 property, is a programming error.
/// <para>
/// A registry keyword the native renderer cannot honour is listed in <see cref="ReportedKeywords"/>, never
/// approximated: validation reports it (LF1204) before any mapping runs, as it does for a run-time value
/// (<see cref="RawCssValue"/>). No mapping is applied to a value validation has not accepted.
/// </para>
/// </summary>
public static class NativePropertyMap
{
    private static readonly ImmutableDictionary<string, Display> DISPLAY = Keywords(
        ("flex", Display.Flex), ("block", Display.Block), ("none", Display.None));

    private static readonly ImmutableDictionary<string, FlexDirection> DIRECTION = Keywords(
        ("row", FlexDirection.Row), ("column", FlexDirection.Column), ("row-reverse", FlexDirection.RowReverse),
        ("column-reverse", FlexDirection.ColumnReverse));

    private static readonly ImmutableDictionary<string, FlexWrap> WRAP = Keywords(
        ("nowrap", FlexWrap.NoWrap), ("wrap", FlexWrap.Wrap), ("wrap-reverse", FlexWrap.WrapReverse));

    private static readonly ImmutableDictionary<string, Overflow> OVERFLOW = Keywords(
        ("visible", Overflow.Visible), ("hidden", Overflow.Hidden), ("scroll", Overflow.Scroll),
        ("auto", Overflow.Auto));

    private static readonly ImmutableDictionary<string, NativeCursor> CURSOR = Keywords(
        ("default", NativeCursor.Default), ("pointer", NativeCursor.Pointer), ("text", NativeCursor.Text),
        ("move", NativeCursor.Move), ("grab", NativeCursor.Grab), ("grabbing", NativeCursor.Grabbing),
        ("not-allowed", NativeCursor.NotAllowed), ("wait", NativeCursor.Wait),
        ("crosshair", NativeCursor.Crosshair), ("ew-resize", NativeCursor.EwResize),
        ("ns-resize", NativeCursor.NsResize), ("help", NativeCursor.Help), ("auto", NativeCursor.Auto));

    private static readonly ImmutableArray<string> INTRINSIC_SIZES = ImmutableArray.Create(
        "max-content", "min-content", "fit-content");

    /// <summary>
    /// Registry keywords of native-supported properties that have no equal native meaning yet, by registry name:
    /// the display types the layout engine does not have (inline boxes, grid, contents), the cursors the hosts do
    /// not expose, the sizes that depend on content measurement. Validation reports each with LF1204.
    /// </summary>
    public static ImmutableSortedDictionary<string, ImmutableArray<string>> ReportedKeywords { get; } =
        new Dictionary<string, ImmutableArray<string>>
        {
            ["display"] = ImmutableArray.Create("inline-block", "inline-flex", "grid", "inline", "inline-grid",
                "contents"),
            ["cursor"] = ImmutableArray.Create("none", "context-menu", "progress", "cell", "vertical-text", "alias",
                "copy", "no-drop", "e-resize", "n-resize", "ne-resize", "nw-resize", "s-resize", "se-resize",
                "sw-resize", "w-resize", "nesw-resize", "nwse-resize", "col-resize", "row-resize", "all-scroll",
                "zoom-in", "zoom-out"),
            ["basis"] = INTRINSIC_SIZES,
            ["width"] = INTRINSIC_SIZES,
            ["height"] = INTRINSIC_SIZES,
            ["minWidth"] = INTRINSIC_SIZES,
            ["maxWidth"] = INTRINSIC_SIZES,
            ["minHeight"] = INTRINSIC_SIZES,
            ["maxHeight"] = INTRINSIC_SIZES,
        }.ToImmutableSortedDictionary(StringComparer.Ordinal);

    private static readonly ImmutableDictionary<string, NativeTextAlign> TEXT_ALIGN = Keywords(
        ("left", NativeTextAlign.Left), ("right", NativeTextAlign.Right), ("center", NativeTextAlign.Center),
        ("justify", NativeTextAlign.Justify), ("start", NativeTextAlign.Left), ("end", NativeTextAlign.Right));

    private static readonly ImmutableDictionary<string, NativeLineStyle> LINE_STYLE = Keywords(
        ("none", NativeLineStyle.None), ("solid", NativeLineStyle.Solid), ("dashed", NativeLineStyle.Dashed),
        ("dotted", NativeLineStyle.Dotted), ("double", NativeLineStyle.Double));

    /// <summary>The CSS named colours MOSS accepts, with their CSS Color 4 values (<c>currentColor</c> is the
    /// node's text colour and is handled by the resolver).</summary>
    public static ImmutableSortedDictionary<string, Color> NamedColors { get; } =
        new Dictionary<string, Color>
        {
            ["transparent"] = Color.Transparent,
            ["black"] = Color.FromRgb(0, 0, 0),
            ["white"] = Color.FromRgb(255, 255, 255),
            ["red"] = Color.FromRgb(255, 0, 0),
            ["green"] = Color.FromRgb(0, 128, 0),
            ["blue"] = Color.FromRgb(0, 0, 255),
            ["yellow"] = Color.FromRgb(255, 255, 0),
            ["orange"] = Color.FromRgb(255, 165, 0),
            ["purple"] = Color.FromRgb(128, 0, 128),
            ["pink"] = Color.FromRgb(255, 192, 203),
            ["gray"] = Color.FromRgb(128, 128, 128),
            ["grey"] = Color.FromRgb(128, 128, 128),
            ["cyan"] = Color.FromRgb(0, 255, 255),
            ["aqua"] = Color.FromRgb(0, 255, 255),
            ["magenta"] = Color.FromRgb(255, 0, 255),
            ["fuchsia"] = Color.FromRgb(255, 0, 255),
            ["lime"] = Color.FromRgb(0, 255, 0),
            ["navy"] = Color.FromRgb(0, 0, 128),
            ["teal"] = Color.FromRgb(0, 128, 128),
            ["olive"] = Color.FromRgb(128, 128, 0),
            ["maroon"] = Color.FromRgb(128, 0, 0),
            ["silver"] = Color.FromRgb(192, 192, 192),
            ["rebeccapurple"] = Color.FromRgb(102, 51, 153),
        }.ToImmutableSortedDictionary(StringComparer.Ordinal);

    private static readonly ImmutableArray<NativePropertyMapping> MAPPINGS = ImmutableArray.Create(
        Map("display", NativeChannel.Layout, false, (b, v, _) => b.Display = DISPLAY[Keyword(v)]),
        Map("direction", NativeChannel.Layout, false, (b, v, _) => b.Direction = DIRECTION[Keyword(v)]),
        Map("wrap", NativeChannel.Layout, false, (b, v, _) => b.Wrap = WRAP[Keyword(v)]),
        Map("gap", NativeChannel.Layout, false, (b, v, l) =>
        {
            GapValue gap = (GapValue)v;
            b.RowGap = l.Layout(gap.Row);
            b.ColumnGap = l.Layout(gap.Column);
        }),
        Map("padding", NativeChannel.Layout, false, (b, v, l) => b.Padding = Edges(l, (EdgesValue)v)),
        Map("margin", NativeChannel.Layout, false, (b, v, l) => b.Margin = Edges(l, (EdgesValue)v)),
        Map("justify", NativeChannel.Layout, false, (b, v, _) => b.Justify = Keyword(v)),
        Map("align", NativeChannel.Layout, false, (b, v, _) => b.AlignItems = Keyword(v)),
        Map("alignSelf", NativeChannel.Layout, false, (b, v, _) => b.AlignSelf = Keyword(v)),
        Map("grow", NativeChannel.Layout, false, (b, v, _) => b.Grow = ((NumberValue)v).Value),
        Map("shrink", NativeChannel.Layout, false, (b, v, _) => b.Shrink = ((NumberValue)v).Value),
        Map("basis", NativeChannel.Layout, false, (b, v, l) => b.Basis = Size(l, v)),
        Map("width", NativeChannel.Layout, false, (b, v, l) => b.Width = Size(l, v)),
        Map("height", NativeChannel.Layout, false, (b, v, l) => b.Height = Size(l, v)),
        Map("minWidth", NativeChannel.Layout, false, (b, v, l) => b.MinWidth = Size(l, v)),
        Map("maxWidth", NativeChannel.Layout, false, (b, v, l) => b.MaxWidth = Size(l, v)),
        Map("minHeight", NativeChannel.Layout, false, (b, v, l) => b.MinHeight = Size(l, v)),
        Map("maxHeight", NativeChannel.Layout, false, (b, v, l) => b.MaxHeight = Size(l, v)),
        Map("background", NativeChannel.Box, false, (b, v, _) => b.Background = Background(b, v)),
        Map("border", NativeChannel.Box, false, (b, v, l) =>
        {
            StrokeValue stroke = (StrokeValue)v;
            b.BorderStyle = LINE_STYLE[stroke.LineStyle];
            b.BorderWidth = stroke.IsNone ? 0 : l.Points(stroke.Width);
            b.BorderColor = stroke.IsNone ? null : StrokeColor(stroke);
        }),
        Map("radius", NativeChannel.Box, false, (b, v, l) =>
        {
            CornersValue corners = (CornersValue)v;
            b.Radius = new NativeCorners(l.Points(corners.TopLeft), l.Points(corners.TopRight),
                l.Points(corners.BottomRight), l.Points(corners.BottomLeft));
        }),
        Map("shadow", NativeChannel.Box, false, (b, v, l) => b.Shadows = ((ShadowListValue)v).Layers
            .Select(layer => new NativeShadow(l.Points(layer.X), l.Points(layer.Y), l.Points(layer.Blur),
                l.Points(layer.Spread), layer.Color, layer.Inset))
            .ToImmutableArray()),
        Map("opacity", NativeChannel.Box, false, (b, v, _) => b.Opacity = ((NumberValue)v).Value),
        Map("overflow", NativeChannel.Box, false, (b, v, _) => b.Overflow = OVERFLOW[Keyword(v)]),
        Map("cursor", NativeChannel.Interaction, true, (b, v, _) => b.Cursor = CURSOR[Keyword(v)]),
        Map("fontFamily", NativeChannel.Text, true, (b, v, _) => b.FontFamily = ((FontFamilyValue)v).Families),
        Map("fontSize", NativeChannel.Text, true, (_, _, _) =>
        {
            // Resolved before every other declaration: em, ch and line heights depend on it.
        }),
        Map("fontWeight", NativeChannel.Text, true, (b, v, _) => b.FontWeight = FontWeight(v)),
        Map("lineHeight", NativeChannel.Text, true, (b, v, l) => b.LineHeight = v switch
        {
            KeywordValue { Keyword: "normal" } => NativeLineHeight.Normal,
            NumberValue factor => NativeLineHeight.Factor(factor.Value),
            LengthValue { Length.Unit: Values.LengthUnit.Percent } percent =>
                NativeLineHeight.Points(percent.Length.Value / 100 * l.FontSize),
            LengthValue length => NativeLineHeight.Points(l.Points(length.Length)),
            _ => throw Unexpected("lineHeight", v),
        }),
        Map("letterSpacing", NativeChannel.Text, true, (b, v, l) =>
            b.LetterSpacing = l.Points(((LengthValue)v).Length)),
        Map("textAlign", NativeChannel.Text, false, (b, v, _) => b.TextAlign = TEXT_ALIGN[Keyword(v)]),
        Map("color", NativeChannel.Text, true, (_, _, _) =>
        {
            // Resolved before every other declaration: currentColor in other properties refers to it.
        }),
        Map("ellipsis", NativeChannel.Text, false, (b, v, _) =>
        {
            // CSS: true -> overflow:hidden; text-overflow:ellipsis; white-space:nowrap.
            //      false -> text-overflow:clip; white-space:normal (overflow untouched).
            bool on = ((BoolValue)v).Value;
            if (on)
            {
                b.Overflow = Overflow.Hidden;
            }

            b.Ellipsis = on;
            b.NoWrap = on;
        }),
        Map("outline", NativeChannel.Box, false, (b, v, l) =>
        {
            // CSS: the `outline` shorthand sets width, style and colour; the offset is its own longhand and is
            // written only when the MOSS value has one.
            StrokeValue stroke = (StrokeValue)v;
            b.OutlineStyle = LINE_STYLE[stroke.LineStyle];
            b.OutlineWidth = stroke.IsNone ? 0 : l.Points(stroke.Width);
            b.OutlineColor = stroke.IsNone ? null : StrokeColor(stroke);
            if (stroke.Offset is { } offset)
            {
                b.OutlineOffset = l.Points(offset);
            }
        }),
        Map("transition", NativeChannel.Interaction, true, (b, v, _) => b.Transitions =
            ((TransitionListValue)v).Items
            .Select(item => new NativeTransition(item.Property, item.CssProperty, item.Duration.Milliseconds,
                item.Easing, item.Delay.Milliseconds))
            .ToImmutableArray()));

    private static readonly ImmutableDictionary<string, NativePropertyMapping> BY_NAME = Check(MAPPINGS);

    /// <summary>Every mapping, in registry order.</summary>
    public static ImmutableArray<NativePropertyMapping> All { get; } =
        // Check() has verified that every mapping names a registry property, so Find never returns null here.
        MAPPINGS.OrderBy(mapping => PropertyRegistry.Find(mapping.Name)!.Order).ToImmutableArray();

    /// <summary>The keywords the native side has decided about for each keyword property, honoured or reported
    /// (<see cref="ReportedKeywords"/>), for completeness checks against the registry.</summary>
    public static ImmutableSortedDictionary<string, ImmutableArray<string>> KeywordsByProperty { get; } =
        new Dictionary<string, ImmutableArray<string>>
        {
            ["display"] = DISPLAY.Keys.Concat(ReportedKeywords["display"]).Order(StringComparer.Ordinal)
                .ToImmutableArray(),
            ["direction"] = DIRECTION.Keys.Order(StringComparer.Ordinal).ToImmutableArray(),
            ["wrap"] = WRAP.Keys.Order(StringComparer.Ordinal).ToImmutableArray(),
            ["justify"] = NativeKeywordAlignment.JustifyKeywords,
            ["align"] = NativeKeywordAlignment.AlignKeywords,
            ["alignSelf"] = NativeKeywordAlignment.AlignSelfKeywords,
            ["overflow"] = OVERFLOW.Keys.Order(StringComparer.Ordinal).ToImmutableArray(),
            ["cursor"] = CURSOR.Keys.Concat(ReportedKeywords["cursor"]).Order(StringComparer.Ordinal)
                .ToImmutableArray(),
            ["textAlign"] = TEXT_ALIGN.Keys.Order(StringComparer.Ordinal).ToImmutableArray(),
        }.ToImmutableSortedDictionary(StringComparer.Ordinal);

    /// <summary>The mapping of a registry property, or null when it has no native meaning (Tier 2).</summary>
    public static NativePropertyMapping? Find(string name) => BY_NAME.GetValueOrDefault(name);

    internal static NativeLineStyle LineStyle(string keyword) => LINE_STYLE[keyword];

    internal static Color? NamedColor(string keyword) =>
        NamedColors.TryGetValue(keyword, out Color color) ? color : null;

    /// <summary>Whether <paramref name="keyword"/> is a keyword of <paramref name="property"/> (registry name)
    /// that validation reports instead of applying.</summary>
    internal static bool IsReported(string property, string keyword) =>
        ReportedKeywords.TryGetValue(property, out ImmutableArray<string> keywords)
        && keywords.Contains(keyword, StringComparer.Ordinal);

    // A border or outline colour: null stands for currentColor, which Build resolves against the node's final
    // text colour, as CSS computes it.
    private static Color? StrokeColor(StrokeValue stroke) => stroke.ColorName switch
    {
        null => stroke.Color,
        "currentColor" => null,
        { } name => NamedColor(name) ?? throw Unexpected("stroke colour", stroke),
    };

    private static ImmutableDictionary<string, NativePropertyMapping> Check(
        ImmutableArray<NativePropertyMapping> mappings)
    {
        ImmutableDictionary<string, NativePropertyMapping> byName =
            mappings.ToImmutableDictionary(mapping => mapping.Name, StringComparer.Ordinal);
        string[] missing = PropertyRegistry.All.Where(p => p.NativeSupported && !byName.ContainsKey(p.Name))
            .Select(p => p.Name).ToArray();
        string[] extra = byName.Keys.Where(name => PropertyRegistry.Find(name) is not { NativeSupported: true })
            .ToArray();
        if (missing.Length != 0 || extra.Length != 0)
        {
            throw new InvalidOperationException(
                "The native property map must cover exactly the native-supported registry properties. Missing: " +
                string.Join(", ", missing) + "; without a native-supported registry entry: " +
                string.Join(", ", extra) + ".");
        }

        return byName;
    }

    private static NativePropertyMapping Map(string name, NativeChannel channel, bool onInlineRun,
        NativeApply apply) => new NativePropertyMapping(name, channel, onInlineRun) { Apply = apply };

    private static ImmutableDictionary<string, T> Keywords<T>(params (string Keyword, T Value)[] entries) =>
        entries.ToImmutableDictionary(entry => entry.Keyword, entry => entry.Value, StringComparer.Ordinal);

    private static string Keyword(StyleValue value) => ((KeywordValue)value).Keyword;

    private static EdgeLengths Edges(NativeLengths lengths, EdgesValue edges) => new EdgeLengths(
        lengths.Layout(edges.Left), lengths.Layout(edges.Top), lengths.Layout(edges.Right),
        lengths.Layout(edges.Bottom));

    // Sizes: a length, auto, or `none` for max sizes. Native max sizes use Auto for "none".
    private static LayoutLength Size(NativeLengths lengths, StyleValue value) => value switch
    {
        LengthValue length => lengths.Layout(length.Length),
        KeywordValue { Keyword: "none" } => LayoutLength.Auto,
        _ => throw Unexpected("size", value),
    };

    private static NativeBackground? Background(NativeStyleBuilder builder, StyleValue value) => value switch
    {
        ColorValue color => new NativeBackground(color.Color, null),
        // CSS `background: none`: no image and the initial, transparent colour; natively, no background.
        KeywordValue { Keyword: "none" } => null,
        KeywordValue { Keyword: "currentColor" } => new NativeBackground(builder.Color, null),
        KeywordValue keyword => new NativeBackground(NamedColor(keyword.Keyword)
            ?? throw Unexpected("background", value), null),
        LinearGradientValue gradient => new NativeBackground(null, NativeGradients.Resolve(gradient,
            stop => stop.ColorName switch
            {
                null => stop.Color,
                "currentColor" => builder.Color,
                { } name => NamedColor(name) ?? throw Unexpected("background", value),
            })),
        _ => throw Unexpected("background", value),
    };

    private static int FontWeight(StyleValue value) => value switch
    {
        KeywordValue { Keyword: "normal" } => 400,
        KeywordValue { Keyword: "bold" } => 700,
        NumberValue number => (int)number.Value,
        _ => throw Unexpected("fontWeight", value),
    };

    internal static InvalidOperationException Unexpected(string property, StyleValue value) =>
        new InvalidOperationException($"`{property}` has no native mapping for the resolved value `{value}`.");
}

/// <summary>Length resolution for one node: px are points; em, rem, vw, vh and ch become points; % stays a
/// percentage for layout lengths (L5 resolves it against the containing block, as CSS does).</summary>
internal sealed class NativeLengths(double fontSize, double rootFontSize, NativeViewport viewport,
    Func<double>? zeroAdvance)
{
    public double FontSize => fontSize;

    public double Points(MossLength length) => length.Unit switch
    {
        Values.LengthUnit.Px => length.Value,
        Values.LengthUnit.Em => length.Value * fontSize,
        Values.LengthUnit.Rem => length.Value * rootFontSize,
        Values.LengthUnit.Vw => length.Value * viewport.Width / 100,
        Values.LengthUnit.Vh => length.Value * viewport.Height / 100,
        Values.LengthUnit.Ch => length.Value * (zeroAdvance ?? throw new InvalidOperationException(
            "ch reached resolution without font metrics; static validation reports LF1205."))(),
        _ => throw new InvalidOperationException($"`{length.ToCss()}` is not an absolute length here."),
    };

    public LayoutLength Layout(MossLength length) => length.Unit switch
    {
        Values.LengthUnit.Auto => LayoutLength.Auto,
        Values.LengthUnit.Percent => LayoutLength.Percent(length.Value),
        _ => LayoutLength.Points(Points(length)),
    };
}
