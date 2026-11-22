using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using LilyFrame.Layout;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Style.Values;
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
        // 36 shared fixtures (the layout conformance and positioning steps added margin collapsing, static positions,
        // aspect ratios and block align-content): 19 use only MOSS properties, among them the two margin-collapse
        // fixtures; the others need align-content, box-sizing, aspect-ratio, insets/positioning or order, which MOSS
        // does not express natively.
        Assert.Equal(19, ParityCases.All.Count(item => item.Source == "flex.json"));
        Assert.Equal(17, ParityCases.SkippedFlexFixtures.Count);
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

internal sealed record ParityCase(string Name, string Source, double ViewportWidth, double ViewportHeight,
    string Moss, Node Root, IReadOnlyDictionary<string, double[]> Expected, double? Advance = null);

/// <summary>
/// The host's text measurement for the parity pages: a monospace font of a known advance (em), letter spacing after
/// every character as browsers add it, greedy line breaking at spaces unless the node does not wrap
/// (<see cref="NativeTextStyle.NoWrap"/>), and lines of <see cref="NativeTextStyle.LineHeightPoints"/>.
/// </summary>
internal sealed class MonospaceMeasurer(string text, NativeTextStyle style, double advance) : IContentMeasurer
{
    private double Character => (advance * style.FontSize) + style.LetterSpacing;

    public double FullWidth => text.Length * Character;

    public LayoutSize Measure(MeasureRequest request)
    {
        string[] words = text.Split(' ');
        double limit = request.Width.Mode switch
        {
            MeasureMode.Exactly or MeasureMode.AtMost => request.Width.Size,
            MeasureMode.MinContent => 0,
            _ => double.PositiveInfinity,
        };
        List<int> lines = new List<int>();
        int current = -1;
        foreach (string word in words)
        {
            int candidate = current < 0 ? word.Length : current + 1 + word.Length;
            if (current >= 0 && !style.NoWrap && candidate * Character > limit + 1e-9)
            {
                lines.Add(current);
                current = word.Length;
            }
            else
            {
                current = candidate;
            }
        }

        lines.Add(current);
        double width = lines.Max() * Character;
        return new LayoutSize(width, lines.Count * style.LineHeightPoints);
    }
}

/// <summary>Loads the parity cases: converted flex.json fixtures, then Fixtures/moss-parity.json.</summary>
internal static class ParityCases
{
    private static readonly Lazy<(IReadOnlyList<ParityCase> Cases, IReadOnlyList<string> Skipped)> LOADED =
        new Lazy<(IReadOnlyList<ParityCase>, IReadOnlyList<string>)>(Load);

    public static IReadOnlyList<ParityCase> All => LOADED.Value.Cases;

    public static IReadOnlyList<string> SkippedFlexFixtures => LOADED.Value.Skipped;

    private static (IReadOnlyList<ParityCase>, IReadOnlyList<string>) Load()
    {
        List<ParityCase> cases = new List<ParityCase>();
        List<string> skipped = new List<string>();
        string fixtures = Path.Combine(AppContext.BaseDirectory, "Fixtures");
        using (JsonDocument flex = JsonDocument.Parse(File.ReadAllText(Path.Combine(fixtures, "flex.json"))))
        {
            foreach (JsonElement fixture in flex.RootElement.EnumerateArray())
            {
                string name = fixture.GetProperty("name").GetString()!;
                if (fixture.TryGetProperty("oracle", out JsonElement oracle) && !oracle.GetBoolean())
                {
                    skipped.Add(name + ": oracle false");
                    continue;
                }

                StringBuilder moss = new StringBuilder();
                string? reason = null;
                Node root = FlexNode(fixture.GetProperty("tree"), moss, ref reason);
                if (reason is not null)
                {
                    skipped.Add(name + ": " + reason);
                    continue;
                }

                cases.Add(new ParityCase("flex: " + name, "flex.json", 1000, 800, moss.ToString(), root,
                    Expected(fixture.GetProperty("expected"))));
            }
        }

        using (JsonDocument parity = JsonDocument.Parse(File.ReadAllText(Path.Combine(fixtures,
                   "moss-parity.json"))))
        {
            foreach (JsonElement item in parity.RootElement.EnumerateArray())
            {
                string moss = item.GetProperty("moss").GetString()!;
                HashSet<string> styles = MossCompiler.Compile(moss).Styles.Styles.Select(style => style.Name)
                    .ToHashSet(StringComparer.Ordinal);
                JsonElement viewport = item.GetProperty("viewport");
                cases.Add(new ParityCase(item.GetProperty("name").GetString()!, "moss-parity.json",
                    viewport[0].GetDouble(), viewport[1].GetDouble(), moss,
                    ParityNode(item.GetProperty("tree"), styles), Expected(item.GetProperty("expected")),
                    item.TryGetProperty("advance", out JsonElement advance) ? advance.GetDouble() : null));
            }
        }

        return (cases, skipped);
    }

    private static Dictionary<string, double[]> Expected(JsonElement expected) =>
        expected.EnumerateObject().ToDictionary(property => property.Name,
            property => property.Value.EnumerateArray()
                .Select(value => value.ValueKind == JsonValueKind.Null ? double.NaN : value.GetDouble()).ToArray(),
            StringComparer.Ordinal);

    private static Node ParityNode(JsonElement element, HashSet<string> styles)
    {
        string id = element.GetProperty("id").GetString()!;
        NodeKind kind = element.TryGetProperty("kind", out JsonElement kindElement)
            ? Enum.Parse<NodeKind>(kindElement.GetString()!)
            : NodeKind.Box;
        Node node = new Node(kind).WithProp("id", PropValue.From(id));
        if (kind == NodeKind.Image)
        {
            node = node.WithProp("src", PropValue.From("/pixel.png")).WithProp("decorative", PropValue.From(true));
        }

        if (element.TryGetProperty("text", out JsonElement text))
        {
            node = node.WithProp("text", PropValue.From(text.GetString()!));
        }

        string style = element.TryGetProperty("style", out JsonElement styleElement)
            ? styleElement.GetString()!
            : id;
        if (styles.Contains(style))
        {
            node = node.WithStyles(style);
        }

        Node[] children = element.TryGetProperty("children", out JsonElement childElements)
            ? childElements.EnumerateArray().Select(child => ParityNode(child, styles)).ToArray()
            : Array.Empty<Node>();
        return children.Length == 0 ? node : node.WithChildren(children);
    }

    // flex.json style keys (LayoutStyle names) → MOSS declarations. Anything else makes the fixture inexpressible.
    private static Node FlexNode(JsonElement element, StringBuilder moss, ref string? reason)
    {
        string id = element.GetProperty("id").GetString()!;
        List<string> declarations = new List<string>();
        string rowGap = "0";
        string columnGap = "0";
        bool hasGap = false;
        foreach (JsonProperty property in element.GetProperty("style").EnumerateObject())
        {
            string? declaration = property.Name switch
            {
                "width" or "height" or "minWidth" or "minHeight" or "maxWidth" or "maxHeight" or "basis" =>
                    $"{PropertyName(property.Name)}: {Length(property.Value)}",
                "grow" or "shrink" => $"{property.Name}: {Number(property.Value.GetDouble())}",
                "direction" or "wrap" or "display" or "overflow" =>
                    $"{property.Name}: {property.Value.GetString()}",
                "justifyContent" => $"justify: {property.Value.GetString()}",
                "alignItems" => $"align: {property.Value.GetString()}",
                "alignSelf" => $"align-self: {property.Value.GetString()}",
                "padding" or "margin" => $"{property.Name}: {Edges(property.Value)}",
                "border" => Border(property.Value),
                "rowGap" or "columnGap" => "",
                _ => null,
            };
            if (declaration is null)
            {
                reason ??= $"`{property.Name}` is not a MOSS property";
                continue;
            }

            if (property.Name == "rowGap")
            {
                rowGap = Length(property.Value);
                hasGap = true;
            }
            else if (property.Name == "columnGap")
            {
                columnGap = Length(property.Value);
                hasGap = true;
            }
            else
            {
                declarations.Add(declaration);
            }
        }

        if (hasGap)
        {
            declarations.Add($"gap: {rowGap} {columnGap}");
        }

        Node node = new Node(NodeKind.Box).WithProp("id", PropValue.From(id));
        if (declarations.Count != 0)
        {
            moss.Append("style ").Append(id).Append(" { ").Append(string.Join("; ", declarations)).Append(" }\n");
            node = node.WithStyles(id);
        }

        List<Node> children = new List<Node>();
        if (element.TryGetProperty("children", out JsonElement childElements))
        {
            foreach (JsonElement child in childElements.EnumerateArray())
            {
                children.Add(FlexNode(child, moss, ref reason));
            }
        }

        return children.Count == 0 ? node : node.WithChildren(children.ToArray());
    }

    private static string PropertyName(string name) => Style.Properties.PropertyRegistry.ToKebab(name);

    private static string Number(double value) => CssNumber.Format(value);

    private static string Length(JsonElement value) => value.ValueKind == JsonValueKind.Number
        ? value.GetDouble() == 0 ? "0" : Number(value.GetDouble()) + "px"
        : value.GetString()!;

    private static string Edges(JsonElement value)
    {
        if (value.ValueKind != JsonValueKind.Object)
        {
            return Length(value);
        }

        string Edge(string name) => value.TryGetProperty(name, out JsonElement edge) ? Length(edge) : "0";
        return $"{Edge("top")} {Edge("right")} {Edge("bottom")} {Edge("left")}";
    }

    private static string? Border(JsonElement value)
    {
        double[] widths = value.ValueKind == JsonValueKind.Object
            ? new[] { "left", "top", "right", "bottom" }
                .Select(edge => value.TryGetProperty(edge, out JsonElement width) ? width.GetDouble() : 0).ToArray()
            : new[] { value.GetDouble() };
        return widths.Distinct().Count() == 1
            ? $"border: {Number(widths[0])}px solid #000000"
            : null;
    }
}
