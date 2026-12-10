using System.Collections.Immutable;
using LilyFrame.Layout;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Page;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Native;

/// <summary>The window a page is resolved for, in CSS pixels: <c>vw</c>, <c>vh</c> and breakpoints refer to it.
/// </summary>
public readonly record struct NativeViewport
{
    /// <summary>Creates a viewport.</summary>
    /// <exception cref="ArgumentOutOfRangeException">A size is negative or not finite.</exception>
    public NativeViewport(double width, double height)
    {
        if (!double.IsFinite(width) || width < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(width), width, "Viewport sizes must be finite and >= 0.");
        }

        if (!double.IsFinite(height) || height < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(height), height, "Viewport sizes must be finite and >= 0.");
        }

        Width = width;
        Height = height;
    }

    /// <summary>Width: the reference of <c>vw</c> and of breakpoints.</summary>
    public double Width { get; }

    /// <summary>Height: the reference of <c>vh</c>.</summary>
    public double Height { get; }

    /// <summary>
    /// The platform the page is shown on, by its names (<c>"windows windows11 desktop native"</c>,
    /// <c>"android mobile native"</c>, <c>"macos desktop native"</c>): the system, Windows' generation, the form
    /// factor and the target. A style's <c>@windows</c>, <c>@android</c>, <c>@mobile</c>, <c>@native</c>… blocks apply
    /// where it names them; empty for none.
    /// </summary>
    public string Platform { get; init; } = "";
}

/// <summary>The interaction states active on a node, supplied by the host (the browser tracks them on the web).
/// </summary>
[Flags]
public enum NativeStates
{
    /// <summary>No state: only base and breakpoint declarations apply.</summary>
    None = 0,

    /// <summary>The pointer is over the node (<c>:hover</c>).</summary>
    Hover = 1,

    /// <summary>The node has keyboard focus (<c>:focus</c>, emitted as <c>:focus-visible</c>).</summary>
    Focus = 2,

    /// <summary>The node is being pressed (<c>:active</c>).</summary>
    Active = 4,

    /// <summary>The node is disabled (<c>:disabled</c>).</summary>
    Disabled = 8,
}

/// <summary>Line style of a border or outline.</summary>
public enum NativeLineStyle
{
    /// <summary>No line; its width is zero, as CSS computes it.</summary>
    None,

    /// <summary>Solid.</summary>
    Solid,

    /// <summary>Dashed.</summary>
    Dashed,

    /// <summary>Dotted.</summary>
    Dotted,

    /// <summary>Two lines.</summary>
    Double,
}

/// <summary>Horizontal alignment of text lines. LilyFrame 0.1 is left-to-right: <c>start</c> is left.</summary>
public enum NativeTextAlign
{
    /// <summary>Left (<c>left</c>, <c>start</c>).</summary>
    Left,

    /// <summary>Right (<c>right</c>, <c>end</c>).</summary>
    Right,

    /// <summary>Centered.</summary>
    Center,

    /// <summary>Justified; the last line is left-aligned.</summary>
    Justify,
}

/// <summary>Pointer cursor. <see cref="Auto"/> lets the host choose by content (an I-beam over text).</summary>
public enum NativeCursor
{
    /// <summary>No cursor declared (CSS <c>auto</c>).</summary>
    Auto,

    /// <summary><c>default</c>.</summary>
    Default,

    /// <summary><c>pointer</c>.</summary>
    Pointer,

    /// <summary><c>text</c>.</summary>
    Text,

    /// <summary><c>move</c>.</summary>
    Move,

    /// <summary><c>grab</c>.</summary>
    Grab,

    /// <summary><c>grabbing</c>.</summary>
    Grabbing,

    /// <summary><c>not-allowed</c>.</summary>
    NotAllowed,

    /// <summary><c>wait</c>.</summary>
    Wait,

    /// <summary><c>crosshair</c>.</summary>
    Crosshair,

    /// <summary><c>ew-resize</c>.</summary>
    EwResize,

    /// <summary><c>ns-resize</c>.</summary>
    NsResize,

    /// <summary><c>help</c>.</summary>
    Help,
}

/// <summary>What a <see cref="NativeLineHeight"/> is.</summary>
public enum NativeLineHeightKind
{
    /// <summary>An absolute size in points (a length or percentage, inherited as that size).</summary>
    Points,
    /// <summary>A factor of the font size (a unitless MOSS value, inherited as a factor).</summary>
    Factor,
    /// <summary><c>normal</c>: the font's own line spacing, which only its metrics resolve (inherited as
    /// <c>normal</c>). Chromium on Windows: the ascent, descent and line gap at the size, each rounded, summed.</summary>
    Normal,
}

/// <summary>
/// A computed line height: a factor of the font size, an absolute size in points or <c>normal</c>, exactly as CSS
/// computes it.
/// </summary>
public readonly record struct NativeLineHeight(NativeLineHeightKind Kind, double Value)
{
    /// <summary>A factor of the font size.</summary>
    public static NativeLineHeight Factor(double factor) => new NativeLineHeight(NativeLineHeightKind.Factor, factor);

    /// <summary>An absolute line height in points.</summary>
    public static NativeLineHeight Points(double points) => new NativeLineHeight(NativeLineHeightKind.Points, points);

    /// <summary><c>normal</c>: resolved from the font's metrics by whoever lays the text out.</summary>
    public static NativeLineHeight Normal { get; } = new NativeLineHeight(NativeLineHeightKind.Normal, 0);

    /// <summary>Whether this is a factor of the font size.</summary>
    public bool IsFactor => Kind == NativeLineHeightKind.Factor;

    /// <summary>Whether this is <c>normal</c>.</summary>
    public bool IsNormal => Kind == NativeLineHeightKind.Normal;

    /// <summary>The line height in points for a font size; <c>normal</c> has none without the font's metrics.</summary>
    /// <exception cref="InvalidOperationException">The line height is <c>normal</c>.</exception>
    public double ToPoints(double fontSize) => Kind switch
    {
        NativeLineHeightKind.Factor => Value * fontSize,
        NativeLineHeightKind.Points => Value,
        _ => throw new InvalidOperationException(
            "A `normal` line height depends on the font's metrics: check IsNormal first."),
    };
}

/// <summary>A gradient colour stop at a fraction of the gradient line (0 start, 1 end; may be outside).</summary>
public sealed record NativeGradientStop(Color Color, double Offset);

/// <summary>
/// A CSS <c>linear-gradient</c>: the angle uses the CSS convention (0deg points up, clockwise), and stop offsets are
/// already fixed up as CSS Images 3 §3.5.3 specifies (missing positions filled, positions never decreasing).
/// </summary>
public sealed record NativeLinearGradient(double AngleDegrees, ImmutableArray<NativeGradientStop> Stops);

/// <summary>A background: exactly one of a solid colour or a gradient.</summary>
public sealed record NativeBackground(Color? Color, NativeLinearGradient? Gradient);

/// <summary>Corner radii in points, CSS order. The host scales them down when adjacent radii overlap the box
/// (CSS Backgrounds 3 §5.5), as browsers do.</summary>
public readonly record struct NativeCorners(double TopLeft, double TopRight, double BottomRight, double BottomLeft)
{
    /// <summary>Square corners.</summary>
    public static NativeCorners Zero => default;
}

/// <summary>The paint of the border on all four sides; the widths are <see cref="LayoutStyle.Border"/>.</summary>
public sealed record NativeBorder(NativeLineStyle Style, Color Color);

/// <summary>A focus ring outside the border box; it never affects layout.</summary>
public sealed record NativeOutline(double Width, NativeLineStyle Style, Color Color, double Offset);

/// <summary>One box-shadow layer in points.</summary>
public sealed record NativeShadow(double X, double Y, double Blur, double Spread, Color Color, bool Inset);

/// <summary>One transition: the MOSS target (<c>background</c>, <c>border-color</c>…), its CSS name, timing.</summary>
public sealed record NativeTransition(string Property, string CssProperty, double DurationMs, Easing Easing,
    double DelayMs);

/// <summary>Box paint a host draws for a node, in painter's order: shadows, background, border, then children, and
/// the outline. <see cref="Opacity"/> applies to the node and its subtree as one group.</summary>
public sealed record NativeBoxPaint(
    NativeBackground? Background,
    NativeBorder Border,
    NativeCorners Radius,
    ImmutableArray<NativeShadow> Shadows,
    double Opacity,
    NativeOutline? Outline);

/// <summary>
/// Text paint and metrics of a node. Everything here except <see cref="Ellipsis"/> and <see cref="Underline"/> is
/// inherited as CSS inherits it (family, size, weight, line height, letter spacing, alignment, colour, and
/// <see cref="NoWrap"/> for <c>white-space</c>) and is already resolved down the tree.
/// </summary>
public sealed record NativeTextStyle(
    ImmutableArray<string> FontFamily,
    double FontSize,
    int FontWeight,
    NativeLineHeight LineHeight,
    double LetterSpacing,
    NativeTextAlign Align,
    Color Color,
    bool NoWrap,
    bool Ellipsis,
    bool Underline)
{
    /// <summary>The line height in points; a <c>normal</c> one has none (<see cref="NativeLineHeight.ToPoints"/>).</summary>
    public double LineHeightPoints => LineHeight.ToPoints(FontSize);

    /// <summary>The text style <see cref="LilyFrame.Layout"/>'s <see cref="ITextMeasurer"/> receives; the family is
    /// the CSS list text and the line height a factor of the font size, or <see cref="TextStyle.NormalLineHeight"/>.
    /// </summary>
    public TextStyle ToTextStyle() => new TextStyle(
        string.Join(", ", FontFamily),
        FontSize,
        LineHeight.IsNormal || FontSize <= 0 ? 0 : LineHeightPoints / FontSize,
        FontWeight,
        LetterSpacing,
        NormalLineHeight: LineHeight.IsNormal);
}

/// <summary>
/// The native meaning of a node's MOSS style at one viewport and state set: the layout style
/// <see cref="LayoutEngine"/> (and the Rust core through <c>UiStyle</c>) consumes, the box and text paint, the
/// cursor and the transitions.
/// </summary>
public sealed record NativeStyle(
    LayoutStyle Layout,
    NativeBoxPaint Box,
    NativeTextStyle Text,
    NativeCursor Cursor,
    ImmutableArray<NativeTransition> Transitions);

/// <summary>One node of a resolved tree, parallel to the <see cref="LilyFrame.Model.Nodes.Node"/> tree.</summary>
/// <param name="Node">The model node.</param>
/// <param name="Path">Its path from the root: <c>$</c>, <c>$[0]</c>, <c>$[0][2]</c>…</param>
/// <param name="Role">How it takes part in layout; an <see cref="NodeRole.InlineRun"/> has no layout box.</param>
/// <param name="StyleName">The MOSS style it references, or null.</param>
/// <param name="Style">The resolved native style.</param>
/// <param name="Children">Resolved children, in model order.</param>
public sealed record NativeNode(
    Node Node,
    string Path,
    NodeRole Role,
    string? StyleName,
    NativeStyle Style,
    ImmutableArray<NativeNode> Children);

/// <summary>Packs colours for hosts and the Rust document ABI.</summary>
public static class NativeColors
{
    /// <summary>Straight 0xRRGGBBAA, alpha rounded to 8 bits as browsers do (<c>UiStyle.Rgba</c>).</summary>
    public static uint ToRgba(Color color)
    {
        uint alpha = (uint)Math.Round(Math.Clamp(color.A, 0, 1) * 255, MidpointRounding.AwayFromZero);
        return ((uint)color.R << 24) | ((uint)color.G << 16) | ((uint)color.B << 8) | alpha;
    }
}
