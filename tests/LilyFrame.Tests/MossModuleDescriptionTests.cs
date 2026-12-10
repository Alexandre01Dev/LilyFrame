using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Native;
using LilyFrame.Style.Page;

namespace LilyFrame.Tests;

/// <summary>
/// The description of a <c>.moss</c> file a module provider consumes (<see cref="MossModuleDescriber"/>): styles
/// in declaration order, the class tokens of each part, and the helper that builds a <c>class</c> attribute.
/// </summary>
public sealed class MossModuleDescriptionTests
{
    private const string SOURCE = """
        tokens {
            space.sm: 4px
            color.sel: #dde
        }
        style zebra { width: space.sm }
        style item {
            padding: 8px 12px
            :hover { background: #eee }
            variant selected {
                background: color.sel
                :hover { background: #ccd }
            }
            variant size: small | default medium | large {
                small { padding: 4px 8px }
                large { padding: 12px 16px }
            }
            variant tone: calm | loud { loud { color: #f00 } }
            when selected and size.small { font-weight: 600 }
            when tone.loud and size.large and selected { font-weight: 700 }
        }
        style badge extends item {
            variant round { radius: 8px }
            when round and selected { opacity: 0.5 }
        }
        """;

    private static readonly IReadOnlyDictionary<string, string> NO_ROOT = new Dictionary<string, string>();

    /// <summary>Compares two sequences of class tokens item by item (an ImmutableArray compares by identity).</summary>
    private static void Same(IEnumerable<string> expected, IEnumerable<string> actual) =>
        Assert.Equal(expected.ToArray(), actual.ToArray());

    private static Dictionary<string, string> Values(params string[] pairs)
    {
        Dictionary<string, string> values = new Dictionary<string, string>(StringComparer.Ordinal);
        for (int index = 0; index < pairs.Length; index += 2)
        {
            values.Add(pairs[index], pairs[index + 1]);
        }

        return values;
    }

    [Fact]
    public void PageScoped_ResetsOnlyInsideTheRoot_AndLeavesHtmlAndBodyToThePage()
    {
        const string sheet = "page scoped\nstyle pill { padding: 2px }\n";
        MossModuleDescription scoped = MossModuleDescriber.Describe(sheet, "embed.moss");
        MossModuleDescription global = MossModuleDescriber.Describe("style pill { padding: 2px }\n", "page.moss");
        Assert.True(scoped.IsSuccess, string.Join("\n", scoped.Diagnostics));
        Assert.True(scoped.IsPageResetScoped);
        Assert.False(global.IsPageResetScoped);
        Assert.Equal(scoped.ScopedFullCss, scoped.FullCss);
        Assert.Equal(global.GlobalFullCss, global.FullCss);
        Assert.Equal(global.ScopedFullCss, scoped.FullCss);

        Assert.DoesNotContain(":where(html)", scoped.FullCss);
        Assert.DoesNotContain(":where(body)", scoped.FullCss);
        Assert.Contains(":where([data-lf-root]){font-family:", scoped.FullCss);
        // Every element rule names the root: no bare div of the page is reset.
        string page = scoped.PageCss;
        foreach (string rule in page[(page.IndexOf('{') + 1)..].Split('}', StringSplitOptions.RemoveEmptyEntries))
        {
            string selector = rule[..Math.Max(0, rule.IndexOf('{'))];
            if (selector.Length > 0)
                Assert.Contains(PageBaseStylesheet.RootSelector, selector);
        }
        Assert.Contains(":where(html)", global.FullCss);
        Assert.Contains(":where(body){margin:0;display:block}", global.FullCss);
    }

    [Fact]
    public void PageScoped_SurvivesTheFormatter_AndAnUnknownModeIsAnError()
    {
        MossCompilation compilation = MossCompiler.Compile("page scoped;\nstyle pill { padding: 2px }\n", "embed.moss");
        Assert.True(compilation.IsSuccess);
        string formatted = MossFormatter.Format(compilation.Syntax);
        Assert.StartsWith("page scoped", formatted);
        Assert.True(MossModuleDescriber.Describe(formatted, "embed.moss").IsPageResetScoped);

        MossModuleDescription wrong = MossModuleDescriber.Describe("page local\nstyle pill { padding: 2px }\n", "x.moss");
        Assert.False(wrong.IsSuccess);
        Assert.Contains(wrong.Diagnostics, diagnostic => diagnostic.Message.Contains("page reset", StringComparison.Ordinal));
    }

    [Fact]
    public void AModuleIsDescribedInDeclarationOrderWithEveryPart()
    {
        MossModuleDescription module = MossModuleDescriber.Describe(SOURCE, "ui/item.moss");

        Assert.True(module.IsSuccess, string.Join("\n", module.Diagnostics));
        Assert.Empty(module.Diagnostics);
        Assert.True(module.IsLayered);
        Assert.StartsWith("@layer lf-page,lf-elements,lf-base,", module.Css);
        // Declaration order, not alphabetical.
        Assert.Equal(new[] { "zebra", "item", "badge" }, module.Styles.Select(style => style.Name));

        MossStyleDescription zebra = module.FindStyle("zebra")!;
        Assert.Single(zebra.BaseClasses);
        Assert.Empty(zebra.Variants);
        Assert.Empty(zebra.Combinations);

        MossStyleDescription item = module.FindStyle("item")!;
        Assert.Equal(2, item.BaseClasses.Length);
        Assert.Equal(new[] { "selected", "size", "tone" }, item.Variants.Select(variant => variant.Name));
        MossVariantDescription selected = item.FindVariant("selected")!;
        Assert.Equal(MossVariantKind.Toggle, selected.Kind);
        Assert.Empty(selected.Options);
        Assert.Null(selected.DefaultOption);
        Assert.Equal(2, selected.Classes.Length);
        MossVariantDescription size = item.FindVariant("size")!;
        Assert.Equal(MossVariantKind.Choice, size.Kind);
        Assert.Equal(new[] { "small", "medium", "large" }, size.Options.Select(option => option.Name));
        Assert.Equal("medium", size.DefaultOption);
        Assert.Empty(size.Classes);
        Assert.Equal(new[] { 1, 0, 1 }, size.Options.Select(option => option.Classes.Length));
        MossVariantDescription tone = item.FindVariant("tone")!;
        Assert.Equal("calm", tone.DefaultOption);
        Assert.Equal(new[] { 0, 1 }, tone.Options.Select(option => option.Classes.Length));
        Assert.Null(item.FindVariant("round"));
        Assert.Equal(2, item.Combinations.Length);
        Assert.Equal(new[] { new MossVariantTerm("selected", null), new MossVariantTerm("size", "small") },
            item.Combinations[0].Terms);
        // The terms are kept as written.
        Assert.Equal(new[]
        {
            new MossVariantTerm("tone", "loud"), new MossVariantTerm("size", "large"),
            new MossVariantTerm("selected", null),
        }, item.Combinations[1].Terms);
        Assert.Single(item.Combinations[0].Classes);

        // An extended style: the parent's variants and combinations first, then its own.
        MossStyleDescription badge = module.FindStyle("badge")!;
        Assert.Equal(new[] { "selected", "size", "tone", "round" }, badge.Variants.Select(variant => variant.Name));
        Assert.Equal(3, badge.Combinations.Length);
        Same(item.BaseClasses, badge.BaseClasses);
        Same(item.FindVariant("selected")!.Classes, badge.FindVariant("selected")!.Classes);
        Assert.Null(module.FindStyle("missing"));
    }

    [Fact]
    public void TokensAreDescribedWithTheirResolvedCssText()
    {
        MossModuleDescription module = MossModuleDescriber.Describe(SOURCE);

        Assert.Equal(new[] { "color.sel", "space.sm" }, module.Tokens.Select(token => token.Name));
        MossTokenDescription colour = module.FindToken("color.sel")!;
        Assert.Equal("#ddddee", colour.CssText);
        Assert.Equal("--lf-color-sel", colour.CustomPropertyName);
        Assert.Equal("4px", module.FindToken("space.sm")!.CssText);
        Assert.Contains("--lf-space-sm:4px", module.Css);
        Assert.Null(module.FindToken("space.xl"));
        // The same description without the tokens' custom properties: the policy is the caller's.
        MossModuleDescription bare = MossModuleDescriber.Describe(SOURCE, "item.moss", CssTokenExports.None);
        Assert.True(bare.IsSuccess);
        Assert.DoesNotContain("--lf-", bare.Css);
        Assert.Equal(2, bare.Tokens.Length);
    }

    [Fact]
    public void ClassesForConcatenatesBaseActiveVariantsAndMatchingCombinations()
    {
        MossModuleDescription module = MossModuleDescriber.Describe(SOURCE);
        MossStyleDescription item = module.FindStyle("item")!;
        ImmutableArray<string> selected = item.Variants[0].Classes;
        ImmutableArray<string> small = item.Variants[1].Options[0].Classes;
        ImmutableArray<string> large = item.Variants[1].Options[2].Classes;
        ImmutableArray<string> loud = item.Variants[2].Options[1].Classes;

        // Nothing given: the toggle is off, the choices have their defaults (medium and calm add nothing).
        Same(item.BaseClasses, module.ClassesFor("item", null));
        Same(item.BaseClasses, module.ClassesFor("item", Values()));
        Same(item.BaseClasses,
            module.ClassesFor("item", Values("selected", "false", "size", "medium", "tone", "calm")));
        Same(item.BaseClasses.Concat(selected), module.ClassesFor("item", Values("selected", "true")));
        Same(item.BaseClasses.Concat(small), module.ClassesFor("item", Values("size", "small")));
        // Variants in declaration order whatever the order of the assignment, then the combination.
        Same(item.BaseClasses.Concat(selected).Concat(small).Concat(item.Combinations[0].Classes),
            module.ClassesFor("item", Values("size", "small", "selected", "true")));
        Same(item.BaseClasses.Concat(selected).Concat(large).Concat(loud)
                .Concat(item.Combinations[1].Classes),
            module.ClassesFor("item", Values("tone", "loud", "size", "large", "selected", "true")));
        // Two of the three terms: the combination does not apply.
        Same(item.BaseClasses.Concat(large).Concat(loud),
            module.ClassesFor("item", Values("tone", "loud", "size", "large")));
        Assert.Equal(string.Join(' ', item.BaseClasses.Concat(selected)),
            module.ClassAttributeFor("item", Values("selected", MossModuleDescription.ON)));
        Assert.Equal(string.Join(' ', item.BaseClasses),
            module.ClassAttributeFor("item", Values("selected", MossModuleDescription.OFF)));
        Same(item.BaseClasses, item.ClassesFor(null));
    }

    [Fact]
    public void ClassesForRefusesWhatTheStyleDoesNotHave()
    {
        MossModuleDescription module = MossModuleDescriber.Describe(SOURCE);

        Assert.Contains("no style `missing`",
            Assert.Throws<ArgumentException>(() => module.ClassesFor("missing", null)).Message);
        Assert.Contains("no variant `round`",
            Assert.Throws<ArgumentException>(() => module.ClassesFor("item", Values("round", "true"))).Message);
        Assert.Contains("no value `huge`",
            Assert.Throws<ArgumentException>(() => module.ClassesFor("item", Values("size", "huge"))).Message);
        Assert.Throws<ArgumentException>(() => module.ClassesFor("item", Values("selected", "yes")));
        Assert.Throws<ArgumentException>(() => module.ClassesFor("item", Values("size", "true")));
        Assert.Throws<ArgumentException>(() => module.ClassAttributeFor("zebra", Values("selected", "true")));
        Assert.Throws<ArgumentNullException>(() => module.ClassesFor(null!, null));
    }

    [Fact]
    public void EveryAssignmentsClassesComputeInTheEmittedCssWhatTheNativeResolverOrders()
    {
        // The helper against the CSS it comes with: for every assignment of every style, the tokens it returns exist
        // in the sheet, and the cascade over them gives the values the precedence rule states (the native
        // resolver's order: base, variants in declaration order, combinations).
        MossModuleDescription module = MossModuleDescriber.Describe(SOURCE);
        MossCompilation compilation = MossCompiler.Compile(SOURCE);
        LayeredCss css = LayeredCss.Parse(module.Css);
        HashSet<string> emitted = css.Rules.Where(rule => rule.Selector.StartsWith('.'))
            .Select(rule => rule.Selector.Split(':')[0][1..]).ToHashSet(StringComparer.Ordinal);
        int assignments = 0;
        foreach (MossStyleDescription style in module.Styles)
        {
            foreach (Dictionary<string, string> values in Assignments(style, 0))
            {
                ImmutableArray<string> classes = module.ClassesFor(style.Name, values);
                Assert.All(classes, token => Assert.Contains(token, emitted));
                Assert.Equal(classes.Length, classes.Distinct().Count());
                foreach (NativeStates states in new[] { NativeStates.None, NativeStates.Hover })
                {
                    Dictionary<string, string> expected = new Dictionary<string, string>(StringComparer.Ordinal);
                    foreach (ResolvedDeclaration declaration in NativeStyleResolver.ActiveDeclarations(compilation.Styles,
                                 compilation.Styles.FindStyle(style.Name)!, 1000, states, "", values))
                    {
                        expected[declaration.Property.Name == "radius" ? "border-radius" : declaration.Property.MossName]
                            = declaration.Value.ToCss();
                    }

                    Dictionary<string, string> actual = css.Cascade(classes, 1000, states, NO_ROOT);
                    Assert.Equal(expected.OrderBy(pair => pair.Key), actual.OrderBy(pair => pair.Key));
                }

                assignments++;
            }
        }

        // zebra: 1; item: 2 × 3 × 2; badge: 2 × 3 × 2 × 2.
        Assert.Equal(1 + 12 + 24, assignments);
    }

    private static IEnumerable<Dictionary<string, string>> Assignments(MossStyleDescription style, int index)
    {
        if (index == style.Variants.Length)
        {
            yield return new Dictionary<string, string>(StringComparer.Ordinal);
            yield break;
        }

        MossVariantDescription variant = style.Variants[index];
        IEnumerable<string> options = variant.Kind == MossVariantKind.Toggle
            ? new[] { "false", "true" }
            : variant.Options.Select(option => option.Name);
        foreach (string option in options)
        {
            foreach (Dictionary<string, string> rest in Assignments(style, index + 1))
            {
                rest[variant.Name] = option;
                yield return rest;
            }
        }
    }

    [Fact]
    public void AMistakeIsADiagnosticWithItsOffsetAndNothingIsDescribed()
    {
        const string source = "style item {\n    variant size: small | large { smal { width: 1px } }\n}\n";

        MossModuleDescription module = MossModuleDescriber.Describe(source, "ui/item.moss");

        Assert.False(module.IsSuccess);
        Assert.Equal("", module.Css);
        Assert.False(module.IsLayered);
        Assert.Empty(module.Styles);
        Assert.Empty(module.Tokens);
        MossModuleDiagnostic diagnostic = Assert.Single(module.Diagnostics);
        Assert.Equal("LF1129", diagnostic.Code);
        Assert.Equal(LfSeverity.Error, diagnostic.Severity);
        Assert.True(diagnostic.IsError);
        Assert.Equal(source.IndexOf("smal {", StringComparison.Ordinal), diagnostic.Start);
        Assert.Equal(4, diagnostic.Length);
        Assert.Equal("smal", source.Substring(diagnostic.Start, diagnostic.Length));
        Assert.Equal((2, 35), (diagnostic.Line, diagnostic.Column));
        Assert.Contains("no option `smal`", diagnostic.Message);
        Assert.Contains("small", diagnostic.Help);
    }

    [Fact]
    public void InformationDoesNotFailAModuleAndEmissionErrorsDo()
    {
        // LF1118 (a web-only property) and LF1134 are information: the module is described, with them.
        MossModuleDescription informed = MossModuleDescriber.Describe(
            "style s { position: absolute; @windows11 { width: 1px } }");
        Assert.True(informed.IsSuccess);
        Assert.Equal(new[] { "LF1118", "LF1134" }, informed.Diagnostics.Select(d => d.Code).Order());
        Assert.All(informed.Diagnostics, diagnostic => Assert.False(diagnostic.IsError));
        Assert.Single(informed.Styles);
        Assert.True(informed.IsLayered);

        // The sheet compiles, its emission fails (a token that names a keyframe, LF1125): described as a failure.
        MossModuleDescription failed = MossModuleDescriber.Describe(
            "tokens { motion: fade 1s }\n@keyframes fade { from { opacity: 0 } }\nstyle s { width: 1px }");
        Assert.False(failed.IsSuccess);
        Assert.Contains(failed.Diagnostics, diagnostic => diagnostic.Code == "LF1125" && diagnostic.IsError);
        Assert.Equal("", failed.Css);
        Assert.Empty(failed.Styles);
    }

    [Fact]
    public void ThePageCssOfALayeredSheetIsBelowEveryMossLayerAndFullCssIsOneFile()
    {
        MossModuleDescription module = MossModuleDescriber.Describe(
            "style s { display: none; variant on { display: block } }");
        string baseCss = PageBaseStylesheet.Css(new PageDefaults());

        Assert.Equal("@layer lf-page{" + baseCss + "}", module.PageCss);
        // One file: the statement that orders the layers first, then the page's layer, then the sheet's rules.
        string statement = module.Css[..(module.Css.IndexOf(';') + 1)];
        Assert.Equal("@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-combos;", statement);
        Assert.Equal(statement + module.PageCss + "\n" + module.Css[statement.Length..], module.FullCss);
        // The file, and the two parts loaded as two files in either order, rank the layers alike: an atom's
        // `display` (lf-base) is above the page's `display` for the element (lf-page), whatever the selectors weigh.
        foreach (string css in new[]
                 {
                     module.FullCss, module.PageCss + "\n" + module.Css, module.Css + "\n" + module.PageCss,
                 })
        {
            LayeredCss model = LayeredCss.Parse(css);
            Assert.Equal(new[] { "lf-page", "lf-elements", "lf-base", "lf-variants", "lf-variants.v0", "lf-combos" }, model.Layers);
            Assert.All(model.Rules, rule => Assert.NotNull(rule.Layer));
            LayeredCss.Rule page = model.Rules.First(rule => rule.Layer == "lf-page" && rule.Property == "display");
            LayeredCss.Rule atom = model.Rules.First(rule => rule.Layer == "lf-base" && rule.Property == "display");
            LayeredCss.Rule variant = model.Rules.First(rule => rule.Layer == "lf-variants.v0");
            Assert.True(LayeredCss.CompareLayers(model.LayerRank(page.Layer), model.LayerRank(atom.Layer)) < 0);
            Assert.True(LayeredCss.CompareLayers(model.LayerRank(atom.Layer), model.LayerRank(variant.Layer)) < 0);
            Assert.Equal("block", model.Cascade(module.ClassesFor("s", Values("on", "true")), 1000,
                NativeStates.None, NO_ROOT)["display"]);
        }
    }

    [Fact]
    public void ThePageCssOfASheetWithoutVariantsIsTheBaseInTheLowestLayerWithSelectorsThatWeighNothing()
    {
        MossModuleDescription module = MossModuleDescriber.Describe("style s { display: none }");
        string baseCss = PageBaseStylesheet.Css(new PageDefaults());

        // Layered without variants: a sheet outside every layer would win over the application's layered ones.
        Assert.True(module.IsLayered);
        Assert.Equal("@layer lf-page{" + baseCss + "}", module.PageCss);
        // Its layer statement first in the whole file, as a sheet with variants has it.
        string statement = MossLayers.Statement(0, 0);
        Assert.Equal(statement + module.PageCss + "\n" + module.Css[statement.Length..], module.FullCss);
        // Every selector of the base is made of :where() only: specificity zero, below any class.
        string[] selectors = baseCss.Split('}', StringSplitOptions.RemoveEmptyEntries)
            .Select(rule => rule[..rule.IndexOf('{')]).ToArray();
        Assert.NotEmpty(selectors);
        Assert.All(selectors, selector => Assert.Matches(@"^(:where\([^()]*\)>?)+$", selector));
        LayeredCss model = LayeredCss.Parse(module.FullCss);
        Assert.Equal(new[] { "lf-page", "lf-elements", "lf-base", "lf-variants", "lf-combos" }, model.Layers);
        Assert.Equal("none", model.Cascade(module.ClassesFor("s", null), 1000, NativeStates.None, NO_ROOT)["display"]);
        // A failed module has neither.
        MossModuleDescription failed = MossModuleDescriber.Describe("style s { nothing: 1 }");
        Assert.Equal(("", ""), (failed.PageCss, failed.FullCss));
        // An empty one has the page's CSS alone.
        Assert.Equal(baseCss, MossModuleDescriber.Describe("").PageCss);
    }

    [Fact]
    public void AnEmptyModuleIsAValidOne()
    {
        MossModuleDescription module = MossModuleDescriber.Describe("");

        Assert.True(module.IsSuccess);
        Assert.Equal("", module.Css);
        Assert.Empty(module.Styles);
        Assert.Empty(module.Tokens);
        Assert.Throws<ArgumentNullException>(() => MossModuleDescriber.Describe(null!));
    }
}
