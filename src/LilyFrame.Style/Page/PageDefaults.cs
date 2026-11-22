using System.Collections.Immutable;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Page;

/// <summary>
/// The values a LilyFrame page starts from: the inherited font and colour values above the root node, and the
/// root font size that <c>rem</c> refers to (the other inherited properties start from their CSS initial values,
/// see <see cref="PageBaseStylesheet"/>). The web base stylesheet writes them on <c>html</c>; the native resolver
/// uses them as the root node's parent. One record feeds both targets, so they cannot start from different values.
/// </summary>
public sealed record PageDefaults
{
    /// <summary>The standard defaults: 16px generic <c>sans-serif</c>, line height 1.2, weight 400, black text.
    /// </summary>
    public static PageDefaults Standard { get; } = new PageDefaults();

    /// <summary>Font family list, first choice first. A generic family (<c>sans-serif</c>) is mapped by the host
    /// font system on native and by the browser on the web.</summary>
    public ImmutableArray<string> FontFamily { get; init; } = ImmutableArray.Create("sans-serif");

    /// <summary>Root font size in CSS pixels; also the size <c>rem</c> refers to.</summary>
    public double FontSize { get; init; } = 16;

    /// <summary>Unitless line-height factor inherited by every node that sets none (CSS <c>normal</c> is
    /// font-dependent, so it is never used).</summary>
    public double LineHeight { get; init; } = 1.2;

    /// <summary>Font weight, 100 to 900 in steps of 100.</summary>
    public int FontWeight { get; init; } = 400;

    /// <summary>Text colour.</summary>
    public Color Color { get; init; } = Color.FromRgb(0, 0, 0);

    /// <summary>Throws <see cref="ArgumentException"/> for values no browser or host could honour. These are host
    /// configuration, not user input.</summary>
    public void Validate()
    {
        if (FontFamily.IsDefaultOrEmpty || FontFamily.Any(string.IsNullOrWhiteSpace))
        {
            throw new ArgumentException("PageDefaults.FontFamily needs at least one non-empty family name.");
        }

        if (!double.IsFinite(FontSize) || FontSize <= 0)
        {
            throw new ArgumentException("PageDefaults.FontSize must be finite and positive.");
        }

        if (!double.IsFinite(LineHeight) || LineHeight < 0)
        {
            throw new ArgumentException("PageDefaults.LineHeight must be finite and nonnegative.");
        }

        if (FontWeight is < 100 or > 900 || FontWeight % 100 != 0)
        {
            throw new ArgumentException("PageDefaults.FontWeight must be 100 to 900 in steps of 100.");
        }

        if (!double.IsFinite(Color.A) || Color.A is < 0 or > 1)
        {
            throw new ArgumentException("PageDefaults.Color alpha must be within 0 and 1.");
        }
    }
}
