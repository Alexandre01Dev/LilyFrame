using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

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
        // H4.4
        Assert.Equal(16 + 5 * IntPtr.Size + 48, Unsafe.SizeOf<LfhFrame>());
        Assert.Equal(16 + 5 * IntPtr.Size + 40, (int)Marshal.OffsetOf<LfhFrame>(nameof(LfhFrame.Picture)));
        Assert.Equal(32, Unsafe.SizeOf<LfhEvent>());
        Assert.Equal(36, Unsafe.SizeOf<LfhGlyph>());
        Assert.Equal(40, Unsafe.SizeOf<LfhGlyphVariant>());
        Assert.Equal(8 + 7 * IntPtr.Size, Unsafe.SizeOf<RustHostView.EngineTable>());
        Assert.Equal(8 + 8 * IntPtr.Size, (int)Marshal.OffsetOf<RustHostView.HostTable>(nameof(RustHostView.HostTable.GlyphVariant)));
    }

    /// <summary>A host that counts the glyphs it is asked for (each a box of the size's proportions).</summary>
    private sealed class CountingHost(bool variants = false) : ILfhHost
    {
        public int Glyphs;
        public string? Clipboard;
        public readonly List<(float Size, int Quarter, bool Gray)> Variants = [];

        public LfhHostFlags Flags => LfhHostFlags.None;

        public bool GlyphVariant(string fontFile, float size, uint codepoint, int quarter, bool grayscale, out LfhGlyph glyph, out LfhGlyphFlags flags)
        {
            flags = LfhGlyphFlags.QuarterPens | LfhGlyphFlags.Corrected;
            glyph = default;
            if (!variants)
            {
                return false;
            }
            Glyphs++;
            Variants.Add((size, quarter, grayscale));
            glyph = new LfhGlyph { Texture = grayscale ? 8u : 7u, Width = size * 0.5f, Height = size * 0.7f, BearingY = size * 0.7f };
            return true;
        }

        public bool Glyph(string fontFile, int size, uint codepoint, out LfhGlyph glyph)
        {
            Glyphs++;
            glyph = new LfhGlyph { Texture = 7, Width = size * 0.5f, Height = size * 0.7f, BearingY = size * 0.7f };
            return true;
        }

        public uint Texture(string key, int width, int height, ReadOnlySpan<byte> rgba) => 1;

        public bool TextureIsColor(uint texture) => false;

        public void ClipboardSet(string text) => Clipboard = text;

        public string? ClipboardGet() => Clipboard;
    }

    private static string Site(string name, string page)
    {
        string site = Directory.CreateTempSubdirectory("lfh-cs-" + name + "-").FullName;
        File.WriteAllText(Path.Combine(site, "index.html"), page);
        return site;
    }

    /// <summary>
    /// H4.4: a frame in one call holds the tables the per-table calls read, its glyphs asked of the host once each (none
    /// on the frames after, again once forgotten).
    /// </summary>
    [Fact]
    public void AFrameInOneCallAsksTheHostForEachGlyphOnce()
    {
        if (Library is null)
        {
            return; // scripts/test-host-abi.sh sets LILYFRAME_HOST_LIBRARY
        }
        string site = Site("render", "<!doctype html><html><body><p style='opacity:.5'>Hello glyphs</p><div style='transform:rotate(5deg);width:40px;height:40px;background:red'></div></body></html>");
        CountingHost host = new(variants: true);
        RustHostView view = RustHostView.OpenSite(Library, site, "index.html", 400, 300);
        try
        {
            view.SetHost(host);
            Assert.Equal(LfhStatus.Ok, view.Render(0, 0, 400, 300, 1));
            LfhFrame frame = view.LastFrame;
            Assert.Equal(LfhStatus.Ok, frame.Status);
            Assert.Equal((int)frame.ItemCount, view.Items.Length);
            Assert.Equal((int)frame.MatrixCount, view.Matrices.Length);
            Assert.True(frame.MatrixCount > 0 && frame.ItemCount > 0);
            int glyphs = 0;
            foreach (LfhDrawItem item in view.Items)
            {
                glyphs += item.Kind == LfhItemKind.Glyph ? 1 : 0;
            }
            Assert.True(glyphs >= 11, $"{glyphs} glyphs drawn");
            int asked = host.Glyphs;
            Assert.InRange(asked, 1, 4 * glyphs); // at most a variant a pen's quarter
            for (int i = 0; i < 5; i++)
            {
                Assert.Equal(LfhStatus.Ok, view.Render(0, 0, 400, 300, 1));
                Assert.Equal(frame.Picture, view.LastFrame.Picture);
            }
            Assert.Equal(asked, host.Glyphs);
            Assert.Equal(LfhStatus.Ok, view.ForgetGlyphs());
            Assert.Equal(LfhStatus.Ok, view.Render(0, 0, 400, 300, 1));
            Assert.Equal(2 * asked, host.Glyphs);
            // The per-table frame reads the same list.
            Assert.Equal(LfhStatus.Ok, view.Frame(0, 0, 400, 300, 1));
            Assert.Equal((int)frame.ItemCount, view.Items.Length);
        }
        finally
        {
            view.Dispose();
        }
        Assert.Throws<ObjectDisposedException>(() => view.Items.Length);
        Directory.Delete(site, true);
    }

    /// <summary>H4.4: a host's glyph variants, at the page's fractional size and a pen's quarter, each asked once.</summary>
    [Fact]
    public void AHostsGlyphVariantsAreAskedAtThePagesSize()
    {
        if (Library is null)
        {
            return;
        }
        string site = Site("variants", "<!doctype html><html><body style='margin:0;font-family:Arial'><p style='font-size:13.333px'>abba abba</p><p style='filter:blur(1px)'>bb</p></body></html>");
        CountingHost host = new(variants: true);
        using (RustHostView view = RustHostView.OpenSite(Library, site, "index.html", 400, 300))
        {
            view.SetHost(host);
            Assert.Equal(LfhStatus.Ok, view.Render(0, 0, 400, 300, 1));
            Assert.Contains(host.Variants, v => MathF.Abs(v.Size - 13.33f) < 0.01f);
            Assert.Contains(host.Variants, v => v.Quarter != 0);
            Assert.Contains(host.Variants, v => v.Gray);
            int asked = host.Glyphs;
            int drawn = 0;
            foreach (LfhDrawItem item in view.Items)
            {
                if (item.Kind == LfhItemKind.Glyph)
                {
                    Assert.Equal(MathF.Round(item.Rect.X), item.Rect.X);
                    drawn++;
                }
            }
            Assert.True(drawn >= 10);
            Assert.Equal(LfhStatus.Ok, view.Render(0, 0, 400, 300, 1));
            Assert.Equal(asked, host.Glyphs);
        }
        Directory.Delete(site, true);
    }

    /// <summary>H4.4: a batch of input in one call, in order; a batch holding an event that is not one is refused whole.</summary>
    [Fact]
    public void ABatchOfInputIsOneCall()
    {
        string? bridge = Environment.GetEnvironmentVariable("LFH_JSBRIDGE");
        if (Library is null || bridge is null || !File.Exists(bridge))
        {
            return;
        }
        string site = Site("events", """
            <!doctype html><html><body style="margin:0">
            <button id=b style="position:absolute;left:10px;top:10px;width:100px;height:40px">go</button>
            <script>
            const log = [];
            document.getElementById('b').addEventListener('click', () => { log.push('click'); document.title = log.join(','); });
            addEventListener('keydown', (e) => { if (e.key === 'q') { log.push('q'); document.title = log.join(','); e.preventDefault(); } });
            document.title = 'ready';
            </script></body></html>
            """);
        using (RustHostView view = RustHostView.OpenSite(Library, site, "index.html", 400, 300, bridge))
        {
            view.SetHost(new CountingHost(variants: true));
            for (int i = 0; i < 50 && view.Title != "ready"; i++)
            {
                Assert.Equal(LfhStatus.Ok, view.Render(0, 0, 400, 300, 1));
            }
            Assert.Equal("ready", view.Title);
            LfhEvent[] batch =
            [
                LfhEvent.Pointer(1, 60, 30),
                LfhEvent.Pointer(2, 60, 30),
                LfhEvent.Pointer(3, 60, 30),
                LfhEvent.Key(81, 1, 0, 'q'),
                LfhEvent.Text('q'),
                LfhEvent.Key(87, 1, 0, 'w'),
            ];
            LfhEvent[] bad = (LfhEvent[])batch.Clone();
            bad[2].Kind = (LfhEventKind)99;
            Assert.Equal(LfhStatus.InvalidArgument, view.Events(bad));
            Assert.Throws<ArgumentException>(() => view.Events(batch, new byte[2]));
            byte[] taken = new byte[batch.Length];
            Assert.Equal(LfhStatus.Ok, view.Events(batch, taken));
            Assert.Equal(new byte[] { 0, 0, 0, 1, 0, 0 }, taken);
            for (int i = 0; i < 30 && view.Title != "click,q"; i++)
            {
                Assert.Equal(LfhStatus.Ok, view.Render(0, 0, 400, 300, 1));
            }
            Assert.Equal("click,q", view.Title);
        }
        Directory.Delete(site, true);
    }

    /// <summary>
    /// H4.7's contract for games, the managed side: a frame of a HUD of 500 elements is two calls (its input, its frame)
    /// and allocates nothing once its glyphs are known.
    /// </summary>
    [Fact]
    public void AFrameAtRestAllocatesNothing()
    {
        if (Library is null)
        {
            return;
        }
        System.Text.StringBuilder page = new("<!doctype html><html><body style='margin:0'>");
        for (int i = 0; i < 500; i++)
        {
            page.Append($"<div style='position:absolute;left:{i % 25 * 64}px;top:{i / 25 * 22}px;width:60px;height:18px;background:#{0x203040 + i * 97:x6};font:12px sans-serif'>{i}</div>");
        }
        string site = Site("hud", page.Append("</body></html>").ToString());
        CountingHost host = new(variants: true);
        using (RustHostView view = RustHostView.OpenSite(Library, site, "index.html", 1600, 500))
        {
            view.SetHost(host);
            Span<LfhEvent> input = stackalloc LfhEvent[1];
            for (int i = 0; i < 20; i++)
            {
                input[0] = LfhEvent.Pointer(1, 5 + i % 2, 5);
                Assert.Equal(LfhStatus.Ok, view.Events(input));
                Assert.Equal(LfhStatus.Ok, view.Render(0, 0, 1600, 500, 1));
            }
            Assert.True(view.LastFrame.ItemCount >= 500);
            int asked = host.Glyphs;
            long items = 0;
            System.Diagnostics.Stopwatch clock = new();
            long before = GC.GetAllocatedBytesForCurrentThread();
            clock.Start();
            for (int i = 0; i < 200; i++)
            {
                input[0] = LfhEvent.Pointer(1, 5 + i % 2, 5);
                view.Events(input);
                view.Render(0, 0, 1600, 500, 1);
                foreach (ref readonly LfhDrawItem item in view.Items)
                {
                    items += item.Kind == LfhItemKind.Rect ? 1 : 0;
                }
            }
            clock.Stop();
            long allocated = GC.GetAllocatedBytesForCurrentThread() - before;
            Assert.Equal(0, allocated);
            Assert.Equal(asked, host.Glyphs);
            Assert.True(items >= 200 * 500, $"{items} rects");
            Console.WriteLine($"HUD of 500: {clock.Elapsed.TotalMilliseconds * 1000 / 200:F1} us a frame (events + render), {allocated} bytes");
        }
        Directory.Delete(site, true);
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
