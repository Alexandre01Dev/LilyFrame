namespace LillyFrame.Layout;

internal sealed partial class LayoutPass
{
    // Intrinsic contributions are kept separate from normal layout: indefinite percentages must not
    // accidentally become definite because a max-content measurement happened to produce a number.
    private double Intrinsic(LayoutNode node, bool row, bool minimum, double? cbWidth, double? cbHeight) {
        IntrinsicKey key = new(node, row, minimum, cbWidth, cbHeight);
        if (_intrinsicCache.TryGetValue(key, out double cached)) {
            return cached;
        }
        if (node.Style.Display == Display.None) {
            return 0;
        }
        LayoutStyle style = node.Style;
        double extra = Extra(node, row, cbWidth);
        double? reference = row ? cbWidth : cbHeight;
        double? specified = Dimension(row ? style.Width : style.Height, reference, extra, style);
        double result = IntrinsicContent(node, row, minimum, cbWidth, cbHeight) + extra;
        if (specified.HasValue) {
            result = specified.Value;
        } else if (style.AspectRatio is double ratio) {
            double otherExtra = Extra(node, !row, cbWidth);
            double? other = Dimension(row ? style.Height : style.Width, row ? cbHeight : cbWidth, otherExtra, style);
            if (other.HasValue) {
                result = Transfer(other.Value, otherExtra, extra, ratio, !row, style.BoxSizing);
            }
        }
        result = ClampDimension(result, style, row, reference, extra);
        _intrinsicCache.Add(key, result);
        return result;
    }

    private double IntrinsicContent(LayoutNode node, bool row, bool minimum, double? cbWidth, double? cbHeight) {
        if (node.Measurer is not null) {
            MeasureAxis axis = new(minimum ? MeasureMode.MinContent : MeasureMode.Undefined);
            double extraOther = Extra(node, !row, cbWidth);
            double? other = Dimension(row ? node.Style.Height : node.Style.Width,
                row ? cbHeight : cbWidth, extraOther, node.Style);
            MeasureAxis otherAxis = Axis(other, null, extraOther);
            LayoutSize size = Measure(node.Measurer, row ? new(axis, otherAxis) : new(otherAxis, axis));
            return row ? size.Width : size.Height;
        }
        LayoutStyle style = node.Style;
        double extraW = Extra(node, true, cbWidth);
        double extraH = Extra(node, false, cbWidth);
        double? innerW = Dimension(style.Width, cbWidth, extraW, style) is double width ? width - extraW : null;
        double? innerH = Dimension(style.Height, cbHeight, extraH, style) is double height ? height - extraH : null;
        LayoutNode[] children = node.Children.Where(child => child.Style.Position != Position.Absolute
            && child.Style.Display != Display.None).ToArray();
        bool sum = style.Display == Display.Block ? !row : IsRow(style) == row;
        if (minimum && style.Display == Display.Flex && style.Wrap != FlexWrap.NoWrap && IsRow(style) == row) {
            sum = false;
        }
        double value = 0;
        foreach (LayoutNode child in children) {
            double contribution = Intrinsic(child, row, minimum, innerW, innerH)
                + Sum(child.Style.Margin.Resolve(innerW), row);
            value = sum ? value + contribution : Math.Max(value, contribution);
        }
        if (sum && children.Length > 1 && style.Display == Display.Flex) {
            value += (children.Length - 1) * ((row ? style.ColumnGap : style.RowGap).Resolve(row ? innerW : innerH) ?? 0);
        }
        return Math.Max(0, value);
    }

    private double MinimumMain(LayoutNode child, bool row, double? cbWidth, double? cbHeight) {
        LayoutStyle style = child.Style;
        double extra = Extra(child, row, cbWidth);
        double? reference = row ? cbWidth : cbHeight;
        Length minimum = row ? style.MinWidth : style.MinHeight;
        double? explicitMinimum = Dimension(minimum, reference, extra, style);
        if (explicitMinimum.HasValue) {
            return explicitMinimum.Value;
        }
        // Hidden/auto/scroll are scrollable computed overflow values; visible and clip preserve the
        // content-based automatic minimum. This is intentionally not the same as all overflow != visible.
        if (minimum.Unit != LengthUnit.Auto || style.Overflow is Overflow.Hidden or Overflow.Scroll or Overflow.Auto) {
            return extra;
        }
        double content = IntrinsicContent(child, row, true, cbWidth, cbHeight) + extra;
        double? specified = Dimension(row ? style.Width : style.Height, reference, extra, style);
        double maximum = Dimension(row ? style.MaxWidth : style.MaxHeight, reference, extra, style)
            ?? double.PositiveInfinity;
        double? other = Dimension(row ? style.Height : style.Width, row ? cbHeight : cbWidth,
            Extra(child, !row, cbWidth), style);
        if (style.AspectRatio is double ratio && other.HasValue) {
            // Non-replaced flex items: the transferred size suggestion can increase the content suggestion.
            double otherExtra = Extra(child, !row, cbWidth);
            double clampedOther = ClampDimension(other.Value, style, !row, row ? cbHeight : cbWidth, otherExtra);
            content = Math.Max(content, Transfer(clampedOther, otherExtra, extra, ratio, !row, style.BoxSizing));
        }
        return Math.Max(extra, Math.Min(Math.Min(content, specified ?? double.PositiveInfinity), maximum));
    }
}
