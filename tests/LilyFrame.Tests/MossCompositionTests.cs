using System.Collections.Immutable;
using System.Text.RegularExpressions;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Properties;

namespace LilyFrame.Tests;

public sealed class MossCompositionTests
{
    private const string COLORS = "style a { color: #ff0000 } style b { color: #0000ff }";

    [Fact]
    public void LegacyClassConcatenationReproducesCascadeBugRegardlessOfHtmlClassOrder()
    {
        CssEmission legacy = AtomicCssEmitter.Emit(Compile(COLORS).Styles);
        string[] ab = legacy.ClassesFor("a").Concat(legacy.ClassesFor("b")).ToArray();
        string[] ba = legacy.ClassesFor("b").Concat(legacy.ClassesFor("a")).ToArray();

        // Freeze the old simple API's exact bytes and class identities, not just its observed winner.
        // (Every sheet is layered since sheets without variants are too: both atoms in lf-base, the tie the same.)
        Assert.Equal("@layer lf-page,lf-elements,lf-base,lf-variants,lf-combos;"
            + "@layer lf-base{.lf-c3f0d9a5867d{color:#0000ff;}.lf-51cbea8a778e{color:#ff0000;}}", legacy.Css);
        Assert.Equal(new[] { "lf-51cbea8a778e" }, legacy.ClassesFor("a").ToArray());
        Assert.Equal(new[] { "lf-c3f0d9a5867d" }, legacy.ClassesFor("b").ToArray());

        // Same specificity: stylesheet order, NOT the order of tokens in class="...", breaks the tie.
        Assert.Equal("#ff0000", Value(legacy.Css, ab, "color"));
        Assert.Equal("#ff0000", Value(legacy.Css, ba, "color"));
        Assert.NotEqual("#0000ff", Value(legacy.Css, ab, "color"));
    }

    [Fact]
    public void LaterStyleWinsInBothOrdersAndWhenAValueReappears()
    {
        MossCompilation compilation = Compile(COLORS);
        Node abNode = new Node(NodeKind.Box).WithStyles("a", "b");
        MossComposition ab = MossStyleComposer.Compose(compilation, abNode.Styles);
        MossComposition ba = Compose(compilation, "b", "a");
        MossComposition aba = Compose(compilation, "a", "b", "a");

        Assert.True(ab.IsSuccess);
        Assert.Equal("#0000ff", Value(ab.Css, ab.Classes, "color"));
        Assert.Equal("#ff0000", Value(ba.Css, ba.Classes, "color"));
        Assert.Equal(ba.Css, aba.Css);
        Assert.NotEqual(ab.Classes.ToArray(), ba.Classes.ToArray());
        Assert.Single(ab.Classes);
    }

    [Fact]
    public void SameValuesAndRepeatedStylesProduceTheSameContentAddressedClass()
    {
        MossCompilation compilation = Compile("style a { padding: 8px; color: #ABC } " +
            "style b { color: #aabbcc; padding: 8px }");
        MossComposition a = Compose(compilation, "a");
        MossComposition ab = Compose(compilation, "a", "b");
        MossComposition ba = Compose(compilation, "b", "a", "b");

        Assert.Equal(a.Css, ab.Css);
        Assert.Equal(ab.Css, ba.Css);
        Assert.Equal(a.Classes.ToArray(), ba.Classes.ToArray());
    }

    [Fact]
    public void IndependentCompositionsAreScopedAndStylesheetOrderDoesNotChangeTheWinner()
    {
        MossCompilation compilation = Compile(COLORS + " style unrelated { color: #ffffff }");
        MossComposition ab = Compose(compilation, "a", "b");
        MossComposition ba = Compose(compilation, "b", "a");
        CssEmission legacy = AtomicCssEmitter.Emit(compilation.Styles);

        foreach (string css in new[] { ab.Css + ba.Css, ba.Css + ab.Css, legacy.Css + ab.Css + ba.Css,
                     ba.Css + ab.Css + legacy.Css })
        {
            Assert.Equal("#0000ff", Value(css, ab.Classes, "color"));
            Assert.Equal("#ff0000", Value(css, ba.Classes, "color"));
            Assert.Null(Value(css, new[] { "unrelated" }, "color"));
        }
    }

    [Fact]
    public void AliasesAreOneTypedPropertyAndUnrelatedDeclarationsSurvive()
    {
        MossCompilation compilation = Compile("style a { font-size: 24px; padding: 8px; justify: center } " +
            "style b { fontSize: 12px; direction: column; transition: background-color 1s }");
        MossComposition ab = Compose(compilation, "a", "b");
        MossComposition ba = Compose(compilation, "b", "a");

        Assert.Equal("12px", Value(ab.Css, ab.Classes, "font-size"));
        Assert.Equal("24px", Value(ba.Css, ba.Classes, "font-size"));
        Assert.Equal("8px", Value(ab.Css, ab.Classes, "padding"));
        Assert.Equal("center", Value(ab.Css, ab.Classes, "justify-content"));
        Assert.Equal("column", Value(ab.Css, ab.Classes, "flex-direction"));
        Assert.Equal("background-color 1000ms ease", Value(ab.Css, ab.Classes, "transition"));
    }

    [Fact]
    public void CompoundPropertyReplacementRemovesEveryLosingCssDeclaration()
    {
        MossCompilation compilation = Compile("style on { ellipsis: true; outline: 2px #ABC offset 4px } " +
            "style off { ellipsis: false; outline: none }");
        MossComposition off = Compose(compilation, "on", "off");
        MossComposition on = Compose(compilation, "off", "on");

        Assert.Null(Value(off.Css, off.Classes, "overflow"));
        Assert.Equal("normal", Value(off.Css, off.Classes, "white-space"));
        Assert.Equal("clip", Value(off.Css, off.Classes, "text-overflow"));
        Assert.Null(Value(off.Css, off.Classes, "outline-offset"));
        Assert.Equal("none", Value(off.Css, off.Classes, "outline"));
        Assert.Equal("hidden", Value(on.Css, on.Classes, "overflow"));
        Assert.Equal("nowrap", Value(on.Css, on.Classes, "white-space"));
        Assert.Equal("4px", Value(on.Css, on.Classes, "outline-offset"));
    }

    [Theory]
    [InlineData("padding", "1px 2px 3px 4px", "8px")]
    [InlineData("margin", "1px auto", "0")]
    [InlineData("gap", "1px 2px", "3px")]
    [InlineData("radius", "1px 2px 3px 4px", "8px")]
    [InlineData("border", "1px #ABC", "none")]
    [InlineData("background", "linear-gradient(90deg, #000, #FFF)", "#123456")]
    [InlineData("transition", "opacity 1s, background-color 2s", "opacity 0ms")]
    public void ShorthandValuesAreReplacedWholeRatherThanMergedAsAtoms(string property, string first, string last)
    {
        MossCompilation compilation = Compile($"style a {{ {property}: {first} }} " +
            $"style b {{ {property}: {last} }}");
        MossComposition ab = Compose(compilation, "a", "b");
        MossComposition ba = Compose(compilation, "b", "a");

        Assert.Equal(Compose(compilation, "b").Css, ab.Css);
        Assert.Equal(Compose(compilation, "a").Css, ba.Css);
    }

    [Fact]
    public void ExtendsIsFlattenedBeforeOrderedComposition()
    {
        MossCompilation compilation = Compile("style parent { padding: 1px 2px; color: #fff; ellipsis: true } " +
            "style child extends parent { padding: 8px; ellipsis: false } " +
            "style last { color: #000 }");
        MossComposition result = Compose(compilation, "child", "last");

        Assert.Equal("8px", Value(result.Css, result.Classes, "padding"));
        Assert.Equal("#000000", Value(result.Css, result.Classes, "color"));
        Assert.Null(Value(result.Css, result.Classes, "overflow"));
        Assert.Equal(Compose(compilation, "parent", "child", "last").Css, result.Css);
    }

    [Theory]
    [InlineData("style a { overflow: visible } style b { ellipsis: true }")]
    [InlineData("style a { overflow: hidden } style b { ellipsis: true }")]
    [InlineData("style a { overflow: visible; ellipsis: true } style b { }")]
    [InlineData("style p { overflow: visible } style a extends p { ellipsis: true } style b { }")]
    public void OverlappingCompoundAndShorthandEffectsFailClosedEvenWhenValuesAgree(string source)
    {
        MossCompilation compilation = Compile(source);
        AssertFailure(MossStyleComposer.Compose(compilation, new[] { "a", "b" }), "LF1122");
        AssertFailure(MossStyleComposer.Compose(compilation, new[] { "b", "a" }), "LF1122");
    }

    [Fact]
    public void OverlapCheckRunsAfterWholePropertyReplacement()
    {
        MossCompilation compilation = Compile("style a { overflow: auto; ellipsis: true } " +
            "style b { ellipsis: false }");
        MossComposition result = Compose(compilation, "a", "b");

        Assert.Equal("auto", Value(result.Css, result.Classes, "overflow"));
        Assert.Equal("normal", Value(result.Css, result.Classes, "white-space"));
    }

    [Theory]
    [InlineData("style a { :hover { color: #fff } } style b { color: #000 }")]
    [InlineData("style a { color: #fff } style b { :hover { color: #000 } }")]
    [InlineData("style a { :hover { color: #fff } } style b { :hover { color: #000 } }")]
    [InlineData("style a { @compact { color: #fff } } style b { color: #000 }")]
    [InlineData("style a { color: #fff } style b { @compact { color: #000 } }")]
    [InlineData("style a { :hover { color: #fff } } style b { @compact { color: #000 } }")]
    [InlineData("style a { @compact { :focus { outline: 1px #fff } } } style b { outline: none }")]
    [InlineData("style a { @wide { padding: 1px } } style b { @compact { padding: 2px } }")]
    [InlineData("style a { :hover { ellipsis: true } } style b { overflow: visible }")]
    [InlineData("style a { :hover { color: #fff } } style b { padding: 1px }")]
    [InlineData("style p { :hover { color: #fff } } style a extends p { } style b { color: #000 }")]
    public void AllConditionalCompositionIsRejectedRatherThanGuessingPrecedence(string source)
    {
        MossCompilation compilation = Compile(source);
        AssertFailure(MossStyleComposer.Compose(compilation, new[] { "a", "b" }), "LF1121");
        AssertFailure(MossStyleComposer.Compose(compilation, new[] { "b", "a" }), "LF1121");
    }

    [Fact]
    public void ConditionalSingleStyleAlsoFailsClosedAndLegacyLookupIsUnchanged()
    {
        MossCompilation compilation = Compile("style a { color: #fff; :hover { color: #000 } }");
        AssertFailure(MossStyleComposer.Compose(compilation, new[] { "a" }), "LF1121");
        CssEmission legacy = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.Contains(":hover", legacy.Css, StringComparison.Ordinal);
        Assert.Equal(2, legacy.ClassesFor("a").Length);
        Assert.Empty(legacy.ClassesFor("missing"));
    }

    [Fact]
    public void LegacyConditionSpecificityCannotBeRepairedBySortingClassTokens()
    {
        MossCompilation compilation = Compile("style a { :hover { color: #fff } } " +
            "style b { @compact { color: #000 } }");
        CssEmission legacy = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(legacy.Css.IndexOf(":hover", StringComparison.Ordinal) <
            legacy.Css.IndexOf("@media", StringComparison.Ordinal));
        // Despite that source order, .atom:hover has specificity (0,2,0), versus (0,1,0) in @compact.
        // The new API rejects this case rather than claiming that a later breakpoint/style wins in the browser.
        AssertFailure(MossStyleComposer.Compose(compilation, new[] { "a", "b" }), "LF1121");
    }

    [Theory]
    [InlineData("missing")]
    [InlineData("A")]
    [InlineData("")]
    public void UnknownStyleNamesAreErrorsNotEmptySuccessfulMappings(string name)
    {
        MossCompilation compilation = Compile(COLORS);
        MossComposition result = MossStyleComposer.Compose(compilation, new[] { "a", name });
        AssertFailure(result, "LF1120");
        LfDiagnostic diagnostic = Assert.Single(result.Diagnostics);
        Assert.False(string.IsNullOrWhiteSpace(diagnostic.Why));
        Assert.False(string.IsNullOrWhiteSpace(diagnostic.Help));
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == diagnostic.Code);
    }

    [Theory]
    [InlineData("style a { padding: 1px; padding-inline: 2px }", "LF1101")]
    [InlineData("style a { font-size: 1px; fontSize: 2px }", "LF1114")]
    public void InvalidCompilationsNeverEmitRecoveredPartialStyles(string source, string code)
    {
        MossComposition result = MossStyleComposer.Compose(MossCompiler.Compile(source), new[] { "a" });
        AssertFailure(result, code);
    }

    [Fact]
    public void UnreviewedMappingsCannotBypassShorthandValidationThroughHandBuiltSheets()
    {
        MossCompilation compilation = Compile("style a { padding: 8px }");
        ResolvedStyle style = compilation.Styles.FindStyle("a")!;
        ResolvedDeclaration declaration = style.Base.Declarations[0];
        PropertyDefinition unreviewed = declaration.Property with
        {
            EmitCss = (_, _) => ImmutableArray.Create(new CssDeclaration("padding-top", "2px")),
        };
        ResolvedBlock block = style.Base with
        {
            Declarations = ImmutableArray.Create(declaration with { Property = unreviewed }),
        };
        compilation = compilation with
        {
            Styles = compilation.Styles with
            {
                Styles = ImmutableArray.Create(style with { Blocks = ImmutableArray.Create(block) }),
            },
        };

        AssertFailure(MossStyleComposer.Compose(compilation, new[] { "a" }), "LF1123");
    }

    [Fact]
    public void EmptyCompositionAndEmptyStylesAreSuccessfulAndEmitNothing()
    {
        MossCompilation compilation = Compile("style empty { }");
        foreach (string[] names in new[] { Array.Empty<string>(), new[] { "empty" } })
        {
            MossComposition result = Compose(compilation, names);
            Assert.Empty(result.Css);
            Assert.Empty(result.Classes);
        }
    }

    [Fact]
    public void EveryCurrentRegistryMappingHasAnAuditedWriteSetAndAssetsArePreserved()
    {
        const string source = """
            tokens { space: 4px }
            style all {
                display: flex; direction: row; wrap: wrap; gap: 1px; padding: space; margin: auto
                justify: center; align: center; alignSelf: auto; grow: 1; shrink: 1; basis: auto
                width: auto; height: auto; minWidth: 0; maxWidth: none; minHeight: 0; maxHeight: none
                background: #fff; border: 1px #000; radius: 2px; shadow: none; opacity: 1
                overflow: auto; cursor: default; fontFamily: Inter; fontSize: 12px; fontWeight: 400
                lineHeight: 1; letterSpacing: 0; textAlign: left; color: #000; ellipsis: false
                outline: 1px #fff offset 2px; transition: opacity 0ms; transform: none; filter: none
                backdropFilter: none
                mixBlendMode: normal; animation: fade 1s; grid: 1fr 1fr; position: relative
                flex: 1 1 auto; font: 12px 1.4 Inter; rowGap: 1px; columnGap: 1px
                paddingTop: 1px; paddingRight: 1px; paddingBottom: 1px; paddingLeft: 1px
                marginTop: 1px; marginRight: 1px; marginBottom: 1px; marginLeft: auto
                borderWidth: 1px; borderStyle: solid; borderColor: #000
                borderTop: 1px #000; borderRight: 1px #000; borderBottom: 1px #000; borderLeft: 1px #000
                borderTopWidth: 1px; borderRightWidth: 1px; borderBottomWidth: 1px; borderLeftWidth: 1px
                borderCollapse: collapse; backgroundClip: padding-box; boxSizing: border-box
                overflowX: auto; overflowY: hidden; whiteSpace: nowrap; textOverflow: clip
                textTransform: none; fontStyle: normal; fontVariantNumeric: tabular-nums; wordBreak: normal
                overflowWrap: normal; verticalAlign: baseline; outlineOffset: 1px
                lineClamp: none; listStyle: none; textDecoration: underline; textDecorationColor: #000
                textUnderlineOffset: auto; clip: auto; order: 1; textSizeAdjust: 100%; fontSmoothing: auto
                scrollPaddingTop: 0; textDecorationThickness: 1px; fontFeatureSettings: normal
                top: 0; right: 0; bottom: 0; left: 0; zIndex: 1; transformOrigin: 0 0
                pointerEvents: auto; userSelect: none; appRegion: drag; colorScheme: light; content: ""
                fill: none; fillOpacity: 1; stroke: #000; strokeWidth: 1px; strokeOpacity: 1; strokeDasharray: none
                paintOrder: normal
            }
            @keyframes fade { from { opacity: 0 } to { opacity: 1 } }
            """;
        MossCompilation compilation = Compile(source);
        Assert.Equal(PropertyRegistry.All.Length, compilation.Styles.FindStyle("all")!.Base.Declarations.Length);
        MossComposition result = Compose(compilation, "all");

        Assert.Contains(":root{--lf-space:4px;}", result.Css, StringComparison.Ordinal);
        Assert.Contains("@keyframes lf-kf-fade", result.Css, StringComparison.Ordinal);
        Assert.Contains("animation:lf-kf-fade", result.Css, StringComparison.Ordinal);
        Assert.Contains("-webkit-backdrop-filter:none;backdrop-filter:none;", result.Css, StringComparison.Ordinal);
    }

    [Fact]
    public void OutputIsDeterministicAcrossSourceStyleOrderAndRepeatedCalls()
    {
        MossCompilation first = Compile(COLORS);
        MossCompilation reordered = Compile("style b { color: #0000ff } style a { color: #ff0000 }");
        MossComposition expected = Compose(first, "a", "b");
        Assert.Equal(expected.Css, Compose(first, "a", "b").Css);
        Assert.Equal(expected.Css, Compose(reordered, "a", "b").Css);
    }

    private static MossCompilation Compile(string source)
    {
        MossCompilation compilation = MossCompiler.Compile(source, "composition.moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        return compilation;
    }

    private static MossComposition Compose(MossCompilation compilation, params string[] names)
    {
        MossComposition result = MossStyleComposer.Compose(compilation, names);
        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        return result;
    }

    private static void AssertFailure(MossComposition result, string code)
    {
        Assert.False(result.IsSuccess);
        Assert.Empty(result.Css);
        Assert.Empty(result.Classes);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == code && diagnostic.IsError);
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == code);
    }

    // Deliberately narrow oracle for the emitted unconditional class rules, not a browser or general CSS parser.
    // All matching selectors have specificity (0,1,0). Membership determines applicability; source order wins ties.
    private static string? Value(string css, IEnumerable<string> classes, string property)
    {
        Assert.DoesNotContain("@media", css, StringComparison.Ordinal);
        HashSet<string> attached = classes.ToHashSet(StringComparer.Ordinal);
        string? value = null;
        foreach (Match rule in Regex.Matches(css, @"\.([a-z0-9-]+)\{([^{}]*)\}"))
        {
            if (!attached.Contains(rule.Groups[1].Value))
            {
                continue;
            }

            foreach (string declaration in rule.Groups[2].Value.Split(';', StringSplitOptions.RemoveEmptyEntries))
            {
                int colon = declaration.IndexOf(':');
                Assert.True(colon > 0);
                if (declaration[..colon] == property)
                {
                    value = declaration[(colon + 1)..];
                }
            }
        }

        return value;
    }
}
