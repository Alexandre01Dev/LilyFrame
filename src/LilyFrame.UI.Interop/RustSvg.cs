using System.Buffers;
using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop;

/// <summary>Return codes of the SVG exports (<c>lf_svg_*</c>).</summary>
public enum UiSvgStatus : uint
{
    /// <summary>Success.</summary>
    Ok = 0,
    /// <summary>A null, misaligned or overlapping pointer (the binding never produces one).</summary>
    InvalidArgument = 1,
    /// <summary>The pixel buffer is smaller than width × height × 4 bytes.</summary>
    BufferTooSmall = 7,
    /// <summary>An unexpected Rust panic.</summary>
    Panic = 8,
    /// <summary>The text is not well-formed UTF-8 (the binding never produces one).</summary>
    InvalidText = 33,
    /// <summary>Not an SVG document the engine reads: no <c>svg</c> root element, malformed XML.</summary>
    NotSvg = 48,
    /// <summary>An SVG document with neither a width and height nor a view box: no natural size (it still draws).</summary>
    NoSize = 49,
    /// <summary>A side of 0 or over 8192 pixels; a negative, NaN or infinite viewport.</summary>
    InvalidSize = 50,
}

/// <summary>
/// Experimental binding to LilyFrame's SVG engine (native/lilyframe-svg), as the Rust core exports it: SVG images and
/// inline svg drawn to straight RGBA pixels as Edge draws them, by the same code FrogLight links, so that every host
/// shows a picture alike. Loads executable code: only supply an explicit absolute path to a trusted native library.
/// </summary>
/// <remarks>
/// The exports are stateless: calls may run on several threads at once. Disposing waits for none; a call that
/// started before keeps the module loaded until it returns.
/// </remarks>
public sealed unsafe class RustSvg : IDisposable
{
    private const uint EXPECTED_ABI_VERSION = 1;
    private const uint EXPECTED_SVG_ABI_VERSION = 1;
    /// <summary>The engine's largest picture side, in pixels.</summary>
    public const int MaxSide = 8192;

    private readonly ModuleHandle _module;
    private readonly delegate* unmanaged[Cdecl]<byte*, nuint, double*, double*, UiSvgStatus> _naturalSize;
    private readonly delegate* unmanaged[Cdecl]<byte*, nuint, uint, uint, double, double, byte*, nuint, UiSvgStatus> _render;

    /// <summary>Loads the trusted module and checks its base and SVG ABI versions.</summary>
    public RustSvg(string trustedAbsoluteLibraryPath)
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
        ModuleHandle module = new();
        try
        {
            string path = trustedAbsoluteLibraryPath;
            module.Load(path);
            uint abi = ((delegate* unmanaged[Cdecl]<uint>)module.Export("lf_ui_abi_version", path))();
            if (abi != EXPECTED_ABI_VERSION)
            {
                throw new NotSupportedException(
                    $"Expected experimental LilyFrame UI ABI {EXPECTED_ABI_VERSION}, but '{path}' reported {abi}.");
            }
            SvgAbiVersion = ((delegate* unmanaged[Cdecl]<uint>)module.Export("lf_svg_abi_version", path))();
            if (SvgAbiVersion != EXPECTED_SVG_ABI_VERSION)
            {
                throw new NotSupportedException("Expected LilyFrame SVG ABI " +
                    $"{EXPECTED_SVG_ABI_VERSION}, but '{path}' reported {SvgAbiVersion}.");
            }
            _naturalSize = (delegate* unmanaged[Cdecl]<byte*, nuint, double*, double*, UiSvgStatus>)
                module.Export("lf_svg_natural_size", path);
            _render = (delegate* unmanaged[Cdecl]<byte*, nuint, uint, uint, double, double, byte*, nuint, UiSvgStatus>)
                module.Export("lf_svg_render", path);
            _module = module;
        }
        catch
        {
            module.Dispose();
            throw;
        }
    }

    /// <summary>SVG ABI version checked when the module was opened.</summary>
    public uint SvgAbiVersion { get; }

    /// <summary>
    /// An SVG image's natural size in CSS pixels: its width and height, or with only a view box its ratio fitted in
    /// 300×150 (CSS Images 3 §5.2). <see cref="UiSvgStatus.NoSize"/> for an SVG document with neither,
    /// <see cref="UiSvgStatus.NotSvg"/> for a text that is not SVG the engine reads; the size is 0 unless
    /// <see cref="UiSvgStatus.Ok"/>.
    /// </summary>
    /// <exception cref="ObjectDisposedException">This engine has been disposed.</exception>
    public UiSvgStatus NaturalSize(string svg, out double width, out double height)
    {
        ArgumentNullException.ThrowIfNull(svg);
        double w = 0, h = 0;
        UiSvgStatus status = WithUtf8(svg, (text, length) =>
        {
            double ow = 0, oh = 0;
            UiSvgStatus s = _naturalSize(text, length, &ow, &oh);
            (w, h) = (ow, oh);
            return s;
        });
        (width, height) = status == UiSvgStatus.Ok ? (w, h) : (0, 0);
        return status;
    }

    /// <summary>
    /// Draws an SVG image at <paramref name="width"/>×<paramref name="height"/> pixels into <paramref name="rgba"/>
    /// (at least width × height × 4 bytes): straight RGBA, top row first, fully transparent pixels given their visible
    /// neighbours' colour two pixels deep. A document with no view box nor size takes its user units from
    /// <paramref name="viewportWidth"/>×<paramref name="viewportHeight"/> (the CSS pixels of the box it fills; 0 for the
    /// pixels). The buffer is written only on <see cref="UiSvgStatus.Ok"/>.
    /// </summary>
    /// <exception cref="ObjectDisposedException">This engine has been disposed.</exception>
    public UiSvgStatus Render(string svg, int width, int height, double viewportWidth, double viewportHeight, Span<byte> rgba)
    {
        ArgumentNullException.ThrowIfNull(svg);
        if (width <= 0 || height <= 0 || width > MaxSide || height > MaxSide)
        {
            return UiSvgStatus.InvalidSize;
        }
        fixed (byte* output = rgba)
        {
            byte* o = output;
            nuint capacity = (nuint)rgba.Length;
            return WithUtf8(svg, (text, length) =>
                _render(text, length, (uint)width, (uint)height, viewportWidth, viewportHeight, o, capacity));
        }
    }

    /// <summary>The picture drawn as <see cref="Render(string, int, int, double, double, Span{byte})"/> does, in a new
    /// array; null on any status but <see cref="UiSvgStatus.Ok"/>.</summary>
    /// <exception cref="ObjectDisposedException">This engine has been disposed.</exception>
    public byte[]? Render(string svg, int width, int height, double viewportWidth = 0, double viewportHeight = 0)
    {
        if (width <= 0 || height <= 0 || width > MaxSide || height > MaxSide)
        {
            return null;
        }
        byte[] rgba = GC.AllocateUninitializedArray<byte>(width * height * 4);
        return Render(svg, width, height, viewportWidth, viewportHeight, rgba) == UiSvgStatus.Ok ? rgba : null;
    }

    private delegate UiSvgStatus Utf8Call(byte* text, nuint length);

    // The text as UTF-8 (a lone surrogate becomes U+FFFD, so the core always gets well-formed text), the module kept
    // loaded for the call.
    private UiSvgStatus WithUtf8(string svg, Utf8Call call)
    {
        int bytes = Encoding.UTF8.GetMaxByteCount(svg.Length);
        byte[]? rented = bytes > 4096 ? ArrayPool<byte>.Shared.Rent(bytes) : null;
        Span<byte> buffer = rented ?? stackalloc byte[bytes];
        bool added = false;
        try
        {
            int length = Encoding.UTF8.GetBytes(svg, buffer);
            ObjectDisposedException.ThrowIf(_module.IsClosed, this);
            _module.DangerousAddRef(ref added);
            fixed (byte* text = buffer)
            {
                return call(text, (nuint)length);
            }
        }
        finally
        {
            if (added)
            {
                _module.DangerousRelease();
            }
            if (rented is not null)
            {
                ArrayPool<byte>.Shared.Return(rented);
            }
        }
    }

    /// <summary>Releases the module once no call holds it.</summary>
    public void Dispose() => _module.Dispose();

    private sealed class ModuleHandle() : SafeHandle(IntPtr.Zero, ownsHandle: true)
    {
        public override bool IsInvalid => handle == IntPtr.Zero;

        public void Load(string path) => SetHandle(NativeLibrary.Load(path));

        public IntPtr Export(string export, string path) =>
            NativeLibrary.TryGetExport(handle, export, out IntPtr address)
                ? address
                : throw new EntryPointNotFoundException($"Native library '{path}' is missing export '{export}'.");

        protected override bool ReleaseHandle()
        {
            NativeLibrary.Free(handle);
            return true;
        }
    }
}
