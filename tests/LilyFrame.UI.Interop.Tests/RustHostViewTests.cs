using System.Runtime.CompilerServices;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>
/// The shared host's C ABI 3 (native/lilyframe-host, plan §2.3b H4.1, H4.3) through the C# binding: the struct layouts the
/// header gives, the whole draw list of a filtered, faded box read back exactly as the Rust side's test reads it (the
/// bundle is the one tests/end_to_end.rs writes: scripts/test-host-abi.sh runs both), and a site's live page.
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
        // ABI 3
        Assert.Equal(8 + 16 * IntPtr.Size, Unsafe.SizeOf<RustHostView.HostTable>());
        Assert.Equal(24 + 8 * IntPtr.Size, Unsafe.SizeOf<LfhSiteOptions>());
        Assert.Equal(24, Unsafe.SizeOf<LfhViewInfo>());
        Assert.Equal(40, Unsafe.SizeOf<LfhAppInfo>());
        Assert.Equal(20, Unsafe.SizeOf<LfhTitleRegion>());
        Assert.Equal(40, Unsafe.SizeOf<LfhWindowState>());
    }

    [Fact]
    public void ASitesPageRunsItsScriptsWithNothingGrantedButWhatTheHostSays()
    {
        string? bridge = Environment.GetEnvironmentVariable("LFH_JSBRIDGE");
        if (Library is null || bridge is null || !File.Exists(bridge))
        {
            return; // scripts/test-host-abi.sh sets LILYFRAME_HOST_LIBRARY and LFH_JSBRIDGE
        }
        string site = Directory.CreateTempSubdirectory("lfh-cs-site-").FullName;
        File.WriteAllText(Path.Combine(site, "index.html"),
            "<!doctype html><html><body><p>p</p><script>document.title = 'ready ' + typeof lilyframe;</script></body></html>");
        File.WriteAllText(Path.Combine(site, "froglet.fletproj"), "capability fs .\ncapability pty\n");
        using (RustHostView view = RustHostView.OpenSite(Library, site, "index.html", 400, 300, bridge))
        {
            Assert.Equal(LfhViewFlags.Site | LfhViewFlags.Scripts, view.Info.Flags);
            Assert.Equal(LfhGrants.None, view.Info.Granted);
            for (int i = 0; i < 50 && view.Title != "ready undefined"; i++)
            {
                Assert.Equal(LfhStatus.Ok, view.Frame(0, 0, 400, 300, 1));
            }
            Assert.Equal("ready undefined", view.Title);
            Assert.Null(view.TakeNavigation());
        }
        using (RustHostView granted = RustHostView.OpenSite(Library, site, "index.html", 400, 300, bridge, $"capability fs {site}\n"))
        {
            Assert.Equal(LfhGrants.Fs, granted.Info.Granted);
        }
        InvalidOperationException refused = Assert.Throws<InvalidOperationException>(
            () => RustHostView.OpenSite(Library, site, "index.html", 400, 300, bridge, "capability fs"));
        Assert.Contains(nameof(LfhStatus.CapabilitiesRefused), refused.Message);
        Directory.Delete(site, true);
    }

    [Fact]
    public void AFilteredFadedBoxComesThroughWhole()
    {
        if (Library is null || Fixtures is null)
        {
            return; // scripts/test-host-abi.sh sets both
        }
        using RustHostView view = new(Library, Path.Combine(Fixtures, "abi2.lfb"));
        Assert.Equal(3u, view.AbiVersion);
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
