using System.Collections.Immutable;
using System.Globalization;
using System.Text;
using LilyFrame.Layout;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Core;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Style.Values;
using LilyFrame.UI.Interop;
using LayoutLength = LilyFrame.Layout.Length;

namespace LilyFrame.Tests;

/// <summary>The bridge from resolved MOSS to the Rust core's document, without loading the core: the mapping of
/// every field, the batch's shape, and every diagnostic. MossCoreParityTests (LilyFrame.Style.Core.Tests) applies
/// the batches to the real core.</summary>
public sealed class NativeCoreBridgeTests
{
    private static readonly NativeViewport VIEWPORT = new NativeViewport(800, 600);

    private static readonly CoreBridgeOptions FONTS = new CoreBridgeOptions
    {
        Fonts = ImmutableArray.Create(new CoreFontFace("Courier New", 400, 1), new CoreFontFace("courier new", 700, 2),
            new CoreFontFace("sans-serif", 400, 3)),
    };

    [Fact]
    public void CoreEnumerationsListTheLayoutMembersInDeclarationOrder()
    {
        AssertSameMembers<Display, UiDisplay>();
        AssertSameMembers<FlexDirection, UiFlexDirection>();
        AssertSameMembers<FlexWrap, UiFlexWrap>();
        AssertSameMembers<JustifyContent, UiJustifyContent>();
        AssertSameMembers<Align, UiAlign>();
        AssertSameMembers<AlignContent, UiAlignContent>();
        AssertSameMembers<Position, UiPosition>();
        AssertSameMembers<Overflow, UiOverflow>();
        AssertSameMembers<BoxSizing, UiBoxSizing>();
        AssertSameMembers<Layout.LengthUnit, UiLengthUnit>();
    }

    [Fact]
    public void EveryLayoutFieldRoundTripsThroughTheCoreStyle()
    {
        // Seeded: every enumeration member and every length unit, in random combinations.
        Random random = new Random(4101);
        for (int draw = 0; draw < 300; draw++)
        {
            LayoutStyle layout = new LayoutStyle
            {
                Display = Pick<Display>(random),
                Direction = Pick<FlexDirection>(random),
                Wrap = Pick<FlexWrap>(random),
                JustifyContent = Pick<JustifyContent>(random),
                AlignItems = (Align)random.Next(1, Enum.GetValues<Align>().Length),
                AlignSelf = Pick<Align>(random),
                AlignContent = Pick<AlignContent>(random),
                Position = Pick<Position>(random),
                Overflow = Pick<Overflow>(random),
                BoxSizing = Pick<BoxSizing>(random),
                Order = random.Next(-5, 5),
                Grow = random.Next(0, 4) / 2.0,
                Shrink = random.Next(0, 4) / 2.0,
                AspectRatio = random.Next(3) == 0 ? null : 0.5 + random.Next(4),
                Basis = AnyLength(random),
                Width = AnyLength(random),
                Height = AnyLength(random),
                MinWidth = AnyLength(random),
                MinHeight = AnyLength(random),
                MaxWidth = AnyLength(random),
                MaxHeight = AnyLength(random),
                RowGap = AnyLength(random),
                ColumnGap = AnyLength(random),
                Padding = new EdgeLengths(AnyLength(random), AnyLength(random), AnyLength(random), AnyLength(random)),
                Margin = new EdgeLengths(AnyLength(random), AnyLength(random), AnyLength(random), AnyLength(random)),
                Inset = new EdgeLengths(AnyLength(random), AnyLength(random), AnyLength(random), AnyLength(random)),
                Border = new Edges(random.Next(4), random.Next(4), random.Next(4), random.Next(4)),
            };

            UiStyle ui = NativeCoreBridge.ToUiStyle(NativeOf(layout));

            Assert.Equal(layout, ToLayout(ui));
        }
    }

    [Fact]
    public void ThePaintTheCoreCarriesMapsExactly()
    {
        NativeStyle style = NativeOf(new LayoutStyle()) with
        {
            Box = new NativeBoxPaint(new NativeBackground(new Color(10, 20, 30, 0.5), null),
                new NativeBorder(NativeLineStyle.Solid, Color.FromRgb(1, 2, 3)), new NativeCorners(1, 2, 3, 4),
                ImmutableArray<NativeShadow>.Empty, 1, null),
        };

        UiStyle ui = NativeCoreBridge.ToUiStyle(style);

        Assert.Equal(0x0A141E80u, ui.Rgba);
        Assert.Equal(0x010203FFu, ui.BorderRgba);
        Assert.Equal(new UiCorners(1, 2, 3, 4), ui.Radii);
        Assert.Equal(NativeColors.ToRgba(style.Text.Color), ui.TextRgba);
        Assert.Equal(UiContentKind.None, ui.ContentKind);
        Assert.Equal(UiFocus.None, ui.Focus);

        UiStyle gradient = NativeCoreBridge.ToUiStyle(style with
        {
            Box = style.Box with
            {
                Background = new NativeBackground(null, new NativeLinearGradient(90,
                    ImmutableArray.Create(new NativeGradientStop(Color.FromRgb(0, 0, 0), 0)))),
                Border = new NativeBorder(NativeLineStyle.None, Color.FromRgb(9, 9, 9)),
            },
        });
        Assert.Equal(0u, gradient.Rgba);
        Assert.Equal(0u, gradient.BorderRgba);
    }

    [Theory]
    [InlineData(Overflow.Visible, 0)]
    [InlineData(Overflow.Hidden, 0)]
    [InlineData(Overflow.Clip, 0)]
    [InlineData(Overflow.Scroll, 15)]
    [InlineData(Overflow.Auto, 15)]
    public void ScrollbarsAreReservedOnlyByScrollContainers(Overflow overflow, double expected)
    {
        Node page = new Node(NodeKind.Box).WithStyles("s");
        string value = overflow.ToString().ToLowerInvariant();
        CoreBatch batch = Batch(overflow == Overflow.Clip ? "style s { }" : $"style s {{ overflow: {value} }}", page,
            new CoreBridgeOptions { ScrollbarWidth = 15 });

        Assert.Equal(overflow == Overflow.Clip ? 0 : expected, batch.Operations[1].Style.ScrollbarWidth);
        Assert.Equal(0, batch.Operations[0].Style.ScrollbarWidth);
    }

    [Fact]
    public void ThePageBecomesOneInsertBatchUnderAPageBoxSizedToTheViewport()
    {
        const string moss = """
            style page { direction: column; padding: 8px; background: #ffffff }
            style title { font-family: "Courier New"; font-size: 20px; line-height: 30px; letter-spacing: 1px }
            style body { font-family: Inter, "Courier New"; font-weight: bold; line-height: 1.5 }
            """;
        Node page = new Node(NodeKind.Box).WithStyles("page").WithChildren(
            new Node(NodeKind.Heading).WithStyles("title").WithProp("level", PropValue.From(1.0))
                .WithProp("text", PropValue.From("Hello")),
            new Node(NodeKind.Paragraph).WithStyles("body").WithProp("text", PropValue.From("Read "))
                .WithChildren(new Node(NodeKind.Text).WithProp("text", PropValue.From("on"))),
            new Node(NodeKind.Link).WithStyles("title").WithProp("href", PropValue.From("/docs"))
                .WithProp("text", PropValue.From("Docs")).WithProp("label", PropValue.From("Documentation")),
            new Node(NodeKind.Image).WithProp("src", PropValue.From("/a.png")).WithProp("alt", PropValue.From("A")),
            new Node(NodeKind.List).WithChildren(new Node(NodeKind.ListItem).WithProp("hidden", PropValue.From(true))),
            new Node(NodeKind.Paragraph));

        CoreBatch batch = Batch(moss, page, FONTS);

        Assert.True(batch.IsSuccess, string.Join("\n", batch.Diagnostics));
        Assert.Equal(new[] { "page", "$", "$[0]", "$[1]", "$[2]", "$[3]", "$[4]", "$[4][0]", "$[5]" },
            batch.Nodes.Select(entry => entry.Path));
        Assert.Equal(new[] { -1, 0, 1, 1, 1, 1, 1, 6, 1 }, batch.Operations.Select(operation =>
            operation.Parent.Kind == UiNodeRefKind.None ? -1 : (int)operation.Parent.Operation));
        Assert.All(batch.Operations, operation => Assert.Equal(UiOperationKind.Insert, operation.Kind));

        UiStyle pageBox = batch.Operations[0].Style;
        Assert.Equal(UiDisplay.Block, pageBox.Display);
        Assert.Equal(UiLength.Points(800), pageBox.Width);

        UiStyle heading = batch.Operations[2].Style;
        Assert.Equal(UiContentKind.Text, heading.ContentKind);
        Assert.Equal(1u, heading.Font);
        Assert.Equal("Hello", Text(batch, heading.TextOffset, heading.TextLength));
        Assert.Equal((20.0, 1.5, 1.0), (heading.FontSize, heading.LineHeight, heading.LetterSpacing));
        Assert.Equal(UiRole.Heading, heading.Role);

        // The runs join their block's text; Inter has no face, Courier New bold does.
        UiStyle paragraph = batch.Operations[3].Style;
        Assert.Equal("Read on", Text(batch, paragraph.TextOffset, paragraph.TextLength));
        Assert.Equal(2u, paragraph.Font);
        Assert.Equal((16.0, 1.5), (paragraph.FontSize, paragraph.LineHeight));
        Assert.Equal(UiRole.Text, paragraph.Role);

        UiStyle link = batch.Operations[4].Style;
        Assert.Equal((UiRole.Link, UiFocus.Focusable, 0), (link.Role, link.Focus, link.TabIndex));
        Assert.Equal("Documentation", Text(batch, link.LabelOffset, link.LabelLength));

        UiStyle image = batch.Operations[5].Style;
        Assert.Equal((UiContentKind.Measured, UiRole.Image), (image.ContentKind, image.Role));
        Assert.Equal("A", Text(batch, image.LabelOffset, image.LabelLength));
        Assert.Equal(image.Content, batch.Nodes[5].ContentKey);
        Assert.True(batch.HasMeasuredContent);

        Assert.Equal(UiRole.List, batch.Operations[6].Style.Role);
        Assert.Equal((UiRole.ListItem, UiAccess.Hidden), (batch.Operations[7].Style.Role,
            batch.Operations[7].Style.Access));
        // An empty text block is an empty box: it needs no font.
        Assert.Equal(UiContentKind.None, batch.Operations[8].Style.ContentKind);
        Assert.Equal(0xFFFFFFFFu, batch.Operations[1].Style.Rgba);
    }

    [Fact]
    public void TextCarriesNowrapAlignmentLinesOfNoHeightAndNegativeSpacing()
    {
        const string moss = """
            style clip { ellipsis: true }
            style s { font-family: "Courier New"; line-height: 1.2; text-align: center }
            style flat { font-family: "Courier New"; line-height: 0; letter-spacing: -1px; text-align: justify }
            """;
        Node page = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Box).WithStyles("clip").WithChildren(new Node(NodeKind.Paragraph).WithStyles("s")
                .WithProp("text", PropValue.From("a b"))),
            new Node(NodeKind.Paragraph).WithStyles("flat").WithProp("text", PropValue.From("c d")));

        CoreBatch batch = Batch(moss, page, FONTS);

        Assert.True(batch.IsSuccess, string.Join("\n", batch.Diagnostics));
        // An ancestor's ellipsis: nowrap is inherited, and carried (document ABI 11).
        UiStyle centred = batch.Operations[batch.Nodes.Single(entry => entry.Path == "$[0][0]").Operation].Style;
        Assert.Equal((UiWhiteSpace.NoWrap, UiTextAlign.Center, UiLineHeightUnit.Number),
            (centred.WhiteSpace, centred.TextAlign, centred.LineHeightUnit));
        UiStyle flat = batch.Operations[batch.Nodes.Single(entry => entry.Path == "$[1]").Operation].Style;
        Assert.Equal((0.0, UiLineHeightUnit.Number, -1.0, UiTextAlign.Justify, UiWhiteSpace.Normal),
            (flat.LineHeight, flat.LineHeightUnit, flat.LetterSpacing, flat.TextAlign, flat.WhiteSpace));
    }

    public static TheoryData<string, string, Node> ErrorCases()
    {
        Node deep = new Node(NodeKind.Box);
        for (int level = 1; level < NativeStyleResolver.MaximumNodeDepth; level++)
        {
            deep = new Node(NodeKind.Box).WithChildren(deep);
        }

        const string mono = "font-family: \"Courier New\"; line-height: 1.2";
        Node Paragraph(string style, string text = "a b") =>
            new Node(NodeKind.Paragraph).WithStyles(style).WithProp("text", PropValue.From(text));
        return new TheoryData<string, string, Node>
        {
            { "LF4101", $"style s {{ {mono} }}\nstyle big {{ font-size: 30px }}", Paragraph("s").WithChildren(
                new Node(NodeKind.Text).WithStyles("big").WithProp("text", PropValue.From("x"))) },
            { "LF4102", "style s { font-family: Inter; line-height: 1.2 }", Paragraph("s") },
            { "LF4102", $"style s {{ {mono}; font-weight: 300 }}", Paragraph("s") },
            { "LF4103", $"style s {{ {mono} }}", Paragraph("s").WithChildren(new Node(NodeKind.Link)
                .WithProp("href", PropValue.From("/x")).WithProp("text", PropValue.From("x"))) },
            { "LF4104", "style s { }", deep },
        };
    }

    [Theory]
    [MemberData(nameof(ErrorCases))]
    public void WhatTheCoreWouldLayOutOrExposeDifferentlyFailsClosed(string code, string moss, Node page)
    {
        CoreBatch batch = Batch(moss, page, FONTS);

        Assert.False(batch.IsSuccess);
        Assert.Empty(batch.Operations);
        Assert.Empty(batch.Nodes);
        LfDiagnostic diagnostic = Assert.Single(batch.Diagnostics, item => item.IsError);
        Assert.Equal(code, diagnostic.Code);
        Assert.StartsWith("$", diagnostic.Message, StringComparison.Ordinal);
        Assert.False(string.IsNullOrEmpty(diagnostic.Why));
        Assert.False(string.IsNullOrEmpty(diagnostic.Help));
        // A failed batch refuses to apply before it looks at its document, so no real document is needed here.
        Assert.Throws<InvalidOperationException>(() => batch.Apply(null!));
    }

    public static TheoryData<string, string, CoreGapHandling> GapCases() => new()
    {
        { "shadow: 0 2px 4px #000000", "box-shadow", CoreGapHandling.HostDraws },
        { "outline: 2px #ff0000 offset 2px", "outline", CoreGapHandling.HostDraws },
        { "cursor: pointer", "cursor", CoreGapHandling.HostHandles },
        { "transition: opacity 100ms", "transition", CoreGapHandling.HostHandles },
        { "background: linear-gradient(90deg, #000000, #ffffff)", "background", CoreGapHandling.NotCarried },
        { "border: 1px dashed #000000", "border-style", CoreGapHandling.NotCarried },
        { "opacity: 0.5", "opacity", CoreGapHandling.NotCarried },
        { "overflow: scroll", "overflow", CoreGapHandling.NotCarried },
        { "overflow: auto", "overflow", CoreGapHandling.NotCarried },
    };

    [Theory]
    [MemberData(nameof(GapCases))]
    public void ValuesTheCoreDoesNotCarryAreReportedWithWhoTakesCareOfThem(string declaration, string field,
        CoreGapHandling handling)
    {
        Node page = new Node(NodeKind.Box).WithChildren(new Node(NodeKind.Paragraph).WithStyles("s")
            .WithProp("text", PropValue.From("a")));

        CoreBatch batch = Batch($"style s {{ font-family: \"Courier New\"; line-height: 1.2; {declaration} }}", page,
            FONTS);

        Assert.True(batch.IsSuccess, string.Join("\n", batch.Diagnostics));
        CoreGap gap = Assert.Single(batch.Gaps);
        Assert.Equal(("$[0]", field, handling), (gap.Path, gap.Field, gap.Handling));
        LfDiagnostic diagnostic = Assert.Single(batch.Diagnostics);
        Assert.Equal(handling switch
        {
            CoreGapHandling.HostDraws => "LF4110",
            CoreGapHandling.HostHandles => "LF4111",
            _ => "LF4112",
        }, diagnostic.Code);
        Assert.Equal(handling == CoreGapHandling.NotCarried ? LfSeverity.Warning : LfSeverity.Info,
            diagnostic.Severity);
        Assert.Contains(field, diagnostic.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void SemanticAndTextGapsAreReportedToo()
    {
        const string moss = """
            style t { font-family: "Courier New"; line-height: 1.2 }
            style red { color: #ff0000 }
            """;
        Node page = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Heading).WithStyles("t").WithProp("level", PropValue.From(2.0))
                .WithProp("text", PropValue.From("H")),
            new Node(NodeKind.Divider),
            new Node(NodeKind.Link).WithStyles("t").WithProp("href", PropValue.From("/x"))
                .WithProp("text", PropValue.From("x")),
            new Node(NodeKind.Paragraph).WithStyles("t").WithChildren(
                new Node(NodeKind.Text).WithStyles("red").WithProp("text", PropValue.From("r"))));

        CoreBatch batch = Batch(moss, page, FONTS);

        Assert.True(batch.IsSuccess, string.Join("\n", batch.Diagnostics));
        Assert.Equal(new[]
            {
                ("$[0]", "aria-level", CoreGapHandling.NotCarried),
                ("$[1]", "role", CoreGapHandling.NotCarried),
                ("$[2]", "cursor", CoreGapHandling.HostHandles),
                ("$[2]", "text-decoration", CoreGapHandling.HostDraws),
                ("$[3][0]", "color", CoreGapHandling.NotCarried),
            },
            batch.Gaps.Select(gap => (gap.Path, gap.Field, gap.Handling)).OrderBy(item => item.Path,
                StringComparer.Ordinal).ThenBy(item => item.Field, StringComparer.Ordinal));
        // One diagnostic per field and handling, naming how many nodes carry it.
        Assert.Equal(5, batch.Diagnostics.Length);
        Assert.Contains(batch.Diagnostics, item => item.Message.Contains("`aria-level` on 1 node",
            StringComparison.Ordinal));
    }

    [Fact]
    public void TheCatalogueIsExactlyTheTriggeredCodes()
    {
        IEnumerable<string> triggered = ErrorCases().Select(row => (string)row[0]!)
            .Concat(new[] { "LF4110", "LF4111", "LF4112" });

        Assert.Equal(CoreBridgeDiagnostics.All.Select(item => item.Code).Order(StringComparer.Ordinal),
            triggered.Distinct().Order(StringComparer.Ordinal));
        Assert.Empty(CoreBridgeDiagnostics.All.Select(item => item.Code)
            .Intersect(NativeStyleDiagnostics.All.Select(item => item.Code)));
    }

    [Fact]
    public void AnUnresolvedTreeIsAProgrammerError()
    {
        NativeStyleTree failed = NativeStyleResolver.ResolveTree(MossCompiler.Compile("style s { colour: red }"),
            new Node(NodeKind.Box), VIEWPORT);

        Assert.Throws<ArgumentException>(() => NativeCoreBridge.BuildInsertBatch(failed));
        Assert.Throws<ArgumentOutOfRangeException>(() => NativeCoreBridge.ToUiStyle(
            NativeOf(new LayoutStyle()), double.NaN));
    }

    internal static CoreBatch Batch(string moss, Node page, CoreBridgeOptions options)
    {
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(NativeStyleResolverTests.Compile(moss), page,
            VIEWPORT);
        Assert.True(tree.IsSuccess, string.Join("\n", tree.Diagnostics));
        return NativeCoreBridge.BuildInsertBatch(tree, options);
    }

    private static string Text(CoreBatch batch, uint offset, uint length) =>
        Encoding.UTF8.GetString(batch.Utf8.Slice((int)offset, (int)length));

    private static NativeStyle NativeOf(LayoutStyle layout)
    {
        NativeStyle page = NativeStyleResolver.PageStyle(LilyFrame.Style.Page.PageDefaults.Standard);
        return page with { Layout = layout };
    }

    private static T Pick<T>(Random random) where T : struct, Enum
    {
        T[] values = Enum.GetValues<T>();
        return values[random.Next(values.Length)];
    }

    private static LayoutLength AnyLength(Random random) => random.Next(3) switch
    {
        0 => LayoutLength.Auto,
        1 => LayoutLength.Points(random.Next(0, 50) / 4.0),
        _ => LayoutLength.Percent(random.Next(0, 100)),
    };

    private static LayoutStyle ToLayout(UiStyle ui) => new LayoutStyle
    {
        Display = (Display)ui.Display,
        Direction = (FlexDirection)ui.Direction,
        Wrap = (FlexWrap)ui.Wrap,
        JustifyContent = (JustifyContent)ui.JustifyContent,
        AlignItems = (Align)ui.AlignItems,
        AlignSelf = (Align)ui.AlignSelf,
        AlignContent = (AlignContent)ui.AlignContent,
        Position = (Position)ui.Position,
        Overflow = (Overflow)ui.Overflow,
        BoxSizing = (BoxSizing)ui.BoxSizing,
        Order = ui.Order,
        Grow = ui.Grow,
        Shrink = ui.Shrink,
        AspectRatio = ui.AspectRatio == 0 ? null : ui.AspectRatio,
        Basis = ToLength(ui.Basis),
        Width = ToLength(ui.Width),
        Height = ToLength(ui.Height),
        MinWidth = ToLength(ui.MinWidth),
        MinHeight = ToLength(ui.MinHeight),
        MaxWidth = ToLength(ui.MaxWidth),
        MaxHeight = ToLength(ui.MaxHeight),
        RowGap = ToLength(ui.RowGap),
        ColumnGap = ToLength(ui.ColumnGap),
        Padding = ToEdges(ui.Padding),
        Margin = ToEdges(ui.Margin),
        Inset = ToEdges(ui.Inset),
        Border = new Edges(ui.Border.Left, ui.Border.Top, ui.Border.Right, ui.Border.Bottom),
    };

    private static LayoutLength ToLength(UiLength length) => length.Unit switch
    {
        UiLengthUnit.Auto => LayoutLength.Auto,
        UiLengthUnit.Points => LayoutLength.Points(length.Value),
        _ => LayoutLength.Percent(length.Value),
    };

    private static EdgeLengths ToEdges(UiEdgeLengths edges) =>
        new EdgeLengths(ToLength(edges.Left), ToLength(edges.Top), ToLength(edges.Right), ToLength(edges.Bottom));

    /// <summary>
    /// The core's enumeration starts with the layout's members, in its order and with its values (the bridge casts one
    /// to the other); the core may go on with members of its own (<c>UiDisplay.Inline</c> since document ABI 13, the
    /// size keywords, <c>Clip</c>, <c>Balance</c>…), which the layout never gives it.
    /// </summary>
    private static void AssertSameMembers<TLayout, TUi>() where TLayout : struct, Enum where TUi : struct, Enum
    {
        string[] layout = Enum.GetNames<TLayout>();
        Assert.Equal(layout, Enum.GetNames<TUi>().Take(layout.Length));
        Assert.Equal(Enum.GetValues<TLayout>().Select(value => Convert.ToUInt32(value, CultureInfo.InvariantCulture)),
            Enum.GetValues<TUi>().Take(layout.Length).Select(value => Convert.ToUInt32(value, CultureInfo.InvariantCulture)));
    }
}
