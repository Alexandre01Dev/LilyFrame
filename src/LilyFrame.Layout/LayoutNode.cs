using System.Collections.ObjectModel;

namespace LilyFrame.Layout;

public enum MeasureMode { Undefined, Exactly, AtMost, MinContent }

/// <summary>Undefined requests max-content; MinContent requests the smallest unbreakable contribution.</summary>
public readonly record struct MeasureAxis(MeasureMode Mode, double Size = 0);
public readonly record struct MeasureRequest(MeasureAxis Width, MeasureAxis Height);

/// <summary>
/// Measures a leaf's content box, without margins/border/padding. Implementations must be deterministic and
/// return finite nonnegative sizes. The engine enforces Exactly/AtMost sizes, and remeasures after flexing.
/// </summary>
public interface IContentMeasurer
{
    LayoutSize Measure(MeasureRequest request);
}

/// <summary>Text shaping seam for the native renderer; use the same fonts and HarfBuzz shaping as the web host.</summary>
public interface ITextMeasurer
{
    LayoutSize Measure(string text, TextStyle style, MeasureRequest request);
}

/// <summary>How a text is set for <see cref="ITextMeasurer"/>.</summary>
/// <param name="LineHeight">A multiple of the font size; 0 and unused when <paramref name="NormalLineHeight"/>.</param>
/// <param name="NormalLineHeight">CSS <c>line-height: normal</c>: the font's own line spacing, from its metrics (Chromium
/// on Windows: ascent, descent and line gap at the size, each rounded, summed).</param>
public sealed record TextStyle(string FontFamily, double FontSize = 16, double LineHeight = 1.2,
    int FontWeight = 400, double LetterSpacing = 0, bool NormalLineHeight = false);

/// <summary>Adapts the host's text shaper to intrinsic content measurement. No font or native dependency is bundled.</summary>
public sealed class TextContent(string text, TextStyle style, ITextMeasurer measurer) : IContentMeasurer
{
    public LayoutSize Measure(MeasureRequest request) => measurer.Measure(text, style, request);
}

/// <summary>An immutable tree node. Children are snapshotted. A measured node must be a leaf.</summary>
public sealed class LayoutNode
{
    public LayoutStyle Style { get; }
    public IReadOnlyList<LayoutNode> Children { get; }
    public IContentMeasurer? Measurer { get; }
    public string? Id { get; }

    public LayoutNode(LayoutStyle? style = null, IEnumerable<LayoutNode>? children = null,
        IContentMeasurer? measurer = null, string? id = null) {
        Style = style ?? new LayoutStyle();
        LayoutNode[] snapshot = children?.ToArray() ?? [];
        if (snapshot.Any(child => child is null)) {
            throw new ArgumentException("Children cannot contain null.", nameof(children));
        }
        if (measurer is not null && snapshot.Length != 0) {
            throw new ArgumentException("Measured nodes must be leaves.", nameof(children));
        }
        Children = Array.AsReadOnly(snapshot);
        Measurer = measurer;
        Id = id;
    }
}

/// <summary>
/// Immutable result. Bounds is relative to the parent's border-box origin. ContentBounds is local to this box.
/// Margins contains used (including distributed auto) margins. Overflow is not clipped by the layout engine.
/// </summary>
public sealed record LayoutBox
{
    public LayoutNode Node { get; }
    public LayoutRect Bounds { get; init; }
    public Edges Padding { get; }
    public Edges Border { get; }
    public Edges Margins { get; init; }
    public IReadOnlyList<LayoutBox> Children { get; private init; }
    /// <summary>What the box's vertical margins do in its block parent's formatting context.</summary>
    internal MarginCollapse Collapse { get; init; }
    /// <summary>
    /// The box stands for an absolute box whose containing block is an ancestor of its parent (a static box): the
    /// containing block lays it out once its own size is known. <see cref="StaticY"/> is its static block position
    /// in a block parent, from the parent's border-box top.
    /// </summary>
    internal bool Pending { get; init; }
    internal double StaticY { get; init; }
    /// <summary>Some box below this one is <see cref="Pending"/>.</summary>
    internal bool Escaping { get; private init; }
    public LayoutRect ContentBounds => new(Border.Left + Padding.Left, Border.Top + Padding.Top,
        Math.Max(0, Bounds.Width - Border.Horizontal - Padding.Horizontal),
        Math.Max(0, Bounds.Height - Border.Vertical - Padding.Vertical));

    internal LayoutBox(LayoutNode node, LayoutSize size, Edges padding, Edges margin, LayoutBox[] children) {
        Node = node;
        Bounds = new LayoutRect(0, 0, size.Width, size.Height);
        Padding = padding;
        Border = node.Style.Display == Display.None ? default : node.Style.Border;
        Margins = margin;
        Children = new ReadOnlyCollection<LayoutBox>(children);
        Escaping = children.Any(child => child.Pending || child.Escaping);
    }

    /// <summary>A copy with other children (and the escaping mark they give).</summary>
    internal LayoutBox WithChildren(LayoutBox[] children) => this with {
        Children = new ReadOnlyCollection<LayoutBox>(children),
        Escaping = children.Any(child => child.Pending || child.Escaping)
    };
}
