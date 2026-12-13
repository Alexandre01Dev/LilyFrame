namespace LilyFrame.Layout;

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
            // The other axis's limits, through the ratio (a min-height makes a min-width).
            result = TransferredLimits(style, row, ratio, row ? cbHeight : cbWidth, otherExtra, extra).Clamp(result);
        }
        result = ClampDimension(result, style, row, reference, extra);
        _intrinsicCache.Add(key, result);
        return result;
    }

    /// <param name="knownHeight">The box's inner height for its children's percentages, in place of what its style
    /// gives (a block box whose height its parent decided).</param>
    private double IntrinsicContent(LayoutNode node, bool row, bool minimum, double? cbWidth, double? cbHeight,
        double? knownHeight = null) {
        if (node.Measurer is not null) {
            MeasureAxis axis = new(minimum ? MeasureMode.MinContent : MeasureMode.Undefined);
            double extraOther = Extra(node, !row, cbWidth);
            double? otherReference = row ? cbHeight : cbWidth;
            // Measured at its definite cross size within its min and max sizes, as Chromium measures it.
            double? other = Dimension(row ? node.Style.Height : node.Style.Width,
                otherReference, extraOther, node.Style) is double specified
                ? ClampDimension(specified, node.Style, !row, otherReference, extraOther)
                : null;
            // A block size is measured within the inline space the leaf has (its containing block's width less its
            // margins, within its maximum), as Chromium lays text out before sizing its container.
            double? limit = row || cbWidth is not double cb ? null
                : Math.Max(0, Math.Min(cb - Sum(node.Style.Margin.Resolve(cbWidth), true),
                    Dimension(node.Style.MaxWidth, cbWidth, extraOther, node.Style) ?? double.PositiveInfinity));
            MeasureAxis otherAxis = Axis(other, limit, extraOther);
            LayoutSize size = Measure(node.Measurer, row ? new(axis, otherAxis) : new(otherAxis, axis));
            return row ? size.Width : size.Height;
        }
        LayoutStyle style = node.Style;
        double extraW = Extra(node, true, cbWidth);
        double extraH = Extra(node, false, cbWidth);
        // The inner width the children see: the definite width within the min and max widths; for a block size with an
        // auto width, the containing block's width the container fills (less its margins).
        double? outerW = Dimension(style.Width, cbWidth, extraW, style)
            ?? (!row && cbWidth is double fill ? Math.Max(extraW, fill - Sum(style.Margin.Resolve(cbWidth), true)) : null);
        double? innerW = outerW is double width ? ClampDimension(width, style, true, cbWidth, extraW) - extraW : null;
        // NaN: the box's own height is indefinite for its children (an automatic minimum's block-axis content).
        double? innerH = knownHeight is double known
            ? double.IsNaN(known) ? null : known
            : Dimension(style.Height, cbHeight, extraH, style) is double height ? height - extraH : null;
        // At a known width the height of a wrapping row includes all flex lines and their gaps.
        // Measure with an indefinite height so an overflowing column cannot shrink it to one line.
        if (!row && style.Display == Display.Flex && IsRow(style) && style.Wrap != FlexWrap.NoWrap
            && style.Height.Unit == LengthUnit.Auto && style.MinHeight.Unit == LengthUnit.Auto
            && Dimension(style.MaxHeight, cbHeight, extraH, style) is null && innerW is double available
            && (knownHeight is null || double.IsNaN(knownHeight.Value)))
        {
            LayoutBox box = Compute(node, cbWidth, null, available + extraW, null, indefiniteHeight: true);
            return Math.Max(0, box.Bounds.Height - extraH);
        }
        LayoutNode[] children = node.Children.Where(child => child.Style.Position != Position.Absolute
            && child.Style.Display != Display.None).ToArray();
        // A column-wrap container's max-content width with a definite height (or maximum height): its columns side
        // by side as that height breaks its items, each as wide as its widest item (Chromium, and the Rust core).
        if (style.Display == Display.Flex && !IsRow(style) && style.Wrap != FlexWrap.NoWrap && row && !minimum
            && (Dimension(style.Height, cbHeight, extraH, style) ?? Dimension(style.MaxHeight, cbHeight, extraH, style))
                is double outer) {
            double room = Math.Max(0, ClampDimension(outer, style, false, cbHeight, extraH) - extraH);
            double rowGap = style.RowGap.Resolve(room) ?? 0;
            double columnGap = style.ColumnGap.Resolve(innerW) ?? 0;
            double total = 0, columnMain = 0, columnCross = 0;
            int columns = 0, inColumn = 0;
            foreach (LayoutNode child in children) {
                Edges margins = child.Style.Margin.Resolve(innerW);
                double childExtra = Extra(child, false, innerW);
                double baseSize = Dimension(child.Style.Basis, room, childExtra, child.Style)
                    ?? Dimension(child.Style.Height, room, childExtra, child.Style)
                    ?? Intrinsic(child, false, false, innerW, room);
                double main = ClampDimension(baseSize, child.Style, false, room, childExtra) + Sum(margins, false);
                double cross = Intrinsic(child, true, false, innerW, room) + Sum(margins, true);
                if (inColumn > 0 && columnMain + rowGap + main > room + 1e-9) {
                    total += columnCross;
                    columns++;
                    (columnMain, columnCross, inColumn) = (0, 0, 0);
                }
                columnMain += (inColumn > 0 ? rowGap : 0) + main;
                columnCross = Math.Max(columnCross, cross);
                inColumn++;
            }
            if (inColumn > 0) {
                total += columnCross;
                columns++;
            }
            return total + Math.Max(0, columns - 1) * columnGap;
        }
        bool sum = style.Display is Display.Block or Display.FlowRoot ? !row : IsRow(style) == row;
        // A wrapping column of indefinite height is one line, as high as its items together (as the Rust core).
        bool multiLine = style.Wrap != FlexWrap.NoWrap && (row || innerH.HasValue);
        if (minimum && style.Display == Display.Flex && multiLine && IsRow(style) == row) {
            sum = false;
        }
        double value = 0;
        bool flexMain = style.Display == Display.Flex && IsRow(style) == row;
        double floor = 0;
        foreach (LayoutNode child in children) {
            double margins = Sum(child.Style.Margin.Resolve(innerW), row);
            double contribution = Intrinsic(child, row, minimum, innerW, innerH) + margins;
            if (flexMain) {
                (contribution, double least) = FlexContribution(style, child, row, minimum,
                    multiLine, innerW, innerH, contribution, margins);
                floor = Math.Max(floor, least);
            }
            value = sum ? value + contribution : Math.Max(value, contribution);
        }
        if (sum && children.Length > 1 && style.Display == Display.Flex) {
            value += (children.Length - 1) * ((row ? style.ColumnGap : style.RowGap).Resolve(row ? innerW : innerH) ?? 0);
        }
        return Math.Max(0, Math.Max(value, floor));
    }

    /// A flex item's contribution to its container's main size as Edge 158 has it (as the Rust core): at most its
    /// hypothetical main size (its definite flex basis within its maximum and minimum) when it does not grow, at least
    /// that when it does not shrink; a multi-line container's min-content size takes the items' own contributions.
    /// With the min-content contribution of an item so capped in a multi-line container's max-content size, which that
    /// size is never below. An item with a ratio and an automatic main size that its single-line container's definite
    /// cross size stretches contributes the main size its ratio gives that cross size.
    private (double Value, double Floor) FlexContribution(LayoutStyle parent, LayoutNode child, bool row, bool minimum,
        bool multiLine, double? innerW, double? innerH, double contribution, double margins) {
        LayoutStyle style = child.Style;
        double extra = Extra(child, row, innerW);
        double? reference = row ? innerW : innerH;
        double? crossReference = row ? innerH : innerW;
        double? cross = InitialCross(parent, style, crossReference, style.Margin.Resolve(innerW), row);
        if (style.AspectRatio is double ratio && cross is double stretched
            && (row ? style.Width : style.Height).Unit == LengthUnit.Auto) {
            double crossExtra = Extra(child, !row, innerW);
            double size = ClampDimension(stretched, style, !row, crossReference, crossExtra);
            double main = Transfer(size, crossExtra, extra, ratio, !row, style.BoxSizing);
            contribution = ClampDimension(main, style, row, reference, extra) + margins;
        }
        bool grows = style.Grow != 0, shrinks = style.Shrink != 0;
        // A column's block size is its line laid out: each item at its hypothetical main size, whether it grows or
        // shrinks, for a minimum size as for a maximum one (as the Rust core; Chromium lays such a column out). A
        // percentage basis of the column's indefinite height is `content`, the item's content height, its own height
        // ignored (§7.2.3, as the Rust core).
        if (!row && !multiLine) {
            double? columnBasis = Dimension(style.Basis, null, extra, style);
            if (columnBasis is null && style.Basis.Unit == LengthUnit.Percent && reference is null) {
                columnBasis = IntrinsicContent(child, row, minimum, innerW, innerH, double.NaN) + extra;
            }
            if (columnBasis is double basisOfColumn) {
                double columnMaximum = Dimension(style.MaxHeight, reference, extra, style) ?? double.PositiveInfinity;
                return (Math.Max(Math.Min(basisOfColumn, columnMaximum), MinimumMain(child, row, innerW, innerH, cross))
                    + margins, 0);
            }
        }
        if ((grows && shrinks) || (minimum && multiLine)
            || Dimension(style.Basis, null, extra, style) is not double basis) {
            return (contribution, 0);
        }
        double maximum = Dimension(row ? style.MaxWidth : style.MaxHeight, reference, extra, style)
            ?? double.PositiveInfinity;
        double hypothetical = Math.Max(Math.Min(basis, maximum), MinimumMain(child, row, innerW, innerH, cross))
            + margins;
        double value = contribution;
        if (!shrinks) {
            value = Math.Max(value, hypothetical);
        }
        if (!grows) {
            value = Math.Min(value, hypothetical);
        }
        double floor = multiLine && !minimum && value < contribution
            ? Intrinsic(child, row, true, innerW, innerH) + margins
            : 0;
        return (value, floor);
    }

    /// <param name="cross">The cross size its single-line container's definite one stretches the item to, which its
    /// ratio takes as definite (as the Rust core).</param>
    private double MinimumMain(LayoutNode child, bool row, double? cbWidth, double? cbHeight, double? cross = null) {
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
        // In the block axis its content is measured with its own height indefinite for its children's percentages (as
        // the Rust core, Chromium).
        double content = IntrinsicContent(child, row, true, cbWidth, cbHeight, row ? null : double.NaN) + extra;
        double? specified = Dimension(row ? style.Width : style.Height, reference, extra, style);
        double maximum = Dimension(row ? style.MaxWidth : style.MaxHeight, reference, extra, style)
            ?? double.PositiveInfinity;
        double? other = Dimension(row ? style.Height : style.Width, row ? cbHeight : cbWidth,
            Extra(child, !row, cbWidth), style) ?? cross;
        if (style.AspectRatio is double ratio && other.HasValue) {
            // Non-replaced flex items: the transferred size suggestion can increase the content suggestion.
            double otherExtra = Extra(child, !row, cbWidth);
            double clampedOther = ClampDimension(other.Value, style, !row, row ? cbHeight : cbWidth, otherExtra);
            content = Math.Max(content, Transfer(clampedOther, otherExtra, extra, ratio, !row, style.BoxSizing));
        }
        if (style.AspectRatio is double aspect) {
            // Flexbox §4.5: the content size suggestion is clamped by the definite minimum and maximum cross sizes
            // converted through the ratio.
            double otherExtra = Extra(child, !row, cbWidth);
            double? otherReference = row ? cbHeight : cbWidth;
            if (Dimension(row ? style.MaxHeight : style.MaxWidth, otherReference, otherExtra, style) is double upper) {
                content = Math.Min(content, Transfer(upper, otherExtra, extra, aspect, !row, style.BoxSizing));
            }
            if (Dimension(row ? style.MinHeight : style.MinWidth, otherReference, otherExtra, style) is double lower) {
                content = Math.Max(content, Transfer(lower, otherExtra, extra, aspect, !row, style.BoxSizing));
            }
        }
        return Math.Max(extra, Math.Min(Math.Min(content, specified ?? double.PositiveInfinity), maximum));
    }
}
