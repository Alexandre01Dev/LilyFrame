using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop;

/// <summary>
/// H4.4: the host's engine calls bound (<see cref="SetHost"/>), a frame in one call (<see cref="Render"/>) and a batch of
/// input in one (<see cref="Events"/>): a host's frame is two calls, none per element (H4.7's contract for games).
/// Nothing is allocated per frame.
/// </summary>
public sealed unsafe partial class RustHostView
{
    private delegate* unmanaged[Cdecl]<IntPtr, HostTable*, float, float, float, float, float, LfhFrame*, LfhStatus> _render;
    private delegate* unmanaged[Cdecl]<IntPtr, HostTable*, LfhEvent*, uint, byte*, LfhStatus> _events;
    private delegate* unmanaged[Cdecl]<IntPtr, LfhStatus> _forgetGlyphs;
    private delegate* unmanaged[Cdecl]<IntPtr, float> _scrollY;
    private delegate* unmanaged[Cdecl]<IntPtr, float, void> _setScrollY;
    private delegate* unmanaged[Cdecl]<IntPtr, uint, LfhStatus> _setVirtualClock;
    private delegate* unmanaged[Cdecl]<IntPtr, byte*, byte*, LfhStatus> _setSite;
    private delegate* unmanaged[Cdecl]<IntPtr, float*, LfhStatus> _pinch;
    private ILfhHost? _hostCalls;
    private GCHandle _self;

    private void BindRender()
    {
        _render = (delegate* unmanaged[Cdecl]<IntPtr, HostTable*, float, float, float, float, float, LfhFrame*, LfhStatus>)Export("lfh_view_render");
        _events = (delegate* unmanaged[Cdecl]<IntPtr, HostTable*, LfhEvent*, uint, byte*, LfhStatus>)Export("lfh_view_events");
        _forgetGlyphs = (delegate* unmanaged[Cdecl]<IntPtr, LfhStatus>)Export("lfh_view_forget_glyphs");
        _scrollY = (delegate* unmanaged[Cdecl]<IntPtr, float>)Export("lfh_view_scroll_y");
        _setScrollY = (delegate* unmanaged[Cdecl]<IntPtr, float, void>)Export("lfh_view_set_scroll_y");
        _setVirtualClock = (delegate* unmanaged[Cdecl]<IntPtr, uint, LfhStatus>)Export("lfh_view_set_virtual_clock");
        _setSite = (delegate* unmanaged[Cdecl]<IntPtr, byte*, byte*, LfhStatus>)Export("lfh_view_set_site");
        // H4.5, additive in ABI 3: a library built before it has no pinch (SupportsPinch false, never magnified).
        _pinch = NativeLibrary.TryGetExport(_module, "lfh_view_pinch", out IntPtr pinch)
            ? (delegate* unmanaged[Cdecl]<IntPtr, float*, LfhStatus>)pinch
            : null;
    }

    /// <summary>Whether the library takes a trackpad's pinch (<see cref="LfhEventKind.Pinch"/>, H4.5).</summary>
    public bool SupportsPinch => _pinch != null;

    /// <summary>
    /// How much a pinch magnifies the view: the scale (1 when it does not) and the corner of the part shown, in the
    /// window's units before magnification. The host draws the frame's list <c>Scale</c> times larger from its box's
    /// corner (the list already moved for it). (1, 0, 0) from a library without pinch.
    /// </summary>
    public (float Scale, float X, float Y) Pinch
    {
        get
        {
            if (_pinch == null)
            {
                return (1, 0, 0);
            }
            float* out3 = stackalloc float[3];
            return _pinch(Live, out3) == LfhStatus.Ok ? (out3[0], out3[1], out3[2]) : (1, 0, 0);
        }
    }

    /// <summary>The engine calls the library asks for (glyphs, textures, the clipboard, colour pages), from now on.</summary>
    public void SetHost(ILfhHost host)
    {
        ArgumentNullException.ThrowIfNull(host);
        _hostCalls = host;
        if (!_self.IsAllocated)
        {
            _self = GCHandle.Alloc(this);
        }
        _host.Context = GCHandle.ToIntPtr(_self);
        _host.Glyph = (IntPtr)(delegate* unmanaged[Cdecl]<IntPtr, byte*, int, uint, LfhGlyph*, int>)&GlyphCall;
        _host.Texture = (IntPtr)(delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, uint, byte*, uint>)&TextureCall;
        _host.ClipboardSet = (IntPtr)(delegate* unmanaged[Cdecl]<IntPtr, byte*, void>)&ClipboardSetCall;
        _host.ClipboardGet = (IntPtr)(delegate* unmanaged[Cdecl]<IntPtr, byte*, uint, uint>)&ClipboardGetCall;
        _host.TextureIsColor = (IntPtr)(delegate* unmanaged[Cdecl]<IntPtr, uint, int>)&TextureIsColorCall;
        _host.GlyphVariant = (IntPtr)(delegate* unmanaged[Cdecl]<IntPtr, byte*, float, uint, uint, LfhGlyphVariant*, int>)&GlyphVariantCall;
        _host.Flags = host.Flags;
    }

    /// <summary>
    /// Lays the page out in the box and draws a frame, in one call: then <see cref="LastFrame"/> and the spans below hold
    /// it until the next one. Returns the call's status (the frame's own is <see cref="LfhFrame.Status"/>).
    /// </summary>
    public LfhStatus Render(float x, float y, float width, float height, float scale)
    {
        IntPtr view = Live;
        LfhFrame frame = default;
        frame.Size = (uint)sizeof(LfhFrame);
        LfhStatus status;
        fixed (HostTable* host = &_host)
        {
            status = _render(view, host, x, y, width, height, scale, &frame);
        }
        if (status == LfhStatus.Ok)
        {
            _lastFrame = frame;
            _rendered = true;
            (_itemCount, _clipCount) = (frame.ItemCount, frame.ClipCount);
            _frameInfo = new LfhFrameInfo(frame.Flags, frame.MatrixCount, frame.FilterCount, frame.FilterOpCount);
        }
        return status;
    }

    /// <summary>The last frame <see cref="Render"/> drew.</summary>
    public ref readonly LfhFrame LastFrame => ref _lastFrame;

    /// <summary>
    /// Gives the page a batch of input in one call, in order (at most 4096); <paramref name="taken"/> (empty, or as long
    /// as <paramref name="events"/>) set to 1 for each key the page's scripts took. A batch holding an event that is not
    /// one is refused whole.
    /// </summary>
    public LfhStatus Events(ReadOnlySpan<LfhEvent> events, Span<byte> taken = default)
    {
        if (!taken.IsEmpty && taken.Length < events.Length)
        {
            throw new ArgumentException("One flag an event.", nameof(taken));
        }
        IntPtr view = Live;
        fixed (HostTable* host = &_host)
        fixed (LfhEvent* e = events)
        fixed (byte* t = taken)
        {
            return _events(view, host, e, (uint)events.Length, taken.IsEmpty ? null : t);
        }
    }

    /// <summary>How far the page is scrolled down (CSS pixels); set, within its height at the next frame.</summary>
    public float ScrollY
    {
        get => _scrollY(Live);
        set => _setScrollY(Live, float.IsFinite(value) ? Math.Max(0, value) : 0);
    }

    /// <summary>
    /// Counts the page's transitions and animations a 60th of a second a frame, whatever the machine's speed (a
    /// capture's, a test's), instead of the real time.
    /// </summary>
    public LfhStatus SetVirtualClock(bool on) => _setVirtualClock(Live, on ? 1u : 0u);

    /// <summary>
    /// The site a bundle's view belongs to, named by its host (never inferred from the bundle): where its iframes find
    /// their pages. <paramref name="folder"/> an absolute local folder that exists, <paramref name="page"/> a relative
    /// path in it; <see cref="LfhStatus.InvalidArgument"/> otherwise.
    /// </summary>
    public LfhStatus SetSite(string folder, string page)
    {
        byte[] f = Encoding.UTF8.GetBytes(folder + "\0"), p = Encoding.UTF8.GetBytes(page + "\0");
        fixed (byte* fp = f)
        fixed (byte* pp = p)
        {
            return _setSite(Live, fp, pp);
        }
    }

    /// <summary>The glyphs the library keeps of the host's forgotten (the host's atlas changed); asked again as drawn.</summary>
    public LfhStatus ForgetGlyphs() => _forgetGlyphs(Live);

    private static RustHostView? Of(IntPtr context) =>
        context == IntPtr.Zero ? null : GCHandle.FromIntPtr(context).Target as RustHostView;

    private static string Utf8(byte* text) => text == null ? "" : Marshal.PtrToStringUTF8((IntPtr)text) ?? "";

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int GlyphCall(IntPtr context, byte* fontFile, int size, uint codepoint, LfhGlyph* output)
    {
        try
        {
            if (Of(context)?._hostCalls is not { } host || output == null || !host.Glyph(Utf8(fontFile), size, codepoint, out LfhGlyph glyph))
            {
                return 0;
            }
            *output = glyph;
            return 1;
        }
        catch
        {
            return 0; // nothing thrown across the native frames
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int GlyphVariantCall(IntPtr context, byte* fontFile, float size, uint codepoint, uint variant, LfhGlyphVariant* output)
    {
        try
        {
            if (Of(context)?._hostCalls is not { } host || output == null || !float.IsFinite(size) || size <= 0
                || !host.GlyphVariant(Utf8(fontFile), size, codepoint, (int)(variant & 3), (variant & 4) != 0, out LfhGlyph glyph, out LfhGlyphFlags flags))
            {
                return 0;
            }
            *output = new LfhGlyphVariant { Glyph = glyph, Flags = flags };
            return 1;
        }
        catch
        {
            return 0; // nothing thrown across the native frames
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static uint TextureCall(IntPtr context, byte* key, uint width, uint height, byte* rgba)
    {
        try
        {
            if (Of(context)?._hostCalls is not { } host || rgba == null || width == 0 || height == 0 || width > 16384 || height > 16384)
            {
                return 0;
            }
            return host.Texture(Utf8(key), (int)width, (int)height, new ReadOnlySpan<byte>(rgba, checked((int)(width * height * 4))));
        }
        catch
        {
            return 0;
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void ClipboardSetCall(IntPtr context, byte* text)
    {
        try
        {
            Of(context)?._hostCalls?.ClipboardSet(Utf8(text));
        }
        catch
        {
            // nothing thrown across the native frames
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static uint ClipboardGetCall(IntPtr context, byte* buffer, uint capacity)
    {
        try
        {
            string text = Of(context)?._hostCalls?.ClipboardGet() ?? "";
            int length = Encoding.UTF8.GetByteCount(text);
            if (buffer != null && (uint)length < capacity)
            {
                Encoding.UTF8.GetBytes(text, new Span<byte>(buffer, length));
                buffer[length] = 0;
            }
            return (uint)length;
        }
        catch
        {
            return 0;
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int TextureIsColorCall(IntPtr context, uint texture)
    {
        try
        {
            return Of(context)?._hostCalls?.TextureIsColor(texture) == true ? 1 : 0;
        }
        catch
        {
            return 0;
        }
    }
}
