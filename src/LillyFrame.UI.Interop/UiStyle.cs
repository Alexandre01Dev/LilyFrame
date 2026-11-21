using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

// Tags of the document ABI (lillyframe_ui.h). Each enumeration lists LillyFrame.Layout's members in
// declaration order, so a value converts between the two by its number. Rust refuses unknown tags.

/// <summary>Outer display type (<c>LF_UI_DISPLAY_*</c>).</summary>
public enum UiDisplay : uint
{
    /// <summary>A flex container.</summary>
    Flex = 0,
    /// <summary>A block container: children stack vertically, as LillyFrame.Layout lays them out.</summary>
    Block = 1,
    /// <summary>Not laid out; the node and its subtree get empty boxes.</summary>
    None = 2,
}

/// <summary>Main axis of a flex container (<c>LF_UI_DIRECTION_*</c>).</summary>
public enum UiFlexDirection : uint
{
    /// <summary>Left to right.</summary>
    Row = 0,
    /// <summary>Right to left.</summary>
    RowReverse = 1,
    /// <summary>Top to bottom.</summary>
    Column = 2,
    /// <summary>Bottom to top.</summary>
    ColumnReverse = 3,
}

/// <summary>Line breaking of a flex container (<c>LF_UI_WRAP_*</c>).</summary>
public enum UiFlexWrap : uint
{
    /// <summary>One line.</summary>
    NoWrap = 0,
    /// <summary>Lines stack in the cross direction.</summary>
    Wrap = 1,
    /// <summary>Lines stack against the cross direction.</summary>
    WrapReverse = 2,
}

/// <summary>Main-axis distribution of free space (<c>LF_UI_JUSTIFY_*</c>).</summary>
public enum UiJustifyContent : uint
{
    /// <summary>Packed at the start.</summary>
    FlexStart = 0,
    /// <summary>Packed at the end.</summary>
    FlexEnd = 1,
    /// <summary>Centered.</summary>
    Center = 2,
    /// <summary>Space between items only.</summary>
    SpaceBetween = 3,
    /// <summary>Half spaces at the edges.</summary>
    SpaceAround = 4,
    /// <summary>Equal spaces, edges included.</summary>
    SpaceEvenly = 5,
}

/// <summary>Cross-axis alignment of items (<c>LF_UI_ALIGN_*</c>).</summary>
public enum UiAlign : uint
{
    /// <summary>The parent's <see cref="UiStyle.AlignItems"/>; valid for <see cref="UiStyle.AlignSelf"/> only.</summary>
    Auto = 0,
    /// <summary>Cross start.</summary>
    FlexStart = 1,
    /// <summary>Cross end.</summary>
    FlexEnd = 2,
    /// <summary>Centered.</summary>
    Center = 3,
    /// <summary>Stretched to the line when the cross size is auto.</summary>
    Stretch = 4,
    /// <summary>Laid out as <see cref="FlexEnd"/>: there is no text baseline yet.</summary>
    Baseline = 5,
}

/// <summary>Cross-axis distribution of flex lines (<c>LF_UI_ALIGN_CONTENT_*</c>).</summary>
public enum UiAlignContent : uint
{
    /// <summary>Packed at the start.</summary>
    FlexStart = 0,
    /// <summary>Packed at the end.</summary>
    FlexEnd = 1,
    /// <summary>Centered.</summary>
    Center = 2,
    /// <summary>Lines grow to fill the container.</summary>
    Stretch = 3,
    /// <summary>Space between lines only.</summary>
    SpaceBetween = 4,
    /// <summary>Half spaces at the edges.</summary>
    SpaceAround = 5,
    /// <summary>Equal spaces, edges included.</summary>
    SpaceEvenly = 6,
}

/// <summary>Positioning scheme (<c>LF_UI_POSITION_*</c>).</summary>
public enum UiPosition : uint
{
    /// <summary>In flow, offset by its insets.</summary>
    Relative = 0,
    /// <summary>Out of flow, placed in the parent's padding box by its insets.</summary>
    Absolute = 1,
}

/// <summary>
/// Overflow behaviour (<c>LF_UI_OVERFLOW_*</c>). Layout uses it only for automatic minimum sizes (hidden, scroll
/// and auto have none); nothing is clipped or scrolled yet.
/// </summary>
public enum UiOverflow : uint
{
    /// <summary>Visible.</summary>
    Visible = 0,
    /// <summary>Hidden.</summary>
    Hidden = 1,
    /// <summary>Scroll.</summary>
    Scroll = 2,
    /// <summary>Auto.</summary>
    Auto = 3,
    /// <summary>Clip.</summary>
    Clip = 4,
}

/// <summary>Box that sizes, basis and aspect ratio apply to (<c>LF_UI_BOX_SIZING_*</c>).</summary>
public enum UiBoxSizing : uint
{
    /// <summary>The content box.</summary>
    ContentBox = 0,
    /// <summary>The border box.</summary>
    BorderBox = 1,
}

/// <summary>How a node is sized (<c>LF_UI_CONTENT_*</c>).</summary>
public enum UiContentKind : uint
{
    /// <summary>By its style, as a box.</summary>
    None = 0,
    /// <summary>A leaf (text, an image) whose content box <see cref="IUiMeasurer"/> sizes; it has no children.</summary>
    Measured = 1,
}

/// <summary>Unit of a <see cref="UiLength"/> (<c>LF_UI_LENGTH_*</c>).</summary>
public enum UiLengthUnit : uint
{
    /// <summary>Automatic; the value is zero.</summary>
    Auto = 0,
    /// <summary>Device-independent points.</summary>
    Points = 1,
    /// <summary>0 to 100 of the containing block (margins and padding: of its width).</summary>
    Percent = 2,
}

/// <summary>A CSS length (<c>lf_ui_length</c>, 16 bytes). The default value is <see cref="Auto"/>.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiLength
{
    /// <summary>Unit.</summary>
    public readonly UiLengthUnit Unit;
    private readonly uint _reserved;
    /// <summary>Value in <see cref="Unit"/>; zero for <see cref="UiLengthUnit.Auto"/>.</summary>
    public readonly double Value;

    private UiLength(UiLengthUnit unit, double value)
    {
        Unit = unit;
        _reserved = 0;
        Value = value;
    }

    /// <summary>Automatic.</summary>
    public static UiLength Auto => default;

    /// <summary>Zero points.</summary>
    public static UiLength Zero => Points(0);

    /// <summary>A length in points.</summary>
    public static UiLength Points(double value) => new(UiLengthUnit.Points, value);

    /// <summary>A percentage, 0 to 100 (not 0 to 1).</summary>
    public static UiLength Percent(double value) => new(UiLengthUnit.Percent, value);
}

/// <summary>Physical edge lengths (<c>lf_ui_edge_lengths</c>, 64 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiEdgeLengths
{
    /// <summary>Left edge.</summary>
    public readonly UiLength Left;
    /// <summary>Top edge.</summary>
    public readonly UiLength Top;
    /// <summary>Right edge.</summary>
    public readonly UiLength Right;
    /// <summary>Bottom edge.</summary>
    public readonly UiLength Bottom;

    /// <summary>Edges in CSS physical order.</summary>
    public UiEdgeLengths(UiLength left, UiLength top, UiLength right, UiLength bottom)
    {
        Left = left;
        Top = top;
        Right = right;
        Bottom = bottom;
    }

    /// <summary>Zero points on every edge.</summary>
    public static UiEdgeLengths Zero => All(UiLength.Zero);

    /// <summary>Automatic on every edge.</summary>
    public static UiEdgeLengths Auto => default;

    /// <summary>The same length on every edge.</summary>
    public static UiEdgeLengths All(UiLength length) => new(length, length, length, length);
}

/// <summary>Physical edge sizes in points (<c>lf_ui_edges</c>, 32 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiEdges
{
    /// <summary>Left edge.</summary>
    public readonly double Left;
    /// <summary>Top edge.</summary>
    public readonly double Top;
    /// <summary>Right edge.</summary>
    public readonly double Right;
    /// <summary>Bottom edge.</summary>
    public readonly double Bottom;

    /// <summary>Edges in CSS physical order.</summary>
    public UiEdges(double left, double top, double right, double bottom)
    {
        Left = left;
        Top = top;
        Right = right;
        Bottom = bottom;
    }

    /// <summary>The same size on every edge.</summary>
    public static UiEdges All(double size) => new(size, size, size, size);
}

/// <summary>
/// A node's resolved flexbox style, color and content (<c>lf_ui_style</c>, 456 bytes, document ABI 3): the fields of
/// LillyFrame.Layout's <c>LayoutStyle</c>, plus <see cref="Rgba"/>, and <see cref="ContentKind"/> and
/// <see cref="Content"/> for a measured leaf. Start from <see cref="Initial"/>:
/// a zeroed record is not the initial style (its margins are auto, its shrink is 0 and its
/// <see cref="AlignItems"/> is <see cref="UiAlign.Auto"/>, which is invalid).
/// </summary>
/// <remarks>
/// Rust validates the style of every node of a batch's final tree as L5 does, and refuses the batch with
/// <see cref="UiDocumentStatus.InvalidStyle"/> otherwise: every number is finite; grow, shrink, border,
/// padding, gaps and every size are nonnegative (margins and insets may be negative); <see cref="AspectRatio"/>
/// is 0 (none) or positive; <see cref="AlignItems"/> is not <see cref="UiAlign.Auto"/>.
/// </remarks>
[StructLayout(LayoutKind.Sequential)]
public record struct UiStyle
{
    /// <summary>Outer display type.</summary>
    public UiDisplay Display;
    /// <summary>Main axis.</summary>
    public UiFlexDirection Direction;
    /// <summary>Line breaking.</summary>
    public UiFlexWrap Wrap;
    /// <summary>Main-axis distribution.</summary>
    public UiJustifyContent JustifyContent;
    /// <summary>Default cross-axis alignment of the children; never <see cref="UiAlign.Auto"/>.</summary>
    public UiAlign AlignItems;
    /// <summary>Cross-axis alignment of this node in its parent.</summary>
    public UiAlign AlignSelf;
    /// <summary>Cross-axis distribution of lines.</summary>
    public UiAlignContent AlignContent;
    /// <summary>Positioning scheme.</summary>
    public UiPosition Position;
    /// <summary>Overflow behaviour.</summary>
    public UiOverflow Overflow;
    /// <summary>Box that sizes, basis and aspect ratio apply to.</summary>
    public UiBoxSizing BoxSizing;
    /// <summary>Stable ascending visual order; the painter order keeps the child order.</summary>
    public int Order;
    /// <summary>Packed straight 0xRRGGBBAA; never affects layout.</summary>
    public uint Rgba;
    /// <summary>Flex grow factor.</summary>
    public double Grow;
    /// <summary>Flex shrink factor.</summary>
    public double Shrink;
    /// <summary>Preferred width / height; 0 means none.</summary>
    public double AspectRatio;
    /// <summary>Flex basis.</summary>
    public UiLength Basis;
    /// <summary>Preferred width.</summary>
    public UiLength Width;
    /// <summary>Preferred height.</summary>
    public UiLength Height;
    /// <summary>Minimum width; auto is the automatic minimum size.</summary>
    public UiLength MinWidth;
    /// <summary>Minimum height; auto is the automatic minimum size.</summary>
    public UiLength MinHeight;
    /// <summary>Maximum width; auto is none.</summary>
    public UiLength MaxWidth;
    /// <summary>Maximum height; auto is none.</summary>
    public UiLength MaxHeight;
    /// <summary>Gap between lines of a row container, or items of a column container.</summary>
    public UiLength RowGap;
    /// <summary>Gap between items of a row container, or lines of a column container.</summary>
    public UiLength ColumnGap;
    /// <summary>Padding.</summary>
    public UiEdgeLengths Padding;
    /// <summary>Margins; auto margins absorb free space.</summary>
    public UiEdgeLengths Margin;
    /// <summary>Insets of a relative or absolute node.</summary>
    public UiEdgeLengths Inset;
    /// <summary>Border widths.</summary>
    public UiEdges Border;
    /// <summary>Whether the node is a measured leaf (<see cref="UiContentKind.Measured"/>) sized by the measurer.</summary>
    public UiContentKind ContentKind;
#pragma warning disable CS0649 // Reserved: always zero, as the ABI requires.
    private readonly uint _contentReserved;
#pragma warning restore CS0649
    /// <summary>
    /// The host's key for a measured leaf's content, passed back to <see cref="IUiMeasurer"/>; zero otherwise. The
    /// document keeps the measurer's answers for a leaf until its style or this key changes: give changed content a
    /// new key.
    /// </summary>
    public ulong Content;

    private static readonly UiStyle INITIAL = new()
    {
        AlignItems = UiAlign.Stretch,
        AlignContent = UiAlignContent.Stretch,
        Shrink = 1,
        RowGap = UiLength.Zero,
        ColumnGap = UiLength.Zero,
        Padding = UiEdgeLengths.Zero,
        Margin = UiEdgeLengths.Zero,
    };

    /// <summary>
    /// The CSS initial style, equal to a default <c>LayoutStyle</c>: a row flex container, stretch alignment,
    /// shrink 1, automatic sizes and insets, zero gaps, padding, margins and borders, color 0.
    /// </summary>
    public static UiStyle Initial => INITIAL;

    /// <summary>This style with every member outside <paramref name="fields"/> zeroed, as patches carry it.</summary>
    internal readonly UiStyle Masked(UiStyleFields fields)
    {
        UiStyle masked = default;
        if ((fields & UiStyleFields.Display) != 0) masked.Display = Display;
        if ((fields & UiStyleFields.Direction) != 0) masked.Direction = Direction;
        if ((fields & UiStyleFields.Wrap) != 0) masked.Wrap = Wrap;
        if ((fields & UiStyleFields.JustifyContent) != 0) masked.JustifyContent = JustifyContent;
        if ((fields & UiStyleFields.AlignItems) != 0) masked.AlignItems = AlignItems;
        if ((fields & UiStyleFields.AlignSelf) != 0) masked.AlignSelf = AlignSelf;
        if ((fields & UiStyleFields.AlignContent) != 0) masked.AlignContent = AlignContent;
        if ((fields & UiStyleFields.Position) != 0) masked.Position = Position;
        if ((fields & UiStyleFields.Overflow) != 0) masked.Overflow = Overflow;
        if ((fields & UiStyleFields.BoxSizing) != 0) masked.BoxSizing = BoxSizing;
        if ((fields & UiStyleFields.Order) != 0) masked.Order = Order;
        if ((fields & UiStyleFields.Rgba) != 0) masked.Rgba = Rgba;
        if ((fields & UiStyleFields.Grow) != 0) masked.Grow = Grow;
        if ((fields & UiStyleFields.Shrink) != 0) masked.Shrink = Shrink;
        if ((fields & UiStyleFields.AspectRatio) != 0) masked.AspectRatio = AspectRatio;
        if ((fields & UiStyleFields.Basis) != 0) masked.Basis = Basis;
        if ((fields & UiStyleFields.Width) != 0) masked.Width = Width;
        if ((fields & UiStyleFields.Height) != 0) masked.Height = Height;
        if ((fields & UiStyleFields.MinWidth) != 0) masked.MinWidth = MinWidth;
        if ((fields & UiStyleFields.MinHeight) != 0) masked.MinHeight = MinHeight;
        if ((fields & UiStyleFields.MaxWidth) != 0) masked.MaxWidth = MaxWidth;
        if ((fields & UiStyleFields.MaxHeight) != 0) masked.MaxHeight = MaxHeight;
        if ((fields & UiStyleFields.RowGap) != 0) masked.RowGap = RowGap;
        if ((fields & UiStyleFields.ColumnGap) != 0) masked.ColumnGap = ColumnGap;
        if ((fields & UiStyleFields.Padding) != 0) masked.Padding = Padding;
        if ((fields & UiStyleFields.Margin) != 0) masked.Margin = Margin;
        if ((fields & UiStyleFields.Inset) != 0) masked.Inset = Inset;
        if ((fields & UiStyleFields.Border) != 0) masked.Border = Border;
        if ((fields & UiStyleFields.Content) != 0)
        {
            masked.ContentKind = ContentKind;
            masked.Content = Content;
        }
        return masked;
    }
}
