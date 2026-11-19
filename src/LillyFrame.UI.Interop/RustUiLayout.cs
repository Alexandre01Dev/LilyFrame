using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

/// <summary>
/// Opt-in binding to the LillyFrame Rust layout core. Owns the loaded module until disposed.
/// A native module is executable code; only load a trusted build, not a path supplied by untrusted users.
/// </summary>
public sealed class RustUiLayout : IDisposable
{
    private const uint EXPECTED_ABI_VERSION = 1;
    private readonly Lock _lifetime = new();
    private readonly NativeModule _library;
    private readonly LayoutBatch _layoutBatch;

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate uint GetAbiVersion();

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private unsafe delegate UiLayoutStatus LayoutBatch(UiNode* nodes, uint nodeCount, UiRect* rects,
        uint rectCapacity, uint* outCount);

    /// <summary>Opens a trusted library at an explicit absolute path and checks its ABI version once.</summary>
    public RustUiLayout(string trustedAbsoluteLibraryPath)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(trustedAbsoluteLibraryPath);
        if (!Path.IsPathFullyQualified(trustedAbsoluteLibraryPath))
        {
            throw new ArgumentException("Supply a trusted absolute native library path.",
                nameof(trustedAbsoluteLibraryPath));
        }
        if (!Environment.Is64BitProcess)
        {
            throw new PlatformNotSupportedException("The experimental LillyFrame UI ABI requires a 64-bit process.");
        }

        NativeModule library = new();
        try
        {
            library.Load(trustedAbsoluteLibraryPath);
            AbiVersion = library.GetDelegate<GetAbiVersion>("lf_ui_abi_version", trustedAbsoluteLibraryPath)();
            if (AbiVersion != EXPECTED_ABI_VERSION)
            {
                throw new NotSupportedException($"Expected experimental LillyFrame UI ABI {EXPECTED_ABI_VERSION}, " +
                    $"but '{trustedAbsoluteLibraryPath}' reported {AbiVersion}.");
            }
            _layoutBatch = library.GetDelegate<LayoutBatch>("lf_ui_layout_batch", trustedAbsoluteLibraryPath);
            _library = library;
        }
        catch
        {
            library.Dispose();
            throw;
        }
    }

    /// <summary>Experimental ABI version recorded during load (no native call).</summary>
    public uint AbiVersion { get; }

    /// <summary>
    /// Computes one batch directly into caller-provided storage. On success, <paramref name="rectCount"/> is
    /// the number written. On BufferTooSmall it is the required capacity. Other native errors return zero.
    /// A native error leaves all rects untouched; success leaves the unused tail untouched.
    /// </summary>
    /// <remarks>
    /// Buffers must be naturally aligned. Do not mutate input or access output/count during the call.
    /// Buffers are pinned only for the synchronous overlap check and native call; Rust retains no references.
    /// Calls and Dispose are serialized on this instance. Calls on distinct instances may share immutable
    /// input, but need separate writable storage. Callers remain responsible for synchronization.
    /// </remarks>
    /// <exception cref="ArgumentException">The input, output or result count overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This binding has been disposed.</exception>
    public UiLayoutStatus Layout(ReadOnlySpan<UiNode> nodes, Span<UiRect> rects, out uint rectCount)
    {
        lock (_lifetime)
        {
            ObjectDisposedException.ThrowIf(_library.IsClosed, this);
            uint count = 0;
            UiLayoutStatus status;
            // Raw pointers, not array marshaling: pin and check byte ranges before the one native call.
            unsafe
            {
                fixed (UiNode* input = nodes)
                fixed (UiRect* output = rects)
                fixed (uint* callerCount = &rectCount)
                {
                    nuint inputBytes = (nuint)nodes.Length * (nuint)sizeof(UiNode);
                    nuint outputBytes = (nuint)rects.Length * (nuint)sizeof(UiRect);
                    if (Overlaps((nuint)input, inputBytes, (nuint)output, outputBytes)
                        || Overlaps((nuint)input, inputBytes, (nuint)callerCount, sizeof(uint))
                        || Overlaps((nuint)output, outputBytes, (nuint)callerCount, sizeof(uint)))
                    {
                        throw new ArgumentException("Input, output and result count must not overlap in memory.");
                    }
                    status = _layoutBatch(input, (uint)nodes.Length, output, (uint)rects.Length, &count);
                }
            }
            GC.KeepAlive(_library); // The delegate itself does not keep the SafeHandle alive through the call.
            rectCount = count;
            return status;
        }
    }

    /// <summary>Waits for an in-progress call on this instance, then releases the module once.</summary>
    public void Dispose()
    {
        lock (_lifetime)
        {
            _library.Dispose();
        }
    }

    // A native-sized byte length avoids the int length limit of AsBytes for very large spans.
    // Compare distances instead of computing end addresses, so the end cannot wrap.
    private static bool Overlaps(nuint first, nuint firstBytes, nuint second, nuint secondBytes) =>
        firstBytes != 0 && secondBytes != 0
        && (first <= second ? second - first < firstBytes : first - second < secondBytes);

    private sealed class NativeModule() : SafeHandle(IntPtr.Zero, ownsHandle: true)
    {
        public override bool IsInvalid => handle == IntPtr.Zero;

        public void Load(string absolutePath) => SetHandle(NativeLibrary.Load(absolutePath));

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
            NativeLibrary.Free(handle);
            return true;
        }
    }
}
