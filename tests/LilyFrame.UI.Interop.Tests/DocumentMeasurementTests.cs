using System.Runtime.InteropServices;

using LilyFrame.Layout;

using static LilyFrame.UI.Interop.Tests.TestStyles;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>
/// Measured leaves through the C# binding and document ABI 3: L5's measurer behaviours (<c>IntrinsicAndSizingTests</c>)
/// compared with the actual <see cref="LayoutEngine"/>, a real text measurer, a measurer that fails or misbehaves,
/// calls from inside a measurer, wrong answer counts at the raw ABI, and the zero-allocation steady state.
/// </summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class DocumentMeasurementTests
{
    private const double ORACLE_TOLERANCE = 0.00001;

    // ───────────────────────────── L5's measurer behaviours, against LayoutEngine ─────────────────────────────

    private static Length P(double value) => Length.Points(value);

    private static LayoutNode Measured(LayoutStyle? style = null, double min = 80, double max = 200) =>
        new(style, measurer: new IntrinsicMeasurer(min, max));

    public static TheoryData<string> Behaviours()
    {
        TheoryData<string> names = new();
        foreach (string name in BehaviourTrees().Keys)
        {
            names.Add(name);
        }
        return names;
    }

    /// <summary>The trees of every measurer test of <c>IntrinsicAndSizingTests.cs</c>.</summary>
    private static Dictionary<string, Func<LayoutNode>> BehaviourTrees()
    {
        Dictionary<string, Func<LayoutNode>> trees = [];
        foreach (Overflow overflow in Enum.GetValues<Overflow>())
        {
            LayoutStyle item = new() { Overflow = overflow };
            trees[$"automatic minimum, overflow {overflow}"] = () =>
                new LayoutNode(new LayoutStyle { Width = P(100) }, [Measured(item), Measured(item)]);
        }
        trees["explicit zero minimum"] = () => new LayoutNode(new LayoutStyle { Width = P(100) },
            [Measured(new LayoutStyle { MinWidth = P(0) }), Measured(new LayoutStyle { MinWidth = P(0) })]);
        trees["specified main size caps the automatic minimum"] = () => new LayoutNode(
            new LayoutStyle { Width = P(100) },
            [Measured(new LayoutStyle { Width = P(60) }), Measured(new LayoutStyle { Width = P(60) })]);
        trees["max main size caps the automatic minimum"] = () => new LayoutNode(new LayoutStyle { Width = P(40) },
            [Measured(new LayoutStyle { MaxWidth = P(30) }), Measured(new LayoutStyle { MaxWidth = P(30) })]);
        trees["auto basis ignores max for shrink weights"] = () => new LayoutNode(new LayoutStyle { Width = P(150) },
        [
            Measured(new LayoutStyle { MaxWidth = P(100), MinWidth = P(0) }, min: 0),
            new LayoutNode(new LayoutStyle { Width = P(100), MinWidth = P(0) }),
        ]);
        trees["text remeasured after flexing"] = () => new LayoutNode(new LayoutStyle { Width = P(150) },
            [Measured(min: 40), new LayoutNode(new LayoutStyle { Width = P(50), Shrink = 0 })]);
        trees["column stretches before measuring"] = () => new LayoutNode(
            new LayoutStyle { Width = P(100), Direction = FlexDirection.Column }, [Measured(min: 40)]);
        trees["leaf max width remeasures"] = () => Measured(new LayoutStyle { MaxWidth = P(100) }, min: 40);
        trees["indefinite percent height"] = () => new LayoutNode(new LayoutStyle { Width = P(200) },
            [Measured(new LayoutStyle { Width = P(100), Height = Length.Percent(50) }, min: 40)]);
        trees["transferred aspect suggestion"] = () => new LayoutNode(new LayoutStyle { Width = P(100), Height = P(30) },
        [
            Measured(new LayoutStyle { Height = P(30), AspectRatio = 4 }, min: 20),
            new LayoutNode(new LayoutStyle { Width = P(20) }),
        ]);
        trees["nested content minimum"] = () => new LayoutNode(new LayoutStyle { Width = P(100) },
            [new LayoutNode(children: [Measured(min: 120, max: 200)])]);
        return trees;
    }

    [Theory]
    [MemberData(nameof(Behaviours))]
    public void L5MeasurerBehaviourLaysOutThroughTheDocumentLikeLayoutEngine(string name)
    {
        LayoutNode tree = BehaviourTrees()[name]();
        (_, L5Measurers host) = AssertMatchesLayoutEngine(tree);
        Assert.NotEmpty(host.Requests);
    }

    [Fact]
    public void IndefinitePercentBasisUsesPreferredWidthBeforeFlexing()
    {
        LayoutNode tree = new(children:
            [Measured(new LayoutStyle { Width = P(10), Basis = Length.Percent(50) }, min: 0, max: 100)]);
        // L5 uses the max-content width here. The UI follows the browser fixture in flex/tests.rs
        // (an_indefinite_percent_basis_leaves_the_row_its_items_preferred_width).
        Assert.Equal(100.0, DocumentLayoutOracleTests.Absolute(LayoutEngine.Calculate(tree)).First().Width);
        (UiSceneItem[] scene, L5Measurers host) = InsertMeasuredTree(tree);
        Assert.NotEmpty(host.Requests);
        Assert.Equal((10.0, 5.0), (scene[0].Width, scene[1].Width));
    }

    [Fact]
    public void TextIsRemeasuredAfterFlexingAndTheHostIsAskedWhatL5Asks()
    {
        LayoutNode tree = BehaviourTrees()["text remeasured after flexing"]();
        (UiSceneItem[] scene, L5Measurers host) = AssertMatchesLayoutEngine(tree);
        Assert.Equal((100.0, 40.0, 40.0), (scene[1].Width, scene[1].Height, scene[0].Height));
        Assert.Contains(host.Requests, request => request.Width.Mode == UiMeasureMode.MinContent);
        Assert.Contains(host.Requests, request => request.Width == new UiMeasureAxis(UiMeasureMode.Exactly, 100));
        // Every request names the measured leaf and its content key.
        Assert.All(host.Requests, request => Assert.Equal((scene[1].Id, 0ul), (request.Node, request.Content)));
        // L5 asks its measurer the same distinct requests.
        var l5 = (IntrinsicMeasurer)tree.Children[0].Measurer!;
        l5.Requests.Clear();
        LayoutEngine.Calculate(tree);
        Assert.Equal(
            l5.Requests.Select(request => (request.Width.Mode, request.Width.Size)).Distinct().Order(),
            host.Requests.Select(request => ((MeasureMode)request.Width.Mode, request.Width.Size)).Distinct().Order());
    }

    [Fact]
    public void TheHostGetsWhatNamesItsContentAndTheConstraint()
    {
        // L5's TextAdapterForwardsTextStyleAndConstraint: TextContent behind a content key.
        RecordingTextMeasurer shaper = new();
        TextStyle style = new("Shared font", 18);
        LayoutNode tree = new(new LayoutStyle { Width = P(100) }, measurer: new TextContent("hello", style, shaper));
        (UiSceneItem[] scene, _) = AssertMatchesLayoutEngine(tree);
        Assert.Equal(100.0, scene[0].Width);
        Assert.Equal("hello", shaper.Text);
        Assert.Same(style, shaper.Style);
        Assert.Equal(MeasureMode.Exactly, shaper.Request.Width.Mode);
    }

    // ───────────────────────────── a real text measurer ─────────────────────────────

    [Fact]
    public void WrappingTextLaysOutLikeLayoutEngineThroughEditsAndResizes()
    {
        MonospaceText shaper = new();
        TextStyle body = new("Mono", 16);
        TextStyle title = new("Mono", 24, 1.2, 700);
        string[] texts =
        [
            "LilyFrame lays out text",
            "The document asks its host to measure each leaf and keeps the answers until the text changes",
            "Short",
            "Flexbox wraps these tags",
            "tag",
            "another tag",
            "a third, longer tag",
        ];
        // A card: a column with a title row (title grows, a badge does not), two paragraphs and a wrapping tag row.
        List<(int Parent, LayoutStyle Style, int Text, TextStyle? Font)> nodes =
        [
            (-1, new LayoutStyle { Width = P(320), Direction = FlexDirection.Column, Padding = EdgeLengths.All(P(8)),
                RowGap = P(6) }, -1, null),
            (0, new LayoutStyle { ColumnGap = P(8), AlignItems = Align.Center }, -1, null),
            (1, new LayoutStyle { Grow = 1 }, 0, title),
            (1, new LayoutStyle { Shrink = 0 }, 2, body),
            (0, new LayoutStyle(), 1, body),
            (0, new LayoutStyle(), 3, body),
            (0, new LayoutStyle { Wrap = FlexWrap.Wrap, ColumnGap = P(6), RowGap = P(4) }, -1, null),
            (6, new LayoutStyle(), 4, body),
            (6, new LayoutStyle(), 5, body),
            (6, new LayoutStyle(), 6, body),
        ];
        LayoutNode BuildL5()
        {
            LayoutNode Build(int index) => new(nodes[index].Style,
                nodes.Select((node, child) => (node, child)).Where(pair => pair.node.Parent == index)
                    .Select(pair => Build(pair.child)).ToArray() is { Length: > 0 } children ? children : null,
                nodes[index].Text >= 0
                    ? new TextContent(texts[nodes[index].Text], nodes[index].Font!, shaper)
                    : null);
            return Build(0);
        }
        // Content keys: the text's index and a revision, so a changed text gets a new key.
        ulong[] revisions = new ulong[texts.Length];
        ulong Key(int text) => ((ulong)text << 32) | revisions[text];
        TextMeasurer host = new(shaper, texts, body, title, nodes.Where(node => node.Font == title)
            .Select(node => node.Text).ToHashSet());

        using RustUiDocument document = new(RustUiDocumentTests.Library);
        UiNodeId[] ids = new UiNodeId[nodes.Count];
        UiSceneCommand[] commands = new UiSceneCommand[256];
        UiOperation[] build = nodes.Select((node, index) =>
        {
            UiStyle style = DocumentLayoutOracleTests.ToUi(node.Style, (uint)index);
            if (node.Text >= 0)
            {
                style.ContentKind = UiContentKind.Measured;
                style.Content = Key(node.Text);
            }
            return UiOperation.Insert(node.Parent < 0 ? UiNodeRef.None : UiNodeRef.Inserted(node.Parent), style);
        }).ToArray();
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, build, ids, commands, host, out UiBatchResult result));
        AssertScene(document, BuildL5(), "build");
        int built = host.Calls;

        // A narrower card: new widths, new requests.
        UiStyle narrow = UiStyle.Initial with { Width = UiLength.Points(220) };
        nodes[0] = nodes[0] with { Style = nodes[0].Style with { Width = P(220) } };
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(result.DocumentRevision,
            [UiOperation.Patch(UiNodeRef.Existing(ids[0]), UiStyleFields.Width, narrow)], ids, commands, host,
            out result));
        AssertScene(document, BuildL5(), "narrow");
        Assert.True(host.Calls > built);

        // Back to 320: every answer is kept, so the host is not asked anything.
        int beforeWide = host.Calls;
        nodes[0] = nodes[0] with { Style = nodes[0].Style with { Width = P(320) } };
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(result.DocumentRevision,
            [UiOperation.Patch(UiNodeRef.Existing(ids[0]), UiStyleFields.Width,
                UiStyle.Initial with { Width = UiLength.Points(320) })], ids, commands, host, out result));
        AssertScene(document, BuildL5(), "wide again");
        Assert.Equal(beforeWide, host.Calls);

        // A paragraph's text changes: a new key, and only that leaf is asked.
        texts[1] = "Edited: shorter";
        revisions[1]++;
        host.Asked.Clear();
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(result.DocumentRevision,
            [UiOperation.Patch(UiNodeRef.Existing(ids[4]), UiStyleFields.Content,
                UiStyle.Initial with { ContentKind = UiContentKind.Measured, Content = Key(1) })], ids, commands, host,
            out result));
        AssertScene(document, BuildL5(), "edited");
        Assert.NotEmpty(host.Asked);
        Assert.All(host.Asked, node => Assert.Equal(ids[4], node));
    }

    // ───────────────────────────── a measurer that fails, misbehaves or calls back ─────────────────────────────

    private static UiOperation[] OneText(ulong content) =>
    [
        Insert(UiNodeRef.None, 100, 50),
        UiOperation.Insert(UiNodeRef.Inserted(0), UiStyle.Initial with
        {
            ContentKind = UiContentKind.Measured,
            Content = content,
        }),
    ];

    [Fact]
    public void NonFiniteOrNegativeAnswersAreRefusedAndNameTheLeaf()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        UiNodeId[] ids = new UiNodeId[2];
        UiSceneCommand[] commands = new UiSceneCommand[8];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, OneText(1), ids, commands, new Fixed(new(10, 10)),
            out UiBatchResult result));
        UiNodeId leaf = ids[1];
        UiOperation[] change = [UiOperation.Patch(UiNodeRef.Existing(leaf), UiStyleFields.Content,
            UiStyle.Initial with { ContentKind = UiContentKind.Measured, Content = 2 })];
        foreach (UiSize answer in new UiSize[]
            { new(double.NaN, 1), new(1, double.PositiveInfinity), new(-1, 1), new(1, -0.5) })
        {
            Array.Clear(commands);
            Assert.Equal(UiDocumentStatus.InvalidMeasurement, document.Apply(result.DocumentRevision, change, ids,
                commands, new Fixed(answer), out UiBatchResult refused));
            Assert.Equal((leaf, UiBatchResult.NO_OPERATION), (refused.ErrorNode, refused.ErrorOperation));
            Assert.Equal(result.DocumentRevision, refused.DocumentRevision);
            Assert.All(commands, command => Assert.Equal(default, command));
        }
        // No measurer where one is needed.
        Assert.Equal(UiDocumentStatus.MeasurementFailed, document.Apply(result.DocumentRevision, change, ids, commands,
            out UiBatchResult missing));
        Assert.Equal(leaf, missing.ErrorNode);
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(result.DocumentRevision, change, ids, commands,
            new Fixed(new(10, 10)), out _));
    }

    [Fact]
    public void AMeasurerExceptionRollsBackAndIsRethrown()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        UiNodeId[] ids = new UiNodeId[2];
        UiSceneCommand[] commands = new UiSceneCommand[8];
        FormatException thrown = Assert.Throws<FormatException>(() =>
            document.Apply(0, OneText(1), ids, commands, new Throwing(), out _));
        Assert.Equal("the host could not shape this text", thrown.Message);
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene([], out UiSceneInfo info));
        Assert.Equal((0ul, 0u), (info.DocumentRevision, info.ItemCount));
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, OneText(1), ids, commands, new Fixed(new(10, 10)), out _));
    }

    [Fact]
    public void ADocumentCannotBeUsedFromItsOwnMeasurer()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        UiNodeId[] ids = new UiNodeId[2];
        UiSceneCommand[] commands = new UiSceneCommand[8];
        foreach (Action<RustUiDocument> reenter in new Action<RustUiDocument>[]
        {
            inner => inner.ReadScene([], out _),
            inner => inner.Apply(0, [], [], [], out _),
            inner => inner.HitTest([], [], out _),
            inner => inner.DispatchPointer([], [], out _),
            inner => inner.Dispose(),
        })
        {
            Assert.Throws<InvalidOperationException>(() =>
                document.Apply(0, OneText(1), ids, commands, new Reentering(document, reenter), out _));
            Assert.Equal(UiDocumentStatus.Ok, document.ReadScene([], out UiSceneInfo info));
            Assert.Equal(0u, info.ItemCount);
        }
        // Another document may be used from a measurer.
        using RustUiDocument other = new(RustUiDocumentTests.Library);
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, OneText(1), ids, commands,
            new Reentering(other, inner => inner.Apply(0, OneText(2), new UiNodeId[2], new UiSceneCommand[8],
                new Fixed(new(3, 3)), out _)), out _));
        // An empty read is a size query: BufferTooSmall with the item count.
        Assert.Equal(UiDocumentStatus.BufferTooSmall, other.ReadScene([], out UiSceneInfo nested));
        Assert.Equal(2u, nested.ItemCount);
    }

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate UiDocumentStatus Create(uint abiVersion, uint reserve, out IntPtr document);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate void Destroy(IntPtr document);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate UiDocumentStatus RawApply(IntPtr document, ulong revision, [In] UiOperation[] operations,
        uint count, IntPtr text, uint textLength, [Out] UiNodeId[] ids, uint idCapacity, [Out] UiSceneCommand[] commands, uint commandCapacity,
        IntPtr measure, IntPtr context, out UiBatchResult result);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate uint RawMeasure(IntPtr context, IntPtr requests, uint count, IntPtr sizes);

    [Fact]
    public void AHostThatAnswersTheWrongNumberOfSizesFailsAtTheAbi()
    {
        IntPtr module = NativeLibrary.Load(RustUiDocumentTests.Library);
        try
        {
            Create create = Export<Create>(module, "lf_ui_document_create");
            Destroy destroy = Export<Destroy>(module, "lf_ui_document_destroy");
            RawApply apply = Export<RawApply>(module, "lf_ui_document_apply");
            // Use the same version as the managed loader for this raw ABI call.
            Assert.Equal(UiDocumentStatus.Ok, create(RustUiDocument.EXPECTED_DOCUMENT_ABI_VERSION, 0, out IntPtr document));
            try
            {
                UiNodeId[] ids = new UiNodeId[2];
                UiSceneCommand[] commands = new UiSceneCommand[8];
                foreach (uint extra in new uint[] { 0, 2 })
                {
                    // Answers every size, then claims `extra` answers instead of one (0: "could not").
                    RawMeasure measure = (_, _, count, sizes) =>
                    {
                        for (int index = 0; index < count; index++)
                        {
                            Marshal.StructureToPtr(new UiSize(5, 5), sizes + index * 16, false);
                        }
                        return extra;
                    };
                    UiDocumentStatus status = apply(document, 0, OneText(9), 2, IntPtr.Zero, 0, ids, 2, commands, 8,
                        Marshal.GetFunctionPointerForDelegate(measure), IntPtr.Zero, out UiBatchResult result);
                    GC.KeepAlive(measure);
                    Assert.Equal(UiDocumentStatus.MeasurementFailed, status);
                    Assert.Equal((0ul, 0u, 0u), (result.DocumentRevision, result.InsertedCount, result.CommandCount));
                    Assert.False(result.ErrorNode.IsNone);
                }
                RawMeasure sound = (_, _, count, sizes) =>
                {
                    for (int index = 0; index < count; index++)
                    {
                        Marshal.StructureToPtr(new UiSize(5, 5), sizes + index * 16, false);
                    }
                    return count;
                };
                Assert.Equal(UiDocumentStatus.Ok, apply(document, 0, OneText(9), 2, IntPtr.Zero, 0, ids, 2, commands, 8,
                    Marshal.GetFunctionPointerForDelegate(sound), IntPtr.Zero, out _));
                GC.KeepAlive(sound);
            }
            finally
            {
                destroy(document);
            }
        }
        finally
        {
            NativeLibrary.Free(module);
        }
    }

    // ───────────────────────────── allocation ─────────────────────────────

    [Fact]
    public void SteadyStateBatchesWithAMeasurerAllocateNoManagedMemory()
    {
        using RustUiDocument document = new(RustUiDocumentTests.Library, 64);
        UiNodeId[] ids = new UiNodeId[64];
        UiSceneCommand[] commands = new UiSceneCommand[256];
        KeyedText measurer = new();
        List<UiOperation> build = [UiOperation.Insert(UiNodeRef.None, UiStyle.Initial with
        {
            Width = UiLength.Points(300),
            Wrap = UiFlexWrap.Wrap,
        })];
        for (uint index = 0; index < 30; index++)
        {
            build.Add(UiOperation.Insert(UiNodeRef.Inserted(0), UiStyle.Initial with
            {
                ContentKind = UiContentKind.Measured,
                Content = ((20ul + index) << 32) | (60 + 7 * index),
            }));
        }
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, build.ToArray(), ids, commands, measurer,
            out UiBatchResult result));
        UiNodeId root = ids[0];
        UiNodeId leaf = ids[5];
        UiOperation[][] batches =
        [
            .. new[] { 300.0, 240.0, 270.0 }.Select(width => new[] { UiOperation.Patch(UiNodeRef.Existing(root),
                UiStyleFields.Width, UiStyle.Initial with { Width = UiLength.Points(width) }) }),
            .. Enumerable.Range(0, 3).Select(index => new[] { UiOperation.Patch(UiNodeRef.Existing(leaf),
                UiStyleFields.Content, UiStyle.Initial with
                {
                    ContentKind = UiContentKind.Measured,
                    Content = (25ul << 32) | (100 + 40 * (ulong)index),
                }) }),
        ];
        ulong revision = result.DocumentRevision;
        Run(50);
        int calls = measurer.Calls;
        long before = GC.GetAllocatedBytesForCurrentThread();
        Run(200);
        Assert.Equal(0, GC.GetAllocatedBytesForCurrentThread() - before);
        Assert.True(measurer.Calls > calls, "a changed text is measured again in steady state");
        return;

        void Run(int rounds)
        {
            for (int round = 0; round < rounds; round++)
            {
                foreach (UiOperation[] batch in batches)
                {
                    if (document.Apply(revision, batch, ids, commands, measurer, out result) != UiDocumentStatus.Ok)
                    {
                        throw new InvalidOperationException("Unexpected status.");
                    }
                    revision = result.DocumentRevision;
                }
            }
        }
    }

    // ───────────────────────────── helpers ─────────────────────────────

    private static T Export<T>(IntPtr module, string name) where T : Delegate =>
        Marshal.GetDelegateForFunctionPointer<T>(NativeLibrary.GetExport(module, name));

    /// <summary>Insert <paramref name="tree"/> through the ABI and compare the scene with LayoutEngine.</summary>
    private static (UiSceneItem[] Scene, L5Measurers Host) AssertMatchesLayoutEngine(LayoutNode tree)
    {
        (UiSceneItem[] scene, L5Measurers host) = InsertMeasuredTree(tree);
        CompareScene(scene, DocumentLayoutOracleTests.Absolute(LayoutEngine.Calculate(tree)).ToArray(), "tree");
        return (scene, host);
    }

    private static (UiSceneItem[] Scene, L5Measurers Host) InsertMeasuredTree(LayoutNode tree)
    {
        List<IContentMeasurer> measurers = [];
        List<UiOperation> operations = [];
        void Add(LayoutNode node, int parent)
        {
            int index = operations.Count;
            UiStyle style = DocumentLayoutOracleTests.ToUi(node.Style, (uint)index);
            if (node.Measurer is { } measurer)
            {
                style.ContentKind = UiContentKind.Measured;
                style.Content = (ulong)measurers.Count;
                measurers.Add(measurer);
            }
            operations.Add(UiOperation.Insert(parent < 0 ? UiNodeRef.None : UiNodeRef.Inserted(parent), style));
            foreach (LayoutNode child in node.Children)
            {
                Add(child, index);
            }
        }
        Add(tree, -1);
        L5Measurers host = new(measurers);
        using RustUiDocument document = new(RustUiDocumentTests.Library);
        UiNodeId[] ids = new UiNodeId[operations.Count];
        UiSceneCommand[] commands = new UiSceneCommand[operations.Count * 2];
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, operations.ToArray(), ids, commands, host, out _));
        UiSceneItem[] scene = new UiSceneItem[operations.Count];
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene(scene, out UiSceneInfo info));
        Assert.Equal((uint)operations.Count, info.ItemCount);
        return (scene, host);
    }

    private static void AssertScene(RustUiDocument document, LayoutNode tree, string where)
    {
        LayoutRect[] expected = DocumentLayoutOracleTests.Absolute(LayoutEngine.Calculate(tree)).ToArray();
        UiSceneItem[] scene = new UiSceneItem[expected.Length];
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene(scene, out UiSceneInfo info));
        Assert.Equal((uint)expected.Length, info.ItemCount);
        CompareScene(scene, expected, where);
    }

    private static void CompareScene(UiSceneItem[] scene, LayoutRect[] expected, string where)
    {
        Assert.Equal(expected.Length, scene.Length);
        for (int i = 0; i < expected.Length; i++)
        {
            double[] e = [expected[i].X, expected[i].Y, expected[i].Width, expected[i].Height];
            double[] a = [scene[i].X, scene[i].Y, scene[i].Width, scene[i].Height];
            for (int axis = 0; axis < 4; axis++)
            {
                Assert.True(Math.Abs(e[axis] - a[axis]) <= ORACLE_TOLERANCE,
                    $"{where}, node {i}[{axis}]: LayoutEngine {e[axis]}, document {a[axis]}");
            }
        }
    }

    private static MeasureRequest ToL5(in UiMeasureRequest request) => new(
        new MeasureAxis((MeasureMode)request.Width.Mode, request.Width.Size),
        new MeasureAxis((MeasureMode)request.Height.Mode, request.Height.Size));

    /// <summary>L5's measurers behind content keys (the key is the index).</summary>
    private sealed class L5Measurers(IReadOnlyList<IContentMeasurer> measurers) : IUiMeasurer
    {
        public List<UiMeasureRequest> Requests { get; } = [];

        public UiSize Measure(in UiMeasureRequest request)
        {
            Requests.Add(request);
            LayoutSize size = measurers[(int)request.Content].Measure(ToL5(request));
            return new UiSize(size.Width, size.Height);
        }
    }

    /// <summary><c>IntrinsicMeasurer</c> of <c>IntrinsicAndSizingTests.cs</c>.</summary>
    internal sealed class IntrinsicMeasurer(double minimum, double maximum) : IContentMeasurer
    {
        internal List<MeasureRequest> Requests { get; } = [];

        public LayoutSize Measure(MeasureRequest request)
        {
            Requests.Add(request);
            double width = request.Width.Mode switch
            {
                MeasureMode.MinContent => minimum,
                MeasureMode.Exactly => request.Width.Size,
                MeasureMode.AtMost => Math.Min(maximum, request.Width.Size),
                _ => maximum,
            };
            double height = width > 0 ? Math.Ceiling(maximum / width) * 20 : 20;
            return new LayoutSize(width, height);
        }
    }

    private sealed class RecordingTextMeasurer : ITextMeasurer
    {
        internal string? Text { get; private set; }
        internal TextStyle? Style { get; private set; }
        internal MeasureRequest Request { get; private set; }

        public LayoutSize Measure(string text, TextStyle style, MeasureRequest request)
        {
            Text = text;
            Style = style;
            Request = request;
            return new LayoutSize(50, 20);
        }
    }

    /// <summary>
    /// A real, if simple, text shaper: a monospace font (advance half the font size), greedy word wrapping, lines of
    /// font size × line height. Min-content is the longest word; max-content is one line.
    /// </summary>
    private sealed class MonospaceText : ITextMeasurer
    {
        public LayoutSize Measure(string text, TextStyle style, MeasureRequest request)
        {
            double advance = style.FontSize / 2;
            double lineHeight = style.FontSize * style.LineHeight;
            string[] words = text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
            double Width(string word) => word.Length * advance;
            double full = words.Sum(Width) + Math.Max(0, words.Length - 1) * advance;
            double limit = request.Width.Mode switch
            {
                MeasureMode.MinContent => words.Max(Width),
                MeasureMode.Exactly or MeasureMode.AtMost => request.Width.Size,
                _ => double.PositiveInfinity,
            };
            int lines = 1;
            double line = 0;
            double widest = 0;
            foreach (string word in words)
            {
                double next = line == 0 ? Width(word) : line + advance + Width(word);
                if (line > 0 && next > limit)
                {
                    widest = Math.Max(widest, line);
                    lines++;
                    line = Width(word);
                }
                else
                {
                    line = next;
                }
            }
            widest = Math.Max(widest, line);
            double width = request.Width.Mode == MeasureMode.Exactly ? request.Width.Size : Math.Min(widest, full);
            return new LayoutSize(width, lines * lineHeight);
        }
    }

    /// <summary>The host side of the text test: content key → text and font, shaped by the same shaper.</summary>
    private sealed class TextMeasurer(MonospaceText shaper, string[] texts, TextStyle body, TextStyle title,
        HashSet<int> titles) : IUiMeasurer
    {
        public int Calls { get; private set; }
        public List<UiNodeId> Asked { get; } = [];

        public UiSize Measure(in UiMeasureRequest request)
        {
            Calls++;
            Asked.Add(request.Node);
            int text = (int)(request.Content >> 32);
            LayoutSize size = shaper.Measure(texts[text], titles.Contains(text) ? title : body, ToL5(request));
            return new UiSize(size.Width, size.Height);
        }
    }

    private sealed class Fixed(UiSize answer) : IUiMeasurer
    {
        public UiSize Measure(in UiMeasureRequest request) => answer;
    }

    private sealed class Throwing : IUiMeasurer
    {
        public UiSize Measure(in UiMeasureRequest request) =>
            throw new FormatException("the host could not shape this text");
    }

    private sealed class Reentering(RustUiDocument document, Action<RustUiDocument> call) : IUiMeasurer
    {
        public UiSize Measure(in UiMeasureRequest request)
        {
            call(document);
            return new UiSize(1, 1);
        }
    }

    /// <summary>Pure and allocation-free: the key holds min-content (high 32 bits) and max-content widths.</summary>
    private sealed class KeyedText : IUiMeasurer
    {
        public int Calls { get; private set; }

        public UiSize Measure(in UiMeasureRequest request)
        {
            Calls++;
            double minimum = request.Content >> 32;
            double maximum = request.Content & 0xffff_ffff;
            double width = request.Width.Mode switch
            {
                UiMeasureMode.MinContent => minimum,
                UiMeasureMode.Exactly => request.Width.Size,
                UiMeasureMode.AtMost => Math.Min(maximum, request.Width.Size),
                _ => maximum,
            };
            return new UiSize(width, width > 0 ? Math.Ceiling(maximum / width) * 20 : 20);
        }
    }
}
