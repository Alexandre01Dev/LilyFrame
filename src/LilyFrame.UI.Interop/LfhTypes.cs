using System.Runtime.InteropServices;

namespace LilyFrame.UI.Interop;

/// <summary>Return codes of the host exports (<c>lfh_*</c>, <c>include/lilyframe_host.h</c>).</summary>
public enum LfhStatus : uint
{
    /// <summary>Success.</summary>
    Ok = 0,
    /// <summary>A null pointer, a freed handle or an unknown value (the binding never produces one).</summary>
    InvalidArgument = 1,
    /// <summary>ABI 3: the buffer is too small; the length needed is written, nothing is taken.</summary>
    BufferTooSmall = 2,
    /// <summary>An unexpected Rust panic.</summary>
    Panic = 8,
    /// <summary>ABI 3: a panic was caught in an earlier call: the view takes nothing but its destroy.</summary>
    Poisoned = 9,
    /// <summary>The host ABI asked for is not the library's.</summary>
    AbiMismatch = 10,
    /// <summary>ABI 3: the view is in a call already (a callback of the host's called it again).</summary>
    Busy = 11,
    /// <summary>ABI 3: the view belongs to the thread that opened it.</summary>
    WrongThread = 12,
    /// <summary>ABI 3: set once for the process, and set already.</summary>
    AlreadySet = 13,
    /// <summary>The bundle or the site could not be read, or the core refused its page.</summary>
    OpenFailed = 40,
    /// <summary>The core refused a batch while laying the page out.</summary>
    CoreFailed = 41,
    /// <summary>ABI 3: the capabilities are malformed or name what cannot be granted: nothing opened.</summary>
    CapabilitiesRefused = 42,
}

/// <summary>What an item of the host's draw list is (<c>LFH_ITEM_*</c>).</summary>
public enum LfhItemKind : uint
{
    /// <summary>A rounded rectangle.</summary>
    Rect = 0,
    /// <summary>A rounded ring <see cref="LfhDrawItem.Thickness"/> wide inside its rectangle.</summary>
    Ring = 1,
    /// <summary>An RGBA texture tinted by the item's colour.</summary>
    Image = 2,
    /// <summary>A glyph: the texture's red channel is its coverage.</summary>
    Glyph = 3,
    /// <summary>Not a quad: what follows, to its <see cref="LayerEnd"/>, is one picture.</summary>
    LayerBegin = 4,
    /// <summary>Not a quad: the layer opened last closes.</summary>
    LayerEnd = 5,
    /// <summary>Not a quad: in a mask layer, what follows shows only through what was drawn before.</summary>
    LayerMask = 6,
    /// <summary>Not a quad: CSS backdrop-filter over the item's rectangle.</summary>
    Backdrop = 7,
}

/// <summary>A rectangle in logical pixels, top-left origin (<c>lfh_rect</c>, 16 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly record struct LfhRect(float X, float Y, float W, float H);

/// <summary>One item of a frame's draw list (<c>lfh_draw_item</c>, 64 bytes).</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct LfhDrawItem
{
    /// <summary>What the item is.</summary>
    public readonly LfhItemKind Kind;
    /// <summary>Straight 0xRRGGBBAA.</summary>
    public readonly uint Rgba;
    /// <summary>Where it is drawn, before its matrix.</summary>
    public readonly LfhRect Rect;
    /// <summary>Texture coordinates; a <see cref="LfhItemKind.LayerBegin"/>'s blend mode in X.</summary>
    public readonly LfhRect Uv;
    /// <summary>Top corners' radius; 1 on a <see cref="LfhItemKind.LayerBegin"/> pushed isolated.</summary>
    public readonly float Radius;
    /// <summary>Bottom corners' radius.</summary>
    public readonly float BottomRadius;
    /// <summary>A ring's width; a layer's or a backdrop's alpha.</summary>
    public readonly float Thickness;
    /// <summary>An image's or glyph's texture; a layer's or backdrop's filter, 1 + its index (0: none).</summary>
    public readonly uint Texture;
    /// <summary>Its clip, an index into the frame's clips, -1 for none.</summary>
    public readonly int Clip;
    /// <summary>Its matrix, 1 + an index into the frame's matrices, 0 for none.</summary>
    public readonly uint Matrix;

    /// <summary>A layer's blend mode (CSS mix-blend-mode: 0 normal, 1 multiply … 15 luminosity).</summary>
    public byte BlendMode => Kind == LfhItemKind.LayerBegin ? (byte)Math.Clamp(Uv.X, 0f, 15f) : (byte)0;

    /// <summary>Whether a layer is drawn into a target of its own whatever it holds.</summary>
    public bool IsIsolated => Kind == LfhItemKind.LayerBegin && Radius > 0f;
}
