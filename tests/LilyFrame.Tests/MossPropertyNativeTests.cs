using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;

namespace LilyFrame.Tests;

/// <summary>
/// The native side of the properties and values added for hand-written sheets: a form the native renderer cannot
/// honour ends in a diagnostic from validation (LF1201 for a web-only property, LF1204 for a value), never in an
/// exception from a mapping, and the forms it can honour mean what the CSS means.
/// </summary>
public sealed class MossPropertyNativeTests
{
    private static readonly NativeViewport VIEWPORT = new NativeViewport(1000, 800);

    public static TheoryData<string, string> RunTimeValuesOfNativeProperties()
    {
        TheoryData<string, string> data = new TheoryData<string, string>();
        foreach (PropertyDefinition property in PropertyRegistry.All.Where(candidate => candidate.NativeSupported
                     && candidate.RunTimeValues == RunTimeValueSupport.Any))
        {
            foreach (string value in new[] { "var(x)", "var(x, 0)", "env(y, 1px)", "inherit", "initial", "unset" })
            {
                data.Add(property.Name, value);
            }
        }

        return data;
    }

    [Theory]
    [MemberData(nameof(RunTimeValuesOfNativeProperties))]
    public void ARunTimeValueOfANativePropertyIsReportedNeverThrown(string property, string value)
    {
        MossCompilation compilation = Compile($"style s {{ {PropertyRegistry.Find(property)!.MossName}: {value} }}");

        NativeStyleResult result = NativeStyleResolver.ResolveStyle(compilation.Styles, "s", VIEWPORT);
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(compilation, new Node(NodeKind.Box).WithStyles("s"),
            VIEWPORT);

        Assert.Null(result.Style);
        LfDiagnostic diagnostic = Assert.Single(result.Diagnostics);
        Assert.Equal("LF1204", diagnostic.Code);
        Assert.Contains("run time", diagnostic.Message, StringComparison.Ordinal);
        Assert.False(string.IsNullOrWhiteSpace(diagnostic.Help));
        Assert.Null(tree.Root);
        Assert.Equal("LF1204", Assert.Single(tree.Diagnostics).Code);
    }

    public static TheoryData<string, string> WebOnlySamples()
    {
        TheoryData<string, string> data = new TheoryData<string, string>();
        foreach ((string property, string value, string code) in MossNativeConsistencyTests.NATIVE_REJECTED)
        {
            if (code == "LF1201")
            {
                data.Add(property, value);
                // A compound (`line-clamp`) takes no run-time value at all (LF1102 at build time).
                if (PropertyRegistry.Find(property)!.RunTimeValues != RunTimeValueSupport.None)
                {
                    data.Add(property, "inherit");
                }
            }
        }

        return data;
    }

    [Theory]
    [MemberData(nameof(WebOnlySamples))]
    public void AWebOnlyPropertyIsReportedOnEveryKindOfNode(string property, string value)
    {
        MossCompilation compilation = Compile("@keyframes fade { from { opacity: 0 } to { opacity: 1 } }\n" +
            $"style s {{ {PropertyRegistry.Find(property)!.MossName}: {value} }}");
        Node tree = new Node(NodeKind.Box).WithStyles("s").WithChildren(
            new Node(NodeKind.Paragraph).WithStyles("s").WithChildren(new Node(NodeKind.Text).WithStyles("s")));

        NativeStyleTree resolved = NativeStyleResolver.ResolveTree(compilation, tree, VIEWPORT);

        Assert.Null(resolved.Root);
        Assert.NotEmpty(resolved.Diagnostics);
        Assert.All(resolved.Diagnostics, diagnostic => Assert.Equal("LF1201", diagnostic.Code));
    }

    [Theory]
    [InlineData("display: inline-flex")]
    [InlineData("display: grid")]
    [InlineData("cursor: col-resize")]
    [InlineData("width: max-content")]
    [InlineData("color: var(tint)")]
    [InlineData("font-size: inherit")]
    [InlineData("font-family: var(mono)")]
    [InlineData("font-weight: var(w)")]
    [InlineData("line-height: calc(1em + 2px)")]
    public void AReportedValueIsReportedUnderEveryConditionAndOnTextNodes(string declaration)
    {
        // Font size, colour, family and weight are resolved before the other declarations: validation must stop
        // their run-time values first too, whatever block they are in.
        MossCompilation compilation = Compile(
            $"style s {{ :hover {{ {declaration} }} variant on {{ {declaration} }} }}");
        Node tree = new Node(NodeKind.Box).WithChildren(new Node(NodeKind.Paragraph).WithStyles("s"));

        NativeStyleTree resolved = NativeStyleResolver.ResolveTree(compilation, tree, VIEWPORT);

        Assert.Null(resolved.Root);
        Assert.Equal(new[] { "LF1204", "LF1204" }, resolved.Diagnostics.Select(diagnostic => diagnostic.Code));
    }

    [Fact]
    public void NamedBorderAndOutlineColoursResolveAsInCss()
    {
        NativeStyle style = Resolve("style s { color: #ff0000; border: 2px solid currentColor; " +
            "outline: 1px dashed teal offset 3px; :hover { border: 1px transparent; color: #0000ff; " +
            "outline: 2px currentColor } }");
        NativeStyle hover = Resolve("style s { color: #ff0000; border: 2px solid currentColor; " +
            "outline: 1px dashed teal offset 3px; :hover { border: 1px transparent; color: #0000ff; " +
            "outline: 2px currentColor } }", NativeStates.Hover);

        Assert.Equal(new NativeBorder(NativeLineStyle.Solid, Color.FromRgb(255, 0, 0)), style.Box.Border);
        Assert.Equal(2.0, style.Layout.Border.Top);
        Assert.Equal(new NativeOutline(1, NativeLineStyle.Dashed, Color.FromRgb(0, 128, 128), 3), style.Box.Outline);
        Assert.Equal(new NativeBorder(NativeLineStyle.Solid, Color.Transparent), hover.Box.Border);
        Assert.Equal(1.0, hover.Layout.Border.Left);
        // currentColor follows the node's final colour, and the offset is the base's: its own longhand.
        Assert.Equal(new NativeOutline(2, NativeLineStyle.Solid, Color.FromRgb(0, 0, 255), 3), hover.Box.Outline);
    }

    [Fact]
    public void BorderZeroBackgroundNoneAndTransitionNoneRemoveWhatTheBaseSet()
    {
        const string moss = "style s { border: 2px solid #ff0000; background: #00ff00; outline: 1px #000000; " +
            "transition: opacity 1s; :hover { border: 0; background: none; outline: 0; transition: none } }";

        NativeStyle style = Resolve(moss);
        NativeStyle hover = Resolve(moss, NativeStates.Hover);

        Assert.Equal(2.0, style.Layout.Border.Top);
        Assert.NotNull(style.Box.Background);
        Assert.NotNull(style.Box.Outline);
        Assert.Single(style.Transitions);
        Assert.Equal(NativeLineStyle.None, hover.Box.Border.Style);
        Assert.Equal(0.0, hover.Layout.Border.Top);
        Assert.Null(hover.Box.Background);
        Assert.Null(hover.Box.Outline);
        Assert.Empty(hover.Transitions);
    }

    [Fact]
    public void NamedGradientStopsResolveAgainstTheNodeColour()
    {
        NativeStyle style = Resolve("style s { color: #102030; " +
            "background: linear-gradient(90deg, currentColor 50%, transparent 50%, red) }");

        NativeLinearGradient gradient = style.Box.Background!.Gradient!;
        Assert.Equal(new[] { Color.FromRgb(16, 32, 48), Color.Transparent, Color.FromRgb(255, 0, 0) },
            gradient.Stops.Select(stop => stop.Color));
        Assert.Equal(new[] { 0.5, 0.5, 1.0 }, gradient.Stops.Select(stop => stop.Offset));
    }

    [Fact]
    public void AnyWholeFontWeightTheAutoCursorAndTransitionsOfWebOnlyPropertiesAreHonoured()
    {
        NativeStyle style = Resolve(
            "style s { font-weight: 650; cursor: auto; transition: left 0.25s ease-out, top 1s }");

        Assert.Equal(650, style.Text.FontWeight);
        Assert.Equal(NativeCursor.Auto, style.Cursor);
        // A transition is data: natively nothing moves `left`, so nothing is animated, as nothing is lost.
        Assert.Equal(new[] { ("left", 250.0), ("top", 1000.0) },
            style.Transitions.Select(transition => (transition.CssProperty, transition.DurationMs)));
    }

    [Fact]
    public void TheNativeMapDecidesAboutEveryRegistryKeyword()
    {
        // Honoured or reported: no keyword of a native-supported property is left to a dictionary lookup.
        foreach ((string name, string keyword) in NativePropertyMap.ReportedKeywords
                     .SelectMany(pair => pair.Value.Select(word => (pair.Key, word))))
        {
            MossCompilation compilation = Compile(
                $"style s {{ {PropertyRegistry.Find(name)!.MossName}: {keyword} }}");
            NativeStyleResult result = NativeStyleResolver.ResolveStyle(compilation.Styles, "s", VIEWPORT);
            Assert.Equal("LF1204", Assert.Single(result.Diagnostics).Code);
        }

        foreach (PropertyDefinition property in PropertyRegistry.All.Where(candidate => candidate.NativeSupported
                     && candidate.ValueKind == StyleValueKind.Keyword))
        {
            HashSet<string> reported = NativePropertyMap.ReportedKeywords.TryGetValue(property.Name,
                out ImmutableArray<string> listed)
                ? listed.ToHashSet(StringComparer.Ordinal)
                : new HashSet<string>(StringComparer.Ordinal);
            foreach (string keyword in property.Keywords.Where(word => word != "baseline"
                         && !reported.Contains(word)))
            {
                Assert.True(NativeStyleResolver.ResolveStyle(
                    Compile($"style s {{ {property.MossName}: {keyword} }}").Styles, "s", VIEWPORT).IsSuccess,
                    property.MossName + ": " + keyword);
            }
        }
    }

    private static NativeStyle Resolve(string moss, NativeStates states = NativeStates.None)
    {
        NativeStyleResult result = NativeStyleResolver.ResolveStyle(Compile(moss).Styles, "s", VIEWPORT, states);
        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        return result.Style!;
    }

    private static MossCompilation Compile(string moss)
    {
        MossCompilation compilation = MossCompiler.Compile(moss, "native.moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics) + "\n" + moss);
        return compilation;
    }
}
