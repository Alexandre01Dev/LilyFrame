using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>Bits of <see cref="LfhFrameInfo.Flags"/> (<c>LFH_FRAME_*</c>).</summary>
[Flags]
public enum LfhFrameFlags : uint
{
    /// <summary>Nothing beyond quads.</summary>
    None = 0,
    /// <summary>The list holds a layer.</summary>
    Layers = 1,
    /// <summary>A backdrop: the host draws the page into a target of its own to read it back.</summary>
    Backdrops = 2,
    /// <summary>A layer blends with what is under it: the same.</summary>
    Blends = 4,
    /// <summary>
    /// H4.4, <see cref="LfhFrame"/> only: the view is settling (a scroll easing, a raster made on a worker), what a
    /// capture waits for; its transitions and animations aside.
    /// </summary>
    Settling = 8,
}

/// <summary>What a frame's list holds besides its items and clips (<c>lfh_frame_info</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct LfhFrameInfo(LfhFrameFlags Flags, uint MatrixCount, uint FilterCount, uint FilterOpCount);

/// <summary>A 2D affine map: a point p is drawn at p × m (<c>lfh_matrix</c>, 24 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct LfhMatrix(float M11, float M12, float M21, float M22, float M31, float M32);

/// <summary>A layer's filter: <see cref="OpCount"/> steps from <see cref="FirstOp"/> (<c>lfh_filter</c>, 8 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct LfhFilter(uint FirstOp, uint OpCount);

/// <summary>What a filter step does (<c>LFH_FILTER_*</c>).</summary>
public enum LfhFilterKind : uint
{
    /// <summary>Colours through a matrix: rows R, G, B of (r, g, b weights, offset), on straight 0..1 colours.</summary>
    Matrix = 1,
    /// <summary>A Gaussian blur of standard deviation <see cref="LfhFilterOp.Sigma"/>.</summary>
    Blur = 2,
    /// <summary>The picture's alpha blurred, tinted, offset and laid under it.</summary>
    DropShadow = 3,
    /// <summary>As a drop shadow, without the picture: the layer's picture becomes its shadows.</summary>
    TextShadow = 4,
}

/// <summary>One step of a filter (<c>lfh_filter_op</c>, 68 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct LfhFilterOp
{
    /// <summary>What the step does.</summary>
    public LfhFilterKind Kind;
    /// <summary>A <see cref="LfhFilterKind.Matrix"/>'s twelve values.</summary>
    public fixed float Matrix[12];

    /// <summary>The matrix's value at <paramref name="index"/> (0 to 11, row by row), for callers without unsafe code.</summary>
    public float MatrixAt(int index) => (uint)index < 12 ? Matrix[index] : 0;
    /// <summary>A blur's or a shadow's standard deviation, in CSS pixels.</summary>
    public float Sigma;
    /// <summary>A shadow's horizontal offset, in CSS pixels.</summary>
    public float Dx;
    /// <summary>A shadow's vertical offset, in CSS pixels.</summary>
    public float Dy;
    /// <summary>A shadow's colour, straight 0xRRGGBBAA.</summary>
    public uint Rgba;
}
