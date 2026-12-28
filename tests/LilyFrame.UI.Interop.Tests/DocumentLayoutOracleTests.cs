using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization;

using LilyFrame.Layout;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>
/// The retained document against the actual L5 engine: every shared <c>flex.json</c> fixture goes through the C#
/// style record and the document ABI, and the committed scene must match <see cref="LayoutEngine"/> on the same
/// tree. Seeded batches check definite flex boxes against L5, and the full style set against a fresh tree.
/// </summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class DocumentLayoutOracleTests
{
    private const double ORACLE_TOLERANCE = 0.00001; // Same absolute tolerance as the L5 fixture tests.
    private static readonly JsonSerializerOptions OPTIONS = CreateOptions();

    public static TheoryData<string> FixtureNames()
    {
        TheoryData<string> names = new();
        foreach (Fixture fixture in ReadFixtures())
        {
            names.Add(fixture.Name);
        }
        return names;
    }

    [Fact]
    public void StyleEnumerationsListTheLayoutMembersInDeclarationOrder()
    {
        // The inline displays (document ABI 13) and the table ones (15) come after LilyFrame.Layout's.
        // The grid displays (document ABI 16), `contents` (22) and the math ones (42) too.
        AssertSameMembers<Display, UiDisplay>(uiOnly: 18);
        AssertSameMembers<FlexDirection, UiFlexDirection>();
        // Balance (document ABI 33) and BalanceReverse (52) are the UI's only.
        AssertSameMembers<FlexWrap, UiFlexWrap>(uiOnly: 2);
        // Stretch (document ABI 16), Baseline, LastBaseline and the Safe flag (48) are the UI's only.
        AssertSameMembers<JustifyContent, UiJustifyContent>(uiOnly: 4);
        // Normal (document ABI 24), LastBaseline (28) and the Safe flag (48) are the UI's only.
        AssertSameMembers<Align, UiAlign>(uiOnly: 3);
        // The UI adds Baseline, LastBaseline, Safe (document ABI 48) and Unsafe (52).
        AssertSameMembers<AlignContent, UiAlignContent>(uiOnly: 4);
        Assert.Equal(0x200u, (uint)UiAlignContent.Unsafe);
        // Fixed (document ABI 19) is the UI's only.
        AssertSameMembers<Position, UiPosition>(uiOnly: 2);
        AssertSameMembers<Overflow, UiOverflow>();
        AssertSameMembers<BoxSizing, UiBoxSizing>();
        // The UI adds size keywords (23), calc() (41), min/max/clamp (51) and calc-size() (52).
        AssertSameMembers<LengthUnit, UiLengthUnit>(uiOnly: 9);
        Assert.Equal(11u, (uint)UiLengthUnit.Size);
        AssertSameMembers<MeasureMode, UiMeasureMode>();
        Assert.Equal(ToUi(new LayoutStyle(), 0), UiStyle.Initial);
    }

    [Theory]
    [MemberData(nameof(FixtureNames))]
    public void SharedFixtureLaysOutThroughTheDocumentLikeL5(string name)
    {
        Fixture fixture = ReadFixtures().Single(candidate => candidate.Name == name);
        Assert.Equal(default, fixture.Available); // The document lays its root out with no available size.
        List<(int Parent, string Id, LayoutStyle Style)> nodes = [];
        Flatten(fixture.Tree, -1, nodes);
        LayoutRect[] l5 = Absolute(LayoutEngine.Calculate(fixture.Tree.Build())).ToArray();
        Assert.Equal(nodes.Count, l5.Length);

        using RustUiDocument document = new(RustUiDocumentTests.Library);
        UiOperation[] operations = nodes.Select((node, index) => UiOperation.Insert(
            node.Parent < 0 ? UiNodeRef.None : UiNodeRef.Inserted(node.Parent), ToUi(node.Style, (uint)index)))
            .ToArray();
        UiNodeId[] ids = new UiNodeId[nodes.Count];
        UiSceneCommand[] commands = new UiSceneCommand[nodes.Count * 2];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, operations, ids, commands, out UiBatchResult result));
        UiSceneItem[] scene = new UiSceneItem[nodes.Count];
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene(scene, out UiSceneInfo info));
        Assert.Equal((uint)nodes.Count, info.ItemCount);

        // Every node outside a display:none subtree is laid out once.
        bool[] shown = new bool[nodes.Count];
        for (int i = 0; i < nodes.Count; i++)
        {
            shown[i] = nodes[i].Style.Display != Display.None && (nodes[i].Parent < 0 || shown[nodes[i].Parent]);
        }
        Assert.Equal((uint)shown.Count(value => value), result.PlacedCount);

        Dictionary<string, double[]> expected = fixture.Expected;
        for (int i = 0; i < nodes.Count; i++)
        {
            Assert.Equal(ids[i], scene[i].Id); // Painter order is preorder.
            Assert.Equal((uint)i, scene[i].Rgba);
            string where = $"{name}/{nodes[i].Id}";
            AssertClose(where, [l5[i].X, l5[i].Y, l5[i].Width, l5[i].Height], scene[i]);
            // The fixture's own expectation, made absolute: L5 and the document agree with it too.
            double[] relative = expected[nodes[i].Id];
            (double x, double y) = nodes[i].Parent < 0
                ? (0, 0)
                : (scene[nodes[i].Parent].X, scene[nodes[i].Parent].Y);
            AssertClose(where + " (fixture)", [x + relative[0], y + relative[1], relative[2], relative[3]], scene[i]);
        }
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void RandomTreesAndBatchesMatchTheirOracleAfterEveryCommit(bool sharedWithL5)
    {
        Random random = new(0x5eed_1ab5);
        // Keep the entire original distribution against a fresh document. Compare the same moves and
        // patches with L5 on definite flex boxes too. Intrinsic sizing has since diverged from L5.
        UiStyle NextStyle(bool root)
        {
            UiStyle style = RandomStyle(random, root);
            if (!sharedWithL5)
            {
                return style;
            }
            return style with
            {
                Width = root ? style.Width : UiLength.Points(40 + style.Width.Value),
                Height = root ? style.Height : UiLength.Points(40 + style.Height.Value),
                Display = UiDisplay.Flex,
                Position = UiPosition.Relative,
                Basis = UiLength.Auto,
                MinWidth = UiLength.Zero,
                MinHeight = UiLength.Zero,
            };
        }
        int compared = 0;
        for (int tree = 0; tree < 12; tree++)
        {
            using RustUiDocument document = new(RustUiDocumentTests.Library);
            Model model = new();
            UiNodeId[] ids = new UiNodeId[256];
            UiSceneCommand[] commands = new UiSceneCommand[1024];
            UiSceneItem[] scene = new UiSceneItem[256];

            // Build: a root and up to 40 descendants under random earlier nodes.
            List<UiOperation> build = [UiOperation.Insert(UiNodeRef.None, model.Add(-1, NextStyle(true)))];
            int count = random.Next(1, 40);
            for (int i = 1; i <= count; i++)
            {
                int parent = random.Next(i);
                UiStyle style = model.Add(parent, NextStyle(false));
                build.Add(UiOperation.Insert(UiNodeRef.Inserted(parent), style));
            }
            Assert.Equal(UiDocumentStatus.Ok,
                document.Apply(0, build.ToArray(), ids, commands, out UiBatchResult result));
            model.Bind(ids.AsSpan(0, build.Count));
            ulong revision = result.DocumentRevision;
            Check();

            for (int batch = 0; batch < 25; batch++)
            {
                // Patches of random field subsets (every field is valid on its own, so every mix is), and moves.
                List<UiOperation> operations = [];
                for (int i = random.Next(1, 4); i > 0; i--)
                {
                    int node = random.Next(model.Count);
                    if (random.Next(5) == 0 && node != 0)
                    {
                        int parent = random.Next(model.Count);
                        if (!model.IsInSubtree(parent, node))
                        {
                            operations.Add(UiOperation.Move(UiNodeRef.Existing(model.Id(node)),
                                UiNodeRef.Existing(model.Id(parent))));
                            model.Move(node, parent);
                        }
                        continue;
                    }
                    UiStyle style = NextStyle(node == 0);
                    var fields = (UiStyleFields)((uint)random.NextInt64(1, 1L << 29) & (uint)UiStyleFields.All);
                    operations.Add(UiOperation.Patch(UiNodeRef.Existing(model.Id(node)), fields, style));
                    model.Patch(node, fields, style);
                }
                Assert.Equal(UiDocumentStatus.Ok,
                    document.Apply(revision, operations.ToArray(), ids, commands, out result));
                revision = result.DocumentRevision;
                Check();
            }

            void Check()
            {
                compared++;
                Assert.Equal(UiDocumentStatus.Ok, document.ReadScene(scene, out UiSceneInfo info));
                (LayoutNode root, int[] preorder) = model.BuildL5();
                LayoutRect[] expected = sharedWithL5
                    ? Absolute(LayoutEngine.Calculate(root)).ToArray()
                    : model.Rebuild(preorder);
                Assert.Equal(preorder.Length, expected.Length);
                Assert.Equal(preorder.Length, (int)info.ItemCount);
                for (int i = 0; i < preorder.Length; i++)
                {
                    Assert.Equal(model.Id(preorder[i]), scene[i].Id);
                    AssertClose($"tree {tree}, state {compared}, node {preorder[i]}",
                        [expected[i].X, expected[i].Y, expected[i].Width, expected[i].Height], scene[i]);
                }
            }
        }
        Assert.Equal(12 * 26, compared);
    }

    /// <summary>A small, valid random style: sizes, percentages, grow and shrink, wrapping, alignment, gaps.</summary>
    private static UiStyle RandomStyle(Random random, bool root)
    {
        UiLength Size(int autoOdds) => random.Next(autoOdds) == 0
            ? UiLength.Auto
            : random.Next(4) == 0 ? UiLength.Percent(random.Next(10, 100)) : UiLength.Points(random.Next(0, 120));
        UiLength Small() => UiLength.Points(random.Next(0, 4) * 2);
        UiStyle style = UiStyle.Initial with
        {
            Display = random.Next(12) == 0 ? UiDisplay.None : random.Next(8) == 0 ? UiDisplay.Block : UiDisplay.Flex,
            Direction = (UiFlexDirection)random.Next(4),
            Wrap = (UiFlexWrap)random.Next(3),
            JustifyContent = (UiJustifyContent)random.Next(6),
            AlignItems = (UiAlign)random.Next(1, 5),
            AlignSelf = (UiAlign)random.Next(0, 5),
            AlignContent = (UiAlignContent)random.Next(7),
            BoxSizing = (UiBoxSizing)random.Next(2),
            Order = random.Next(3) == 0 ? random.Next(-2, 3) : 0,
            Rgba = (uint)random.Next(),
            Grow = random.Next(3),
            Shrink = random.Next(3),
            Basis = Size(2),
            Width = Size(2),
            Height = Size(2),
            MinWidth = random.Next(4) == 0 ? UiLength.Points(random.Next(0, 40)) : UiLength.Auto,
            MaxHeight = random.Next(4) == 0 ? UiLength.Points(random.Next(40, 160)) : UiLength.Auto,
            RowGap = Small(),
            ColumnGap = Small(),
            Padding = new UiEdgeLengths(Small(), Small(), Small(), Small()),
            Margin = new UiEdgeLengths(Small(), random.Next(6) == 0 ? UiLength.Auto : Small(), Small(), Small()),
            Border = new UiEdges(random.Next(2), 0, random.Next(2), 0),
        };
        // Static boxes leave their absolute descendants to the nearest positioned ancestor (or the root).
        style = random.Next(6) switch
        {
            0 or 1 => style with { Position = UiPosition.Static },
            2 => style with
            {
                Position = UiPosition.Absolute,
                Inset = random.Next(2) == 0
                    ? new UiEdgeLengths(UiLength.Auto, UiLength.Auto, UiLength.Auto, UiLength.Auto)
                    : new UiEdgeLengths(UiLength.Points(random.Next(0, 20)), UiLength.Auto, UiLength.Auto,
                        UiLength.Points(random.Next(0, 20)))
            },
            _ => style,
        };
        // A definite root keeps percentages meaningful.
        return root
            ? style with { Width = UiLength.Points(400), Height = UiLength.Points(300), Display = UiDisplay.Flex }
            : style;
    }

    internal static UiStyle ToUi(LayoutStyle style, uint rgba) => new()
    {
        Display = (UiDisplay)style.Display,
        Direction = (UiFlexDirection)style.Direction,
        Wrap = (UiFlexWrap)style.Wrap,
        JustifyContent = (UiJustifyContent)style.JustifyContent,
        AlignItems = (UiAlign)style.AlignItems,
        AlignSelf = (UiAlign)style.AlignSelf,
        AlignContent = (UiAlignContent)style.AlignContent,
        Position = (UiPosition)style.Position,
        Overflow = (UiOverflow)style.Overflow,
        BoxSizing = (UiBoxSizing)style.BoxSizing,
        Order = style.Order,
        Rgba = rgba,
        Grow = style.Grow,
        Shrink = style.Shrink,
        AspectRatio = style.AspectRatio ?? 0,
        Basis = ToUi(style.Basis),
        Width = ToUi(style.Width),
        Height = ToUi(style.Height),
        MinWidth = ToUi(style.MinWidth),
        MinHeight = ToUi(style.MinHeight),
        MaxWidth = ToUi(style.MaxWidth),
        MaxHeight = ToUi(style.MaxHeight),
        RowGap = ToUi(style.RowGap),
        ColumnGap = ToUi(style.ColumnGap),
        Padding = ToUi(style.Padding),
        Margin = ToUi(style.Margin),
        Inset = ToUi(style.Inset),
        Border = new UiEdges(style.Border.Left, style.Border.Top, style.Border.Right, style.Border.Bottom),
    };

    private static UiLength ToUi(Length length) => length.Unit switch
    {
        LengthUnit.Auto => UiLength.Auto,
        LengthUnit.Points => UiLength.Points(length.Value),
        LengthUnit.Percent => UiLength.Percent(length.Value),
        _ => throw new ArgumentOutOfRangeException(nameof(length)),
    };

    private static UiEdgeLengths ToUi(EdgeLengths edges) =>
        new(ToUi(edges.Left), ToUi(edges.Top), ToUi(edges.Right), ToUi(edges.Bottom));

    private static Length ToL5(UiLength length) => length.Unit switch
    {
        UiLengthUnit.Auto => Length.Auto,
        UiLengthUnit.Points => Length.Points(length.Value),
        _ => Length.Percent(length.Value),
    };

    private static EdgeLengths ToL5(UiEdgeLengths edges) =>
        new(ToL5(edges.Left), ToL5(edges.Top), ToL5(edges.Right), ToL5(edges.Bottom));

    private static LayoutStyle ToL5(UiStyle style) => new()
    {
        Display = (Display)style.Display,
        Direction = (FlexDirection)style.Direction,
        Wrap = (FlexWrap)style.Wrap,
        JustifyContent = (JustifyContent)style.JustifyContent,
        AlignItems = (Align)style.AlignItems,
        AlignSelf = (Align)style.AlignSelf,
        AlignContent = (AlignContent)style.AlignContent,
        Position = (Position)style.Position,
        Overflow = (Overflow)style.Overflow,
        BoxSizing = (BoxSizing)style.BoxSizing,
        Order = style.Order,
        Grow = style.Grow,
        Shrink = style.Shrink,
        AspectRatio = style.AspectRatio == 0 ? null : style.AspectRatio,
        Basis = ToL5(style.Basis),
        Width = ToL5(style.Width),
        Height = ToL5(style.Height),
        MinWidth = ToL5(style.MinWidth),
        MinHeight = ToL5(style.MinHeight),
        MaxWidth = ToL5(style.MaxWidth),
        MaxHeight = ToL5(style.MaxHeight),
        RowGap = ToL5(style.RowGap),
        ColumnGap = ToL5(style.ColumnGap),
        Padding = ToL5(style.Padding),
        Margin = ToL5(style.Margin),
        Inset = ToL5(style.Inset),
        Border = new Edges(style.Border.Left, style.Border.Top, style.Border.Right, style.Border.Bottom),
    };

    private static void AssertSameMembers<TLayout, TUi>(int uiOnly = 0) where TLayout : struct, Enum where TUi : struct, Enum
    {
        string[] ui = Enum.GetNames<TUi>();
        Assert.Equal(Enum.GetNames<TLayout>(), ui[..^uiOnly]);
        Assert.Equal(Enum.GetValues<TLayout>().Select(value => Convert.ToUInt32(value, CultureInfo.InvariantCulture)),
            Enum.GetValues<TUi>().Take(ui.Length - uiOnly).Select(value => Convert.ToUInt32(value, CultureInfo.InvariantCulture)));
    }

    private static void AssertClose(string where, double[] expected, UiSceneItem actual)
    {
        double[] values = [actual.X, actual.Y, actual.Width, actual.Height];
        for (int axis = 0; axis < 4; axis++)
        {
            Assert.True(Math.Abs(expected[axis] - values[axis]) <= ORACLE_TOLERANCE,
                $"{where}[{axis}]: expected {expected[axis]}, actual {values[axis]}");
        }
    }

    internal static IEnumerable<LayoutRect> Absolute(LayoutBox box, double x = 0, double y = 0)
    {
        LayoutRect rect = box.Bounds with { X = x + box.Bounds.X, Y = y + box.Bounds.Y };
        yield return rect;
        foreach (LayoutBox child in box.Children)
        {
            foreach (LayoutRect descendant in Absolute(child, rect.X, rect.Y))
            {
                yield return descendant;
            }
        }
    }

    private static void Flatten(FixtureNode node, int parent, List<(int Parent, string Id, LayoutStyle Style)> nodes)
    {
        int index = nodes.Count;
        nodes.Add((parent, node.Id, node.Style));
        foreach (FixtureNode child in node.Children ?? [])
        {
            Flatten(child, index, nodes);
        }
    }

    private static Fixture[] ReadFixtures() => JsonSerializer.Deserialize<Fixture[]>(
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures", "flex.json")), OPTIONS)!;

    // The same reading as LilyFrame.Layout.Tests' FixtureTests.
    private static JsonSerializerOptions CreateOptions()
    {
        JsonSerializerOptions options = new() { PropertyNameCaseInsensitive = true };
        options.Converters.Add(new JsonStringEnumConverter(JsonNamingPolicy.KebabCaseLower));
        options.Converters.Add(new LengthConverter());
        options.Converters.Add(new EdgeLengthsConverter());
        return options;
    }

    private sealed record Fixture(string Name, FixtureNode Tree, Dictionary<string, double[]> Expected,
        LayoutConstraints Available = default);

    private sealed record FixtureNode(string Id, LayoutStyle Style, FixtureNode[]? Children = null)
    {
        public LayoutNode Build() => new(Style, Children?.Select(child => child.Build()), id: Id);
    }

    /// <summary>The managed mirror of a document: parents, ordered children, styles and identities.</summary>
    private sealed class Model
    {
        private readonly List<int> _parents = [];
        private readonly List<List<int>> _children = [];
        private readonly List<UiStyle> _styles = [];
        private List<UiNodeId> _ids = [];

        public int Count => _parents.Count;

        public UiNodeId Id(int node) => _ids[node];

        public UiStyle Add(int parent, UiStyle style)
        {
            _parents.Add(parent);
            _children.Add([]);
            _styles.Add(style);
            if (parent >= 0)
            {
                _children[parent].Add(Count - 1);
            }
            return style;
        }

        public void Bind(ReadOnlySpan<UiNodeId> ids) => _ids = [.. ids];

        public bool IsInSubtree(int node, int ancestor)
        {
            for (int current = node; current >= 0; current = _parents[current])
            {
                if (current == ancestor)
                {
                    return true;
                }
            }
            return false;
        }

        public void Move(int node, int parent)
        {
            _children[_parents[node]].Remove(node);
            _children[parent].Add(node);
            _parents[node] = parent;
        }

        public void Patch(int node, UiStyleFields fields, UiStyle patch)
        {
            UiStyle style = _styles[node];
            UiStyle masked = UiOperation.Patch(UiNodeRef.None, fields, patch).Style;
            UiStyle kept = UiOperation.Patch(UiNodeRef.None, UiStyleFields.All & ~fields, style).Style;
            // The two masks are disjoint and every member belongs to exactly one, so a bitwise merge is exact.
            _styles[node] = Merge(masked, kept);
        }

        public LayoutRect[] Rebuild(int[] preorder)
        {
            using RustUiDocument fresh = new(RustUiDocumentTests.Library);
            int[] indices = new int[Count];
            UiOperation[] operations = new UiOperation[Count];
            for (int i = 0; i < Count; i++)
            {
                int node = preorder[i];
                indices[node] = i;
                int parent = _parents[node];
                operations[i] = UiOperation.Insert(parent < 0 ? UiNodeRef.None : UiNodeRef.Inserted(indices[parent]),
                    _styles[node]);
            }
            UiSceneItem[] items = new UiSceneItem[Count];
            Assert.Equal(UiDocumentStatus.Ok, fresh.Apply(0, operations, new UiNodeId[Count],
                new UiSceneCommand[Count * 2], out _));
            Assert.Equal(UiDocumentStatus.Ok, fresh.ReadScene(items, out UiSceneInfo info));
            Assert.Equal((uint)Count, info.ItemCount);
            return items.Select(item => new LayoutRect(item.X, item.Y, item.Width, item.Height)).ToArray();
        }

        public (LayoutNode Root, int[] Preorder) BuildL5()
        {
            List<int> preorder = [];
            LayoutNode Build(int node)
            {
                preorder.Add(node);
                return new LayoutNode(ToL5(_styles[node]), _children[node].Select(Build).ToArray());
            }
            LayoutNode root = Build(0);
            return (root, [.. preorder]);
        }

        private static UiStyle Merge(UiStyle first, UiStyle second)
        {
            Span<byte> a = System.Runtime.InteropServices.MemoryMarshal.AsBytes(new Span<UiStyle>(ref first));
            ReadOnlySpan<byte> b = System.Runtime.InteropServices.MemoryMarshal.AsBytes(
                new ReadOnlySpan<UiStyle>(in second));
            for (int i = 0; i < a.Length; i++)
            {
                a[i] |= b[i];
            }
            return first;
        }
    }

    private sealed class LengthConverter : JsonConverter<Length>
    {
        public override Length Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            if (reader.TokenType == JsonTokenType.Number)
            {
                return Length.Points(reader.GetDouble());
            }
            string text = reader.GetString()!;
            return text == "auto" ? Length.Auto : text.EndsWith('%')
                ? Length.Percent(double.Parse(text[..^1], CultureInfo.InvariantCulture))
                : throw new JsonException($"Unsupported length: {text}");
        }

        public override void Write(Utf8JsonWriter writer, Length value, JsonSerializerOptions options) =>
            throw new NotSupportedException();
    }

    private sealed class EdgeLengthsConverter : JsonConverter<EdgeLengths>
    {
        public override EdgeLengths Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            if (reader.TokenType != JsonTokenType.StartObject)
            {
                return EdgeLengths.All(JsonSerializer.Deserialize<Length>(ref reader, options));
            }
            using JsonDocument document = JsonDocument.ParseValue(ref reader);
            JsonElement root = document.RootElement;
            Length Edge(string name) => root.TryGetProperty(name, out JsonElement value)
                ? value.Deserialize<Length>(options) : Length.Zero;
            return new EdgeLengths(Edge("left"), Edge("top"), Edge("right"), Edge("bottom"));
        }

        public override void Write(Utf8JsonWriter writer, EdgeLengths value, JsonSerializerOptions options) =>
            throw new NotSupportedException();
    }
}
