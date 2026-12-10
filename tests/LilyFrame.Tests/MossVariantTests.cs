using System.Collections.Immutable;
using System.Text;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Moss.Syntax;
using LilyFrame.Style.Native;
using LilyFrame.Web;

namespace LilyFrame.Tests;

/// <summary>
/// Typed variants inside a style: syntax, resolution, diagnostics, the three cascade layers of the CSS and the
/// precedence they guarantee (checked on the emitted CSS with <see cref="LayeredCss"/>).
/// </summary>
public sealed class MossVariantTests
{
    /// <summary>What main emitted for <c>style s { width: 1px; variant on { width: 2px } }</c> before every sheet
    /// was layered (bd7181fa): a sheet with variants keeps it byte for byte.</summary>
    private const string VARIED_BEFORE = "@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-combos;"
        + "@layer lf-base{.lf-1a4c47a3c773{width:1px;}}@layer lf-variants.v0{.lf-93f8d139619a{width:2px;}}";

    /// <summary>The example of the plan (LILYFRAME_FLETX_MOSS_PLAN.md §3.2).</summary>
    internal const string ITEM = """
        style item {
            padding: 8px 12px
            :hover { background: #eee }
            variant selected {                       // a yes/no
                background: #dde
                :hover { background: #ccd }
            }
            variant size: small | medium | large {   // one choice among several
                small  { padding: 4px 8px }
                large  { padding: 12px 16px }
            }
            when selected and size.small {           // one precise combination
                font-weight: 600
            }
        }
        """;

    private static readonly IReadOnlyDictionary<string, string> NO_ROOT = new Dictionary<string, string>();

    /// <summary>Compares two sequences of class tokens item by item (an ImmutableArray compares by identity).</summary>
    private static void Same(IEnumerable<string> expected, IEnumerable<string> actual) =>
        Assert.Equal(expected.ToArray(), actual.ToArray());

    private static MossCompilation Compile(string moss)
    {
        MossCompilation compilation = MossCompiler.Compile(moss, "variants.moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        return compilation;
    }

    private static CssEmission Emit(string moss)
    {
        CssEmission emission = AtomicCssEmitter.Emit(Compile(moss).Styles);
        Assert.True(emission.IsSuccess, string.Join("\n", emission.Diagnostics));
        return emission;
    }

    private static Dictionary<string, string> Values(params string[] pairs)
    {
        Dictionary<string, string> values = new Dictionary<string, string>(StringComparer.Ordinal);
        for (int index = 0; index < pairs.Length; index += 2)
        {
            values.Add(pairs[index], pairs[index + 1]);
        }

        return values;
    }

    /// <summary>What the browser's cascade gives an element of a style under an assignment of variants.</summary>
    private static Dictionary<string, string> Computed(CssEmission emission, string style, NativeStates states,
        params string[] pairs) =>
        LayeredCss.Parse(emission.Css).Cascade(emission.ClassesFor(style, Values(pairs)), 1000, states, NO_ROOT);

    // ------------------------------------------------------------ syntax

    [Fact]
    public void TheParserReadsAYesNoVariantAChoiceAndAWhen()
    {
        MossCompilation compilation = Compile(ITEM);

        StyleNode style = Assert.IsType<StyleNode>(Assert.Single(compilation.Syntax.Items));
        VariantNode[] variants = style.Body.Members.OfType<VariantNode>().ToArray();
        Assert.Equal(2, variants.Length);
        Assert.Equal("selected", variants[0].Name);
        Assert.False(variants[0].IsChoice);
        Assert.Empty(variants[0].Options);
        Assert.Single(variants[0].Body.Declarations);
        Assert.Single(variants[0].Body.Members.OfType<StateBlockNode>());
        Assert.Equal("size", variants[1].Name);
        Assert.True(variants[1].IsChoice);
        Assert.Equal(new[] { "small", "medium", "large" }, variants[1].Options.Select(option => option.Name));
        Assert.All(variants[1].Options, option => Assert.False(option.IsDefault));
        Assert.Equal(new[] { "small", "large" },
            variants[1].Body.Members.OfType<VariantOptionBlockNode>().Select(block => block.Option));
        WhenNode combination = Assert.Single(style.Body.Members.OfType<WhenNode>());
        Assert.Equal(new[] { ("selected", (string?)null), ("size", "small") },
            combination.Terms.Select(term => (term.Variant, term.Option)));
        Assert.Single(combination.Body.Declarations);
    }

    [Fact]
    public void TheDefaultMarkerIsReadBeforeAnOption()
    {
        MossCompilation compilation = Compile(
            "style s { variant size: small | default medium | large { small { width: 1px } } }");

        VariantNode variant = Assert.Single(Assert.IsType<StyleNode>(compilation.Syntax.Items[0]).Body.Members
            .OfType<VariantNode>());
        Assert.Equal(new[] { false, true, false }, variant.Options.Select(option => option.IsDefault));
        Assert.Equal("medium", compilation.Styles.FindStyle("s")!.FindVariant("size")!.DefaultOption);
    }

    [Fact]
    public void TheOptionListMayContinueOnTheNextLineAfterABar()
    {
        MossCompilation compilation = Compile("style s { variant tone: calm |\n    loud |\n    mute { } }");

        Assert.Equal(new[] { "calm", "loud", "mute" },
            compilation.Styles.FindStyle("s")!.FindVariant("tone")!.Options.Select(option => option.Name));
    }

    [Fact]
    public void APropertyNamedLikeTheKeywordsIsStillADeclarationError()
    {
        // `variant: …` and `when: …` are declarations (of unknown properties), not variant syntax.
        MossCompilation compilation = MossCompiler.Compile("style s { variant: 1px; when: 2px }", "p.moss");

        Assert.Equal(new[] { "LF1101", "LF1101" }, compilation.Diagnostics.Select(diagnostic => diagnostic.Code));
    }

    [Fact]
    public void TheFormatterKeepsVariantsAndIsIdempotent()
    {
        string source = "style s {\n    // base\n    width: 1px\n    variant on { :hover { width: 2px } }\n"
            + "    variant size: a | default b {\n        // the small one\n        a { width: 3px }\n    }\n"
            + "    when on and size.a { @medium { width: 4px } }\n}\n";

        string formatted = MossFormatter.Format(source);

        Assert.Equal("""
            style s {
                // base
                width: 1px;
                variant on {
                    :hover {
                        width: 2px;
                    }
                }
                variant size: a | default b {
                    // the small one
                    a {
                        width: 3px;
                    }
                }
                when on and size.a {
                    @medium {
                        width: 4px;
                    }
                }
            }

            """.ReplaceLineEndings("\n"), formatted);
        Assert.Equal(formatted, MossFormatter.Format(formatted));
        Assert.Equal(Compile(source).Styles.Dump(), Compile(formatted).Styles.Dump());
    }

    // ------------------------------------------------------------ resolution

    [Fact]
    public void AYesNoVariantIsOffByDefaultAndAChoiceTakesItsFirstOption()
    {
        ResolvedStyle item = Compile(ITEM).Styles.FindStyle("item")!;

        Assert.True(item.HasVariants);
        ResolvedVariant selected = item.FindVariant("selected")!;
        Assert.False(selected.IsChoice);
        Assert.Equal("false", selected.DefaultValue);
        Assert.Null(selected.DefaultOption);
        Assert.Equal(new[] { "false", "true" }, selected.Values);
        Assert.Empty(selected.BlocksFor("false"));
        Assert.Equal(new[] { "base", ":hover" }, selected.BlocksFor("true").Select(block => block.Condition.ToString()));
        ResolvedVariant size = item.FindVariant("size")!;
        Assert.True(size.IsChoice);
        Assert.Equal("small", size.DefaultOption);
        Assert.Equal("small", size.DefaultValue);
        Assert.Equal(new[] { "small", "medium", "large" }, size.Values);
        // An option may have no block: it adds nothing.
        Assert.Empty(size.BlocksFor("medium"));
        Assert.Equal("12px 16px", size.BlocksFor("large")[0].Find("padding")!.Value.ToCss());
        ResolvedCombination combination = Assert.Single(item.Combinations);
        Assert.Equal(new[] { "selected", "size.small" }, combination.Terms.Select(term => term.ToString()));
        // The base keeps only what is outside the variants.
        Assert.Equal("8px 12px", item.ValueText("padding"));
        Assert.Null(item.ValueText("fontWeight"));
    }

    [Fact]
    public void AnAssignmentIsCompletedWithDefaultsAndCheckedAgainstTheStyle()
    {
        ResolvedStyle item = Compile(ITEM).Styles.FindStyle("item")!;

        ImmutableDictionary<string, string>? defaults = item.CompleteVariantValues(null, out string? none);
        Assert.Null(none);
        Assert.Equal("false", defaults!["selected"]);
        Assert.Equal("small", defaults["size"]);
        ImmutableDictionary<string, string>? given = item.CompleteVariantValues(Values("size", "large"), out _);
        Assert.Equal("large", given!["size"]);
        Assert.Equal("false", given["selected"]);
        Assert.Null(item.CompleteVariantValues(Values("colour", "red"), out string? unknownVariant));
        Assert.Contains("no variant `colour`", unknownVariant);
        Assert.Null(item.CompleteVariantValues(Values("size", "huge"), out string? unknownOption));
        Assert.Contains("no value `huge`", unknownOption);
        // A yes/no variant is not a choice of names: only true and false.
        Assert.Null(item.CompleteVariantValues(Values("selected", "yes"), out string? notBoolean));
        Assert.Contains("`false`, `true`", notBoolean);
    }

    [Fact]
    public void StatesBreakpointsAndPlatformsAreAllowedInAVariantAnOptionAndAWhen()
    {
        ResolvedStyle style = Compile("""
            style s {
                variant on {
                    width: 1px
                    :focus { width: 2px }
                    @medium { width: 3px; :active { width: 4px } }
                    @macos { width: 5px; :hover { width: 6px } }
                }
                variant kind: a | b {
                    b { @wide { height: 1px } @mobile { height: 2px } :disabled { height: 3px } }
                }
                when on and kind.b { @compact { opacity: 0.5 } @native { opacity: 0.4 } :hover { opacity: 0.3 } }
            }
            """).Styles.FindStyle("s")!;

        Assert.Equal(new[] { "base", ":focus", "@medium", "@medium:active", "@macos", "@macos:hover" },
            style.FindVariant("on")!.Blocks.Select(block => block.Condition.ToString()));
        Assert.Equal(new[] { ":disabled", "@wide", "@mobile" },
            style.FindVariant("kind")!.BlocksFor("b").Select(block => block.Condition.ToString()));
        Assert.Equal(new[] { ":hover", "@compact", "@native" },
            style.Combinations[0].Blocks.Select(block => block.Condition.ToString()));
    }

    [Fact]
    public void ExtendsInheritsTheParentsVariantsBeforeTheChildsOwn()
    {
        ResolvedStyleSheet sheet = Compile("""
            style parent {
                width: 1px
                variant on { width: 2px }
                variant size: a | b { b { width: 3px } }
                when on and size.b { width: 4px }
            }
            style child extends parent {
                variant loud { width: 5px }
                when on and loud { width: 6px }
                when loud and size.a { width: 7px }
            }
            style grandchild extends child { height: 1px }
            """).Styles;

        ResolvedStyle child = sheet.FindStyle("child")!;
        Assert.Equal(new[] { "on", "size", "loud" }, child.Variants.Select(variant => variant.Name));
        Assert.Equal(new[] { "parent", "parent", "child" }, child.Variants.Select(variant => variant.DeclaredIn));
        Assert.Equal(new[] { "on and size.b", "on and loud", "loud and size.a" },
            child.Combinations.Select(combination => string.Join(" and ", combination.Terms)));
        // The parent is not changed by its child, and a grandchild inherits the whole chain.
        Assert.Equal(new[] { "on", "size" }, sheet.FindStyle("parent")!.Variants.Select(variant => variant.Name));
        Assert.Equal(new[] { "on", "size", "loud" },
            sheet.FindStyle("grandchild")!.Variants.Select(variant => variant.Name));
        Assert.Equal(3, sheet.FindStyle("grandchild")!.Combinations.Length);
    }

    // ------------------------------------------------------------ diagnostics

    [Theory]
    // LF1126: the same name twice in a style, or a name the parent already has.
    [InlineData("style s { variant a { } variant a { } }", "LF1126", "more than once")]
    [InlineData("style p { variant a { } } style s extends p { variant a: x | y { } }", "LF1126", "already declared by `p`")]
    // LF1127: a property's name (either spelling), a word of the syntax, a dotted name.
    [InlineData("style s { variant padding { } }", "LF1127", "name of a style property")]
    [InlineData("style s { variant font-weight { } }", "LF1127", "name of a style property")]
    [InlineData("style s { variant fontWeight { } }", "LF1127", "name of a style property")]
    [InlineData("style s { variant when { } }", "LF1127", "word of the variant syntax")]
    [InlineData("style s { variant default { } }", "LF1127", "word of the variant syntax")]
    [InlineData("style s { variant a.b { } }", "LF1127", "contains a dot")]
    [InlineData("style s { variant a: x | and { } }", "LF1127", "option name `and`")]
    [InlineData("style s { variant a: default | x { } }", "LF1127", "option name `default`")]
    [InlineData("style s { variant a: x | y.z { } }", "LF1127", "contains a dot")]
    // LF1128: an option listed twice, or with two blocks.
    [InlineData("style s { variant a: x | y | x { } }", "LF1128", "listed more than once")]
    [InlineData("style s { variant a: x | y { x { } x { } } }", "LF1128", "more than one block")]
    // LF1129: a block or a term for an option the header does not list.
    [InlineData("style s { variant a: small | large { smal { } } }", "LF1129", "did you mean `small`")]
    [InlineData("style s { variant a: x | y { } when a.z { } }", "LF1129", "no option `z`")]
    // LF1130: a `when` on a variant the style does not have.
    [InlineData("style s { variant selected { } when selectd { } }", "LF1130", "did you mean `selected`")]
    [InlineData("style s { when a { } }", "LF1130", "no variant `a`")]
    [InlineData("style p { } style s extends p { when a { } }", "LF1130", "no variant `a`")]
    // LF1131: a term of the wrong shape, or a variant twice.
    [InlineData("style s { variant a { } when a.on { } }", "LF1131", "yes/no variant")]
    [InlineData("style s { variant a: x | y { } when a { } }", "LF1131", "say which option")]
    [InlineData("style s { variant a: x | y { } when a.x and a.y { } }", "LF1131", "never active together")]
    [InlineData("style s { variant a { } when a and a { } }", "LF1131", "twice")]
    // LF1132: two default markers.
    [InlineData("style s { variant a: default x | default y { } }", "LF1132", "both `x` and `y`")]
    // LF1133: the same combination twice, in any order of terms, or again in a child.
    [InlineData("style s { variant a { } variant b { } when a and b { } when b and a { } }", "LF1133", "already has")]
    [InlineData("style p { variant a { } when a { } } style s extends p { when a { } }", "LF1133", "already has")]
    // LF1013: variants and `when` only directly in a style; a choice holds option blocks only.
    [InlineData("style s { variant a { variant b { } } }", "LF1013", "variant cannot be declared inside")]
    [InlineData("style s { variant a { when a { } } }", "LF1013", "`when` cannot appear inside")]
    [InlineData("style s { @medium { variant a { } } }", "LF1013", "inside a breakpoint block")]
    [InlineData("style s { :hover { when a { } } }", "LF1013", "inside a state block")]
    [InlineData("style s { variant a: x | y { :hover { } } }", "LF1013", "inside a choice variant")]
    [InlineData("style s { variant a: x | y { @medium { } } }", "LF1013", "inside a choice variant")]
    [InlineData("style s { variant a { :hover { @medium { } } } }", "LF1013", "inside a state block")]
    [InlineData("tokens { variant a { } }", "LF1013", "inside `tokens`")]
    // LF1010: a malformed header or body.
    [InlineData("style s { variant a: { } }", "LF1010", "expected an option name")]
    [InlineData("style s { variant a: x | { } }", "LF1010", "expected an option name")]
    [InlineData("style s { variant a: x y { } }", "LF1010", "expected `|` or `{`")]
    [InlineData("style s { variant a b { } }", "LF1010", "expected `{` or `:`")]
    [InlineData("style s { variant a: x | y { width: 1px } }", "LF1010", "expected an option block")]
    [InlineData("style s { variant a { } when a and { } }", "LF1010", "expected a variant name")]
    [InlineData("style s { variant a { } when a a { } }", "LF1010", "expected `and` or `{`")]
    [InlineData("style s { variant a { } when a, a { } }", "LF1010", "expected `and` or `{`")]
    [InlineData("style s { width: 1px | 2px }", "LF1010", "expected")]
    public void EveryVariantMistakeHasADiagnostic(string source, string code, string message)
    {
        MossCompilation compilation = MossCompiler.Compile(source, "variants.moss");

        Assert.False(compilation.IsSuccess);
        Assert.Contains(compilation.Diagnostics, diagnostic => diagnostic.Code == code
            && (diagnostic.Message + " " + diagnostic.Help).Contains(message, StringComparison.Ordinal));
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == code);
        LfDiagnostic first = compilation.Diagnostics.First(diagnostic => diagnostic.Code == code);
        Assert.InRange(first.Location.Span.Start, 0, source.Length);
        Assert.InRange(first.Location.Span.End, first.Location.Span.Start, source.Length);
    }

    [Theory]
    [InlineData("style s { variant a { } variant a { } }", 1)]
    [InlineData("style s { variant a: x | x { x { opacityy: 1 } } }", 2)]
    [InlineData("style s { variant a.b { opacity: red } }", 2)]
    [InlineData("style s { variant a: x | y { z { opacity: red } } }", 2)]
    [InlineData("style s { when nothing { opacity: red } }", 2)]
    public void AMistakeIsReportedOnceAndTheBodyIsStillChecked(string source, int diagnostics)
    {
        MossCompilation compilation = MossCompiler.Compile(source, "variants.moss");

        Assert.Equal(diagnostics, compilation.Diagnostics.Length);
    }

    [Fact]
    public void ARejectedVariantOrWhenIsNotInTheResolvedStyle()
    {
        MossCompilation compilation = MossCompiler.Compile(
            "style s { variant a { } variant a { width: 1px } variant padding { } when b { } when a.x { } }",
            "variants.moss");

        ResolvedStyle style = compilation.Styles.FindStyle("s")!;
        Assert.Equal(new[] { "a" }, style.Variants.Select(variant => variant.Name));
        Assert.Empty(style.Variants[0].Blocks);
        Assert.Empty(style.Combinations);
    }

    [Fact]
    public void ADuplicatePropertyIsCheckedInsideEachVariantBlock()
    {
        Assert.Contains(MossCompiler.Compile("style s { variant a { width: 1px; width: 2px } }").Diagnostics,
            diagnostic => diagnostic.Code == "LF1114");
        // The same property in the base, in a variant and in a `when` is the point of the feature.
        Compile("style s { width: 1px; variant a { width: 2px } when a { width: 3px } }");
    }

    [Fact]
    public void BaseOnlyCompositionRefusesAStyleWithVariants()
    {
        MossCompilation compilation = Compile("style s { width: 1px; variant a { } }");

        MossComposition composition = MossStyleComposer.Compose(compilation, new[] { "s" });

        Assert.False(composition.IsSuccess);
        Assert.Contains(composition.Diagnostics, diagnostic => diagnostic.Code == "LF1121"
            && diagnostic.Message.Contains("variants", StringComparison.Ordinal));
        Assert.Empty(composition.Css);
    }

    // ------------------------------------------------------------ CSS layers

    [Fact]
    public void ASheetWithoutVariantsIsLayeredInTheSameOrderAsOneWithVariants()
    {
        // Regression: a sheet without variants came out without its layers, and its rules, outside every layer, won
        // over every layered sheet of the page (the Studio's, the host's lf-page) and broke its layout.
        CssEmission plain = Emit("style a { width: 1px; :hover { width: 2px } @medium { width: 3px } }");

        Assert.True(plain.IsLayered);
        Assert.StartsWith(MossLayers.Statement(0, 0) + "@layer lf-base{", plain.Css);
        Assert.Equal(1, plain.Css.Split("@layer lf-page").Length - 1);
        CssStyleClasses style = Assert.Single(plain.Styles);
        Same(plain.ClassesFor("a"), style.Base);
        Assert.Empty(style.Variants);
        Assert.Empty(style.Combinations);
        Same(plain.ClassesFor("a"), plain.ClassesFor("a", null));
        LayeredCss model = LayeredCss.Parse(plain.Css);
        Assert.Equal(new[] { "lf-page", "lf-elements", "lf-base", "lf-variants", "lf-combos" }, model.Layers);
        Assert.All(model.Rules, rule => Assert.Equal("lf-base", rule.Layer));
        Assert.Equal(3, model.Rules.Count(rule => rule.Property == "width"));

        // The same layers as a sheet with variants, in the same order: its base, hover and breakpoint alike.
        CssEmission varied = Emit("style a { width: 1px; :hover { width: 2px } @medium { width: 3px } variant on { width: 4px } }");
        LayeredCss variedModel = LayeredCss.Parse(varied.Css);
        Assert.Equal(model.Rules.Select(rule => (rule.Layer, rule.Property, rule.Value)),
            variedModel.Rules.Where(rule => rule.Layer == "lf-base").Select(rule => (rule.Layer, rule.Property, rule.Value)));

        // A sheet of tokens alone declares the order all the same, for the sheets loaded after it.
        Assert.StartsWith(MossLayers.Statement(0, 0) + ":root{", Emit("tokens { space.sm: 4px }").Css);
    }

    [Fact]
    public void ASheetWithVariantsIsEmittedAsBeforeTheLayersOfSheetsWithout()
    {
        // Byte for byte the sheet main emitted before every sheet was layered (bd7181fa).
        CssEmission emission = Emit("style s { width: 1px; variant on { width: 2px } }");

        Assert.Equal(VARIED_BEFORE, emission.Css);
    }

    [Fact]
    public void ASheetWithAVariantPutsEveryRuleInALayerDeclaredOnceAtTheTop()
    {
        CssEmission emission = Emit("tokens { space.sm: 4px }\n" + ITEM + "\nstyle plain { width: space.sm }\n"
            + "@keyframes fade { from { opacity: 0 } to { opacity: 1 } }");

        Assert.True(emission.IsLayered);
        Assert.StartsWith("@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-variants.v1,lf-combos.c0;:root{", emission.Css);
        Assert.Equal(1, emission.Css.Split("@layer lf-page").Length - 1);
        LayeredCss model = LayeredCss.Parse(emission.Css);
        Assert.Equal(new[]
        {
            "lf-page", "lf-elements", "lf-base", "lf-variants", "lf-variants.v0", "lf-variants.v1", "lf-combos", "lf-combos.c0",
        }, model.Layers);
        // Only the tokens' :root is outside a layer; every atom, the plain style's too, is in one.
        Assert.All(model.Rules, rule => Assert.Equal(rule.Layer is null, rule.Selector == ":root"));
        Assert.Contains(model.Rules, rule => rule.Layer == "lf-base" && rule.Property == "width");
        Assert.DoesNotContain(model.Rules, rule => rule.Layer is "lf-page" or "lf-variants" or "lf-combos");
        Assert.EndsWith("@keyframes lf-kf-fade{0%{opacity:0;}100%{opacity:1;}}", emission.Css);
    }

    [Fact]
    public void TheLayerStatementNamesEveryLayerInOrder()
    {
        // The three levels are always named, with or without sub-layers, so that their order never depends on
        // which sheet a page loads first.
        Assert.Equal("@layer lf-page,lf-elements,lf-base,lf-variants,lf-combos;", MossLayers.Statement(0, 0));
        Assert.Equal("@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-combos;", MossLayers.Statement(1, 0));
        Assert.Equal("@layer lf-page,lf-elements,lf-base,lf-variants,lf-combos.c0;", MossLayers.Statement(0, 1));
        Assert.Equal(
            "@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-variants.v1,lf-variants.v2,lf-combos.c0,lf-combos.c1;",
            MossLayers.Statement(3, 2));
        Assert.Equal("lf-variants.v10", MossLayers.Variant(10));
        Assert.Equal("lf-combos.c0", MossLayers.Combination(0));
        Assert.Equal(("lf-page", "lf-elements", "lf-base", "lf-variants", "lf-combos"),
            (MossLayers.PAGE, MossLayers.ELEMENTS, MossLayers.BASE, MossLayers.VARIANTS, MossLayers.COMBINATIONS));
        // A sheet with variants but no `when` still names the combinations' layer.
        Assert.StartsWith("@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-combos;@layer lf-base{",
            Emit("style s { width: 1px; variant on { width: 2px } }").Css);
        // A variant with nothing in it makes the sheet layered all the same: its base is in lf-base.
        CssEmission empty = Emit("style s { width: 1px; variant on { } }");
        Assert.True(empty.IsLayered);
        Assert.StartsWith("@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-combos;@layer lf-base{.lf-", empty.Css);
        Assert.DoesNotContain("@layer lf-variants.v0{", empty.Css);
    }

    [Fact]
    public void EachPartOfAStyleHasItsOwnClassesInItsOwnLayer()
    {
        CssEmission emission = Emit(ITEM);
        LayeredCss model = LayeredCss.Parse(emission.Css);
        CssStyleClasses item = emission.FindStyle("item")!;

        string LayerOf(string className) =>
            Assert.Single(model.Rules.Where(rule => rule.Selector.Contains("." + className)).Select(r => r.Layer)
                .Distinct())!;

        Assert.Equal(2, item.Base.Length);
        Assert.All(item.Base, name => Assert.Equal("lf-base", LayerOf(name)));
        CssVariantClasses selected = item.Variants[0];
        Assert.Equal(("selected", false, (string?)null), (selected.Name, selected.IsChoice, selected.DefaultOption));
        Assert.Equal(2, selected.Classes.Length);
        Assert.Empty(selected.Options);
        Assert.All(selected.Classes, name => Assert.Equal("lf-variants.v0", LayerOf(name)));
        CssVariantClasses size = item.Variants[1];
        Assert.Equal(("size", true, (string?)"small"), (size.Name, size.IsChoice, size.DefaultOption));
        Assert.Empty(size.Classes);
        Assert.Equal(new[] { "small", "medium", "large" }, size.Options.Select(option => option.Name));
        Assert.Equal(new[] { 1, 0, 1 }, size.Options.Select(option => option.Classes.Length));
        Assert.All(size.Options.SelectMany(option => option.Classes),
            name => Assert.Equal("lf-variants.v1", LayerOf(name)));
        CssCombinationClasses combo = Assert.Single(item.Combinations);
        Assert.Equal("lf-combos.c0", LayerOf(Assert.Single(combo.Classes)));
        // No class is shared between two parts: a part's atoms are addressed with its layer.
        string[] all = item.Base.Concat(selected.Classes).Concat(size.Options.SelectMany(o => o.Classes))
            .Concat(combo.Classes).ToArray();
        Assert.Equal(all.Length, all.Distinct().Count());
    }

    [Fact]
    public void TheLegacyClassMapHoldsTheDefaultAssignment()
    {
        CssEmission emission = Emit(ITEM);
        CssStyleClasses item = emission.FindStyle("item")!;

        // Off, and the first option: the base and `small`.
        Same(item.Base.Concat(item.Variants[1].Options[0].Classes), emission.ClassesFor("item"));
        Same(emission.ClassesFor("item"), emission.ClassesFor("item", Values()));
        Same(emission.ClassesFor("item"), emission.ClassesFor("item", Values("selected", "false")));
        Same(emission.ClassesFor("item"), emission.ClassesFor("item", Values("size", "small")));
    }

    [Fact]
    public void ClassesAreTheBaseThenEachActiveVariantThenEachMatchingCombination()
    {
        CssEmission emission = Emit(ITEM);
        CssStyleClasses item = emission.FindStyle("item")!;
        ImmutableArray<string> selected = item.Variants[0].Classes;
        ImmutableArray<string> small = item.Variants[1].Options[0].Classes;
        ImmutableArray<string> large = item.Variants[1].Options[2].Classes;
        ImmutableArray<string> combo = item.Combinations[0].Classes;

        Same(item.Base.Concat(selected).Concat(small).Concat(combo),
            emission.ClassesFor("item", Values("selected", "true")));
        Same(item.Base.Concat(selected).Concat(large),
            emission.ClassesFor("item", Values("selected", "true", "size", "large")));
        Same(item.Base.Concat(selected),
            emission.ClassesFor("item", Values("size", "medium", "selected", "true")));
        Same(item.Base, emission.ClassesFor("item", Values("size", "medium")));
        Assert.Throws<ArgumentException>(() => emission.ClassesFor("missing", Values()));
        Assert.Throws<ArgumentException>(() => emission.ClassesFor("item", Values("nothing", "true")));
        Assert.Throws<ArgumentException>(() => emission.ClassesFor("item", Values("size", "huge")));
        Assert.Throws<ArgumentException>(() => emission.ClassesFor("item", Values("selected", "small")));
    }

    // ------------------------------------------------------------ precedence

    [Fact]
    public void TheExampleComputesWhatItSays()
    {
        CssEmission emission = Emit(ITEM);

        // Nothing given: off and small.
        Dictionary<string, string> plain = Computed(emission, "item", NativeStates.None);
        Assert.Equal("4px 8px", plain["padding"]);
        Assert.DoesNotContain("background", plain.Keys);
        Assert.Equal("#eeeeee", Computed(emission, "item", NativeStates.Hover)["background"]);
        Assert.Equal("8px 12px", Computed(emission, "item", NativeStates.None, "size", "medium")["padding"]);
        Assert.Equal("12px 16px", Computed(emission, "item", NativeStates.None, "size", "large")["padding"]);
        // Selected: its background, and its own hover over the base's.
        Assert.Equal("#ddddee", Computed(emission, "item", NativeStates.None, "selected", "true")["background"]);
        Assert.Equal("#ccccdd", Computed(emission, "item", NativeStates.Hover, "selected", "true")["background"]);
        // The combination, only when both hold.
        Assert.Equal("600", Computed(emission, "item", NativeStates.None, "selected", "true")["font-weight"]);
        Assert.DoesNotContain("font-weight",
            Computed(emission, "item", NativeStates.None, "selected", "true", "size", "large").Keys);
        Assert.DoesNotContain("font-weight", plain.Keys);
    }

    [Fact]
    public void AVariantWinsOverTheBaseEvenOverTheBasesMoreSpecificRules()
    {
        // The base's :hover (0,2,0) and its platform's :hover (0,3,0) lose to the variant's plain rule (0,1,0).
        CssEmission emission = Emit("""
            style s {
                width: 1px
                :hover { width: 2px }
                @web { :hover { width: 3px } }
                @medium { width: 4px }
                variant on { width: 9px }
            }
            """);
        LayeredCss model = LayeredCss.Parse(emission.Css);
        Dictionary<string, string> web = new Dictionary<string, string> { ["data-platform"] = "web" };

        Assert.Equal("3px", model.Cascade(emission.ClassesFor("s"), 800, NativeStates.Hover, web)["width"]);
        Assert.Equal("9px", model.Cascade(emission.ClassesFor("s", Values("on", "true")), 800, NativeStates.Hover,
            web)["width"]);
        Assert.Equal("9px", model.Cascade(emission.ClassesFor("s", Values("on", "true")), 800, NativeStates.None,
            NO_ROOT)["width"]);
    }

    [Fact]
    public void ACombinationWinsOverAVariantEvenOverTheVariantsMoreSpecificRules()
    {
        CssEmission emission = Emit("""
            style s {
                width: 1px
                variant on { width: 2px; :hover { width: 3px } }
                variant kind: a | b { b { width: 4px; :hover { width: 5px } } }
                when on and kind.b { width: 9px }
            }
            """);

        Assert.Equal("5px", Computed(emission, "s", NativeStates.Hover, "kind", "b")["width"]);
        Assert.Equal("3px", Computed(emission, "s", NativeStates.Hover, "on", "true")["width"]);
        Assert.Equal("9px", Computed(emission, "s", NativeStates.Hover, "on", "true", "kind", "b")["width"]);
        Assert.Equal("9px", Computed(emission, "s", NativeStates.None, "on", "true", "kind", "b")["width"]);
    }

    [Fact]
    public void OfTwoVariantsTheOneDeclaredLaterWinsAndOfTwoCombinationsToo()
    {
        // In both styles the later variant must win, although they declare the same two atoms in opposite order:
        // a single variants layer with shared atoms could not give both.
        CssEmission emission = Emit("""
            style first {
                variant a { width: 1px; :hover { width: 3px } }
                variant b { width: 2px }
                when a { height: 1px }
                when b { height: 2px }
            }
            style second {
                variant b { width: 2px }
                variant a { width: 1px }
                when b { height: 2px }
                when a { height: 1px }
            }
            """);

        Dictionary<string, string> first = Computed(emission, "first", NativeStates.Hover, "a", "true", "b", "true");
        Assert.Equal(("2px", "2px"), (first["width"], first["height"]));
        Dictionary<string, string> second = Computed(emission, "second", NativeStates.Hover, "a", "true", "b", "true");
        Assert.Equal(("1px", "1px"), (second["width"], second["height"]));
    }

    [Fact]
    public void AnInheritedVariantComesBeforeTheChildsAndTheChildsBaseStillLosesToIt()
    {
        CssEmission emission = Emit("""
            style parent { width: 1px; variant on { width: 2px; height: 2px } }
            style child extends parent { width: 3px; variant loud { height: 4px } }
            """);

        Assert.Equal("3px", Computed(emission, "child", NativeStates.None)["width"]);
        Dictionary<string, string> both = Computed(emission, "child", NativeStates.None, "on", "true", "loud", "true");
        Assert.Equal(("2px", "4px"), (both["width"], both["height"]));
    }

    [Fact]
    public void ThePrecedenceHoldsInEveryOrderOfSheetsAndNextToAnUnlayeredSheet()
    {
        // `plain` has no variant: its sheet is layered all the same, its atoms in lf-base like `layered`'s base, so
        // the two bases share their classes (the same rule twice, in the same layer).
        CssEmission plain = Emit("style plain { width: 1px; :hover { width: 1px } }");
        CssEmission layered = Emit("style s { width: 1px; :hover { width: 1px } variant on { width: 2px } }");
        // A third sheet whose only variant rules are in its second sub-layer: it names v0 all the same.
        CssEmission sparse = Emit("""
            style t { variant quiet { } variant on { width: 2px } when on { width: 3px } }
            style s { width: 1px; variant on { width: 2px } }
            """);

        Same(plain.ClassesFor("plain"), layered.ClassesFor("s"));
        Assert.StartsWith("@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-variants.v1,lf-combos.c0;", sparse.Css);
        // The same style in two layered sheets has the same classes: the sheets can be loaded together.
        Same(layered.ClassesFor("s", Values("on", "true")).Skip(2),
            sparse.ClassesFor("s", Values("on", "true")).Skip(1));
        string[] sheets = { plain.Css, layered.Css, sparse.Css };
        int[][] orders =
        {
            new[] { 0, 1, 2 }, new[] { 0, 2, 1 }, new[] { 1, 0, 2 }, new[] { 1, 2, 0 }, new[] { 2, 0, 1 },
            new[] { 2, 1, 0 },
        };
        foreach (int[] order in orders)
        {
            LayeredCss page = LayeredCss.Parse(string.Join("\n", order.Select(index => sheets[index])));
            foreach (NativeStates states in new[] { NativeStates.None, NativeStates.Hover })
            {
                Assert.Equal("2px", page.Cascade(layered.ClassesFor("s", Values("on", "true")), 1000, states,
                    NO_ROOT)["width"]);
                Assert.Equal("1px", page.Cascade(layered.ClassesFor("s"), 1000, states, NO_ROOT)["width"]);
                Assert.Equal("3px", page.Cascade(sparse.ClassesFor("t", Values("on", "true")), 1000, states,
                    NO_ROOT)["width"]);
                Assert.Equal("1px", page.Cascade(plain.ClassesFor("plain"), 1000, states, NO_ROOT)["width"]);
            }
        }
    }

    [Fact]
    public void TheModelRanksLayersAsCssDoes()
    {
        // The checks above rest on the model: unlayered over layered, later layer over earlier, a layer's own rules
        // over its sub-layers', specificity only inside a layer, a statement fixing the order before any rule.
        LayeredCss model = LayeredCss.Parse(
            "@layer low,high.one,high.two;"
            + "@layer high.two{.a{width:5px;}.b{height:5px;}}"
            + "@layer high.one{.a:hover{width:4px;}.b{height:4px;}}"
            + "@layer low{.a:hover{width:3px;}.c{opacity:3;}}"
            + "@layer high{.c{opacity:4;}}"
            + ".d{color:red;}@layer high.two{.d:hover{color:blue;}}");

        Dictionary<string, string> computed = model.Cascade(new[] { "a", "b", "c", "d" }, 1000, NativeStates.Hover,
            NO_ROOT);
        Assert.Equal("5px", computed["width"]);
        Assert.Equal("5px", computed["height"]);
        Assert.Equal("4", computed["opacity"]);
        Assert.Equal("red", computed["color"]);
        Assert.Equal(new[] { "low", "high", "high.one", "high.two" }, model.Layers);
        Assert.Equal(3, LayeredCss.Specificity(":where(:root):not([data-platform=web]) .c:hover"));
        Assert.Equal(2, LayeredCss.Specificity("[data-form-factor=mobile] .c"));
        Assert.Equal(2, LayeredCss.Specificity(".c:focus-visible"));
        Assert.Equal(1, LayeredCss.Specificity(".c"));
    }

    [Fact]
    public void RandomSheetsWithVariantsCascadeAsTheNativeResolverOrdersThem()
    {
        // Seeded, so deterministic. The emitted CSS, run through the cascade model, and the native resolver's
        // ordered declarations are two independent readings of the same precedence rule; they must agree for every
        // assignment of variants, state set, width and platform the draw picks.
        Random random = new Random(20261203);
        (string Names, Dictionary<string, string> Root)[] platforms =
        {
            // A root no host marked is not the web: native, in CSS; natively the host says so.
            ("native", new Dictionary<string, string>()),
            ("web desktop", new Dictionary<string, string>
            {
                ["data-platform"] = "web", ["data-form-factor"] = "desktop",
            }),
            ("android mobile native", new Dictionary<string, string>
            {
                ["data-platform"] = "android", ["data-form-factor"] = "mobile",
            }),
            ("web dark", new Dictionary<string, string>
            {
                ["data-platform"] = "web", ["data-theme"] = "dark",
            }),
            ("macos dark desktop native", new Dictionary<string, string>
            {
                ["data-platform"] = "macos", ["data-form-factor"] = "desktop", ["prefers-color-scheme"] = "dark",
            }),
            ("linux light native", new Dictionary<string, string>
            {
                ["data-platform"] = "linux", ["data-theme"] = "light", ["prefers-color-scheme"] = "dark",
            }),
            ("windows windows11 tablet native", new Dictionary<string, string>
            {
                ["data-platform"] = "windows", ["data-form-factor"] = "tablet",
                ["data-platform-version"] = "windows11",
            }),
        };
        double[] widths = { 0, 767, 768, 1199, 1200, 1920 };
        int compared = 0;
        for (int sheetIndex = 0; sheetIndex < 40; sheetIndex++)
        {
            string moss = RandomSheet(random);
            MossCompilation compilation = MossCompiler.Compile(moss, "random.moss");
            Assert.True(compilation.IsSuccess, moss + "\n" + string.Join("\n", compilation.Diagnostics));
            CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
            Assert.True(emission.IsSuccess, moss);
            LayeredCss model = LayeredCss.Parse(emission.Css);
            foreach (ResolvedStyle style in compilation.Styles.Styles)
            {
                for (int draw = 0; draw < 12; draw++)
                {
                    Dictionary<string, string> values = new Dictionary<string, string>(StringComparer.Ordinal);
                    foreach (ResolvedVariant variant in style.Variants)
                    {
                        string[] choices = variant.Values.ToArray();
                        if (random.Next(4) != 0)
                        {
                            values[variant.Name] = choices[random.Next(choices.Length)];
                        }
                    }

                    NativeStates states = (NativeStates)random.Next(16);
                    double width = widths[random.Next(widths.Length)];
                    (string names, Dictionary<string, string> root) = platforms[random.Next(platforms.Length)];

                    Dictionary<string, string> expected = new Dictionary<string, string>(StringComparer.Ordinal);
                    foreach (ResolvedDeclaration declaration in NativeStyleResolver.ActiveDeclarations(
                                 compilation.Styles, style, width, states, names, values))
                    {
                        expected[declaration.Property.MossName] = declaration.Value.ToCss();
                    }

                    Dictionary<string, string> actual = model.Cascade(emission.ClassesFor(style.Name, values), width,
                        states, root);

                    Assert.True(expected.OrderBy(pair => pair.Key).SequenceEqual(actual.OrderBy(pair => pair.Key)),
                        $"{moss}\nstyle {style.Name}, {string.Join(", ", values)}, {states}, {width}, `{names}`\n"
                        + $"native: {string.Join("; ", expected.OrderBy(pair => pair.Key))}\n"
                        + $"css:    {string.Join("; ", actual.OrderBy(pair => pair.Key))}");
                    compared += expected.Count;
                }
            }
        }

        // The draw really exercised the cascade.
        Assert.True(compared > 2000, compared.ToString(System.Globalization.CultureInfo.InvariantCulture));
    }

    /// <summary>
    /// A random sheet: a few styles that share values (so that atoms are shared between styles and parts), each with
    /// conditions, variants and combinations; one style extends another.
    /// </summary>
    private static string RandomSheet(Random random)
    {
        string[] properties = { "width", "height", "opacity", "cursor", "color" };
        string[][] samples =
        {
            new[] { "1px", "2px", "3px" }, new[] { "1px", "2px", "3px" }, new[] { "0.1", "0.5", "1" },
            new[] { "pointer", "text", "help" }, new[] { "#111111", "#222222", "#333333" },
        };
        string[] states = { "hover", "focus", "active", "disabled" };
        string[] conditions = { "compact", "medium", "wide", "macos", "windows", "android", "windows11", "mobile",
            "tablet", "desktop", "web", "native", "light", "dark" };

        string Declarations(int minimum)
        {
            StringBuilder text = new StringBuilder();
            int[] picked = Enumerable.Range(0, properties.Length).OrderBy(_ => random.Next())
                .Take(random.Next(minimum, 4)).ToArray();
            foreach (int index in picked)
            {
                text.Append(properties[index]).Append(": ").Append(samples[index][random.Next(3)]).Append("; ");
            }

            return text.ToString();
        }

        string Body()
        {
            StringBuilder text = new StringBuilder(Declarations(0));
            foreach (string state in states.OrderBy(_ => random.Next()).Take(random.Next(3)))
            {
                text.Append(':').Append(state).Append(" { ").Append(Declarations(1)).Append("} ");
            }

            foreach (string condition in conditions.OrderBy(_ => random.Next()).Take(random.Next(4)))
            {
                text.Append('@').Append(condition).Append(" { ").Append(Declarations(0));
                if (random.Next(2) == 0)
                {
                    text.Append(':').Append(states[random.Next(states.Length)]).Append(" { ")
                        .Append(Declarations(1)).Append("} ");
                }

                text.Append("} ");
            }

            return text.ToString();
        }

        StringBuilder moss = new StringBuilder();
        for (int styleIndex = 0; styleIndex < 4; styleIndex++)
        {
            moss.Append("style s").Append(styleIndex);
            List<(string Name, string[] Options)> variants = new List<(string, string[])>();
            if (styleIndex == 3)
            {
                // The last style extends the first and inherits its variants (v0_…): terms may name them.
                moss.Append(" extends s0");
            }

            moss.Append(" {\n  ").Append(Body()).Append('\n');
            int variantCount = random.Next(4);
            for (int variantIndex = 0; variantIndex < variantCount; variantIndex++)
            {
                string name = $"v{styleIndex}_{variantIndex}";
                if (random.Next(2) == 0)
                {
                    variants.Add((name, Array.Empty<string>()));
                    moss.Append("  variant ").Append(name).Append(" { ").Append(Body()).Append("}\n");
                    continue;
                }

                string[] options = Enumerable.Range(0, random.Next(2, 4)).Select(index => "o" + index).ToArray();
                int marked = random.Next(options.Length + 1);
                variants.Add((name, options));
                moss.Append("  variant ").Append(name).Append(": ").Append(string.Join(" | ",
                    options.Select((option, index) => index == marked ? "default " + option : option)))
                    .Append(" {\n");
                foreach (string option in options.Where(_ => random.Next(4) != 0))
                {
                    moss.Append("    ").Append(option).Append(" { ").Append(Body()).Append("}\n");
                }

                moss.Append("  }\n");
            }

            HashSet<string> seen = new HashSet<string>(StringComparer.Ordinal);
            for (int whenIndex = 0; whenIndex < random.Next(3) && variants.Count > 0; whenIndex++)
            {
                string[] terms = variants.OrderBy(_ => random.Next()).Take(random.Next(1, variants.Count + 1))
                    .Select(variant => variant.Options.Length == 0
                        ? variant.Name
                        : variant.Name + "." + variant.Options[random.Next(variant.Options.Length)])
                    .ToArray();
                if (seen.Add(string.Join("&", terms.Order(StringComparer.Ordinal))))
                {
                    moss.Append("  when ").Append(string.Join(" and ", terms)).Append(" { ").Append(Body())
                        .Append("}\n");
                }
            }

            moss.Append("}\n");
        }

        return moss.ToString();
    }

    // ------------------------------------------------------------ native

    [Fact]
    public void TheNativeResolverOrdersBaseThenVariantsThenCombinations()
    {
        MossCompilation compilation = Compile("""
            style s {
                width: 1px
                :hover { width: 2px }
                variant on { width: 3px }
                variant kind: a | b { a { height: 1px } b { width: 4px } }
                when on and kind.b { width: 5px }
            }
            """);
        ResolvedStyle style = compilation.Styles.FindStyle("s")!;

        string Widths(NativeStates states, params string[] pairs) => string.Join(" ",
            NativeStyleResolver.ActiveDeclarations(compilation.Styles, style, 1000, states, "", Values(pairs))
                .Where(declaration => declaration.Property.Name == "width")
                .Select(declaration => declaration.Value.ToCss()));

        Assert.Equal("1px", Widths(NativeStates.None));
        Assert.Equal("1px 2px 3px", Widths(NativeStates.Hover, "on", "true"));
        Assert.Equal("1px 3px 4px 5px", Widths(NativeStates.None, "on", "true", "kind", "b"));
        Assert.Equal("1px 4px", Widths(NativeStates.None, "kind", "b"));
        // Without values the defaults apply: the five-argument overload and a tree's nodes.
        Assert.Equal(new[] { "width", "height" }, NativeStyleResolver.ActiveDeclarations(compilation.Styles, style,
            1000, NativeStates.None).Select(declaration => declaration.Property.Name));
        Assert.Throws<ArgumentException>(() => NativeStyleResolver.ActiveDeclarations(compilation.Styles, style,
            1000, NativeStates.None, "", Values("kind", "c")));
        ResolvedStyle plain = Compile("style p { width: 1px }").Styles.FindStyle("p")!;
        Assert.Throws<ArgumentException>(() => NativeStyleResolver.ActiveDeclarations(compilation.Styles, plain,
            1000, NativeStates.None, "", Values("on", "true")));
    }

    [Fact]
    public void ANativeTreeChecksTheDeclarationsOfVariantsToo()
    {
        // A web-only property inside a variant has no native meaning: LF1201, as in a base.
        MossCompilation compilation = MossCompiler.Compile(
            "style s { width: 1px; variant on { position: absolute } }", "native.moss");
        Assert.True(compilation.IsSuccess);

        NativeStyleTree tree = NativeStyleResolver.ResolveTree(compilation, new Node(NodeKind.Box).WithStyles("s"),
            new NativeViewport(800, 600));

        Assert.False(tree.IsSuccess);
        Assert.Contains(tree.Diagnostics, diagnostic => diagnostic.Code == "LF1201");
    }

    // ------------------------------------------------------------ pages

    [Fact]
    public void AStaticPageWithVariantsPutsItsBaseRulesInThePagesLayer()
    {
        MossCompilation compilation = Compile("style s { display: none; variant on { display: flex } }");

        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box).WithStyles("s"), compilation,
            new HtmlPageOptions("Layered"));

        Assert.True(page.IsSuccess, string.Join("\n", page.Diagnostics));
        Assert.StartsWith("@layer lf-page{:where(html){", page.Css);
        LayeredCss model = LayeredCss.Parse(page.Css!);
        // lf-page is the lowest layer, and nothing but the tokens' :root may be outside a layer: an unlayered
        // `:where(div){display:flex}` would win over the layered `display: none`.
        Assert.Equal("lf-page", model.Layers[0]);
        Assert.True(LayeredCss.CompareLayers(model.LayerRank("lf-page"), model.LayerRank("lf-base")) < 0);
        Assert.All(model.Rules, rule => Assert.NotNull(rule.Layer));
        Assert.Contains(model.Rules, rule => rule.Layer == "lf-page" && rule.Property == "display");
        // The node has the default assignment's classes.
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.Contains("class=\"" + string.Join(' ', emission.ClassesFor("s")) + "\"", page.Html);
    }

    [Fact]
    public void AStaticPageWithoutVariantsHasItsBaseInTheLowestLayerToo()
    {
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box).WithStyles("s"),
            Compile("style s { display: none }"), new HtmlPageOptions("Plain"));

        Assert.True(page.IsSuccess);
        Assert.StartsWith("@layer lf-page{:where(html){", page.Css);
        LayeredCss model = LayeredCss.Parse(page.Css!);
        Assert.All(model.Rules, rule => Assert.NotNull(rule.Layer));
        CssEmission emission = AtomicCssEmitter.Emit(Compile("style s { display: none }").Styles);
        Assert.Equal("none", model.Cascade(emission.ClassesFor("s"), 1000, NativeStates.None, NO_ROOT)["display"]);
    }
}
