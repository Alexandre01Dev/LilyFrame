namespace LilyFrame.Layout;

/// <summary>A CSS length. Percent values use 0–100, not 0–1. The default value is auto.</summary>
public readonly record struct Length
{
    public LengthUnit Unit { get; }
    public double Value { get; }
    private Length(LengthUnit unit, double value) {
        if (!double.IsFinite(value)) {
            throw new ArgumentOutOfRangeException(nameof(value), "Lengths must be finite.");
        }
        Unit = unit;
        Value = value;
    }

    public static Length Auto => default;
    public static Length Zero => Points(0);
    public static Length Points(double value) => new(LengthUnit.Points, value);
    public static Length Percent(double value) => new(LengthUnit.Percent, value);
    /// <summary>
    /// Its points, or its percentage of <paramref name="reference"/>, in Chromium's layout unit (<see cref="LayoutUnit"/>):
    /// the percentage taken in floats, as Chromium's <c>MinimumValueForLength</c> and the Rust core do.
    /// </summary>
    internal double? Resolve(double? reference) => Unit switch {
        LengthUnit.Points => LayoutUnit(Value),
        LengthUnit.Percent when reference.HasValue => LayoutUnit((float)reference.Value * (float)Value / 100f),
        _ => null
    };

    /// <summary>
    /// <paramref name="value"/> taken as a float and truncated to 1/64 px toward zero (Chromium's <c>LayoutUnit(float)</c>;
    /// Edge 158 lays out <c>width: 33.999px</c> 33.984375 wide), as the Rust core's <c>layout_unit</c>. Past that unit's
    /// range (2^25 px) it stays as it is.
    /// </summary>
    internal static double LayoutUnit(double value) =>
        Math.Abs(value) < 33_554_432 ? MathF.Truncate((float)value * 64f) / 64.0 : value;

    /// <summary>
    /// <paramref name="value"/> divided by <paramref name="count"/> as Chromium divides its layout unit by a whole number: its
    /// 64ths (rounded to the nearest first) divided and truncated toward zero, as the Rust core's <c>unit_div</c>
    /// (space-evenly shares, centering).
    /// </summary>
    internal static double UnitDiv(double value, int count) =>
        !double.IsFinite(value) || count == 0 ? value
            : Math.Truncate(Math.Round(value * 64, MidpointRounding.AwayFromZero) / count) / 64;
}

public enum LengthUnit { Auto, Points, Percent }

/// <summary>Physical, clockwise-independent edges in points.</summary>
public readonly record struct Edges(double Left = 0, double Top = 0, double Right = 0, double Bottom = 0)
{
    public double Horizontal => Left + Right;
    public double Vertical => Top + Bottom;
    public static Edges All(double value) => new(value, value, value, value);
}

/// <summary>Physical edge lengths. Percentage padding and margins refer to the containing inline width.</summary>
public readonly record struct EdgeLengths(Length Left, Length Top, Length Right, Length Bottom)
{
    public static EdgeLengths Zero => All(Length.Zero);
    public static EdgeLengths Auto => All(Length.Auto);
    public static EdgeLengths All(Length value) => new(value, value, value, value);
    public static EdgeLengths Symmetric(Length horizontal, Length vertical) => new(horizontal, vertical, horizontal, vertical);
    internal Edges Resolve(double? width) => new(
        Left.Resolve(width) ?? 0, Top.Resolve(width) ?? 0, Right.Resolve(width) ?? 0, Bottom.Resolve(width) ?? 0);
}

public readonly record struct LayoutSize(double Width, double Height);
public readonly record struct LayoutRect(double X, double Y, double Width, double Height)
{
    public double Right => X + Width;
    public double Bottom => Y + Height;
}

/// <summary>Containing-block dimensions in points. Null means indefinite, never infinity.</summary>
public readonly record struct LayoutConstraints(double? Width = null, double? Height = null);
