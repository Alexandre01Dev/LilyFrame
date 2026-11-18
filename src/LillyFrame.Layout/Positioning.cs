namespace LillyFrame.Layout;

internal sealed partial class LayoutPass
{
    private LayoutBox Block(LayoutNode node, double? cbWidth, double? cbHeight, double? width, double? height,
        Edges padding, Edges margin, double extraWidth, double extraHeight, double? limitWidth) {
        LayoutStyle style = node.Style;
        if (!width.HasValue) {
            double natural = IntrinsicContent(node, true, false, cbWidth, cbHeight) + extraWidth;
            width = ClampDimension(Math.Min(natural, limitWidth ?? double.PositiveInfinity), style, true, cbWidth, extraWidth);
        }
        double innerWidth = Math.Max(0, width.Value - extraWidth);
        double? innerHeight = height.HasValue ? Math.Max(0, height.Value - extraHeight) : null;
        LayoutBox[] results = node.Children.Select(Hidden).ToArray();
        double cursor = style.Border.Top + padding.Top;
        foreach ((LayoutNode child, int index) in node.Children.Select((child, index) => (child, index))) {
            if (child.Style.Position == Position.Absolute || child.Style.Display == Display.None) {
                continue;
            }
            Edges childMargin = child.Style.Margin.Resolve(innerWidth);
            double? fillWidth = child.Style.Width.Unit == LengthUnit.Auto
                ? Math.Max(0, innerWidth - childMargin.Horizontal) : null;
            LayoutBox box = Compute(child, innerWidth, innerHeight, fillWidth, null, innerWidth);
            double free = innerWidth - box.Bounds.Width - childMargin.Horizontal;
            int autoCount = AutoCount(child.Style.Margin, true);
            if (autoCount > 0 && free > 0) {
                childMargin = AutoMargins(childMargin, child.Style.Margin, true, free / autoCount);
            }
            cursor += childMargin.Top;
            results[index] = Place(box, style.Border.Left + padding.Left + childMargin.Left,
                cursor, childMargin, innerWidth, innerHeight);
            cursor += box.Bounds.Height + childMargin.Bottom;
        }
        height ??= ClampDimension(cursor + padding.Bottom + style.Border.Bottom, style, false, cbHeight, extraHeight);
        PositionAbsolute(node, results, width.Value, height.Value, padding);
        return new LayoutBox(node, new LayoutSize(width.Value, height.Value), padding, margin, results);
    }

    private void PositionAbsolute(LayoutNode parent, LayoutBox[] results, double width, double height, Edges padding) {
        LayoutStyle parentStyle = parent.Style;
        // Every layout node establishes a containing block. Absolute percentages and insets refer to its
        // padding box; normal-flow children use the content box. No viewport/global containing block exists.
        double cbWidth = Math.Max(0, width - parentStyle.Border.Horizontal);
        double cbHeight = Math.Max(0, height - parentStyle.Border.Vertical);
        for (int index = 0; index < parent.Children.Count; index++) {
            LayoutNode child = parent.Children[index];
            LayoutStyle style = child.Style;
            if (style.Position != Position.Absolute || style.Display == Display.None) {
                continue;
            }
            Edges margins = style.Margin.Resolve(cbWidth);
            double? left = style.Inset.Left.Resolve(cbWidth);
            double? right = style.Inset.Right.Resolve(cbWidth);
            double? top = style.Inset.Top.Resolve(cbHeight);
            double? bottom = style.Inset.Bottom.Resolve(cbHeight);
            double? forcedWidth = null;
            double? forcedHeight = null;
            if (style.Width.Unit == LengthUnit.Auto && left.HasValue && right.HasValue) {
                forcedWidth = Math.Max(0, cbWidth - left.Value - right.Value - margins.Horizontal);
            }
            if (style.Height.Unit == LengthUnit.Auto && top.HasValue && bottom.HasValue) {
                forcedHeight = Math.Max(0, cbHeight - top.Value - bottom.Value - margins.Vertical);
            }
            if (style.Width.Unit == LengthUnit.Auto && !forcedWidth.HasValue
                && !(style.AspectRatio.HasValue && (forcedHeight.HasValue || style.Height.Unit != LengthUnit.Auto))) {
                double available = Math.Max(0, cbWidth - (left ?? 0) - (right ?? 0) - margins.Horizontal);
                double minimum = Intrinsic(child, true, true, cbWidth, cbHeight);
                double maximum = Intrinsic(child, true, false, cbWidth, cbHeight);
                forcedWidth = Math.Min(maximum, Math.Max(minimum, available));
            }
            LayoutBox box = Compute(child, cbWidth, cbHeight, forcedWidth, forcedHeight);
            if (left.HasValue && right.HasValue) {
                margins = AbsoluteMargins(margins, style.Margin, true,
                    cbWidth - left.Value - right.Value - box.Bounds.Width - margins.Horizontal);
            }
            if (top.HasValue && bottom.HasValue) {
                margins = AbsoluteMargins(margins, style.Margin, false,
                    cbHeight - top.Value - bottom.Value - box.Bounds.Height - margins.Vertical);
            }
            double x = left.HasValue ? left.Value + margins.Left
                : right.HasValue ? cbWidth - right.Value - box.Bounds.Width - margins.Right
                : StaticPosition(parentStyle, style, true, cbWidth - padding.Horizontal, box.Bounds.Width, margins)
                    + padding.Left;
            double y = top.HasValue ? top.Value + margins.Top
                : bottom.HasValue ? cbHeight - bottom.Value - box.Bounds.Height - margins.Bottom
                : StaticPosition(parentStyle, style, false, cbHeight - padding.Vertical, box.Bounds.Height, margins)
                    + padding.Top;
            results[index] = box with {
                Bounds = box.Bounds with { X = x + parentStyle.Border.Left, Y = y + parentStyle.Border.Top },
                Margins = margins
            };
        }
    }

    private static Edges AbsoluteMargins(Edges used, EdgeLengths specified, bool row, double free) {
        int count = AutoCount(specified, row);
        if (count == 0) {
            return used;
        }
        if (free >= 0 || !row) {
            return AutoMargins(used, specified, row, free / count);
        }
        // In horizontal LTR, negative free space goes to the right auto margin.
        Edges zeroed = AutoMargins(used, specified, row, 0);
        return specified.Right.Unit == LengthUnit.Auto ? zeroed with { Right = free }
            : zeroed with { Left = free };
    }

    private static double StaticPosition(LayoutStyle parent, LayoutStyle child, bool horizontal,
        double available, double size, Edges margins) {
        double free = available - size - Sum(margins, horizontal);
        bool main = IsRow(parent) == horizontal;
        double start;
        bool reverse;
        if (parent.Display == Display.Block) {
            return Start(margins, horizontal, false);
        }
        if (main) {
            (start, _) = Distribution(parent.JustifyContent.ToString(), free, 1);
            reverse = IsReverse(parent);
        } else {
            start = Alignment(parent, child) switch {
                Align.FlexEnd or Align.Baseline => free,
                Align.Center => free / 2,
                _ => 0
            };
            reverse = parent.Wrap == FlexWrap.WrapReverse;
        }
        start += Start(margins, horizontal, reverse);
        return reverse ? available - start - size : start;
    }
}
