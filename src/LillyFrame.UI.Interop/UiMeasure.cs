using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

/// <summary>How a measured leaf is asked to size along one axis (<c>LF_UI_MEASURE_*</c>, L5's <c>MeasureMode</c>).</summary>
public enum UiMeasureMode : uint
{
    /// <summary>Max-content: as large as the content wants.</summary>
    Undefined = 0,
    /// <summary>Exactly <see cref="UiMeasureAxis.Size"/>.</summary>
    Exactly = 1,
    /// <summary>At most <see cref="UiMeasureAxis.Size"/>.</summary>
    AtMost = 2,
    /// <summary>The smallest unbreakable contribution (the longest word, for text).</summary>
    MinContent = 3,
}

/// <summary>One axis of a measure request (<c>lf_ui_measure_axis</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiMeasureAxis
{
    /// <summary>The constraint.</summary>
    public readonly UiMeasureMode Mode;
    private readonly uint _reserved;
    /// <summary>The content-box size for <see cref="UiMeasureMode.Exactly"/> and <see cref="UiMeasureMode.AtMost"/>; else 0.</summary>
    public readonly double Size;

    /// <summary>An axis; the native side builds them, this constructor is for hosts and tests.</summary>
    public UiMeasureAxis(UiMeasureMode mode, double size = 0)
    {
        Mode = mode;
        _reserved = 0;
        Size = size;
    }
}

/// <summary>
/// What the document asks of its host (<c>lf_ui_measure_request</c>, 56 bytes): the content box of a measured leaf
/// for one constraint, L5's <c>MeasureRequest</c> with the node and its content key.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiMeasureRequest
{
    /// <summary>The measured leaf.</summary>
    public readonly UiNodeId Node;
    /// <summary>Its <see cref="UiStyle.Content"/> key.</summary>
    public readonly ulong Content;
    /// <summary>The width constraint.</summary>
    public readonly UiMeasureAxis Width;
    /// <summary>The height constraint.</summary>
    public readonly UiMeasureAxis Height;

    /// <summary>A request; the native side builds them, this constructor is for hosts and tests.</summary>
    public UiMeasureRequest(UiNodeId node, ulong content, UiMeasureAxis width, UiMeasureAxis height)
    {
        Node = node;
        Content = content;
        Width = width;
        Height = height;
    }
}

/// <summary>A content-box size (<c>lf_ui_size</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct UiSize(double Width, double Height);

/// <summary>
/// Sizes measured leaves for <see cref="RustUiDocument.Apply(ulong, ReadOnlySpan{UiOperation}, Span{UiNodeId}, Span{UiSceneCommand}, IUiMeasurer, out UiBatchResult)"/>:
/// L5's <c>IContentMeasurer</c>, told which node and which content it measures.
/// </summary>
/// <remarks>
/// Called during <c>Apply</c> only, on the calling thread, for requests the document has not answered before for
/// that content (it keeps the answers). Return the content box (no padding, border or margin), finite and
/// nonnegative; the document enforces exact and at-most widths as L5 does. It must be deterministic for a
/// content key, and must not call the document: such a call throws <see cref="InvalidOperationException"/>. An
/// exception thrown here rolls the batch back and is rethrown by <c>Apply</c>.
/// </remarks>
public interface IUiMeasurer
{
    /// <summary>The content box of <paramref name="request"/>'s leaf under its constraints.</summary>
    UiSize Measure(in UiMeasureRequest request);
}
