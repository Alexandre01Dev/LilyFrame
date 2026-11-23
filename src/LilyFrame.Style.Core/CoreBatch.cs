using System.Collections.Immutable;
using System.Diagnostics.CodeAnalysis;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Native;
using LilyFrame.UI.Interop;

namespace LilyFrame.Style.Core;

/// <summary>
/// One insert batch for an empty <see cref="RustUiDocument"/>, built by
/// <see cref="NativeCoreBridge.BuildInsertBatch"/>:
/// the operations, the batch's UTF-8 text (text leaves and accessible names) and, per operation, the node it inserts.
/// On failure the operations are empty and <see cref="Diagnostics"/> has the errors.
/// </summary>
public sealed class CoreBatch
{
    private readonly UiBatchText _text;

    internal CoreBatch(ImmutableArray<UiOperation> operations, UiBatchText text, ImmutableArray<CoreNodeEntry> nodes,
        ImmutableArray<CoreGap> gaps, ImmutableArray<LfDiagnostic> diagnostics)
    {
        Operations = operations;
        _text = text;
        Nodes = nodes;
        Gaps = gaps;
        Diagnostics = diagnostics;
    }

    /// <summary>The insert operations: the page box first, then every node but inline runs, in preorder.</summary>
    public ImmutableArray<UiOperation> Operations { get; }

    /// <summary>The batch's UTF-8, which the text leaves' and labels' ranges index.</summary>
    public ReadOnlySpan<byte> Utf8 => _text.Utf8;

    /// <summary>The node of each operation, by operation index.</summary>
    public ImmutableArray<CoreNodeEntry> Nodes { get; }

    /// <summary>Every value the core does not carry, node by node, with who takes care of it.</summary>
    public ImmutableArray<CoreGap> Gaps { get; }

    /// <summary>Errors (no batch), or the gaps summarized by field (information and warnings).</summary>
    public ImmutableArray<LfDiagnostic> Diagnostics { get; }

    /// <summary>Whether the batch was built.</summary>
    public bool IsSuccess => !Diagnostics.Any(diagnostic => diagnostic.IsError);

    /// <summary>Whether the page has images, whose content keys a measurer must size when the batch is applied.
    /// </summary>
    public bool HasMeasuredContent => Nodes.Any(entry => entry.ContentKey != 0);

    /// <summary>
    /// Applies the batch to <paramref name="document"/> at <paramref name="expectedRevision"/> (0 for a new
    /// document). Text leaves are measured by the core; <paramref name="contentMeasurer"/> sizes the images by their
    /// <see cref="CoreNodeEntry.ContentKey"/> and is required when <see cref="HasMeasuredContent"/>. The fonts named
    /// in the options must have been added to this document.
    /// </summary>
    /// <exception cref="InvalidOperationException">The batch was not built.</exception>
    /// <exception cref="ArgumentException">The page has images and no measurer was given.</exception>
    public CoreDocumentMap Apply(RustUiDocument document, ulong expectedRevision = 0,
        IUiMeasurer? contentMeasurer = null)
    {
        if (!IsSuccess)
        {
            throw new InvalidOperationException("The batch has errors and no operations.");
        }

        ArgumentNullException.ThrowIfNull(document);

        if (HasMeasuredContent && contentMeasurer is null)
        {
            throw new ArgumentException("The page has images: pass a measurer for their content keys.",
                nameof(contentMeasurer));
        }

        UiNodeId[] ids = new UiNodeId[Operations.Length];
        UiSceneCommand[] commands = new UiSceneCommand[(Operations.Length * 2) + 16];
        UiDocumentStatus status = document.Apply(expectedRevision, Operations.AsSpan(), Utf8, ids, commands,
            contentMeasurer, out UiBatchResult result);
        return new CoreDocumentMap(status, result, status == UiDocumentStatus.Ok
            ? ids.ToImmutableArray()
            : ImmutableArray<UiNodeId>.Empty, Nodes);
    }
}

/// <summary>The outcome of <see cref="CoreBatch.Apply"/>: the core's status and, on success, the node ↔ id map.
/// </summary>
public sealed class CoreDocumentMap
{
    private readonly Dictionary<string, UiNodeId> _byPath = new Dictionary<string, UiNodeId>(StringComparer.Ordinal);
    private readonly Dictionary<UiNodeId, CoreNodeEntry> _byId = new Dictionary<UiNodeId, CoreNodeEntry>();

    internal CoreDocumentMap(UiDocumentStatus status, UiBatchResult result, ImmutableArray<UiNodeId> ids,
        ImmutableArray<CoreNodeEntry> nodes)
    {
        Status = status;
        Result = result;
        Ids = ids;
        for (int index = 0; index < ids.Length; index++)
        {
            _byPath[nodes[index].Path] = ids[index];
            _byId[ids[index]] = nodes[index];
        }
    }

    /// <summary>The core's status; the map is empty unless it is <see cref="UiDocumentStatus.Ok"/>.</summary>
    public UiDocumentStatus Status { get; }

    /// <summary>The core's batch result (revisions, counts, the failing operation or node).</summary>
    public UiBatchResult Result { get; }

    /// <summary>The inserted identities, by operation index (the page box first).</summary>
    public ImmutableArray<UiNodeId> Ids { get; }

    /// <summary>The page box's identity.</summary>
    public UiNodeId PageBox => Ids.IsEmpty ? UiNodeId.None : Ids[0];

    /// <summary>The identity of the node at <paramref name="path"/> (<c>$</c>, <c>$[0]</c>…); inline runs have none.
    /// </summary>
    public bool TryGetId(string path, out UiNodeId id) => _byPath.TryGetValue(path, out id);

    /// <summary>The node an identity stands for (its <see cref="CoreNodeEntry.Node"/> is null for the page box).
    /// </summary>
    public bool TryGetNode(UiNodeId id, [MaybeNullWhen(false)] out CoreNodeEntry entry) =>
        _byId.TryGetValue(id, out entry);
}
