using LilyFrame.Layout;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Native;
using LilyFrame.Style.Values;
using LilyFrame.Web;
using LayoutLength = LilyFrame.Layout.Length;

namespace LilyFrame.Tests;

/// <summary>One MOSS stylesheet for every platform: @windows, @macos, @web… blocks, natively and on the web.</summary>
public sealed class MossPlatformTests
{
    private const string Moss = """
        style bar {
            height: 40px
            color: #333333
            :hover { color: #111111 }
            @macos { height: 52px }
            @windows11 {
                height: 48px
                :hover { color: #0078D4 }
            }
            @web { color: #222222 }
        }
        style install { @native { display: none } }
        """;

    private static NativeNode Resolve(string platform)
    {
        Node page = new Node(NodeKind.Box).WithChildren(new Node(NodeKind.Box).WithStyles("bar"),
            new Node(NodeKind.Box).WithStyles("install"));
        MossCompilation moss = NativeStyleResolverTests.Compile(Moss);
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(moss, page, new NativeViewport(800, 600) { Platform = platform });
        Assert.True(tree.IsSuccess, string.Join(Environment.NewLine, tree.Diagnostics));
        return tree.Root!;
    }

    private static Color BarColor(string platform, NativeStates states) =>
        NativeStyleResolver.ResolveStyle(NativeStyleResolverTests.Compile(Moss).Styles, "bar",
            new NativeViewport(800, 600) { Platform = platform }, states).Style!.Text.Color;

    [Fact]
    public void EachPlatformTakesItsBlocksNatively()
    {
        Assert.Equal(LayoutLength.Points(52), Resolve("macos native").Children[0].Style.Layout.Height);
        Assert.Equal(LayoutLength.Points(48), Resolve("windows windows11 native").Children[0].Style.Layout.Height);
        Assert.Equal(LayoutLength.Points(40), Resolve("windows windows10 native").Children[0].Style.Layout.Height);
        Assert.Equal(LayoutLength.Points(40), Resolve("").Children[0].Style.Layout.Height);
        // Shown on the web only: hidden natively.
        Assert.Equal(Display.None, Resolve("linux native").Children[1].Style.Layout.Display);
        Assert.NotEqual(Display.None, Resolve("linux web").Children[1].Style.Layout.Display);
        Assert.Equal(Color.FromRgb(0x22, 0x22, 0x22), Resolve("linux web").Children[0].Style.Text.Color);
    }

    [Fact]
    public void AStateBeatsAPlatformsBaseAndAPlatformsStateBeatsBoth()
    {
        // As the web's cascade has it: [platform] .bar (0,2,0) before .bar:hover (0,2,0); [platform] .bar:hover (0,3,0).
        Assert.Equal(Color.FromRgb(0x11, 0x11, 0x11), BarColor("linux web", NativeStates.Hover));
        Assert.Equal(Color.FromRgb(0x00, 0x78, 0xD4), BarColor("windows windows11 native", NativeStates.Hover));
    }

    [Fact]
    public void OnTheWebThePlatformIsAnAttributeTheRootCarries()
    {
        MossCompilation moss = NativeStyleResolverTests.Compile(Moss);
        string css = AtomicCssEmitter.Emit(moss.Styles).Css;
        Assert.Contains("[data-lily-platform~=macos] .", css);
        Assert.Contains("[data-lily-target=native] .", css);
        // A platform's base comes before the state rules it ties with.
        Assert.True(css.IndexOf("[data-lily-platform~=macos] .", StringComparison.Ordinal)
            < css.IndexOf(":hover", StringComparison.Ordinal));
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box).WithStyles("bar"), moss, new HtmlPageOptions("Platforms"));
        Assert.True(page.IsSuccess, string.Join(Environment.NewLine, page.Diagnostics));
        Assert.Contains("data-lily-platform", page.Html);
        // Without platform blocks, no script.
        HtmlPageResult plain = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box).WithStyles("s"),
            NativeStyleResolverTests.Compile("style s { height: 1px }"), new HtmlPageOptions("Plain"));
        Assert.DoesNotContain("<script", plain.Html);
    }

    [Fact]
    public void APlatformsNameIsNotABreakpoints()
    {
        MossCompilation moss = MossCompiler.Compile("breakpoints {\n    compact: 0px\n    macos: 900px\n}\nstyle s { height: 1px }", "p.moss");
        Assert.Contains(moss.Diagnostics, d => d.Code == "LF1113" && d.Message.Contains("names a platform", StringComparison.Ordinal));
        Assert.True(MossPlatforms.IsPlatform("windows11"));
        Assert.True(MossPlatforms.Matches("windows", "windows windows11 native"));
        Assert.False(MossPlatforms.Matches("macos", "windows windows11 native"));
    }
}
