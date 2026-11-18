using System.Globalization;

namespace LillyFrame.Style.Values;

/// <summary>Canonical, culture-invariant number formatting shared by CSS emission and the formatter.</summary>
public static class CssNumber
{
    /// <summary>At most four decimals, no trailing zeros, no exponent, "-0" normalised to "0".</summary>
    public static string Format(double value)
    {
        double rounded = Math.Round(value, 4, MidpointRounding.AwayFromZero);
        if (rounded == 0)
        {
            return "0";
        }

        return rounded.ToString("0.####", CultureInfo.InvariantCulture);
    }
}
