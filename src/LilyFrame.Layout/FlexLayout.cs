namespace LilyFrame.Layout;

internal sealed partial class LayoutPass
{
    private sealed class FlexItem(LayoutNode node, int index, double basis, double minimum, double maximum,
        LayoutBox box, Edges margins, bool definiteBasis)
    {
        /// <summary>The flex basis is a definite size (§9.8: in a column of indefinite height, an item's flexed
        /// height is definite only then).</summary>
        internal bool DefiniteBasis { get; } = definiteBasis;
        internal LayoutNode Node { get; } = node;
        internal int Index { get; } = index;
        internal double Basis { get; } = basis;
        internal double Minimum { get; } = minimum;
        internal double Maximum { get; } = maximum;
        internal double Hypothetical => Clamp(Basis);
        internal double Target { get; set; } = basis;
        internal bool Frozen { get; set; }
        internal double Violation { get; set; }
        internal LayoutBox Box { get; set; } = box;
        internal Edges Margins { get; set; } = margins;
        internal double Clamp(double value) => Math.Max(Minimum, Math.Min(value, Maximum));
    }

    private readonly Dictionary<(LayoutNode Node, bool Row, bool IgnorePreferred), LayoutNode> _basisNodes = [];

    private LayoutNode BasisNode(LayoutNode node, bool row, bool ignorePreferred) {
        var key = (node, row, ignorePreferred);
        if (_basisNodes.TryGetValue(key, out LayoutNode? cached)) {
            return cached;
        }
        LayoutStyle style = row
            ? node.Style with { MinWidth = Length.Auto, MaxWidth = Length.Auto,
                Width = ignorePreferred ? Length.Auto : node.Style.Width }
            : node.Style with { MinHeight = Length.Auto, MaxHeight = Length.Auto,
                Height = ignorePreferred ? Length.Auto : node.Style.Height };
        LayoutNode result = style == node.Style ? node : new LayoutNode(style, node.Children, node.Measurer, node.Id);
        _basisNodes.Add(key, result);
        return result;
    }

    private sealed class FlexLine
    {
        internal List<FlexItem> Items { get; } = [];
        internal double CrossSize { get; set; }
        internal double OuterHypothetical(bool row, double gap) => Items.Sum(item =>
            item.Hypothetical + Sum(item.Margins, row)) + Math.Max(0, Items.Count - 1) * gap;
    }

    private LayoutBox Flex(LayoutNode node, double? cbWidth, double? cbHeight, double? width, double? height,
        Edges padding, Edges margin, double extraWidth, double extraHeight, double? limitWidth,
        bool ratioHeight, bool indefiniteHeight) {
        LayoutStyle style = node.Style;
        bool row = IsRow(style);
        // A column container sized by its content takes its items' intrinsic contributions (fit-content within the
        // room), before they are flexed, as Chromium (and the Rust core).
        if (!row && !width.HasValue) {
            double? knownHeight = height.HasValue && !indefiniteHeight ? Math.Max(0, height.Value - extraHeight) : null;
            double max = IntrinsicContent(node, true, false, cbWidth, cbHeight, knownHeight) + extraWidth;
            double fit = limitWidth is double limit && limit < max
                ? Math.Max(limit, IntrinsicContent(node, true, true, cbWidth, cbHeight, knownHeight) + extraWidth)
                : max;
            width = ClampDimension(fit, style, true, cbWidth, extraWidth);
        }
        bool reverse = IsReverse(style);
        bool crossReverse = style.Wrap == FlexWrap.WrapReverse;
        double? innerW = width.HasValue ? Math.Max(0, width.Value - extraWidth) : null;
        double? innerH = height.HasValue ? Math.Max(0, height.Value - extraHeight) : null;
        // The children's percentages refer to the inner height, unless it is indefinite for them (§9.8).
        double? percentH = indefiniteHeight ? null : innerH;
        double? definiteMain = row ? innerW : innerH;
        double? definiteCross = row ? innerH : innerW;
        double? percentMain = row ? innerW : percentH;
        double mainGap = (row ? style.ColumnGap : style.RowGap).Resolve(row ? innerW : percentH) ?? 0;
        double crossGap = (row ? style.RowGap : style.ColumnGap).Resolve(row ? percentH : innerW) ?? 0;
        List<FlexItem> items = [];
        foreach ((LayoutNode child, int index) in node.Children.Select((child, index) => (child, index))
            .Where(pair => pair.child.Style.Position != Position.Absolute && pair.child.Style.Display != Display.None)
            .OrderBy(pair => pair.child.Style.Order)) {
            LayoutStyle childStyle = child.Style;
            Edges childMargins = childStyle.Margin.Resolve(innerW);
            double childExtra = Extra(child, row, innerW);
            double? basis = Dimension(childStyle.Basis, percentMain, childExtra, childStyle);
            if (childStyle.Basis.Unit == LengthUnit.Auto) {
                basis = Dimension(row ? childStyle.Width : childStyle.Height, percentMain, childExtra, childStyle);
            }
            double? crossForce = InitialCross(style, childStyle, definiteCross, childMargins, row);
            // A definite flex basis: a definite size, or one a ratio gives from a definite cross size (§9.2.3.B).
            bool definiteBasis = basis.HasValue || (childStyle.AspectRatio.HasValue && (crossForce.HasValue
                || Dimension(row ? childStyle.Height : childStyle.Width, definiteCross, Extra(child, !row, innerW),
                    childStyle).HasValue));
            // Flex base size ignores the item's main-axis min/max (§9.2). Using an already-clamped
            // natural layout here changes scaled shrink weights and produces incorrect redistribution.
            LayoutBox natural = Hidden(child);
            if (!basis.HasValue) {
                LayoutNode baseNode = BasisNode(child, row, childStyle.Basis.Unit != LengthUnit.Auto);
                natural = row
                    ? Compute(baseNode, innerW, percentH, null, crossForce)
                    : Compute(baseNode, innerW, percentH, crossForce, null, Room(definiteCross, childMargins));
                basis = Main(natural, row);
            }
            double minimum = MinimumMain(child, row, innerW, percentH, crossForce);
            double maximum = Dimension(row ? childStyle.MaxWidth : childStyle.MaxHeight, percentMain,
                childExtra, childStyle) ?? double.PositiveInfinity;
            // An item with a ratio, an automatic main size and basis and an indefinite cross size: its cross limits,
            // through the ratio, bound the main size before its own limits do (a definite or flexed main size keeps
            // its own, as the Rust core).
            double? itemCrossReference = row ? percentH : innerW;
            double itemCrossExtra = Extra(child, !row, innerW);
            if (childStyle.AspectRatio is double itemRatio && !crossForce.HasValue
                && (row ? childStyle.Width : childStyle.Height).Unit == LengthUnit.Auto
                && childStyle.Basis.Unit == LengthUnit.Auto
                && !Dimension(row ? childStyle.Height : childStyle.Width, itemCrossReference, itemCrossExtra,
                    childStyle).HasValue) {
                Limits limits = TransferredLimits(childStyle, row, itemRatio, itemCrossReference, itemCrossExtra,
                    childExtra);
                double lower = Math.Max(minimum, Math.Min(limits.Minimum, maximum));
                double upper = Math.Max(minimum, Math.Min(limits.Maximum, maximum));
                (minimum, maximum) = (lower, upper);
            }
            items.Add(new FlexItem(child, index, basis.Value, minimum, maximum, natural, childMargins, definiteBasis));
        }
        double mainExtra = row ? extraWidth : extraHeight;
        double? mainCap = definiteMain;
        if (!mainCap.HasValue) {
            double? maximum = Dimension(row ? style.MaxWidth : style.MaxHeight, row ? cbWidth : cbHeight,
                mainExtra, style);
            mainCap = maximum.HasValue ? Math.Max(0, maximum.Value - mainExtra) : null;
            if (row && limitWidth.HasValue) {
                mainCap = Math.Min(mainCap ?? double.PositiveInfinity, Math.Max(0, limitWidth.Value - mainExtra));
            }
        }
        List<FlexLine> lines = CollectLines(items, style.Wrap, mainCap, mainGap, row);
        double naturalMain = lines.Count == 0 ? 0 : lines.Max(line => line.OuterHypothetical(row, mainGap));
        // A height its ratio gives has the content's as its automatic minimum, within its maximum (as the Rust core).
        double contentMain = Math.Max(0, ClampDimension(naturalMain + mainExtra, style,
            row, row ? cbWidth : cbHeight, mainExtra) - mainExtra);
        double mainSize = definiteMain is double givenMain
            ? ratioHeight && !row ? Math.Max(givenMain, contentMain) : givenMain
            : contentMain;
        if (!definiteMain.HasValue && mainCap.HasValue) {
            // Min constraints win over a max/available cap.
            mainSize = Math.Max(0, ClampDimension(Math.Min(mainSize, mainCap.Value) + mainExtra,
                style, row, row ? cbWidth : cbHeight, mainExtra) - mainExtra);
        }
        if (row && !definiteMain.HasValue && style.Wrap == FlexWrap.NoWrap && limitWidth.HasValue
            && Math.Max(0, limitWidth.Value - mainExtra) < naturalMain - 1e-9) {
            // A single-line row sized by its content in less room than it wants is fit-content wide: never below its
            // min-content width (CSS Sizing 3 §5.1, as Chromium), its maximum still winning (the core mirrors it).
            double minimum = Math.Min(IntrinsicContent(node, true, true, cbWidth, cbHeight), naturalMain);
            if (mainSize < minimum - 1e-9) {
                mainSize = Math.Max(0, ClampDimension(minimum + mainExtra, style, row, row ? cbWidth : cbHeight,
                    mainExtra) - mainExtra);
            }
        }
        if (row && !definiteMain.HasValue && style.Wrap != FlexWrap.NoWrap) {
            // A wrapping row sized by its content is fit-content wide: max-content (every item on one line) within the
            // space it has, never less than its min-content width, its items' widest min-content contribution, their
            // flex bases aside (Edge 158, WPT css-flexbox intrinsic-size/row-wrap-001; the Rust core mirrors it). Not
            // its longest line.
            double maxContent = items.Sum(item => item.Hypothetical + Sum(item.Margins, row))
                + Math.Max(0, items.Count - 1) * mainGap;
            double fit = mainCap is double cap && cap < maxContent
                ? Math.Max(IntrinsicContent(node, true, true, cbWidth, cbHeight), cap)
                : maxContent;
            mainSize = Math.Max(0, ClampDimension(fit + mainExtra, style, row, cbWidth, mainExtra) - mainExtra);
        }
        lines = CollectLines(items, style.Wrap, mainSize, mainGap, row);
        foreach (FlexLine line in lines) {
            ResolveFlexibleLengths(line, mainSize, mainGap, row, innerW);
            foreach (FlexItem item in line.Items) {
                double? crossForce = InitialCross(style, item.Node.Style, definiteCross, item.Margins, row);
                item.Box = row
                    ? Compute(item.Node, innerW, percentH, item.Target, crossForce)
                    : Compute(item.Node, innerW, percentH, crossForce, item.Target, Room(definiteCross, item.Margins),
                        null, false, !definiteMain.HasValue && !item.DefiniteBasis);
                line.CrossSize = Math.Max(line.CrossSize, Cross(item.Box, row) + Sum(item.Margins, !row));
            }
        }
        double crossExtra = row ? extraHeight : extraWidth;
        double naturalCross = lines.Sum(line => line.CrossSize) + Math.Max(0, lines.Count - 1) * crossGap;
        double contentCross = Math.Max(0, ClampDimension(naturalCross + crossExtra, style,
            !row, row ? cbHeight : cbWidth, crossExtra) - crossExtra);
        double crossSize = definiteCross is double givenCross
            ? ratioHeight && row ? Math.Max(givenCross, contentCross) : givenCross
            : contentCross;
        if (style.Wrap == FlexWrap.NoWrap && lines.Count != 0) {
            lines[0].CrossSize = crossSize;
        }
        double crossFree = crossSize - lines.Sum(line => line.CrossSize) - Math.Max(0, lines.Count - 1) * crossGap;
        if (style.Wrap != FlexWrap.NoWrap && style.AlignContent == AlignContent.Stretch && crossFree > 0 && lines.Count > 0) {
            // Shared in 64ths as Chromium's LayoutUnitDiffuser shares it (as the Rust core).
            Diffuser diffuser = new(crossFree, lines.Count);
            foreach (FlexLine line in lines) {
                line.CrossSize += diffuser.Next();
            }
            crossFree = 0;
        }
        (double lineStart, Diffuser lineBetween) = style.Wrap == FlexWrap.NoWrap
            ? (0, default) : LineDistribution(style.AlignContent.ToString(), crossFree, lines.Count, crossReverse);
        LayoutBox[] results = node.Children.Select(Hidden).ToArray();
        double lineCursor = lineStart;
        double originX = style.Border.Left + padding.Left;
        double originY = style.Border.Top + padding.Top;
        foreach (FlexLine line in lines) {
            PlaceLine(line, style, row, reverse, crossReverse, mainSize, crossSize, mainGap,
                lineCursor, originX, originY, innerW, percentH, results, !row && !definiteMain.HasValue);
            lineCursor += line.CrossSize + crossGap + lineBetween.Next();
        }
        double finalWidth = row ? mainSize + extraWidth : crossSize + extraWidth;
        double finalHeight = row ? crossSize + extraHeight : mainSize + extraHeight;
        PositionAbsolute(node, results, finalWidth, finalHeight, padding, null);
        if (ContainsAbsolutes(node)) {
            ResolveEscaping(node, results, finalWidth, finalHeight);
        }
        return new LayoutBox(node, new LayoutSize(finalWidth, finalHeight), padding, margin, results);
    }

    /// A column item not stretched fits in the container's width less its own margins (as the Rust core).
    private static double? Room(double? width, Edges margins) =>
        width is double room ? Math.Max(0, room - Sum(margins, true)) : null;

    private static double? InitialCross(LayoutStyle parent, LayoutStyle child, double? crossSize,
        Edges margins, bool row) => parent.Wrap == FlexWrap.NoWrap && crossSize.HasValue
        && Alignment(parent, child) == Align.Stretch && (row ? child.Height : child.Width).Unit == LengthUnit.Auto
        && !HasAutoMargins(child.Margin, !row)
            ? Math.Max(0, crossSize.Value - Sum(margins, !row)) : null;

    private static List<FlexLine> CollectLines(List<FlexItem> items, FlexWrap wrap, double? available,
        double gap, bool row) {
        List<FlexLine> lines = [];
        FlexLine? current = null;
        double occupied = 0;
        foreach (FlexItem item in items) {
            double size = item.Hypothetical + Sum(item.Margins, row);
            if (current is null || (wrap != FlexWrap.NoWrap && current.Items.Count > 0 && available.HasValue
                && occupied + gap + size > available.Value + EPSILON)) {
                current = new FlexLine();
                lines.Add(current);
                occupied = 0;
            }
            if (current.Items.Count != 0) {
                occupied += gap;
            }
            current.Items.Add(item);
            occupied += size;
        }
        return lines;
    }

    // CSS Flexbox §9.7. Base sizes are never overwritten by clamping. Each iteration freezes at
    // least one item, so this loop terminates even with contradictory min/max constraints.
    private static void ResolveFlexibleLengths(FlexLine line, double available, double gap, bool row, double? cbWidth) {
        bool grow = line.OuterHypothetical(row, gap) < available;
        double fixedSpace = Math.Max(0, line.Items.Count - 1) * gap + line.Items.Sum(item => Sum(item.Margins, row));
        // Flex factors are floats in Chromium (as the Rust core: flex-shrink 0.9 shrinks -500 of free space by -449.984375).
        static double Float(double value) => (float)value;
        foreach (FlexItem item in line.Items) {
            double factor = Float(grow ? item.Node.Style.Grow : item.Node.Style.Shrink);
            item.Frozen = factor == 0 || (grow ? item.Basis > item.Hypothetical : item.Basis < item.Hypothetical);
            item.Target = item.Frozen ? item.Hypothetical : item.Basis;
        }
        double initialFree = available - fixedSpace - line.Items.Sum(item => item.Frozen ? item.Target : item.Basis);
        for (int iteration = 0; iteration <= line.Items.Count; iteration++) {
            FlexItem[] unfrozen = line.Items.Where(item => !item.Frozen).ToArray();
            if (unfrozen.Length == 0) {
                return;
            }
            double free = available - fixedSpace - line.Items.Sum(item => item.Frozen ? item.Target : item.Basis);
            double factorSum = unfrozen.Sum(item => Float(grow ? item.Node.Style.Grow : item.Node.Style.Shrink));
            if (factorSum < 1 && Math.Abs(initialFree * factorSum) < Math.Abs(free)) {
                // In Chromium's layout unit (LayoutUnit(double) truncates).
                free = Math.Truncate(initialFree * factorSum * 64) / 64;
            }
            double weightSum = unfrozen.Sum(item => grow ? Float(item.Node.Style.Grow)
                : Float(item.Node.Style.Shrink) * Math.Max(0, item.Basis - Extra(item.Node, row, cbWidth)));
            double totalViolation = 0;
            // As Chromium's LineFlexer and the Rust core: from the last item to the first, each takes its fraction of the
            // free space still left (its weight over the weights of the items up to it), rounded to 1/64 point
            // (LayoutUnit::FromDoubleRound); the first takes what is left, so the free space goes out exactly.
            double left = free;
            for (int position = unfrozen.Length - 1; position >= 0; position--) {
                FlexItem item = unfrozen[position];
                double weight = grow ? Float(item.Node.Style.Grow)
                    : Float(item.Node.Style.Shrink) * Math.Max(0, item.Basis - Extra(item.Node, row, cbWidth));
                double fraction = weight / weightSum;
                double extra;
                if (fraction == 1.0) {
                    extra = left;
                } else {
                    extra = left * fraction;
                    extra = double.IsFinite(extra) ? Math.Round(extra * 64, MidpointRounding.AwayFromZero) / 64 : 0;
                }
                left -= extra;
                weightSum -= weight;
                double proposed = item.Basis + extra;
                item.Target = item.Clamp(proposed);
                item.Violation = item.Target - proposed;
                totalViolation += item.Violation;
            }
            foreach (FlexItem item in unfrozen) {
                if (Math.Abs(totalViolation) < EPSILON || (totalViolation > 0 ? item.Violation > 0 : item.Violation < 0)) {
                    item.Frozen = true;
                }
            }
        }
        throw new InvalidOperationException("Flex length resolution did not converge.");
    }

    private void PlaceLine(FlexLine line, LayoutStyle parent, bool row, bool reverse, bool crossReverse,
        double mainSize, double crossSize, double gap, double lineOffset, double originX, double originY,
        double? cbWidth, double? cbHeight, LayoutBox[] results, bool indefiniteMain) {
        double free = mainSize - line.Items.Sum(item => item.Target + Sum(item.Margins, row))
            - Math.Max(0, line.Items.Count - 1) * gap;
        int autoCount = line.Items.Sum(item => AutoCount(item.Node.Style.Margin, row));
        if (autoCount > 0 && free > 0) {
            // Each automatic margin in the line's order, its main-start one first, a LayoutUnitDiffuser step (as the
            // Rust core).
            Diffuser diffuser = new(free, autoCount);
            foreach (FlexItem item in line.Items) {
                item.Margins = DiffusedMargins(item.Margins, item.Node.Style.Margin, row, reverse, ref diffuser);
            }
            free = 0;
        }
        (double start, Diffuser between) = LineDistribution(parent.JustifyContent.ToString(), free, line.Items.Count, reverse);
        double cursor = start;
        foreach (FlexItem item in line.Items) {
            LayoutStyle style = item.Node.Style;
            Align align = Alignment(parent, style);
            double itemCross = Cross(item.Box, row);
            double crossFree = line.CrossSize - itemCross - Sum(item.Margins, !row);
            bool autoCross = HasAutoMargins(style.Margin, !row);
            if (align == Align.Stretch && !autoCross && (row ? style.Height : style.Width).Unit == LengthUnit.Auto) {
                double stretched = Math.Max(0, line.CrossSize - Sum(item.Margins, !row));
                item.Box = row ? Compute(item.Node, cbWidth, cbHeight, item.Target, stretched)
                    : Compute(item.Node, cbWidth, cbHeight, stretched, item.Target, null, null, false,
                        indefiniteMain && !item.DefiniteBasis);
                itemCross = Cross(item.Box, row);
                crossFree = line.CrossSize - itemCross - Sum(item.Margins, !row);
            }
            double crossOffset = 0;
            if (autoCross) {
                if (crossFree >= 0) {
                    item.Margins = AutoMargins(item.Margins, style.Margin, !row,
                        Length.UnitDiv(crossFree, AutoCount(style.Margin, !row)));
                } else {
                    // Oversized auto-margin items overflow at cross-end, not equally on both sides.
                    item.Margins = SetEnd(item.Margins, !row, crossReverse,
                        End(item.Margins, !row, crossReverse) + crossFree);
                }
            } else {
                crossOffset = align switch {
                    Align.FlexEnd or Align.Baseline => crossFree,
                    Align.Center => Length.UnitDiv(crossFree, 2),
                    _ => 0
                };
            }
            cursor += Start(item.Margins, row, reverse);
            double logicalCross = lineOffset + crossOffset + Start(item.Margins, !row, crossReverse);
            double physicalMain = reverse ? mainSize - cursor - item.Target : cursor;
            double physicalCross = crossReverse ? crossSize - logicalCross - itemCross : logicalCross;
            double x = originX + (row ? physicalMain : physicalCross);
            double y = originY + (row ? physicalCross : physicalMain);
            results[item.Index] = Place(item.Box, x, y, item.Margins, cbWidth, cbHeight);
            cursor += item.Target + End(item.Margins, row, reverse) + gap + between.Next();
        }
    }

    /// <summary>
    /// Where the first item or line starts, and the spaces between them as Chromium's LayoutUnitDiffuser shares them (as
    /// the Rust core's <c>distribution</c>).
    /// </summary>
    private static (double Start, Diffuser Between) Distribution(string alignment, double free, int count) {
        Diffuser Between(int steps) => free > 0 && count > 1 ? new Diffuser(free, steps) : default;
        return alignment switch {
            "FlexEnd" => (free, default),
            "Center" => (Length.UnitDiv(free, 2), default),
            "SpaceBetween" when free > 0 && count > 1 => (0, Between(count - 1)),
            "SpaceAround" when free > 0 && count > 0 => (Length.UnitDiv(free, 2 * count), Between(count)),
            "SpaceEvenly" when free > 0 && count > 0 => (Length.UnitDiv(free, count + 1), Between(count + 1)),
            "SpaceAround" or "SpaceEvenly" when free > 0 => (Length.UnitDiv(free, 2), default), // safe center: overflow starts at the start
            _ => (0, default)
        };
    }

    /// <summary>
    /// <see cref="Distribution"/> from the main (cross) start; on a reversed axis, walked from its other end as Chromium
    /// walks it, the items (lines) last to first: the spaces come backward from where it starts (as the Rust core's
    /// <c>line_distribution</c>).
    /// </summary>
    private static (double Start, Diffuser Between) LineDistribution(string alignment, double free, int count, bool reverse) {
        (double start, Diffuser between) = Distribution(alignment, free, count);
        if (!reverse) {
            return (start, between);
        }
        double fromEnd = alignment switch {
            "Center" => start,
            "SpaceBetween" when free > 0 && count > 1 => start,
            "SpaceAround" or "SpaceEvenly" when free > 0 => start,
            _ => free - start
        };
        return (free - fromEnd - between.Backward(Math.Max(0, count - 1)), between);
    }

    /// <summary>
    /// Chromium's LayoutUnitDiffuser: <c>total</c> shared over <c>count</c> steps in 1/64 point, step i being
    /// round(total · i / count) − round(total · (i − 1) / count) in 64ths, so the steps add up to the total exactly.
    /// </summary>
    private struct Diffuser {
        private readonly long total;
        private readonly long count;
        private long step;
        private bool backward;

        public Diffuser(double total, int count) {
            this.total = double.IsFinite(total) ? (long)Math.Round(total * 64, MidpointRounding.AwayFromZero) : 0;
            this.count = Math.Max(1, count);
            step = 0;
            backward = false;
        }

        private readonly long At(long at) => (long)Math.Floor((2.0 * total * at + count) / (2.0 * count));

        /// <summary>The next step (backward: step <c>from</c>, then the ones before it, then 0).</summary>
        public double Next() {
            if (total == 0) {
                return 0;
            }
            if (backward) {
                if (step <= 0) {
                    return 0;
                }
                long to = At(step);
                step--;
                return (to - At(step)) / 64.0;
            }
            long from = At(step);
            step++;
            return (At(step) - from) / 64.0;
        }

        /// <summary>Walks the steps backward from step <paramref name="from"/>; returns the first ones' sum.</summary>
        public double Backward(int from) {
            step = from;
            backward = true;
            return total == 0 ? 0 : At(step) / 64.0;
        }
    }

    private static double Start(Edges edges, bool row, bool reverse) => row
        ? reverse ? edges.Right : edges.Left : reverse ? edges.Bottom : edges.Top;
    private static double End(Edges edges, bool row, bool reverse) => Start(edges, row, !reverse);
    private static Edges SetEnd(Edges edges, bool row, bool reverse, double value) => row
        ? reverse ? edges with { Left = value } : edges with { Right = value }
        : reverse ? edges with { Top = value } : edges with { Bottom = value };
    private static int AutoCount(EdgeLengths edges, bool row) => row
        ? (edges.Left.Unit == LengthUnit.Auto ? 1 : 0) + (edges.Right.Unit == LengthUnit.Auto ? 1 : 0)
        : (edges.Top.Unit == LengthUnit.Auto ? 1 : 0) + (edges.Bottom.Unit == LengthUnit.Auto ? 1 : 0);
    private static bool HasAutoMargins(EdgeLengths edges, bool row) => AutoCount(edges, row) > 0;
    /// <summary><paramref name="used"/> with each automatic main-axis margin the next share of the diffuser, its
    /// main-start side first (the right or bottom one when reversed).</summary>
    private static Edges DiffusedMargins(Edges used, EdgeLengths specified, bool row, bool reverse, ref Diffuser diffuser) {
        Edges margins = used;
        foreach (bool startSide in reverse ? new[] { false, true } : new[] { true, false }) {
            Length side = (row, startSide) switch {
                (true, true) => specified.Left,
                (true, false) => specified.Right,
                (false, true) => specified.Top,
                _ => specified.Bottom,
            };
            if (side.Unit != LengthUnit.Auto) {
                continue;
            }
            double value = diffuser.Next();
            margins = (row, startSide) switch {
                (true, true) => margins with { Left = value },
                (true, false) => margins with { Right = value },
                (false, true) => margins with { Top = value },
                _ => margins with { Bottom = value },
            };
        }
        return margins;
    }

    private static Edges AutoMargins(Edges used, EdgeLengths specified, bool row, double value) => row
        ? used with {
            Left = specified.Left.Unit == LengthUnit.Auto ? value : used.Left,
            Right = specified.Right.Unit == LengthUnit.Auto ? value : used.Right
        }
        : used with {
            Top = specified.Top.Unit == LengthUnit.Auto ? value : used.Top,
            Bottom = specified.Bottom.Unit == LengthUnit.Auto ? value : used.Bottom
        };
}
