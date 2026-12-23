using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace LilyFrame.UI.Interop.Tests;

/// <summary>
/// The display list through the C# binding (document ABI 4): structure layouts, text leaves set by the library in a
/// document font and checked against an independent C# setter on seeded sentences, the reader's refresh and growth,
/// the zero-allocation steady state, and the refusals of fonts and text.
/// </summary>
[Collection(NativeLifetimeCollection.NAME)]
public sealed class RustUiPaintTests
{
    /// <summary>FrogEngine-like metrics at 16 px: ascent 12, descent -4, line gap 2 (normal lines are 18).</summary>
    private static readonly UiFontMetrics METRICS = new(16, 12, -4, 2);

    private static UiGlyphAdvance[] Glyphs() =>
    [
        new(' ', 4),
        .. Enumerable.Range('0', 10).Select(c => new UiGlyphAdvance((uint)c, 7)),
        .. Enumerable.Range('a', 26).Select(c => new UiGlyphAdvance((uint)c, 8)),
    ];

    private static double Advance(char c) => c switch
    {
        ' ' => 4,
        >= '0' and <= '9' => 7,
        >= 'a' and <= 'z' => 8,
        _ => 0,
    };

    private static UiStyle Box(double width, double height, uint rgba = 0)
    {
        UiStyle style = UiStyle.Initial;
        style.Width = UiLength.Points(width);
        style.Height = UiLength.Points(height);
        style.Shrink = 0;
        style.AlignItems = UiAlign.FlexStart;
        style.BoxSizing = UiBoxSizing.BorderBox;
        style.Rgba = rgba;
        return style;
    }

    private sealed class Fixture : IDisposable
    {
        public readonly RustTextEngine Engine = new(RustUiDocumentTests.Library);
        public readonly RustUiDocument Document = new(RustUiDocumentTests.Library);
        public readonly RustTextFont Font;
        public readonly uint FontNumber;
        public readonly UiNodeId[] Inserted = new UiNodeId[512];
        public readonly UiSceneCommand[] Commands = new UiSceneCommand[2048];

        public Fixture()
        {
            Assert.Equal(UiTextStatus.Ok, Engine.CreateFont(METRICS, Glyphs(), out RustTextFont? font));
            Font = font!;
            Assert.Equal(UiDocumentStatus.Ok, Document.AddFont(Font, out FontNumber));
        }

        public UiDocumentStatus Apply(ReadOnlySpan<UiOperation> operations, UiBatchText text,
            out UiBatchResult result)
        {
            Document.ReadScene([], out UiSceneInfo info);
            return Document.Apply(info.DocumentRevision, operations, text.Utf8, Inserted, Commands, null,
                out result);
        }

        public void Dispose()
        {
            Document.Dispose();
            Engine.Dispose();
        }
    }

    /// <summary>
    /// The reader grows its buffers to what the library asks, twice their length at least, never past
    /// <see cref="UiDisplayList.MaxCommands"/> or <see cref="UiDisplayList.MaxGlyphs"/>: a count past them (up to a
    /// uint's largest) is refused before any allocation.
    /// </summary>
    [Fact]
    public void TheReaderGrowsItsBuffersWithinTheirBounds()
    {
        Assert.Equal(512, UiDisplayList.GrownLength(256, 300, UiDisplayList.MaxCommands));
        Assert.Equal(1000, UiDisplayList.GrownLength(256, 1000, UiDisplayList.MaxCommands));
        Assert.Equal((int)UiDisplayList.MaxCommands, UiDisplayList.GrownLength(1 << 23 | 1, (1u << 23) + 2, UiDisplayList.MaxCommands));
        Assert.Equal((int)UiDisplayList.MaxCommands, UiDisplayList.GrownLength(0, UiDisplayList.MaxCommands, UiDisplayList.MaxCommands));
        Assert.Throws<InvalidOperationException>(() => UiDisplayList.GrownLength(256, UiDisplayList.MaxCommands + 1, UiDisplayList.MaxCommands));
        Assert.Throws<InvalidOperationException>(() => UiDisplayList.GrownLength(4096, uint.MaxValue, UiDisplayList.MaxGlyphs));
        Assert.Equal(1u << 24, UiDisplayList.MaxCommands);
        Assert.Equal(1u << 27, UiDisplayList.MaxGlyphs);
    }

    [Fact]
    public void PaintStructuresMatchTheCHeaderLayout()
    {
        Assert.Equal(120, Unsafe.SizeOf<UiPaintCommand>());
        Assert.Equal(8, Unsafe.SizeOf<UiPaintGlyph>());
        Assert.Equal(32, Unsafe.SizeOf<UiPaintInfo>());
        Assert.Equal(16, Unsafe.SizeOf<UiPaintRect>());
        Assert.Equal(16, Unsafe.SizeOf<UiPaintCorners>());
        Assert.Equal(16, Unsafe.SizeOf<UiPaintEdges>());
        (string Name, int Offset)[] fields =
        [
            (nameof(UiPaintCommand.Kind), 0), (nameof(UiPaintCommand.Rgba), 4), (nameof(UiPaintCommand.Node), 8),
            (nameof(UiPaintCommand.Rect), 24), (nameof(UiPaintCommand.Radii), 40), (nameof(UiPaintCommand.Border), 56),
            (nameof(UiPaintCommand.Content), 72), (nameof(UiPaintCommand.Font), 80),
            (nameof(UiPaintCommand.FirstGlyph), 84), (nameof(UiPaintCommand.GlyphCount), 88),
            (nameof(UiPaintCommand.FontSize), 92), (nameof(UiPaintCommand.Baseline), 96), (nameof(UiPaintCommand.Planes), 100),
            (nameof(UiPaintCommand.RadiiY), 104),
        ];
        foreach ((string name, int offset) in fields)
        {
            Assert.Equal(offset, (int)Marshal.OffsetOf<UiPaintCommand>(name));
        }
        Assert.Equal(4, (int)Marshal.OffsetOf<UiPaintGlyph>(nameof(UiPaintGlyph.X)));
        Assert.Equal(24, (int)Marshal.OffsetOf<UiPaintInfo>(nameof(UiPaintInfo.ClipDepth)));
        Assert.Equal((1u, 2u, 3u, 4u, 5u, 6u), ((uint)UiPaintKind.Fill, (uint)UiPaintKind.Border,
            (uint)UiPaintKind.Text, (uint)UiPaintKind.Content, (uint)UiPaintKind.PushClip, (uint)UiPaintKind.PopClip));
        Assert.Equal((7u, 8u, 9u, 1u), ((uint)UiPaintKind.PushTransform, (uint)UiPaintKind.PopTransform,
            (uint)UiPaintKind.Outline, (uint)UiPaintFlags.Outline));
        Assert.Equal((1u, 2u), ((uint)UiPaintPlanes.Plane, (uint)UiPaintPlanes.Inside));
        Assert.Equal((10u, 2u, 4u, 16u), ((uint)UiPaintKind.ColumnRule, (uint)UiExtras.Multicol,
            (uint)UiColumnRule.Solid, (uint)UiMulticolFlags.BreakAfter));
        Assert.Equal((32u, 33u), ((uint)UiDocumentStatus.InvalidFont, (uint)UiDocumentStatus.InvalidText));
    }

    [Fact]
    public void AMulticolContainerSharesItsChildrenAndPaintsItsRules()
    {
        using Fixture fixture = new();
        UiStyle container = Box(300, 0, 0x2020_20ff);
        container.Display = UiDisplay.Block;
        container.Position = UiPosition.Static;
        container.Height = UiLength.Auto;
        container.ColumnGap = UiLength.Points(12);
        UiMulticol columns = new() { ColumnCount = 3, RuleWidth = 2, RuleRgba = 0xff00_00ff, RuleStyle = UiColumnRule.Dashed };
        UiOperation[] operations = new UiOperation[7];
        operations[0] = UiOperation.Insert(UiNodeRef.None, container, columns);
        for (int index = 1; index < 7; index++)
        {
            UiStyle child = Box(0, 20, 0x1122_33ff);
            child.Display = UiDisplay.Block;
            child.Position = UiPosition.Static;
            child.Width = UiLength.Auto;
            child.Margin = new UiEdgeLengths(UiLength.Points(0), UiLength.Points(0), UiLength.Points(0), UiLength.Points(10));
            operations[index] = UiOperation.Insert(UiNodeRef.Inserted(0), child);
        }
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(operations, new UiBatchText(), out _));
        UiDisplayList list = new(commandCapacity: 1, glyphCapacity: 1);
        Assert.True(list.Refresh(fixture.Document));
        UiPaintCommand[] commands = list.Commands.ToArray();
        // Three columns 92 wide, 12 apart, two children in each (Edge 158 lays this out the same).
        UiPaintCommand[] fills = commands.Where(command => command.Kind == UiPaintKind.Fill).ToArray();
        Assert.Equal(new UiPaintRect(0, 0, 300, 60), fills[0].Rect);
        Assert.Equal([0f, 0f, 104f, 104f, 208f, 208f], fills.Skip(1).Select(fill => fill.Rect.X));
        UiPaintCommand[] rules = commands.Where(command => command.Kind == UiPaintKind.ColumnRule).ToArray();
        Assert.Equal([new UiPaintRect(97, 0, 2, 60), new UiPaintRect(201, 0, 2, 60)], rules.Select(rule => rule.Rect));
        Assert.All(rules, rule => Assert.Equal((0xff00_00ffu, (ulong)UiColumnRule.Dashed), (rule.Rgba, rule.Content)));
    }

    [Fact]
    public void OutlinesComeWhereChromiumPaintsThem()
    {
        using Fixture fixture = new();
        UiStyle panel = Box(200, 100, 0x2020_20ff);
        panel.PaintFlags = UiPaintFlags.Outline;
        UiStyle item = Box(50, 40, 0x1122_33ff);
        item.Position = UiPosition.Static;
        item.PaintFlags = UiPaintFlags.Outline;
        UiOperation[] operations =
        [
            UiOperation.Insert(UiNodeRef.None, panel),
            UiOperation.Insert(UiNodeRef.Inserted(0), item),
        ];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(operations, new UiBatchText(), out _));
        UiDisplayList list = new(commandCapacity: 1, glyphCapacity: 1);
        Assert.True(list.Refresh(fixture.Document));
        // The flex item is painted atomically, its outline right after it; the panel's own comes last.
        Assert.Equal([UiPaintKind.Fill, UiPaintKind.Fill, UiPaintKind.Outline, UiPaintKind.Outline],
            list.Commands.ToArray().Select(command => command.Kind));
        Assert.Equal(new UiPaintRect(0, 0, 50, 40), list.Commands[2].Rect);
        Assert.Equal(new UiPaintRect(0, 0, 200, 100), list.Commands[3].Rect);
    }

    [Fact]
    public void ARoundedClippedPanelOfTextPaintsInTreeOrder()
    {
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle panel = Box(200, 100, 0x2020_20ff);
        panel.Radii = UiCorners.All(8);
        panel.Border = UiEdges.All(2);
        panel.BorderRgba = 0xffff_ffff;
        panel.Overflow = UiOverflow.Hidden;
        panel.Padding = UiEdgeLengths.All(UiLength.Points(4));
        UiStyle label = Box(50, 40);
        label.SetText(fixture.FontNumber, text.Append("ab cd ef"), new UiTextStyle(16));
        label.TextRgba = 0x1122_33ff;
        UiOperation[] operations =
        [
            UiOperation.Insert(UiNodeRef.None, panel),
            UiOperation.Insert(UiNodeRef.Inserted(0), label),
        ];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(operations, text, out _));
        UiDisplayList list = new(commandCapacity: 1, glyphCapacity: 1);
        Assert.True(list.Refresh(fixture.Document));
        Assert.Equal([UiPaintKind.Fill, UiPaintKind.Border, UiPaintKind.PushClip, UiPaintKind.Text, UiPaintKind.Text,
            UiPaintKind.PopClip], list.Commands.ToArray().Select(command => command.Kind));
        UiPaintCommand fill = list.Commands[0];
        Assert.Equal(new UiPaintRect(0, 0, 200, 100), fill.Rect);
        Assert.Equal(new UiPaintCorners(8, 8, 8, 8), fill.Radii);
        Assert.Equal(new UiPaintEdges(2, 2, 2, 2), list.Commands[1].Border);
        Assert.Equal(0xffff_ffffu, list.Commands[1].Rgba);
        // The clip is the padding box, its radii the inner ones.
        Assert.Equal(new UiPaintRect(2, 2, 196, 96), list.Commands[2].Rect);
        Assert.Equal(new UiPaintCorners(6, 6, 6, 6), list.Commands[2].Radii);
        // 50 wide: "ab cd" (36) then "ef" (56 would not fit); lines of 18, baselines 13 below their tops; content at (6, 6).
        UiPaintCommand first = list.Commands[3];
        UiPaintCommand second = list.Commands[4];
        Assert.Equal((new UiPaintRect(6, 6, 36, 18), 19f, 4u, 0x1122_33ffu, 16f, fixture.FontNumber),
            (first.Rect, first.Baseline, first.GlyphCount, first.Rgba, first.FontSize, first.Font));
        Assert.Equal((new UiPaintRect(6, 24, 16, 18), 37f, 4u, 2u),
            (second.Rect, second.Baseline, second.FirstGlyph, second.GlyphCount));
        Assert.Equal("abcd", Decode(list.GlyphsOf(first)));
        Assert.Equal([6f, 14f, 26f, 34f], list.GlyphsOf(first).ToArray().Select(glyph => glyph.X));
        Assert.Equal("ef", Decode(list.GlyphsOf(second)));
        Assert.True(list.GlyphsOf(fill).IsEmpty);
        Assert.Equal(1u, list.Info.ClipDepth);

        // Unchanged: no read. A paint-only patch: read again, the text color changed, the scene revision moved.
        ulong scene = list.Info.SceneRevision;
        Assert.False(list.Refresh(fixture.Document));
        UiStyle blue = label with { TextRgba = 0x0000_ffff };
        UiNodeId labelId = fixture.Inserted[1];
        text.Clear();
        Assert.Equal(UiDocumentStatus.Ok,
            fixture.Apply([UiOperation.Patch(UiNodeRef.Existing(labelId), UiStyleFields.TextRgba, blue)], text, out _));
        Assert.True(list.Refresh(fixture.Document));
        Assert.Equal(0x0000_ffffu, list.Commands[3].Rgba);
        Assert.True(list.Info.SceneRevision > scene);
    }

    [Fact]
    public void AlignmentNowrapSpacingAndLineHeightsCrossTheBinding()
    {
        using Fixture fixture = new();
        UiBatchText text = new();
        // 100 wide: "ab cd ef" (56) on one line, 22 from the start when centered.
        UiStyle label = Box(100, 50);
        label.SetText(fixture.FontNumber, text.Append("ab cd ef"), new UiTextStyle(16));
        label.TextAlign = UiTextAlign.Center;
        label.TextRgba = 0x1122_33ff;
        Assert.Equal(UiLineHeightUnit.Normal, label.LineHeightUnit);
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Insert(UiNodeRef.None, Box(200, 100)), UiOperation.Insert(UiNodeRef.Inserted(0), label)],
            text, out _));
        UiDisplayList list = new(commandCapacity: 4, glyphCapacity: 16);
        Assert.True(list.Refresh(fixture.Document));
        Assert.Equal(new UiPaintRect(22, 0, 56, 18), list.Commands[0].Rect);
        UiNodeId labelId = fixture.Inserted[1];

        // Justified in 40, lines of no height and letter spacing -1: "ab cd" (31) then "ef" (14).
        UiStyle narrow = label with { Width = UiLength.Points(40), TextAlign = UiTextAlign.Justify,
            LineHeightUnit = UiLineHeightUnit.Number, LineHeight = 0, LetterSpacing = -1 };
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Patch(UiNodeRef.Existing(labelId), UiStyleFields.Content | UiStyleFields.Width, narrow)],
            text, out _));
        Assert.True(list.Refresh(fixture.Document));
        Assert.Equal([new UiPaintRect(0, 0, 40, 0), new UiPaintRect(0, 0, 14, 0)],
            list.Commands.ToArray().Select(command => command.Rect));
        // "ab" 14, the space 3 and the room 9: "cd" from 26.
        Assert.Equal([0f, 7f, 26f, 33f], list.GlyphsOf(list.Commands[0]).ToArray().Select(glyph => glyph.X));

        // nowrap: one line (48), wider than the box, at the start; a line height of 24 as a length.
        UiStyle nowrap = narrow with { WhiteSpace = UiWhiteSpace.NoWrap, LineHeightUnit = UiLineHeightUnit.Length,
            LineHeight = 24 };
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Patch(UiNodeRef.Existing(labelId), UiStyleFields.Content, nowrap)], text, out _));
        Assert.True(list.Refresh(fixture.Document));
        Assert.Equal([new UiPaintRect(0, 0, 48, 24)], list.Commands.ToArray().Select(command => command.Rect));

        // A normal line height with a value is malformed.
        UiStyle malformed = nowrap with { LineHeightUnit = UiLineHeightUnit.Normal };
        Assert.Equal(UiDocumentStatus.MalformedOperation, fixture.Apply(
            [UiOperation.Patch(UiNodeRef.Existing(labelId), UiStyleFields.Content, malformed)], text, out _));
    }

    [Fact]
    public void AZIndexPaintsAFixedBarOverTheSectionsAfterIt()
    {
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle Block(double height, uint rgba)
        {
            UiStyle style = Box(200, height, rgba);
            style.Display = UiDisplay.Block;
            style.Position = UiPosition.Static;
            return style;
        }
        UiStyle bar = Box(200, 40, 0x0000_00ff);
        bar.Position = UiPosition.Absolute;
        bar.SetZIndex(1030);
        Assert.Equal((UiZIndexKind.Integer, 1030), (bar.ZIndexKind, bar.ZIndex));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, Block(200, 0x1111_11ff)),
            UiOperation.Insert(UiNodeRef.Inserted(0), bar),
            UiOperation.Insert(UiNodeRef.Inserted(0), Block(100, 0x2222_22ff) with { Position = UiPosition.Relative }),
        ], text, out _));
        UiDisplayList list = new(commandCapacity: 4, glyphCapacity: 1);
        Assert.True(list.Refresh(fixture.Document));
        // The bar is the body's first child, before the (positioned) section, but is painted last: it is the node at
        // its place.
        Assert.Equal([0x1111_11ffu, 0x2222_22ffu, 0x0000_00ffu], list.Commands.ToArray().Select(command => command.Rgba));
        UiNodeId barId = fixture.Inserted[1];
        Assert.Equal(barId, list.Commands[2].Node);
        UiNodeId[] hits = new UiNodeId[1];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.HitTest([new UiPoint(10, 10)], hits, out _));
        Assert.Equal(barId, hits[0]);

        // z-index auto (patched with the position): both positioned, in tree order, the section over the bar.
        bar.SetZIndex(null);
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Patch(UiNodeRef.Existing(barId), UiStyleFields.Position, bar)], text, out _));
        Assert.True(list.Refresh(fixture.Document));
        Assert.Equal([0x1111_11ffu, 0x0000_00ffu, 0x2222_22ffu], list.Commands.ToArray().Select(command => command.Rgba));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.HitTest([new UiPoint(10, 10)], hits, out _));
        Assert.Equal(fixture.Inserted[2], hits[0]);
    }

    [Fact]
    public void ABlockLaysItsInlineChildrenOutInLines()
    {
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle block = Box(300, 0);
        block.Height = UiLength.Auto;
        block.Display = UiDisplay.Block;
        block.SetStrut(fixture.FontNumber, new UiTextStyle(16));
        UiStyle Run(string words)
        {
            UiStyle style = UiStyle.Initial;
            style.Display = UiDisplay.Inline;
            style.SetText(fixture.FontNumber, text.Append(words), new UiTextStyle(16));
            style.TextRgba = 0x0000_00ff;
            return style;
        }
        UiStyle inlineBlock = Box(20, 30, 0x0000_ffff);
        inlineBlock.Display = UiDisplay.InlineBlock;
        UiStyle lineBreak = UiStyle.Initial;
        lineBreak.Display = UiDisplay.Inline;
        lineBreak.ContentKind = UiContentKind.Break;
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, block),
            UiOperation.Insert(UiNodeRef.Inserted(0), Run("ab cd")),
            UiOperation.Insert(UiNodeRef.Inserted(0), inlineBlock),
            UiOperation.Insert(UiNodeRef.Inserted(0), Run(" ef")),
            UiOperation.Insert(UiNodeRef.Inserted(0), lineBreak),
            UiOperation.Insert(UiNodeRef.Inserted(0), Run("gh")),
        ], text, out _));
        UiSceneItem[] scene = new UiSceneItem[6];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        (double, double, double, double) Box4(int index) =>
            (scene[index].X, scene[index].Y, scene[index].Width, scene[index].Height);
        // Line 1: the inline-block rises 30 above the baseline, the text and the strut 13: baseline 30, 35 tall. The
        // break ends it; line 2 is the strut's 18.
        Assert.Equal((0.0, 0.0, 300.0, 53.0), Box4(0));
        Assert.Equal((0.0, 18.0, 36.0, 16.0), Box4(1));
        Assert.Equal((36.0, 0.0, 20.0, 30.0), Box4(2));
        Assert.Equal((60.0, 18.0, 16.0, 16.0), Box4(3));
        Assert.Equal((0.0, 36.0, 16.0, 16.0), Box4(5));

        UiDisplayList list = new();
        list.Read(fixture.Document);
        UiPaintCommand[] lines = list.Commands.ToArray().Where(command => command.Kind == UiPaintKind.Text).ToArray();
        Assert.Equal([fixture.Inserted[1], fixture.Inserted[3], fixture.Inserted[5]], lines.Select(line => line.Node));
        Assert.Equal([30f, 30f, 48f], lines.Select(line => line.Baseline));
        Assert.Equal([0f, 8f, 20f, 28f, 60f, 68f, 0f, 8f], list.Glyphs.ToArray().Select(glyph => glyph.X));

        // Centered lines (the container's alignment, patched with its content).
        block.TextAlign = UiTextAlign.Center;
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Patch(UiNodeRef.Existing(fixture.Inserted[0]), UiStyleFields.Content, block)], text, out _));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal((112.0, 18.0, 36.0, 16.0), Box4(1));
        Assert.Equal((142.0, 36.0, 16.0, 16.0), Box4(5));
    }

    [Fact]
    public void VerticalAlignRaisesASuperscriptAndPatchesWithAlignSelf()
    {
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle block = Box(300, 0);
        block.Height = UiLength.Auto;
        block.Display = UiDisplay.Block;
        block.SetStrut(fixture.FontNumber, new UiTextStyle(16));
        UiStyle Run(string words)
        {
            UiStyle style = UiStyle.Initial;
            style.Display = UiDisplay.Inline;
            style.SetText(fixture.FontNumber, text.Append(words), new UiTextStyle(16));
            return style;
        }
        UiStyle sup = Run("cd");
        sup.SetVerticalAlign(UiVerticalAlign.Super);
        Assert.Equal((UiVerticalAlign.Super, 0.0), (sup.VerticalAlign, sup.VerticalAlignValue));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, block),
            UiOperation.Insert(UiNodeRef.Inserted(0), Run("ab")),
            UiOperation.Insert(UiNodeRef.Inserted(0), sup),
        ], text, out _));
        UiSceneItem[] scene = new UiSceneItem[3];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        // Raised by 16 / 3 in 64ths, truncated, and 1 (405 64ths, as Edge 158): the line grows by it, "ab" goes down with
        // the baseline, "cd" stays at the top.
        double raise = 405.0 / 64;
        Assert.Equal(18 + raise, scene[0].Height, 9);
        Assert.Equal(1 + raise, scene[1].Y, 9);
        Assert.Equal(1, scene[2].Y, 9);

        sup.SetVerticalAlign(UiVerticalAlign.Length, -2);
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Patch(UiNodeRef.Existing(fixture.Inserted[2]), UiStyleFields.AlignSelf, sup)], text, out _));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        // Lowered by 2: the line is 2 deeper (20), "cd" 2 lower.
        Assert.Equal(20, scene[0].Height, 9);
        Assert.Equal(3, scene[2].Y, 9);
    }

    [Fact]
    public void APreWrapValueKeepsItsNewlinesSpacesAndEmptyLines()
    {
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle area = Box(200, 0);
        area.Height = UiLength.Auto;
        UiStyle Value(string value)
        {
            UiStyle style = Box(200, 0);
            style.Height = UiLength.Auto;
            style.SetText(fixture.FontNumber, text.Append(value), new UiTextStyle(16));
            style.WhiteSpace = UiWhiteSpace.PreWrap;
            style.TextRgba = 0x0000_00ff;
            return style;
        }
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, area),
            UiOperation.Insert(UiNodeRef.Inserted(0), Value("ab\n\n  cd")),
            UiOperation.Insert(UiNodeRef.Inserted(0), Value("")),
        ], text, out _));
        UiSceneItem[] scene = new UiSceneItem[3];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        // Three lines of 18 (the empty one too); an empty value is one empty line.
        Assert.Equal(54, scene[1].Height);
        Assert.Equal(18, scene[2].Height);
        UiDisplayList list = new();
        list.Read(fixture.Document);
        UiPaintCommand[] lines = list.Commands.ToArray().Where(command => command.Kind == UiPaintKind.Text).ToArray();
        Assert.Equal([2u, 0u, 2u, 0u], lines.Select(line => line.GlyphCount));
        // "cd" is indented by its two kept spaces (4 each).
        Assert.Equal([0f, 8f, 8f, 16f], list.Glyphs.ToArray().Select(glyph => glyph.X));
    }

    [Fact]
    public void CursorAtResolvesAutoAndInherits()
    {
        // Document ABI 17: a link's pointer cursor and image, inherited by its text; auto over selectable text is text,
        // over a plain box default; nothing hit is default.
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle root = Box(300, 100);
        root.AlignItems = UiAlign.FlexStart;
        UiStyle link = Box(100, 50);
        link.Cursor = UiCursor.Pointer;
        link.CursorImage = 5;
        UiStyle Words(string words)
        {
            UiStyle style = Box(50, 20);
            style.SetText(fixture.FontNumber, text.Append(words), new UiTextStyle(16));
            return style;
        }
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, root),
            UiOperation.Insert(UiNodeRef.Inserted(0), link),
            UiOperation.Insert(UiNodeRef.Inserted(1), Words("ab")),
            UiOperation.Insert(UiNodeRef.Inserted(0), Words("cd")),
            UiOperation.Insert(UiNodeRef.Inserted(0), Box(50, 50)),
        ], text, out _));
        UiPoint[] points = [new(80, 40), new(10, 10), new(110, 10), new(160, 10), new(160, 80), new(400, 10)];
        UiCursorHit[] cursors = new UiCursorHit[points.Length];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.CursorAt(points, cursors, out _));
        Assert.Equal((UiCursor.Pointer, 5u), (cursors[0].Cursor, cursors[0].Image));
        Assert.Equal((UiCursor.Pointer, 5u), (cursors[1].Cursor, cursors[1].Image));
        Assert.Equal((UiCursor.Text, 0u), (cursors[2].Cursor, cursors[2].Image));
        Assert.Equal(UiCursor.Default, cursors[3].Cursor);
        Assert.Equal(UiCursor.Default, cursors[4].Cursor);
        Assert.Equal((UiCursor.Default, UiNodeId.None), (cursors[5].Cursor, cursors[5].Node));
    }

    [Fact]
    public void SetScrollClampsMovesWhatIsDrawnAndReadsBack()
    {
        // Document ABI 18: a 100 × 100 column with overflow auto holding 60 then 240 scrolls 200 down; scrolled 50, the
        // second child is under (50, 20) and the display list draws the first from -50; a box that does not scroll
        // stays at 0.
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle page = Box(100, 100);
        page.Direction = UiFlexDirection.Column;
        page.Overflow = UiOverflow.Auto;
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, page),
            UiOperation.Insert(UiNodeRef.Inserted(0), Box(100, 60, 0x1122_33ffu)),
            UiOperation.Insert(UiNodeRef.Inserted(0), Box(100, 240, 0x4455_66ffu)),
        ], text, out _));
        UiNodeId root = fixture.Inserted[0], first = fixture.Inserted[1], second = fixture.Inserted[2];
        UiScroll[] states = new UiScroll[2];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.SetScroll(
            [new UiScroll(root, 30, 50), new UiScroll(first, 5, 5)], states, out _));
        Assert.Equal(new UiScroll(root, 0, 50, 0, 200), states[0]);
        Assert.Equal(new UiScroll(first, 0, 0), states[1]);
        UiScroll[] read = new UiScroll[1];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ScrollStates([root], read, out _));
        Assert.Equal(states[0], read[0]);
        UiNodeId[] hits = new UiNodeId[1];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.HitTest([new UiPoint(50, 20)], hits, out _));
        Assert.Equal(second, hits[0]);
        Assert.Equal(UiDocumentStatus.MalformedInput, fixture.Document.SetScroll(
            [new UiScroll(root, double.NaN, 0)], states, out UiPointerResult malformed));
        Assert.Equal(0u, malformed.ErrorInput);
    }

    [Fact]
    public void AFixedBoxStaysWhenThePageScrolls()
    {
        // Document ABI 19: a fixed box at (10, 10) in a 100 × 100 page that scrolls 50 stays there; the page's content
        // moves under it.
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle page = Box(100, 100);
        page.Direction = UiFlexDirection.Column;
        page.Overflow = UiOverflow.Auto;
        UiStyle stay = Box(20, 20, 0x1122_33ffu);
        stay.Position = UiPosition.Fixed;
        stay.Inset = new UiEdgeLengths(UiLength.Points(10), UiLength.Points(10), UiLength.Auto, UiLength.Auto);
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, page),
            UiOperation.Insert(UiNodeRef.Inserted(0), stay),
            // In flow (this core's initial position is relative, which would paint it over the fixed box).
            UiOperation.Insert(UiNodeRef.Inserted(0), Box(100, 300, 0x4455_66ffu) with { Position = UiPosition.Static }),
        ], text, out _));
        UiNodeId root = fixture.Inserted[0], fixedBox = fixture.Inserted[1];
        UiScroll[] states = new UiScroll[1];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.SetScroll([new UiScroll(root, 0, 50)], states, out _));
        Assert.Equal(50, states[0].Y);
        UiNodeId[] hits = new UiNodeId[1];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.HitTest([new UiPoint(15, 15)], hits, out _));
        Assert.Equal(fixedBox, hits[0]);
    }

    [Fact]
    public void MarginTrimDropsTheFirstChildsMarginAndPatchesWithTheMargins()
    {
        // Document ABI 20: a block container trimming its block-start edge puts its first child's 20 margin away; a
        // patch of the margins without it gives the margin back.
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle container = Box(100, 0) with { Display = UiDisplay.Block, Position = UiPosition.Static, Height = UiLength.Auto };
        container.Padding = new UiEdgeLengths(UiLength.Points(0), UiLength.Points(1), UiLength.Points(0), UiLength.Points(0));
        container.MarginTrim = UiMarginTrim.Block;
        UiStyle child = Box(100, 50) with { Display = UiDisplay.Block };
        child.Margin = new UiEdgeLengths(UiLength.Points(0), UiLength.Points(20), UiLength.Points(0), UiLength.Points(30));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, container),
            UiOperation.Insert(UiNodeRef.Inserted(0), child),
        ], text, out _));
        UiSceneItem[] scene = new UiSceneItem[2];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal((1.0, 51.0), (scene[1].Y, scene[0].Height));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Patch(UiNodeRef.Existing(fixture.Inserted[0]), UiStyleFields.Margin,
                container with { MarginTrim = UiMarginTrim.None })], text, out _));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal(21.0, scene[1].Y);
    }

    [Fact]
    public void SizeKeywordsGoThroughTheAbi()
    {
        // Document ABI 23: in a 300 wide block, a block holding a 40 and a 30 wide box (inline-blocks), max-content wide
        // (70), and another min-content wide (40, two lines).
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle Holder(UiLength width) => Box(0, 0) with { Display = UiDisplay.Block, Width = width, Height = UiLength.Auto };
        UiStyle Piece(double width) => Box(width, 10) with { Display = UiDisplay.InlineBlock };
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, Box(300, 100) with { Display = UiDisplay.Block }),
            UiOperation.Insert(UiNodeRef.Inserted(0), Holder(UiLength.MaxContent)),
            UiOperation.Insert(UiNodeRef.Inserted(1), Piece(40)),
            UiOperation.Insert(UiNodeRef.Inserted(1), Piece(30)),
            UiOperation.Insert(UiNodeRef.Inserted(0), Holder(UiLength.MinContent)),
            UiOperation.Insert(UiNodeRef.Inserted(4), Piece(40)),
            UiOperation.Insert(UiNodeRef.Inserted(4), Piece(30)),
        ], text, out _));
        UiSceneItem[] scene = new UiSceneItem[7];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal((70.0, 10.0), (scene[1].Width, scene[1].Height));
        Assert.Equal((40.0, 20.0), (scene[4].Width, scene[4].Height));
    }

    [Fact]
    public void ContentsNodesGiveTheirChildrenToTheirParent()
    {
        // Document ABI 22: in a 300 wide flex row after a 50 wide item, a display: contents node holding a 60 wide box:
        // the box is the row's item at 50, the contents node an empty box at the origin.
        using Fixture fixture = new();
        UiBatchText text = new();
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, Box(300, 40)),
            UiOperation.Insert(UiNodeRef.Inserted(0), Box(50, 10)),
            UiOperation.Insert(UiNodeRef.Inserted(0), Box(0, 0) with { Display = UiDisplay.Contents }),
            UiOperation.Insert(UiNodeRef.Inserted(2), Box(60, 20)),
        ], text, out _));
        UiSceneItem[] scene = new UiSceneItem[4];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal((0.0, 0.0, 0.0, 0.0), (scene[2].X, scene[2].Y, scene[2].Width, scene[2].Height));
        Assert.Equal((50.0, 60.0), (scene[3].X, scene[3].Width));
    }

    [Fact]
    public void FloatsAndClearGoThroughTheAbi()
    {
        // Document ABI 21: a 40 × 30 left float and a 20 × 10 right one in a 100 wide block, a flow root beside them
        // (narrowed to 40), a cleared block below them; a patch of the position drops the float.
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle block = Box(100, 0) with { Display = UiDisplay.Block, Height = UiLength.Auto };
        UiStyle left = Box(40, 30) with { Display = UiDisplay.Block, Float = UiFloat.Left };
        UiStyle right = Box(20, 10) with { Display = UiDisplay.Block, Float = UiFloat.Right };
        UiStyle root = Box(0, 5) with { Display = UiDisplay.FlowRoot, Width = UiLength.Auto };
        UiStyle cleared = Box(100, 5) with { Display = UiDisplay.Block, Clear = UiClear.Both };
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, block),
            UiOperation.Insert(UiNodeRef.Inserted(0), left),
            UiOperation.Insert(UiNodeRef.Inserted(0), right),
            UiOperation.Insert(UiNodeRef.Inserted(0), root),
            UiOperation.Insert(UiNodeRef.Inserted(0), cleared),
        ], text, out _));
        UiSceneItem[] scene = new UiSceneItem[5];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal((0.0, 0.0, 40.0, 30.0), (scene[1].X, scene[1].Y, scene[1].Width, scene[1].Height));
        Assert.Equal((80.0, 0.0), (scene[2].X, scene[2].Y));
        Assert.Equal((40.0, 0.0, 40.0), (scene[3].X, scene[3].Y, scene[3].Width));
        Assert.Equal(30.0, scene[4].Y);
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Patch(UiNodeRef.Existing(fixture.Inserted[1]), UiStyleFields.Position, left with { Float = UiFloat.None })],
            text, out _));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        // In flow now: the right float, the flow root and the cleared block come after it.
        Assert.Equal((80.0, 30.0), (scene[2].X, scene[2].Y));
        Assert.Equal(40.0, scene[4].Y);
    }

    [Fact]
    public void WritingModesGoThroughTheAbi()
    {
        // Document ABI 25: a 300 × 200 vertical-rl block stacks a 50 wide child from the right, 10 in from its margin;
        // a patch of the display back to horizontal-tb stacks it from the top, filling the width.
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle block = Box(300, 200) with { Display = UiDisplay.Block, WritingMode = UiWritingMode.VerticalRl };
        UiStyle child = Box(50, 0) with
        {
            Display = UiDisplay.Block,
            Height = UiLength.Auto,
            Margin = new UiEdgeLengths(UiLength.Points(0), UiLength.Points(0), UiLength.Points(10), UiLength.Points(0)),
            WritingMode = UiWritingMode.VerticalRl,
        };
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Insert(UiNodeRef.None, block), UiOperation.Insert(UiNodeRef.Inserted(0), child)], text, out _));
        UiSceneItem[] scene = new UiSceneItem[2];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal((240.0, 0.0, 50.0, 200.0), (scene[1].X, scene[1].Y, scene[1].Width, scene[1].Height));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [
                UiOperation.Patch(UiNodeRef.Existing(fixture.Inserted[0]), UiStyleFields.Display,
                    block with { WritingMode = UiWritingMode.HorizontalTb }),
                UiOperation.Patch(UiNodeRef.Existing(fixture.Inserted[1]), UiStyleFields.Display,
                    child with { WritingMode = UiWritingMode.HorizontalTb }),
            ], text, out _));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal((0.0, 0.0, 50.0, 0.0), (scene[1].X, scene[1].Y, scene[1].Width, scene[1].Height));
    }

    [Fact]
    public void DirectionGoesThroughTheAbi()
    {
        // Document ABI 27: in a 300 wide rtl block, a 100 wide child 20 from its right margin edge is at 180.
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle block = Box(300, 50) with { Display = UiDisplay.Block, TextDirection = UiTextDirection.Rtl };
        UiStyle child = Box(100, 10) with
        {
            Display = UiDisplay.Block,
            Margin = new UiEdgeLengths(UiLength.Zero, UiLength.Zero, UiLength.Points(20), UiLength.Zero),
            TextDirection = UiTextDirection.Rtl,
        };
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Insert(UiNodeRef.None, block), UiOperation.Insert(UiNodeRef.Inserted(0), child)], text, out _));
        UiSceneItem[] scene = new UiSceneItem[2];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal((180.0, 0.0), (scene[1].X, scene[1].Y));
    }

    [Fact]
    public void ContainmentGoesThroughTheAbi()
    {
        // Document ABI 29: a size-contained block is as tall as its padding whatever its 80 x 40 child, and as its
        // contain-intrinsic-size says with one.
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle block = Box(300, 0) with { Display = UiDisplay.Block, Height = UiLength.Auto };
        UiStyle contained = block with
        {
            Width = UiLength.Auto,
            Padding = UiEdgeLengths.All(UiLength.Points(5)),
            BoxSizing = UiBoxSizing.ContentBox,
            Contain = UiContain.Size,
        };
        UiStyle child = Box(80, 40) with { Display = UiDisplay.Block };
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, block),
            UiOperation.Insert(UiNodeRef.Inserted(0), contained),
            UiOperation.Insert(UiNodeRef.Inserted(1), child),
            UiOperation.Insert(UiNodeRef.Inserted(0), contained with { ContainIntrinsicHeight = UiLength.Points(30) }),
        ], text, out _));
        UiSceneItem[] scene = new UiSceneItem[4];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        Assert.Equal(10.0, scene[1].Height);
        Assert.Equal(40.0, scene[3].Height);
    }

    [Fact]
    public void TransformedBoxesAreReadWhereTheyAreDrawnThroughTheAbi()
    {
        // Document ABI 46: lf_ui_box (264 bytes) ends with the box where it is drawn. A 100 × 50 box scaled by 2 about
        // its centre: laid out at (0, 0), drawn at (-50, -25), 200 × 100.
        Assert.Equal(264, System.Runtime.CompilerServices.Unsafe.SizeOf<UiBox>());
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle root = Box(1000, 600) with { Display = UiDisplay.Block };
        UiStyle scaled = Box(100, 50) with
        {
            Display = UiDisplay.Block,
            Position = UiPosition.Static,
            Transform = new UiTransform(2, 0, 0, 2, 0, 0, -0.5, 0, 0, -0.5),
        };
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, root),
            UiOperation.Insert(UiNodeRef.Inserted(0), scaled),
        ], text, out _));
        UiBox[] boxes = new UiBox[1];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadBoxes([fixture.Inserted[1]], boxes, out _));
        Assert.Equal((0.0, 0.0, 100.0, 50.0), (boxes[0].X, boxes[0].Y, boxes[0].Width, boxes[0].Height));
        Assert.Equal((-50.0, -25.0, 200.0, 100.0),
            (boxes[0].DrawnX, boxes[0].DrawnY, boxes[0].DrawnWidth, boxes[0].DrawnHeight));
    }

    [Fact]
    public void LayoutReadsGoThroughTheAbi()
    {
        // Document ABI 26: a 200 × 100 scroll container 10 from the left, border 2, holding a 300 × 400 box, scrolled
        // by (30, 40): the box is drawn up and left, its offsets as laid out; a node that is not live reads as zero.
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle root = Box(1000, 600) with { Display = UiDisplay.Block };
        UiStyle scroller = Box(200, 100) with
        {
            Display = UiDisplay.Block,
            Overflow = UiOverflow.Hidden,
            Border = new UiEdges(2, 2, 2, 2),
            Margin = new UiEdgeLengths(UiLength.Points(10), UiLength.Zero, UiLength.Zero, UiLength.Zero),
        };
        UiStyle content = Box(300, 400) with { Display = UiDisplay.Block, Position = UiPosition.Static };
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, root),
            UiOperation.Insert(UiNodeRef.Inserted(0), scroller),
            UiOperation.Insert(UiNodeRef.Inserted(1), content),
        ], text, out _));
        UiScroll[] states = new UiScroll[1];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.SetScroll(
            [new UiScroll(fixture.Inserted[1], 30, 40)], states, out _));
        UiBox[] boxes = new UiBox[3];
        Assert.Equal(UiDocumentStatus.BufferTooSmall, fixture.Document.ReadBoxes(
            [fixture.Inserted[1], fixture.Inserted[2], UiNodeId.None], boxes.AsSpan(0, 2), out UiPointerResult small));
        Assert.Equal(3u, small.Count);
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadBoxes(
            [fixture.Inserted[1], fixture.Inserted[2], UiNodeId.None], boxes, out UiPointerResult result));
        Assert.NotEqual(0ul, result.SceneRevision);
        Assert.Equal(UiBoxFlags.LaidOut | UiBoxFlags.Scrolls, boxes[0].Flags);
        Assert.Equal((10.0, 0.0, 200.0, 100.0), (boxes[0].X, boxes[0].Y, boxes[0].Width, boxes[0].Height));
        Assert.Equal((196.0, 96.0, 30.0, 40.0), (boxes[0].ClientWidth, boxes[0].ClientHeight, boxes[0].ScrollX,
            boxes[0].ScrollY));
        Assert.Equal((10.0, 2.0), (boxes[0].Margin.Left, boxes[0].Border.Top));
        Assert.Equal(fixture.Inserted[0], boxes[0].OffsetParent);
        Assert.Equal((12.0 - 30.0, 2.0 - 40.0), (boxes[1].X, boxes[1].Y));
        Assert.Equal((fixture.Inserted[1], 0.0, 0.0), (boxes[1].OffsetParent, boxes[1].OffsetX, boxes[1].OffsetY));
        Assert.Equal(default, boxes[2]);
        // Nothing transforms them: drawn where they are (document ABI 46).
        Assert.Equal((boxes[1].X, boxes[1].Y, boxes[1].Width, boxes[1].Height),
            (boxes[1].DrawnX, boxes[1].DrawnY, boxes[1].DrawnWidth, boxes[1].DrawnHeight));
        UiStyle[] styles = new UiStyle[1];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadStyles([fixture.Inserted[2]], styles, out _));
        Assert.Equal((UiDisplay.Block, UiPosition.Static, UiLength.Points(300)),
            (styles[0].Display, styles[0].Position, styles[0].Width));
    }

    [Fact]
    public void GridStringsGoThroughTheAbi()
    {
        // Document ABI 16: a grid container's track lists and areas and an item's named line, as ranges of the
        // batch's text; a string the syntax refuses is InvalidStyle, a range outside the text InvalidText.
        UiStyle Grid(UiBatchText text, string columns)
        {
            UiStyle grid = Box(300, 100);
            grid.Display = UiDisplay.Grid;
            grid.JustifyContent = UiJustifyContent.Stretch;
            grid.GridAutoFlow = UiGridFlow.Column | UiGridFlow.Dense;
            grid.SetGridTemplate(text.Append(columns), default, text.Append("\"side main\""),
                text.Append("minmax(10px, auto)"));
            return grid;
        }
        using (Fixture fixture = new())
        {
            UiBatchText text = new();
            UiStyle item = Box(10, 10);
            item.GridColumnStart = UiGridLine.NamedLine(text.Append("main"));
            item.GridRowStart = UiGridLine.Line(-1);
            item.GridRowEnd = UiGridLine.Span(2);
            Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [
                UiOperation.Insert(UiNodeRef.None, Grid(text, "[a] 100px repeat(auto-fill, minmax(100px, 1fr)) [b]")),
                UiOperation.Insert(UiNodeRef.Inserted(0), item),
            ], text, out _));
        }
        using (Fixture fixture = new())
        {
            UiBatchText text = new();
            Assert.Equal(UiDocumentStatus.InvalidStyle, fixture.Apply(
                [UiOperation.Insert(UiNodeRef.None, Grid(text, "1fr 4"))], text, out _));
        }
        using (Fixture fixture = new())
        {
            UiBatchText text = new();
            UiStyle grid = Grid(text, "1fr");
            grid.GridTemplateRowsOffset = 1000;
            grid.GridTemplateRowsLength = 4;
            Assert.Equal(UiDocumentStatus.InvalidText, fixture.Apply(
                [UiOperation.Insert(UiNodeRef.None, grid)], text, out _));
        }
    }

    [Fact]
    public void ATableSizesItsColumnsToItsCells()
    {
        using Fixture fixture = new();
        UiBatchText text = new();
        UiStyle root = Box(400, 400);
        root.Display = UiDisplay.Block;
        UiStyle Part(UiDisplay display)
        {
            UiStyle style = UiStyle.Initial;
            style.Display = display;
            return style;
        }
        UiStyle table = Part(UiDisplay.Table);
        table.BorderSpacingX = 2;
        table.BorderSpacingY = 2;
        UiStyle Words(string words)
        {
            UiStyle style = Part(UiDisplay.Block);
            style.SetText(fixture.FontNumber, text.Append(words), new UiTextStyle(16));
            return style;
        }
        UiStyle wide = Part(UiDisplay.TableCell);
        wide.ColumnSpan = 2;
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
        [
            UiOperation.Insert(UiNodeRef.None, root),
            UiOperation.Insert(UiNodeRef.Inserted(0), table),
            UiOperation.Insert(UiNodeRef.Inserted(1), Part(UiDisplay.TableRowGroup)),
            UiOperation.Insert(UiNodeRef.Inserted(2), Part(UiDisplay.TableRow)),
            UiOperation.Insert(UiNodeRef.Inserted(3), Part(UiDisplay.TableCell)),
            UiOperation.Insert(UiNodeRef.Inserted(4), Words("ab")),
            UiOperation.Insert(UiNodeRef.Inserted(3), Part(UiDisplay.TableCell)),
            UiOperation.Insert(UiNodeRef.Inserted(6), Words("cdef")),
            UiOperation.Insert(UiNodeRef.Inserted(2), Part(UiDisplay.TableRow)),
            UiOperation.Insert(UiNodeRef.Inserted(8), wide),
            UiOperation.Insert(UiNodeRef.Inserted(9), Words("g")),
        ], text, out _));
        UiSceneItem[] scene = new UiSceneItem[11];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));
        // Columns 16 and 32 (their cells' text), three spacings of 2: the table is 54 wide, its rows 18 tall.
        Assert.Equal((0.0, 0.0, 54.0, 42.0), (scene[1].X, scene[1].Y, scene[1].Width, scene[1].Height));
        Assert.Equal((20.0, 2.0, 32.0, 18.0), (scene[6].X, scene[6].Y, scene[6].Width, scene[6].Height));
        // The cell spanning both columns: their widths and the spacing between them.
        Assert.Equal((2.0, 22.0, 50.0, 18.0), (scene[9].X, scene[9].Y, scene[9].Width, scene[9].Height));
    }

    [Fact]
    public void SeededSentencesAreSetLikeAnIndependentCSharpSetter()
    {
        using Fixture fixture = new();
        Random random = new(20261122);
        string[] words = ["a", "flex", "box", "lily", "frame", "of", "text", "1234567", "zz"];
        UiBatchText text = new();
        UiStyle column = Box(600, 20_000);
        column.Direction = UiFlexDirection.Column;
        List<UiOperation> operations = [UiOperation.Insert(UiNodeRef.None, column)];
        List<(string Sentence, double Width, UiTextStyle Style)> leaves = [];
        for (int index = 0; index < 120; index++)
        {
            string sentence = string.Join(random.Next(4) == 0 ? "  " : " ",
                Enumerable.Range(0, random.Next(1, 12)).Select(_ => words[random.Next(words.Length)]));
            double width = random.Next(20, 300);
            UiTextStyle style = new(random.Next(3) == 0 ? 24 : 16, random.Next(2) == 0 ? 0 : 1.25,
                random.Next(3) == 0 ? 1 : 0);
            UiStyle leaf = Box(width, 1);
            leaf.Height = UiLength.Auto;
            leaf.SetText(fixture.FontNumber, text.Append(sentence), style);
            leaf.TextRgba = 0x0000_00ff;
            operations.Add(UiOperation.Insert(UiNodeRef.Inserted(0), leaf));
            leaves.Add((sentence, width, style));
        }
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(operations.ToArray(), text, out _));
        UiDisplayList list = new();
        list.Read(fixture.Document);
        UiSceneItem[] scene = new UiSceneItem[leaves.Count + 1];
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReadScene(scene, out _));

        int command = 0;
        for (int index = 0; index < leaves.Count; index++)
        {
            (string sentence, double width, UiTextStyle style) = leaves[index];
            UiSceneItem box = scene[index + 1];
            List<List<(char Character, double X)>> expected = Set(sentence, width, style);
            double scale = style.FontSize / METRICS.PixelSize;
            double lineHeight = style.LineHeight == 0 ? 18 * scale : style.LineHeight * style.FontSize;
            // The half-leading above the content area is floored to a whole pixel, as Chromium does.
            double baseline = Math.Floor((lineHeight - 16 * scale) / 2) + 12 * scale;
            Assert.Equal(expected.Count * lineHeight, box.Height, 9);
            for (int line = 0; line < expected.Count; line++, command++)
            {
                UiPaintCommand paint = list.Commands[command];
                Assert.Equal(UiPaintKind.Text, paint.Kind);
                Assert.Equal(fixture.Inserted[index + 1], paint.Node);
                Assert.Equal((float)(box.Y + line * lineHeight), paint.Rect.Y);
                Assert.Equal((float)(box.Y + line * lineHeight + baseline), paint.Baseline);
                ReadOnlySpan<UiPaintGlyph> glyphs = list.GlyphsOf(paint);
                Assert.Equal(expected[line].Count, glyphs.Length);
                for (int glyph = 0; glyph < glyphs.Length; glyph++)
                {
                    Assert.Equal(expected[line][glyph].Character, (char)glyphs[glyph].Codepoint);
                    Assert.Equal((float)(box.X + expected[line][glyph].X), glyphs[glyph].X, 3);
                }
            }
        }
        Assert.Equal(command, list.Commands.Length);
    }

    /// <summary>The rules, written independently: words split on spaces, greedy lines, positions by sum.</summary>
    private static List<List<(char, double)>> Set(string sentence, double width, UiTextStyle style)
    {
        double scale = style.FontSize / METRICS.PixelSize;
        double Width(char c) => Advance(c) * scale + style.LetterSpacing;
        double space = Width(' ');
        List<List<(char, double)>> lines = [];
        List<(char, double)> current = [];
        double line = 0;
        bool started = false;
        foreach (string word in sentence.Split(' ', StringSplitOptions.RemoveEmptyEntries))
        {
            double wordWidth = word.Sum(Width);
            double start;
            if (!started)
            {
                started = true;
                start = 0;
                line = wordWidth;
            }
            else if (line + space + wordWidth <= width + 1e-7)
            {
                start = line + space;
                line += space + wordWidth;
            }
            else
            {
                lines.Add(current);
                current = [];
                start = 0;
                line = wordWidth;
            }
            double x = start;
            foreach (char c in word)
            {
                current.Add((c, x));
                x += Width(c);
            }
        }
        lines.Add(current);
        return lines;
    }

    private static string Decode(ReadOnlySpan<UiPaintGlyph> glyphs)
    {
        StringBuilder builder = new();
        foreach (UiPaintGlyph glyph in glyphs)
        {
            builder.Append((char)glyph.Codepoint);
        }
        return builder.ToString();
    }

    [Fact]
    public void ReadingAnUnchangedDocumentAllocatesNothing()
    {
        using Fixture fixture = new();
        UiBatchText text = new();
        List<UiOperation> operations = [UiOperation.Insert(UiNodeRef.None, Box(400, 4000))];
        for (int index = 0; index < 100; index++)
        {
            UiStyle row = Box(400, 20, 0x3030_30ff);
            row.SetText(fixture.FontNumber, text.Append($"row {index} of the list"), new UiTextStyle(16));
            row.TextRgba = 0xffff_ffff;
            operations.Add(UiOperation.Insert(UiNodeRef.Inserted(0), row));
        }
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(operations.ToArray(), text, out _));
        UiDisplayList list = new();
        list.Read(fixture.Document);
        // Warm the paths once, then measure.
        list.Read(fixture.Document);
        Assert.False(list.Refresh(fixture.Document));
        long before = GC.GetAllocatedBytesForCurrentThread();
        for (int round = 0; round < 50; round++)
        {
            list.Read(fixture.Document);
            Assert.False(list.Refresh(fixture.Document));
        }
        Assert.Equal(0, GC.GetAllocatedBytesForCurrentThread() - before);
        // A fill and one line per row; the root has no visible background.
        Assert.Equal(200, list.Commands.Length);
    }

    [Fact]
    public void FontsAndTextAreRefusedWhenTheyAreWrong()
    {
        using Fixture fixture = new();
        UiBatchText text = new();
        Assert.Equal(UiDocumentStatus.Ok,
            fixture.Apply([UiOperation.Insert(UiNodeRef.None, Box(100, 100)),
                UiOperation.Insert(UiNodeRef.Inserted(0), Box(10, 10))], text, out _));
        UiNodeRef leaf = UiNodeRef.Existing(fixture.Inserted[1]);
        UiStyle style = UiStyle.Initial;

        // An unknown font names the node.
        style.SetText(7, text.Append("abc"), new UiTextStyle(16));
        Assert.Equal(UiDocumentStatus.InvalidFont,
            fixture.Apply([UiOperation.Patch(leaf, UiStyleFields.Content, style)], text, out UiBatchResult result));
        Assert.Equal(fixture.Inserted[1], result.ErrorNode);
        // A range beyond the text names the operation; so does bad UTF-8, without one.
        style.SetText(fixture.FontNumber, new UiTextRange(1, 9), new UiTextStyle(16));
        Assert.Equal(UiDocumentStatus.InvalidText,
            fixture.Apply([UiOperation.Patch(leaf, UiStyleFields.Content, style)], text, out result));
        Assert.Equal(0u, result.ErrorOperation);
        fixture.Document.ReadScene([], out UiSceneInfo info);
        style.SetText(fixture.FontNumber, new UiTextRange(0, 1), new UiTextStyle(16));
        Assert.Equal(UiDocumentStatus.InvalidText, fixture.Document.Apply(info.DocumentRevision,
            [UiOperation.Patch(leaf, UiStyleFields.Content, style)], [0xff], fixture.Inserted, fixture.Commands, null,
            out _));
        // A text style out of range is an invalid style; a font size of 0 is not (document ABI 40).
        style.SetText(fixture.FontNumber, new UiTextRange(0, 1), new UiTextStyle(-1));
        Assert.Equal(UiDocumentStatus.InvalidStyle,
            fixture.Apply([UiOperation.Patch(leaf, UiStyleFields.Content, style)], text, out _));
        UiStyle unsized = style;
        unsized.SetText(fixture.FontNumber, new UiTextRange(0, 1), new UiTextStyle(0));
        Assert.Equal(UiDocumentStatus.Ok,
            fixture.Apply([UiOperation.Patch(leaf, UiStyleFields.Content, unsized)], text, out _));
        Assert.ThrowsAny<ArgumentException>(() => text.Append("\ud800"));

        // A disposed font cannot be added; one already added outlives its disposal.
        Assert.Equal(UiTextStatus.Ok, fixture.Engine.CreateFont(METRICS, Glyphs(), out RustTextFont? spare));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.AddFont(spare!, out uint second));
        Assert.Equal(2u, second);
        spare!.Dispose();
        Assert.Throws<ObjectDisposedException>(() => fixture.Document.AddFont(spare, out _));
        text.Clear();
        style.SetText(second, text.Append("still here"), new UiTextStyle(16));
        style.TextRgba = 0x0000_00ff;
        Assert.Equal(UiDocumentStatus.Ok,
            fixture.Apply([UiOperation.Patch(leaf, UiStyleFields.Content | UiStyleFields.TextRgba, style)], text,
                out _));
        UiDisplayList list = new();
        list.Read(fixture.Document);
        Assert.Equal(9, list.Glyphs.Length);
    }

    [Fact]
    public void FontsAreRemovedAndReplacedOnceNoNodeNamesThem()
    {
        using Fixture fixture = new();
        Assert.Equal(UiTextStatus.Ok, fixture.Engine.CreateFont(METRICS, Glyphs(), out RustTextFont? created));
        RustTextFont spare = created!;
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.AddFont(spare, out uint second));
        UiBatchText text = new();
        UiStyle leaf = Box(100, 50);
        leaf.SetText(fixture.FontNumber, text.Append("hello"), new UiTextStyle(16));
        leaf.TextRgba = 0x0000_00ff;
        Assert.Equal(UiDocumentStatus.Ok, fixture.Apply(
            [UiOperation.Insert(UiNodeRef.None, Box(200, 100)), UiOperation.Insert(UiNodeRef.Inserted(0), leaf)],
            text, out _));

        // The leaf names the first font; the second is free.
        Assert.Equal(UiDocumentStatus.FontInUse, fixture.Document.RemoveFont(fixture.FontNumber));
        Assert.Equal(UiDocumentStatus.FontInUse, fixture.Document.ReplaceFont(fixture.FontNumber, spare));
        Assert.Equal(UiDocumentStatus.InvalidFont, fixture.Document.RemoveFont(9));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.ReplaceFont(second, fixture.Font));
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.RemoveFont(second));
        Assert.Equal(UiDocumentStatus.InvalidFont, fixture.Document.RemoveFont(second));
        // Its number comes back first; the document's share outlives the font's disposal.
        Assert.Equal(UiDocumentStatus.Ok, fixture.Document.AddFont(spare, out uint again));
        Assert.Equal(second, again);
        spare.Dispose();
        Assert.Throws<ObjectDisposedException>(() => fixture.Document.ReplaceFont(second, spare));
        UiDisplayList list = new();
        list.Read(fixture.Document);
        Assert.Equal(5, list.Glyphs.Length);
    }

    [Fact]
    public void AFontFromAnotherLoadedLibraryIsRefused()
    {
        string directory = Path.Combine(Path.GetTempPath(), "lily-paint-font-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(directory);
        string copy = Path.Combine(directory, Path.GetFileName(RustUiDocumentTests.Library));
        File.Copy(RustUiDocumentTests.Library, copy);
        try
        {
            using Fixture fixture = new();
            using (RustTextEngine other = new(copy))
            {
                Assert.Equal(UiTextStatus.Ok, other.CreateFont(METRICS, Glyphs(), out RustTextFont? foreign));
                Assert.Throws<ArgumentException>(() => fixture.Document.AddFont(foreign!, out _));
            }
        }
        finally
        {
            Directory.Delete(directory, recursive: true);
        }
    }
}
