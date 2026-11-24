using System.Runtime.CompilerServices;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>
/// The shared host's C ABI 2 (native/lilyframe-host, plan §2.3b H4.1) through the C# binding: the struct layouts the
/// header gives, and the whole draw list of a filtered, faded box read back exactly as the Rust side's test reads it
/// (the bundle is the one tests/end_to_end.rs writes: scripts/test-host-abi.sh runs both).
/// </summary>
public sealed class RustHostViewTests
{
    private static string? Library => Environment.GetEnvironmentVariable("LILYFRAME_HOST_LIBRARY");
    private static string? Fixtures => Environment.GetEnvironmentVariable("LFH_FIXTURE_DIR");

    [Fact]
    public void StructuresMatchTheCHeaderLayout()
    {
        Assert.Equal(16, Unsafe.SizeOf<LfhRect>());
        Assert.Equal(64, Unsafe.SizeOf<LfhDrawItem>());
        Assert.Equal(16, Unsafe.SizeOf<LfhFrameInfo>());
        Assert.Equal(24, Unsafe.SizeOf<LfhMatrix>());
        Assert.Equal(8, Unsafe.SizeOf<LfhFilter>());
        Assert.Equal(68, Unsafe.SizeOf<LfhFilterOp>());
    }

    [Fact]
    public void AFilteredFadedBoxComesThroughWhole()
    {
        if (Library is null || Fixtures is null)
        {
            return; // scripts/test-host-abi.sh sets both
        }
        using RustHostView view = new(Library, Path.Combine(Fixtures, "abi2.lfb"));
        Assert.Equal(2u, view.AbiVersion);
        Assert.Equal(LfhStatus.Ok, view.Frame(0, 0, 400, 300, 1));
        LfhFrameInfo info = view.FrameInfo;
        Assert.True(info.Flags.HasFlag(LfhFrameFlags.Layers));
        Assert.False(info.Flags.HasFlag(LfhFrameFlags.Backdrops));
        Assert.Equal((1u, 2u, 0u), (info.FilterCount, info.FilterOpCount, info.MatrixCount));

        LfhDrawItem begin = default;
        int ends = 0;
        foreach (LfhDrawItem item in view.Items)
        {
            if (item.Kind == LfhItemKind.LayerBegin)
            {
                begin = item;
            }
            ends += item.Kind == LfhItemKind.LayerEnd ? 1 : 0;
        }
        Assert.Equal(LfhItemKind.LayerBegin, begin.Kind);
        Assert.Equal(0.5f, begin.Thickness);
        Assert.Equal(1u, begin.Texture);
        Assert.False(begin.IsIsolated);
        Assert.Equal(0, begin.BlendMode);
        Assert.Equal(1, ends);

        Assert.Equal(new LfhFilter(0, 2), view.Filters[0]);
        LfhFilterOp blur = view.FilterOps[0], shadow = view.FilterOps[1];
        Assert.Equal((LfhFilterKind.Blur, 4f), (blur.Kind, blur.Sigma));
        Assert.Equal((LfhFilterKind.DropShadow, 2f, 3f, 5f, 0x11223344u),
            (shadow.Kind, shadow.Dx, shadow.Dy, shadow.Sigma, shadow.Rgba));

        // Another frame rebuilds the tables rather than appending to them.
        Assert.Equal(LfhStatus.Ok, view.Frame(0, 0, 400, 300, 1));
        Assert.Equal(info, view.FrameInfo);
        view.Dispose();
        Assert.Throws<ObjectDisposedException>(() => view.Frame(0, 0, 1, 1, 1));
    }
}
