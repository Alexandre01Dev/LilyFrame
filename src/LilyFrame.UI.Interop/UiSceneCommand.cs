using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>Display-list edit kinds.</summary>
public enum UiSceneCommandKind : uint
{
    /// <summary>A new node placed right after <see cref="UiSceneCommand.After"/> (none: at the front).</summary>
    Insert = 1,
    /// <summary>Remove the run <see cref="UiSceneCommand.Node"/>..<see cref="UiSceneCommand.Last"/>.</summary>
    Remove = 2,
    /// <summary>Move that run to right after <see cref="UiSceneCommand.After"/>.</summary>
    Move = 3,
    /// <summary>The complete new box and color of a live node.</summary>
    Update = 4,
}

/// <summary>
/// One display-list edit (<c>lf_ui_scene_command</c>, 88 bytes). Replaying a batch's commands in order onto the
/// previous painter-ordered list yields the new list; a renderer recomputes no UI rule. Structural commands come
/// first in operation order; updates follow in an unspecified order. A run is a node and its descendants.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiSceneCommand
{
    /// <summary>Edit kind.</summary>
    public readonly UiSceneCommandKind Kind;
    /// <summary>Packed straight RGBA, for updates.</summary>
    public readonly uint Rgba;
    /// <summary>The inserted or updated node, or the first node of a run.</summary>
    public readonly UiNodeId Node;
    /// <summary>The last node of a removed or moved run.</summary>
    public readonly UiNodeId Last;
    /// <summary>The painter-order predecessor for inserts and moves; none means the front.</summary>
    public readonly UiNodeId After;
    /// <summary>Absolute left edge, for updates.</summary>
    public readonly double X;
    /// <summary>Absolute top edge, for updates.</summary>
    public readonly double Y;
    /// <summary>Border-box width, for updates.</summary>
    public readonly double Width;
    /// <summary>Border-box height, for updates.</summary>
    public readonly double Height;
}

/// <summary>One committed box in painter order (<c>lf_ui_scene_item</c>, 56 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiSceneItem
{
    /// <summary>The node.</summary>
    public readonly UiNodeId Id;
    /// <summary>Absolute left edge.</summary>
    public readonly double X;
    /// <summary>Absolute top edge.</summary>
    public readonly double Y;
    /// <summary>Border-box width.</summary>
    public readonly double Width;
    /// <summary>Border-box height.</summary>
    public readonly double Height;
    /// <summary>Packed straight RGBA.</summary>
    public readonly uint Rgba;
    /// <summary>1 (<c>LF_UI_SCENE_UNSEEN</c>) for a box laid out but neither drawn nor hit; else zero.</summary>
    public readonly uint Flags;

    /// <summary>Constructs an item value, for renderer-side display lists and tests.</summary>
    public UiSceneItem(UiNodeId id, double x, double y, double width, double height, uint rgba)
    {
        Id = id;
        X = x;
        Y = y;
        Width = width;
        Height = height;
        Rgba = rgba;
        Flags = 0;
    }
}

/// <summary>Outcome of one batch (<c>lf_ui_batch_result</c>, 48 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiBatchResult
{
    /// <summary><see cref="ErrorOperation"/> when no single operation is responsible.</summary>
    public const uint NO_OPERATION = uint.MaxValue;

    /// <summary>Committed document revision after the call (unchanged by any failure).</summary>
    public readonly ulong DocumentRevision;
    /// <summary>Committed scene revision after the call.</summary>
    public readonly ulong SceneRevision;
    /// <summary>Node whose final style or geometry failed validation, or none.</summary>
    public readonly UiNodeId ErrorNode;
    /// <summary>On success, identities written; on BufferTooSmall, the required capacity.</summary>
    public readonly uint InsertedCount;
    /// <summary>On success, commands written; on BufferTooSmall, the required capacity.</summary>
    public readonly uint CommandCount;
    /// <summary>Index of the failing operation, or <see cref="NO_OPERATION"/>.</summary>
    public readonly uint ErrorOperation;
    /// <summary>
    /// Nodes whose layout this batch computed: layouts reused from earlier batches are not counted, and a color
    /// change computes none.
    /// </summary>
    public readonly uint PlacedCount;
}

/// <summary>Committed revisions and size of the scene (<c>lf_ui_scene_info</c>, 24 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiSceneInfo
{
    /// <summary>Committed document revision.</summary>
    public readonly ulong DocumentRevision;
    /// <summary>Committed scene revision.</summary>
    public readonly ulong SceneRevision;
    /// <summary>Live nodes, which is the capacity a full read needs.</summary>
    public readonly uint ItemCount;
    /// <summary>Reserved; zero.</summary>
    public readonly uint Reserved;
}

/// <summary>Return codes of the retained-document ABI. User-input failures are results, not exceptions.</summary>
public enum UiDocumentStatus : uint
{
    /// <summary>Success.</summary>
    Ok = 0,
    /// <summary>Null, misaligned, oversized or overlapping buffers (checked before any write).</summary>
    InvalidArgument = 1,
    /// <summary>Too many operations, or an invalid reserve.</summary>
    InvalidCount = 2,
    /// <summary>Internal tree corruption was detected.</summary>
    InvalidTree = 3,
    /// <summary>
    /// A final style value is one L5 refuses: non-finite, negative where it must not be, a negative aspect ratio,
    /// or <see cref="UiAlign.Auto"/> as <see cref="UiStyle.AlignItems"/>. <see cref="UiBatchResult.ErrorNode"/>
    /// names the node.
    /// </summary>
    InvalidStyle = 4,
    /// <summary>The final tree is deeper than 128 levels.</summary>
    DepthLimit = 5,
    /// <summary>A final box lies beyond the coordinate range (1e9 from the origin); overflowing is legal.</summary>
    GeometryLimit = 6,
    /// <summary>An output buffer is too small; required sizes are reported and nothing was committed.</summary>
    BufferTooSmall = 7,
    /// <summary>An unexpected Rust panic; the document is poisoned.</summary>
    Panic = 8,
    /// <summary>Native storage could not grow.</summary>
    AllocationFailed = 9,
    /// <summary>The library and the caller disagree on the document ABI version.</summary>
    AbiMismatch = 10,
    /// <summary>
    /// An operation has an unknown kind or style tag, a missing or extra reference, or a nonzero unused or reserved
    /// field (an automatic length with a value included).
    /// </summary>
    MalformedOperation = 11,
    /// <summary>The expected revision is not the committed one.</summary>
    StaleRevision = 12,
    /// <summary>A revision counter would overflow.</summary>
    RevisionExhausted = 13,
    /// <summary>No more document epochs in this process.</summary>
    DocumentEpochExhausted = 14,
    /// <summary>More than 10,000 live nodes or arena slots.</summary>
    NodeLimit = 15,
    /// <summary>The batch's cumulative traversal budget was exceeded.</summary>
    WorkLimit = 16,
    /// <summary>A temporary reference names a later, the same, or a non-insert operation.</summary>
    InvalidReference = 17,
    /// <summary>An identity belongs to another document.</summary>
    WrongDocument = 18,
    /// <summary>An identity names a removed node or an old generation.</summary>
    StaleId = 19,
    /// <summary>The parent is not usable.</summary>
    InvalidParent = 20,
    /// <summary>The anchor is not a direct child of the parent.</summary>
    InvalidAnchor = 21,
    /// <summary>A second root, a moved root, or a parentless non-root insert.</summary>
    RootOperation = 22,
    /// <summary>A node would move below itself.</summary>
    Cycle = 23,
    /// <summary>A slot generation would overflow.</summary>
    GenerationExhausted = 24,
    /// <summary>An earlier call panicked; only disposal remains valid.</summary>
    DocumentPoisoned = 25,
    /// <summary>A pointer input has an unknown kind, a nonzero reserved field, a misused button or NaN/Inf.</summary>
    MalformedInput = 26,
    /// <summary>A new pointer appeared while 16 pointers are tracked.</summary>
    PointerLimit = 27,
    /// <summary>A button was pressed twice or released while up.</summary>
    PointerSequence = 28,
    /// <summary>
    /// A measured leaf had to be laid out and no measurer was given, or the measurer threw (the exception is
    /// rethrown by <see cref="RustUiDocument.Apply(ulong, ReadOnlySpan{UiOperation}, Span{UiNodeId}, Span{UiSceneCommand}, IUiMeasurer, out UiBatchResult)"/>).
    /// <see cref="UiBatchResult.ErrorNode"/> names the leaf.
    /// </summary>
    MeasurementFailed = 29,
    /// <summary>The measurer answered a non-finite or negative size; <see cref="UiBatchResult.ErrorNode"/> names the leaf.</summary>
    InvalidMeasurement = 30,
    /// <summary>A native call on this document from inside its own measure callback.</summary>
    ReentrantCall = 31,
    /// <summary>
    /// A text leaf names a font the document does not hold (<see cref="UiBatchResult.ErrorNode"/>), or the document
    /// already holds 1,024 fonts.
    /// </summary>
    InvalidFont = 32,
    /// <summary>
    /// The batch's text is not UTF-8, or a text leaf's range is outside it or inside a character
    /// (<see cref="UiBatchResult.ErrorOperation"/>).
    /// </summary>
    InvalidText = 33,
    /// <summary>A key batch asked to focus a node that does not take focus (<see cref="UiPointerResult.ErrorInput"/>).</summary>
    NotFocusable = 36,
    /// <summary>
    /// A font to remove or replace (<see cref="RustUiDocument.RemoveFont"/>, <see cref="RustUiDocument.ReplaceFont"/>)
    /// is named by a committed node's text or strut.
    /// </summary>
    FontInUse = 37,
}
