using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

/// <summary>
/// Experimental opt-in reusable native scratch for full batch layouts, not a retained tree or invalidation.
/// Loads executable code: only supply an explicit absolute path to a trusted native library.
/// </summary>
public sealed class RustUiContext : IDisposable
{
    private const uint EXPECTED_ABI_VERSION = 1;
    private readonly Lock _lifetime = new();
    private readonly ContextHandle _owner;
    private readonly LayoutBatch _layoutBatch;

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate uint GetAbiVersion();

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate UiLayoutStatus CreateContext(uint reserve, out IntPtr context);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate void DestroyContext(IntPtr context);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private unsafe delegate UiLayoutStatus LayoutBatch(IntPtr context, UiNode* nodes, uint nodeCount, UiRect* rects,
        uint rectCapacity, uint* outCount);

    /// <summary>Loads the trusted module and optionally reserves scratch for up to 10,000 nodes.</summary>
    public RustUiContext(string trustedAbsoluteLibraryPath, uint reserve = 0)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(trustedAbsoluteLibraryPath);
        if (!Path.IsPathFullyQualified(trustedAbsoluteLibraryPath))
        {
            throw new ArgumentException("Supply a trusted absolute native library path.", nameof(trustedAbsoluteLibraryPath));
        }
        if (!Environment.Is64BitProcess)
        {
            throw new PlatformNotSupportedException("The experimental LillyFrame UI ABI requires a 64-bit process.");
        }
        if (reserve > 10_000)
        {
            throw new ArgumentOutOfRangeException(nameof(reserve));
        }

        ContextHandle owner = new();
        try
        {
            owner.Load(trustedAbsoluteLibraryPath);
            AbiVersion = owner.GetDelegate<GetAbiVersion>("lf_ui_abi_version", trustedAbsoluteLibraryPath)();
            if (AbiVersion != EXPECTED_ABI_VERSION)
            {
                throw new NotSupportedException($"Expected experimental LillyFrame UI ABI {EXPECTED_ABI_VERSION}, " +
                    $"but '{trustedAbsoluteLibraryPath}' reported {AbiVersion}.");
            }
            CreateContext create = owner.GetDelegate<CreateContext>("lf_ui_context_create", trustedAbsoluteLibraryPath);
            DestroyContext destroy = owner.GetDelegate<DestroyContext>("lf_ui_context_destroy", trustedAbsoluteLibraryPath);
            _layoutBatch = owner.GetDelegate<LayoutBatch>("lf_ui_context_layout_batch", trustedAbsoluteLibraryPath);
            // Install destructor before creating the context; the single SafeHandle owns both resources.
            owner.SetDestroy(destroy);
            UiLayoutStatus status = create(reserve, out IntPtr context);
            if (status != UiLayoutStatus.Ok)
            {
                throw new InvalidOperationException($"Native UI context creation failed: {status}.");
            }
            owner.SetContext(context);
            if (context == IntPtr.Zero)
            {
                throw new InvalidOperationException("Native UI context creation returned a null context.");
            }
            _owner = owner;
        }
        catch
        {
            owner.Dispose();
            throw;
        }
    }

    /// <summary>ABI version checked when the module was opened.</summary>
    public uint AbiVersion { get; }

    /// <summary>Computes a full batch into caller storage. Errors leave all rectangles untouched.</summary>
    /// <remarks>
    /// No pointers are retained. The caller must synchronize input, output and count; calls and Dispose on
    /// this context are serialized, while independent contexts may operate concurrently. Overlapping spans
    /// or a count slot overlapping either span throw before modification. Empty output is permitted.
    /// On BufferTooSmall the count is required capacity; other failures yield zero.
    /// </remarks>
    public UiLayoutStatus Layout(ReadOnlySpan<UiNode> nodes, Span<UiRect> rects, out uint rectCount)
    {
        lock (_lifetime)
        {
            ObjectDisposedException.ThrowIf(_owner.IsClosed, this);
            uint count = 0;
            UiLayoutStatus status;
            unsafe
            {
                fixed (UiNode* input = nodes)
                fixed (UiRect* output = rects)
                {
                    nuint inputBytes = (nuint)nodes.Length * (nuint)sizeof(UiNode);
                    nuint outputBytes = (nuint)rects.Length * (nuint)sizeof(UiRect);
                    fixed (uint* callerCount = &rectCount)
                    {
                        if (Overlaps((nuint)input, inputBytes, (nuint)output, outputBytes)
                            || Overlaps((nuint)input, inputBytes, (nuint)callerCount, sizeof(uint))
                            || Overlaps((nuint)output, outputBytes, (nuint)callerCount, sizeof(uint)))
                        {
                            throw new ArgumentException("Input, output and result count must not overlap in memory.");
                        }
                    }
                    // The caller's count may now move; the GC tracks its byref, and Rust receives only the
                    // stack local. Any aliased managed input/output remains pinned for the whole call.
                    status = _layoutBatch(_owner.Context, input, (uint)nodes.Length, output, (uint)rects.Length, &count);
                }
            }
            GC.KeepAlive(_owner);
            rectCount = count;
            return status;
        }
    }

    /// <summary>Waits for any active call, destroys the context, then releases the module once.</summary>
    public void Dispose()
    {
        lock (_lifetime)
        {
            _owner.Dispose();
        }
    }

    private static bool Overlaps(nuint first, nuint firstBytes, nuint second, nuint secondBytes) =>
        firstBytes != 0 && secondBytes != 0
        && (first <= second ? second - first < firstBytes : first - second < secondBytes);

    // A single finalizable owner enforces destroy-before-unload even when the wrapper is abandoned.
    private sealed class ContextHandle() : SafeHandle(IntPtr.Zero, ownsHandle: true)
    {
        private DestroyContext? _destroy;
        public IntPtr Context { get; private set; }
        public override bool IsInvalid => handle == IntPtr.Zero;

        public void Load(string absolutePath) => SetHandle(NativeLibrary.Load(absolutePath));
        public void SetDestroy(DestroyContext destroy) => _destroy = destroy;
        public void SetContext(IntPtr context) => Context = context;

        public T GetDelegate<T>(string export, string absolutePath) where T : Delegate
        {
            if (!NativeLibrary.TryGetExport(handle, export, out IntPtr address))
            {
                throw new EntryPointNotFoundException($"Native library '{absolutePath}' is missing export '{export}'.");
            }
            return Marshal.GetDelegateForFunctionPointer<T>(address);
        }

        protected override bool ReleaseHandle()
        {
            try
            {
                if (Context != IntPtr.Zero)
                {
                    _destroy!(Context); // Installed before creation; owned by this SafeHandle through destruction.
                    Context = IntPtr.Zero;
                }
            }
            finally
            {
                NativeLibrary.Free(handle);
            }
            return true;
        }
    }
}
