using System.Collections.Immutable;
using System.Globalization;
using LilyFrame.Layout;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Style.Page;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;
using LayoutLength = LilyFrame.Layout.Length;

namespace LilyFrame.Tests;

public sealed class NativeStyleResolverTests
{
    private static readonly NativeViewport VIEWPORT = new NativeViewport(1000, 800);

    private static readonly NativeStyleOptions METRICS = new NativeStyleOptions
    {
        ZeroAdvance = font => font.FontSize / 2,
    };

    [Fact]
    public void LengthsResolveAgainstOwnFontRootFontAndViewport()
    {
        NativeStyle style = Resolve("style s { font-size: 20px; padding: 1em 2rem 10vw 5vh; width: 50%; " +
            "letter-spacing: 0.1em; radius: 0.5em; gap: 1rem 2em }");

        Assert.Equal(new EdgeLengths(LayoutLength.Points(40), LayoutLength.Points(20), LayoutLength.Points(32),
            LayoutLength.Points(100)), style.Layout.Padding);
        Assert.Equal(LayoutLength.Percent(50), style.Layout.Width);
        Assert.Equal(2, style.Text.LetterSpacing, 9);
        Assert.Equal(new NativeCorners(10, 10, 10, 10), style.Box.Radius);
        Assert.Equal(LayoutLength.Points(16), style.Layout.RowGap);
        Assert.Equal(LayoutLength.Points(40), style.Layout.ColumnGap);
    }

    [Theory]
    [InlineData("1.5em", 24)]
    [InlineData("150%", 24)]
    [InlineData("2rem", 32)]
    [InlineData("10vw", 100)]
    [InlineData("5vh", 40)]
    [InlineData("13px", 13)]
    public void FontSizeResolvesAgainstTheParentFont(string value, double expected)
    {
        Assert.Equal(expected, Resolve($"style s {{ font-size: {value} }}").Text.FontSize, 9);
    }

    [Fact]
    public void ChUsesHostMetricsOfTheNodeFontAndIsAnErrorWithoutThem()
    {
        MossCompilation moss = Compile("style s { font-size: 20px; font-weight: 700; width: 10ch }");
        List<NativeFontQuery> queries = new List<NativeFontQuery>();
        NativeStyleOptions options = new NativeStyleOptions
        {
            ZeroAdvance = font =>
            {
                queries.Add(font);
                return font.FontSize * 0.5;
            },
        };

        NativeStyleResult resolved = NativeStyleResolver.ResolveStyle(moss.Styles, "s", VIEWPORT, options: options);
        NativeStyleResult missing = NativeStyleResolver.ResolveStyle(moss.Styles, "s", VIEWPORT);

        Assert.Equal(LayoutLength.Points(100), resolved.Style!.Layout.Width);
        Assert.Equal(20, Assert.Single(queries).FontSize);
        Assert.Equal(700, queries[0].FontWeight);
        Assert.False(missing.IsSuccess);
        LfDiagnostic diagnostic = Assert.Single(missing.Diagnostics);
        Assert.Equal("LF1205", diagnostic.Code);
        Assert.Equal(1, diagnostic.Location.Line);
        Assert.StartsWith("width: 10ch", moss.Syntax.Source.Slice(diagnostic.Location.Span), StringComparison.Ordinal);
    }

    [Fact]
    public void CssInheritedPropertiesFlowDownAndNothingElseDoes()
    {
        const string moss = """
            style parent {
                font-family: Inter, sans-serif
                font-size: 20px
                font-weight: bold
                line-height: 1.5
                color: #112233
                letter-spacing: 3px
                text-align: center
                cursor: pointer
                ellipsis: true
                background: #ffffff
                padding: 4px
            }
            """;
        NativeNode root = ResolveTree(moss, new Node(NodeKind.Box).WithStyles("parent")
            .WithChildren(new Node(NodeKind.Paragraph).WithProp("text", PropValue.From("x"))));

        NativeTextStyle child = root.Children[0].Style.Text;
        Assert.Equal(new[] { "Inter", "sans-serif" }, child.FontFamily);
        Assert.Equal(20, child.FontSize);
        Assert.Equal(700, child.FontWeight);
        Assert.Equal(NativeLineHeight.Factor(1.5), child.LineHeight);
        Assert.Equal(Color.FromRgb(0x11, 0x22, 0x33), child.Color);
        Assert.Equal(3, child.LetterSpacing);
        Assert.Equal(NativeTextAlign.Center, child.Align);
        Assert.Equal(NativeCursor.Pointer, root.Children[0].Style.Cursor);
        // ellipsis: white-space inherits, text-overflow and overflow do not.
        Assert.True(child.NoWrap);
        Assert.False(child.Ellipsis);
        Assert.Equal(Overflow.Hidden, root.Style.Layout.Overflow);
        Assert.Equal(Overflow.Visible, root.Children[0].Style.Layout.Overflow);
        Assert.Null(root.Children[0].Style.Box.Background);
        Assert.Equal(EdgeLengths.Zero, root.Children[0].Style.Layout.Padding);
    }

    [Fact]
    public void InheritedValuesAreComputedValuesAndPassThroughSeveralLevels()
    {
        // letter-spacing computes to a length: 0.1em at 20px is 2px, and stays 2px under a 40px font.
        const string moss = """
            style top { font-size: 20px; letter-spacing: 0.1em; text-align: end; cursor: help; ellipsis: true }
            style middle { font-size: 40px }
            style reset { text-align: start; cursor: default; ellipsis: false; letter-spacing: 0 }
            """;
        NativeNode root = ResolveTree(moss, new Node(NodeKind.Box).WithStyles("top").WithChildren(
            new Node(NodeKind.Box).WithStyles("middle").WithChildren(
                new Node(NodeKind.Box).WithChildren(new Node(NodeKind.Box).WithStyles("reset")
                    .WithChildren(new Node(NodeKind.Box))))));

        NativeNode[] chain = { root, root.Children[0], root.Children[0].Children[0],
            root.Children[0].Children[0].Children[0], root.Children[0].Children[0].Children[0].Children[0] };
        Assert.Equal(new double[] { 2, 2, 2, 0, 0 }, chain.Select(node => node.Style.Text.LetterSpacing));
        Assert.Equal(new[] { NativeTextAlign.Right, NativeTextAlign.Right, NativeTextAlign.Right,
            NativeTextAlign.Left, NativeTextAlign.Left }, chain.Select(node => node.Style.Text.Align));
        Assert.Equal(new[] { NativeCursor.Help, NativeCursor.Help, NativeCursor.Help, NativeCursor.Default,
            NativeCursor.Default }, chain.Select(node => node.Style.Cursor));
        Assert.Equal(new[] { true, true, true, false, false }, chain.Select(node => node.Style.Text.NoWrap));
        Assert.Equal(new[] { true, false, false, false, false }, chain.Select(node => node.Style.Text.Ellipsis));
    }

    [Fact]
    public void ALinkHasAPointerThatItsRunsInheritOverAnInheritedCursor()
    {
        const string moss = "style p { cursor: help }";
        NativeNode root = ResolveTree(moss, new Node(NodeKind.Paragraph).WithStyles("p").WithChildren(
            new Node(NodeKind.Text).WithProp("text", PropValue.From("a ")),
            new Node(NodeKind.Link).WithProp("href", PropValue.From("/x"))
                .WithChildren(new Node(NodeKind.Text).WithProp("text", PropValue.From("b")))));

        Assert.Equal(NativeCursor.Help, root.Children[0].Style.Cursor);
        Assert.Equal(NativeCursor.Pointer, root.Children[1].Style.Cursor);
        Assert.Equal(NativeCursor.Pointer, root.Children[1].Children[0].Style.Cursor);
    }

    [Fact]
    public void ThePageStyleHoldsTheInitialValuesAboveTheRoot()
    {
        NativeStyle page = NativeStyleResolver.PageStyle(PageDefaults.Standard);

        Assert.Equal(0, page.Text.LetterSpacing);
        Assert.Equal(NativeTextAlign.Left, page.Text.Align);
        Assert.False(page.Text.NoWrap);
        Assert.Equal(NativeCursor.Auto, page.Cursor);
        Assert.Equal(NativeStyleResolver.PageBox, page.Layout);
        Assert.Equal(16, page.Text.FontSize);
    }

    [Fact]
    public void LineHeightInheritsItsComputedValueAsCssDoes()
    {
        // A unitless line height is inherited as a factor; a length or percentage as the computed size.
        const string moss = """
            style factor { font-size: 10px; line-height: 2 }
            style absolute { font-size: 10px; line-height: 150% }
            style big { font-size: 30px }
            """;
        NativeNode factor = ResolveTree(moss, new Node(NodeKind.Box).WithStyles("factor")
            .WithChildren(new Node(NodeKind.Box).WithStyles("big")));
        NativeNode absolute = ResolveTree(moss, new Node(NodeKind.Box).WithStyles("absolute")
            .WithChildren(new Node(NodeKind.Box).WithStyles("big")));

        Assert.Equal(60, factor.Children[0].Style.Text.LineHeightPoints, 9);
        Assert.Equal(15, absolute.Style.Text.LineHeightPoints, 9);
        Assert.Equal(15, absolute.Children[0].Style.Text.LineHeightPoints, 9);
        Assert.Equal(2, factor.Children[0].Style.Text.ToTextStyle().LineHeight, 9);
        Assert.Equal(0.5, absolute.Children[0].Style.Text.ToTextStyle().LineHeight, 9);
    }

    [Fact]
    public void NormalLineHeightIsKeptForTheFontMetricsAndInherited()
    {
        // `normal` is a computed value of its own (CSS): no size until a font's metrics resolve it, inherited as is,
        // whatever the child's font size; a later number replaces it.
        const string moss = """
            style normal { font-size: 10px; line-height: normal }
            style big { font-size: 30px }
            style tight { line-height: 1.1 }
            """;
        NativeNode tree = ResolveTree(moss, new Node(NodeKind.Box).WithStyles("normal")
            .WithChildren(new Node(NodeKind.Box).WithStyles("big"), new Node(NodeKind.Box).WithStyles("tight")));

        Assert.Equal(NativeLineHeight.Normal, tree.Style.Text.LineHeight);
        Assert.Equal(NativeLineHeight.Normal, tree.Children[0].Style.Text.LineHeight);
        Assert.Equal(NativeLineHeight.Factor(1.1), tree.Children[1].Style.Text.LineHeight);
        TextStyle text = tree.Children[0].Style.Text.ToTextStyle();
        Assert.True(text.NormalLineHeight);
        Assert.Equal(0, text.LineHeight);
        Assert.False(tree.Children[1].Style.Text.ToTextStyle().NormalLineHeight);
        Assert.Throws<InvalidOperationException>(() => tree.Style.Text.LineHeightPoints);
    }

    [Fact]
    public void CurrentColorIsTheParentColourInColorAndTheNodeColourElsewhere()
    {
        const string moss = """
            style parent { color: #ff0000 }
            style child { color: currentColor; background: currentColor }
            style own { color: #00ff00; background: currentColor }
            """;
        NativeNode root = ResolveTree(moss, new Node(NodeKind.Box).WithStyles("parent").WithChildren(
            new Node(NodeKind.Box).WithStyles("child"), new Node(NodeKind.Box).WithStyles("own")));

        Assert.Equal(Color.FromRgb(255, 0, 0), root.Children[0].Style.Text.Color);
        Assert.Equal(Color.FromRgb(255, 0, 0), root.Children[0].Style.Box.Background!.Color);
        Assert.Equal(Color.FromRgb(0, 255, 0), root.Children[1].Style.Box.Background!.Color);
    }

    [Theory]
    [InlineData(500, NativeStates.None, "8px")]
    [InlineData(900, NativeStates.None, "24px")]
    [InlineData(500, NativeStates.Hover, "12px")]
    [InlineData(900, NativeStates.Hover, "30px")]
    [InlineData(900, NativeStates.Hover | NativeStates.Disabled, "30px")]
    [InlineData(500, NativeStates.Hover | NativeStates.Disabled, "2px")]
    [InlineData(1300, NativeStates.Disabled, "2px")]
    [InlineData(1300, NativeStates.Focus, "40px")]
    public void DeclarationsApplyInTheBrowsersOrder(double width, NativeStates states, string padding)
    {
        // Base and breakpoint rules (one class) lose to state rules (class + pseudo-class); among state rules the
        // ones outside a breakpoint come first, so @medium:hover beats :disabled.
        const string moss = """
            style s {
                padding: 8px
                :hover { padding: 12px }
                :disabled { padding: 2px }
                @medium { padding: 24px; :hover { padding: 30px } }
                @wide { :focus { padding: 40px } }
            }
            """;

        NativeStyle style = Resolve(moss, new NativeViewport(width, 600), states);

        Assert.Equal(Points(padding), style.Layout.Padding.Top);
    }

    [Theory]
    [InlineData("row", "start", JustifyContent.FlexStart)]
    [InlineData("row", "end", JustifyContent.FlexEnd)]
    [InlineData("row-reverse", "start", JustifyContent.FlexEnd)]
    [InlineData("row-reverse", "end", JustifyContent.FlexStart)]
    [InlineData("column-reverse", "start", JustifyContent.FlexEnd)]
    [InlineData("column", "end", JustifyContent.FlexEnd)]
    [InlineData("row-reverse", "flex-start", JustifyContent.FlexStart)]
    [InlineData("row", "space-evenly", JustifyContent.SpaceEvenly)]
    public void JustifyStartAndEndFollowTheWritingMode(string direction, string justify, JustifyContent expected)
    {
        Assert.Equal(expected,
            Resolve($"style s {{ direction: {direction}; justify: {justify} }}").Layout.JustifyContent);
    }

    [Theory]
    [InlineData("nowrap", "start", Align.FlexStart)]
    [InlineData("wrap", "end", Align.FlexEnd)]
    [InlineData("wrap-reverse", "start", Align.FlexEnd)]
    [InlineData("wrap-reverse", "end", Align.FlexStart)]
    [InlineData("wrap-reverse", "flex-start", Align.FlexStart)]
    [InlineData("wrap-reverse", "stretch", Align.Stretch)]
    public void AlignStartAndEndFollowTheWritingMode(string wrap, string align, Align expected)
    {
        const string template = "style p {{ wrap: {0}; align: {1} }}\nstyle c {{ align-self: {1} }}";
        NativeNode root = ResolveTree(string.Format(CultureInfo.InvariantCulture, template,
            wrap, align), new Node(NodeKind.Box).WithStyles("p").WithChildren(new Node(NodeKind.Box).WithStyles("c")));

        Assert.Equal(expected, root.Style.Layout.AlignItems);
        Assert.Equal(expected, root.Children[0].Style.Layout.AlignSelf);
    }

    [Fact]
    public void EllipsisAndOverflowFollowCssPrecedence()
    {
        // In one block ellipsis wins (later registry property, as the emitted CSS orders it); a higher condition
        // wins whichever property wrote it.
        const string moss = """
            style same { overflow: scroll; ellipsis: true }
            style later { ellipsis: true; :hover { overflow: visible } }
            style off { overflow: auto; ellipsis: false }
            """;
        MossCompilation compilation = Compile(moss);

        NativeStyle same = Resolve(compilation, "same");
        NativeStyle hovered = Resolve(compilation, "later", VIEWPORT, NativeStates.Hover);
        NativeStyle off = Resolve(compilation, "off");

        Assert.Equal(Overflow.Hidden, same.Layout.Overflow);
        Assert.True(same.Text.Ellipsis);
        Assert.True(same.Text.NoWrap);
        Assert.Equal(Overflow.Visible, hovered.Layout.Overflow);
        Assert.True(hovered.Text.Ellipsis);
        Assert.Equal(Overflow.Auto, off.Layout.Overflow);
        Assert.False(off.Text.NoWrap);
    }

    [Fact]
    public void StrokesFollowCssShorthandRules()
    {
        const string moss = """
            style s {
                border: 2px dashed #ff0000
                outline: 3px #00ff00 offset 4px
                :hover { border: none; outline: 1px dotted #0000ff }
                :focus { outline: none }
            }
            """;
        MossCompilation compilation = Compile(moss);

        NativeStyle plain = Resolve(compilation, "s");
        NativeStyle hover = Resolve(compilation, "s", VIEWPORT, NativeStates.Hover);
        NativeStyle focus = Resolve(compilation, "s", VIEWPORT, NativeStates.Focus);

        Assert.Equal(Edges.All(2), plain.Layout.Border);
        Assert.Equal(new NativeBorder(NativeLineStyle.Dashed, Color.FromRgb(255, 0, 0)), plain.Box.Border);
        Assert.Equal(new NativeOutline(3, NativeLineStyle.Solid, Color.FromRgb(0, 255, 0), 4), plain.Box.Outline);
        Assert.Equal(Edges.All(0), hover.Layout.Border);
        Assert.Equal(NativeLineStyle.None, hover.Box.Border.Style);
        // The outline shorthand does not reset outline-offset.
        Assert.Equal(new NativeOutline(1, NativeLineStyle.Dotted, Color.FromRgb(0, 0, 255), 4), hover.Box.Outline);
        Assert.Null(focus.Box.Outline);
    }

    [Fact]
    public void MaxSizesTreatAutoAndNoneAsNoMaximum()
    {
        NativeStyle style = Resolve("style s { max-width: auto; max-height: none; min-width: auto }");

        Assert.Equal(LayoutLength.Auto, style.Layout.MaxWidth);
        Assert.Equal(LayoutLength.Auto, style.Layout.MaxHeight);
        Assert.Equal(LayoutLength.Auto, style.Layout.MinWidth);
    }

    [Theory]
    [InlineData("linear-gradient(90deg, #ff0000, #00ff00, #0000ff)", "0,0.5,1")]
    [InlineData("linear-gradient(90deg, #ff0000 20%, #00ff00, #0000ff)", "0.2,0.6,1")]
    [InlineData("linear-gradient(90deg, #ff0000, #00ff00 10%, #0000ff 5%)", "0,0.1,0.1")]
    [InlineData("linear-gradient(90deg, #ff0000 0, #00ff00, #ffffff, #0000ff 90%)", "0,0.3,0.6,0.9")]
    [InlineData("linear-gradient(0.25turn, #ff0000 -10%, #0000ff 110%)", "-0.1,1.1")]
    public void GradientStopsAreFixedUpAsCssImagesSpecifies(string background, string offsets)
    {
        NativeLinearGradient gradient = Resolve($"style s {{ background: {background} }}").Box.Background!.Gradient!;

        Assert.Equal(90, gradient.AngleDegrees, 9);
        Assert.Equal(offsets.Split(',').Select(text => double.Parse(text, CultureInfo.InvariantCulture)),
            gradient.Stops.Select(stop => Math.Round(stop.Offset, 9)));
    }

    [Fact]
    public void NamedColoursHaveTheirCssValues()
    {
        Assert.Equal(Color.FromRgb(102, 51, 153), Resolve("style s { color: rebeccapurple }").Text.Color);
        Assert.Equal(Color.Transparent, Resolve("style s { background: transparent }").Box.Background!.Color);
        Assert.Equal(0x66339980u, NativeColors.ToRgba(new Color(0x66, 0x33, 0x99, 0.502)));
        Assert.Equal(0x000000FFu, NativeColors.ToRgba(Color.FromRgb(0, 0, 0)));
    }

    [Fact]
    public void KindsAndRolesSetTheDefaultsTheBaseStylesheetSets()
    {
        Node page = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Paragraph).WithChildren(
                new Node(NodeKind.Text).WithProp("text", PropValue.From("a ")),
                new Node(NodeKind.Link).WithProp("href", PropValue.From("/x"))
                    .WithChildren(new Node(NodeKind.Text).WithProp("text", PropValue.From("b")))),
            new Node(NodeKind.Link).WithProp("href", PropValue.From("/y")).WithProp("text", PropValue.From("c")),
            new Node(NodeKind.Image).WithProp("src", PropValue.From("/i.png")).WithProp("alt", PropValue.From("i")),
            new Node(NodeKind.List).WithChildren(new Node(NodeKind.ListItem)),
            new Node(NodeKind.Divider));

        NativeNode root = ResolveTree("style unused { }", page);

        Assert.Equal("""
            $ Box Box -
              $[0] Paragraph TextBlock -
                $[0][0] Text InlineRun -
                $[0][1] Link InlineRun -
                  $[0][1][0] Text InlineRun -
              $[1] Link TextBlock -
              $[2] Image Image -
              $[3] List Box -
                $[3][0] ListItem Box -
              $[4] Divider Box -

            """.Replace("\r\n", "\n", StringComparison.Ordinal), NativeStyleResolver.Dump(root));
        Assert.Equal(Display.Flex, root.Style.Layout.Display);
        Assert.Equal(Display.Block, root.Children[0].Style.Layout.Display);
        Assert.True(root.Children[0].Children[1].Style.Text.Underline);
        Assert.True(root.Children[0].Children[1].Children[0].Style.Text.Underline);
        Assert.False(root.Children[0].Children[0].Style.Text.Underline);
        Assert.Equal(NativeCursor.Pointer, root.Children[1].Style.Cursor);
        Assert.Equal(Display.Block, root.Children[2].Style.Layout.Display);
        Assert.Equal(Display.Flex, root.Children[3].Style.Layout.Display);
        Assert.Equal(Display.Flex, root.Children[4].Style.Layout.Display);
    }

    [Fact]
    public void InlineRunsInheritWhiteSpaceFromTheirText()
    {
        const string moss = "style p { ellipsis: true }\nstyle run { color: #ff0000; font-size: 2em }";
        NativeNode root = ResolveTree(moss, new Node(NodeKind.Paragraph).WithStyles("p")
            .WithChildren(new Node(NodeKind.Text).WithStyles("run").WithProp("text", PropValue.From("x"))));

        NativeTextStyle run = root.Children[0].Style.Text;
        Assert.True(run.NoWrap);
        Assert.False(run.Ellipsis);
        Assert.Equal(32, run.FontSize);
    }

    [Fact]
    public void TheLayoutTreeHasThePageBoxMeasuredLeavesAndNoInlineRuns()
    {
        Node page = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Paragraph).WithProp("text", PropValue.From("hello "))
                .WithChildren(new Node(NodeKind.Text).WithProp("text", PropValue.From("world"))),
            new Node(NodeKind.Box));
        MossCompilation compilation = Compile("style s { }");
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(compilation, page, VIEWPORT);
        List<string> measured = new List<string>();

        LayoutNode layout = NativeLayoutTree.Build(tree, node =>
        {
            measured.Add(node.Path);
            return new FixedMeasurer(new LayoutSize(30, 12));
        });
        LayoutBox box = LayoutEngine.Calculate(layout, NativeLayoutTree.Constraints(VIEWPORT));

        Assert.Equal(NativeLayoutTree.PageBoxId, layout.Id);
        Assert.Equal(Display.Block, layout.Style.Display);
        Assert.Equal(new[] { "$[0]" }, measured);
        LayoutNode root = Assert.Single(layout.Children);
        Assert.Equal(new[] { "$[0]", "$[1]" }, root.Children.Select(child => child.Id));
        Assert.Empty(root.Children[0].Children);
        Assert.Equal(new LayoutRect(0, 0, 1000, 12), box.Children[0].Bounds);
        Assert.Equal(new LayoutRect(0, 0, 30, 12), box.Children[0].Children[0].Bounds);
        Assert.Throws<ArgumentException>(() => NativeLayoutTree.Build(NativeStyleResolver.ResolveTree(
            Compile("style s { transform: rotate(1deg) }"), new Node(NodeKind.Box).WithStyles("s"), VIEWPORT)));
    }

    [Fact]
    public void StatesComeFromTheHostByNodePath()
    {
        MossCompilation compilation = Compile("style s { opacity: 1; :hover { opacity: 0.5 } }");
        Node page = new Node(NodeKind.Box).WithChildren(new Node(NodeKind.Box).WithStyles("s"),
            new Node(NodeKind.Box).WithStyles("s"));
        NativeStyleOptions options = new NativeStyleOptions
        {
            States = (_, path) => path == "$[1]" ? NativeStates.Hover : NativeStates.None,
        };

        NativeNode root = NativeStyleResolver.ResolveTree(compilation, page, VIEWPORT, options).Root!;

        Assert.Equal(1, root.Children[0].Style.Box.Opacity);
        Assert.Equal(0.5, root.Children[1].Style.Box.Opacity);
    }

    [Fact]
    public void PageDefaultsStartTheInheritedValues()
    {
        NativeStyleOptions options = new NativeStyleOptions
        {
            Defaults = new PageDefaults
            {
                FontFamily = ImmutableArray.Create("Inter"),
                FontSize = 20,
                LineHeight = 1.5,
                FontWeight = 300,
                Color = Color.FromRgb(1, 2, 3),
            },
        };

        NativeStyle style = NativeStyleResolver.ResolveStyle(Compile("style s { width: 1rem }").Styles, "s",
            VIEWPORT, options: options).Style!;

        Assert.Equal(new[] { "Inter" }, style.Text.FontFamily);
        Assert.Equal(20, style.Text.FontSize);
        Assert.Equal(30, style.Text.LineHeightPoints, 9);
        Assert.Equal(300, style.Text.FontWeight);
        Assert.Equal(Color.FromRgb(1, 2, 3), style.Text.Color);
        Assert.Equal(LayoutLength.Points(20), style.Layout.Width);
        Assert.Throws<ArgumentException>(() => NativeStyleResolver.ResolveStyle(Compile("style s { }").Styles, "s",
            VIEWPORT, options: new NativeStyleOptions { Defaults = new PageDefaults { FontSize = 0 } }));
    }

    [Fact]
    public void ResolutionIsDeterministic()
    {
        string path = Path.Combine(AppContext.BaseDirectory, "Fixtures", "showcase.moss");
        MossCompilation compilation = MossCompiler.Compile(File.ReadAllText(path), path);
        foreach (string name in compilation.Styles.Styles.Select(style => style.Name))
        {
            NativeStyle first = Resolve(compilation, name, new NativeViewport(500, 500), NativeStates.Hover, METRICS);
            NativeStyle second = Resolve(compilation, name, new NativeViewport(500, 500), NativeStates.Hover, METRICS);
            Assert.Equal(first.Layout, second.Layout);
            Assert.Equal(first.Text with { FontFamily = default }, second.Text with { FontFamily = default });
            Assert.Equal(first.Text.FontFamily, second.Text.FontFamily);
        }
    }

    public static TheoryData<string, string, Node> DiagnosticCases()
    {
        Node box = new Node(NodeKind.Box).WithStyles("s");
        Node deep = new Node(NodeKind.Box);
        for (int depth = 1; depth <= NativeStyleResolver.MaximumNodeDepth; depth++)
        {
            deep = new Node(NodeKind.Box).WithChildren(deep);
        }

        return new TheoryData<string, string, Node>
        {
            { "LF1201", "style s { transform: rotate(4deg) }", box },
            { "LF1201", "style s { @medium { :hover { filter: blur(2px) } } }", box },
            { "LF1202", "style s { padding: 4px }", new Node(NodeKind.Paragraph)
                .WithChildren(new Node(NodeKind.Text).WithStyles("s")) },
            { "LF1203", "style s { display: flex }", new Node(NodeKind.Paragraph).WithStyles("s") },
            { "LF1204", "style s { align: baseline }", box },
            { "LF1204", "style s { radius: 50% }", box },
            { "LF1204", "style s { background: linear-gradient(90deg, #000000 10px, #ffffff) }", box },
            { "LF1205", "style s { max-width: 60ch }", box },
            { "LF1207", "style s { :first-child { width: 1px } }", box },
            { "LF1207", "page { div { width: 1px } }\nstyle s { }", box },
            { "LF4001", "style s { }", new Node(NodeKind.Button).WithProp("text", PropValue.From("Go")) },
            { "LF4002", "style s { }", new Node(NodeKind.Box).WithStyles("missing") },
            { "LF4003", "style s { }\nstyle t { }", new Node(NodeKind.Box).WithStyles("s", "t") },
            { "LF4004", "style s { }", deep },
        };
    }

    [Theory]
    [MemberData(nameof(DiagnosticCases))]
    public void EveryNativeDiagnosticHasATriggeringCaseAndNoPartialTree(string code, string moss, Node root)
    {
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(Compile(moss), root, VIEWPORT);

        Assert.False(tree.IsSuccess);
        Assert.Null(tree.Root);
        LfDiagnostic diagnostic = Assert.Single(tree.Diagnostics, item => item.Code == code);
        Assert.Equal(LfSeverity.Error, diagnostic.Severity);
        Assert.False(string.IsNullOrEmpty(diagnostic.Why));
        Assert.False(string.IsNullOrEmpty(diagnostic.Help));
        Assert.StartsWith("$", diagnostic.Message, StringComparison.Ordinal);
        if (code.StartsWith("LF12", StringComparison.Ordinal))
        {
            // Style diagnostics point at the declaration in the .moss source.
            Assert.True(diagnostic.Location.Span.Length > 0);
        }
    }

    [Fact]
    public void TheDiagnosticCatalogueIsExactlyTheTriggeredCodes()
    {
        string[] triggered = DiagnosticCases().Select(row => (string)row[0]).Distinct().Order().ToArray();

        Assert.Equal(NativeStyleDiagnostics.All.Select(item => item.Code).Order().ToArray(), triggered);
    }

    [Fact]
    public void BlockContainersAcceptVerticalMarginsWhichBothEnginesCollapse()
    {
        // LF1206 is retired: LilyFrame.Layout and the Rust core collapse block margins as CSS does; the
        // margin-collapse flex.json fixtures of MossLayoutParityTests check the boxes against Chromium.
        const string moss = "style s { display: block }\nstyle c { margin: 8px auto; padding: 8px }";
        Node root = new Node(NodeKind.Box).WithStyles("s").WithChildren(new Node(NodeKind.Box).WithStyles("c"));

        Assert.True(NativeStyleResolver.ResolveTree(Compile(moss), root, VIEWPORT).IsSuccess);
    }

    [Fact]
    public void MossErrorsFailClosed()
    {
        MossCompilation broken = MossCompiler.Compile("style s { colour: red }");

        NativeStyleTree tree = NativeStyleResolver.ResolveTree(broken, new Node(NodeKind.Box), VIEWPORT);

        Assert.Null(tree.Root);
        Assert.Contains(tree.Diagnostics, diagnostic => diagnostic.Code == "LF1101");
        Assert.False(NativeStyleResolver.ResolveStyle(broken.Styles, "missing", VIEWPORT).IsSuccess);
    }

    [Fact]
    public void TheNativeMapCoversExactlyTheNativeSupportedRegistryProperties()
    {
        Assert.Equal(
            PropertyRegistry.All.Where(p => p.NativeSupported).Select(p => p.Name).Order(StringComparer.Ordinal),
            NativePropertyMap.All.Select(mapping => mapping.Name).Order(StringComparer.Ordinal));
        Assert.All(PropertyRegistry.All.Where(p => !p.NativeSupported),
            p => Assert.Null(NativePropertyMap.Find(p.Name)));
        Assert.All(PropertyRegistry.All.Where(p => p.ValueKind == StyleValueKind.Keyword && p.NativeSupported),
            p => Assert.Equal(p.Keywords.Order(StringComparer.Ordinal),
                NativePropertyMap.KeywordsByProperty[p.Name].Order(StringComparer.Ordinal)));
        // Every inherited property has a native meaning (inheritance itself is checked against CSS in
        // MossNativeConsistencyTests).
        Assert.All(PropertyRegistry.InheritedNames, name => Assert.NotNull(NativePropertyMap.Find(name)));
    }

    internal static MossCompilation Compile(string moss)
    {
        MossCompilation compilation = MossCompiler.Compile(moss, "test.moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        return compilation;
    }

    private static NativeStyle Resolve(string moss) => Resolve(Compile(moss), "s");

    private static NativeStyle Resolve(string moss, NativeViewport viewport, NativeStates states) =>
        Resolve(Compile(moss), "s", viewport, states);

    private static NativeStyle Resolve(MossCompilation compilation, string name, NativeViewport? viewport = null,
        NativeStates states = NativeStates.None, NativeStyleOptions? options = null)
    {
        NativeStyleResult result = NativeStyleResolver.ResolveStyle(compilation.Styles, name,
            viewport ?? VIEWPORT, states, options);
        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        return result.Style!;
    }

    private static NativeNode ResolveTree(string moss, Node root)
    {
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(Compile(moss), root, VIEWPORT);
        Assert.True(tree.IsSuccess, string.Join("\n", tree.Diagnostics));
        return tree.Root!;
    }

    private static LayoutLength Points(string px) =>
        LayoutLength.Points(double.Parse(px[..^2], CultureInfo.InvariantCulture));

    private sealed class FixedMeasurer(LayoutSize size) : IContentMeasurer
    {
        public LayoutSize Measure(MeasureRequest request) => size;
    }
}
