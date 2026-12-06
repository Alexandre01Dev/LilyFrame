using System.Collections.Immutable;
using System.Globalization;
using System.Text;

namespace LilyFrame.Style.Values;

/// <summary>
/// A typed, resolved style value. Two values are equivalent exactly when their canonical <see cref="ToCss"/> texts
/// are equal; CSS emission hashes that text, so it must be deterministic and culture-invariant.
/// </summary>
public abstract record StyleValue
{
    /// <summary>Canonical CSS value text (without property name).</summary>
    public abstract string ToCss();

    public sealed override string ToString() => ToCss();
}

public sealed record KeywordValue(string Keyword) : StyleValue
{
    public override string ToCss() => Keyword;
}

public sealed record NumberValue(double Value) : StyleValue
{
    public override string ToCss() => CssNumber.Format(Value);
}

public sealed record BoolValue(bool Value) : StyleValue
{
    public override string ToCss() => Value ? "true" : "false";
}

public sealed record LengthValue(Length Length) : StyleValue
{
    public override string ToCss() => Length.ToCss();
}

public sealed record ColorValue(Color Color) : StyleValue
{
    public override string ToCss() => Color.ToCss();
}

/// <summary>top/right/bottom/left lengths (padding, margin); emitted in the shortest CSS form.</summary>
public sealed record EdgesValue(Length Top, Length Right, Length Bottom, Length Left) : StyleValue
{
    public static EdgesValue FromCss(IReadOnlyList<Length> values) => values.Count switch
    {
        1 => new EdgesValue(values[0], values[0], values[0], values[0]),
        2 => new EdgesValue(values[0], values[1], values[0], values[1]),
        3 => new EdgesValue(values[0], values[1], values[2], values[1]),
        4 => new EdgesValue(values[0], values[1], values[2], values[3]),
        _ => throw new ArgumentException("1 to 4 values expected.", nameof(values)),
    };

    public override string ToCss()
    {
        string t = Top.ToCss(), r = Right.ToCss(), b = Bottom.ToCss(), l = Left.ToCss();
        if (r == l)
        {
            if (t == b)
            {
                return t == r ? t : $"{t} {r}";
            }

            return $"{t} {r} {b}";
        }

        return $"{t} {r} {b} {l}";
    }
}

/// <summary>Corner radii: top-left, top-right, bottom-right, bottom-left (CSS order).</summary>
public sealed record CornersValue(Length TopLeft, Length TopRight, Length BottomRight, Length BottomLeft) : StyleValue
{
    public static CornersValue FromCss(IReadOnlyList<Length> values) => values.Count switch
    {
        1 => new CornersValue(values[0], values[0], values[0], values[0]),
        2 => new CornersValue(values[0], values[1], values[0], values[1]),
        3 => new CornersValue(values[0], values[1], values[2], values[1]),
        4 => new CornersValue(values[0], values[1], values[2], values[3]),
        _ => throw new ArgumentException("1 to 4 values expected.", nameof(values)),
    };

    public override string ToCss() =>
        new EdgesValue(TopLeft, TopRight, BottomRight, BottomLeft).ToCss();
}

/// <summary>A gradient stop. A named colour (<c>currentColor</c>, <c>transparent</c>, <c>red</c>…) keeps its name
/// in <see cref="ColorName"/>; <see cref="Color"/> is then a placeholder.</summary>
public sealed record GradientStop(Color Color, Length? Position)
{
    /// <summary>The CSS colour keyword of a named stop, or null for a literal colour.</summary>
    public string? ColorName { get; init; }

    /// <summary>The stop's colour as CSS text.</summary>
    public string ColorCss => ColorName ?? Color.ToCss();
}

/// <summary>linear-gradient(angle, stops…).</summary>
public sealed record LinearGradientValue(Angle Angle, ImmutableArray<GradientStop> Stops) : StyleValue
{
    public override string ToCss()
    {
        StringBuilder builder = new StringBuilder("linear-gradient(");
        builder.Append(Angle.ToCss());
        foreach (GradientStop stop in Stops)
        {
            builder.Append(", ").Append(stop.ColorCss);
            if (stop.Position is { } position)
            {
                builder.Append(' ').Append(position.ToCss());
            }
        }

        return builder.Append(')').ToString();
    }
}

/// <summary>A border or outline: width, line style, colour, and (outline only) offset.</summary>
public sealed record StrokeValue(Length Width, string LineStyle, Color Color, Length? Offset = null) : StyleValue
{
    public static StrokeValue None { get; } = new StrokeValue(Length.Zero, "none", Values.Color.Transparent);

    /// <summary>
    /// <c>border: 0</c>: a zero width, and CSS's initial style (<c>none</c>) and colour. It draws what
    /// <see cref="None"/> draws; the two differ once a <c>border-style</c> is set beside them, so each is emitted
    /// as written.
    /// </summary>
    public static StrokeValue Zero { get; } = new StrokeValue(Length.Zero, "none", Values.Color.Transparent)
    {
        IsZeroWidth = true,
    };

    /// <summary>The CSS colour keyword of a named colour (<c>currentColor</c>, <c>transparent</c>, <c>red</c>…),
    /// or null for a literal colour; <see cref="Color"/> is then a placeholder.</summary>
    public string? ColorName { get; init; }

    /// <summary>Whether the value was written as the width <c>0</c> alone (<see cref="Zero"/>).</summary>
    public bool IsZeroWidth { get; init; }

    public bool IsNone => LineStyle == "none";

    /// <summary>The CSS shorthand value (without the outline offset, emitted separately).</summary>
    public override string ToCss() => IsZeroWidth ? "0"
        : IsNone ? "none"
        : $"{Width.ToCss()} {LineStyle} {ColorName ?? Color.ToCss()}";
}

public sealed record ShadowLayer(Length X, Length Y, Length Blur, Length Spread, Color Color, bool Inset)
{
    public string ToCss()
    {
        StringBuilder builder = new StringBuilder();
        if (Inset)
        {
            builder.Append("inset ");
        }

        builder.Append(X.ToCss()).Append(' ').Append(Y.ToCss()).Append(' ').Append(Blur.ToCss());
        if (Spread.Value != 0)
        {
            builder.Append(' ').Append(Spread.ToCss());
        }

        return builder.Append(' ').Append(Color.ToCss()).ToString();
    }
}

/// <summary>A box-shadow list; empty means <c>none</c>.</summary>
public sealed record ShadowListValue(ImmutableArray<ShadowLayer> Layers) : StyleValue
{
    public override string ToCss() =>
        Layers.IsDefaultOrEmpty ? "none" : string.Join(", ", Layers.Select(layer => layer.ToCss()));
}

public sealed record TransitionItem(string Property, string CssProperty, Duration Duration, Easing Easing,
    Duration Delay)
{
    public string ToCss()
    {
        string text = $"{CssProperty} {Duration.ToCss()} {Easing.ToCss()}";
        return Delay.Milliseconds != 0 ? $"{text} {Delay.ToCss()}" : text;
    }
}

/// <summary>A transition list; empty means <c>none</c>.</summary>
public sealed record TransitionListValue(ImmutableArray<TransitionItem> Items) : StyleValue
{
    public override string ToCss() =>
        Items.IsDefaultOrEmpty ? "none" : string.Join(", ", Items.Select(item => item.ToCss()));
}

/// <summary>A font-family list; names that are not simple identifiers use the shared CSS string serializer.</summary>
public sealed record FontFamilyValue(ImmutableArray<string> Families) : StyleValue
{
    private static readonly HashSet<string> GENERIC = new HashSet<string>(StringComparer.Ordinal)
    {
        "serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "ui-sans-serif", "ui-serif",
        "ui-monospace", "ui-rounded", "emoji", "math",
    };

    public override string ToCss() => string.Join(", ", Families.Select(family =>
        GENERIC.Contains(family) || IsSimpleIdentifier(family) ? family : CssString.Serialize(family)));

    private static bool IsSimpleIdentifier(string family) =>
        family.Length > 0 && (char.IsLetter(family[0]) || family[0] == '-' && family.Length > 1
            && (char.IsLetter(family[1]) || family[1] == '-'))
        && family.All(c => char.IsLetterOrDigit(c) || c == '-');
}

/// <summary>One function of a transform or filter list, with CSS-ready arguments.</summary>
public sealed record CssFunction(string Name, ImmutableArray<string> Arguments)
{
    public string ToCss() => $"{Name}({string.Join(", ", Arguments)})";
}

/// <summary>A space-separated list of transform/filter functions; empty means <c>none</c>.</summary>
public sealed record FunctionListValue(ImmutableArray<CssFunction> Functions) : StyleValue
{
    public override string ToCss() =>
        Functions.IsDefaultOrEmpty ? "none" : string.Join(" ", Functions.Select(f => f.ToCss()));
}

/// <summary>animation: name duration easing delay iterations direction fill-mode.</summary>
public sealed record AnimationValue(
    string Keyframes,
    Duration Duration,
    Easing Easing,
    Duration Delay,
    double? Iterations,
    string Direction,
    string FillMode) : StyleValue
{
    /// <summary>CSS text with the keyframes name already mapped by the emitter.</summary>
    public string ToCss(string cssKeyframesName)
    {
        string iterations = Iterations is { } count ? CssNumber.Format(count) : "infinite";
        return string.Create(CultureInfo.InvariantCulture,
            $"{cssKeyframesName} {Duration.ToCss()} {Easing.ToCss()} {Delay.ToCss()} " +
            $"{iterations} {Direction} {FillMode}");
    }

    public override string ToCss() => ToCss(CssIdentifier.Serialize(Keyframes));
}

/// <summary>gap: row gap and column gap (equal when written once).</summary>
public sealed record GapValue(Length Row, Length Column) : StyleValue
{
    public override string ToCss() => Row == Column ? Row.ToCss() : $"{Row.ToCss()} {Column.ToCss()}";
}

/// <summary>Grid column tracks validated before construction and stored in canonical CSS form.</summary>
public sealed record GridTemplateValue(ImmutableArray<string> Tracks) : StyleValue
{
    public override string ToCss() => Tracks.IsDefaultOrEmpty ? "none" : string.Join(" ", Tracks);
}

/// <summary>
/// A value checked by its property's grammar and kept as canonical CSS text, for properties whose parts no other
/// code reads (the <c>font</c> and <c>flex</c> shorthands, <c>border-color</c>, <c>transform-origin</c>,
/// <c>content</c>…).
/// </summary>
public sealed record CssTextValue(string Css) : StyleValue
{
    public override string ToCss() => Css;
}

/// <summary>
/// A value the browser resolves at run time, emitted as CSS text without a check against the property's grammar:
/// it contains <c>var()</c>, <c>env()</c> or a <c>calc()</c> the build cannot evaluate, or it is one of the
/// CSS-wide keywords <c>inherit</c>, <c>initial</c>, <c>unset</c>. The text is composed from checked atoms, so it
/// cannot close the declaration it is written in. It has no native meaning (LF1204).
/// </summary>
public sealed record RawCssValue(string Css) : StyleValue
{
    public override string ToCss() => Css;
}
