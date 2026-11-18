namespace LillyFrame.Style.Values;

/// <summary>A timing function: a CSS keyword, cubic-bezier(x1, y1, x2, y2), or steps(n, position).</summary>
public sealed record Easing
{
    public static readonly IReadOnlyList<string> KEYWORDS =
        new[] { "linear", "ease", "ease-in", "ease-out", "ease-in-out", "step-start", "step-end" };

    private Easing(string css)
    {
        Css = css;
    }

    public string Css { get; }

    public static Easing Ease { get; } = new Easing("ease");

    public static Easing Keyword(string keyword)
    {
        if (!KEYWORDS.Contains(keyword))
        {
            throw new ArgumentException($"Unknown easing keyword '{keyword}'.", nameof(keyword));
        }

        return new Easing(keyword);
    }

    public static Easing CubicBezier(double x1, double y1, double x2, double y2) => new Easing(
        $"cubic-bezier({CssNumber.Format(x1)}, {CssNumber.Format(y1)}, " +
        $"{CssNumber.Format(x2)}, {CssNumber.Format(y2)})");

    public static Easing Steps(int count, string position) => new Easing($"steps({count}, {position})");

    public string ToCss() => Css;

    public override string ToString() => Css;
}
