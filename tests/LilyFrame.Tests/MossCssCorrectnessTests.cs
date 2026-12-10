using System.Text.RegularExpressions;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Page;
using LilyFrame.Style.Values;

namespace LilyFrame.Tests;

/// <summary>
/// MOSS never emits a declaration a browser would drop: a dropped declaration silently lets a lower one apply,
/// which no native target can reproduce. These tests cover the build-time length rules, the max-size keyword and
/// the order of an atom shared by two registry properties.
/// </summary>
public sealed class MossCssCorrectnessTests
{
    [Theory]
    [InlineData("padding: -4px")]
    [InlineData("padding: 4px -1px")]
    [InlineData("gap: -2px")]
    [InlineData("width: -10px")]
    [InlineData("min-height: -1em")]
    [InlineData("max-width: -5%")]
    [InlineData("basis: -1px")]
    [InlineData("radius: -3px")]
    [InlineData("font-size: -12px")]
    [InlineData("border: -1px #ffffff")]
    [InlineData("outline: -2px #ffffff")]
    [InlineData("shadow: 0 0 -4px #000000")]
    [InlineData("width: 1fr")]
    [InlineData("margin: 1fr")]
    [InlineData("line-height: 2fr")]
    [InlineData("background: linear-gradient(90deg, #000000 1fr, #ffffff)")]
    [InlineData("border: 10% #ffffff")]
    [InlineData("outline: 2px #ffffff offset 5%")]
    [InlineData("shadow: 10% 0 #000000")]
    [InlineData("letter-spacing: 10%")]
    public void DeclarationsABrowserWouldDropAreBuildErrors(string declaration)
    {
        MossCompilation compilation = MossCompiler.Compile($"style s {{ {declaration} }}");

        LfDiagnostic diagnostic = Assert.Single(compilation.Diagnostics);
        Assert.Equal("LF1102", diagnostic.Code);
        Assert.Contains("browser would drop", diagnostic.Help, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("margin: -4px auto")]
    [InlineData("letter-spacing: -0.5px")]
    [InlineData("shadow: -2px -2px 4px -1px #000000")]
    [InlineData("outline: 2px #ffffff offset -2px")]
    [InlineData("background: linear-gradient(90deg, #000000 -10%, #ffffff 110%)")]
    [InlineData("padding: 10%")]
    [InlineData("width: 50%")]
    [InlineData("font-size: 120%")]
    [InlineData("line-height: 150%")]
    [InlineData("line-height: normal")]
    [InlineData("gap: 5%")]
    [InlineData("grid: repeat(2, 1fr)")]
    public void ValuesCssAcceptsStillCompile(string declaration)
    {
        MossCompilation compilation = MossCompiler.Compile($"style s {{ {declaration} }}");

        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
    }

    [Theory]
    [InlineData("max-width", "auto", "none")]
    [InlineData("max-height", "auto", "none")]
    [InlineData("max-width", "none", "none")]
    [InlineData("max-width", "40px", "40px")]
    [InlineData("min-width", "auto", "auto")]
    public void MaxSizesNeverEmitAuto(string property, string value, string css)
    {
        CssEmission emission = AtomicCssEmitter.Emit(MossCompiler.Compile($"style s {{ {property}: {value} }}")
            .Styles);

        Assert.Contains($"{{{property}:{css};}}", emission.Css, StringComparison.Ordinal);
    }

    [Fact]
    public void AnAtomSharedByTwoPropertiesIsOrderedByTheLaterOne()
    {
        // `a` registers overflow:hidden first (from `overflow`); `b` reuses it from `ellipsis`. The shared atom must
        // still come after `overflow:visible`, or `b` would show its overflow instead of clipping.
        CssEmission emission = AtomicCssEmitter.Emit(MossCompiler.Compile(
            "style a { overflow: hidden }\nstyle b { overflow: visible; ellipsis: true }").Styles);

        int hidden = emission.Css.IndexOf("{overflow:hidden;}", StringComparison.Ordinal);
        int visible = emission.Css.IndexOf("{overflow:visible;}", StringComparison.Ordinal);
        Assert.True(visible >= 0 && hidden > visible, emission.Css);
        Assert.Equal(emission.ClassesFor("a").Single(),
            emission.ClassesFor("b").Single(name => emission.Css.Contains("." + name + "{overflow:hidden;}",
                StringComparison.Ordinal)));
    }

    [Fact]
    public void TheBaseStylesheetGivesEachRoleItsDisplay()
    {
        string css = PageBaseStylesheet.Css(PageDefaults.Standard);

        Assert.Contains(":where(div,ul,ol,li,hr,iframe){display:flex}", css, StringComparison.Ordinal);
        Assert.Contains(":where(span,h1,h2,h3,h4,h5,h6,p,a){display:block}", css, StringComparison.Ordinal);
        Assert.Contains(":where(img){display:block}", css, StringComparison.Ordinal);
        Assert.Contains(":where(span,h1,h2,h3,h4,h5,h6,p,a)>:where(span,a){display:inline}", css,
            StringComparison.Ordinal);
        Assert.Contains(":where(body){margin:0;display:block}", css, StringComparison.Ordinal);
        // Inherited properties start from their CSS initial values on html and are never reset below it.
        Assert.Contains("letter-spacing:normal;text-align:start;white-space:normal;cursor:auto;", css,
            StringComparison.Ordinal);
        Assert.All(new[] { "letter-spacing:", "text-align:", "white-space:", "cursor:auto" },
            declaration => Assert.Single(Regex.Matches(css, Regex.Escape(declaration))));
        Assert.All(NodeRoles.All, info => Assert.All(info.WebElements, element =>
            Assert.Contains(element, css, StringComparison.Ordinal)));
        Assert.Equal(css, PageBaseStylesheet.Css(PageDefaults.Standard));
    }

    [Theory]
    [InlineData(0, 1.2, 400)]
    [InlineData(16, -1, 400)]
    [InlineData(16, 1.2, 450)]
    [InlineData(double.NaN, 1.2, 400)]
    public void InvalidPageDefaultsAreProgrammerErrors(double fontSize, double lineHeight, int fontWeight)
    {
        PageDefaults defaults = new PageDefaults
        {
            FontSize = fontSize,
            LineHeight = lineHeight,
            FontWeight = fontWeight,
        };

        Assert.Throws<ArgumentException>(() => PageBaseStylesheet.Css(defaults));
        Assert.Throws<ArgumentException>(() => PageBaseStylesheet.Css(PageDefaults.Standard with
        {
            FontFamily = System.Collections.Immutable.ImmutableArray<string>.Empty,
        }));
        Assert.Throws<ArgumentException>(() => PageBaseStylesheet.Css(PageDefaults.Standard with
        {
            Color = new Color(0, 0, 0, 2),
        }));
    }

    [Fact]
    public void RolesAreKindsUnderTheirParent()
    {
        Assert.Equal(NodeRole.TextBlock, NodeRoles.Of(Model.Nodes.NodeKind.Text, Model.Nodes.NodeKind.Box));
        Assert.Equal(NodeRole.InlineRun, NodeRoles.Of(Model.Nodes.NodeKind.Text, Model.Nodes.NodeKind.Paragraph));
        Assert.Equal(NodeRole.InlineRun, NodeRoles.Of(Model.Nodes.NodeKind.Link, Model.Nodes.NodeKind.Heading));
        Assert.Equal(NodeRole.TextBlock, NodeRoles.Of(Model.Nodes.NodeKind.Link, null));
        Assert.Equal(NodeRole.Box, NodeRoles.Of(Model.Nodes.NodeKind.ListItem, Model.Nodes.NodeKind.List));
        Assert.Equal(NodeRole.Image, NodeRoles.Of(Model.Nodes.NodeKind.Image, Model.Nodes.NodeKind.Box));
        Assert.False(NodeRoles.IsSupported(Model.Nodes.NodeKind.Button));
        Assert.Throws<ArgumentException>(() => NodeRoles.Of(Model.Nodes.NodeKind.Row, null));
    }
}
