using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop;

/// <summary>Return codes of the text-measurement ABI.</summary>
public enum UiTextStatus : uint
{
    /// <summary>Success.</summary>
    Ok = 0,
    /// <summary>A null, misaligned or overlapping pointer (the binding never produces one).</summary>
    InvalidArgument = 1,
    /// <summary>More than 0x110000 glyphs, or more than 16 MiB of text.</summary>
    InvalidCount = 2,
    /// <summary>An unexpected Rust panic.</summary>
    Panic = 8,
    /// <summary>Native storage could not grow.</summary>
    AllocationFailed = 9,
    /// <summary>The library and the caller disagree on the text ABI version.</summary>
    AbiMismatch = 10,
    /// <summary>A metric or glyph out of range, glyphs not in strictly increasing codepoint order.</summary>
    InvalidFont = 32,
    /// <summary>The text is not well-formed UTF-8.</summary>
    InvalidText = 33,
    /// <summary>A font size that is not positive, a negative line height or letter spacing, NaN or infinity.</summary>
    InvalidTextStyle = 34,
    /// <summary>An unknown mode, a size on an axis that takes none, NaN, infinity or a negative size.</summary>
    MalformedRequest = 35,
}

/// <summary>
/// A font's line metrics at the pixel size its advances are given at (<c>lf_ui_font_metrics</c>, 56 bytes, text ABI 4),
/// with FreeType's signs, as FrogEngine's <c>Font.GetMetrics()</c> reports them: <see cref="Descent"/> is zero or negative.
/// <see cref="XHeight"/> is the lowercase x's height above the baseline at the pixel size, <see cref="CapHeight"/> the
/// capitals', zero or positive: 0 when the host does not know it.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiFontMetrics(double PixelSize, double Ascent, double Descent, double LineGap,
    double MissingAdvance = 0, double XHeight = 0, double CapHeight = 0);

/// <summary>One glyph's advance at the font's pixel size (<c>lf_ui_glyph_advance</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiGlyphAdvance
{
    /// <summary>A Unicode scalar value.</summary>
    public readonly uint Codepoint;
    private readonly uint _reserved;
    /// <summary>The horizontal advance, at the font's pixel size.</summary>
    public readonly double Advance;

    /// <summary>A glyph table entry; tables are in strictly increasing codepoint order.</summary>
    public UiGlyphAdvance(uint codepoint, double advance)
    {
        Codepoint = codepoint;
        _reserved = 0;
        Advance = advance;
    }
}

/// <summary>
/// A kerning pair (<c>lf_ui_kern_pair</c>, 16 bytes, text ABI 2): the advance adjustment after <see cref="Left"/> when
/// <see cref="Right"/> follows it, at the font's pixel size like the advances (a <c>kern</c> table's or GPOS pair
/// adjustment's font units × pixel size ÷ units per em). Tables are strictly increasing by left, then right.
/// </summary>
/// <param name="Left">The first character's Unicode scalar value.</param>
/// <param name="Right">The second character's.</param>
/// <param name="Adjustment">Added to the first one's advance; finite, usually negative.</param>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiKernPair(uint Left, uint Right, double Adjustment);

/// <summary>How a text is set (<c>lf_ui_text_style</c>, 24 bytes).</summary>
/// <param name="FontSize">The size the text is set at; the font's advances scale from its pixel size.</param>
/// <param name="LineHeight">A multiple of the font size, or 0 for <c>normal</c> (ascent - descent + line gap).</param>
/// <param name="LetterSpacing">Added after every character; may be negative (a width that would be negative is 0).</param>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiTextStyle(double FontSize, double LineHeight = 0, double LetterSpacing = 0);

/// <summary>
/// Experimental binding to the Rust text measurer: fonts the host describes once (line metrics and glyph advances, as
/// its rasterizer reports them) and line breaking that is the library's, the same on every host. Loads executable code:
/// only supply an explicit absolute path to a trusted native library.
/// </summary>
/// <remarks>
/// The rules (in <c>lilyframe_ui.h</c>): white space collapses, breaks only at spaces, greedy lines, advances scaled
/// to the font size plus letter spacing, and lines of the style's line height or the font's own. One line at the
/// font's size is the sum of the advances, as FrogEngine's <c>font_measure_text</c> computes it. The engine owns its
/// fonts: disposing it destroys them before the module is released. Calls are serialized on this instance and
/// allocate no managed memory.
/// </remarks>
public sealed unsafe class RustTextEngine : IDisposable
{
    private const uint EXPECTED_ABI_VERSION = 1;
    private const uint EXPECTED_TEXT_ABI_VERSION = 4;

    private readonly Lock _lifetime = new();
    private readonly ModuleHandle _owner;
    private readonly delegate* unmanaged[Cdecl]<uint, UiFontMetrics*, UiGlyphAdvance*, uint, UiKernPair*, uint,
        IntPtr*, UiTextStatus> _create;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, UiTextStyle*, UiMeasureRequest*, UiSize*,
        UiTextStatus> _measure;

    /// <summary>Loads the trusted module and checks its base and text ABI versions.</summary>
    public RustTextEngine(string trustedAbsoluteLibraryPath)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(trustedAbsoluteLibraryPath);
        if (!Path.IsPathFullyQualified(trustedAbsoluteLibraryPath))
        {
            throw new ArgumentException("Supply a trusted absolute native library path.",
                nameof(trustedAbsoluteLibraryPath));
        }
        if (!Environment.Is64BitProcess)
        {
            throw new PlatformNotSupportedException("The experimental LilyFrame UI ABI requires a 64-bit process.");
        }
        ModuleHandle owner = new();
        try
        {
            string path = trustedAbsoluteLibraryPath;
            owner.Load(path);
            uint abi = ((delegate* unmanaged[Cdecl]<uint>)owner.Export("lf_ui_abi_version", path))();
            if (abi != EXPECTED_ABI_VERSION)
            {
                throw new NotSupportedException(
                    $"Expected experimental LilyFrame UI ABI {EXPECTED_ABI_VERSION}, but '{path}' reported {abi}.");
            }
            TextAbiVersion = ((delegate* unmanaged[Cdecl]<uint>)owner.Export("lf_ui_text_abi_version", path))();
            if (TextAbiVersion != EXPECTED_TEXT_ABI_VERSION)
            {
                throw new NotSupportedException("Expected experimental LilyFrame UI text ABI " +
                    $"{EXPECTED_TEXT_ABI_VERSION}, but '{path}' reported {TextAbiVersion}.");
            }
            _create = (delegate* unmanaged[Cdecl]<uint, UiFontMetrics*, UiGlyphAdvance*, uint, UiKernPair*, uint,
                IntPtr*, UiTextStatus>)owner.Export("lf_ui_text_font_create_kerned", path);
            _measure = (delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, UiTextStyle*, UiMeasureRequest*, UiSize*,
                UiTextStatus>)owner.Export("lf_ui_text_measure", path);
            owner.SetDestroy(owner.Export("lf_ui_text_font_destroy", path));
            _owner = owner;
        }
        catch
        {
            owner.Dispose();
            throw;
        }
    }

    /// <summary>Text ABI version checked when the module was opened.</summary>
    public uint TextAbiVersion { get; }

    /// <summary>
    /// Creates a font from its metrics and its glyph advances in strictly increasing codepoint order. On any status
    /// but <see cref="UiTextStatus.Ok"/>, <paramref name="font"/> is null.
    /// </summary>
    /// <exception cref="ObjectDisposedException">This engine has been disposed.</exception>
    public UiTextStatus CreateFont(in UiFontMetrics metrics, ReadOnlySpan<UiGlyphAdvance> glyphs,
        out RustTextFont? font) => CreateFont(metrics, glyphs, [], out font);

    /// <summary>
    /// Creates a font from its metrics, its glyph advances (strictly increasing codepoints) and its kerning pairs
    /// (strictly increasing by left, then right; text ABI 2): text set in it adds a pair's adjustment, scaled to the
    /// font size, between two characters of a word, across a collapsed space and after a hyphen or slash break, never
    /// across text runs. On any status but <see cref="UiTextStatus.Ok"/>, <paramref name="font"/> is null.
    /// </summary>
    /// <exception cref="ObjectDisposedException">This engine has been disposed.</exception>
    public UiTextStatus CreateFont(in UiFontMetrics metrics, ReadOnlySpan<UiGlyphAdvance> glyphs,
        ReadOnlySpan<UiKernPair> kerning, out RustTextFont? font)
    {
        lock (_lifetime)
        {
            ObjectDisposedException.ThrowIf(_owner.IsClosed, this);
            font = null;
            IntPtr handle = IntPtr.Zero;
            UiTextStatus status;
            fixed (UiFontMetrics* metricsPointer = &metrics)
            fixed (UiGlyphAdvance* glyphPointer = glyphs)
            fixed (UiKernPair* pairPointer = kerning)
            {
                status = _create(EXPECTED_TEXT_ABI_VERSION, metricsPointer, glyphPointer, (uint)glyphs.Length,
                    pairPointer, (uint)kerning.Length, &handle);
            }
            if (status == UiTextStatus.Ok)
            {
                _owner.Adopt(handle);
                font = new RustTextFont(this, handle);
            }
            GC.KeepAlive(_owner);
            return status;
        }
    }

    /// <summary>
    /// Measures UTF-8 <paramref name="utf8"/> set in <paramref name="font"/> with <paramref name="style"/> for
    /// <paramref name="request"/> (its node and content are ignored). <paramref name="size"/> is set on
    /// <see cref="UiTextStatus.Ok"/> only.
    /// </summary>
    /// <exception cref="ObjectDisposedException">This engine or the font has been disposed.</exception>
    /// <exception cref="ArgumentException">The font belongs to another engine.</exception>
    public UiTextStatus Measure(RustTextFont font, ReadOnlySpan<byte> utf8, in UiTextStyle style,
        in UiMeasureRequest request, out UiSize size)
    {
        ArgumentNullException.ThrowIfNull(font);
        lock (_lifetime)
        {
            ObjectDisposedException.ThrowIf(_owner.IsClosed, this);
            if (font.Engine != this)
            {
                throw new ArgumentException("The font belongs to another text engine.", nameof(font));
            }
            ObjectDisposedException.ThrowIf(font.Handle == IntPtr.Zero, font);
            UiSize local = default;
            UiTextStatus status;
            fixed (byte* text = utf8)
            fixed (UiTextStyle* stylePointer = &style)
            fixed (UiMeasureRequest* requestPointer = &request)
            {
                status = _measure(font.Handle, text, (uint)utf8.Length, stylePointer, requestPointer, &local);
            }
            GC.KeepAlive(_owner);
            size = local;
            return status;
        }
    }

    /// <summary>The loaded module, to check that a font is shared within one library.</summary>
    internal IntPtr Module => _owner.DangerousGetHandle();

    /// <summary>Runs <paramref name="use"/> with the live native handle of <paramref name="font"/>, under the lock.</summary>
    internal T Use<T>(RustTextFont font, Func<IntPtr, T> use)
    {
        lock (_lifetime)
        {
            ObjectDisposedException.ThrowIf(_owner.IsClosed, this);
            ObjectDisposedException.ThrowIf(font.Handle == IntPtr.Zero, font);
            T result = use(font.Handle);
            GC.KeepAlive(_owner);
            return result;
        }
    }

    internal void Destroy(RustTextFont font)
    {
        lock (_lifetime)
        {
            if (font.Handle != IntPtr.Zero && !_owner.IsClosed)
            {
                _owner.Release(font.Handle);
            }
            font.Handle = IntPtr.Zero;
        }
    }

    /// <summary>Destroys every font this engine created, then releases the module.</summary>
    public void Dispose()
    {
        lock (_lifetime)
        {
            _owner.Dispose();
        }
    }

    // Owns the module and the fonts: fonts are destroyed before the module is freed, including on finalization.
    private sealed class ModuleHandle() : SafeHandle(IntPtr.Zero, ownsHandle: true)
    {
        private readonly HashSet<IntPtr> _fonts = [];
        private IntPtr _destroy;
        public override bool IsInvalid => handle == IntPtr.Zero;

        public void Load(string path) => SetHandle(NativeLibrary.Load(path));
        public void SetDestroy(IntPtr destroy) => _destroy = destroy;
        public void Adopt(IntPtr font) => _fonts.Add(font);

        public void Release(IntPtr font)
        {
            if (_fonts.Remove(font))
            {
                ((delegate* unmanaged[Cdecl]<IntPtr, void>)_destroy)(font);
            }
        }

        public IntPtr Export(string export, string path) =>
            NativeLibrary.TryGetExport(handle, export, out IntPtr address)
                ? address
                : throw new EntryPointNotFoundException($"Native library '{path}' is missing export '{export}'.");

        protected override bool ReleaseHandle()
        {
            try
            {
                foreach (IntPtr font in _fonts)
                {
                    ((delegate* unmanaged[Cdecl]<IntPtr, void>)_destroy)(font);
                }
                _fonts.Clear();
            }
            finally
            {
                NativeLibrary.Free(handle);
            }
            return true;
        }
    }
}

/// <summary>A font created by a <see cref="RustTextEngine"/>, immutable; disposing it destroys it.</summary>
public sealed class RustTextFont : IDisposable
{
    internal RustTextFont(RustTextEngine engine, IntPtr handle)
    {
        Engine = engine;
        Handle = handle;
    }

    internal RustTextEngine Engine { get; }
    internal IntPtr Handle { get; set; }

    /// <summary>Destroys the font; later measures with it throw <see cref="ObjectDisposedException"/>.</summary>
    public void Dispose() => Engine.Destroy(this);
}

/// <summary>
/// An <see cref="IUiMeasurer"/> for text leaves: each content key names a text, a font and a style, measured by a
/// <see cref="RustTextEngine"/>. Texts are encoded to UTF-8 once, strictly (a lone surrogate throws), and measuring
/// allocates nothing. Give a changed text a new key: the document keeps answers by key.
/// </summary>
public sealed class RustTextMeasurer(RustTextEngine engine) : IUiMeasurer
{
    private static readonly UTF8Encoding STRICT_UTF8 = new(encoderShouldEmitUTF8Identifier: false,
        throwOnInvalidBytes: true);
    private readonly Dictionary<ulong, Entry> _texts = [];

    /// <summary>Sets the text behind <paramref name="content"/>.</summary>
    /// <exception cref="ArgumentException"><paramref name="text"/> is not valid UTF-16 (a lone surrogate).</exception>
    public void Set(ulong content, string text, RustTextFont font, in UiTextStyle style)
    {
        ArgumentNullException.ThrowIfNull(text);
        ArgumentNullException.ThrowIfNull(font);
        _texts[content] = new Entry(STRICT_UTF8.GetBytes(text), font, style);
    }

    /// <summary>Forgets the text behind <paramref name="content"/>.</summary>
    public bool Remove(ulong content) => _texts.Remove(content);

    /// <inheritdoc />
    /// <exception cref="KeyNotFoundException">No text was set for the request's content key.</exception>
    /// <exception cref="InvalidOperationException">The measurer refused the text, its style or the request.</exception>
    public UiSize Measure(in UiMeasureRequest request)
    {
        if (!_texts.TryGetValue(request.Content, out Entry entry))
        {
            throw new KeyNotFoundException($"No text for content key {request.Content}.");
        }
        UiTextStatus status = engine.Measure(entry.Font, entry.Utf8, entry.Style, request, out UiSize size);
        return status == UiTextStatus.Ok
            ? size
            : throw new InvalidOperationException($"Text measurement failed: {status}.");
    }

    private readonly record struct Entry(byte[] Utf8, RustTextFont Font, UiTextStyle Style);
}
