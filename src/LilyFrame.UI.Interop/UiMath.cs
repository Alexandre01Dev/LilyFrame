using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>
/// Which MathML Core layout lays out a <see cref="UiDisplay.Math"/> box (<c>LF_UI_MATH_*</c>, document ABI 42); see
/// <see cref="UiMath"/> for each kind's parameters.
/// </summary>
public enum UiMathKind : uint
{
    /// <summary>Not a MathML box (no <see cref="UiExtras.Math"/>).</summary>
    None = 0,
    /// <summary><c>mrow</c> and the elements laid out as one: its children side by side on one baseline.</summary>
    Row = 1,
    /// <summary>A token (<c>mi</c>, <c>mn</c>, <c>mo</c>, <c>mtext</c>, <c>ms</c>): its text, its box its ink's.</summary>
    Token = 2,
    Fraction = 3,
    Sub = 4,
    Sup = 5,
    SubSup = 6,
    Under = 7,
    Over = 8,
    UnderOver = 9,
    Sqrt = 10,
    Root = 11,
    /// <summary><c>mspace</c>.</summary>
    Space = 12,
    /// <summary><c>mpadded</c>.</summary>
    Padded = 13,
    /// <summary><c>mtable</c>: an inline table whose middle is on the math axis.</summary>
    Table = 14,
    /// <summary>A rule its parent sizes and places (a fraction's bar, a radical's overbar).</summary>
    Bar = 15,
    /// <summary>A radical's sign: a token its parent places.</summary>
    Surd = 16,
}

/// <summary><see cref="UiMath.Flags"/> bits (<c>LF_UI_MATH_FLAG_*</c>).</summary>
[Flags]
public enum UiMathFlags : uint
{
    None = 0,
    /// <summary>A fraction of no thickness: a stack.</summary>
    Stack = 1u << 0,
    /// <summary>A script's or a limit's base is an embellished large operator.</summary>
    LargeOpBase = 1u << 1,
    Accent = 1u << 2,
    AccentUnder = 1u << 3,
    /// <summary>An underscript or overscript is a limit (a large or stretchy base), else a bar.</summary>
    UnderLimit = 1u << 4,
    OverLimit = 1u << 5,
    /// <summary>A token or an overscript has a top accent attachment (else half its width).</summary>
    TopAccent = 1u << 6,
    /// <summary>An <c>mpadded</c> keeps its content's width, height or depth.</summary>
    AutoWidth = 1u << 7,
    AutoHeight = 1u << 8,
    AutoDepth = 1u << 9,
    /// <summary>A block <c>math</c>: its content centred in its box.</summary>
    Center = 1u << 10,
}

/// <summary>The fields of a node an operation sets beside its style (<c>LF_UI_EXTRA_*</c>, document ABI 42).</summary>
[Flags]
public enum UiExtras : uint
{
    None = 0,
    /// <summary><see cref="UiOperation.Math"/>.</summary>
    Math = 1,
    /// <summary><see cref="UiOperation.Multicol"/> (document ABI 44).</summary>
    Multicol = 2,
    /// <summary>A float's shape, <see cref="UiOperation.ShapeOffset"/> (document ABI 52); this binding sends none.</summary>
    Shape = 4,
    /// <summary>What the node is to depth, <see cref="UiOperation.DepthOffset"/> (document ABI 52); this binding sends none.</summary>
    Depth = 8,
}

/// <summary>
/// A MathML box's layout (<c>lf_ui_math</c>, 64 bytes, document ABI 42): its kind, flags and fourteen parameters in
/// points, resolved by the host from the font's OpenType MATH table, <c>math-style</c>, <c>math-shift</c> and the
/// operator dictionary. Parameters by kind:
/// <list type="bullet">
/// <item>Token, Surd: ink ascent, ink descent, italic correction, top accent attachment.</item>
/// <item>Fraction: thickness, numerator shift (a stack's top shift), numerator gap (a stack's gap min), denominator
/// shift (a stack's bottom shift), denominator gap, axis height.</item>
/// <item>Sub, Sup, SubSup: subscript shift down, subscript top max, subscript baseline drop min, superscript shift up,
/// superscript bottom min, superscript baseline drop max, sub/superscript gap min, superscript bottom max with
/// subscript, space after script, the base's italic correction.</item>
/// <item>Under, Over, UnderOver: underscript shift min, gap, extra descender; overscript shift min, gap, extra
/// ascender; accent base height; the base's italic correction; the overscript's top accent attachment.</item>
/// <item>Sqrt, Root: vertical gap, rule thickness, extra ascender, kern before degree, kern after degree, degree
/// bottom raise (a fraction).</item>
/// <item>Space: width, height, depth. Padded: width, height, depth, lspace, voffset. Table: axis height.</item>
/// </list>
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct UiMath : IEquatable<UiMath>
{
    /// <summary>How many parameters it carries.</summary>
    public const int ParameterCount = 14;

    public UiMathKind Kind;
    public UiMathFlags Flags;
    private fixed float _parameters[ParameterCount];

    public UiMath(UiMathKind kind, UiMathFlags flags, ReadOnlySpan<float> parameters)
    {
        if (parameters.Length > ParameterCount)
            throw new ArgumentOutOfRangeException(nameof(parameters));
        Kind = kind;
        Flags = flags;
        for (int i = 0; i < parameters.Length; i++)
            _parameters[i] = parameters[i] == 0 ? 0 : parameters[i];
    }

    /// <summary>A parameter, by index.</summary>
    public float this[int index]
    {
        readonly get => (uint)index < ParameterCount ? _parameters[index] : throw new ArgumentOutOfRangeException(nameof(index));
        set
        {
            if ((uint)index >= ParameterCount)
                throw new ArgumentOutOfRangeException(nameof(index));
            _parameters[index] = value == 0 ? 0 : value;
        }
    }

    public readonly bool Equals(UiMath other)
    {
        if (Kind != other.Kind || Flags != other.Flags)
            return false;
        for (int i = 0; i < ParameterCount; i++)
        {
            if (BitConverter.SingleToInt32Bits(this[i]) != BitConverter.SingleToInt32Bits(other[i]))
                return false;
        }
        return true;
    }

    public override readonly bool Equals(object? obj) => obj is UiMath other && Equals(other);

    public override readonly int GetHashCode()
    {
        HashCode hash = new();
        hash.Add(Kind);
        hash.Add(Flags);
        for (int i = 0; i < ParameterCount; i++)
            hash.Add(BitConverter.SingleToInt32Bits(this[i]));
        return hash.ToHashCode();
    }

    public static bool operator ==(UiMath left, UiMath right) => left.Equals(right);

    public static bool operator !=(UiMath left, UiMath right) => !left.Equals(right);
}
