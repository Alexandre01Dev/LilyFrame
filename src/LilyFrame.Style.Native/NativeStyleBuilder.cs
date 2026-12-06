using System.Collections.Immutable;
using LilyFrame.Layout;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Page;
using LilyFrame.Style.Values;
using LayoutLength = LilyFrame.Layout.Length;

namespace LilyFrame.Style.Native;

/// <summary>
/// The mutable state of one node while its declarations are applied in CSS precedence order. It starts from the
/// role's defaults (equal to the web base stylesheet) and the inherited values; each mapping overwrites the fields
/// of the CSS longhands it stands for, so the last writer wins field by field, as in the browser.
/// </summary>
internal sealed class NativeStyleBuilder
{
    public NativeStyleBuilder(NodeRole role, NodeKind kind, NativeTextStyle parent, NativeCursor parentCursor)
    {
        Display = role == NodeRole.Box ? Display.Flex : Display.Block;
        // Every CSS-inherited property starts from the parent's computed value (PropertyRegistry.InheritedNames,
        // plus white-space, ellipsis's inherited longhand). Letter spacing is already an absolute length and line
        // height a factor or an absolute length, so they inherit exactly as CSS computed values do.
        FontFamily = parent.FontFamily;
        FontSize = parent.FontSize;
        FontWeight = parent.FontWeight;
        LineHeight = parent.LineHeight;
        Color = parent.Color;
        LetterSpacing = parent.LetterSpacing;
        TextAlign = parent.Align;
        NoWrap = parent.NoWrap;
        // A link's own cursor is a pointer (the base stylesheet's `a` rule), which its runs then inherit.
        Cursor = kind == NodeKind.Link ? NativeCursor.Pointer : parentCursor;
        // Text decorations are not inherited but propagate into the runs of a link.
        Underline = kind == NodeKind.Link || (role == NodeRole.InlineRun && parent.Underline);
    }

    public Display Display { get; set; }

    public FlexDirection Direction { get; set; }

    public FlexWrap Wrap { get; set; }

    public string? Justify { get; set; }

    public string? AlignItems { get; set; }

    public string? AlignSelf { get; set; }

    public double Grow { get; set; }

    public double Shrink { get; set; } = 1;

    public LayoutLength Basis { get; set; } = LayoutLength.Auto;

    public LayoutLength Width { get; set; } = LayoutLength.Auto;

    public LayoutLength Height { get; set; } = LayoutLength.Auto;

    public LayoutLength MinWidth { get; set; } = LayoutLength.Auto;

    public LayoutLength MinHeight { get; set; } = LayoutLength.Auto;

    public LayoutLength MaxWidth { get; set; } = LayoutLength.Auto;

    public LayoutLength MaxHeight { get; set; } = LayoutLength.Auto;

    public EdgeLengths Padding { get; set; } = EdgeLengths.Zero;

    public EdgeLengths Margin { get; set; } = EdgeLengths.Zero;

    public LayoutLength RowGap { get; set; } = LayoutLength.Zero;

    public LayoutLength ColumnGap { get; set; } = LayoutLength.Zero;

    public Overflow Overflow { get; set; }

    public NativeBackground? Background { get; set; }

    public NativeLineStyle BorderStyle { get; set; }

    public double BorderWidth { get; set; }

    public Color? BorderColor { get; set; }

    public NativeCorners Radius { get; set; }

    public ImmutableArray<NativeShadow> Shadows { get; set; } = ImmutableArray<NativeShadow>.Empty;

    public double Opacity { get; set; } = 1;

    public NativeLineStyle OutlineStyle { get; set; }

    public double OutlineWidth { get; set; }

    public Color? OutlineColor { get; set; }

    public double OutlineOffset { get; set; }

    public ImmutableArray<string> FontFamily { get; set; }

    public double FontSize { get; set; }

    public int FontWeight { get; set; }

    public NativeLineHeight LineHeight { get; set; }

    public double LetterSpacing { get; set; }

    public NativeTextAlign TextAlign { get; set; }

    public Color Color { get; set; }

    public bool NoWrap { get; set; }

    public bool Ellipsis { get; set; }

    public bool Underline { get; }

    public NativeCursor Cursor { get; set; }

    public ImmutableArray<NativeTransition> Transitions { get; set; } = ImmutableArray<NativeTransition>.Empty;

    /// <summary>Freezes the node. Alignment keywords that depend on the flex flow (<c>start</c>, <c>end</c>) are
    /// mapped here, against this node's direction and wrap and, for <c>align-self</c>, its parent's wrap.</summary>
    public NativeStyle Build(LayoutStyle parentLayout)
    {
        // CSS computes the width of a border or outline whose style is none as zero.
        double borderWidth = BorderStyle == NativeLineStyle.None ? 0 : BorderWidth;
        LayoutStyle layout = new LayoutStyle
        {
            Display = Display,
            Direction = Direction,
            Wrap = Wrap,
            JustifyContent = Justify is null
                ? JustifyContent.FlexStart
                : NativeKeywordAlignment.Justify(Justify, Direction),
            AlignItems = AlignItems is null ? Align.Stretch : NativeKeywordAlignment.Align(AlignItems, Wrap),
            AlignSelf = AlignSelf is null ? Align.Auto : NativeKeywordAlignment.Align(AlignSelf, parentLayout.Wrap),
            Grow = Grow,
            Shrink = Shrink,
            Basis = Basis,
            Width = Width,
            Height = Height,
            MinWidth = MinWidth,
            MinHeight = MinHeight,
            MaxWidth = MaxWidth,
            MaxHeight = MaxHeight,
            Padding = Padding,
            Border = Edges.All(borderWidth),
            Margin = Margin,
            RowGap = RowGap,
            ColumnGap = ColumnGap,
            Overflow = Overflow,
        };
        NativeBoxPaint box = new NativeBoxPaint(
            Background,
            new NativeBorder(BorderStyle, BorderColor ?? Color),
            Radius,
            Shadows,
            Opacity,
            OutlineStyle == NativeLineStyle.None
                ? null
                : new NativeOutline(OutlineWidth, OutlineStyle, OutlineColor ?? Color, OutlineOffset));
        NativeTextStyle text = new NativeTextStyle(FontFamily, FontSize, FontWeight, LineHeight, LetterSpacing,
            TextAlign, Color, NoWrap, Ellipsis, Underline);
        return new NativeStyle(layout, box, text, Cursor, Transitions);
    }
}

/// <summary>
/// Flex alignment keywords. <c>flex-start</c>/<c>flex-end</c> follow the flex flow; <c>start</c>/<c>end</c> follow
/// the writing mode (left-to-right, top-to-bottom), so they swap when the axis they align on is reversed: the main
/// axis by <c>row-reverse</c>/<c>column-reverse</c>, the cross axis by <c>wrap-reverse</c>.
/// </summary>
internal static class NativeKeywordAlignment
{
    public static ImmutableArray<string> JustifyKeywords { get; } = ImmutableArray.Create(
        "center", "end", "flex-end", "flex-start", "space-around", "space-between", "space-evenly", "start");

    public static ImmutableArray<string> AlignKeywords { get; } = ImmutableArray.Create(
        "baseline", "center", "end", "flex-end", "flex-start", "start", "stretch");

    public static ImmutableArray<string> AlignSelfKeywords { get; } = AlignKeywords.Insert(0, "auto");

    public static JustifyContent Justify(string keyword, FlexDirection direction)
    {
        bool reversed = direction is FlexDirection.RowReverse or FlexDirection.ColumnReverse;
        return keyword switch
        {
            "flex-start" => JustifyContent.FlexStart,
            "flex-end" => JustifyContent.FlexEnd,
            "start" => reversed ? JustifyContent.FlexEnd : JustifyContent.FlexStart,
            "end" => reversed ? JustifyContent.FlexStart : JustifyContent.FlexEnd,
            "center" => JustifyContent.Center,
            "space-between" => JustifyContent.SpaceBetween,
            "space-around" => JustifyContent.SpaceAround,
            "space-evenly" => JustifyContent.SpaceEvenly,
            _ => throw new InvalidOperationException($"`justify: {keyword}` has no native mapping."),
        };
    }

    public static Align Align(string keyword, FlexWrap containerWrap)
    {
        bool reversed = containerWrap == FlexWrap.WrapReverse;
        return keyword switch
        {
            "auto" => Layout.Align.Auto,
            "flex-start" => Layout.Align.FlexStart,
            "flex-end" => Layout.Align.FlexEnd,
            "start" => reversed ? Layout.Align.FlexEnd : Layout.Align.FlexStart,
            "end" => reversed ? Layout.Align.FlexStart : Layout.Align.FlexEnd,
            "center" => Layout.Align.Center,
            "stretch" => Layout.Align.Stretch,
            _ => throw new InvalidOperationException(
                $"`{keyword}` alignment has no native mapping; static validation reports LF1204."),
        };
    }
}

/// <summary>CSS Images 3 §3.5.3 colour-stop fix-up for percentage (or zero) stop positions.</summary>
internal static class NativeGradients
{
    /// <param name="gradient">The gradient, its stop positions percentages or zero.</param>
    /// <param name="color">The colour of a stop; a named stop (<c>currentColor</c>) depends on the node.</param>
    public static NativeLinearGradient Resolve(LinearGradientValue gradient, Func<GradientStop, Color> color)
    {
        int count = gradient.Stops.Length;
        double?[] positions = new double?[count];
        for (int index = 0; index < count; index++)
        {
            positions[index] = gradient.Stops[index].Position switch
            {
                null => null,
                { Unit: Values.LengthUnit.Percent } percent => percent.Value / 100,
                { Value: 0 } => 0,
                { } other => throw new InvalidOperationException(
                    $"Gradient stop `{other.ToCss()}` needs the gradient line length; validation reports LF1204."),
            };
        }

        // 1. A missing first position is 0%, a missing last position 100%.
        positions[0] ??= 0;
        positions[count - 1] ??= 1;
        // 2. A position before an earlier one moves up to the largest earlier position.
        double largest = double.NegativeInfinity;
        for (int index = 0; index < count; index++)
        {
            if (positions[index] is { } position)
            {
                largest = Math.Max(largest, position);
                positions[index] = largest;
            }
        }

        // 3. Runs of missing positions are spaced evenly between their neighbours. The first and last positions
        // are set, so every run has a set position on each side.
        double[] offsets = new double[count];
        int previous = 0;
        for (int index = 0; index < count; index++)
        {
            if (positions[index] is not { } position)
            {
                continue;
            }

            offsets[index] = position;
            for (int fill = previous + 1; fill < index; fill++)
            {
                offsets[fill] = offsets[previous] + ((position - offsets[previous]) * (fill - previous)
                    / (index - previous));
            }

            previous = index;
        }

        return new NativeLinearGradient(gradient.Angle.Degrees, gradient.Stops
            .Select((stop, index) => new NativeGradientStop(color(stop), offsets[index]))
            .ToImmutableArray());
    }
}
