namespace LilyFrame.Layout;

public enum Display { Flex, Block, None, FlowRoot }
public enum FlexDirection { Row, RowReverse, Column, ColumnReverse }
public enum FlexWrap { NoWrap, Wrap, WrapReverse }
public enum JustifyContent { FlexStart, FlexEnd, Center, SpaceBetween, SpaceAround, SpaceEvenly }
public enum Align { Auto, FlexStart, FlexEnd, Center, Stretch, Baseline }
public enum AlignContent { FlexStart, FlexEnd, Center, Stretch, SpaceBetween, SpaceAround, SpaceEvenly }
public enum Position { Relative, Absolute, Static }
public enum Overflow { Visible, Hidden, Scroll, Auto, Clip }
public enum BoxSizing { ContentBox, BorderBox }

/// <summary>
/// Immutable, resolved style input (no cascade). Defaults match a CSS flex container in horizontal LTR writing mode.
/// Widths, heights and basis follow BoxSizing; layout results always describe border boxes.
/// </summary>
public sealed record LayoutStyle
{
    public Display Display { get; init; } = Display.Flex;
    public FlexDirection Direction { get; init; } = FlexDirection.Row;
    public FlexWrap Wrap { get; init; }
    public JustifyContent JustifyContent { get; init; }
    public Align AlignItems { get; init; } = Align.Stretch;
    public Align AlignSelf { get; init; } = Align.Auto;
    public AlignContent AlignContent { get; init; } = AlignContent.Stretch;
    public double Grow { get; init; }
    public double Shrink { get; init; } = 1;
    public Length Basis { get; init; } = Length.Auto;
    public Length Width { get; init; } = Length.Auto;
    public Length Height { get; init; } = Length.Auto;
    public Length MinWidth { get; init; } = Length.Auto;
    public Length MinHeight { get; init; } = Length.Auto;
    public Length MaxWidth { get; init; } = Length.Auto;
    public Length MaxHeight { get; init; } = Length.Auto;
    public EdgeLengths Padding { get; init; } = EdgeLengths.Zero;
    public Edges Border { get; init; }
    public EdgeLengths Margin { get; init; } = EdgeLengths.Zero;
    public Length RowGap { get; init; } = Length.Zero;
    public Length ColumnGap { get; init; } = Length.Zero;
    public BoxSizing BoxSizing { get; init; }
    /// <summary>Preferred width / height ratio; null means none. Applies in the sizing box selected by BoxSizing.</summary>
    public double? AspectRatio { get; init; }
    public Position Position { get; init; }
    public EdgeLengths Inset { get; init; } = EdgeLengths.Auto;
    public Overflow Overflow { get; init; }
    /// <summary>Stable ascending order; results retain the original child order.</summary>
    public int Order { get; init; }
}
