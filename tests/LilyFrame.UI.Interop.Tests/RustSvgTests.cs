namespace LilyFrame.UI.Interop.Tests;

/// <summary>LilyFrame's SVG engine through the C# binding: natural sizes, pixels, gradients and clips, statuses.</summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class RustSvgTests
{
    private static (byte R, byte G, byte B, byte A) Pixel(byte[] rgba, int width, int x, int y)
    {
        int at = (y * width + x) * 4;
        return (rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]);
    }

    [Fact]
    public void NaturalSizesAndStatuses()
    {
        using RustSvg svg = new(RustUiDocumentTests.Library);
        Assert.Equal(1u, svg.SvgAbiVersion);
        Assert.Equal(UiSvgStatus.Ok, svg.NaturalSize("<svg xmlns='http://www.w3.org/2000/svg' width='120px' height='40'/>", out double w, out double h));
        Assert.Equal((120.0, 40.0), (w, h));
        Assert.Equal(UiSvgStatus.Ok, svg.NaturalSize("<svg viewBox='0 0 2500 500'/>", out w, out h));
        Assert.Equal((300.0, 60.0), (w, h));
        Assert.Equal(UiSvgStatus.NoSize, svg.NaturalSize("<svg xmlns='http://www.w3.org/2000/svg'/>", out w, out h));
        Assert.Equal((0.0, 0.0), (w, h));
        Assert.Equal(UiSvgStatus.NotSvg, svg.NaturalSize("<svg", out _, out _));
        Assert.Equal(UiSvgStatus.NotSvg, svg.NaturalSize("", out _, out _));
        Assert.Equal(UiSvgStatus.InvalidSize, svg.Render("<svg/>", 0, 4, 0, 0, new byte[64]));
        Assert.Equal(UiSvgStatus.BufferTooSmall, svg.Render("<svg width='4' height='4'/>", 4, 4, 0, 0, new byte[8]));
        Assert.Null(svg.Render("<html/>", 4, 4));
    }

    [Fact]
    public void PicturesAreDrawnWithGradientsAndClips()
    {
        using RustSvg svg = new(RustUiDocumentTests.Library);
        byte[] rgba = svg.Render("""
            <svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
              <linearGradient id="g"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#ff0000"/></linearGradient>
              <clipPath id="c"><rect width="10" height="5"/></clipPath>
              <rect width="10" height="10" fill="url(#g)" clip-path="url(#c)"/>
            </svg>
            """, 10, 10)!;
        Assert.Equal((13, 0, 0, 255), Pixel(rgba, 10, 0, 0));
        Assert.Equal((242, 0, 0, 255), Pixel(rgba, 10, 9, 4));
        Assert.Equal(0, Pixel(rgba, 10, 5, 7).A);
        // A non-ASCII text goes through as UTF-8.
        Assert.NotNull(svg.Render("<svg xmlns='http://www.w3.org/2000/svg' width='2' height='2'><title>é \uD800</title></svg>", 2, 2));
    }

    [Fact]
    public void ADisposedEngineRefusesCalls()
    {
        RustSvg svg = new(RustUiDocumentTests.Library);
        svg.Dispose();
        Assert.Throws<ObjectDisposedException>(() => svg.NaturalSize("<svg/>", out _, out _));
    }
}
