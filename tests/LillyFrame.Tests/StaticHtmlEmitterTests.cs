using System.Collections.Immutable;
using System.Reflection;
using System.Text.Encodings.Web;
using LillyFrame.Model.Nodes;
using LillyFrame.Web;
using LillyFrame.Web.Diagnostics;

namespace LillyFrame.Tests;

public sealed class StaticHtmlEmitterTests
{
    [Fact]
    public void EmitsEverySupportedKindWithItsSemanticTagAndChildOrder()
    {
        Node root = new Node(NodeKind.Box).WithChildren(
            Text("text"),
            new Node(NodeKind.Heading)
                .WithProp("level", PropValue.From(2.0))
                .WithProp("text", PropValue.From("heading")),
            new Node(NodeKind.Paragraph).WithProp("text", PropValue.From("paragraph")),
            Link("/docs", "link"),
            Image("/photo.png", "Photo"),
            new Node(NodeKind.List).WithProp("ordered", PropValue.From(true)).WithChildren(
                new Node(NodeKind.ListItem).WithChildren(Text("item"))),
            new Node(NodeKind.Divider));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(root);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Empty(result.Diagnostics);
        Assert.Equal(
            "<div><span>text</span><h2>heading</h2><p>paragraph</p><a href=\"/docs\">link</a>" +
            "<img src=\"/photo.png\" alt=\"Photo\"><ol><li><span>item</span></li></ol><hr></div>",
            result.Html);
    }

    [Theory]
    [InlineData(1, "h1")]
    [InlineData(2, "h2")]
    [InlineData(3, "h3")]
    [InlineData(4, "h4")]
    [InlineData(5, "h5")]
    [InlineData(6, "h6")]
    public void HeadingLevelSelectsTheMatchingHeadingElement(int level, string tag)
    {
        Node heading = new Node(NodeKind.Heading).WithProp("level", PropValue.From((double)level))
            .WithProp("text", PropValue.From("Title"));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(heading);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Equal($"<{tag}>Title</{tag}>", result.Html);
    }

    [Fact]
    public void EmitsCommonSemanticAttributesAndEncodesAttributeAndTextValues()
    {
        const string text = "<script>alert('&')</script> 🐸";
        const string label = "\"><img src=x onerror=alert(1)> & 🐸";
        Node paragraph = new Node(NodeKind.Link)
            .WithProp("id", PropValue.From("summary_1"))
            .WithProp("label", PropValue.From(label))
            .WithProp("href", PropValue.From("/escape"))
            .WithProp("text", PropValue.From(text));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(paragraph);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        string expected = $"<a id=\"summary_1\" aria-label=\"{HtmlEncoder.Default.Encode(label)}\" " +
            $"href=\"/escape\">{HtmlEncoder.Default.Encode(text)}</a>";
        Assert.Equal(expected, result.Html);
        Assert.DoesNotContain("<script>", result.Html!, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain(" onerror=\"", result.Html!, StringComparison.OrdinalIgnoreCase);
        Assert.Equal(text, System.Net.WebUtility.HtmlDecode(HtmlEncoder.Default.Encode(text)));
        Assert.Contains("🐸", System.Net.WebUtility.HtmlDecode(result.Html!), StringComparison.Ordinal);
    }

    [Fact]
    public void EncodesAmpersandsInApprovedLinkAttributesAndAddsSafeExternalTargetAttributes()
    {
        Node link = new Node(NodeKind.Link)
            .WithProp("href", PropValue.From("/search?q=green&x=1"))
            .WithProp("text", PropValue.From("Search"))
            .WithProp("external", PropValue.From(true));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(link);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Equal("<a href=\"/search?q=green&amp;x=1\" target=\"_blank\" " +
            "rel=\"noopener noreferrer\">Search</a>", result.Html);
    }

    [Theory]
    [InlineData("https://example.test/docs", true)]
    [InlineData("/docs/chapter-1?lang=en#intro", true)]
    [InlineData("javascript:alert(1)", false)]
    [InlineData("data:text/html,hi", false)]
    [InlineData("//example.test/path", false)]
    [InlineData("http://example.test/path", false)]
    [InlineData("https://user@example.test/path", false)]
    [InlineData("/bad%2", false)]
    [InlineData("/space in path", false)]
    [InlineData("https:\\\\example.test\\path", false)]
    public void LinkUriPolicyAllowsOnlyHttpsAndSingleSlashRootRelativePaths(string href, bool expectedSuccess)
    {
        HtmlEmissionResult result = StaticHtmlEmitter.Emit(Link(href, "Open"));

        Assert.Equal(expectedSuccess, result.IsSuccess);
        if (expectedSuccess)
        {
            Assert.Empty(result.Diagnostics);
            Assert.NotNull(result.Html);
        }
        else
        {
            Assert.Null(result.Html);
            Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == StaticHtmlDiagnostics.UnsafeUri);
        }
    }

    [Theory]
    [InlineData("https://cdn.example.test/photo.png?width=2", true)]
    [InlineData("/images/frog.png", true)]
    [InlineData("javascript:alert(1)", false)]
    [InlineData("data:image/svg+xml,<svg>", false)]
    public void ImageSourceUsesTheSameStrictUriPolicy(string src, bool expectedSuccess)
    {
        HtmlEmissionResult result = StaticHtmlEmitter.Emit(Image(src, "A frog"));

        Assert.Equal(expectedSuccess, result.IsSuccess);
        if (!expectedSuccess)
        {
            Assert.Null(result.Html);
            Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == StaticHtmlDiagnostics.UnsafeUri);
        }
    }

    [Fact]
    public void ListDefaultsToAnUnorderedList()
    {
        HtmlEmissionResult result = StaticHtmlEmitter.Emit(new Node(NodeKind.List));

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Equal("<ul></ul>", result.Html);
    }

    [Fact]
    public void EmitsDecorativeImagesWithAnExplicitEmptyAltValue()
    {
        Node image = new Node(NodeKind.Image)
            .WithProp("src", PropValue.From("/decorative.png"))
            .WithProp("decorative", PropValue.From(true));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(image);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Equal("<img src=\"/decorative.png\" alt=\"\">", result.Html);
    }

    [Fact]
    public void MissingCriticalPropertiesFailWithoutReturningPartialHtml()
    {
        Node root = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Heading),
            new Node(NodeKind.Image).WithProp("src", PropValue.From("/image.png")),
            new Node(NodeKind.Link).WithProp("text", PropValue.From("No destination")));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(root);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Html);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == StaticHtmlDiagnostics.InvalidProperty);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == StaticHtmlDiagnostics.Accessibility);
        Assert.All(result.Diagnostics, diagnostic =>
        {
            Assert.Equal(LillyFrame.Model.Diagnostics.LfSeverity.Error, diagnostic.Severity);
            Assert.False(string.IsNullOrWhiteSpace(diagnostic.Why));
            Assert.False(string.IsNullOrWhiteSpace(diagnostic.Help));
        });
    }

    [Fact]
    public void AriaHiddenDescendantsDoNotProvideLinkOrHeadingText()
    {
        Node hiddenTree = new Node(NodeKind.Text).WithProp("text", PropValue.From("hidden parent"))
            .WithProp("hidden", PropValue.From(true))
            .WithChildren(Text("nested hidden text"));
        Node root = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Link).WithProp("href", PropValue.From("/hidden-link")).WithChildren(hiddenTree),
            new Node(NodeKind.Heading).WithProp("level", PropValue.From(2.0)).WithChildren(hiddenTree));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(root);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Html);
        Assert.Equal(2, result.Diagnostics.Count(diagnostic =>
            diagnostic.Code == StaticHtmlDiagnostics.Accessibility));
    }

    [Fact]
    public void VisibleNeighboringTextStillNamesLinkAndHeadingAndHiddenTextIsMarkedAriaHidden()
    {
        Node hiddenTree = new Node(NodeKind.Text).WithProp("text", PropValue.From("hidden parent"))
            .WithProp("hidden", PropValue.From(true))
            .WithChildren(Text("nested hidden text"));
        Node root = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Link).WithProp("href", PropValue.From("/visible-link"))
                .WithChildren(hiddenTree, Text("visible link text")),
            new Node(NodeKind.Heading).WithProp("level", PropValue.From(2.0))
                .WithChildren(hiddenTree, Text("visible heading text")));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(root);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Contains("aria-hidden=\"true\"", result.Html!, StringComparison.Ordinal);
        Assert.Contains("<span aria-hidden=\"true\">hidden parent<span>nested hidden text</span></span>",
            result.Html, StringComparison.Ordinal);
        Assert.True(result.Html!.IndexOf("visible link text", StringComparison.Ordinal)
            < result.Html.IndexOf("visible heading text", StringComparison.Ordinal));
    }

    [Fact]
    public void FocusableLinkInsideAriaHiddenParentFailsBeforeEmission()
    {
        Node root = new Node(NodeKind.Box).WithProp("hidden", PropValue.From(true)).WithChildren(
            new Node(NodeKind.Link).WithProp("href", PropValue.From("/hidden-parent")),
            new Node(NodeKind.Heading).WithProp("level", PropValue.From(2.0)));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(root);

        AssertDiagnostic(result, StaticHtmlDiagnostics.FocusableInAriaHidden);
    }

    [Fact]
    public void FocusableLinkInsideAriaHiddenGrandparentIsRejected()
    {
        Node link = Link("/hidden-grandparent", "Link");
        Node root = new Node(NodeKind.Box).WithProp("hidden", PropValue.From(true))
            .WithChildren(new Node(NodeKind.Box).WithChildren(link));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(root);

        AssertDiagnostic(result, StaticHtmlDiagnostics.FocusableInAriaHidden);
    }

    [Fact]
    public void LinkCannotBeAriaHiddenEvenWhenItHasAnExplicitLabel()
    {
        Node link = new Node(NodeKind.Link)
            .WithProp("href", PropValue.From("/hidden-self"))
            .WithProp("label", PropValue.From("Named but hidden"))
            .WithProp("hidden", PropValue.From(true));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(link);

        AssertDiagnostic(result, StaticHtmlDiagnostics.FocusableInAriaHidden);
    }

    [Fact]
    public void ExplicitlyNamedLinkStillCannotBeInsideAnAriaHiddenSubtree()
    {
        Node link = new Node(NodeKind.Link)
            .WithProp("href", PropValue.From("/hidden-parent-label"))
            .WithProp("label", PropValue.From("Named but hidden"));
        Node root = new Node(NodeKind.Box).WithProp("hidden", PropValue.From(true)).WithChildren(link);

        AssertDiagnostic(StaticHtmlEmitter.Emit(root), StaticHtmlDiagnostics.FocusableInAriaHidden);
    }

    [Fact]
    public void NonfocusableHiddenSiblingDoesNotAffectVisibleLinkAndRemainsAccepted()
    {
        Node hiddenSubtree = new Node(NodeKind.Box).WithProp("hidden", PropValue.From(true)).WithChildren(
            new Node(NodeKind.Paragraph).WithProp("text", PropValue.From("Hidden paragraph")));
        Node root = new Node(NodeKind.Box).WithChildren(hiddenSubtree, Link("/visible", "Visible link"));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(root);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Contains("aria-hidden=\"true\"", result.Html!, StringComparison.Ordinal);
        Assert.Contains("<a href=\"/visible\">Visible link</a>", result.Html, StringComparison.Ordinal);
    }

    [Fact]
    public void VisibleFocusableLinkOutsideAriaHiddenContentRemainsAccepted()
    {
        HtmlEmissionResult result = StaticHtmlEmitter.Emit(Link("/visible", "Visible link"));

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Contains("<a href=\"/visible\">Visible link</a>", result.Html, StringComparison.Ordinal);
    }

    [Fact]
    public void ExplicitLinkLabelNamesLinkDespiteItsOnlyDescendantBeingAriaHidden()
    {
        Node hiddenText = Text("screen-reader-hidden").WithProp("hidden", PropValue.From(true));
        Node link = new Node(NodeKind.Link).WithProp("href", PropValue.From("/labelled"))
            .WithProp("label", PropValue.From("Explicit link name"))
            .WithChildren(hiddenText);

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(link);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Contains("aria-label=\"Explicit link name\"", result.Html!, StringComparison.Ordinal);
        Assert.Contains("aria-hidden=\"true\"", result.Html!, StringComparison.Ordinal);
    }

    [Fact]
    public void EmptyAndConflictingImageAlternativesFailAccessibilityValidation()
    {
        HtmlEmissionResult missingAlt = StaticHtmlEmitter.Emit(Image("/image.png", ""));
        HtmlEmissionResult conflicting = StaticHtmlEmitter.Emit(new Node(NodeKind.Image)
            .WithProp("src", PropValue.From("/image.png"))
            .WithProp("alt", PropValue.From("Meaningful"))
            .WithProp("decorative", PropValue.From(true)));

        Assert.Null(missingAlt.Html);
        Assert.Contains(missingAlt.Diagnostics, diagnostic => diagnostic.Code == StaticHtmlDiagnostics.Accessibility);
        Assert.Null(conflicting.Html);
        Assert.Contains(conflicting.Diagnostics, diagnostic => diagnostic.Code == StaticHtmlDiagnostics.Accessibility);
    }

    [Fact]
    public void UnsupportedKindsPropertiesStylesAndHandlersFailClosed()
    {
        Node unsupportedKind = new Node(NodeKind.Row);
        Node unsupportedProperty = new Node(NodeKind.Box).WithProp("role", PropValue.From("button"));
        Node unsupportedLabel = new Node(NodeKind.Paragraph).WithProp("label", PropValue.From("not nameable here"));
        Node styled = new Node(NodeKind.Paragraph).WithProp("text", PropValue.From("Styled"))
            .WithStyles("card");
        Node handled = new Node(NodeKind.Box).WithHandler("click", "save");

        HtmlEmissionResult kindResult = StaticHtmlEmitter.Emit(unsupportedKind);
        HtmlEmissionResult propResult = StaticHtmlEmitter.Emit(unsupportedProperty);
        HtmlEmissionResult labelResult = StaticHtmlEmitter.Emit(unsupportedLabel);
        HtmlEmissionResult styleResult = StaticHtmlEmitter.Emit(styled);
        HtmlEmissionResult handlerResult = StaticHtmlEmitter.Emit(handled);

        AssertDiagnostic(kindResult, StaticHtmlDiagnostics.UnsupportedKind);
        AssertDiagnostic(propResult, StaticHtmlDiagnostics.UnsupportedFeature);
        AssertDiagnostic(labelResult, StaticHtmlDiagnostics.UnsupportedFeature);
        AssertDiagnostic(styleResult, StaticHtmlDiagnostics.UnsupportedFeature);
        Assert.Contains(styleResult.Diagnostics, diagnostic =>
            diagnostic.Message.Contains("MOSS styles", StringComparison.Ordinal));
        AssertDiagnostic(handlerResult, StaticHtmlDiagnostics.UnsupportedFeature);
        Assert.Contains(handlerResult.Diagnostics, diagnostic =>
            diagnostic.Message.Contains("Event handlers", StringComparison.Ordinal));
    }

    [Theory]
    [InlineData(NodeKind.Row)]
    [InlineData(NodeKind.Column)]
    [InlineData(NodeKind.Stack)]
    [InlineData(NodeKind.Button)]
    [InlineData(NodeKind.Input)]
    [InlineData(NodeKind.TextArea)]
    [InlineData(NodeKind.Checkbox)]
    [InlineData(NodeKind.Select)]
    [InlineData(NodeKind.Spacer)]
    public void RejectsEveryKindOutsideTheDocumentedSubset(NodeKind kind)
    {
        AssertDiagnostic(StaticHtmlEmitter.Emit(new Node(kind)), StaticHtmlDiagnostics.UnsupportedKind);
    }

    [Fact]
    public void UnknownPropertiesAndUnknownRuntimePropertyValuesAreRejected()
    {
        Node unknown = WithRawProps(new Node(NodeKind.Box), "mystery", PropValue.From("value"));
        Node unknownValue = new Node(NodeKind.Text).WithProp("text", new CustomStringValue());

        AssertDiagnostic(StaticHtmlEmitter.Emit(unknown), StaticHtmlDiagnostics.UnsupportedFeature);
        AssertDiagnostic(StaticHtmlEmitter.Emit(unknownValue), StaticHtmlDiagnostics.InvalidProperty);
    }

    [Fact]
    public void StableNodeKeysAreRejectedBecauseStaticMarkupHasNoReconciliationConsumer()
    {
        HtmlEmissionResult result = StaticHtmlEmitter.Emit(new Node(NodeKind.Box).WithKey("item-1"));

        AssertDiagnostic(result, StaticHtmlDiagnostics.UnsupportedFeature);
        Assert.Contains(result.Diagnostics, diagnostic =>
            diagnostic.Message.Contains("keys", StringComparison.OrdinalIgnoreCase));
    }

    [Fact]
    public void UnsafeAndDuplicateIdsAreRejectedRatherThanEncodedAsMarkup()
    {
        Node unsafeId = new Node(NodeKind.Box).WithProp("id", PropValue.From("safe\" onclick=\"alert(1)"));
        Node duplicateIds = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Text).WithProp("id", PropValue.From("same")),
            new Node(NodeKind.Text).WithProp("id", PropValue.From("same")));

        AssertDiagnostic(StaticHtmlEmitter.Emit(unsafeId), StaticHtmlDiagnostics.InvalidId);
        AssertDiagnostic(StaticHtmlEmitter.Emit(duplicateIds), StaticHtmlDiagnostics.InvalidId);
    }

    [Fact]
    public void InvalidVoidChildrenAndNestedLinksAreRejected()
    {
        Node imageWithChild = WithRawChildren(Image("/image.png", "Image"), Text("illegal"));
        Node dividerWithChild = WithRawChildren(new Node(NodeKind.Divider), Text("illegal"));
        Node nestedLink = Link("/outer", "outer").WithChildren(Link("/inner", "inner"));

        AssertDiagnostic(StaticHtmlEmitter.Emit(imageWithChild), StaticHtmlDiagnostics.InvalidTree);
        AssertDiagnostic(StaticHtmlEmitter.Emit(dividerWithChild), StaticHtmlDiagnostics.InvalidTree);
        AssertDiagnostic(StaticHtmlEmitter.Emit(nestedLink), StaticHtmlDiagnostics.InvalidTree);
        Assert.Throws<ArgumentException>(() => new Node(NodeKind.Image).WithChildren(new Node(NodeKind.Text)));
        Assert.Throws<ArgumentException>(() => new Node(NodeKind.Divider).WithChildren(new Node(NodeKind.Text)));
    }

    [Fact]
    public void ListItemsMustRemainDirectChildrenOfLists()
    {
        Node invalidRoot = new Node(NodeKind.ListItem).WithChildren(Text("orphan"));
        Node listWithWrongChild = WithRawChildren(new Node(NodeKind.List), Text("not an li"));

        AssertDiagnostic(StaticHtmlEmitter.Emit(invalidRoot), StaticHtmlDiagnostics.InvalidTree);
        AssertDiagnostic(StaticHtmlEmitter.Emit(listWithWrongChild), StaticHtmlDiagnostics.InvalidTree);
    }

    [Fact]
    public void DeepTreesAreRejectedByIterativePreflightBeforeGeneration()
    {
        Node deepTree = BuildNestedBoxTree(StaticHtmlEmitter.MaximumNodeDepth * 100);

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(deepTree);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Html);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == StaticHtmlDiagnostics.ResourceLimit);
    }

    [Fact]
    public void TreeJustBelowDepthLimitEmitsChildrenInTheirOriginalOrder()
    {
        Node tree = BuildNestedBoxTree(StaticHtmlEmitter.MaximumNodeDepth - 2,
            Text("first"), Text("second"));

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(tree);

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Equal(StaticHtmlEmitter.MaximumNodeDepth - 2,
            CountOccurrences(result.Html!, "<div>"));
        Assert.True(result.Html!.IndexOf("<span>first</span>", StringComparison.Ordinal)
            < result.Html.IndexOf("<span>second</span>", StringComparison.Ordinal));
    }

    [Fact]
    public void NodeCountLimitRejectsWideTreesWithoutReturningHtml()
    {
        Node repeatedChild = new Node(NodeKind.Box);
        Node root = new Node(NodeKind.Box).WithChildren(
            Enumerable.Repeat(repeatedChild, StaticHtmlEmitter.MaximumNodeCount).ToArray());

        HtmlEmissionResult result = StaticHtmlEmitter.Emit(root);

        Assert.False(result.IsSuccess);
        Assert.Null(result.Html);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == StaticHtmlDiagnostics.ResourceLimit);
    }

    [Fact]
    public void RepeatedEmissionIsDeterministicAndDoesNotMutateTheInputTree()
    {
        Node root = new Node(NodeKind.Box).WithProp("id", PropValue.From("main")).WithChildren(
            new Node(NodeKind.Heading)
                .WithProp("level", PropValue.From(1.0))
                .WithProp("text", PropValue.From("Hello 🐸")),
            new Node(NodeKind.Paragraph).WithChildren(Text("First"), Link("/next", "Next")));
        Node original = root;
        ImmutableArray<Node> originalChildren = root.Children;
        ImmutableSortedDictionary<string, PropValue> originalProps = root.Props;

        HtmlEmissionResult first = StaticHtmlEmitter.Emit(root);
        HtmlEmissionResult second = StaticHtmlEmitter.Emit(root);

        Assert.True(first.IsSuccess, string.Join("\n", first.Diagnostics));
        Assert.Equal(first.Html, second.Html);
        Assert.Same(original, root);
        Assert.Equal(originalChildren, root.Children);
        Assert.Same(originalProps, root.Props);
        Assert.Equal(original, root);
    }

    [Fact]
    public void EveryCatalogueCodeHasATriggeringDiagnostic()
    {
        HtmlEmissionResult[] results =
        {
            StaticHtmlEmitter.Emit(new Node(NodeKind.Row)),
            StaticHtmlEmitter.Emit(new Node(NodeKind.Paragraph).WithStyles("card")),
            StaticHtmlEmitter.Emit(new Node(NodeKind.Heading)),
            StaticHtmlEmitter.Emit(WithRawChildren(new Node(NodeKind.Divider), Text("bad"))),
            StaticHtmlEmitter.Emit(Link("javascript:alert(1)", "Bad")),
            StaticHtmlEmitter.Emit(new Node(NodeKind.Box).WithProp("id", PropValue.From("bad id"))),
            StaticHtmlEmitter.Emit(Image("/image.png", "")),
            StaticHtmlEmitter.Emit(BuildNestedBoxTree(StaticHtmlEmitter.MaximumNodeDepth + 1)),
            StaticHtmlEmitter.Emit(new Node(NodeKind.Link)
                .WithProp("href", PropValue.From("/aria-hidden"))
                .WithProp("hidden", PropValue.From(true))),
        };
        string[] observed = results.SelectMany(result => result.Diagnostics).Select(diagnostic => diagnostic.Code)
            .Distinct(StringComparer.Ordinal).Order(StringComparer.Ordinal).ToArray();
        string[] catalogue = StaticHtmlDiagnostics.All.Select(definition => definition.Code)
            .Order(StringComparer.Ordinal).ToArray();

        Assert.Equal(catalogue, observed);
    }

    private static Node BuildNestedBoxTree(int boxDepth, params Node[] leafChildren)
    {
        Node tree = new Node(NodeKind.Box).WithChildren(leafChildren);
        for (int depth = 1; depth < boxDepth; depth++)
        {
            tree = new Node(NodeKind.Box).WithChildren(tree);
        }

        return tree;
    }

    private static int CountOccurrences(string text, string value)
    {
        int count = 0;
        int index = 0;
        while ((index = text.IndexOf(value, index, StringComparison.Ordinal)) >= 0)
        {
            count++;
            index += value.Length;
        }

        return count;
    }

    private static Node Text(string value) => new Node(NodeKind.Text).WithProp("text", PropValue.From(value));

    private static Node Link(string href, string text) => new Node(NodeKind.Link)
        .WithProp("href", PropValue.From(href))
        .WithProp("text", PropValue.From(text));

    private static Node Image(string src, string alt) => new Node(NodeKind.Image)
        .WithProp("src", PropValue.From(src))
        .WithProp("alt", PropValue.From(alt));

    private static void AssertDiagnostic(HtmlEmissionResult result, string code)
    {
        Assert.False(result.IsSuccess);
        Assert.Null(result.Html);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == code);
    }

    private static Node WithRawChildren(Node node, params Node[] children)
    {
        typeof(Node).GetProperty(nameof(Node.Children), BindingFlags.Instance | BindingFlags.Public)!
            .SetValue(node, ImmutableArray.Create(children));
        return node;
    }

    private static Node WithRawProps(Node node, string name, PropValue value)
    {
        ImmutableSortedDictionary<string, PropValue> props = node.Props.SetItem(name, value);
        typeof(Node).GetProperty(nameof(Node.Props), BindingFlags.Instance | BindingFlags.Public)!
            .SetValue(node, props);
        return node;
    }

    private sealed record CustomStringValue : PropValue
    {
        public override PropType Type => PropType.String;
    }
}
