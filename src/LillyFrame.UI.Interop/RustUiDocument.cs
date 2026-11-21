using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

/// <summary>
/// Experimental binding to a retained Rust UI document: one native call per batch of mutations, writing inserted
/// identities and display-list edits into caller-provided, reusable buffers. Nodes carry flexbox styles
/// (<see cref="UiStyle"/>) laid out by the library's port of LillyFrame.Layout (document ABI 2). Loads executable
/// code: only supply an explicit absolute path to a trusted native library.
/// </summary>
/// <remarks>
/// Both the module's base ABI and its document ABI are checked when it is opened, and the document ABI version is
/// passed again to native creation, which refuses a mismatch. Buffers are pinned only for the duration of one call
/// and no pointer is retained by either side. Calls and <see cref="Dispose"/> are serialized on this instance;
/// separate instances may run concurrently. Steady-state calls allocate no managed memory.
/// </remarks>
public sealed unsafe class RustUiDocument : IDisposable
{
    private const uint EXPECTED_ABI_VERSION = 1;
    private const uint EXPECTED_DOCUMENT_ABI_VERSION = 2;
    private const uint MAX_RESERVE = 10_000;

    private readonly Lock _lifetime = new();
    private readonly DocumentHandle _owner;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, ulong, UiOperation*, uint, UiNodeId*, uint, UiSceneCommand*,
        uint, UiBatchResult*, UiDocumentStatus> _apply;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiSceneItem*, uint, UiSceneInfo*, UiDocumentStatus>
        _readScene;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiPointerInput*, uint, UiPointerEvent*, uint,
        UiPointerResult*, UiDocumentStatus> _pointerEvents;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiPoint*, uint, UiNodeId*, uint, UiPointerResult*,
        UiDocumentStatus> _hitTest;

    /// <summary>Loads the trusted module, checks both ABI versions, and creates an empty document.</summary>
    /// <param name="trustedAbsoluteLibraryPath">Absolute path of a trusted build of the Rust UI library.</param>
    /// <param name="reserve">Nodes of native storage to reserve up front (0 to 10,000).</param>
    public RustUiDocument(string trustedAbsoluteLibraryPath, uint reserve = 0)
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
        ArgumentOutOfRangeException.ThrowIfGreaterThan(reserve, MAX_RESERVE);

        DocumentHandle owner = new();
        try
        {
            owner.Load(trustedAbsoluteLibraryPath);
            string path = trustedAbsoluteLibraryPath;
            AbiVersion = ((delegate* unmanaged[Cdecl]<uint>)owner.Export("lf_ui_abi_version", path))();
            if (AbiVersion != EXPECTED_ABI_VERSION)
            {
                throw new NotSupportedException($"Expected experimental LillyFrame UI ABI {EXPECTED_ABI_VERSION}, " +
                    $"but '{path}' reported {AbiVersion}.");
            }
            DocumentAbiVersion =
                ((delegate* unmanaged[Cdecl]<uint>)owner.Export("lf_ui_document_abi_version", path))();
            if (DocumentAbiVersion != EXPECTED_DOCUMENT_ABI_VERSION)
            {
                throw new NotSupportedException("Expected experimental LillyFrame UI document ABI " +
                    $"{EXPECTED_DOCUMENT_ABI_VERSION}, but '{path}' reported {DocumentAbiVersion}.");
            }
            var create = (delegate* unmanaged[Cdecl]<uint, uint, IntPtr*, UiDocumentStatus>)
                owner.Export("lf_ui_document_create", path);
            IntPtr destroy = owner.Export("lf_ui_document_destroy", path);
            _apply = (delegate* unmanaged[Cdecl]<IntPtr, ulong, UiOperation*, uint, UiNodeId*, uint, UiSceneCommand*,
                uint, UiBatchResult*, UiDocumentStatus>)owner.Export("lf_ui_document_apply", path);
            _readScene = (delegate* unmanaged[Cdecl]<IntPtr, UiSceneItem*, uint, UiSceneInfo*, UiDocumentStatus>)
                owner.Export("lf_ui_document_read_scene", path);
            _pointerEvents = (delegate* unmanaged[Cdecl]<IntPtr, UiPointerInput*, uint, UiPointerEvent*, uint,
                UiPointerResult*, UiDocumentStatus>)owner.Export("lf_ui_document_pointer_events", path);
            _hitTest = (delegate* unmanaged[Cdecl]<IntPtr, UiPoint*, uint, UiNodeId*, uint, UiPointerResult*,
                UiDocumentStatus>)owner.Export("lf_ui_document_hit_test", path);
            // Install the destructor before creating the document; the single SafeHandle owns both resources.
            owner.SetDestroy(destroy);
            IntPtr document = IntPtr.Zero;
            UiDocumentStatus status = create(EXPECTED_DOCUMENT_ABI_VERSION, reserve, &document);
            if (status != UiDocumentStatus.Ok)
            {
                throw new InvalidOperationException($"Native UI document creation failed: {status}.");
            }
            owner.SetDocument(document);
            if (document == IntPtr.Zero)
            {
                throw new InvalidOperationException("Native UI document creation returned a null document.");
            }
            _owner = owner;
        }
        catch
        {
            owner.Dispose();
            throw;
        }
    }

    /// <summary>Base ABI version checked when the module was opened.</summary>
    public uint AbiVersion { get; }

    /// <summary>Document ABI version checked when the module was opened.</summary>
    public uint DocumentAbiVersion { get; }

    /// <summary>
    /// Applies one batch as a transaction against <paramref name="expectedRevision"/>. On
    /// <see cref="UiDocumentStatus.Ok"/> the first <see cref="UiBatchResult.InsertedCount"/> identities and
    /// <see cref="UiBatchResult.CommandCount"/> commands are written; on any other status nothing is committed and
    /// neither buffer is written.
    /// </summary>
    /// <exception cref="ArgumentException">Two of the spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus Apply(ulong expectedRevision, ReadOnlySpan<UiOperation> operations,
        Span<UiNodeId> insertedIds, Span<UiSceneCommand> commands, out UiBatchResult result)
    {
        lock (_lifetime)
        {
            ObjectDisposedException.ThrowIf(_owner.IsClosed, this);
            UiBatchResult local = default;
            UiDocumentStatus status;
            fixed (UiOperation* input = operations)
            fixed (UiNodeId* ids = insertedIds)
            fixed (UiSceneCommand* edits = commands)
            {
                nuint inputBytes = (nuint)operations.Length * (nuint)sizeof(UiOperation);
                nuint idBytes = (nuint)insertedIds.Length * (nuint)sizeof(UiNodeId);
                nuint editBytes = (nuint)commands.Length * (nuint)sizeof(UiSceneCommand);
                if (Overlaps((nuint)input, inputBytes, (nuint)ids, idBytes)
                    || Overlaps((nuint)input, inputBytes, (nuint)edits, editBytes)
                    || Overlaps((nuint)ids, idBytes, (nuint)edits, editBytes))
                {
                    throw new ArgumentException("Operations, inserted identities and commands must not overlap.");
                }
                // The result goes through a stack local, so it cannot alias any pinned span.
                status = _apply(_owner.Document, expectedRevision, input, (uint)operations.Length, ids,
                    (uint)insertedIds.Length, edits, (uint)commands.Length, &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>
    /// Copies the committed painter-ordered scene (for a first frame or a resynchronization). On
    /// <see cref="UiDocumentStatus.BufferTooSmall"/> no item is written and <see cref="UiSceneInfo.ItemCount"/>
    /// is the required capacity.
    /// </summary>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus ReadScene(Span<UiSceneItem> items, out UiSceneInfo info)
    {
        lock (_lifetime)
        {
            ObjectDisposedException.ThrowIf(_owner.IsClosed, this);
            UiSceneInfo local = default;
            UiDocumentStatus status;
            fixed (UiSceneItem* output = items)
            {
                status = _readScene(_owner.Document, output, (uint)items.Length, &local);
            }
            GC.KeepAlive(_owner);
            info = local;
            return status;
        }
    }

    /// <summary>
    /// Applies pointer inputs in order against the committed scene and writes the resulting enter, leave, down,
    /// up and move events. On any status other than <see cref="UiDocumentStatus.Ok"/> no pointer state changes
    /// and no event is written; on <see cref="UiDocumentStatus.BufferTooSmall"/> the count is the required size.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus DispatchPointer(ReadOnlySpan<UiPointerInput> inputs, Span<UiPointerEvent> events,
        out UiPointerResult result)
    {
        lock (_lifetime)
        {
            ObjectDisposedException.ThrowIf(_owner.IsClosed, this);
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiPointerInput* input = inputs)
            fixed (UiPointerEvent* output = events)
            {
                if (Overlaps((nuint)input, (nuint)inputs.Length * (nuint)sizeof(UiPointerInput), (nuint)output,
                    (nuint)events.Length * (nuint)sizeof(UiPointerEvent)))
                {
                    throw new ArgumentException("Pointer inputs and events must not overlap.");
                }
                status = _pointerEvents(_owner.Document, input, (uint)inputs.Length, output, (uint)events.Length,
                    &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>
    /// Hit-tests each point against the committed scene: one identity per point, <see cref="UiNodeId.None"/>
    /// where no node contains it. <paramref name="hits"/> must hold at least as many entries as points.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus HitTest(ReadOnlySpan<UiPoint> points, Span<UiNodeId> hits, out UiPointerResult result)
    {
        lock (_lifetime)
        {
            ObjectDisposedException.ThrowIf(_owner.IsClosed, this);
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiPoint* input = points)
            fixed (UiNodeId* output = hits)
            {
                if (Overlaps((nuint)input, (nuint)points.Length * (nuint)sizeof(UiPoint), (nuint)output,
                    (nuint)hits.Length * (nuint)sizeof(UiNodeId)))
                {
                    throw new ArgumentException("Points and hits must not overlap.");
                }
                status = _hitTest(_owner.Document, input, (uint)points.Length, output, (uint)hits.Length, &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>Waits for any active call, destroys the document, then releases the module once.</summary>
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
    private sealed class DocumentHandle() : SafeHandle(IntPtr.Zero, ownsHandle: true)
    {
        private IntPtr _destroy;
        public IntPtr Document { get; private set; }
        public override bool IsInvalid => handle == IntPtr.Zero;

        public void Load(string absolutePath) => SetHandle(NativeLibrary.Load(absolutePath));
        public void SetDestroy(IntPtr destroy) => _destroy = destroy;
        public void SetDocument(IntPtr document) => Document = document;

        public IntPtr Export(string export, string absolutePath)
        {
            if (!NativeLibrary.TryGetExport(handle, export, out IntPtr address))
            {
                throw new EntryPointNotFoundException($"Native library '{absolutePath}' is missing export '{export}'.");
            }
            return address;
        }

        protected override bool ReleaseHandle()
        {
            try
            {
                if (Document != IntPtr.Zero)
                {
                    // Installed before creation; owned by this SafeHandle through destruction.
                    ((delegate* unmanaged[Cdecl]<IntPtr, void>)_destroy)(Document);
                    Document = IntPtr.Zero;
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
