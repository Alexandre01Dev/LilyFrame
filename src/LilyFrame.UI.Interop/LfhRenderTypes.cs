using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>A glyph as the host rasterized it, in logical pixels (<c>lfh_glyph</c>, 36 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public struct LfhGlyph
{
    /// <summary>Its atlas texture.</summary>
    public uint Texture;
    public float Width, Height;
    /// <summary>From the pen and the baseline (up).</summary>
    public float BearingX, BearingY;
    /// <summary>Its place in the atlas.</summary>
    public LfhRect Uv;
}

/// <summary>A glyph's variant as the host rasterized it (<c>lfh_glyph_variant</c>, 40 bytes, H4.4).</summary>
[StructLayout(LayoutKind.Sequential)]
public struct LfhGlyphVariant
{
    public LfhGlyph Glyph;
    public LfhGlyphFlags Flags;
}

/// <summary>A glyph's face, as its variant says (<c>LFH_GLYPH_*</c>).</summary>
[Flags]
public enum LfhGlyphFlags : uint
{
    None = 0,
    /// <summary>A colour page (an emoji's): drawn as an image at the text's alpha.</summary>
    Color = 1,
    /// <summary>The face places its glyphs at quarter-pixel pens (the pen plus an eighth, its quarter the variant).</summary>
    QuarterPens = 2,
    /// <summary>The face's text is drawn corrected: grayscale variants, turned text at twice its size.</summary>
    Corrected = 4,
}

/// <summary>What the host's renderer does (<c>lfh_host.flags</c>, <c>LFH_HOST_*</c>).</summary>
[Flags]
public enum LfhHostFlags : uint
{
    None = 0,
    /// <summary>It blurs a layer's picture: a blurred text shadow is cast from the text's silhouette.</summary>
    BlursLayers = 1,
}

/// <summary>
/// A frame in one call (<c>lfh_frame</c>, 104 bytes, H4.4): the list and its tables (valid until the view's next frame),
/// the cursor, whether it animates, when it wants its next frame, the scroll, and the picture's number (the same as the
/// last frame's for the same picture).
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct LfhFrame
{
    public uint Size;
    public LfhStatus Status;
    public LfhFrameFlags Flags;
    /// <summary>The pointer's look: 0 the arrow, else LF_UI_CURSOR_* + 1.</summary>
    public uint Cursor;
    public IntPtr Items, Clips, Matrices, Filters, FilterOps;
    public uint ItemCount, ClipCount, MatrixCount, FilterCount, FilterOpCount;
    /// <summary>1 while something moves on its own (draw again).</summary>
    public uint Animating;
    /// <summary>Seconds until the next frame wanted; negative for none.</summary>
    public double Wake;
    public float ScrollY;
    public uint Reserved0;
    public ulong Picture;
}

/// <summary>What an <see cref="LfhEvent"/> is (<c>LFH_EVENT_*</c>).</summary>
public enum LfhEventKind : uint
{
    /// <summary><see cref="LfhEvent.Code"/>: 1 move, 2 down, 3 up, 4 wheel, 5 pixels; <see cref="LfhEvent.Action"/> the button.</summary>
    Pointer = 1,
    /// <summary><see cref="LfhEvent.Code"/> GLFW's key; <see cref="LfhEvent.Action"/> 0 release, 1 press, 2 repeat.</summary>
    Key = 2,
    /// <summary><see cref="LfhEvent.Code"/> the code point typed.</summary>
    Text = 3,
    /// <summary>
    /// H4.5: a step of a trackpad's pinch: <see cref="LfhEvent.Code"/> its phase bits (1 began, 2 changed, 4 ended),
    /// <see cref="LfhEvent.Notches"/> the step's scale (above 0), X and Y where the fingers are.
    /// </summary>
    Pinch = 4,
}

/// <summary>One input event of a batch (<c>lfh_event</c>, 32 bytes, H4.4).</summary>
[StructLayout(LayoutKind.Sequential)]
public struct LfhEvent
{
    public LfhEventKind Kind;
    public uint Code;
    public uint Action;
    /// <summary>GLFW's modifier bits (1 shift, 2 control, 4 alt, 8 super).</summary>
    public uint Mods;
    public float X, Y, Notches;
    /// <summary>A key's character, 0 for none.</summary>
    public uint Typed;

    /// <summary>The pointer: <paramref name="kind"/> 1 move, 2 down, 3 up, 4 wheel (notches, positive down), 5 pixels.</summary>
    public static LfhEvent Pointer(uint kind, float x, float y, uint button = 0, float notches = 0, uint mods = 0) =>
        new() { Kind = LfhEventKind.Pointer, Code = kind, Action = button, X = x, Y = y, Notches = notches, Mods = mods };

    /// <summary>A key as GLFW reports it, and the character it types (0 none).</summary>
    public static LfhEvent Key(int key, int action, uint mods, uint typed = 0) =>
        new() { Kind = LfhEventKind.Key, Code = (uint)key, Action = (uint)action, Mods = mods, Typed = typed };

    /// <summary>A character typed.</summary>
    public static LfhEvent Text(uint codepoint) => new() { Kind = LfhEventKind.Text, Code = codepoint };

    /// <summary>
    /// A step of a trackpad's pinch (H4.5): <paramref name="phases"/> 1 began, 2 changed, 4 ended (at least one),
    /// <paramref name="scale"/> the step's (1 + the platform's magnification), at (<paramref name="x"/>, <paramref name="y"/>).
    /// The page hears it first; one it does not take magnifies the view (<see cref="RustHostView.Pinch"/>).
    /// </summary>
    public static LfhEvent Pinch(uint phases, float x, float y, float scale, uint mods = 0) =>
        new() { Kind = LfhEventKind.Pinch, Code = phases, X = x, Y = y, Notches = scale, Mods = mods };
}

/// <summary>
/// The engine calls a host gives the library (<c>lfh_host</c>'s callbacks): asked during <see cref="RustHostView.Render"/>
/// and <see cref="RustHostView.Events"/>, on the view's thread. The library keeps what it is given (glyphs, textures by
/// key): a call comes for what it has not seen.
/// </summary>
public interface ILfhHost
{
    /// <summary>A glyph of a face's file at a whole pixel size (logical), rasterized at the host's scale; false when the
    /// face has none. Asked only of a host without <see cref="GlyphVariant"/>.</summary>
    bool Glyph(string fontFile, int size, uint codepoint, out LfhGlyph glyph);

    /// <summary>
    /// A glyph at the page's size (fractional: 13.333) in a variant: the pen's quarter <paramref name="quarter"/> (0 to 3,
    /// for a face at quarter-pixel pens), in grayscale when <paramref name="grayscale"/> (for a face drawn corrected), in
    /// logical pixels, and its face's flags; false when the face has none. Asked once a glyph and variant.
    /// </summary>
    bool GlyphVariant(string fontFile, float size, uint codepoint, int quarter, bool grayscale, out LfhGlyph glyph, out LfhGlyphFlags flags);

    /// <summary>What the host's renderer does, read when the host is set.</summary>
    LfhHostFlags Flags { get; }

    /// <summary>Uploads straight RGBA (top row first) under <paramref name="key"/>; its texture, 0 on failure.</summary>
    uint Texture(string key, int width, int height, ReadOnlySpan<byte> rgba);

    /// <summary>Whether a glyph texture is a colour page (an emoji's layers): drawn as an image at the text's alpha.</summary>
    bool TextureIsColor(uint texture);

    void ClipboardSet(string text);

    string? ClipboardGet();
}
