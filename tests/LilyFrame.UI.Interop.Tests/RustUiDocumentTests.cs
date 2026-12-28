using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

using static LilyFrame.UI.Interop.Tests.TestStyles;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>Real C#→Rust tests of the retained-document ABI through <see cref="RustUiDocument"/>.</summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class RustUiDocumentTests
{
    private const double MAX_COORDINATE = 1e9; // LF_UI_MAX_COORDINATE
    private const int STYLE = 80; // Offset of the style inside an operation.

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate uint Version();

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate UiDocumentStatus CreateDocument(uint abiVersion, uint reserve, ref IntPtr document);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate void DestroyDocument(IntPtr document);

    internal static string Library => Environment.GetEnvironmentVariable("LILYFRAME_RUST_UI_LIBRARY")
        ?? throw new InvalidOperationException("Run scripts/test-rust-ui.sh.");

    [Fact]
    public void AbiStructuresMatchTheCHeaderLayout()
    {
        Assert.Equal(16, Unsafe.SizeOf<UiNodeId>());
        Assert.Equal(24, Unsafe.SizeOf<UiNodeRef>());
        Assert.Equal(16, Unsafe.SizeOf<UiLength>());
        Assert.Equal(64, Unsafe.SizeOf<UiEdgeLengths>());
        Assert.Equal(32, Unsafe.SizeOf<UiEdges>());
        Assert.Equal(32, Unsafe.SizeOf<UiCorners>());
        Assert.Equal(976, Unsafe.SizeOf<UiStyle>());
        Assert.Equal(1184, Unsafe.SizeOf<UiOperation>());
        Assert.Equal(40, Unsafe.SizeOf<UiMulticol>());
        Assert.Equal(8, (int)Marshal.OffsetOf<UiMulticol>(nameof(UiMulticol.ColumnWidth)));
        Assert.Equal(28, (int)Marshal.OffsetOf<UiMulticol>(nameof(UiMulticol.RuleStyle)));
        Assert.Equal(64, Unsafe.SizeOf<UiMath>());
        Assert.Equal(24, Unsafe.SizeOf<UiCursorHit>());
        Assert.Equal(64, Unsafe.SizeOf<UiScroll>());
        Assert.Equal(16, Unsafe.SizeOf<UiGridLine>());
        AssertOffsets<UiGridLine>(("Kind", 0), ("Integer", 4), ("NameOffset", 8), ("NameLength", 12));
        Assert.Equal(16, Unsafe.SizeOf<UiMeasureAxis>());
        Assert.Equal(56, Unsafe.SizeOf<UiMeasureRequest>());
        Assert.Equal(16, Unsafe.SizeOf<UiSize>());
        Assert.Equal(88, Unsafe.SizeOf<UiSceneCommand>());
        Assert.Equal(56, Unsafe.SizeOf<UiSceneItem>());
        Assert.Equal(48, Unsafe.SizeOf<UiBatchResult>());
        Assert.Equal(24, Unsafe.SizeOf<UiSceneInfo>());
        AssertOffsets<UiNodeId>(("Document", 0), ("Slot", 8), ("Generation", 12));
        AssertOffsets<UiNodeRef>(("Kind", 0), ("Operation", 4), ("Id", 8));
        AssertOffsets<UiLength>(("Unit", 0), ("_reserved", 4), ("Value", 8));
        AssertOffsets<UiEdgeLengths>(("Left", 0), ("Top", 16), ("Right", 32), ("Bottom", 48));
        AssertOffsets<UiEdges>(("Left", 0), ("Top", 8), ("Right", 16), ("Bottom", 24));
        AssertOffsets<UiStyle>(("Display", 0), ("Direction", 4), ("Wrap", 8), ("JustifyContent", 12),
            ("AlignItems", 16), ("AlignSelf", 20), ("AlignContent", 24), ("Position", 28), ("Overflow", 32),
            ("BoxSizing", 36), ("Order", 40), ("Rgba", 44), ("Grow", 48), ("Shrink", 56), ("AspectRatio", 64),
            ("Basis", 72), ("Width", 88), ("Height", 104), ("MinWidth", 120), ("MinHeight", 136),
            ("MaxWidth", 152), ("MaxHeight", 168), ("RowGap", 184), ("ColumnGap", 200), ("Padding", 216),
            ("Margin", 280), ("Inset", 344), ("Border", 408), ("ContentKind", 440), ("JustifyItems", 444),
            ("Content", 448), ("BorderRgba", 456), ("TextRgba", 460), ("Radii", 464), ("Font", 496),
            ("TextOffset", 500), ("TextLength", 504), ("JustifySelf", 508), ("FontSize", 512), ("LineHeight", 520),
            ("LetterSpacing", 528), ("Focus", 536), ("TabIndex", 540), ("Role", 544), ("Access", 548),
            ("LabelOffset", 552), ("LabelLength", 556), ("ScrollbarWidth", 560), ("WhiteSpace", 568),
            ("TextAlign", 572), ("LineHeightUnit", 576), ("ZIndexKind", 580), ("ZIndex", 584), ("VerticalAlign", 588),
            ("VerticalAlignValue", 592), ("TableLayout", 600), ("BorderCollapse", 604), ("BorderSpacingX", 608),
            ("BorderSpacingY", 616), ("CaptionSide", 624), ("ColumnSpan", 628), ("RowSpan", 632), ("TextDirection", 636),
            ("GridTemplateColumnsOffset", 640), ("GridTemplateColumnsLength", 644), ("GridTemplateRowsOffset", 648),
            ("GridTemplateRowsLength", 652), ("GridTemplateAreasOffset", 656), ("GridTemplateAreasLength", 660),
            ("GridAutoColumnsOffset", 664), ("GridAutoColumnsLength", 668), ("GridAutoRowsOffset", 672),
            ("GridAutoRowsLength", 676), ("GridAutoFlow", 680), ("PaintFlags", 684), ("GridRowStart", 688),
            ("GridRowEnd", 704), ("GridColumnStart", 720), ("GridColumnEnd", 736), ("Cursor", 752),
            ("CursorImage", 756), ("UserSelect", 760), ("Pointer", 764), ("MarginTrim", 768),
            ("WritingMode", 772), ("Float", 776), ("Clear", 780),
            ("Contain", 784), ("LineClamp", 788), ("ContainIntrinsicWidth", 792), ("ContainIntrinsicHeight", 808),
            ("Transform", 824), ("TextIndent", 904), ("WordSpacing", 920), ("FontKerning", 928),
            ("TextFlags", 932), ("Orphans", 936), ("Widows", 938), ("BaselineFlags", 940), ("RadiiY", 944));
        Assert.Equal((0u, 1u, 2u), ((uint)UiFontKerning.Auto, (uint)UiFontKerning.Normal, (uint)UiFontKerning.None));
        Assert.Equal((1u, 3u, 2u), ((uint)UiWhiteSpace.NoWrap, (uint)UiTextAlign.Justify, (uint)UiLineHeightUnit.Length));
        Assert.Equal((2u, 3u, 4u, 5u), ((uint)UiWhiteSpace.Pre, (uint)UiWhiteSpace.PreWrap, (uint)UiWhiteSpace.PreLine,
            (uint)UiWhiteSpace.BreakSpaces));
        AssertOffsets<UiMeasureAxis>(("Mode", 0), ("_reserved", 4), ("Size", 8));
        AssertOffsets<UiMeasureRequest>(("Node", 0), ("Content", 16), ("Width", 24), ("Height", 40));
        AssertOffsets<UiOperation>(("Kind", 0), ("Fields", 4), ("Target", 8), ("Parent", 32), ("Before", 56),
            ("Style", STYLE), ("Semantics", 1056), ("Extras", 1060), ("Math", 1064), ("Multicol", 1128));
        Assert.Equal((15u, 21u, 0x100u), ((uint)UiSemanticFields.All, (uint)UiRole.ScrollArea, (uint)UiAccess.Required));
        AssertOffsets<UiSceneCommand>(("Kind", 0), ("Rgba", 4), ("Node", 8), ("Last", 24), ("After", 40),
            ("X", 56), ("Y", 64), ("Width", 72), ("Height", 80));
        AssertOffsets<UiSceneItem>(("Id", 0), ("X", 16), ("Y", 24), ("Width", 32), ("Height", 40), ("Rgba", 48));
        AssertOffsets<UiBatchResult>(("DocumentRevision", 0), ("SceneRevision", 8), ("ErrorNode", 16),
            ("InsertedCount", 32), ("CommandCount", 36), ("ErrorOperation", 40), ("PlacedCount", 44));
        AssertOffsets<UiSceneInfo>(("DocumentRevision", 0), ("SceneRevision", 8), ("ItemCount", 16));

        // A sample of LF_UI_FIELD_* and tag values, spelled as the header spells them.
        Assert.Equal((1u << 11, 1u << 16, 1u << 27, 1u << 28, 0xFFFF_FFFFu),
            ((uint)UiStyleFields.Rgba, (uint)UiStyleFields.Width, (uint)UiStyleFields.Border,
                (uint)UiStyleFields.Content, (uint)UiStyleFields.All));
        Assert.Equal((1u << 29, 1u << 30, 1u << 31),
            ((uint)UiStyleFields.BorderRgba, (uint)UiStyleFields.Radii, (uint)UiStyleFields.TextRgba));
        Assert.Equal((1u, 2u, 3u),
            ((uint)UiContentKind.Measured, (uint)UiContentKind.Text, (uint)UiMeasureMode.MinContent));
        Assert.Equal((2u, 3u, 5u, 6u, 4u, 1u, 2u),
            ((uint)UiFlexDirection.Column, (uint)UiFlexDirection.ColumnReverse, (uint)UiAlign.Baseline,
                (uint)UiAlignContent.SpaceEvenly, (uint)UiOverflow.Clip, (uint)UiBoxSizing.BorderBox,
                (uint)UiLengthUnit.Percent));
    }

    [Fact]
    public void OpensWithBothAbiVersionsChecked()
    {
        using RustUiDocument document = new(Library);
        Assert.Equal(1u, document.AbiVersion);
        Assert.Equal(52u, document.DocumentAbiVersion);
        // A document holds more than the flat layout's 10,000 nodes (LF_UI_DOCUMENT_MAX_NODES).
        using (RustUiDocument large = new(Library, 10_001))
        {
            Assert.Equal(52u, large.DocumentAbiVersion);
        }
        Assert.Throws<ArgumentOutOfRangeException>(() => new RustUiDocument(Library, (1u << 20) + 1));
        Assert.Throws<ArgumentException>(() => new RustUiDocument("relative/library.dylib"));
    }

    [Fact]
    public void NativeCreationRefusesEarlierDocumentAbisAndUnknownVersions()
    {
        IntPtr module = NativeLibrary.Load(Library);
        try
        {
            Version version = Marshal.GetDelegateForFunctionPointer<Version>(
                NativeLibrary.GetExport(module, "lf_ui_document_abi_version"));
            CreateDocument create = Marshal.GetDelegateForFunctionPointer<CreateDocument>(
                NativeLibrary.GetExport(module, "lf_ui_document_create"));
            DestroyDocument destroy = Marshal.GetDelegateForFunctionPointer<DestroyDocument>(
                NativeLibrary.GetExport(module, "lf_ui_document_destroy"));
            Assert.Equal(52u, version());
            IntPtr sentinel = 0x5a5a;
            foreach (uint refused in new uint[] { 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, uint.MaxValue })
            {
                IntPtr document = sentinel;
                Assert.Equal(UiDocumentStatus.AbiMismatch, create(refused, 0, ref document));
                Assert.Equal(sentinel, document); // Nothing is written on a refusal.
            }
            IntPtr created = IntPtr.Zero;
            Assert.Equal(UiDocumentStatus.Ok, create(52, 0, ref created));
            Assert.NotEqual(IntPtr.Zero, created);
            destroy(created);
        }
        finally
        {
            NativeLibrary.Free(module);
        }
    }

    [Fact]
    public void TheInitialStyleIsTheCssInitialStyleAndPatchesCarryOnlyTheirFields()
    {
        UiStyle initial = UiStyle.Initial;
        Assert.Equal((UiAlign.Stretch, UiAlign.Auto, UiAlignContent.Stretch, 1.0, 0.0),
            (initial.AlignItems, initial.AlignSelf, initial.AlignContent, initial.Shrink, initial.Grow));
        Assert.Equal((UiLength.Auto, UiLength.Zero, UiEdgeLengths.Zero, UiEdgeLengths.Zero, UiEdgeLengths.Auto),
            (initial.Width, initial.RowGap, initial.Padding, initial.Margin, initial.Inset));
        Assert.NotEqual(default, initial); // A zeroed record is not the initial style.

        UiStyle style = Fixed(40, 30, padding: 2, gap: 3, column: true, rgba: 9);
        UiOperation patch = UiOperation.Patch(UiNodeRef.Inserted(0), UiStyleFields.Height | UiStyleFields.Rgba,
            style);
        Assert.Equal(default(UiStyle) with { Height = UiLength.Points(30), Rgba = 9 }, patch.Style);
        Assert.Equal(UiStyleFields.All, UiOperation.Insert(UiNodeRef.None, style).Fields);
        Assert.Equal(style, UiOperation.Insert(UiNodeRef.None, style).Style);
        Assert.Equal(default, UiOperation.Move(UiNodeRef.Inserted(0), UiNodeRef.Inserted(1)).Style);
        // Every bit names a field (document ABI 4): paint patches carry their paint only.
        style.BorderRgba = 5;
        style.Radii = UiCorners.All(3);
        style.TextRgba = 7;
        style.SetText(1, new UiTextRange(4, 2), new UiTextStyle(16));
        Assert.Equal(default(UiStyle) with { BorderRgba = 5, Radii = UiCorners.All(3), TextRgba = 7 },
            UiOperation.Patch(UiNodeRef.Inserted(0),
                UiStyleFields.BorderRgba | UiStyleFields.Radii | UiStyleFields.TextRgba, style).Style);
        UiStyle text = UiOperation.Patch(UiNodeRef.Inserted(0), UiStyleFields.Content, style).Style;
        Assert.Equal((UiContentKind.Text, 1u, 4u, 2u, 16.0), (text.ContentKind, text.Font, text.TextOffset,
            text.TextLength, text.FontSize));
        Assert.Equal(0u, text.BorderRgba);
    }

    [Fact]
    public void CommandsReplayOntoARendererListAndMatchTheCommittedScene()
    {
        using Harness harness = new();
        UiOperation[] build =
        [
            Insert(UiNodeRef.None, 40, 30, padding: 2, gap: 3, rgba: 0x11223344),
            Insert(UiNodeRef.Inserted(0), 8, 10, column: true, rgba: 0x55667788),
            Insert(UiNodeRef.Inserted(0), 4, 6, rgba: 0x99aabbcc),
            Insert(UiNodeRef.Inserted(1), 2, 2, rgba: 0x01020304),
        ];
        UiBatchResult result = harness.ApplyOk(build);
        Assert.Equal(4u, result.InsertedCount);
        Assert.Equal(8u, result.CommandCount);
        Assert.Equal(1ul, result.DocumentRevision);
        Assert.Equal(4u, result.PlacedCount);
        UiNodeId root = harness.Inserted[0];
        UiNodeId column = harness.Inserted[1];
        UiNodeId leaf = harness.Inserted[2];
        UiNodeId grandchild = harness.Inserted[3];
        Assert.Equal(UiSceneCommandKind.Insert, harness.Commands[3].Kind);
        Assert.Equal(column, harness.Commands[3].After); // Painter order: root, column, grandchild, leaf.
        harness.AssertMirror();

        // Same expected boxes as the stateless C11 smoke: padding 2, gap 3.
        UiSceneItem[] scene = harness.Scene();
        Assert.Equal(new UiSceneItem(root, 0, 0, 40, 30, 0x11223344), scene[0]);
        Assert.Equal(new UiSceneItem(column, 2, 2, 8, 10, 0x55667788), scene[1]);
        Assert.Equal(new UiSceneItem(grandchild, 2, 2, 2, 2, 0x01020304), scene[2]);
        Assert.Equal(new UiSceneItem(leaf, 13, 2, 4, 6, 0x99aabbcc), scene[3]);
        AssertMatchesStatelessLayout(scene,
        [
            new(UiNode.ROOT, UiDirection.Row, 40, 30, 2, 3, 0x11223344),
            new(0, UiDirection.Column, 8, 10, rgba: 0x55667788),
            new(1, UiDirection.Row, 2, 2, rgba: 0x01020304),
            new(0, UiDirection.Row, 4, 6, rgba: 0x99aabbcc),
        ]);

        // Color only: exactly one update, and no layout.
        result = harness.ApplyOk([PatchRgba(leaf, 0xffffffff)]);
        Assert.Equal((1u, 0u), (result.CommandCount, result.PlacedCount));
        Assert.Equal(UiSceneCommandKind.Update, harness.Commands[0].Kind);
        Assert.Equal(leaf, harness.Commands[0].Node);
        harness.AssertMirror();

        // Move the column subtree after the leaf: one run move, then updates for the shifted boxes.
        result = harness.ApplyOk([UiOperation.Move(UiNodeRef.Existing(column), UiNodeRef.Existing(root))]);
        Assert.Equal(UiSceneCommandKind.Move, harness.Commands[0].Kind);
        Assert.Equal(column, harness.Commands[0].Node);
        Assert.Equal(grandchild, harness.Commands[0].Last);
        Assert.Equal(leaf, harness.Commands[0].After);
        Assert.Equal(4u, result.CommandCount);
        harness.AssertMirror();

        // A padding-only change on a fixed leaf advances the document but not the scene, and emits nothing.
        ulong sceneRevision = result.SceneRevision;
        result = harness.ApplyOk([PatchPadding(leaf, 1)]);
        Assert.Equal(0u, result.CommandCount);
        Assert.Equal(sceneRevision, result.SceneRevision);

        result = harness.ApplyOk([UiOperation.RemoveSubtree(UiNodeRef.Existing(column))]);
        Assert.Equal(UiSceneCommandKind.Remove, harness.Commands[0].Kind);
        Assert.Equal(grandchild, harness.Commands[0].Last);
        harness.AssertMirror();
        Assert.Equal(2, harness.Scene().Length);
    }

    [Fact]
    public void FlexboxStylesLayOutThroughTheBinding()
    {
        using Harness harness = new();
        // A 300×100 row; children grow 1:2 after a 30-point fixed item, centred on the cross axis, with gaps.
        UiStyle row = UiStyle.Initial with
        {
            Width = UiLength.Points(300),
            Height = UiLength.Points(100),
            BoxSizing = UiBoxSizing.BorderBox,
            Padding = UiEdgeLengths.All(UiLength.Points(10)),
            ColumnGap = UiLength.Points(5),
            AlignItems = UiAlign.Center,
            JustifyContent = UiJustifyContent.SpaceBetween,
        };
        UiStyle item = UiStyle.Initial with { Height = UiLength.Points(20) };
        UiBatchResult result = harness.ApplyOk(
        [
            UiOperation.Insert(UiNodeRef.None, row),
            UiOperation.Insert(UiNodeRef.Inserted(0), item with { Width = UiLength.Points(30) }),
            UiOperation.Insert(UiNodeRef.Inserted(0), item with { Grow = 1, Basis = UiLength.Zero }),
            UiOperation.Insert(UiNodeRef.Inserted(0), item with { Grow = 2, Basis = UiLength.Zero, Rgba = 5 }),
        ]);
        Assert.Equal(4u, result.PlacedCount);
        UiSceneItem[] scene = harness.Scene();
        // Content box 280 wide; free space 280 - 30 - 2×5 = 240, split 80 / 160.
        Assert.Equal((10.0, 40.0, 30.0, 20.0), (scene[1].X, scene[1].Y, scene[1].Width, scene[1].Height));
        Assert.Equal((45.0, 80.0), (scene[2].X, scene[2].Width));
        Assert.Equal((130.0, 160.0, 5u), (scene[3].X, scene[3].Width, scene[3].Rgba));

        // Turning the root into a column, from a patch carrying one field: the fixed item is centred across, and
        // the growing ones share the 60 points left below it (there is no row gap).
        harness.ApplyOk([UiOperation.Patch(UiNodeRef.Existing(scene[0].Id), UiStyleFields.Direction,
            UiStyle.Initial with { Direction = UiFlexDirection.Column })]);
        harness.AssertMirror();
        scene = harness.Scene();
        Assert.Equal((135.0, 10.0, 30.0, 20.0), (scene[1].X, scene[1].Y, scene[1].Width, scene[1].Height));
        Assert.Equal((30.0, 20.0, 40.0), (scene[2].Y, scene[2].Height, scene[3].Height));
        Assert.Equal(90.0, scene[3].Y + scene[3].Height); // The last item ends at the content box's bottom.
    }

    [Fact]
    public void FailuresCommitNothingAndWriteNoOutput()
    {
        using Harness harness = new();
        harness.ApplyOk([Insert(UiNodeRef.None, 20, 20)]);
        UiNodeId root = harness.Inserted[0];
        UiSceneItem[] before = harness.Scene();
        harness.Document.ReadScene([], out UiSceneInfo info);

        UiOperation[] stale = [PatchRgba(root, 5)];
        Assert.Equal(UiDocumentStatus.StaleRevision,
            harness.Apply(info.DocumentRevision + 1, stale, out UiBatchResult result));
        Assert.Equal(info.DocumentRevision, result.DocumentRevision);

        UiOperation[] cycleAfterInsert =
        [
            Insert(UiNodeRef.Existing(root), 5, 5),
            UiOperation.Move(UiNodeRef.Existing(root), UiNodeRef.Inserted(0)),
        ];
        Assert.Equal(UiDocumentStatus.RootOperation, harness.Apply(info.DocumentRevision, cycleAfterInsert,
            out result));
        Assert.Equal(1u, result.ErrorOperation);

        // Overflowing a parent is legal flexbox; leaving the coordinate range is not.
        UiOperation[] tooFar = [Insert(UiNodeRef.Existing(root), MAX_COORDINATE * 2, 5)];
        Assert.Equal(UiDocumentStatus.GeometryLimit, harness.Apply(info.DocumentRevision, tooFar, out result));
        Assert.Equal(UiBatchResult.NO_OPERATION, result.ErrorOperation);
        Assert.False(result.ErrorNode.IsNone);

        UiOperation[] nan = [PatchWidth(root, double.NaN)];
        Assert.Equal(UiDocumentStatus.InvalidStyle, harness.Apply(info.DocumentRevision, nan, out result));
        Assert.Equal(root, result.ErrorNode);

        // A raw operation C# factories cannot produce: an unknown kind, written as bytes.
        UiOperation[] malformed = [PatchRgba(root, 1), default];
        MemoryMarshal.AsBytes(malformed.AsSpan(1))[0] = 9;
        Assert.Equal(UiDocumentStatus.MalformedOperation, harness.Apply(info.DocumentRevision, malformed,
            out result));
        Assert.Equal(1u, result.ErrorOperation);
        Assert.All(harness.Commands, command => Assert.Equal(default, command));
        Assert.Equal(before, harness.Scene());
        harness.Document.ReadScene([], out UiSceneInfo after);
        Assert.Equal(info, after);

        UiOperation[] fine = [Insert(UiNodeRef.Existing(root), 50, 5)];
        Assert.Equal(UiDocumentStatus.Ok, harness.Apply(info.DocumentRevision, fine, out result));
    }

    [Fact]
    public void MalformedStyleRecordsAreRefusedAndNameTheOperation()
    {
        using Harness harness = new();
        harness.ApplyOk([Insert(UiNodeRef.None, 20, 20)]);
        UiNodeId root = harness.Inserted[0];
        UiNodeRef parent = UiNodeRef.Existing(root);
        UiStyle box = Fixed(5, 5);
        UiOperation color = PatchRgba(root, 1);
        UiOperation[] cases =
        [
            // Unknown tags, one per enumeration.
            UiOperation.Insert(parent, box with { Display = (UiDisplay)22 }),
            UiOperation.Insert(parent, box with { Direction = (UiFlexDirection)4 }),
            UiOperation.Insert(parent, box with { Wrap = (UiFlexWrap)5 }),
            // (7 and 8, Baseline and LastBaseline, are known since document ABI 48.)
            UiOperation.Insert(parent, box with { JustifyContent = (UiJustifyContent)9 }),
            UiOperation.Insert(parent, box with { AlignItems = (UiAlign)8 }),
            UiOperation.Insert(parent, box with { AlignSelf = (UiAlign)uint.MaxValue }),
            UiOperation.Insert(parent, box with { AlignContent = (UiAlignContent)9 }),
            UiOperation.Insert(parent, box with { Position = (UiPosition)5 }),
            UiOperation.Insert(parent, box with { Overflow = (UiOverflow)5 }),
            UiOperation.Insert(parent, box with { BoxSizing = (UiBoxSizing)2 }),
            UiOperation.Insert(parent, Poke(box, STYLE + 88, (uint)3)), // width unit
            UiOperation.Insert(parent, Poke(box, STYLE + 216 + 48, (uint)11)), // padding.bottom unit (past clamp, 10, ABI 51)
            // A nonzero reserved word, and an automatic length with a value.
            UiOperation.Insert(parent, Poke(box, STYLE + 104 + 4, (uint)1)), // height.reserved
            UiOperation.Insert(parent, Poke(box, STYLE + 72 + 8, 1.0)), // auto basis with a value
            UiOperation.Insert(parent, Poke(box, STYLE + 344 + 8, -0.0)), // auto inset.left with -0.0
        ];
        UiOperation[] raw =
        [
            // An insert must carry every field; masks name known fields only.
            Poke(UiOperation.Insert(parent, box), 4, (uint)UiStyleFields.All & ~(uint)UiStyleFields.Rgba),
            // Paint and text outside the mask, and the text reserved word whatever the mask.
            Poke(color, STYLE + 464, 1.0), // radii.top_left
            Poke(color, STYLE + 456, 0xffu), // border_rgba
            Poke(color, STYLE + 496, 1u), // font
            Poke(color, STYLE + 508, 1u), // text_reserved
            // A patch's unmasked members are zero, as bit patterns: -0.0 is not zero.
            Poke(color, STYLE + 48, 1.0), // grow
            Poke(color, STYLE + 56, -0.0), // shrink
            Poke(color, STYLE + 88, (uint)UiLengthUnit.Points), // width unit, value 0
            Poke(color, STYLE + 4, (uint)UiFlexDirection.Column), // direction
            // Move and remove carry no style at all.
            Poke(UiOperation.Move(UiNodeRef.Inserted(1), parent), STYLE + 44, (uint)1),
            Poke(UiOperation.RemoveSubtree(parent), STYLE + 408, 1.0),
        ];
        harness.Document.ReadScene([], out UiSceneInfo info);
        UiSceneItem[] before = harness.Scene();
        foreach (UiOperation operation in cases.Concat(raw))
        {
            // The first operation of each batch is well formed; the error names the second.
            UiOperation[] batch = operation.Kind == UiOperationKind.Move
                ? [color, Insert(parent, 5, 5), operation]
                : [color, operation];
            Assert.Equal(UiDocumentStatus.MalformedOperation,
                harness.Apply(info.DocumentRevision, batch, out UiBatchResult result));
            Assert.Equal((uint)batch.Length - 1, result.ErrorOperation);
            Assert.Equal((0u, 0u), (result.InsertedCount, result.CommandCount));
            Assert.All(harness.Commands, command => Assert.Equal(default, command));
        }
        Assert.Equal(before, harness.Scene());
        harness.Document.ReadScene([], out UiSceneInfo after);
        Assert.Equal(info, after);
    }

    [Fact]
    public void InvalidDocumentStylesNameTheNodeAndLeaveTheSceneIntact()
    {
        using Harness harness = new();
        harness.ApplyOk([Insert(UiNodeRef.None, 100, 100), Insert(UiNodeRef.Inserted(0), 10, 10)]);
        UiNodeId leaf = harness.Inserted[1];
        UiStyle box = Fixed(10, 10);
        UiStyle[] refused =
        [
            box with { Width = UiLength.Points(-1) },
            box with { Height = UiLength.Points(double.PositiveInfinity) },
            box with { MaxWidth = UiLength.Percent(-5) },
            box with { Basis = UiLength.Points(double.NaN) },
            box with { Grow = double.NaN },
            box with { Shrink = -1 },
            box with { AspectRatio = double.NegativeInfinity },
            box with { AspectRatio = double.PositiveInfinity },
            box with { RowGap = UiLength.Points(-1) },
            box with { Padding = UiEdgeLengths.All(UiLength.Points(-0.5)) },
            box with { Border = new UiEdges(0, -1, 0, 0) },
            box with { Margin = new UiEdgeLengths(UiLength.Points(double.NaN), UiLength.Zero, UiLength.Zero,
                UiLength.Zero) },
            box with { Inset = UiEdgeLengths.All(UiLength.Points(double.NegativeInfinity)) },
            box with { AlignItems = UiAlign.Auto }, // A known tag, but not a valid value, as in L5.
        ];
        harness.Document.ReadScene([], out UiSceneInfo info);
        UiSceneItem[] before = harness.Scene();
        foreach (UiStyle style in refused)
        {
            UiOperation[] batch =
                [PatchRgba(leaf, 7), UiOperation.Patch(UiNodeRef.Existing(leaf), UiStyleFields.All, style)];
            Assert.Equal(UiDocumentStatus.InvalidStyle,
                harness.Apply(info.DocumentRevision, batch, out UiBatchResult result));
            Assert.Equal(leaf, result.ErrorNode);
            Assert.Equal(UiBatchResult.NO_OPERATION, result.ErrorOperation);
            Assert.Equal(info.DocumentRevision, result.DocumentRevision);
        }
        Assert.Equal(before, harness.Scene());

        // A negative ratio denotes the natural ratio of the content box, even with border-box sizing.
        UiStyle picture = box with
        {
            Width = UiLength.Points(24),
            Height = UiLength.Auto,
            BoxSizing = UiBoxSizing.BorderBox,
            Padding = UiEdgeLengths.All(UiLength.Points(2)),
            AspectRatio = -2,
        };
        harness.ApplyOk([UiOperation.Patch(UiNodeRef.Existing(leaf), UiStyleFields.All, picture)]);
        UiSceneItem image = harness.Scene()[1];
        Assert.Equal((24.0, 14.0), (image.Width, image.Height));

        // Negative margins and insets, zero sizes and percentages are valid CSS.
        UiStyle accepted = box with
        {
            Width = UiLength.Zero,
            Margin = new UiEdgeLengths(UiLength.Points(-3), UiLength.Zero, UiLength.Zero, UiLength.Zero),
            Inset = new UiEdgeLengths(UiLength.Auto, UiLength.Points(-2), UiLength.Auto, UiLength.Auto),
            MinWidth = UiLength.Percent(50),
        };
        harness.ApplyOk([UiOperation.Patch(UiNodeRef.Existing(leaf), UiStyleFields.All, accepted)]);
        UiSceneItem moved = harness.Scene()[1];
        Assert.Equal((-3.0, -2.0, 50.0, 10.0), (moved.X, moved.Y, moved.Width, moved.Height));
    }

    [Fact]
    public void TooSmallBuffersReportRequiredSizesAndARetrySucceeds()
    {
        using RustUiDocument document = new(Library);
        UiOperation[] operations =
        [
            Insert(UiNodeRef.None, 100, 10),
            Insert(UiNodeRef.Inserted(0), 10, 10),
            Insert(UiNodeRef.Inserted(0), 10, 10),
        ];
        UiNodeId sentinel = new(7, 7, 7);
        UiNodeId[] ids = [sentinel, sentinel, sentinel];
        UiSceneCommand[] commands = new UiSceneCommand[6];
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.Apply(0, operations, ids.AsSpan(0, 2), commands,
            out UiBatchResult result));
        Assert.Equal((3u, 6u, 0ul), (result.InsertedCount, result.CommandCount, result.DocumentRevision));
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.Apply(0, operations, ids, commands.AsSpan(0, 5),
            out result));
        Assert.All(ids, id => Assert.Equal(sentinel, id));
        Assert.All(commands, command => Assert.Equal(default, command));
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene([], out UiSceneInfo info));
        Assert.Equal(0u, info.ItemCount); // Nothing was committed.
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, operations, ids, commands, out result));
        Assert.Equal(1ul, result.DocumentRevision);
        UiSceneItem[] items = new UiSceneItem[2];
        Assert.Equal(UiDocumentStatus.BufferTooSmall, document.ReadScene(items, out info));
        Assert.Equal(3u, info.ItemCount);
        Assert.All(items, item => Assert.Equal(default, item));
    }

    [Fact]
    public void OverlappingSpansThrowBeforeTheNativeCall()
    {
        using RustUiDocument document = new(Library);
        byte[] shared = new byte[1200];
        Span<UiOperation> operations = MemoryMarshal.Cast<byte, UiOperation>(shared.AsSpan(0, 1184));
        operations[0] = Insert(UiNodeRef.None, 4, 4);
        byte[] before = (byte[])shared.Clone();
        Assert.Throws<ArgumentException>(() => document.Apply(0,
            MemoryMarshal.Cast<byte, UiOperation>(shared.AsSpan(0, 1184)), new UiNodeId[1],
            MemoryMarshal.Cast<byte, UiSceneCommand>(shared.AsSpan(864, 176)), out _));
        Assert.Throws<ArgumentException>(() => document.Apply(0,
            MemoryMarshal.Cast<byte, UiOperation>(shared.AsSpan(0, 1184)),
            MemoryMarshal.Cast<byte, UiNodeId>(shared.AsSpan(1040, 16)),
            MemoryMarshal.Cast<byte, UiSceneCommand>(shared.AsSpan(872, 176)), out _));
        Assert.Equal(before, shared);
        Assert.Equal(UiDocumentStatus.Ok, document.ReadScene([], out UiSceneInfo info));
        Assert.Equal(0ul, info.DocumentRevision);
    }

    [Fact]
    public void RandomBatchesReplayExactlyThroughTheManagedPath()
    {
        using Harness harness = new();
        UiOperation[] build = Panels(3, 4);
        harness.ApplyOk(build);
        ulong state = 0x9e3779b97f4a7c15;
        int accepted = 0;
        for (int step = 0; step < 300; step++)
        {
            UiSceneItem[] live = harness.Scene();
            UiNodeId root = live[0].Id;
            List<UiOperation> operations = [];
            int count = 1 + Next(ref state, 4);
            for (int i = 0; i < count; i++)
            {
                UiNodeId target = live[Next(ref state, live.Length)].Id;
                UiNodeId other = live[Next(ref state, live.Length)].Id;
                switch (Next(ref state, 6))
                {
                    case 0:
                    case 1:
                        operations.Add(Insert(UiNodeRef.Existing(target), 1 + Next(ref state, 3),
                            1 + Next(ref state, 3), column: Next(ref state, 2) == 1,
                            rgba: (uint)Next(ref state, int.MaxValue)));
                        break;
                    case 2:
                        operations.Add(PatchRgba(target, (uint)step));
                        break;
                    case 3:
                        operations.Add(PatchWidth(target, 1 + Next(ref state, 40)));
                        break;
                    case 4 when target != root:
                        operations.Add(UiOperation.Move(UiNodeRef.Existing(target), UiNodeRef.Existing(other)));
                        break;
                    case 5 when target != root:
                        operations.Add(UiOperation.RemoveSubtree(UiNodeRef.Existing(target)));
                        break;
                }
            }
            harness.Document.ReadScene([], out UiSceneInfo info);
            UiDocumentStatus status = harness.Apply(info.DocumentRevision, [.. operations], out UiBatchResult result);
            if (status == UiDocumentStatus.Ok)
            {
                accepted++;
                harness.Replay(result);
                Assert.Equal(result.SceneRevision != info.SceneRevision, result.CommandCount != 0);
            }
            else
            {
                Assert.Equal(live, harness.Scene());
            }
            harness.AssertMirror();
        }
        Assert.True(accepted > 80, $"only {accepted} batches were accepted");
    }

    [Fact]
    public void SelectiveLayoutComputesAndEmitsOnlyWhatABatchCanChange()
    {
        using Harness harness = new();
        harness.ApplyOk(Panels(10, 99));
        UiNodeId[] ids = harness.Inserted[..1001];
        UiNodeId[] panel3Leaves = ids[(1 + 3 * 100 + 1)..(1 + 4 * 100)];
        UiNodeId panel5 = ids[1 + 5 * 100];
        UiNodeId[] panel5Leaves = ids[(1 + 5 * 100 + 1)..(1 + 6 * 100)];

        // A color change runs no layout.
        UiBatchResult result = harness.ApplyOk([PatchRgba(panel3Leaves[^1], 9)]);
        Assert.Equal((0u, 1u), (result.PlacedCount, result.CommandCount));
        harness.AssertMirror();

        // Growing the first leaf of a column computes it and its two ancestors; every other layout is reused.
        // The leaf and its 98 shifted siblings are emitted; nothing else.
        result = harness.ApplyOk([PatchHeight(panel3Leaves[0], 2)]);
        Assert.Equal((3u, 99u), (result.PlacedCount, result.CommandCount));
        Assert.All(harness.Commands.AsSpan(0, 99).ToArray(), command => Assert.Contains(command.Node, panel3Leaves));
        harness.AssertMirror();

        // New padding changes the leaves' containing block, so the panel's leaves are computed again.
        result = harness.ApplyOk([PatchPadding(panel5, 1)]);
        Assert.Equal((2u + 99u, 99u), (result.PlacedCount, result.CommandCount));
        Assert.All(harness.Commands.AsSpan(0, 99).ToArray(), command => Assert.Contains(command.Node, panel5Leaves));
        harness.AssertMirror();

        // Padding on a fixed leaf is computed (the leaf and its ancestors) but changes no box.
        result = harness.ApplyOk([PatchPadding(panel5Leaves[3], 0.25)]);
        Assert.Equal((3u, 0u), (result.PlacedCount, result.CommandCount));
    }

    [Fact]
    public void SteadyStateBatchesAllocateNoManagedMemory()
    {
        // 1 root + 10 panels × (1 + 99 leaves) = 1,001 nodes.
        using RustUiDocument document = new(Library, 1024);
        UiNodeId[] ids = new UiNodeId[1024];
        UiSceneCommand[] commands = new UiSceneCommand[4096];
        UiSceneItem[] items = new UiSceneItem[1024];
        UiOperation[] build = Panels(10, 99);
        Assert.Equal(UiDocumentStatus.Ok, document.Apply(0, build, ids, commands, out UiBatchResult result));
        UiNodeId leaf = ids[1 + 3 * 100 + 50];
        UiNodeId panel0 = ids[1];
        UiNodeId panel3 = ids[1 + 3 * 100];
        UiNodeId panel4 = ids[1 + 4 * 100];
        UiOperation[][] batches =
        [
            [PatchRgba(leaf, 0xdeadbeef)],
            [PatchRgba(leaf, 0x0badf00d)],
            [PatchWidth(panel0, 90)],
            [PatchWidth(panel0, 100)],
            [UiOperation.Move(UiNodeRef.Existing(leaf), UiNodeRef.Existing(panel4))],
            [UiOperation.Move(UiNodeRef.Existing(leaf), UiNodeRef.Existing(panel3))],
            [UiOperation.Patch(UiNodeRef.Existing(panel3), UiStyleFields.JustifyContent,
                UiStyle.Initial with { JustifyContent = UiJustifyContent.Center })],
            [UiOperation.Patch(UiNodeRef.Existing(panel3), UiStyleFields.JustifyContent, UiStyle.Initial)],
            [],
        ];
        UiOperation[] insert = [Insert(UiNodeRef.Existing(panel4), 10, 1)];
        UiOperation[] remove = new UiOperation[1];
        ulong revision = result.DocumentRevision;
        Run(10);
        long before = GC.GetAllocatedBytesForCurrentThread();
        Run(200);
        long allocated = GC.GetAllocatedBytesForCurrentThread() - before;
        Assert.Equal(0, allocated);
        return;

        void Run(int rounds)
        {
            for (int round = 0; round < rounds; round++)
            {
                foreach (UiOperation[] batch in batches)
                {
                    Check(document.Apply(revision, batch, ids, commands, out result));
                }
                Check(document.Apply(revision, insert, ids, commands, out result));
                remove[0] = UiOperation.RemoveSubtree(UiNodeRef.Existing(ids[0]));
                Check(document.Apply(revision, remove, ids, commands, out result));
                Check(document.ReadScene(items, out _));
                if (document.Apply(revision + 1, remove, ids, commands, out _) != UiDocumentStatus.StaleRevision)
                {
                    throw new InvalidOperationException("Expected a stale revision.");
                }
            }
        }

        void Check(UiDocumentStatus status)
        {
            if (status != UiDocumentStatus.Ok)
            {
                throw new InvalidOperationException($"Unexpected {status}.");
            }
            revision = result.DocumentRevision;
        }
    }

    /// <summary>Root row of <paramref name="panels"/> columns, each with <paramref name="leaves"/> leaves.</summary>
    internal static UiOperation[] Panels(int panels, int leaves)
    {
        List<UiOperation> operations = [Insert(UiNodeRef.None, 2000, 200, rgba: 0xff)];
        for (int panel = 0; panel < panels; panel++)
        {
            int panelOperation = operations.Count;
            operations.Add(Insert(UiNodeRef.Inserted(0), 100, 150, column: true, rgba: 0x10000000u + (uint)panel));
            for (int leaf = 0; leaf < leaves; leaf++)
            {
                operations.Add(Insert(UiNodeRef.Inserted(panelOperation), 10, 1, rgba: (uint)leaf));
            }
        }
        return [.. operations];
    }

    private static int Next(ref ulong state, int bound)
    {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        return (int)(state % (ulong)bound);
    }

    /// <summary>Writes a raw value at a byte offset of a style or an operation, as a C caller could.</summary>
    private static UiStyle Poke<T>(UiStyle style, int operationOffset, T value) where T : unmanaged
    {
        MemoryMarshal.Write(MemoryMarshal.AsBytes(new Span<UiStyle>(ref style))[(operationOffset - STYLE)..], value);
        return style;
    }

    private static UiOperation Poke<T>(UiOperation operation, int offset, T value) where T : unmanaged
    {
        MemoryMarshal.Write(MemoryMarshal.AsBytes(new Span<UiOperation>(ref operation))[offset..], value);
        return operation;
    }

    private static void AssertMatchesStatelessLayout(UiSceneItem[] scene, UiNode[] nodes)
    {
        using RustUiLayout layout = new(Library);
        UiRect[] rects = new UiRect[nodes.Length];
        Assert.Equal(UiLayoutStatus.Ok, layout.Layout(nodes, rects, out uint count));
        Assert.Equal((uint)scene.Length, count);
        for (int i = 0; i < scene.Length; i++)
        {
            Assert.Equal((rects[i].X, rects[i].Y, rects[i].Width, rects[i].Height, rects[i].Rgba),
                (scene[i].X, scene[i].Y, scene[i].Width, scene[i].Height, scene[i].Rgba));
        }
    }

    private static void AssertOffsets<T>(params (string Name, int Offset)[] fields) where T : struct
    {
        foreach ((string name, int offset) in fields)
        {
            Assert.Equal(offset, Marshal.OffsetOf<T>(name).ToInt32());
        }
    }

    /// <summary>A document, reusable buffers, and a renderer-side list that only replays commands.</summary>
    internal sealed class Harness : IDisposable
    {
        private readonly List<(UiNodeId Id, UiSceneItem? Item)> _mirror = [];

        public RustUiDocument Document { get; } = new(Library);
        public UiNodeId[] Inserted { get; } = new UiNodeId[1024];
        public UiSceneCommand[] Commands { get; } = new UiSceneCommand[4096];

        public UiDocumentStatus Apply(ulong revision, UiOperation[] operations, out UiBatchResult result)
        {
            Array.Clear(Commands);
            return Document.Apply(revision, operations, Inserted, Commands, out result);
        }

        public UiBatchResult ApplyOk(UiOperation[] operations)
        {
            Document.ReadScene([], out UiSceneInfo info);
            Assert.Equal(UiDocumentStatus.Ok, Apply(info.DocumentRevision, operations, out UiBatchResult result));
            Replay(result);
            return result;
        }

        public void Replay(UiBatchResult result)
        {
            foreach (UiSceneCommand command in Commands.AsSpan(0, (int)result.CommandCount))
            {
                switch (command.Kind)
                {
                    case UiSceneCommandKind.Insert:
                        _mirror.Insert(After(command.After), (command.Node, null));
                        break;
                    case UiSceneCommandKind.Remove:
                        int first = IndexOf(command.Node);
                        _mirror.RemoveRange(first, IndexOf(command.Last) - first + 1);
                        break;
                    case UiSceneCommandKind.Move:
                        int start = IndexOf(command.Node);
                        int length = IndexOf(command.Last) - start + 1;
                        List<(UiNodeId Id, UiSceneItem? Item)> run = _mirror.GetRange(start, length);
                        _mirror.RemoveRange(start, length);
                        _mirror.InsertRange(After(command.After), run);
                        break;
                    case UiSceneCommandKind.Update:
                        _mirror[IndexOf(command.Node)] = (command.Node, new UiSceneItem(command.Node, command.X,
                            command.Y, command.Width, command.Height, command.Rgba));
                        break;
                    default:
                        Assert.Fail($"Unknown command {command.Kind}.");
                        break;
                }
            }
        }

        public UiSceneItem[] Scene()
        {
            UiSceneItem[] items = new UiSceneItem[10_000];
            Assert.Equal(UiDocumentStatus.Ok, Document.ReadScene(items, out UiSceneInfo info));
            return items[..(int)info.ItemCount];
        }

        public void AssertMirror()
        {
            UiSceneItem[] scene = Scene();
            Assert.Equal(scene.Length, _mirror.Count);
            for (int i = 0; i < scene.Length; i++)
            {
                Assert.Equal(scene[i], _mirror[i].Item);
            }
        }

        public void Dispose() => Document.Dispose();

        private int IndexOf(UiNodeId id)
        {
            int index = _mirror.FindIndex(entry => entry.Id == id);
            Assert.True(index >= 0, $"Command names unknown node {id}.");
            return index;
        }

        private int After(UiNodeId after) => after.IsNone ? 0 : IndexOf(after) + 1;
    }
}
