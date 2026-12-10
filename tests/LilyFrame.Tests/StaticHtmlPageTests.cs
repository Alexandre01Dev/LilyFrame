using System.Collections.Immutable;
using System.Text.RegularExpressions;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Page;
using LilyFrame.Style.Values;
using LilyFrame.Web;
using LilyFrame.Web.Diagnostics;

namespace LilyFrame.Tests;

public sealed class StaticHtmlPageTests
{
    private const string MOSS = """
        breakpoints { compact: 0px; medium: 768px }
        style page { padding: 24px; gap: 12px; direction: column; @compact { padding: 12px } }
        style title { font-size: 2rem; font-weight: 700 }
        style link { color: #1f5e4b; :hover { color: #123f33 } :focus { outline: 2px #1f5e4b offset 2px } }
        """;

    [Fact]
    public void EmitsACompletePageWithAtomicClassesAndAnExternalStylesheet()
    {
        MossCompilation styles = MossCompiler.Compile(MOSS, "site.moss");
        Node root = new Node(NodeKind.Box).WithStyles("page").WithChildren(
            new Node(NodeKind.Heading).WithStyles("title").WithProp("level", PropValue.From(1.0))
                .WithProp("text", PropValue.From("Hello")),
            new Node(NodeKind.Paragraph).WithChildren(
                new Node(NodeKind.Text).WithProp("text", PropValue.From("Read ")),
                new Node(NodeKind.Link).WithStyles("link").WithProp("href", PropValue.From("/docs"))
                    .WithProp("text", PropValue.From("the docs"))));

        HtmlPageResult page = StaticHtmlEmitter.EmitPage(root, styles,
            new HtmlPageOptions("Docs & more") { Language = "fr-CA", StylesheetHref = "assets/site.css" });

        Assert.True(page.IsSuccess, string.Join("\n", page.Diagnostics));
        CssEmission css = AtomicCssEmitter.Emit(styles.Styles);
        string Classes(string style) => string.Join(" ", css.ClassesFor(style));
        Assert.Equal(
            "<!doctype html>\n<html lang=\"fr-CA\">\n<head>\n<meta charset=\"utf-8\">\n" +
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n" +
            "<title>Docs &amp; more</title>\n<link rel=\"stylesheet\" href=\"assets/site.css\">\n</head>\n" +
            $"<body><div class=\"{Classes("page")}\"><h1 class=\"{Classes("title")}\">Hello</h1>" +
            $"<p><span>Read </span><a class=\"{Classes("link")}\" href=\"/docs\">the docs</a></p></div></body>\n" +
            "</html>\n",
            page.Html);
        Assert.Equal("@layer lf-page{" + PageBaseStylesheet.Css(PageDefaults.Standard) + "}\n" + css.Css + "\n",
            page.Css);
        Assert.Equal("assets/site.css", page.StylesheetHref);
    }

    [Fact]
    public void ThePageNeverInlinesStylesOrEmitsScript()
    {
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(
            new Node(NodeKind.Box).WithStyles("page").WithChildren(new Node(NodeKind.Box).WithStyles("title")),
            MossCompiler.Compile(MOSS), new HtmlPageOptions("Plain"));

        Assert.True(page.IsSuccess);
        Assert.DoesNotContain("<style", page.Html!, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("style=", page.Html!, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("<script", page.Html!, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotMatch(new Regex(" on[a-z]+=", RegexOptions.IgnoreCase), page.Html!);
        Assert.Single(Regex.Matches(page.Html!, "<link "));
    }

    [Fact]
    public void ANodeWithoutStyleOrWithAnEmptyStyleHasNoClassAttribute()
    {
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(
            new Node(NodeKind.Box).WithChildren(new Node(NodeKind.Box).WithStyles("empty")),
            MossCompiler.Compile("style empty { }"), new HtmlPageOptions("Empty"));

        Assert.True(page.IsSuccess, string.Join("\n", page.Diagnostics));
        Assert.Contains("<body><div><div></div></div></body>", page.Html!, StringComparison.Ordinal);
    }

    [Fact]
    public void TheBaseStylesheetComesFirstAndHasZeroSpecificity()
    {
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box).WithStyles("page"),
            MossCompiler.Compile(MOSS), new HtmlPageOptions("Order"));
        string baseCss = PageBaseStylesheet.Css(PageDefaults.Standard);

        Assert.StartsWith("@layer lf-page{" + baseCss + "}", page.Css!, StringComparison.Ordinal);
        Assert.All(Regex.Matches(baseCss, "(^|})([^{}]+)\\{").Select(match => match.Groups[2].Value),
            selector => Assert.Matches("^:where\\([^)]*\\)(>:where\\([^)]*\\))?$", selector));
    }

    [Fact]
    public void PageDefaultsAreWrittenOnTheRootElement()
    {
        PageDefaults defaults = new PageDefaults
        {
            FontFamily = ImmutableArray.Create("Inter Display", "sans-serif"),
            FontSize = 18,
            LineHeight = 1.5,
            FontWeight = 300,
            Color = new Color(1, 2, 3, 0.5),
        };

        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box), MossCompiler.Compile(""),
            new HtmlPageOptions("Defaults") { Defaults = defaults });

        Assert.StartsWith(":where(html){font-family:\"Inter Display\", sans-serif;font-size:18px;line-height:1.5;" +
            "font-weight:300;color:rgba(1, 2, 3, 0.5);", page.Css!, StringComparison.Ordinal);
    }

    [Fact]
    public void OutputIsDeterministic()
    {
        Node root = new Node(NodeKind.Box).WithStyles("page");
        HtmlPageResult first = StaticHtmlEmitter.EmitPage(root, MossCompiler.Compile(MOSS), new HtmlPageOptions("A"));
        HtmlPageResult second = StaticHtmlEmitter.EmitPage(root, MossCompiler.Compile(MOSS), new HtmlPageOptions("A"));

        Assert.Equal(first.Html, second.Html);
        Assert.Equal(first.Css, second.Css);
    }

    [Fact]
    public void MossErrorsFailClosedWithTheirDiagnostics()
    {
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box),
            MossCompiler.Compile("style s { colour: red }"), new HtmlPageOptions("Broken"));

        Assert.False(page.IsSuccess);
        Assert.Null(page.Html);
        Assert.Null(page.Css);
        Assert.Contains(page.Diagnostics, diagnostic => diagnostic.Code == "LF1101");
    }

    // Sheets that compile but cannot be emitted as CSS: two properties write overflow at one keyframe offset
    // (LF1122); a token exports the keyframes name `fade.in` as a literal word (LF1125).
    public static TheoryData<string, string> EmissionOnlyErrors() => new()
    {
        { "@keyframes fade { from { overflow: visible } 0% { ellipsis: true } } style page { animation: fade 1s }",
            "LF1122" },
        { "tokens { motion: fade.in 1s } @keyframes fade.in { from { opacity: 0 } } style page { animation: motion }",
            "LF1125" },
    };

    [Theory]
    [MemberData(nameof(EmissionOnlyErrors))]
    public void CssEmissionErrorsFailClosedInsteadOfAnUnstyledPage(string source, string code)
    {
        MossCompilation styles = MossCompiler.Compile(source, "site.moss");
        Assert.True(styles.IsSuccess, string.Join("\n", styles.Diagnostics));

        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box).WithStyles("page"), styles,
            new HtmlPageOptions("Emission"));

        Assert.False(page.IsSuccess);
        Assert.Null(page.Html);
        Assert.Null(page.Css);
        Assert.Contains(page.Diagnostics, diagnostic => diagnostic.Code == code && diagnostic.IsError);
    }

    [Fact]
    public void WebOnlyPropertiesStillRenderAndKeepTheirInformation()
    {
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box).WithStyles("s"),
            MossCompiler.Compile("style s { transform: rotate(2deg) }"), new HtmlPageOptions("Tier 2"));

        Assert.True(page.IsSuccess);
        Assert.Contains("transform:rotate(2deg);", page.Css!, StringComparison.Ordinal);
        LfDiagnostic info = Assert.Single(page.Diagnostics);
        Assert.Equal("LF1118", info.Code);
        Assert.Equal(LfSeverity.Info, info.Severity);
    }

    [Fact]
    public void FragmentRulesStillApplyToPages()
    {
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(
            new Node(NodeKind.Box).WithChildren(new Node(NodeKind.Image).WithProp("src", PropValue.From("/a.png"))),
            MossCompiler.Compile(MOSS), new HtmlPageOptions("A11y"));

        Assert.False(page.IsSuccess);
        Assert.Contains(page.Diagnostics, diagnostic => diagnostic.Code == StaticHtmlDiagnostics.Accessibility);
    }

    public static TheoryData<string, Node, HtmlPageOptions> PageDiagnosticCases() => new()
    {
        { StaticHtmlPageDiagnostics.UnknownStyle, new Node(NodeKind.Box).WithStyles("missing"),
            new HtmlPageOptions("Unknown") },
        { StaticHtmlPageDiagnostics.MultipleStyles, new Node(NodeKind.Box).WithStyles("page", "title"),
            new HtmlPageOptions("Two") },
        { StaticHtmlPageDiagnostics.InvalidPageOption, new Node(NodeKind.Box), new HtmlPageOptions(" ") },
        { StaticHtmlPageDiagnostics.InvalidPageOption, new Node(NodeKind.Box),
            new HtmlPageOptions("Lang") { Language = "english please" } },
        { StaticHtmlPageDiagnostics.InvalidPageOption, new Node(NodeKind.Box),
            new HtmlPageOptions("Defaults") { Defaults = new PageDefaults { FontWeight = 450 } } },
    };

    [Theory]
    [MemberData(nameof(PageDiagnosticCases))]
    public void PageDiagnosticsFailClosed(string code, Node root, HtmlPageOptions options)
    {
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(root, MossCompiler.Compile(MOSS), options);

        Assert.False(page.IsSuccess);
        Assert.Null(page.Html);
        Assert.Null(page.Css);
        LfDiagnostic diagnostic = Assert.Single(page.Diagnostics);
        Assert.Equal(code, diagnostic.Code);
        Assert.False(string.IsNullOrEmpty(diagnostic.Help));
    }

    [Fact]
    public void ThePageCatalogueIsExactlyTheTriggeredCodes()
    {
        Assert.Equal(
            StaticHtmlPageDiagnostics.All.Select(item => item.Code).Order(StringComparer.Ordinal),
            PageDiagnosticCases().Select(row => (string)row[0]!).Distinct().Order(StringComparer.Ordinal));
        Assert.Empty(StaticHtmlPageDiagnostics.All.Select(item => item.Code)
            .Intersect(StaticHtmlDiagnostics.All.Select(item => item.Code)));
    }

    [Theory]
    [InlineData("styles.css", true)]
    [InlineData("assets/site-1.2.css", true)]
    [InlineData("/static/app.css", true)]
    [InlineData("https://cdn.example.com/app.css", true)]
    [InlineData("../app.css", false)]
    [InlineData("./app.css", false)]
    [InlineData("a b.css", false)]
    [InlineData("app.css?v=1", false)]
    [InlineData("app.css#x", false)]
    [InlineData("http://example.com/app.css", false)]
    [InlineData("//cdn.example.com/app.css", false)]
    [InlineData("javascript:alert(1)", false)]
    [InlineData("assets\\app.css", false)]
    [InlineData("assets//app.css", false)]
    [InlineData("", false)]
    public void TheStylesheetHrefIsAPlainAssetPathAnAbsolutePathOrHttps(string href, bool accepted)
    {
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box), MossCompiler.Compile(MOSS),
            new HtmlPageOptions("Href") { StylesheetHref = href });

        Assert.Equal(accepted, page.IsSuccess);
        if (!accepted)
        {
            Assert.Equal(StaticHtmlPageDiagnostics.InvalidPageOption, Assert.Single(page.Diagnostics).Code);
        }
    }

    [Fact]
    public void FragmentEmissionStillRejectsStyles()
    {
        HtmlEmissionResult fragment = StaticHtmlEmitter.Emit(new Node(NodeKind.Box).WithStyles("page"));

        Assert.False(fragment.IsSuccess);
        Assert.Equal(StaticHtmlDiagnostics.UnsupportedFeature, Assert.Single(fragment.Diagnostics).Code);
    }
}
