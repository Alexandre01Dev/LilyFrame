using LillyFrame.Model.Diagnostics;
using LillyFrame.Model.Nodes;
using LillyFrame.Web;
using LillyFrame.Web.Diagnostics;

namespace LillyFrame.Tests;

public sealed class XmlCompatibleMarkupImporterTests
{
    [Fact]
    public void ImportsSupportedTagsAttributesAndMixedContentInSourceOrder()
    {
        const string source = "<div id=\"main\"><h1>Frogs &amp; 🐸</h1>" +
            "<p>Read <a href=\"/guide\" aria-label=\"Guide\">the guide</a> next.</p>" +
            "<ol><li>first</li><li><span>second</span></li></ol>" +
            "<img src=\"/frog.png\" alt=\"A frog\"/><hr/></div>";

        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source, "fixtures/markup.xml");

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Same(source, result.Source);
        Assert.Empty(result.Diagnostics);
        Assert.NotNull(result.Node);
        Assert.Equal(NodeKind.Box, result.Node.Kind);
        Assert.Equal("main", ((StringProp)result.Node.GetProp("id")!).Value);
        Assert.Equal("Frogs & 🐸Read the guide next.firstsecond", result.Node.TextContent());

        HtmlEmissionResult emitted = StaticHtmlEmitter.Emit(result.Node);
        Assert.True(emitted.IsSuccess, string.Join("\n", emitted.Diagnostics));
        string decodedHtml = System.Net.WebUtility.HtmlDecode(Assert.IsType<string>(emitted.Html));
        Assert.Contains("<h1><span>Frogs & 🐸</span></h1>", decodedHtml, StringComparison.Ordinal);
        Assert.Contains("<p><span>Read </span><a aria-label=\"Guide\" href=\"/guide\">" +
            "<span>the guide</span></a><span> next.</span></p>", decodedHtml, StringComparison.Ordinal);
        Assert.Contains("<ol><li><span>first</span></li><li><span><span>second</span></span></li></ol>",
            decodedHtml, StringComparison.Ordinal);
        Assert.Contains("<img src=\"/frog.png\" alt=\"A frog\"><hr>", decodedHtml, StringComparison.Ordinal);
        Assert.All(result.Diagnostics, diagnostic => Assert.Equal("fixtures/markup.xml", diagnostic.Location.FilePath));
    }

    [Fact]
    public void MapsTheExactExternalAnchorAttributePairToTheEmitterSafeLinkForm()
    {
        const string source = "<a href=\"https://example.test/guide\" target=\"_blank\" " +
            "rel=\"noopener noreferrer\">Guide</a>";

        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        string html = Assert.IsType<string>(StaticHtmlEmitter.Emit(result.Node!).Html);
        Assert.Contains("target=\"_blank\" rel=\"noopener noreferrer\"", html, StringComparison.Ordinal);
    }

    [Fact]
    public void PreservesOriginalSourceExactlyOnSuccessAndFailure()
    {
        string successfulSource = "<div>one &amp; two</div>";
        MarkupImportResult successful = XmlCompatibleMarkupImporter.Import(successfulSource);
        string rejectedSource = "<div class=\"keep-me\"></div>";
        MarkupImportResult rejected = XmlCompatibleMarkupImporter.Import(rejectedSource);

        Assert.Same(successfulSource, successful.Source);
        Assert.Same(rejectedSource, rejected.Source);
        Assert.True(successful.IsSuccess, string.Join("\n", successful.Diagnostics));
        Assert.False(rejected.IsSuccess);
        Assert.NotNull(successful.Node);
        Assert.Null(rejected.Node);
        Assert.Empty(successful.Diagnostics);
        Assert.Contains(rejected.Diagnostics,
            diagnostic => diagnostic.Code == MarkupImportDiagnostics.UnsupportedConstruct);
    }

    [Fact]
    public void DecodesOnlyXmlPredefinedAndValidNumericReferencesWithMatchingText()
    {
        const string source = "<p>A &amp; B &lt; C &gt; &quot;D&quot; &apos;E&apos; &#x1F438; &#65;</p>";

        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Equal("A & B < C > \"D\" 'E' 🐸 A", result.Node!.TextContent());
        Assert.Contains("A & B < C > \"D\" 'E' 🐸 A",
            System.Net.WebUtility.HtmlDecode(StaticHtmlEmitter.Emit(result.Node).Html), StringComparison.Ordinal);
    }

    [Fact]
    public void PreservesTextWhitespaceAndMixedContentOrderWithoutTrimming()
    {
        const string source = "<p>  first\n line <a href=\"/next\">middle</a>\tlast  </p>";

        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Equal("  first\n line middle\tlast  ", result.Node!.TextContent());
        Assert.Collection(result.Node.Children,
            first => Assert.Equal("  first\n line ", ((StringProp)first.GetProp("text")!).Value),
            link => Assert.Equal(NodeKind.Link, link.Kind),
            last => Assert.Equal("\tlast  ", ((StringProp)last.GetProp("text")!).Value));
        string html = StaticHtmlEmitter.Emit(result.Node).Html!;
        Assert.True(html.IndexOf("first", StringComparison.Ordinal) < html.IndexOf("middle", StringComparison.Ordinal));
        Assert.True(html.IndexOf("middle", StringComparison.Ordinal) < html.IndexOf("last", StringComparison.Ordinal));
    }

    [Theory]
    [InlineData("<div/>")]
    [InlineData("<span/>")]
    [InlineData("<p/>")]
    [InlineData("<h2/>")]
    [InlineData("<a href=\"/x\"/>")]
    [InlineData("<ul/>")]
    [InlineData("<ol/>")]
    [InlineData("<li/>")]
    public void RejectsSelfClosingSyntaxOnNonVoidHtmlElements(string source)
    {
        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Node);
        Assert.Contains(result.Diagnostics,
            diagnostic => diagnostic.Code == MarkupImportDiagnostics.UnsupportedConstruct);
    }

    [Theory]
    [InlineData("<hr/>")]
    [InlineData("<img src=\"/image.png\" alt=\"A picture\"/>")]
    [InlineData("<img src=\"/image.png\" alt=\"\"/>")]
    public void AcceptsOnlySerializedSafeXmlEmptyVoidElements(string source)
    {
        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.NotNull(result.Node);
        Assert.True(StaticHtmlEmitter.Emit(result.Node).IsSuccess);
    }

    [Theory]
    [InlineData("<div><p>one<p>two</div>")]
    [InlineData("<p unquoted=value></p>")]
    [InlineData("<p>&nbsp;</p>")]
    [InlineData("<p>&#x80;</p>")]
    [InlineData("<p>\u0080</p>")]
    [InlineData("<img src=\"/image.png\" alt=\"ok\"></img>")]
    public void RejectsHtml5RecoveryAndNonXmlOrAmbiguousEntitySyntax(string source)
    {
        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Node);
        Assert.NotEmpty(result.Diagnostics);
    }

    [Theory]
    [InlineData("<section>Safe text</section>")]
    [InlineData("<DIV>Safe text</DIV>")]
    [InlineData("<div class=\"safe\"></div>")]
    [InlineData("<div style=\"color: red\"></div>")]
    [InlineData("<div onclick=\"go()\"></div>")]
    [InlineData("<div data-safe=\"yes\"></div>")]
    [InlineData("<div ID=\"main\"></div>")]
    [InlineData("<p role=\"note\">text</p>")]
    [InlineData("<a href=\"/x\" target=\"_blank\">x</a>")]
    [InlineData("<a href=\"/x\" rel=\"noopener noreferrer\">x</a>")]
    [InlineData("<a href=\"/x\" target=\"_blank\" rel=\"nofollow\">x</a>")]
    public void RejectsUnknownTagsAndUnmappedOrPartialAttributes(string source)
    {
        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Node);
        Assert.NotEmpty(result.Diagnostics);
    }

    [Theory]
    [InlineData("<div xmlns=\"urn:example\"></div>")]
    [InlineData("<x:div xmlns:x=\"urn:example\"></x:div>")]
    [InlineData("<div xmlns=\"\"></div>")]
    [InlineData("<div><!-- keep me --></div>")]
    [InlineData("<div><?keep data?></div>")]
    [InlineData("<div><![CDATA[text]]></div>")]
    [InlineData("<?xml version=\"1.0\"?><div></div>")]
    public void RejectsNamespacesCommentsProcessingInstructionsAndCdata(string source)
    {
        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Node);
        Assert.NotEmpty(result.Diagnostics);
    }

    [Fact]
    public void RejectsCharactersThatAreNotLegalInXmlRatherThanReplacingThem()
    {
        string[] invalidReferences = { "&#x1;", "&#0;", "&#xD800;", "&#x110000;" };
        MarkupImportResult[] results = invalidReferences
            .Select(reference => XmlCompatibleMarkupImporter.Import($"<p>{reference}</p>"))
            .Append(XmlCompatibleMarkupImporter.Import("<p>\uD800</p>"))
            .ToArray();

        Assert.All(results, result =>
        {
            Assert.False(result.IsSuccess);
            Assert.Null(result.Node);
            Assert.Contains(result.Diagnostics,
                diagnostic => diagnostic.Code == MarkupImportDiagnostics.InvalidXml);
        });
    }

    [Fact]
    public void ProhibitsDtdAndExternalEntityResolution()
    {
        const string source = "<!DOCTYPE div [<!ENTITY x SYSTEM 'file:///etc/passwd'>]><div>&x;</div>";

        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Node);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == MarkupImportDiagnostics.InvalidXml);
        Assert.Same(source, result.Source);
    }

    [Theory]
    [InlineData("<a href=\"javascript:alert(1)\">open</a>")]
    [InlineData("<a href=\"&#106;avascript:alert(1)\">open</a>")]
    [InlineData("<img src=\"data:image/svg+xml,hi\" alt=\"image\"/>")]
    [InlineData("<div id=\"bad id\"></div>")]
    [InlineData("<div id=\"same\"><span id=\"same\">text</span></div>")]
    [InlineData("<div aria-hidden=\"true\"><a href=\"/hidden\">link</a></div>")]
    [InlineData("<a href=\"/empty\"></a>")]
    public void RequiresEveryImportedTreeToPassEmitterUrlAccessibilityAndTreeRules(string source)
    {
        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Node);
        Assert.Contains(result.Diagnostics,
            diagnostic => diagnostic.Code == MarkupImportDiagnostics.SemanticMismatch);
    }

    [Theory]
    [InlineData("<div id=\"same\" id=\"other\"></div>", MarkupImportDiagnostics.InvalidXml)]
    [InlineData("<p title=\"first\nsecond\">text</p>", MarkupImportDiagnostics.UnsupportedConstruct)]
    [InlineData("<p title=\"first\rsecond\">text</p>", MarkupImportDiagnostics.UnsupportedConstruct)]
    [InlineData("<p title=\"first\tsecond\">text</p>", MarkupImportDiagnostics.UnsupportedConstruct)]
    public void RejectsDuplicateAttributesAndLiteralAttributeLineBreaks(string source, string expectedCode)
    {
        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Node);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == expectedCode);
        Assert.Same(source, result.Source);
    }

    [Fact]
    public void RejectsTextOutsideRootAndWhitespaceInsideAListRatherThanDroppingIt()
    {
        MarkupImportResult outside = XmlCompatibleMarkupImporter.Import(" \n<div></div>");
        MarkupImportResult listWhitespace = XmlCompatibleMarkupImporter.Import("<ul>\n<li>x</li>\n</ul>");

        Assert.False(outside.IsSuccess);
        Assert.Null(outside.Node);
        Assert.False(listWhitespace.IsSuccess);
        Assert.Null(listWhitespace.Node);
        Assert.Contains(outside.Diagnostics, diagnostic => diagnostic.Code == MarkupImportDiagnostics.SemanticMismatch);
        Assert.Contains(listWhitespace.Diagnostics,
            diagnostic => diagnostic.Code == MarkupImportDiagnostics.SemanticMismatch);
    }

    [Fact]
    public void BoundsSourceDepthAndNodeCountBeforeProducingANode()
    {
        string oversized = new string(' ', XmlCompatibleMarkupImporter.MaximumSourceCharacters + 1);
        string deep = string.Concat(Enumerable.Repeat("<div>", XmlCompatibleMarkupImporter.MaximumNodeDepth + 1)) +
            string.Concat(Enumerable.Repeat("</div>", XmlCompatibleMarkupImporter.MaximumNodeDepth + 1));
        string atNodeLimit = "<div>" + string.Concat(Enumerable.Repeat("<span></span>",
            XmlCompatibleMarkupImporter.MaximumNodeCount - 1)) + "</div>";
        string aboveNodeLimit = "<div>" + string.Concat(Enumerable.Repeat("<span></span>",
            XmlCompatibleMarkupImporter.MaximumNodeCount)) + "</div>";

        MarkupImportResult oversizedResult = XmlCompatibleMarkupImporter.Import(oversized);
        MarkupImportResult deepResult = XmlCompatibleMarkupImporter.Import(deep);
        MarkupImportResult atNodeLimitResult = XmlCompatibleMarkupImporter.Import(atNodeLimit);
        MarkupImportResult aboveNodeLimitResult = XmlCompatibleMarkupImporter.Import(aboveNodeLimit);

        AssertResourceLimit(oversizedResult);
        AssertResourceLimit(deepResult);
        Assert.True(atNodeLimitResult.IsSuccess, string.Join("\n", atNodeLimitResult.Diagnostics));
        Assert.Equal(XmlCompatibleMarkupImporter.MaximumNodeCount, CountNodes(atNodeLimitResult.Node!));
        AssertResourceLimit(aboveNodeLimitResult);
    }

    [Fact]
    public void RejectsOversizedMultilineSourceBeforeAllocatingItsLineMapAndRetainsSourceReference()
    {
        string source = new string('\n', XmlCompatibleMarkupImporter.MaximumSourceCharacters + 100_000);
        _ = XmlCompatibleMarkupImporter.Import(source, "large.xml");
        GC.Collect();
        long allocatedBefore = GC.GetAllocatedBytesForCurrentThread();

        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source, "large.xml");

        long allocated = GC.GetAllocatedBytesForCurrentThread() - allocatedBefore;
        Assert.True(allocated < 64 * 1024, $"Oversized import allocated {allocated} bytes after source creation.");
        Assert.Same(source, result.Source);
        Assert.False(result.IsSuccess);
        Assert.Null(result.Node);
        LfDiagnostic diagnostic = Assert.Single(result.Diagnostics);
        Assert.Equal(MarkupImportDiagnostics.ResourceLimit, diagnostic.Code);
        Assert.Equal(XmlCompatibleMarkupImporter.MaximumSourceCharacters, diagnostic.Location.Span.Start);
        Assert.Equal(0, diagnostic.Location.Span.Length);
        Assert.Equal(XmlCompatibleMarkupImporter.MaximumSourceCharacters + 1, diagnostic.Location.Line);
        Assert.Equal(1, diagnostic.Location.Column);
    }

    [Fact]
    public void OversizeCutoffLocationsMatchLfCrAndCrLfLineMappingAtTheBoundary()
    {
        int cutoff = XmlCompatibleMarkupImporter.MaximumSourceCharacters;
        int afterCutoffColumn = cutoff + 1;
        (string Name, Func<int, string> MakeSource, int Line, int Column)[] cases =
        {
            ("LF before", limit => new string('x', limit - 1) + "\nend", 2, 1),
            ("LF at", limit => new string('x', limit) + "\nend", 1, afterCutoffColumn),
            ("LF after", limit => new string('x', limit) + "x\nend", 1, afterCutoffColumn),
            ("CR before", limit => new string('x', limit - 1) + "\rX", 2, 1),
            ("CR at", limit => new string('x', limit) + "\rX", 1, afterCutoffColumn),
            ("cutoff after CRLF", limit => new string('x', limit - 2) + "\r\nX", 2, 1),
            ("cutoff before CRLF", limit => new string('x', limit) + "\r\nX", 1, afterCutoffColumn),
            ("cutoff between CR/LF", limit => new string('x', limit - 1) + "\r\nX", 1, cutoff),
        };

        foreach ((string name, Func<int, string> makeSource, int expectedLine, int expectedColumn) in cases)
        {
            string source = makeSource(XmlCompatibleMarkupImporter.MaximumSourceCharacters);
            MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source, "cutoff.xml");
            LfDiagnostic diagnostic = Assert.Single(result.Diagnostics);

            Assert.False(result.IsSuccess, name);
            Assert.Same(source, result.Source);
            Assert.Equal(MarkupImportDiagnostics.ResourceLimit, diagnostic.Code);
            Assert.Equal("cutoff.xml", diagnostic.Location.FilePath);
            Assert.Equal(XmlCompatibleMarkupImporter.MaximumSourceCharacters, diagnostic.Location.Span.Start);
            Assert.Equal(0, diagnostic.Location.Span.Length);
            Assert.Equal(expectedLine, diagnostic.Location.Line);
            Assert.Equal(expectedColumn, diagnostic.Location.Column);
        }
    }

    [Theory]
    [InlineData("<div>\n  <script>no</script>\n</div>")]
    [InlineData("<div>\r  <script>no</script>\r</div>")]
    [InlineData("<div>\r\n  <script>no</script>\r\n</div>")]
    public void ReportsElementLocationsAsZeroLengthPointsWithoutInventingTokenSpans(string source)
    {
        MarkupImportResult result = XmlCompatibleMarkupImporter.Import(source, "page.xml");

        LfDiagnostic diagnostic = Assert.Single(result.Diagnostics);
        Assert.Equal(MarkupImportDiagnostics.UnsupportedConstruct, diagnostic.Code);
        Assert.Equal("page.xml", diagnostic.Location.FilePath);
        Assert.Equal(2, diagnostic.Location.Line);
        Assert.Equal(4, diagnostic.Location.Column);
        Assert.Equal(source.IndexOf("<script>", StringComparison.Ordinal) + 1, diagnostic.Location.Span.Start);
        Assert.Equal(0, diagnostic.Location.Span.Length);
    }

    [Fact]
    public void EveryImporterCatalogueCodeHasATriggeringDiagnostic()
    {
        MarkupImportResult[] results =
        {
            XmlCompatibleMarkupImporter.Import("<div>"),
            XmlCompatibleMarkupImporter.Import("<div class=\"x\"></div>"),
            XmlCompatibleMarkupImporter.Import("<div></div><div></div>"),
            XmlCompatibleMarkupImporter.Import(
                new string('x', XmlCompatibleMarkupImporter.MaximumSourceCharacters + 1)),
        };
        string[] observed = results.SelectMany(result => result.Diagnostics).Select(diagnostic => diagnostic.Code)
            .Distinct(StringComparer.Ordinal).Order(StringComparer.Ordinal).ToArray();
        string[] catalogue = MarkupImportDiagnostics.All.Select(definition => definition.Code)
            .Order(StringComparer.Ordinal).ToArray();

        Assert.Equal(catalogue, observed);
    }

    private static int CountNodes(Node root)
    {
        Stack<Node> pending = new Stack<Node>();
        pending.Push(root);
        int count = 0;
        while (pending.TryPop(out Node? node))
        {
            count++;
            foreach (Node child in node.Children)
            {
                pending.Push(child);
            }
        }

        return count;
    }

    private static void AssertResourceLimit(MarkupImportResult result)
    {
        Assert.False(result.IsSuccess);
        Assert.Null(result.Node);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == MarkupImportDiagnostics.ResourceLimit);
    }
}
