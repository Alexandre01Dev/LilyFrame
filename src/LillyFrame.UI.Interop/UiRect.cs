using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop;

/// <summary>A fixed rectangle in absolute logical scene coordinates, x-right and y-down.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct UiRect
{
    /// <summary>Left edge.</summary>
    public readonly double X;
    /// <summary>Top edge.</summary>
    public readonly double Y;
    /// <summary>Border-box width.</summary>
    public readonly double Width;
    /// <summary>Border-box height.</summary>
    public readonly double Height;
    /// <summary>Packed straight RGBA (0xRRGGBBAA).</summary>
    public readonly uint Rgba;
    /// <summary>Index of the input node that produced this rectangle.</summary>
    public readonly uint NodeIndex;

    /// <summary>Constructs a rectangle value.</summary>
    public UiRect(double x, double y, double width, double height, uint rgba, uint nodeIndex)
    {
        X = x;
        Y = y;
        Width = width;
        Height = height;
        Rgba = rgba;
        NodeIndex = nodeIndex;
    }
}
