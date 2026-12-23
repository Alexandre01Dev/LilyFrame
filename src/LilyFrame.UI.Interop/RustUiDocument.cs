using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>
/// Experimental binding to a retained Rust UI document: one native call per batch of mutations, writing inserted
/// identities and display-list edits into caller-provided, reusable buffers. Nodes carry flexbox styles
/// (<see cref="UiStyle"/>) laid out by the library's port of LilyFrame.Layout; measured leaves (images, host text) are
/// sized by an <see cref="IUiMeasurer"/>, and text leaves are set by the library in the document's fonts. The document's
/// display list (<see cref="ReadPaint"/>, <see cref="UiDisplayList"/>) is what a renderer draws (document ABI 4).
/// Loads executable code: only supply an explicit absolute path to a trusted native library.
/// </summary>
/// <remarks>
/// Both the module's base ABI and its document ABI are checked when it is opened, and the document ABI version is
/// passed again to native creation, which refuses a mismatch. Buffers are pinned only for the duration of one call
/// and no pointer is retained by either side. Calls and <see cref="Dispose"/> are serialized on this instance;
/// separate instances may run concurrently. Steady-state calls allocate no managed memory (a measurer's own
/// allocations aside). While a measurer runs, every member of this instance throws <see cref="InvalidOperationException"/>.
/// </remarks>
public sealed unsafe class RustUiDocument : IDisposable
{
    private const uint EXPECTED_ABI_VERSION = 1;
    internal const uint EXPECTED_DOCUMENT_ABI_VERSION = 52;
    private const uint MAX_RESERVE = 1 << 20;

    // The measurer of the Apply running on this thread, for the trampoline (saved and restored, so a measurer may
    // apply another document).
    [ThreadStatic]
    private static MeasureScope? t_scope;

    private readonly Lock _lifetime = new();
    private readonly DocumentHandle _owner;
    private readonly MeasureScope _scope = new();
    private bool _measuring;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, ulong, UiOperation*, uint, byte*, uint, UiNodeId*, uint,
        UiSceneCommand*, uint, delegate* unmanaged[Cdecl]<IntPtr, UiMeasureRequest*, uint, UiSize*, uint>, IntPtr,
        UiBatchResult*, UiDocumentStatus> _apply;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, IntPtr, uint*, UiDocumentStatus> _addFont;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, uint, UiDocumentStatus> _removeFont;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, uint, IntPtr, UiDocumentStatus> _replaceFont;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiPaintCommand*, uint, UiPaintGlyph*, uint, UiPaintInfo*,
        UiDocumentStatus> _readPaint;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiSceneItem*, uint, UiSceneInfo*, UiDocumentStatus>
        _readScene;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiPointerInput*, uint, UiPointerEvent*, uint, UiNodeId*,
        uint, UiPointerResult*, UiDocumentStatus> _pointerEvents;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint, UiNodeStates*, uint, UiPointerResult*,
        UiDocumentStatus> _nodeStates;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiKeyInput*, uint, UiKeyEvent*, uint, UiNodeId*, uint,
        UiPointerResult*, UiDocumentStatus> _keyEvents;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint*, UiDocumentStatus> _focused;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiAccessNode*, uint, byte*, uint, UiAccessInfo*,
        UiDocumentStatus> _readAccessibility;
    // Paths for the overload that does not return them, grown when a batch outgrows it.
    private UiNodeId[] _scratchPaths = new UiNodeId[256];
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiPoint*, uint, UiNodeId*, uint, UiPointerResult*,
        UiDocumentStatus> _hitTest;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiPoint*, uint, UiCursorHit*, uint, UiPointerResult*,
        UiDocumentStatus> _cursorAt;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiScroll*, uint, UiScroll*, uint, UiPointerResult*,
        UiDocumentStatus> _setScroll;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint, UiScroll*, uint, UiPointerResult*,
        UiDocumentStatus> _scrollStates;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiNodeId, byte*, uint, UiDocumentStatus> _setAnchors;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint, UiBox*, uint, UiPointerResult*,
        UiDocumentStatus> _readBoxes;
    private readonly delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint, UiStyle*, uint, UiPointerResult*,
        UiDocumentStatus> _readStyles;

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
            throw new PlatformNotSupportedException("The experimental LilyFrame UI ABI requires a 64-bit process.");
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
                throw new NotSupportedException($"Expected experimental LilyFrame UI ABI {EXPECTED_ABI_VERSION}, " +
                    $"but '{path}' reported {AbiVersion}.");
            }
            DocumentAbiVersion =
                ((delegate* unmanaged[Cdecl]<uint>)owner.Export("lf_ui_document_abi_version", path))();
            if (DocumentAbiVersion != EXPECTED_DOCUMENT_ABI_VERSION)
            {
                throw new NotSupportedException("Expected experimental LilyFrame UI document ABI " +
                    $"{EXPECTED_DOCUMENT_ABI_VERSION}, but '{path}' reported {DocumentAbiVersion}.");
            }
            var create = (delegate* unmanaged[Cdecl]<uint, uint, IntPtr*, UiDocumentStatus>)
                owner.Export("lf_ui_document_create", path);
            IntPtr destroy = owner.Export("lf_ui_document_destroy", path);
            _apply = (delegate* unmanaged[Cdecl]<IntPtr, ulong, UiOperation*, uint, byte*, uint, UiNodeId*, uint,
                UiSceneCommand*, uint, delegate* unmanaged[Cdecl]<IntPtr, UiMeasureRequest*, uint, UiSize*, uint>,
                IntPtr, UiBatchResult*, UiDocumentStatus>)owner.Export("lf_ui_document_apply", path);
            _addFont = (delegate* unmanaged[Cdecl]<IntPtr, IntPtr, uint*, UiDocumentStatus>)
                owner.Export("lf_ui_document_add_font", path);
            _removeFont = (delegate* unmanaged[Cdecl]<IntPtr, uint, UiDocumentStatus>)
                owner.Export("lf_ui_document_remove_font", path);
            _replaceFont = (delegate* unmanaged[Cdecl]<IntPtr, uint, IntPtr, UiDocumentStatus>)
                owner.Export("lf_ui_document_replace_font", path);
            _readPaint = (delegate* unmanaged[Cdecl]<IntPtr, UiPaintCommand*, uint, UiPaintGlyph*, uint, UiPaintInfo*,
                UiDocumentStatus>)owner.Export("lf_ui_document_read_paint", path);
            _readScene = (delegate* unmanaged[Cdecl]<IntPtr, UiSceneItem*, uint, UiSceneInfo*, UiDocumentStatus>)
                owner.Export("lf_ui_document_read_scene", path);
            _pointerEvents = (delegate* unmanaged[Cdecl]<IntPtr, UiPointerInput*, uint, UiPointerEvent*, uint,
                UiNodeId*, uint, UiPointerResult*, UiDocumentStatus>)owner.Export("lf_ui_document_pointer_events",
                path);
            _nodeStates = (delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint, UiNodeStates*, uint, UiPointerResult*,
                UiDocumentStatus>)owner.Export("lf_ui_document_node_states", path);
            _keyEvents = (delegate* unmanaged[Cdecl]<IntPtr, UiKeyInput*, uint, UiKeyEvent*, uint, UiNodeId*, uint,
                UiPointerResult*, UiDocumentStatus>)owner.Export("lf_ui_document_key_events", path);
            _focused = (delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint*, UiDocumentStatus>)
                owner.Export("lf_ui_document_focused", path);
            _readAccessibility = (delegate* unmanaged[Cdecl]<IntPtr, UiAccessNode*, uint, byte*, uint, UiAccessInfo*,
                UiDocumentStatus>)owner.Export("lf_ui_document_read_accessibility", path);
            _hitTest = (delegate* unmanaged[Cdecl]<IntPtr, UiPoint*, uint, UiNodeId*, uint, UiPointerResult*,
                UiDocumentStatus>)owner.Export("lf_ui_document_hit_test", path);
            _cursorAt = (delegate* unmanaged[Cdecl]<IntPtr, UiPoint*, uint, UiCursorHit*, uint, UiPointerResult*,
                UiDocumentStatus>)owner.Export("lf_ui_document_cursor_at", path);
            _setScroll = (delegate* unmanaged[Cdecl]<IntPtr, UiScroll*, uint, UiScroll*, uint, UiPointerResult*,
                UiDocumentStatus>)owner.Export("lf_ui_document_set_scroll", path);
            _scrollStates = (delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint, UiScroll*, uint, UiPointerResult*,
                UiDocumentStatus>)owner.Export("lf_ui_document_scroll_states", path);
            _setAnchors = (delegate* unmanaged[Cdecl]<IntPtr, UiNodeId, byte*, uint, UiDocumentStatus>)
                owner.Export("lf_ui_document_set_anchors", path);
            _readBoxes = (delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint, UiBox*, uint, UiPointerResult*,
                UiDocumentStatus>)owner.Export("lf_ui_document_read_boxes", path);
            _readStyles = (delegate* unmanaged[Cdecl]<IntPtr, UiNodeId*, uint, UiStyle*, uint, UiPointerResult*,
                UiDocumentStatus>)owner.Export("lf_ui_document_read_styles", path);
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
    /// Applies one batch as a transaction against <paramref name="expectedRevision"/>, with no measurer: a batch that
    /// has to measure a leaf returns <see cref="UiDocumentStatus.MeasurementFailed"/>. On
    /// <see cref="UiDocumentStatus.Ok"/> the first <see cref="UiBatchResult.InsertedCount"/> identities and
    /// <see cref="UiBatchResult.CommandCount"/> commands are written; on any other status nothing is committed and
    /// neither buffer is written.
    /// </summary>
    /// <exception cref="ArgumentException">Two of the spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    /// <exception cref="InvalidOperationException">Called from this document's own measurer.</exception>
    public UiDocumentStatus Apply(ulong expectedRevision, ReadOnlySpan<UiOperation> operations,
        Span<UiNodeId> insertedIds, Span<UiSceneCommand> commands, out UiBatchResult result) =>
        Apply(expectedRevision, operations, insertedIds, commands, null, out result);

    /// <summary>
    /// Applies one batch as a transaction, with <paramref name="measurer"/> sizing the measured leaves it lays out.
    /// The measurer is called during this call only, for requests the document has not answered before for that
    /// content. If it throws, nothing is committed, and the exception is rethrown here.
    /// </summary>
    /// <exception cref="ArgumentException">Two of the spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    /// <exception cref="InvalidOperationException">Called from this document's own measurer.</exception>
    public UiDocumentStatus Apply(ulong expectedRevision, ReadOnlySpan<UiOperation> operations,
        Span<UiNodeId> insertedIds, Span<UiSceneCommand> commands, IUiMeasurer? measurer, out UiBatchResult result) =>
        Apply(expectedRevision, operations, default, insertedIds, commands, measurer, out result);

    /// <summary>
    /// Applies one batch as a transaction whose text leaves take their strings from <paramref name="text"/>, the
    /// batch's UTF-8 (see <see cref="UiBatchText"/>), with <paramref name="measurer"/> sizing the measured leaves it
    /// lays out (text leaves are measured by the library). The measurer is called during this call only; if it
    /// throws, nothing is committed, and the exception is rethrown here.
    /// </summary>
    /// <exception cref="ArgumentException">Two of the spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    /// <exception cref="InvalidOperationException">Called from this document's own measurer.</exception>
    public UiDocumentStatus Apply(ulong expectedRevision, ReadOnlySpan<UiOperation> operations,
        ReadOnlySpan<byte> text, Span<UiNodeId> insertedIds, Span<UiSceneCommand> commands, IUiMeasurer? measurer,
        out UiBatchResult result)
    {
        lock (_lifetime)
        {
            Enter();
            UiBatchResult local = default;
            UiDocumentStatus status;
            fixed (UiOperation* input = operations)
            fixed (byte* utf8 = text)
            fixed (UiNodeId* ids = insertedIds)
            fixed (UiSceneCommand* edits = commands)
            {
                nuint inputBytes = (nuint)operations.Length * (nuint)sizeof(UiOperation);
                nuint textBytes = (nuint)text.Length;
                nuint idBytes = (nuint)insertedIds.Length * (nuint)sizeof(UiNodeId);
                nuint editBytes = (nuint)commands.Length * (nuint)sizeof(UiSceneCommand);
                if (Overlaps((nuint)input, inputBytes, (nuint)ids, idBytes)
                    || Overlaps((nuint)input, inputBytes, (nuint)edits, editBytes)
                    || Overlaps((nuint)ids, idBytes, (nuint)edits, editBytes)
                    || Overlaps((nuint)utf8, textBytes, (nuint)ids, idBytes)
                    || Overlaps((nuint)utf8, textBytes, (nuint)edits, editBytes))
                {
                    throw new ArgumentException(
                        "Operations, text, inserted identities and commands must not overlap the outputs.");
                }
                delegate* unmanaged[Cdecl]<IntPtr, UiMeasureRequest*, uint, UiSize*, uint> callback =
                    measurer is null ? null : &MeasureTrampoline;
                MeasureScope? outer = t_scope;
                _scope.Measurer = measurer;
                t_scope = _scope;
                _measuring = true;
                try
                {
                    // The result goes through a stack local, so it cannot alias any pinned span.
                    status = _apply(_owner.Document, expectedRevision, input, (uint)operations.Length, utf8,
                        (uint)text.Length, ids, (uint)insertedIds.Length, edits, (uint)commands.Length, callback,
                        IntPtr.Zero, &local);
                }
                finally
                {
                    _measuring = false;
                    t_scope = outer;
                    _scope.Measurer = null;
                }
            }
            GC.KeepAlive(_owner);
            result = local;
            if (_scope.Failure is { } failure)
            {
                _scope.Failure = null;
                failure.Throw();
            }
            return status;
        }
    }

    // Called by Rust during Apply, on the same thread. Exceptions cannot cross into native code: the first one is kept
    // and Rust is told the request was not answered, which rolls the batch back; Apply then rethrows it.
    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static uint MeasureTrampoline(IntPtr context, UiMeasureRequest* requests, uint count, UiSize* sizes)
    {
        MeasureScope? scope = t_scope;
        if (scope?.Measurer is not { } measurer)
        {
            return 0;
        }
        try
        {
            for (uint index = 0; index < count; index++)
            {
                sizes[index] = measurer.Measure(in requests[index]);
            }
            return count;
        }
        catch (Exception exception)
        {
            scope.Failure ??= ExceptionDispatchInfo.Capture(exception);
            return 0;
        }
    }

    /// <summary>Inside the lock: refuse a disposed document, and any call from this document's own measurer.</summary>
    private void Enter()
    {
        ObjectDisposedException.ThrowIf(_owner.IsClosed, this);
        if (_measuring)
        {
            throw new InvalidOperationException("A RustUiDocument cannot be used from its own measurer.");
        }
    }

    private sealed class MeasureScope
    {
        public IUiMeasurer? Measurer;
        public ExceptionDispatchInfo? Failure;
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
            Enter();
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
    /// Applies pointer inputs in order against the committed scene and writes the resulting events, without their
    /// propagation paths (the binding keeps them in a scratch buffer it grows as needed). Use the overload with
    /// <c>paths</c> to bubble events.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus DispatchPointer(ReadOnlySpan<UiPointerInput> inputs, Span<UiPointerEvent> events,
        out UiPointerResult result)
    {
        lock (_lifetime)
        {
            while (true)
            {
                UiDocumentStatus status = DispatchPointer(inputs, events, _scratchPaths, out result);
                if (status != UiDocumentStatus.BufferTooSmall || result.Count > events.Length
                    || result.PathCount <= _scratchPaths.Length)
                {
                    return status;
                }
                _scratchPaths = new UiNodeId[Math.Max(result.PathCount, (uint)_scratchPaths.Length * 2)];
            }
        }
    }

    /// <summary>
    /// Applies pointer inputs in order against the committed scene and writes the resulting events (enter, leave,
    /// press, down, move, up, click, release) and, into <paramref name="paths"/>, the propagation paths of the
    /// bubbling ones (<see cref="UiPointerEvent.Path"/>). On any status other than <see cref="UiDocumentStatus.Ok"/>
    /// no pointer state changes and nothing is written; on <see cref="UiDocumentStatus.BufferTooSmall"/>
    /// <see cref="UiPointerResult.Count"/> and <see cref="UiPointerResult.PathCount"/> are the required sizes.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus DispatchPointer(ReadOnlySpan<UiPointerInput> inputs, Span<UiPointerEvent> events,
        Span<UiNodeId> paths, out UiPointerResult result)
    {
        lock (_lifetime)
        {
            Enter();
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiPointerInput* input = inputs)
            fixed (UiPointerEvent* output = events)
            fixed (UiNodeId* path = paths)
            {
                nuint inputBytes = (nuint)inputs.Length * (nuint)sizeof(UiPointerInput);
                nuint eventBytes = (nuint)events.Length * (nuint)sizeof(UiPointerEvent);
                nuint pathBytes = (nuint)paths.Length * (nuint)sizeof(UiNodeId);
                if (Overlaps((nuint)input, inputBytes, (nuint)output, eventBytes)
                    || Overlaps((nuint)input, inputBytes, (nuint)path, pathBytes)
                    || Overlaps((nuint)output, eventBytes, (nuint)path, pathBytes))
                {
                    throw new ArgumentException("Pointer inputs, events and paths must not overlap.");
                }
                status = _pointerEvents(_owner.Document, input, (uint)inputs.Length, output, (uint)events.Length,
                    path, (uint)paths.Length, &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>
    /// Applies key and focus inputs in order and writes the resulting events (focus out and in, key down and up,
    /// text) and, into <paramref name="paths"/>, the propagation paths of the key events
    /// (<see cref="UiKeyEvent.Path"/>). All or nothing, as for <see cref="DispatchPointer(ReadOnlySpan{UiPointerInput}, Span{UiPointerEvent}, Span{UiNodeId}, out UiPointerResult)"/>.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus DispatchKeys(ReadOnlySpan<UiKeyInput> inputs, Span<UiKeyEvent> events,
        Span<UiNodeId> paths, out UiPointerResult result)
    {
        lock (_lifetime)
        {
            Enter();
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiKeyInput* input = inputs)
            fixed (UiKeyEvent* output = events)
            fixed (UiNodeId* path = paths)
            {
                nuint inputBytes = (nuint)inputs.Length * (nuint)sizeof(UiKeyInput);
                nuint eventBytes = (nuint)events.Length * (nuint)sizeof(UiKeyEvent);
                nuint pathBytes = (nuint)paths.Length * (nuint)sizeof(UiNodeId);
                if (Overlaps((nuint)input, inputBytes, (nuint)output, eventBytes)
                    || Overlaps((nuint)input, inputBytes, (nuint)path, pathBytes)
                    || Overlaps((nuint)output, eventBytes, (nuint)path, pathBytes))
                {
                    throw new ArgumentException("Key inputs, events and paths must not overlap.");
                }
                status = _keyEvents(_owner.Document, input, (uint)inputs.Length, output, (uint)events.Length, path,
                    (uint)paths.Length, &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>
    /// Writes the accessibility tree: entries and name bytes while the spans have room. On
    /// <see cref="UiDocumentStatus.BufferTooSmall"/> <paramref name="info"/> holds the counts needed and the contents
    /// are unspecified. Allocates nothing. <see cref="UiAccessibilityTree"/> manages the buffers.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus ReadAccessibility(Span<UiAccessNode> nodes, Span<byte> names, out UiAccessInfo info)
    {
        lock (_lifetime)
        {
            Enter();
            UiAccessInfo local = default;
            UiDocumentStatus status;
            fixed (UiAccessNode* output = nodes)
            fixed (byte* text = names)
            {
                if (Overlaps((nuint)output, (nuint)nodes.Length * (nuint)sizeof(UiAccessNode), (nuint)text,
                    (nuint)names.Length))
                {
                    throw new ArgumentException("Accessibility nodes and names must not overlap.");
                }
                status = _readAccessibility(_owner.Document, output, (uint)nodes.Length, text, (uint)names.Length,
                    &local);
            }
            GC.KeepAlive(_owner);
            info = local;
            return status;
        }
    }

    /// <summary>The focused node (<see cref="UiNodeId.None"/> when none) and whether its focus is visible.</summary>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiNodeId Focused(out bool visible)
    {
        lock (_lifetime)
        {
            Enter();
            UiNodeId node = default;
            uint shown = 0;
            UiDocumentStatus status = _focused(_owner.Document, &node, &shown);
            GC.KeepAlive(_owner);
            if (status != UiDocumentStatus.Ok)
            {
                throw new InvalidOperationException($"Reading the focus failed: {status}.");
            }
            visible = shown != 0;
            return node;
        }
    }

    /// <summary>
    /// The interaction state of each node, from every pointer's committed state; <see cref="UiNodeStates.None"/> for
    /// an identity that names no live node. <paramref name="states"/> must hold at least as many entries as nodes.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus ReadNodeStates(ReadOnlySpan<UiNodeId> nodes, Span<UiNodeStates> states,
        out UiPointerResult result)
    {
        lock (_lifetime)
        {
            Enter();
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiNodeId* input = nodes)
            fixed (UiNodeStates* output = states)
            {
                if (Overlaps((nuint)input, (nuint)nodes.Length * (nuint)sizeof(UiNodeId), (nuint)output,
                    (nuint)states.Length * sizeof(uint)))
                {
                    throw new ArgumentException("Nodes and states must not overlap.");
                }
                status = _nodeStates(_owner.Document, input, (uint)nodes.Length, output, (uint)states.Length, &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>
    /// The cursor at each point (document ABI 17): the node hit-testing finds there and its computed cursor, <c>auto</c>
    /// resolved as Chromium. <paramref name="cursors"/> must hold at least as many entries as points.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus CursorAt(ReadOnlySpan<UiPoint> points, Span<UiCursorHit> cursors, out UiPointerResult result)
    {
        lock (_lifetime)
        {
            Enter();
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiPoint* input = points)
            fixed (UiCursorHit* output = cursors)
            {
                if (Overlaps((nuint)input, (nuint)points.Length * (nuint)sizeof(UiPoint), (nuint)output,
                    (nuint)cursors.Length * (nuint)sizeof(UiCursorHit)))
                {
                    throw new ArgumentException("Points and cursors must not overlap.");
                }
                status = _cursorAt(_owner.Document, input, (uint)points.Length, output, (uint)cursors.Length, &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>
    /// Scrolls nodes (document ABI 18): each entry's node to its <see cref="UiScroll.X"/> and <see cref="UiScroll.Y"/>,
    /// clamped to how far it scrolls, in order, writing one state per entry (all zero for a node that is not live,
    /// which changes nothing). A non-finite offset is <see cref="UiDocumentStatus.MalformedInput"/> at its entry and
    /// changes nothing. Hit-testing, cursors, pointer events, the display list and the accessibility tree then see the
    /// scrolled boxes where they are drawn; draw the display list again.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus SetScroll(ReadOnlySpan<UiScroll> scrolls, Span<UiScroll> states, out UiPointerResult result)
    {
        lock (_lifetime)
        {
            Enter();
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiScroll* input = scrolls)
            fixed (UiScroll* output = states)
            {
                if (Overlaps((nuint)input, (nuint)scrolls.Length * (nuint)sizeof(UiScroll), (nuint)output,
                    (nuint)states.Length * (nuint)sizeof(UiScroll)))
                {
                    throw new ArgumentException("Scrolls and states must not overlap.");
                }
                status = _setScroll(_owner.Document, input, (uint)scrolls.Length, output, (uint)states.Length, &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>
    /// Gives a node its anchor record (CSS Anchor Positioning 1, document ABI 52): the names it is an anchor by, its
    /// default anchor, the insets and sizes its anchors give it, the axes it is centered on one in (anchor-center) and
    /// its fallbacks, in the record format of
    /// <c>lf_ui_document_set_anchors</c> (lilyframe_ui.h); an empty record takes it away. The record is read whole: one
    /// refused (<see cref="UiDocumentStatus.MalformedOperation"/>, <see cref="UiDocumentStatus.InvalidCount"/>) leaves
    /// the node's as it was. The next batch, an empty one too, lays the document out again.
    /// </summary>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus SetAnchors(UiNodeId node, ReadOnlySpan<byte> record)
    {
        lock (_lifetime)
        {
            Enter();
            UiDocumentStatus status;
            fixed (byte* bytes = record)
            {
                status = _setAnchors(_owner.Document, node, bytes, (uint)record.Length);
            }
            GC.KeepAlive(_owner);
            return status;
        }
    }

    /// <summary>
    /// Each node's scroll state (document ABI 18): where it is scrolled and how far it scrolls, all zero for a node that
    /// is not live. <paramref name="states"/> must hold at least as many entries as nodes.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus ScrollStates(ReadOnlySpan<UiNodeId> nodes, Span<UiScroll> states, out UiPointerResult result)
    {
        lock (_lifetime)
        {
            Enter();
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiNodeId* input = nodes)
            fixed (UiScroll* output = states)
            {
                if (Overlaps((nuint)input, (nuint)nodes.Length * (nuint)sizeof(UiNodeId), (nuint)output,
                    (nuint)states.Length * (nuint)sizeof(UiScroll)))
                {
                    throw new ArgumentException("Nodes and states must not overlap.");
                }
                status = _scrollStates(_owner.Document, input, (uint)nodes.Length, output, (uint)states.Length, &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>
    /// Each node's boxes as the CSSOM View reads them (document ABI 26): where its border box is drawn, its used
    /// margins, border and padding, its client and scroll sizes, where it is scrolled, its offset parent and offsets;
    /// all zero for a node that is not live, and but for the node for one without a box. <paramref name="boxes"/>
    /// must hold at least as many entries as nodes. The result's scene revision is a layout version.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus ReadBoxes(ReadOnlySpan<UiNodeId> nodes, Span<UiBox> boxes, out UiPointerResult result)
    {
        lock (_lifetime)
        {
            Enter();
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiNodeId* input = nodes)
            fixed (UiBox* output = boxes)
            {
                if (Overlaps((nuint)input, (nuint)nodes.Length * (nuint)sizeof(UiNodeId), (nuint)output,
                    (nuint)boxes.Length * (nuint)sizeof(UiBox)))
                {
                    throw new ArgumentException("Nodes and boxes must not overlap.");
                }
                status = _readBoxes(_owner.Document, input, (uint)nodes.Length, output, (uint)boxes.Length, &local);
            }
            GC.KeepAlive(_owner);
            result = local;
            return status;
        }
    }

    /// <summary>
    /// Each node's committed style as the host sent it (document ABI 26), its string offsets zero; all zero for a node
    /// that is not live. <paramref name="styles"/> must hold at least as many entries as nodes.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus ReadStyles(ReadOnlySpan<UiNodeId> nodes, Span<UiStyle> styles, out UiPointerResult result)
    {
        lock (_lifetime)
        {
            Enter();
            UiPointerResult local = default;
            UiDocumentStatus status;
            fixed (UiNodeId* input = nodes)
            fixed (UiStyle* output = styles)
            {
                if (Overlaps((nuint)input, (nuint)nodes.Length * (nuint)sizeof(UiNodeId), (nuint)output,
                    (nuint)styles.Length * (nuint)sizeof(UiStyle)))
                {
                    throw new ArgumentException("Nodes and styles must not overlap.");
                }
                status = _readStyles(_owner.Document, input, (uint)nodes.Length, output, (uint)styles.Length, &local);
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
            Enter();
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

    /// <summary>
    /// Shares <paramref name="font"/> with the document for its text leaves and gives its number (from 1), which
    /// <see cref="UiStyle.Font"/> names. The document keeps the font until it is disposed itself, even after
    /// <paramref name="font"/> is. The font's engine must have loaded the same library file as this document.
    /// </summary>
    /// <exception cref="ArgumentException">The font comes from another loaded library.</exception>
    /// <exception cref="ObjectDisposedException">This document, the font or its engine has been disposed.</exception>
    public UiDocumentStatus AddFont(RustTextFont font, out uint number)
    {
        ArgumentNullException.ThrowIfNull(font);
        lock (_lifetime)
        {
            Enter();
            if (font.Engine.Module != _owner.DangerousGetHandle())
            {
                throw new ArgumentException("The font was created by another loaded library.", nameof(font));
            }
            IntPtr document = _owner.Document;
            var addFont = _addFont;
            (UiDocumentStatus status, uint added) = font.Engine.Use(font, handle =>
            {
                uint local = 0;
                UiDocumentStatus status = addFont(document, handle, &local);
                return (status, local);
            });
            GC.KeepAlive(_owner);
            number = added;
            return status;
        }
    }

    /// <summary>
    /// Stops holding the font numbered <paramref name="number"/>: the document drops its share of it, and
    /// <see cref="AddFont"/> gives the number out again. No committed node's text or strut may name it
    /// (<see cref="UiDocumentStatus.FontInUse"/>); <see cref="UiDocumentStatus.InvalidFont"/> when no font has that
    /// number. Between batches (document ABI 34).
    /// </summary>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus RemoveFont(uint number)
    {
        lock (_lifetime)
        {
            Enter();
            UiDocumentStatus status = _removeFont(_owner.Document, number);
            GC.KeepAlive(_owner);
            return status;
        }
    }

    /// <summary>
    /// Holds <paramref name="replacement"/> under the number of the font numbered <paramref name="number"/>, dropping
    /// the document's share of the one it held: a host recycles the numbers of fonts it no longer sets text in. No
    /// committed node's text or strut may name it (<see cref="UiDocumentStatus.FontInUse"/>);
    /// <see cref="UiDocumentStatus.InvalidFont"/> when no font has that number (document ABI 34).
    /// </summary>
    /// <exception cref="ArgumentException">The font comes from another loaded library.</exception>
    /// <exception cref="ObjectDisposedException">This document, the font or its engine has been disposed.</exception>
    public UiDocumentStatus ReplaceFont(uint number, RustTextFont replacement)
    {
        ArgumentNullException.ThrowIfNull(replacement);
        lock (_lifetime)
        {
            Enter();
            if (replacement.Engine.Module != _owner.DangerousGetHandle())
            {
                throw new ArgumentException("The font was created by another loaded library.", nameof(replacement));
            }
            IntPtr document = _owner.Document;
            var replaceFont = _replaceFont;
            UiDocumentStatus status = replacement.Engine.Use(replacement, handle => replaceFont(document, number, handle));
            GC.KeepAlive(_owner);
            return status;
        }
    }

    /// <summary>
    /// Writes the committed document's display list: commands and glyphs while the spans have room. On
    /// <see cref="UiDocumentStatus.BufferTooSmall"/> <paramref name="info"/> holds the counts the spans need and their
    /// contents are unspecified. Allocates nothing. <see cref="UiDisplayList"/> manages the buffers.
    /// </summary>
    /// <exception cref="ArgumentException">The spans overlap in memory.</exception>
    /// <exception cref="ObjectDisposedException">This document has been disposed.</exception>
    public UiDocumentStatus ReadPaint(Span<UiPaintCommand> commands, Span<UiPaintGlyph> glyphs, out UiPaintInfo info)
    {
        lock (_lifetime)
        {
            Enter();
            UiPaintInfo local = default;
            UiDocumentStatus status;
            fixed (UiPaintCommand* output = commands)
            fixed (UiPaintGlyph* placed = glyphs)
            {
                if (Overlaps((nuint)output, (nuint)commands.Length * (nuint)sizeof(UiPaintCommand), (nuint)placed,
                    (nuint)glyphs.Length * (nuint)sizeof(UiPaintGlyph)))
                {
                    throw new ArgumentException("Paint commands and glyphs must not overlap.");
                }
                status = _readPaint(_owner.Document, output, (uint)commands.Length, placed, (uint)glyphs.Length,
                    &local);
            }
            GC.KeepAlive(_owner);
            info = local;
            return status;
        }
    }

    /// <summary>Waits for any active call, destroys the document, then releases the module once.</summary>
    /// <exception cref="InvalidOperationException">Called from this document's own measurer.</exception>
    public void Dispose()
    {
        lock (_lifetime)
        {
            if (_measuring)
            {
                throw new InvalidOperationException("A RustUiDocument cannot be disposed by its own measurer.");
            }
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
