using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop;

/// <summary>Display-list command kinds (<c>LF_UI_PAINT_*</c>).</summary>
public enum UiPaintKind : uint
{
    /// <summary>Fill <see cref="UiPaintCommand.Rect"/> (a border box) with <see cref="UiPaintCommand.Rgba"/>, corners rounded by <see cref="UiPaintCommand.Radii"/>.</summary>
    Fill = 1,
    /// <summary>
    /// Stroke the band between <see cref="UiPaintCommand.Rect"/> (a border box) and the box moved in by
    /// <see cref="UiPaintCommand.Border"/>, with <see cref="UiPaintCommand.Rgba"/>; the outer corners are rounded by
    /// <see cref="UiPaintCommand.Radii"/> and the inner curves follow from them, as in CSS.
    /// </summary>
    Border = 2,
    /// <summary>
    /// One line of a text leaf: <see cref="UiPaintCommand.Rect"/> is its line box; its
    /// <see cref="UiPaintCommand.GlyphCount"/> glyphs from <see cref="UiPaintCommand.FirstGlyph"/> are drawn in
    /// <see cref="UiPaintCommand.Font"/> at <see cref="UiPaintCommand.FontSize"/>, each with its origin at
    /// (its x, <see cref="UiPaintCommand.Baseline"/>).
    /// </summary>
    Text = 3,
    /// <summary>A measured leaf the host draws itself: <see cref="UiPaintCommand.Content"/> in <see cref="UiPaintCommand.Rect"/>, its content box.</summary>
    Content = 4,
    /// <summary>Clip what follows, until the matching <see cref="PopClip"/>, to <see cref="UiPaintCommand.Rect"/> (a padding box) with <see cref="UiPaintCommand.Radii"/>, within the clips already pushed.</summary>
    PushClip = 5,
    /// <summary>End the innermost clip.</summary>
    PopClip = 6,
    /// <summary>
    /// Draw what follows, until the matching <see cref="PopTransform"/>, through <see cref="UiPaintCommand.Matrix"/>
    /// (document ABI 37): a rotated, skewed or flipped box, its commands and those inside it as laid out, within the
    /// transformations already pushed.
    /// </summary>
    PushTransform = 7,
    /// <summary>End the innermost transformation.</summary>
    PopTransform = 8,
    /// <summary>
    /// A node's outline (document ABI 43, for a node whose <see cref="UiStyle.PaintFlags"/> has
    /// <see cref="UiPaintFlags.Outline"/>): <see cref="UiPaintCommand.Rect"/> is its border box, around which the host
    /// draws the ring (its width, style, colour and offset are the host's), where Chromium paints it: within the clips
    /// of its ancestors, not its own.
    /// </summary>
    Outline = 9,
    /// <summary>
    /// A rule between two columns of the multi-column container <see cref="UiPaintCommand.Node"/> (document ABI 44):
    /// <see cref="UiPaintCommand.Rect"/> is the rule, <see cref="UiPaintCommand.Rgba"/> its colour and
    /// <see cref="UiPaintCommand.Content"/> its <see cref="UiColumnRule"/> style, drawn as one side of a border.
    /// </summary>
    ColumnRule = 10,
}

/// <summary>What the display list draws for a node besides its box (<c>LF_UI_PAINT_FLAG_*</c>, document ABI 43).</summary>
[Flags]
public enum UiPaintFlags : uint
{
    None = 0,
    /// <summary>The node has an outline (CSS <c>outline-style</c> not <c>none</c>): a <see cref="UiPaintKind.Outline"/> command.</summary>
    Outline = 1,
}

/// <summary>An absolute rectangle of the display list, in scene points (<c>lf_ui_paint_rect</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiPaintRect(float X, float Y, float Width, float Height);

/// <summary>Corner radii of the display list (<c>lf_ui_paint_corners</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiPaintCorners(float TopLeft, float TopRight, float BottomRight, float BottomLeft)
{
    /// <summary>Whether every corner is square.</summary>
    public bool IsZero => TopLeft == 0 && TopRight == 0 && BottomRight == 0 && BottomLeft == 0;
}

/// <summary>Border widths of the display list (<c>lf_ui_paint_edges</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiPaintEdges(float Left, float Top, float Right, float Bottom);

/// <summary>
/// One display-list command (<c>lf_ui_paint_command</c>, 104 bytes); the members its <see cref="Kind"/> does not use are
/// zero. Colors are straight 0xRRGGBBAA.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiPaintCommand
{
    /// <summary>What to draw.</summary>
    public readonly UiPaintKind Kind;
    /// <summary><see cref="UiPaintKind.Fill"/>, <see cref="UiPaintKind.Border"/>, <see cref="UiPaintKind.Text"/>: the color.</summary>
    public readonly uint Rgba;
    /// <summary>The node that painted it.</summary>
    public readonly UiNodeId Node;
    /// <summary>The border box, line box, content box or clip box.</summary>
    public readonly UiPaintRect Rect;
    /// <summary><see cref="UiPaintKind.Fill"/>, <see cref="UiPaintKind.Border"/>, <see cref="UiPaintKind.PushClip"/>: corner radii.</summary>
    public readonly UiPaintCorners Radii;
    /// <summary><see cref="UiPaintKind.Border"/>: widths.</summary>
    public readonly UiPaintEdges Border;
    /// <summary><see cref="UiPaintKind.Content"/>: the host's key.</summary>
    public readonly ulong Content;
    /// <summary><see cref="UiPaintKind.Text"/>: a document font (<see cref="RustUiDocument.AddFont"/>).</summary>
    public readonly uint Font;
    /// <summary><see cref="UiPaintKind.Text"/>: the line's first glyph in the glyph list.</summary>
    public readonly uint FirstGlyph;
    /// <summary><see cref="UiPaintKind.Text"/>: the line's glyph count.</summary>
    public readonly uint GlyphCount;
    /// <summary><see cref="UiPaintKind.Text"/>: the font size.</summary>
    public readonly float FontSize;
    /// <summary><see cref="UiPaintKind.Text"/>: the absolute y the glyphs sit on.</summary>
    public readonly float Baseline;

    /// <summary>
    /// A <see cref="UiPaintKind.PushTransform"/>'s matrix <c>(a, b, c, d, e, f)</c>: <c>x' = a x + c y + e</c>,
    /// <c>y' = b x + d y + f</c> (carried in <see cref="Radii"/> and <see cref="Rect"/>'s position).
    /// </summary>
    public (float A, float B, float C, float D, float E, float F) Matrix =>
        (Radii.TopLeft, Radii.TopRight, Radii.BottomRight, Radii.BottomLeft, Rect.X, Rect.Y);
    private readonly uint _reserved;
}

/// <summary>A glyph of a <see cref="UiPaintKind.Text"/> line (<c>lf_ui_paint_glyph</c>, 8 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiPaintGlyph
{
    /// <summary>A Unicode scalar value.</summary>
    public readonly uint Codepoint;
    /// <summary>The absolute x of its origin; its y is the line's baseline.</summary>
    public readonly float X;
}

/// <summary>What a display list holds (<c>lf_ui_paint_info</c>, 32 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiPaintInfo
{
    /// <summary>The document revision the list was read at: rebuild a list when it changes.</summary>
    public readonly ulong DocumentRevision;
    /// <summary>The scene revision (boxes and paint) the list was read at.</summary>
    public readonly ulong SceneRevision;
    /// <summary>Commands written, or required on <see cref="UiDocumentStatus.BufferTooSmall"/>.</summary>
    public readonly uint CommandCount;
    /// <summary>Glyphs written, or required on <see cref="UiDocumentStatus.BufferTooSmall"/>.</summary>
    public readonly uint GlyphCount;
    /// <summary>The deepest clip nesting.</summary>
    public readonly uint ClipDepth;
    private readonly uint _reserved;
}

/// <summary>A string's range in a batch's text (<see cref="UiBatchText"/>).</summary>
public readonly record struct UiTextRange(uint Offset, uint Length);

/// <summary>
/// The UTF-8 text of one batch: the strings of its text leaves, appended one after the other into a buffer kept across
/// batches (so steady-state batches allocate nothing). Pass <see cref="Utf8"/> to
/// <see cref="RustUiDocument.Apply(ulong, ReadOnlySpan{UiOperation}, ReadOnlySpan{byte}, Span{UiNodeId}, Span{UiSceneCommand}, IUiMeasurer, out UiBatchResult)"/>.
/// </summary>
public sealed class UiBatchText
{
    private const int MAX_BYTES = 1 << 24;
    private static readonly UTF8Encoding STRICT_UTF8 = new(encoderShouldEmitUTF8Identifier: false,
        throwOnInvalidBytes: true);
    private byte[] _bytes = new byte[256];
    private int _length;

    /// <summary>The text appended since the last <see cref="Clear"/>.</summary>
    public ReadOnlySpan<byte> Utf8 => _bytes.AsSpan(0, _length);

    /// <summary>Forgets the text, keeping the buffer.</summary>
    public void Clear() => _length = 0;

    /// <summary>Appends <paramref name="text"/>, strictly encoded, and returns its range.</summary>
    /// <exception cref="ArgumentException"><paramref name="text"/> is not valid UTF-16 (a lone surrogate).</exception>
    /// <exception cref="InvalidOperationException">The batch's text would exceed 16 MiB.</exception>
    public UiTextRange Append(string text)
    {
        ArgumentNullException.ThrowIfNull(text);
        return Append(text.AsSpan());
    }

    /// <inheritdoc cref="Append(string)"/>
    public UiTextRange Append(ReadOnlySpan<char> text)
    {
        int count = STRICT_UTF8.GetByteCount(text);
        if (count > MAX_BYTES - _length)
        {
            throw new InvalidOperationException("A batch's text is at most 16 MiB.");
        }
        if (_length + count > _bytes.Length)
        {
            Array.Resize(ref _bytes, Math.Min(MAX_BYTES, Math.Max(_bytes.Length * 2, _length + count)));
        }
        int written = STRICT_UTF8.GetBytes(text, _bytes.AsSpan(_length));
        var range = new UiTextRange((uint)_length, (uint)written);
        _length += written;
        return range;
    }
}

/// <summary>
/// A document's display list in buffers kept across reads, grown when the list outgrows them: the renderer-facing
/// output of the Rust UI core. <see cref="Refresh"/> reads it again only when the document revision changed; a
/// steady-state read allocates nothing.
/// </summary>
/// <example>
/// <code>
/// if (list.Refresh(document))
/// {
///     foreach (ref readonly UiPaintCommand command in list.Commands)
///     {
///         switch (command.Kind)
///         {
///             case UiPaintKind.Fill: /* rounded rect */ break;
///             case UiPaintKind.Text: foreach (UiPaintGlyph glyph in list.GlyphsOf(command)) { /* draw */ } break;
///             // ...
///         }
///     }
/// }
/// </code>
/// </example>
public sealed class UiDisplayList
{
    private UiPaintCommand[] _commands;
    private UiPaintGlyph[] _glyphs;
    private UiPaintInfo _info;
    private bool _read;

    /// <summary>Empty buffers of the given capacities.</summary>
    public UiDisplayList(int commandCapacity = 256, int glyphCapacity = 4096)
    {
        _commands = new UiPaintCommand[Math.Max(1, commandCapacity)];
        _glyphs = new UiPaintGlyph[Math.Max(1, glyphCapacity)];
    }

    /// <summary>The commands of the last read, in painter order.</summary>
    public ReadOnlySpan<UiPaintCommand> Commands => _commands.AsSpan(0, (int)_info.CommandCount);

    /// <summary>The glyphs of the last read; each <see cref="UiPaintKind.Text"/> command owns a range.</summary>
    public ReadOnlySpan<UiPaintGlyph> Glyphs => _glyphs.AsSpan(0, (int)_info.GlyphCount);

    /// <summary>What the last read held, and the revisions it was read at.</summary>
    public UiPaintInfo Info => _info;

    /// <summary>The glyphs of a <see cref="UiPaintKind.Text"/> command of this list (empty for another kind).</summary>
    public ReadOnlySpan<UiPaintGlyph> GlyphsOf(in UiPaintCommand text) => text.Kind == UiPaintKind.Text
        ? Glyphs.Slice((int)text.FirstGlyph, (int)text.GlyphCount)
        : [];

    /// <summary>
    /// Reads the display list if the document changed since the last read (or on the first call); returns whether
    /// it did. Grows the buffers as needed.
    /// </summary>
    /// <exception cref="InvalidOperationException">The library refused the read.</exception>
    public bool Refresh(RustUiDocument document)
    {
        ArgumentNullException.ThrowIfNull(document);
        // An empty scene read only reports the revisions: it costs nothing, unlike walking the display list.
        UiDocumentStatus status = document.ReadScene([], out UiSceneInfo probe);
        if (status is not (UiDocumentStatus.Ok or UiDocumentStatus.BufferTooSmall))
        {
            throw new InvalidOperationException($"Reading the display list failed: {status}.");
        }
        if (_read && probe.DocumentRevision == _info.DocumentRevision)
        {
            return false;
        }
        Read(document);
        return true;
    }

    /// <summary>Reads the display list now, growing the buffers as needed.</summary>
    /// <exception cref="InvalidOperationException">The library refused the read.</exception>
    public void Read(RustUiDocument document)
    {
        ArgumentNullException.ThrowIfNull(document);
        while (true)
        {
            UiDocumentStatus status = document.ReadPaint(_commands, _glyphs, out UiPaintInfo info);
            if (status == UiDocumentStatus.Ok)
            {
                _info = info;
                _read = true;
                return;
            }
            if (status != UiDocumentStatus.BufferTooSmall)
            {
                throw new InvalidOperationException($"Reading the display list failed: {status}.");
            }
            if (info.CommandCount > _commands.Length)
            {
                _commands = new UiPaintCommand[Math.Max(info.CommandCount, (uint)_commands.Length * 2)];
            }
            if (info.GlyphCount > _glyphs.Length)
            {
                _glyphs = new UiPaintGlyph[Math.Max(info.GlyphCount, (uint)_glyphs.Length * 2)];
            }
        }
    }
}
