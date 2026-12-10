using System.Collections.Immutable;
using System.Globalization;
using LilyFrame.Layout;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Core;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Style.Page;
using LilyFrame.UI.Interop;
using Xunit.Abstractions;

namespace LilyFrame.Tests;

/// <summary>
/// The MOSS parity pages laid out by the Rust core through <see cref="NativeCoreBridge"/>: every box the core places
/// is compared with <see cref="LayoutEngine"/>'s on the same resolved tree, and with the box Chromium measured for the
/// emitted page (the expectations of Fixtures/moss-parity.json and flex.json, also in moss-parity.golden.json, which
/// moss-parity-oracle.mjs checks in the browser). Needs LILYFRAME_RUST_UI_LIBRARY.
/// </summary>
public sealed class MossCoreParityTests(ITestOutputHelper output)
{
    // The core and L5 compute the same arithmetic; text widths here are exact binary fractions on both.
    private const double CORE_TO_L5 = 1e-6;

    // Chromium lays out in 1/64 px units.
    private const double CORE_TO_BROWSER = 1.0 / 64;

    // Courier New's advance is 1229 units of a 2048-unit em: the font the text pages record.
    private const double EM_UNITS = 2048;

    /// <summary>
    /// Pages the core cannot lay out as the browser does yet, with the bridge's error: none since document ABI 11
    /// (the nowrap page was refused with LF4101 before).
    /// </summary>
    private static readonly ImmutableSortedDictionary<string, string> NOT_ON_CORE =
        ImmutableSortedDictionary<string, string>.Empty.WithComparers(StringComparer.Ordinal);

    internal static string Library => Environment.GetEnvironmentVariable("LILYFRAME_RUST_UI_LIBRARY")
        ?? throw new InvalidOperationException(
            "Set LILYFRAME_RUST_UI_LIBRARY to the absolute path of a trusted release build of lilyframe_ui.");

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
    public void TheCoreLaysTheMossPageOutAsLayoutEngineAndChromiumDo(string name)
    {
        Comparison comparison = Compare(ParityCases.All.Single(item => item.Name == name));

        Assert.True(comparison.Failures.Count == 0, string.Join("\n", comparison.Failures));
    }

    [Fact]
    public void TheWholeParitySetLandsOnTheBrowsersBoxes()
    {
        List<Comparison> comparisons = ParityCases.All.Select(Compare).ToList();
        int pages = comparisons.Count(item => !item.Skipped);
        int l5Boxes = comparisons.Sum(item => item.L5Boxes);
        int browserBoxes = comparisons.Sum(item => item.BrowserBoxes);
        double l5Error = comparisons.Max(item => item.L5Error);
        double browserError = comparisons.Max(item => item.BrowserError);
        output.WriteLine(string.Create(CultureInfo.InvariantCulture,
            $"core pages {pages} of {comparisons.Count}; vs LayoutEngine {l5Boxes} boxes, max {l5Error}; " +
            $"vs Chromium {browserBoxes} boxes, max {browserError}; " +
            $"not on the core: {string.Join(", ", NOT_ON_CORE.Keys)}"));

        Assert.Empty(comparisons.SelectMany(item => item.Failures));
        Assert.Equal(ParityCases.All.Count - NOT_ON_CORE.Count, pages);
        Assert.True(l5Error <= CORE_TO_L5);
        Assert.True(browserError <= CORE_TO_BROWSER);
    }

    [Fact]
    public void PaintTextAndSemanticsRoundTripThroughTheCore()
    {
        const string moss = """
            style card { direction: column; width: 200px; padding: 4px; gap: 2px; background: #102030;
                border: 2px solid #405060; radius: 4px 6px 8px 10px }
            style label { font-family: "Courier New"; font-size: 20px; line-height: 1.5; color: #aabbcc;
                letter-spacing: 1px }
            style picture { width: 30px; height: 20px }
            """;
        Node page = new Node(NodeKind.Box).WithStyles("card").WithChildren(
            new Node(NodeKind.Paragraph).WithStyles("label").WithProp("text", PropValue.From("Hi")),
            new Node(NodeKind.Link).WithStyles("label").WithProp("href", PropValue.From("/go"))
                .WithProp("text", PropValue.From("Go")).WithProp("label", PropValue.From("Go now")),
            new Node(NodeKind.Image).WithStyles("picture").WithProp("src", PropValue.From("/p.png"))
                .WithProp("alt", PropValue.From("Pic")));
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(MossCompiler.Compile(moss), page,
            new NativeViewport(400, 300));
        Assert.True(tree.IsSuccess, string.Join("\n", tree.Diagnostics));
        using RustUiDocument document = new RustUiDocument(Library);
        using RustTextEngine engine = new RustTextEngine(Library);
        uint font = AddCourier(engine, document, 1229 / EM_UNITS);

        CoreBatch batch = NativeCoreBridge.BuildInsertBatch(tree, new CoreBridgeOptions
        {
            Fonts = ImmutableArray.Create(new CoreFontFace("Courier New", 400, font)),
        });
        Assert.True(batch.IsSuccess, string.Join("\n", batch.Diagnostics));
        CoreDocumentMap map = batch.Apply(document, 0, new FixedMeasurer(new UiSize(30, 20)));

        Assert.Equal(UiDocumentStatus.Ok, map.Status);
        Assert.True(map.TryGetId("$", out UiNodeId card));
        Assert.True(map.TryGetId("$[0]", out UiNodeId paragraph));
        Assert.True(map.TryGetId("$[1]", out UiNodeId link));
        Assert.True(map.TryGetId("$[2]", out UiNodeId image));
        Assert.True(map.TryGetNode(link, out CoreNodeEntry? linkEntry));
        Assert.NotNull(linkEntry?.Node);
        Assert.Equal(NodeKind.Link, linkEntry.Node.Node.Kind);

        UiDisplayList list = new UiDisplayList();
        list.Refresh(document);
        UiPaintCommand[] commands = list.Commands.ToArray();
        UiPaintCommand fill = Assert.Single(commands,
            command => command.Node == card && command.Kind == UiPaintKind.Fill);
        Assert.Equal(0x102030FFu, fill.Rgba);
        Assert.Equal(new UiPaintCorners(4, 6, 8, 10), fill.Radii);
        UiPaintCommand border = Assert.Single(commands,
            command => command.Node == card && command.Kind == UiPaintKind.Border);
        Assert.Equal(0x405060FFu, border.Rgba);
        Assert.Equal(new UiPaintEdges(2, 2, 2, 2), border.Border);
        UiPaintCommand text = Assert.Single(commands,
            command => command.Node == paragraph && command.Kind == UiPaintKind.Text);
        Assert.Equal((0xAABBCCFFu, font, 20f), (text.Rgba, text.Font, text.FontSize));
        UiPaintGlyph[] glyphs = list.GlyphsOf(text).ToArray();
        Assert.Equal(new[] { 'H', 'i' }, glyphs.Select(glyph => (char)glyph.Codepoint));
        // Each glyph advances by Courier New's advance at 20px plus the 1px letter spacing.
        Assert.Equal((1229 / EM_UNITS * 20) + 1, glyphs[1].X - glyphs[0].X, 4);
        Assert.Equal(30, text.Rect.Height, 4);
        Assert.Single(commands, command => command.Node == image && command.Kind == UiPaintKind.Content
            && command.Content == batch.Nodes.Single(entry => entry.Path == "$[2]").ContentKey);

        UiAccessibilityTree access = new UiAccessibilityTree();
        access.Refresh(document);
        UiAccessNode linkNode = Single(access, link);
        Assert.Equal(UiRole.Link, linkNode.Role);
        Assert.True(linkNode.States.HasFlag(UiAccess.Focusable));
        Assert.Equal("Go now", access.NameOf(linkNode));
        Assert.Equal((UiRole.Image, "Pic"), (Single(access, image).Role, access.NameOf(Single(access, image))));
        Assert.Equal(UiRole.Text, Single(access, paragraph).Role);

        // Tab moves focus to the link, the page's only focusable node, as in the browser.
        UiKeyEvent[] events = new UiKeyEvent[8];
        UiNodeId[] paths = new UiNodeId[64];
        Assert.Equal(UiDocumentStatus.Ok, document.DispatchKeys(new[] { UiKeyInput.FocusNext() }, events, paths,
            out _));
        Assert.Equal(link, document.Focused(out _));
    }

    [Fact]
    public void NormalLineHeightReachesTheCoreAsNormal()
    {
        // MOSS `line-height: normal` is the core's LF_UI_LINE_HEIGHT_NORMAL: lines as tall as the font's ascent,
        // descent and line gap at the size, from the metrics the host gave (Courier New's 1705 + 615 units here, at
        // 20px of 2048 units, unrounded: a host rounds them as Chromium does when it measures at the size).
        const string moss = """
            style label { font-family: "Courier New"; font-size: 20px; line-height: normal }
            """;
        Node page = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Paragraph).WithStyles("label").WithProp("text", PropValue.From("Hi")));
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(MossCompiler.Compile(moss), page,
            new NativeViewport(400, 300));
        Assert.True(tree.IsSuccess, string.Join("\n", tree.Diagnostics));
        using RustUiDocument document = new RustUiDocument(Library);
        using RustTextEngine engine = new RustTextEngine(Library);
        uint font = AddCourier(engine, document, 1229 / EM_UNITS);

        CoreBatch batch = NativeCoreBridge.BuildInsertBatch(tree, new CoreBridgeOptions
        {
            Fonts = ImmutableArray.Create(new CoreFontFace("Courier New", 400, font)),
        });
        Assert.True(batch.IsSuccess, string.Join("\n", batch.Diagnostics));
        CoreDocumentMap map = batch.Apply(document, 0, new FixedMeasurer(new UiSize(30, 20)));
        Assert.Equal(UiDocumentStatus.Ok, map.Status);
        Assert.True(map.TryGetId("$[0]", out UiNodeId paragraph));

        UiDisplayList list = new UiDisplayList();
        list.Refresh(document);
        UiPaintCommand text = Assert.Single(list.Commands.ToArray(),
            command => command.Node == paragraph && command.Kind == UiPaintKind.Text);
        Assert.Equal((1705 + 615) * 20 / EM_UNITS, text.Rect.Height, 4);
    }

    private Comparison Compare(ParityCase parityCase)
    {
        Comparison comparison = new Comparison(parityCase.Name);
        MossCompilation compilation = MossCompiler.Compile(parityCase.Moss, parityCase.Name + ".moss");
        NativeViewport viewport = new NativeViewport(parityCase.ViewportWidth, parityCase.ViewportHeight);
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(compilation, parityCase.Root, viewport);
        if (!tree.IsSuccess)
        {
            comparison.Failures.Add($"{parityCase.Name}: {string.Join("; ", tree.Diagnostics)}");
            return comparison;
        }

        using RustUiDocument document = new RustUiDocument(Library);
        using RustTextEngine engine = new RustTextEngine(Library);
        ImmutableArray<CoreFontFace> faces = parityCase.Advance is { } advance
            ? ImmutableArray.Create(new CoreFontFace("Courier New", 400, AddCourier(engine, document, advance)))
            : ImmutableArray<CoreFontFace>.Empty;
        CoreBatch batch = NativeCoreBridge.BuildInsertBatch(tree, new CoreBridgeOptions { Fonts = faces });
        if (NOT_ON_CORE.TryGetValue(parityCase.Name, out string? code))
        {
            comparison.Skipped = true;
            if (batch.IsSuccess || !batch.Diagnostics.Any(diagnostic => diagnostic.Code == code))
            {
                comparison.Failures.Add($"{parityCase.Name}: expected {code}, got " +
                    string.Join("; ", batch.Diagnostics));
            }

            return comparison;
        }

        if (!batch.IsSuccess)
        {
            comparison.Failures.Add($"{parityCase.Name}: {string.Join("; ", batch.Diagnostics)}");
            return comparison;
        }

        CoreDocumentMap map = batch.Apply(document, 0,
            batch.HasMeasuredContent ? new FixedMeasurer(new UiSize(0, 0)) : null);
        if (map.Status != UiDocumentStatus.Ok)
        {
            comparison.Failures.Add($"{parityCase.Name}: the core refused the batch: {map.Status}");
            return comparison;
        }

        UiSceneItem[] scene = new UiSceneItem[batch.Operations.Length];
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene(scene, out UiSceneInfo info));
        Dictionary<UiNodeId, UiSceneItem> items = scene.Take((int)info.ItemCount).ToDictionary(item => item.Id);

        // LayoutEngine on the same resolved tree, its text measured as the core measures it (MonospaceMeasurer
        // follows the same rules; MossLayoutParityTests checks it against Chromium).
        LayoutNode layout = NativeLayoutTree.Build(tree, node => node.Node.TextContent() is { Length: > 0 } text
            ? new MonospaceMeasurer(text, node.Style.Text, parityCase.Advance.GetValueOrDefault())
            : null);
        Dictionary<string, LayoutRect> l5 = new Dictionary<string, LayoutRect>(StringComparer.Ordinal);
        Absolute(LayoutEngine.Calculate(layout, NativeLayoutTree.Constraints(viewport)), 0, 0, l5);

        HashSet<string> compared = new HashSet<string>(StringComparer.Ordinal);
        foreach (CoreNodeEntry entry in batch.Nodes)
        {
            UiSceneItem item = items[map.Ids[entry.Operation]];
            LayoutRect expected = l5[entry.Path];
            Check(comparison, entry.Path + " vs LayoutEngine", [expected.X, expected.Y, expected.Width,
                expected.Height], item, 0, 0, CORE_TO_L5, browser: false);
            if (entry.Node?.Node.GetProp("id") is StringProp id && parityCase.Expected.TryGetValue(id.Value,
                    out double[]? box))
            {
                // Browser boxes are relative to the parent element; the root's to the page.
                int parent = batch.Operations[entry.Operation].Parent.Kind == UiNodeRefKind.Inserted
                    ? (int)batch.Operations[entry.Operation].Parent.Operation
                    : -1;
                UiSceneItem origin = parent <= 0 ? default : items[map.Ids[parent]];
                Check(comparison, id.Value + " vs Chromium", box, item, origin.X, origin.Y, CORE_TO_BROWSER,
                    browser: true);
                compared.Add(id.Value);
            }
        }

        // Every browser box is compared, except inline runs, which have no node in the core.
        foreach (string id in parityCase.Expected.Keys.Where(id => !compared.Contains(id)))
        {
            if (!IsInlineRun(tree.Root!, id))
            {
                comparison.Failures.Add($"{parityCase.Name}/{id}: no core box to compare");
            }
        }

        return comparison;
    }

    private static void Check(Comparison comparison, string where, double[] expected, UiSceneItem item,
        double originX, double originY, double tolerance, bool browser)
    {
        double[] actual = [item.X - originX, item.Y - originY, item.Width, item.Height];
        for (int axis = 0; axis < 4; axis++)
        {
            if (double.IsNaN(expected[axis]))
            {
                continue;
            }

            double error = Math.Abs(expected[axis] - actual[axis]);
            if (browser)
            {
                comparison.BrowserError = Math.Max(comparison.BrowserError, error);
            }
            else
            {
                comparison.L5Error = Math.Max(comparison.L5Error, error);
            }

            if (error > tolerance)
            {
                comparison.Failures.Add(string.Create(CultureInfo.InvariantCulture,
                    $"{comparison.Name}/{where}[{axis}]: expected {expected[axis]}, core {actual[axis]}"));
            }
        }

        if (browser)
        {
            comparison.BrowserBoxes++;
        }
        else
        {
            comparison.L5Boxes++;
        }
    }

    private static void Absolute(LayoutBox box, double x, double y, Dictionary<string, LayoutRect> boxes)
    {
        LayoutRect rect = box.Bounds with { X = x + box.Bounds.X, Y = y + box.Bounds.Y };
        boxes[box.Node.Id!] = rect;
        foreach (LayoutBox child in box.Children)
        {
            Absolute(child, rect.X, rect.Y, boxes);
        }
    }

    private static bool IsInlineRun(NativeNode node, string id) =>
        (node.Role == NodeRole.InlineRun && node.Node.GetProp("id") is StringProp own && own.Value == id)
        || node.Children.Any(child => IsInlineRun(child, id));

    /// <summary>A monospace font whose every printable ASCII glyph advances <paramref name="advance"/> em.</summary>
    internal static uint AddCourier(RustTextEngine engine, RustUiDocument document, double advance)
    {
        UiGlyphAdvance[] glyphs = Enumerable.Range(32, 95)
            .Select(codepoint => new UiGlyphAdvance((uint)codepoint, advance * EM_UNITS)).ToArray();
        Assert.Equal(UiTextStatus.Ok, engine.CreateFont(
            new UiFontMetrics(EM_UNITS, 1705, -615, 0, advance * EM_UNITS), glyphs, out RustTextFont? font));
        Assert.NotNull(font);
        Assert.Equal(UiDocumentStatus.Ok, document.AddFont(font, out uint number));
        return number;
    }

    private static UiAccessNode Single(UiAccessibilityTree tree, UiNodeId id)
    {
        foreach (UiAccessNode node in tree.Nodes)
        {
            if (node.Node == id)
            {
                return node;
            }
        }

        throw new Xunit.Sdk.XunitException($"{id} is not in the accessibility tree");
    }

    private sealed class Comparison(string name)
    {
        public string Name { get; } = name;

        public List<string> Failures { get; } = new List<string>();

        public bool Skipped { get; set; }

        public int L5Boxes { get; set; }

        public int BrowserBoxes { get; set; }

        public double L5Error { get; set; }

        public double BrowserError { get; set; }
    }

    private sealed class FixedMeasurer(UiSize size) : IUiMeasurer
    {
        public UiSize Measure(in UiMeasureRequest request) => size;
    }
}
