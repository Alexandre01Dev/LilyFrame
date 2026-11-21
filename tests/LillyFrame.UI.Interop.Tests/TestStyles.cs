namespace LillyFrame.UI.Interop.Tests;

/// <summary>
/// Fixed boxes for document tests, the same as the Rust tests' <c>test_styles::Fixed</c>: a border box of exactly
/// its size (<c>flex-shrink: 0</c>, <c>align-items: flex-start</c>, zero margins, so nothing shrinks or stretches),
/// whose children are placed from its padding edge with <c>gap</c> between them.
/// </summary>
internal static class TestStyles
{
    internal static UiStyle Fixed(double width, double height, double padding = 0, double gap = 0,
        bool column = false, uint rgba = 0) => UiStyle.Initial with
    {
        Width = UiLength.Points(width),
        Height = UiLength.Points(height),
        Padding = UiEdgeLengths.All(UiLength.Points(padding)),
        RowGap = UiLength.Points(gap),
        ColumnGap = UiLength.Points(gap),
        Direction = column ? UiFlexDirection.Column : UiFlexDirection.Row,
        BoxSizing = UiBoxSizing.BorderBox,
        Shrink = 0,
        AlignItems = UiAlign.FlexStart,
        Rgba = rgba,
    };

    internal static UiOperation Insert(UiNodeRef parent, double width, double height, double padding = 0,
        double gap = 0, bool column = false, uint rgba = 0) =>
        UiOperation.Insert(parent, Fixed(width, height, padding, gap, column, rgba));

    internal static UiOperation PatchRgba(UiNodeId target, uint rgba) =>
        UiOperation.Patch(UiNodeRef.Existing(target), UiStyleFields.Rgba, UiStyle.Initial with { Rgba = rgba });

    internal static UiOperation PatchWidth(UiNodeId target, double width) =>
        UiOperation.Patch(UiNodeRef.Existing(target), UiStyleFields.Width,
            UiStyle.Initial with { Width = UiLength.Points(width) });

    internal static UiOperation PatchHeight(UiNodeId target, double height) =>
        UiOperation.Patch(UiNodeRef.Existing(target), UiStyleFields.Height,
            UiStyle.Initial with { Height = UiLength.Points(height) });

    internal static UiOperation PatchPadding(UiNodeId target, double padding) =>
        UiOperation.Patch(UiNodeRef.Existing(target), UiStyleFields.Padding,
            UiStyle.Initial with { Padding = UiEdgeLengths.All(UiLength.Points(padding)) });
}
