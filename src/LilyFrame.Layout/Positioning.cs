namespace LilyFrame.Layout;

/// <summary>Adjoining vertical margins: they collapse into the largest positive one plus the most negative one.</summary>
internal readonly record struct MarginSet(double Positive, double Negative)
{
    public static MarginSet Of(double margin) => default(MarginSet).With(margin);

    public MarginSet With(double margin) => margin >= 0
        ? this with { Positive = Math.Max(Positive, margin) }
        : this with { Negative = Math.Min(Negative, margin) };

    public MarginSet Join(MarginSet other) =>
        new(Math.Max(Positive, other.Positive), Math.Min(Negative, other.Negative));

    /// <summary>The collapsed margin.</summary>
    public double Resolve() => Positive + Negative;
}

/// <summary>
/// A box's margins as its block parent sees them (CSS 2.1 §8.3.1): the set its top margin belongs to (with its first
/// child's when they adjoin), the set its bottom margin belongs to (with its last child's), and whether its own top
/// and bottom margins adjoin (an empty box: margins collapse through it). Boxes other than block containers bring
/// only their own margins, which the parent adds.
/// </summary>
internal readonly record struct MarginCollapse(MarginSet Top, MarginSet Bottom, bool Through);

internal sealed partial class LayoutPass
{
    private LayoutBox Block(LayoutNode node, double? cbWidth, double? cbHeight, double? width, double? height,
        Edges padding, Edges margin, double extraWidth, double extraHeight, double? limitWidth, bool collapse,
        bool ratioHeight, bool indefiniteHeight) {
        LayoutStyle style = node.Style;
        if (!width.HasValue) {
            // The children's percentage heights resolve as they will be laid out: against this box's height when it
            // is definite (a stretched flex item's, say), so that a child's ratio can transfer it.
            double? knownHeight = height.HasValue && !indefiniteHeight ? Math.Max(0, height.Value - extraHeight) : null;
            double natural = IntrinsicContent(node, true, false, cbWidth, cbHeight, knownHeight) + extraWidth;
            // Shrink-to-fit (CSS 2.1 §10.3.5): the room, within the min-content and max-content widths.
            double limited = limitWidth is double limit && limit < natural
                ? Math.Max(limit, IntrinsicContent(node, true, true, cbWidth, cbHeight, knownHeight) + extraWidth)
                : natural;
            if (style.AspectRatio is double ratio && !height.HasValue) {
                limited = TransferredLimits(style, true, ratio, cbHeight, extraHeight, extraWidth).Clamp(limited);
            }
            width = ClampDimension(limited, style, true, cbWidth, extraWidth);
        }
        double innerWidth = Math.Max(0, width.Value - extraWidth);
        // Children resolve their percentages against it, unless it is indefinite for them (§9.8).
        double? innerHeight = height.HasValue && !indefiniteHeight ? Math.Max(0, height.Value - extraHeight) : null;
        LayoutBox[] results = node.Children.Select(Hidden).ToArray();
        // Margin collapsing (CSS 2.1 §8.3.1). A block box in its parent's formatting context shares its top margin
        // with its first child's when no border or padding separates them, and its bottom margin with its last
        // child's when its height is also auto; a scroll container, or a block whose content is aligned, starts a
        // formatting context of its own.
        bool own = collapse && !IndependentContext(style) && style.Position != Position.Absolute;
        bool ownTop = own && padding.Top == 0 && style.Border.Top == 0;
        bool ownBottom = own && padding.Bottom == 0 && style.Border.Bottom == 0 && !height.HasValue;
        // committed is where the next box would start without the margins still pending in active.
        double committed = style.Border.Top + padding.Top;
        MarginSet active = default;
        MarginSet first = default;
        bool collapsingFirst = true;
        bool allThrough = true;
        double[] statics = new double[node.Children.Count];
        double staticY = committed;
        foreach ((LayoutNode child, int index) in node.Children.Select((child, index) => (child, index))) {
            statics[index] = staticY;
            if (child.Style.Position == Position.Absolute || child.Style.Display == Display.None) {
                continue;
            }
            Edges childMargin = child.Style.Margin.Resolve(innerWidth);
            // An auto width fills the line, unless a ratio and a definite height give it.
            bool ratioWidth = child.Style.AspectRatio.HasValue
                && Dimension(child.Style.Height, innerHeight, Extra(child, false, innerWidth), child.Style).HasValue;
            double? fillWidth = child.Style.Width.Unit == LengthUnit.Auto && !ratioWidth
                ? Math.Max(0, innerWidth - childMargin.Horizontal) : null;
            LayoutBox box = Compute(child, innerWidth, innerHeight, fillWidth, null, innerWidth, null,
                child.Style.Display is Display.Block or Display.FlowRoot);
            double free = innerWidth - box.Bounds.Width - childMargin.Horizontal;
            int autoCount = AutoCount(child.Style.Margin, true);
            if (autoCount > 0 && free > 0) {
                childMargin = AutoMargins(childMargin, child.Style.Margin, true, Length.UnitDiv(free, autoCount));
            }
            MarginSet top = box.Collapse.Top.With(childMargin.Top);
            MarginSet bottom = box.Collapse.Bottom.With(childMargin.Bottom);
            bool through = box.Collapse.Through;
            // Margins that collapse with this box's own top margin are outside it.
            double offset = collapsingFirst && ownTop ? 0 : active.Join(top).Resolve();
            results[index] = Place(box, style.Border.Left + padding.Left + childMargin.Left,
                committed + offset, childMargin, innerWidth, innerHeight);
            if (collapsingFirst) {
                first = first.Join(top);
                if (through) {
                    first = first.Join(bottom);
                } else {
                    collapsingFirst = false;
                }
            }
            if (through) {
                // Its top and bottom margins adjoin: they join the pending ones and nothing is committed.
                active = active.Join(top).Join(bottom);
                staticY = committed + box.Bounds.Height + offset;
            } else {
                allThrough = false;
                committed += box.Bounds.Height + offset;
                active = bottom;
                staticY = committed + active.Resolve();
            }
        }
        // Margins that collapsed through every child into this box's top margin are not counted again below.
        MarginSet trailing = collapsingFirst && ownTop ? default : active;
        double ContentEnd(double offset) => Math.Max(0, committed + offset + padding.Bottom + style.Border.Bottom);
        double? specifiedHeight = height;
        // The last child's bottom margin was dropped: neither in the box nor after it.
        bool dropped = false;
        if (!height.HasValue) {
            double used = ClampDimension(ContentEnd(ownBottom ? 0 : trailing.Resolve()), style, false, cbHeight,
                extraHeight);
            if (ownBottom && used != ContentEnd(0)) {
                // A minimum or maximum height that changes the box's height drops its last child's bottom margin:
                // the margins no longer adjoin, and it does not count inside either (LayoutNG drops the end margin
                // strut; Edge 158, WPT CSS2 min-height-separates-margin).
                ownBottom = false;
                dropped = true;
            }
            height = used;
        } else if (ratioHeight) {
            // The automatic minimum height of a box whose height comes from its ratio is its content's height,
            // within its maximum.
            height = Math.Max(height.Value,
                ClampDimension(ContentEnd(trailing.Resolve()), style, false, cbHeight, extraHeight));
        }
        MarginCollapse collapsed = new(ownTop ? first : MarginSet.Of(margin.Top),
            ownBottom ? trailing : MarginSet.Of(margin.Bottom),
            allThrough && !IndependentContext(style) && style.Position != Position.Absolute
                && !BlocksCollapseThrough(style, padding, specifiedHeight, cbHeight));
        // align-content on a block container (CSS Box Alignment §5.4) moves the content as a whole within the free
        // space, never above the content box (safe); distributed values fall back to start or center.
        double slack = height.Value - ContentEnd(ownBottom || dropped ? 0 : trailing.Resolve());
        double shift = style.AlignContent switch {
            AlignContent.FlexEnd => slack,
            AlignContent.Center or AlignContent.SpaceAround or AlignContent.SpaceEvenly => Length.UnitDiv(slack, 2),
            _ => 0
        };
        if (shift > 0) {
            for (int index = 0; index < results.Length; index++) {
                LayoutNode child = node.Children[index];
                if (child.Style.Position != Position.Absolute && child.Style.Display != Display.None) {
                    results[index] = results[index] with {
                        Bounds = results[index].Bounds with { Y = results[index].Bounds.Y + shift }
                    };
                }
                statics[index] += shift;
            }
        }
        PositionAbsolute(node, results, width.Value, height.Value, padding, statics);
        if (ContainsAbsolutes(node)) {
            ResolveEscaping(node, results, width.Value, height.Value);
        }
        return new LayoutBox(node, new LayoutSize(width.Value, height.Value), padding, margin, results) {
            Collapse = collapsed
        };
    }

    /// <summary>
    /// A block container that starts a formatting context of its own: a scroll container, or one whose content is
    /// aligned (align-content other than normal, which the style spells stretch).
    /// </summary>
    private static bool IndependentContext(LayoutStyle style) =>
        ScrollContainer(style) || style.AlignContent != AlignContent.Stretch || style.Display == Display.FlowRoot;

    /// <summary>Overflow other than visible or clip makes a scroll container, a formatting context of its own.</summary>
    private static bool ScrollContainer(LayoutStyle style) =>
        style.Overflow is Overflow.Hidden or Overflow.Scroll or Overflow.Auto;

    /// <summary>
    /// Styles that keep a block box's top and bottom margins apart: vertical padding or border, or a height or minimum
    /// height above zero (height is the used border-box height, when definite).
    /// </summary>
    private static bool BlocksCollapseThrough(LayoutStyle style, Edges padding, double? height, double? cbHeight) =>
        padding.Top > 0 || padding.Bottom > 0 || style.Border.Top > 0 || style.Border.Bottom > 0
        || height > 0 || style.MinHeight.Resolve(cbHeight) > 0;

    /// <param name="statics">In a block container: each child's static block position from the border-box top.</param>
    /// <summary>A containing block's padding box, and where it starts in its border box.</summary>
    private readonly record struct ContainingBlock(double Width, double Height, double Left, double Top);

    /// <summary>
    /// Where an absolute box's static position is measured: its parent's content box, in the containing block's
    /// padding-box coordinates; in a block parent, also where its margin box would have started in the flow.
    /// </summary>
    private readonly record struct StaticFrame(double X, double Y, double Width, double Height, double? BlockY);

    /// <summary>Whether <paramref name="node"/> contains its absolute descendants: a positioned box, or the root.</summary>
    private bool ContainsAbsolutes(LayoutNode node) => node.Style.Position != Position.Static || node == _root;

    /// <summary>
    /// The absolute children of <paramref name="parent"/>. A positioned box (or the root) is their containing block:
    /// insets and percentages refer to its padding box, and they are laid out here. A static box only records them
    /// as pending; its containing block, an ancestor, lays them out (<see cref="ResolveEscaping"/>).
    /// </summary>
    /// <param name="statics">In a block container: each child's static block position from the border-box top.</param>
    private void PositionAbsolute(LayoutNode parent, LayoutBox[] results, double width, double height, Edges padding,
        double[]? statics) {
        LayoutStyle parentStyle = parent.Style;
        bool contains = ContainsAbsolutes(parent);
        double cbWidth = Math.Max(0, width - parentStyle.Border.Horizontal);
        double cbHeight = Math.Max(0, height - parentStyle.Border.Vertical);
        for (int index = 0; index < parent.Children.Count; index++) {
            LayoutNode child = parent.Children[index];
            LayoutStyle style = child.Style;
            if (style.Position != Position.Absolute || style.Display == Display.None) {
                continue;
            }
            if (!contains) {
                results[index] = new LayoutBox(child, default, default, default, []) {
                    Pending = true, StaticY = statics?[index] ?? 0
                };
                continue;
            }
            StaticFrame frame = new(padding.Left, padding.Top, cbWidth - padding.Horizontal, cbHeight - padding.Vertical,
                statics is null ? null : statics[index] - parentStyle.Border.Top);
            (LayoutBox box, double x, double y, Edges margins) = AbsoluteBox(child, cbWidth, cbHeight, parentStyle, frame);
            results[index] = box with {
                Bounds = box.Bounds with { X = x + parentStyle.Border.Left, Y = y + parentStyle.Border.Top },
                Margins = margins
            };
        }
    }

    /// <summary>
    /// Lays out the absolute box <paramref name="child"/> in a containing block whose padding box is
    /// <paramref name="cbWidth"/> × <paramref name="cbHeight"/>. Returns its box, its border box's position in the
    /// padding box, and its used margins. Without insets, its static position comes from <paramref name="frame"/>
    /// and its parent's style.
    /// </summary>
    private (LayoutBox Box, double X, double Y, Edges Margins) AbsoluteBox(LayoutNode child, double cbWidth,
        double cbHeight, LayoutStyle parentStyle, StaticFrame frame) {
        LayoutStyle style = child.Style;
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
        // With both pairs of insets and both sizes auto, the insets give the width and the ratio the height.
        if (style.AspectRatio.HasValue && style.Width.Unit == LengthUnit.Auto && forcedWidth.HasValue
            && forcedHeight.HasValue) {
            forcedHeight = null;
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
            : frame.X + StaticPosition(parentStyle, style, true, frame.Width, box.Bounds.Width, margins);
        // In a block container: where the box would have been in the flow, after the in-flow boxes before it and
        // the margins they leave pending.
        double y = top.HasValue ? top.Value + margins.Top
            : bottom.HasValue ? cbHeight - bottom.Value - box.Bounds.Height - margins.Bottom
            : frame.BlockY is double blockY ? blockY + margins.Top + BlockStaticShift(style, box.Bounds.Height, margins)
            : frame.Y + StaticPosition(parentStyle, style, false, frame.Height, box.Bounds.Height, margins);
        return (box, x, y, margins);
    }

    /// <summary>
    /// How far an absolute box moves in the block axis from its static position in a block container, by its own
    /// align-self (the parent's align-items does not apply in block layout): the static position rectangle has no
    /// thickness there, so flex-end ends its margin box at the static position and center centers it on it (CSS
    /// Position 3 §4.1, CSS Box Alignment 3 §6.2; as the Rust core's <c>block_static_shift</c>).
    /// </summary>
    private static double BlockStaticShift(LayoutStyle style, double height, Edges margins) {
        double outer = height + margins.Vertical;
        return style.AlignSelf switch {
            Align.FlexEnd => -outer,
            Align.Center => -Length.UnitDiv(outer, 2),
            _ => 0
        };
    }

    /// <summary>
    /// A containing block (<paramref name="node"/>, laid out <paramref name="width"/> × <paramref name="height"/>)
    /// lays out the absolute boxes its static descendants left pending: each escaping child box is replaced by a
    /// copy without them.
    /// </summary>
    private void ResolveEscaping(LayoutNode node, LayoutBox[] results, double width, double height) {
        Edges border = node.Style.Border;
        ContainingBlock cb = new(Math.Max(0, width - border.Horizontal), Math.Max(0, height - border.Vertical),
            border.Left, border.Top);
        for (int index = 0; index < results.Length; index++) {
            if (results[index].Escaping) {
                results[index] = ResolveBelow(results[index], cb, results[index].Bounds.X, results[index].Bounds.Y);
            }
        }
    }

    /// <summary>
    /// A copy of the static box <paramref name="box"/> (its border box at <paramref name="x"/>, <paramref name="y"/>
    /// of its containing block's border box) whose pending absolute children are laid out in <paramref name="cb"/>,
    /// and whose escaping children are resolved the same way.
    /// </summary>
    private LayoutBox ResolveBelow(LayoutBox box, ContainingBlock cb, double x, double y) {
        LayoutStyle parentStyle = box.Node.Style;
        Edges border = parentStyle.Border;
        Edges padding = box.Padding;
        LayoutBox[] children = [.. box.Children];
        for (int index = 0; index < children.Length; index++) {
            LayoutBox child = children[index];
            if (child.Pending) {
                StaticFrame frame = new(x + border.Left + padding.Left - cb.Left, y + border.Top + padding.Top - cb.Top,
                    Math.Max(0, box.Bounds.Width - border.Horizontal) - padding.Horizontal,
                    Math.Max(0, box.Bounds.Height - border.Vertical) - padding.Vertical,
                    parentStyle.Display is Display.Block or Display.FlowRoot ? y + child.StaticY - cb.Top : null);
                (LayoutBox laid, double boxX, double boxY, Edges margins) =
                    AbsoluteBox(child.Node, cb.Width, cb.Height, parentStyle, frame);
                children[index] = laid with {
                    Bounds = laid.Bounds with { X = boxX + cb.Left - x, Y = boxY + cb.Top - y },
                    Margins = margins
                };
            } else if (child.Escaping) {
                children[index] = ResolveBelow(child, cb, x + child.Bounds.X, y + child.Bounds.Y);
            }
        }
        return box.WithChildren(children);
    }

    private static Edges AbsoluteMargins(Edges used, EdgeLengths specified, bool row, double free) {
        int count = AutoCount(specified, row);
        if (count == 0) {
            return used;
        }
        if (free >= 0 || !row) {
            return AutoMargins(used, specified, row, Length.UnitDiv(free, count));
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
        if (parent.Display is Display.Block or Display.FlowRoot) {
            return Start(margins, horizontal, false);
        }
        if (main) {
            // Alone on its line: space-around and space-evenly center it, though it overflows (as Edge 158).
            string justify = parent.JustifyContent is JustifyContent.SpaceAround or JustifyContent.SpaceEvenly
                ? nameof(JustifyContent.Center) : parent.JustifyContent.ToString();
            (start, _) = Distribution(justify, free, 1);
            reverse = IsReverse(parent);
        } else {
            start = Alignment(parent, child) switch {
                Align.FlexEnd or Align.Baseline => free,
                Align.Center => Length.UnitDiv(free, 2),
                _ => 0
            };
            reverse = parent.Wrap == FlexWrap.WrapReverse;
        }
        start += Start(margins, horizontal, reverse);
        return reverse ? available - start - size : start;
    }
}
