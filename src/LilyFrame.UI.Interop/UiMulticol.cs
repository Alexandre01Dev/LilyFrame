using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>How a multi-column container fills its columns and how a box breaks between them (<c>LF_UI_MULTICOL_*</c>).</summary>
[Flags]
public enum UiMulticolFlags : uint
{
    None = 0,
    /// <summary>The container's <c>column-fill: auto</c> (one column after the other in a definite height; else balanced).</summary>
    FillAuto = 1 << 0,
    /// <summary>A child's <c>column-span: all</c>.</summary>
    SpanAll = 1 << 1,
    /// <summary>A child's <c>break-inside: avoid</c> or <c>avoid-column</c>.</summary>
    AvoidBreakInside = 1 << 2,
    /// <summary>A child's <c>break-before: column</c>.</summary>
    BreakBefore = 1 << 3,
    /// <summary>A child's <c>break-after: column</c>.</summary>
    BreakAfter = 1 << 4,
    /// <summary>The container's <c>column-wrap: nowrap</c> (document ABI 50; with <see cref="WrapWrap"/> it is malformed).</summary>
    WrapNowrap = 1 << 5,
    /// <summary>The container's <c>column-wrap: wrap</c> (document ABI 50).</summary>
    WrapWrap = 1 << 6,
    /// <summary>A child's <c>break-before: avoid</c> or <c>avoid-column</c> (document ABI 50).</summary>
    AvoidBreakBefore = 1 << 7,
    /// <summary>A child's <c>break-after: avoid</c> or <c>avoid-column</c> (document ABI 50).</summary>
    AvoidBreakAfter = 1 << 8,
}

/// <summary>CSS <c>column-rule-style</c> (<c>LF_UI_RULE_*</c>), in CSS's order: what the host draws for a rule.</summary>
public enum UiColumnRule : uint
{
    None = 0,
    Hidden = 1,
    Dotted = 2,
    Dashed = 3,
    Solid = 4,
    Double = 5,
    Groove = 6,
    Ridge = 7,
    Inset = 8,
    Outset = 9,
}

/// <summary>
/// A box's columns (<c>lf_ui_multicol</c>, 40 bytes since document ABI 50), sent with <see cref="UiExtras.Multicol"/>: a
/// multi-column container's <c>column-count</c> (0 is <c>auto</c>, at most <see cref="MaxCount"/>),
/// <c>column-width</c> and <c>column-height</c> in points (0 is <c>auto</c>), <c>column-fill</c>, <c>column-wrap</c> and rule; a child's breaks. The gap between
/// columns is the style's <see cref="UiStyle.ColumnGap"/> (<c>normal</c> is 1em, resolved by the host). Sizes are
/// finite and not negative.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct UiMulticol : IEquatable<UiMulticol>
{
    /// <summary>The most columns a container may ask for.</summary>
    public const uint MaxCount = 65535;

    public uint ColumnCount;
    public UiMulticolFlags Flags;
    public double ColumnWidth;
    public double RuleWidth;
    public uint RuleRgba;
    public UiColumnRule RuleStyle;
    /// <summary>The container's <c>column-height</c> in points, 0 for <c>auto</c> (document ABI 50).</summary>
    public double ColumnHeight;

    /// <summary>A multi-column container: a count or a width.</summary>
    public readonly bool IsContainer => ColumnCount > 0 || ColumnWidth > 0;

    public readonly bool Equals(UiMulticol other) =>
        ColumnCount == other.ColumnCount && Flags == other.Flags && ColumnWidth.Equals(other.ColumnWidth)
        && RuleWidth.Equals(other.RuleWidth) && RuleRgba == other.RuleRgba && RuleStyle == other.RuleStyle
        && ColumnHeight.Equals(other.ColumnHeight);

    public override readonly bool Equals(object? obj) => obj is UiMulticol other && Equals(other);

    public override readonly int GetHashCode() =>
        HashCode.Combine(ColumnCount, Flags, ColumnWidth, RuleWidth, RuleRgba, RuleStyle, ColumnHeight);

    public static bool operator ==(UiMulticol left, UiMulticol right) => left.Equals(right);

    public static bool operator !=(UiMulticol left, UiMulticol right) => !left.Equals(right);
}
