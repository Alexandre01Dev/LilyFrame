using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop;

/// <summary>
/// Experimental binding to LilyFrame's shared host (native/lilyframe-host, <c>include/lilyframe_host.h</c>, host ABI 2;
/// LILYFRAME_PLAN.md §2.3b, H4.1): a page opened from its bundle, laid out and drawn by the same Rust FrogLight runs,
/// its frame read back as the whole draw list (items, clips, matrices, filters). The host's engine calls (glyphs,
/// textures, clipboard) are not bound yet (H4.3): this view draws boxes, not text. Loads executable code: only supply an
/// explicit absolute path to a trusted native library. Not thread-safe: one thread at a time.
/// </summary>
public sealed unsafe partial class RustHostView : IDisposable
{
    /// <summary>The host ABI this binding speaks.</summary>
    public const uint ExpectedAbiVersion = 2;

    [StructLayout(LayoutKind.Sequential)]
    private struct HostTable
    {
        public IntPtr Context, Glyph, Texture, ClipboardSet, ClipboardGet, TextureIsColor;
    }

    private readonly IntPtr _module;
    private IntPtr _view;
    private HostTable _host;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, void> _destroy;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, HostTable*, float, float, float, float, float, uint*, uint*, LfhStatus> _frame;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, LfhDrawItem*> _items;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, LfhRect*> _clips;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, LfhFrameInfo*, LfhStatus> _info;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, LfhMatrix*> _matrices;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, LfhFilter*> _filters;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, LfhFilterOp*> _filterOps;
    private uint _itemCount, _clipCount;
    private LfhFrameInfo _frameInfo;

    /// <summary>Loads the trusted host library, checks its ABI and opens <paramref name="bundlePath"/>.</summary>
    /// <exception cref="NotSupportedException">The library speaks another host ABI.</exception>
    /// <exception cref="InvalidOperationException">The bundle could not be opened (its status in the message).</exception>
    public RustHostView(string trustedAbsoluteLibraryPath, string bundlePath)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(trustedAbsoluteLibraryPath);
        ArgumentException.ThrowIfNullOrWhiteSpace(bundlePath);
        if (!Path.IsPathFullyQualified(trustedAbsoluteLibraryPath))
        {
            throw new ArgumentException("Supply a trusted absolute native library path.", nameof(trustedAbsoluteLibraryPath));
        }
        _module = NativeLibrary.Load(trustedAbsoluteLibraryPath);
        try
        {
            AbiVersion = ((delegate* unmanaged[Cdecl]<uint>)Export("lfh_abi_version"))();
            if (AbiVersion != ExpectedAbiVersion)
            {
                throw new NotSupportedException(
                    $"Expected LilyFrame host ABI {ExpectedAbiVersion}, but '{trustedAbsoluteLibraryPath}' reported {AbiVersion}.");
            }
            var open = (delegate* unmanaged[Cdecl]<uint, byte*, IntPtr*, LfhStatus>)Export("lfh_view_open");
            _destroy = (delegate* unmanaged[Cdecl]<IntPtr, void>)Export("lfh_view_destroy");
            _frame = (delegate* unmanaged[Cdecl]<IntPtr, HostTable*, float, float, float, float, float, uint*, uint*, LfhStatus>)
                Export("lfh_view_frame");
            _items = (delegate* unmanaged[Cdecl]<IntPtr, LfhDrawItem*>)Export("lfh_view_items");
            _clips = (delegate* unmanaged[Cdecl]<IntPtr, LfhRect*>)Export("lfh_view_clips");
            _info = (delegate* unmanaged[Cdecl]<IntPtr, LfhFrameInfo*, LfhStatus>)Export("lfh_view_frame_info");
            _matrices = (delegate* unmanaged[Cdecl]<IntPtr, LfhMatrix*>)Export("lfh_view_matrices");
            _filters = (delegate* unmanaged[Cdecl]<IntPtr, LfhFilter*>)Export("lfh_view_filters");
            _filterOps = (delegate* unmanaged[Cdecl]<IntPtr, LfhFilterOp*>)Export("lfh_view_filter_ops");
            byte[] path = Encoding.UTF8.GetBytes(bundlePath + "\0");
            IntPtr view = IntPtr.Zero;
            LfhStatus status;
            fixed (byte* p = path)
            {
                status = open(ExpectedAbiVersion, p, &view);
            }
            if (status != LfhStatus.Ok)
            {
                throw new InvalidOperationException($"lfh_view_open returned {status} for '{bundlePath}'.");
            }
            _view = view;
        }
        catch
        {
            NativeLibrary.Free(_module);
            throw;
        }
    }

    /// <summary>The host ABI the library reported.</summary>
    public uint AbiVersion { get; }
}
