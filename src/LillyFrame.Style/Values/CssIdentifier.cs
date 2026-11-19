using System.Globalization;
using System.Text;

namespace LillyFrame.Style.Values;

/// <summary>Injective CSS identifier escaping for valid decoded names; this is not CSS string serialization.</summary>
internal static class CssIdentifier
{
    public static bool IsRepresentable(string value)
    {
        if (string.IsNullOrEmpty(value))
        {
            return false;
        }

        for (int index = 0; index < value.Length; index++)
        {
            char c = value[index];
            if (c == '\0')
            {
                return false;
            }

            if (char.IsHighSurrogate(c) && index + 1 < value.Length && char.IsLowSurrogate(value[index + 1]))
            {
                index++;
            }
            else if (char.IsSurrogate(c))
            {
                return false;
            }
        }

        return true;
    }

    public static string KeyframesName(string name) => Serialize("lf-kf-" + name);

    public static string Serialize(string value)
    {
        if (!IsRepresentable(value))
        {
            throw new ArgumentException("A CSS identifier needs nonempty Unicode scalars without NUL.", nameof(value));
        }

        StringBuilder text = new StringBuilder();
        int index = 0;
        foreach (Rune rune in value.EnumerateRunes())
        {
            int scalar = rune.Value;
            bool leadingDigit = scalar is >= '0' and <= '9'
                && (index == 0 || index == 1 && value[0] == '-');
            if (!leadingDigit && (scalar is >= 'a' and <= 'z' or >= 'A' and <= 'Z' or >= '0' and <= '9'
                    or '_' or '-' || scalar >= 0xa0) && !(value.Length == 1 && scalar == '-'))
            {
                text.Append(rune.ToString());
            }
            else
            {
                // A terminated escape is unambiguous before a following hex digit or literal whitespace.
                text.Append('\\').Append(scalar.ToString("x", CultureInfo.InvariantCulture)).Append(' ');
            }

            index++;
        }

        return text.ToString();
    }
}
