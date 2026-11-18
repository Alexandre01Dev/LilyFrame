using System.Globalization;

namespace LillyFrame.Style.Values;

/// <summary>An sRGB colour with 8-bit channels and a 0..1 alpha.</summary>
public readonly record struct Color(byte R, byte G, byte B, double A)
{
    public static Color Transparent => new Color(0, 0, 0, 0);

    public static Color FromRgb(byte r, byte g, byte b) => new Color(r, g, b, 1);

    /// <summary>Parses #rgb, #rgba, #rrggbb or #rrggbbaa (without validation of the leading '#').</summary>
    public static bool TryParseHex(string hex, out Color color)
    {
        color = default;
        string digits = hex.StartsWith('#') ? hex[1..] : hex;
        if (digits.Length is not (3 or 4 or 6 or 8) || !digits.All(Uri.IsHexDigit))
        {
            return false;
        }

        if (digits.Length <= 4)
        {
            digits = string.Concat(digits.Select(c => new string(c, 2)));
        }

        byte Channel(int index) => byte.Parse(digits.AsSpan(index * 2, 2), NumberStyles.HexNumber,
            CultureInfo.InvariantCulture);

        double alpha = digits.Length == 8 ? Channel(3) / 255.0 : 1;
        color = new Color(Channel(0), Channel(1), Channel(2), Math.Round(alpha, 4));
        return true;
    }

    /// <summary>HSL (h in degrees, s and l in 0..1) to sRGB.</summary>
    public static Color FromHsl(double hue, double saturation, double lightness, double alpha)
    {
        double h = ((hue % 360) + 360) % 360 / 360.0;
        double s = Math.Clamp(saturation, 0, 1);
        double l = Math.Clamp(lightness, 0, 1);
        double q = l < 0.5 ? l * (1 + s) : l + s - (l * s);
        double p = (2 * l) - q;

        double Channel(double t)
        {
            t = t < 0 ? t + 1 : t > 1 ? t - 1 : t;
            double v = t < 1.0 / 6 ? p + ((q - p) * 6 * t)
                : t < 0.5 ? q
                : t < 2.0 / 3 ? p + ((q - p) * ((2.0 / 3) - t) * 6)
                : p;
            return Math.Round(v * 255, MidpointRounding.AwayFromZero);
        }

        return new Color((byte)Channel(h + (1.0 / 3)), (byte)Channel(h), (byte)Channel(h - (1.0 / 3)),
            Math.Round(Math.Clamp(alpha, 0, 1), 4));
    }

    /// <summary>Canonical CSS: lowercase #rrggbb when opaque, otherwise rgba(r, g, b, a).</summary>
    public string ToCss()
    {
        if (A >= 1)
        {
            return string.Create(CultureInfo.InvariantCulture, $"#{R:x2}{G:x2}{B:x2}");
        }

        return string.Create(CultureInfo.InvariantCulture, $"rgba({R}, {G}, {B}, {CssNumber.Format(A)})");
    }

    public override string ToString() => ToCss();
}
