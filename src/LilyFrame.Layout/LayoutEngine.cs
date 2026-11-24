namespace LilyFrame.Layout;

/// <summary>Deterministic, allocation-isolated native layout. No browser, renderer, clock or global cache is used.</summary>
public static class LayoutEngine
{
    /// <summary>
    /// Lays out a tree in horizontal LTR coordinates (x right, y down). An auto root fills a definite available
    /// width; its auto height fits content. Available height is a percentage reference, not an exact root height.
    /// </summary>
    public static LayoutBox Calculate(LayoutNode root, LayoutConstraints available = default) {
        ArgumentNullException.ThrowIfNull(root);
        ValidateConstraint(available.Width);
        ValidateConstraint(available.Height);
        LayoutValidation.Validate(root);
        Edges margins = root.Style.Margin.Resolve(available.Width);
        double? fillWidth = root.Style.Width.Unit == LengthUnit.Auto && available.Width.HasValue
            ? Math.Max(0, available.Width.Value - margins.Horizontal) : null;
        LayoutBox result = new LayoutPass(root).Compute(root, available.Width, available.Height, fillWidth, null);
        return result with { Bounds = result.Bounds with { X = margins.Left, Y = margins.Top } };
    }

    private static void ValidateConstraint(double? value) {
        if (value.HasValue && (!double.IsFinite(value.Value) || value.Value < 0)) {
            throw new ArgumentOutOfRangeException(nameof(value), "Constraints must be null or finite and nonnegative.");
        }
    }
}

internal sealed partial class LayoutPass
{
    private const double EPSILON = 1e-8;
    /// <summary>The layout root: it contains every absolute box that has no positioned ancestor.</summary>
    private readonly LayoutNode _root;

    internal LayoutPass(LayoutNode root) => _root = root;

    private readonly Dictionary<LayoutKey, LayoutBox> _cache = [];
    private readonly Dictionary<IntrinsicKey, double> _intrinsicCache = [];
    private readonly record struct LayoutKey(LayoutNode Node, double? Width, double? Height,
        double? ForcedWidth, double? ForcedHeight, double? LimitWidth, double? LimitHeight, bool Collapse,
        bool IndefiniteHeight);
    private readonly record struct IntrinsicKey(LayoutNode Node, bool Row, bool Minimum, double? Width, double? Height);

    /// <param name="collapse">The node is a block box in its parent's block formatting context: its vertical
    /// margins may collapse with its children's.</param>
    /// <param name="indefiniteHeight">The given height sizes the box but is indefinite for its children's
    /// percentages (a flexed height in a column whose height is indefinite: CSS Flexbox §9.8).</param>
    internal LayoutBox Compute(LayoutNode node, double? cbWidth, double? cbHeight,
        double? forcedWidth, double? forcedHeight, double? limitWidth = null, double? limitHeight = null,
        bool collapse = false, bool indefiniteHeight = false) {
        LayoutKey key = new(node, cbWidth, cbHeight, forcedWidth, forcedHeight, limitWidth, limitHeight, collapse,
            indefiniteHeight);
        if (_cache.TryGetValue(key, out LayoutBox? cached)) {
            return cached;
        }
        LayoutBox result = ComputeCore(node, cbWidth, cbHeight, forcedWidth, forcedHeight, limitWidth, limitHeight,
            collapse, indefiniteHeight);
        if (!double.IsFinite(result.Bounds.Width) || !double.IsFinite(result.Bounds.Height)) {
            throw new InvalidOperationException("Layout arithmetic exceeded the finite coordinate range.");
        }
        _cache.Add(key, result);
        return result;
    }

    private LayoutBox ComputeCore(LayoutNode node, double? cbWidth, double? cbHeight,
        double? forcedWidth, double? forcedHeight, double? limitWidth, double? limitHeight, bool collapse,
        bool indefiniteHeight) {
        LayoutStyle style = node.Style;
        if (style.Display == Display.None) {
            return Hidden(node);
        }
        Edges padding = style.Padding.Resolve(cbWidth);
        Edges margin = style.Margin.Resolve(cbWidth);
        double extraWidth = padding.Horizontal + style.Border.Horizontal;
        double extraHeight = padding.Vertical + style.Border.Vertical;
        double? width = forcedWidth ?? Dimension(style.Width, cbWidth, extraWidth, style);
        double? height = forcedHeight ?? Dimension(style.Height, cbHeight, extraHeight, style);
        if (width.HasValue) {
            width = ClampDimension(width.Value, style, true, cbWidth, extraWidth);
        }
        if (height.HasValue) {
            height = ClampDimension(height.Value, style, false, cbHeight, extraHeight);
        }
        // A box with a ratio that its content sizes (shrink-to-fit) has its fit-content width first, so that its
        // automatic height is its ratio's (as the Rust core).
        if (style.AspectRatio.HasValue && !width.HasValue && !height.HasValue && node.Measurer is null) {
            double max = IntrinsicContent(node, true, false, cbWidth, cbHeight) + extraWidth;
            width = limitWidth is double limit && limit < max
                ? Math.Max(limit, IntrinsicContent(node, true, true, cbWidth, cbHeight) + extraWidth)
                : max;
        }
        bool ratioHeight = false;
        if (style.AspectRatio is double ratio) {
            // A size the parent gave (stretch, fill, shrink-to-fit, flexing) to an axis whose own size is auto, with
            // the other axis indefinite: the other axis's limits, through the ratio, bound it first.
            if (width.HasValue && !height.HasValue && !Dimension(style.Width, cbWidth, extraWidth, style).HasValue) {
                width = ClampDimension(TransferredLimits(style, true, ratio, cbHeight, extraHeight, extraWidth)
                    .Clamp(width.Value), style, true, cbWidth, extraWidth);
            } else if (height.HasValue && !width.HasValue
                && !Dimension(style.Height, cbHeight, extraHeight, style).HasValue) {
                height = ClampDimension(TransferredLimits(style, false, ratio, cbWidth, extraWidth, extraHeight)
                    .Clamp(height.Value), style, false, cbHeight, extraHeight);
            }
            if (width.HasValue && !height.HasValue) {
                height = Transfer(width.Value, extraWidth, extraHeight, ratio, true, style.BoxSizing);
                ratioHeight = style.MinHeight.Unit == LengthUnit.Auto && !ScrollContainer(style);
            } else if (height.HasValue && !width.HasValue) {
                width = Transfer(height.Value, extraHeight, extraWidth, ratio, false, style.BoxSizing);
            }
        }
        if (width.HasValue) {
            width = ClampDimension(width.Value, style, true, cbWidth, extraWidth);
        }
        if (height.HasValue) {
            height = ClampDimension(height.Value, style, false, cbHeight, extraHeight);
        }
        if (node.Measurer is not null) {
            MeasureRequest request = new(Axis(width, limitWidth, extraWidth), Axis(height, limitHeight, extraHeight));
            LayoutSize content = Measure(node.Measurer, request);
            double measuredWidth = width ?? content.Width + extraWidth;
            double measuredHeight = height ?? content.Height + extraHeight;
            measuredWidth = ClampDimension(measuredWidth, style, true, cbWidth, extraWidth);
            if (style.AspectRatio is double leafRatio && !width.HasValue && !height.HasValue) {
                Limits limits = TransferredLimits(style, true, leafRatio, cbHeight, extraHeight, extraWidth);
                measuredWidth = ClampDimension(limits.Clamp(measuredWidth), style, true, cbWidth, extraWidth);
            }
            measuredHeight = ClampDimension(measuredHeight, style, false, cbHeight, extraHeight);
            // Max-width can constrain an initially unbounded leaf. Remeasure wrapping text at that width.
            if (!width.HasValue && measuredWidth < content.Width + extraWidth - EPSILON) {
                content = Measure(node.Measurer, request with {
                    Width = new MeasureAxis(MeasureMode.Exactly, Math.Max(0, measuredWidth - extraWidth))
                });
                if (!height.HasValue) {
                    measuredHeight = ClampDimension(content.Height + extraHeight, style, false, cbHeight, extraHeight);
                }
            }
            // An empty block leaf lets margins collapse through it; content (a line box) does not.
            bool through = style.Display is Display.Block or Display.FlowRoot && !BlocksCollapseThrough(style, padding, height, cbHeight)
                && measuredHeight == 0 && content.Height == 0;
            return new LayoutBox(node, new LayoutSize(measuredWidth, measuredHeight), padding, margin, []) {
                Collapse = new MarginCollapse(default, default, through)
            };
        }
        return style.Display is Display.Block or Display.FlowRoot
            ? Block(node, cbWidth, cbHeight, width, height, padding, margin, extraWidth, extraHeight, limitWidth,
                collapse, ratioHeight, indefiniteHeight)
            : Flex(node, cbWidth, cbHeight, width, height, padding, margin, extraWidth, extraHeight, limitWidth,
                ratioHeight, indefiniteHeight);
    }

    private static MeasureAxis Axis(double? exact, double? limit, double extra) => exact.HasValue
        ? new(MeasureMode.Exactly, Math.Max(0, exact.Value - extra))
        : limit.HasValue ? new(MeasureMode.AtMost, Math.Max(0, limit.Value - extra)) : new(MeasureMode.Undefined);

    private static LayoutSize Measure(IContentMeasurer measurer, MeasureRequest request) {
        LayoutSize size = measurer.Measure(request);
        if (!double.IsFinite(size.Width) || !double.IsFinite(size.Height) || size.Width < 0 || size.Height < 0) {
            throw new InvalidOperationException("Content measurers must return finite nonnegative sizes.");
        }
        return new LayoutSize(Constrain(size.Width, request.Width), Constrain(size.Height, request.Height));
    }

    private static double Constrain(double value, MeasureAxis axis) => axis.Mode switch {
        MeasureMode.Exactly => axis.Size,
        MeasureMode.AtMost => Math.Min(value, axis.Size),
        _ => value
    };

    private static LayoutBox Hidden(LayoutNode node) => new(node, default, default, default,
        node.Children.Select(Hidden).ToArray());

    private static double? Dimension(Length length, double? reference, double extra, LayoutStyle style) {
        double? value = length.Resolve(reference);
        return value.HasValue ? Math.Max(extra, value.Value + (style.BoxSizing == BoxSizing.ContentBox ? extra : 0)) : null;
    }

    private static double ClampDimension(double value, LayoutStyle style, bool row, double? reference, double extra) {
        double minimum = Dimension(row ? style.MinWidth : style.MinHeight, reference, extra, style) ?? extra;
        double maximum = Dimension(row ? style.MaxWidth : style.MaxHeight, reference, extra, style) ?? double.PositiveInfinity;
        return Math.Max(minimum, Math.Min(value, maximum));
    }

    /// <summary>Bounds on a size, as border-box lengths.</summary>
    private readonly record struct Limits(double Minimum, double Maximum)
    {
        public double Clamp(double value) => Math.Max(Minimum, Math.Min(value, Maximum));
    }

    /// <summary>
    /// CSS Sizing 4 §5.2.1, transferred minimum and maximum sizes: with a preferred aspect ratio and an indefinite
    /// size in the other axis, the other axis's minimum and maximum, converted through the ratio, bound a size in axis
    /// <paramref name="row"/>. Chromium applies them before the box's own limits, so those win.
    /// </summary>
    private static Limits TransferredLimits(LayoutStyle style, bool row, double ratio, double? otherReference,
        double otherExtra, double extra) {
        double? Convert(Length length) => Dimension(length, otherReference, otherExtra, style) is double other
            ? Transfer(other, otherExtra, extra, ratio, !row, style.BoxSizing) : null;
        return new Limits(Convert(row ? style.MinHeight : style.MinWidth) ?? double.NegativeInfinity,
            Convert(row ? style.MaxHeight : style.MaxWidth) ?? double.PositiveInfinity);
    }

    private static double Transfer(double size, double fromExtra, double toExtra, double ratio,
        bool fromWidth, BoxSizing sizing) {
        double input = sizing == BoxSizing.ContentBox ? Math.Max(0, size - fromExtra) : size;
        double output = fromWidth ? input / ratio : input * ratio;
        // Truncated to 1/64 point as Chromium's LayoutUnit::MulDiv, as the Rust core's `transfer`.
        if (double.IsFinite(output)) {
            output = Math.Truncate((output * 64) + 1e-6) / 64;
        }
        return Math.Max(toExtra, output + (sizing == BoxSizing.ContentBox ? toExtra : 0));
    }

    private static bool IsRow(LayoutStyle style) => style.Direction is FlexDirection.Row or FlexDirection.RowReverse;
    private static bool IsReverse(LayoutStyle style) => style.Direction is FlexDirection.RowReverse or FlexDirection.ColumnReverse;
    private static double Main(LayoutBox box, bool row) => row ? box.Bounds.Width : box.Bounds.Height;
    private static double Cross(LayoutBox box, bool row) => row ? box.Bounds.Height : box.Bounds.Width;
    private static double Sum(Edges edges, bool row) => row ? edges.Horizontal : edges.Vertical;
    private static double Extra(LayoutNode node, bool row, double? cbWidth) =>
        Sum(node.Style.Padding.Resolve(cbWidth), row) + Sum(node.Style.Border, row);
    private static Align Alignment(LayoutStyle parent, LayoutStyle child) =>
        child.AlignSelf == Align.Auto ? parent.AlignItems : child.AlignSelf;

    private static LayoutBox Place(LayoutBox box, double x, double y, Edges margins, double? cbWidth, double? cbHeight) {
        LayoutStyle style = box.Node.Style;
        if (style.Position == Position.Relative) {
            x += style.Inset.Left.Resolve(cbWidth) ?? -(style.Inset.Right.Resolve(cbWidth) ?? 0);
            y += style.Inset.Top.Resolve(cbHeight) ?? -(style.Inset.Bottom.Resolve(cbHeight) ?? 0);
        }
        return box with { Bounds = box.Bounds with { X = x, Y = y }, Margins = margins };
    }
}
