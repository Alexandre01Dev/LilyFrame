using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

/// <summary>Direction in which a node lays out its direct children.</summary>
public enum UiDirection : uint { Row = 0, Column = 1 }

/// <summary>A fixed-size node in the experimental native ABI. Dimensions include uniform padding.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiNode
{
    /// <summary>Parent sentinel for the first node only.</summary>
    public const uint ROOT = uint.MaxValue;

    /// <summary>Index of an earlier node, or <see cref="ROOT"/> for the first node.</summary>
    public readonly uint ParentIndex;
    /// <summary>Direction of this node's direct children.</summary>
    public readonly UiDirection Direction;
    /// <summary>Fixed border-box width.</summary>
    public readonly double Width;
    /// <summary>Fixed border-box height.</summary>
    public readonly double Height;
    /// <summary>Uniform padding on all four sides.</summary>
    public readonly double Padding;
    /// <summary>Spacing between successive direct children.</summary>
    public readonly double Gap;
    /// <summary>Packed straight RGBA (0xRRGGBBAA).</summary>
    public readonly uint Rgba;
    /// <summary>Reserved ABI field; must be zero.</summary>
    public readonly uint Reserved;

    /// <summary>Constructs a node; semantic validation occurs in Rust during layout.</summary>
    public UiNode(uint parentIndex, UiDirection direction, double width, double height,
        double padding = 0, double gap = 0, uint rgba = 0)
    {
        ParentIndex = parentIndex;
        Direction = direction;
        Width = width;
        Height = height;
        Padding = padding;
        Gap = gap;
        Rgba = rgba;
        Reserved = 0;
    }
}
