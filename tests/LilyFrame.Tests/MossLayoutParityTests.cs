using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using LilyFrame.Layout;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Web;

namespace LilyFrame.Tests;

/// <summary>
/// One .moss source, two targets, one geometry. Each case is laid out natively (MOSS → <see cref="LayoutStyle"/> →
/// <see cref="LayoutEngine"/>) and compared with boxes measured in Chromium. The cases are the shared flex.json
/// fixtures that MOSS can express (their boxes were checked in Chromium with plain flex divs) and
/// Fixtures/moss-parity.json (units, breakpoints, page box, user-agent resets, ellipsis, start/end, block). The
/// emitted pages are kept as a golden file, Fixtures/moss-parity.golden.json, that
/// <c>tests/LilyFrame.Tests/moss-parity-oracle.mjs</c> loads in Chromium to check the same boxes on the web.
/// </summary>
public sealed class MossLayoutParityTests
{
    // Chromium lays out in 1/64 px units; native layout is exact.
    private const double TOLERANCE = 1.0 / 64;

    private const string GOLDEN = "moss-parity.golden.json";

    public static TheoryData<string> CaseNames()
    {
        TheoryData<string> data = new TheoryData<string>();
        foreach (ParityCase parityCase in ParityCases.All)
        {
            data.Add(parityCase.Name);
        }

        return data;
    }

    [Theory]
    [MemberData(nameof(CaseNames))]
    public void NativeLayoutOfTheMossPageMatchesTheBrowserBoxes(string name)
    {
        ParityCase parityCase = ParityCases.All.Single(item => item.Name == name);
        MossCompilation compilation = MossCompiler.Compile(parityCase.Moss, name + ".moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        NativeViewport viewport = new NativeViewport(parityCase.ViewportWidth, parityCase.ViewportHeight);

        NativeStyleTree tree = NativeStyleResolver.ResolveTree(compilation, parityCase.Root, viewport);

        Assert.True(tree.IsSuccess, string.Join("\n", tree.Diagnostics));
        // The test plays the host: text blocks are measured in a monospace font whose advance (in em) the fixture
        // records, as the browser renders it. Without a recorded advance, a page must not contain text.
        LayoutNode layout = NativeLayoutTree.Build(tree, node =>
        {
            string text = node.Node.TextContent();
            if (text.Length == 0)
            {
                return null;
            }

            Assert.True(parityCase.Advance.HasValue, $"{name}: text needs a recorded font advance");
            return new MonospaceMeasurer(text, node.Style.Text, parityCase.Advance.GetValueOrDefault());
        });
        LayoutBox page = LayoutEngine.Calculate(layout, NativeLayoutTree.Constraints(viewport));
        Dictionary<string, LayoutRect> boxes = new Dictionary<string, LayoutRect>(StringComparer.Ordinal);
        Collect(page.Children.Single(), tree.Root!, boxes, parityCase.Advance);
        Assert.Equal(parityCase.Expected.Keys.Order(StringComparer.Ordinal), boxes.Keys.Order(StringComparer.Ordinal));
        foreach ((string id, double[] expected) in parityCase.Expected)
        {
            LayoutRect actual = boxes[id];
            double[] values = { actual.X, actual.Y, actual.Width, actual.Height };
            for (int index = 0; index < 4; index++)
            {
                // NaN: an axis the browser box does not share with native layout (the height of an inline run is
                // its font's content area, not a layout box).
                Assert.True(double.IsNaN(expected[index]) || Math.Abs(expected[index] - values[index]) <= TOLERANCE,
                    $"{name}/{id}[{index}]: browser {expected[index]}, native {values[index]}");
            }
        }
    }

    [Fact]
    public void TheFlexFixturesMossCanExpressAreAllConverted()
    {
        // 43 shared fixtures (the layout conformance and positioning steps added margin collapsing, static positions,
        // aspect ratios, block align-content and indefinite flexed heights; 58c6b7b the two height limits that drop the
        // last bottom margin; 66056803, b4b2ec64 and 60606223 the automatic heights of columns): 24 use only MOSS
        // properties, among them the two margin-collapse fixtures, the flexed column of indefinite height, the two
        // height limits, the percentage basis and the wrapped lines of a column of automatic height; the others need
        // align-content, box-sizing, aspect-ratio, insets/positioning or order, which MOSS does not express natively.
        Assert.Equal(24, ParityCases.All.Count(item => item.Source == "flex.json"));
        Assert.Equal(19, ParityCases.SkippedFlexFixtures.Count);
        Assert.Contains(ParityCases.All, item => item.Name == "flex: block stacking with margin collapse");
        Assert.Contains(ParityCases.All,
            item => item.Name == "flex: block margins collapse through a parent and an empty box");
        Assert.DoesNotContain(ParityCases.SkippedFlexFixtures, item => item.Contains("`overflow`",
            StringComparison.Ordinal));
    }

    [Fact]
    public void GoldenPagesAreTheEmitterOutput()
    {
        JsonArray pages = new JsonArray();
        foreach (ParityCase parityCase in ParityCases.All)
        {
            MossCompilation compilation = MossCompiler.Compile(parityCase.Moss, parityCase.Name + ".moss");
            HtmlPageResult page = StaticHtmlEmitter.EmitPage(parityCase.Root, compilation,
                new HtmlPageOptions(parityCase.Name));
            Assert.True(page.IsSuccess, string.Join("\n", page.Diagnostics));
            JsonObject expected = new JsonObject();
            foreach ((string id, double[] box) in parityCase.Expected.OrderBy(pair => pair.Key, StringComparer.Ordinal))
            {
                expected[id] = new JsonArray(box.Select(value =>
                    double.IsNaN(value) ? null : (JsonNode)JsonValue.Create(value)).ToArray());
            }

            pages.Add(new JsonObject
            {
                ["name"] = parityCase.Name,
                ["source"] = parityCase.Source,
                ["viewport"] = new JsonArray(parityCase.ViewportWidth, parityCase.ViewportHeight),
                ["stylesheet"] = page.StylesheetHref,
                ["html"] = page.Html,
                ["css"] = page.Css,
                ["expected"] = expected,
            });
        }

        string actual = pages.ToJsonString(new JsonSerializerOptions
        {
            WriteIndented = true,
            Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        }).Replace("\r\n", "\n", StringComparison.Ordinal) + "\n";
        string path = Path.Combine(FixtureSourceDirectory(), GOLDEN);
        if (Environment.GetEnvironmentVariable("LILYFRAME_UPDATE_GOLDENS") == "1")
        {
            File.WriteAllText(path, actual, new UTF8Encoding(false));
        }

        string golden = File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal);
        Assert.True(golden == actual,
            $"{GOLDEN} is stale; regenerate it with LILYFRAME_UPDATE_GOLDENS=1, review the diff, and re-run " +
            "moss-parity-oracle.mjs in Chromium.");
    }

    private static void Collect(LayoutBox box, NativeNode node, Dictionary<string, LayoutRect> boxes,
        double? advance)
    {
        Assert.Equal(node.Path, box.Node.Id);
        if (node.Node.GetProp("id") is StringProp id)
        {
            boxes[id.Value] = box.Bounds;
        }

        NativeNode[] laidOut = node.Children.Where(child => child.Role != Style.Page.NodeRole.InlineRun).ToArray();
        Assert.Equal(laidOut.Length, box.Children.Count);
        for (int index = 0; index < laidOut.Length; index++)
        {
            Collect(box.Children[index], laidOut[index], boxes, advance);
        }

        // A text block holding exactly one run on one line: the host places the run by the block's text-align
        // (inherited, as CSS inherits it) within the content box. Only x and width are compared.
        NativeNode[] runs = node.Children.Where(child => child.Role == Style.Page.NodeRole.InlineRun).ToArray();
        if (runs.Length == 1 && runs[0].Node.GetProp("id") is StringProp runId && advance is { } em)
        {
            double width = new MonospaceMeasurer(runs[0].Node.TextContent(), runs[0].Style.Text, em).FullWidth;
            LayoutRect content = box.ContentBounds;
            double free = content.Width - width;
            double offset = node.Style.Text.Align switch
            {
                NativeTextAlign.Center => free / 2,
                NativeTextAlign.Right => free,
                _ => 0,
            };
            boxes[runId.Value] = new LayoutRect(content.X + offset, double.NaN, width, double.NaN);
        }
    }

    internal static string FixtureSourceDirectory()
    {
        DirectoryInfo? directory = new DirectoryInfo(AppContext.BaseDirectory);
        while (directory is not null && !File.Exists(Path.Combine(directory.FullName, "LilyFrame.sln")))
        {
            directory = directory.Parent;
        }

        Assert.NotNull(directory);
        return Path.Combine(directory.FullName, "tests", "LilyFrame.Tests", "Fixtures");
    }
}
