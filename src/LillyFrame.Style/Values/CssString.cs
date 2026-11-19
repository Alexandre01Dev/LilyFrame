using System.Globalization;
using System.Text;

namespace LillyFrame.Style.Values;

/// <summary>Serializes a decoded value as one CSS Syntax string token, never as HTML or MOSS source.</summary>
internal static class CssString
{
    public static string Serialize(string value)
    {
        StringBuilder text = new StringBuilder("\"");
        foreach (Rune rune in value.EnumerateRunes())
        {
            int scalar = rune.Value;
            if (scalar is '"' or '\\')
            {
                text.Append('\\').Append((char)scalar);
            }
            else if (scalar == 0 || scalar < 0x20 || scalar is >= 0x7f and <= 0x9f)
            {
                // CSS cannot represent U+0000: both raw NUL and a zero escape parse as U+FFFD. Always terminate
                // hexadecimal escapes so a following digit/hex letter (or a real space) cannot be consumed.
                text.Append('\\').Append((scalar == 0 ? 0xfffd : scalar).ToString("x", CultureInfo.InvariantCulture))
                    .Append(' ');
            }
            else
            {
                // EnumerateRunes preserves Unicode scalars, including emoji; lone UTF-16 surrogates become U+FFFD.
                text.Append(rune.ToString());
            }
        }

        return text.Append('"').ToString();
    }
}
