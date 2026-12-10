using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Native;

namespace LilyFrame.Tests;

/// <summary>
/// The forms that let a style depend on more than its own states: structural and attribute conditions,
/// pseudo-elements, negative and ancestor terms in <c>when</c>, <c>page</c> rules, themed tokens and reduced
/// motion. Each test asserts the CSS a form is emitted as; what that CSS means in a browser is checked against
/// hand-written CSS by tests/browser/moss-forms.mjs.
/// </summary>
public sealed class MossSelectorFormsTests
{
    private const string FILE = "forms.moss";

    private static MossCompilation Compile(string moss)
    {
        MossCompilation compilation = MossCompiler.Compile(moss, FILE);
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        return compilation;
    }

    private static CssEmission Emit(string moss)
    {
        CssEmission emission = AtomicCssEmitter.Emit(Compile(moss).Styles);
        Assert.True(emission.IsSuccess, string.Join("\n", emission.Diagnostics));
        return emission;
    }

    private static string[] Errors(string moss) => MossCompiler.Compile(moss, FILE).Diagnostics
        .Where(diagnostic => diagnostic.IsError).Select(diagnostic => diagnostic.Code).ToArray();

    private static Dictionary<string, string> Values(params string[] pairs)
    {
        Dictionary<string, string> values = new Dictionary<string, string>(StringComparer.Ordinal);
        for (int index = 0; index < pairs.Length; index += 2)
        {
            values.Add(pairs[index], pairs[index + 1]);
        }

        return values;
    }

    // ------------------------------------------------------------ structural, focus, attributes

    [Fact]
    public void AStructuralConditionIsAPseudoClassOnTheAtom()
    {
        string css = Emit("""
            style s {
                opacity: 1
                :first-child { opacity: 0.1 }
                :not-first { opacity: 0.2 }
                :last-child { :hover { opacity: 0.3 } }
                :only-child { opacity: 0.4 }
            }
            """).Css;

        Assert.Contains(":first-child{opacity:0.1;}", css);
        Assert.Contains(":not(:first-child){opacity:0.2;}", css);
        Assert.Contains(":last-child:hover{opacity:0.3;}", css);
        Assert.Contains(":only-child{opacity:0.4;}", css);
        // Without variants, its atoms all in lf-base.
        Assert.Equal(1, css.Split("@layer lf-base{").Length - 1);
        // The plain rule first, so that a condition of the same weight comes later and wins.
        Assert.True(css.IndexOf("{opacity:1;}", StringComparison.Ordinal)
            < css.IndexOf(":first-child{", StringComparison.Ordinal));
    }

    [Fact]
    public void EveryStructuralNameHasItsPseudoClass()
    {
        foreach ((string name, string pseudo) in MossSelectors.Structural)
        {
            Assert.Contains(pseudo + "{opacity:0.5;}", Emit($"style s {{ :{name} {{ opacity: 0.5 }} }}").Css);
        }

        Assert.Equal(9, MossSelectors.Structural.Count);
    }

    [Fact]
    public void FocusedIsTheRealFocusAndFocusStaysTheVisibleOne()
    {
        string css = Emit("style s { :focused { opacity: 0.1 } :focus { opacity: 0.2 } :hover { opacity: 0.3 } }").Css;

        Assert.Contains(":focus{opacity:0.1;}", css);
        Assert.Contains(":focus-visible{opacity:0.2;}", css);
        // Hover, then any focus, then the keyboard's: the later wins when several hold.
        int hover = css.IndexOf(":hover{", StringComparison.Ordinal);
        int any = css.IndexOf(":focus{", StringComparison.Ordinal);
        int visible = css.IndexOf(":focus-visible{", StringComparison.Ordinal);
        Assert.True(hover < any && any < visible, css);
    }

    [Fact]
    public void AnAttributeConditionIsAnAttributeSelectorOnTheAtom()
    {
        string css = Emit("""
            style s {
                [hidden] { display: none }
                [aria-expanded=true] { opacity: 0.5 }
                [data-value="a b"] { :focused { opacity: 0.6 } }
                [readonly] { [data-n=3] { opacity: 0.7 } }
            }
            """).Css;

        Assert.Contains("[hidden]{display:none;}", css);
        Assert.Contains("[aria-expanded=\"true\"]{opacity:0.5;}", css);
        Assert.Contains("[data-value=\"a b\"]:focus{opacity:0.6;}", css);
        Assert.Contains("[readonly][data-n=\"3\"]{opacity:0.7;}", css);
    }

    [Fact]
    public void AStateWinsOverAPlainRuleAndAConditionOverAState()
    {
        // The order of the rules of one style: plain, states, then structural and attribute conditions, then
        // those with a state. All but the first weigh the same or more than the ones before.
        string css = Emit("style s { [open] { :hover { opacity: 0.4 } opacity: 0.3 } :hover { opacity: 0.2 } opacity: 0.1 }")
            .Css;

        int[] positions =
        {
            css.IndexOf("{opacity:0.1;}", StringComparison.Ordinal),
            css.IndexOf(":hover{opacity:0.2;}", StringComparison.Ordinal),
            css.IndexOf("[open]{opacity:0.3;}", StringComparison.Ordinal),
            css.IndexOf("[open]:hover{opacity:0.4;}", StringComparison.Ordinal),
        };
        Assert.All(positions, position => Assert.True(position >= 0, css));
        Assert.Equal(positions.Order(), positions);
    }

    // ------------------------------------------------------------ pseudo-elements

    [Fact]
    public void APseudoElementBlockStylesThePseudoElementOfTheAtom()
    {
        CssEmission emission = Emit("""
            style s {
                position: relative
                ::after { content: ""; width: 6px; opacity: 0 }
                :hover { ::after { opacity: 1 } }
                ::placeholder { color: #999999 }
                variant on { ::before { content: "x" } }
                [open] { ::after { opacity: 0.5 } }
            }
            """);
        string css = emission.Css;

        Assert.Contains("::after{content:\"\";}", css);
        Assert.Contains("::after{width:6px;}", css);
        Assert.Contains(":hover::after{opacity:1;}", css);
        Assert.Contains("::placeholder{color:#999999;}", css);
        Assert.Contains("@layer lf-variants.v0{.lf-", css);
        Assert.Contains("::before{content:\"x\";}", css);
        Assert.Contains("[open]::after{opacity:0.5;}", css);
        // A pseudo-element's atoms are classes of the element, attached like any other.
        Assert.Equal(7, emission.FindStyle("s")!.Base.Length);
    }

    [Fact]
    public void AScrollbarPartTakesStatesOfItsOwn()
    {
        string css = Emit("""
            style s {
                ::scrollbar { width: 10px }
                ::scrollbar-thumb { background: #cccccc; :hover { background: #aaaaaa } :active { background: #888888 } }
                ::scrollbar-track { background: transparent }
                ::scrollbar-corner { background: transparent }
            }
            """).Css;

        Assert.Contains("::-webkit-scrollbar{width:10px;}", css);
        Assert.Contains("::-webkit-scrollbar-thumb{background:#cccccc;}", css);
        Assert.Contains("::-webkit-scrollbar-thumb:hover{background:#aaaaaa;}", css);
        Assert.Contains("::-webkit-scrollbar-thumb:active{background:#888888;}", css);
        Assert.Contains("::-webkit-scrollbar-track{background:transparent;}", css);
        Assert.Contains("::-webkit-scrollbar-corner{background:transparent;}", css);
    }

    [Fact]
    public void TheDetailsMarkerIsTheWebkitPseudoElement()
    {
        string css = Emit("""
            style summary {
                list-style: none
                ::marker { content: "" }
                ::details-marker { display: none }
                :hover { ::details-marker { opacity: 0.5 } }
            }
            page { summary { ::details-marker { display: none } } }
            """).Css;

        Assert.Contains("::-webkit-details-marker{display:none;}", css);
        Assert.Contains(":hover::-webkit-details-marker{opacity:0.5;}", css);
        Assert.Contains("summary::-webkit-details-marker{display:none;}", css);
        Assert.Equal("::-webkit-details-marker", MossSelectors.Elements["details-marker"]);
        // Like `::marker`, it takes no state of its own: the state is the element's, written outside.
        Assert.Contains("LF1013", Errors("style s { ::details-marker { :hover { opacity: 1 } } }"));
    }

    [Theory]
    [InlineData("style s { ::after { :hover { opacity: 1 } } }", "LF1013")]
    [InlineData("style s { ::details-markers { display: none } }", "LF1143")]
    [InlineData("style s { ::-webkit-details-marker { display: none } }", "LF1010")]
    [InlineData("style s { ::after { ::before { opacity: 1 } } }", "LF1013")]
    [InlineData("style s { ::scrollbar-thumb { :hover { :active { opacity: 1 } } } }", "LF1013")]
    [InlineData("style s { ::afte { opacity: 1 } }", "LF1143")]
    [InlineData("style s { ::after { opacityy: 1 } }", "LF1101")]
    [InlineData("style s { :hover { :first-child { opacity: 1 } } }", "LF1013")]
    [InlineData("style s { :hover { [open] { opacity: 1 } } }", "LF1013")]
    [InlineData("style s { [open { opacity: 1 } }", "LF1010")]
    [InlineData("style s { [open=] { opacity: 1 } }", "LF1010")]
    [InlineData("style s { [=x] { opacity: 1 } }", "LF1010")]
    [InlineData("style s { :: { opacity: 1 } }", "LF1010")]
    [InlineData("style s { :first-chil { opacity: 1 } }", "LF1014")]
    [InlineData("tokens { ::after { } }", "LF1013")]
    public void AMisplacedOrUnknownConditionIsDiagnosed(string source, string code)
    {
        Assert.Contains(code, Errors(source));
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == code);
    }

    // ------------------------------------------------------------ when: not

    [Fact]
    public void ANegativeTermHoldsWhileTheVariantIsOffOrTheOptionIsNotTheActiveOne()
    {
        CssEmission emission = Emit("""
            style pill {
                opacity: 1
                variant live { }
                variant kind: plain | gone | mark { }
                when not live { opacity: 0.2 }
                when not kind.gone and not kind.mark and not live { opacity: 0.3 }
                when live and not kind.plain { opacity: 0.4 }
            }
            """);
        CssStyleClasses pill = emission.FindStyle("pill")!;

        string[] Combinations(params string[] pairs) => emission.ClassesFor("pill", Values(pairs))
            .Where(token => pill.Combinations.Any(combination => combination.Classes.Contains(token)))
            .Select(token => "c" + pill.Combinations.ToList().FindIndex(c => c.Classes.Contains(token))).ToArray();

        Assert.Equal(new[] { "c0", "c1" }, Combinations());
        Assert.Equal(new[] { "c0" }, Combinations("kind", "gone"));
        Assert.Empty(Combinations("live", "true"));
        Assert.Equal(new[] { "c2" }, Combinations("live", "true", "kind", "mark"));
        Assert.Equal(new[] { "not live" }, pill.Combinations[0].Terms.Select(term => term.ToString()));
        Assert.True(pill.Combinations[0].Terms[0].Negated);
        // The description says it too, for a consumer that decides the terms itself.
        MossModuleDescription module = MossModuleDescriber.Describe(
            "style s { variant on { } when not on { opacity: 0.5 } }", FILE);
        MossVariantTerm term = Assert.Single(module.FindStyle("s")!.Combinations[0].Terms);
        Assert.Equal(("on", true), (term.Variant, term.Negated));
        Assert.Single(module.ClassesFor("s", null));
        Assert.Empty(module.ClassesFor("s", Values("on", "true")));
    }

    [Theory]
    [InlineData("style s { variant a { } when a and not a { opacity: 1 } }", "LF1131")]
    [InlineData("style s { variant a { } when not a and a { opacity: 1 } }", "LF1131")]
    [InlineData("style s { variant a: x | y { } when not a { opacity: 1 } }", "LF1131")]
    [InlineData("style s { variant a { } when not a.x { opacity: 1 } }", "LF1131")]
    [InlineData("style s { variant a: x | y { } when not a.z { opacity: 1 } }", "LF1129")]
    [InlineData("style s { when not b { opacity: 1 } }", "LF1130")]
    [InlineData("style s { variant not { } }", "LF1127")]
    [InlineData("style s { variant in { } }", "LF1127")]
    [InlineData("style s { variant a { } when not a { } when not a { } }", "LF1133")]
    public void AWrongNegativeTermIsDiagnosed(string source, string code)
    {
        Assert.Contains(code, Errors(source));
    }

    // ------------------------------------------------------------ when: in

    private const string PANE = """
        style pane {
            opacity: 0.7
            variant focused { opacity: 1 }
            variant size: wide | narrow { }
        }
        style row {
            variant sel { background: #eeeeee }
            when sel and in pane(focused) { background: #ccccff }
        }
        style shade {
            opacity: 0.07
            when in pane(focused) { opacity: 0.13 }
            when in pane(size.narrow and not focused) { opacity: 0.2 }
            when in row:hover { opacity: 0.3 }
            when in pane(focused) and in row(sel)[open] { opacity: 0.4 }
        }
        """;

    private static string M(string style, string? variant = null, string? option = null) =>
        MossSelectors.Marker(FILE, style, variant, option);

    [Fact]
    public void AnAncestorTermIsADescendantSelectorOnTheAncestorsMarkers()
    {
        CssEmission emission = Emit(PANE);
        string css = emission.Css;

        Assert.Contains($".{M("pane")}.{M("pane", "focused")} .lf-", css);
        Assert.Contains($".{M("pane")}.{M("pane", "size", "narrow")}:not(.{M("pane", "focused")}) .lf-", css);
        Assert.Contains($".{M("row")}:hover .lf-", css);
        // Two ancestors, outermost first.
        Assert.Contains($".{M("pane")}.{M("pane", "focused")} .{M("row")}.{M("row", "sel")}[open] .lf-", css);
        // Every `when` is in the combinations' layer, in the order written.
        Assert.StartsWith("@layer lf-page,lf-elements,lf-base,lf-variants.v0,lf-variants.v1,"
            + "lf-combos.c0,lf-combos.c1,lf-combos.c2,lf-combos.c3;", css);
        Assert.Contains("@layer lf-combos.c0{." + M("pane"), css);
        Assert.StartsWith("lfm-pane-focused-", M("pane", "focused"));
        Assert.Matches("^lfm-pane-size-narrow-[0-9a-f]{6}$", M("pane", "size", "narrow"));
    }

    [Fact]
    public void TheMarkersAreOnTheElementsTheTermsName()
    {
        CssEmission emission = Emit(PANE);
        CssStyleClasses pane = emission.FindStyle("pane")!;
        CssStyleClasses row = emission.FindStyle("row")!;
        CssStyleClasses shade = emission.FindStyle("shade")!;

        // A style's marker with its base, a variant's with the variant, an option's with the option.
        Assert.Equal(M("pane"), pane.Base[0]);
        Assert.Equal(M("pane", "focused"), pane.Variants[0].Classes[0]);
        Assert.Equal(M("pane", "size", "narrow"), Assert.Single(pane.Variants[1].Options[1].Classes));
        // Nothing names `size.wide`: no marker.
        Assert.Empty(pane.Variants[1].Options[0].Classes);
        Assert.Equal(M("row"), row.Base[0]);
        Assert.Equal(M("row", "sel"), row.Variants[0].Classes[0]);
        Assert.Contains(M("pane", "focused"), emission.ClassesFor("pane", Values("focused", "true")));
        Assert.DoesNotContain(M("pane", "focused"), emission.ClassesFor("pane", null));
        // `shade` is named by nothing: it has no marker, and no rule is declared under a marker alone.
        Assert.DoesNotContain(shade.Base, token => token.StartsWith("lfm-", StringComparison.Ordinal));
        Assert.DoesNotContain("." + M("pane") + "{", emission.Css);
    }

    [Fact]
    public void TheClassesOfAnAncestorTermAreAttachedWheneverTheOwnTermsHold()
    {
        CssEmission emission = Emit(PANE);
        CssStyleClasses shade = emission.FindStyle("shade")!;
        CssStyleClasses row = emission.FindStyle("row")!;

        // No own term: always attached; the browser decides through the selector.
        Assert.All(shade.Combinations, combination => Assert.Empty(combination.Terms));
        Assert.Equal(shade.Base.Length + 4, emission.ClassesFor("shade", null).Length);
        Assert.Equal(new[] { "pane(focused)" }, shade.Combinations[0].Within);
        Assert.Equal(new[] { "pane(size.narrow and not focused)" }, shade.Combinations[1].Within);
        Assert.Equal(new[] { "row:hover" }, shade.Combinations[2].Within);
        Assert.Equal(new[] { "pane(focused)", "row(sel)[open]" }, shade.Combinations[3].Within);
        // An own term and an ancestor term: attached with the own term only.
        Assert.Equal(new[] { "sel" }, row.Combinations[0].Terms.Select(term => term.ToString()));
        Assert.DoesNotContain(row.Combinations[0].Classes[0], emission.ClassesFor("row", null));
        Assert.Contains(row.Combinations[0].Classes[0], emission.ClassesFor("row", Values("sel", "true")));
        MossModuleDescription module = MossModuleDescriber.Describe(PANE, FILE);
        Assert.Equal(new[] { "pane(focused)" }, module.FindStyle("row")!.Combinations[0].Within);
        Assert.Contains(M("pane"), module.FindStyle("pane")!.BaseClasses);
    }

    [Fact]
    public void AStyleThatExtendsANamedStyleCarriesItsMarkers()
    {
        CssEmission emission = Emit("""
            style pane { variant focused { } }
            style wide-pane extends pane { width: 100px; variant tall { } }
            style a { when in pane(focused) { opacity: 0.5 } }
            style b { when in wide-pane(focused and tall) { opacity: 0.6 } }
            """);
        CssStyleClasses wide = emission.FindStyle("wide-pane")!;

        // An element of `wide-pane` is also a `pane`; `focused` is the variant `pane` declares, whoever has it.
        Assert.Equal(new[] { M("wide-pane"), M("pane") }, wide.Base.Take(2));
        Assert.Equal(M("pane", "focused"), Assert.Single(wide.Variants[0].Classes));
        Assert.Equal(M("wide-pane", "tall"), Assert.Single(wide.Variants[1].Classes));
        Assert.Contains($".{M("wide-pane")}.{M("pane", "focused")}.{M("wide-pane", "tall")} .lf-", emission.Css);
        Assert.Contains($".{M("pane")}.{M("pane", "focused")} .lf-", emission.Css);
    }

    [Fact]
    public void TwoSheetsWithAStyleOfTheSameNameDoNotShareItsMarker()
    {
        Assert.NotEqual(MossSelectors.Marker("a.moss", "pane"), MossSelectors.Marker("b.moss", "pane"));
        // The directory is not part of it: the same file gives the same CSS on every machine.
        Assert.Equal(MossSelectors.Marker("/x/a.moss", "pane"), MossSelectors.Marker("C:\\y\\a.moss", "pane"));
        Assert.StartsWith("lfm-a_b-", MossSelectors.Marker(null, "a.b"));
    }

    [Theory]
    [InlineData("style s { when in nothing { opacity: 1 } }", "LF1140")]
    [InlineData("style pane { } style s { when in pane(focused) { opacity: 1 } }", "LF1130")]
    [InlineData("style pane { variant size: a | b { } } style s { when in pane(size) { opacity: 1 } }", "LF1131")]
    [InlineData("style pane { variant size: a | b { } } style s { when in pane(size.c) { opacity: 1 } }", "LF1129")]
    [InlineData("style pane { variant f { } } style s { when in pane(f and f) { opacity: 1 } }", "LF1131")]
    [InlineData("style pane { } style s { when in pane:hovr { opacity: 1 } }", "LF1014")]
    [InlineData("style pane { } style s { when in pane( { opacity: 1 } }", "LF1010")]
    [InlineData("style pane { } style s { when in pane(a { opacity: 1 } }", "LF1010")]
    [InlineData("style pane { } style s { when in pane { } when in pane { } }", "LF1133")]
    [InlineData("style pane { } style s { variant v { when in pane { opacity: 1 } } }", "LF1013")]
    public void AWrongAncestorTermIsDiagnosed(string source, string code)
    {
        Assert.Contains(code, Errors(source));
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == code);
    }

    [Fact]
    public void AnInheritedAncestorTermIsReportedOnceWithItsParent()
    {
        string[] errors = Errors("style p { when in nothing { opacity: 1 } }\nstyle c extends p { width: 1px }");

        Assert.Equal(new[] { "LF1140" }, errors);
    }

    // ------------------------------------------------------------ page

    [Fact]
    public void APageSectionIsEmittedAsElementRulesInTheirOwnLayerInSourceOrder()
    {
        CssEmission emission = Emit("""
            page {
                * { box-sizing: border-box }
                html, body { margin: 0; height: 100% }
                button { cursor: pointer; :hover { opacity: 0.8 } [disabled] { opacity: 0.4 } }
                td { :first-child { padding-left: 0 } ::after { content: "" } }
            }
            style s { width: 1px }
            """);
        string css = emission.Css;

        // A sheet with a page section is a layered one, whether or not it has variants.
        Assert.True(emission.IsLayered);
        Assert.StartsWith("@layer lf-page,lf-elements,lf-base,lf-variants,lf-combos;@layer lf-elements{"
            + "*{box-sizing:border-box;}html,body{margin:0;height:100%;}"
            + "button{cursor:pointer;}button:hover{opacity:0.8;}button[disabled]{opacity:0.4;}", css);
        Assert.Contains("td:first-child{padding-left:0;}", css);
        Assert.Contains("td::after{content:\"\";}", css);
        Assert.Contains("}@layer lf-base{.lf-", css);
        LayeredCss model = LayeredCss.Parse(css);
        Assert.Equal(new[] { "lf-page", "lf-elements", "lf-base", "lf-variants", "lf-combos" }, model.Layers);
        Assert.True(LayeredCss.CompareLayers(model.LayerRank("lf-page"), model.LayerRank("lf-elements")) < 0);
        Assert.True(LayeredCss.CompareLayers(model.LayerRank("lf-elements"), model.LayerRank("lf-base")) < 0);
    }

    [Fact]
    public void ThePagesScrollbarAndItsThemeAreElementRulesToo()
    {
        string css = Emit("""
            page {
                html { color-scheme: light; @dark { color-scheme: dark } }
                body { @dark { color: #ffffff } }
                ::scrollbar { width: 10px; height: 10px }
                ::scrollbar-thumb { radius: 5px; :hover { background: #aaaaaa } }
            }
            """).Css;

        Assert.Contains("html{color-scheme:light;}", css);
        // The root is not inside itself: on `html` the theme is part of the same compound selector.
        Assert.Contains("html:where(:root)[data-theme=dark]{color-scheme:dark;}"
            + "@media (prefers-color-scheme:dark){html:where(:root):not([data-theme]){color-scheme:dark;}}", css);
        Assert.Contains(":where(:root)[data-theme=dark] body{color:#ffffff;}", css);
        Assert.Contains("::-webkit-scrollbar{width:10px;height:10px;}", css);
        Assert.Contains("::-webkit-scrollbar-thumb{border-radius:5px;}", css);
        Assert.Contains("::-webkit-scrollbar-thumb:hover{background:#aaaaaa;}", css);
    }

    [Fact]
    public void APageRuleCanDependOnAnAncestorStyle()
    {
        CssEmission emission = Emit("""
            style app { variant dragging { cursor: grabbing } }
            page {
                * { when in app(dragging) { user-select: none } }
                button { when in app(dragging) { :hover { opacity: 1 } } }
            }
            """);

        Assert.Contains($".{M("app")}.{M("app", "dragging")} *{{", emission.Css);
        Assert.Contains("user-select:none;", emission.Css);
        Assert.Contains($".{M("app")}.{M("app", "dragging")} button:hover{{opacity:1;}}", emission.Css);
        Assert.Equal(M("app"), emission.FindStyle("app")!.Base[0]);
        Assert.Equal(M("app", "dragging"), emission.FindStyle("app")!.Variants[0].Classes[0]);
    }

    [Theory]
    [InlineData("page { Button { opacity: 1 } }", "LF1141")]
    [InlineData("page { a.b { opacity: 1 } }", "LF1141")]
    [InlineData("page { ::nope { opacity: 1 } }", "LF1143")]
    [InlineData("style v { variant on { } } page { p { when on { opacity: 1 } } }", "LF1141")]
    [InlineData("page { ::scrollbar { ::after { opacity: 1 } } }", "LF1141")]
    [InlineData("page { p { when in nothing { opacity: 1 } } }", "LF1140")]
    [InlineData("page { p { variant a { } } }", "LF1013")]
    [InlineData("page { opacity: 1 }", "LF1010")]
    [InlineData("page { p, { opacity: 1 } }", "LF1010")]
    [InlineData("page { p { opacityy: 1 } }", "LF1101")]
    [InlineData("style s { page { } }", "LF1013")]
    public void AWrongPageRuleIsDiagnosed(string source, string code)
    {
        Assert.Contains(code, Errors(source));
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == code);
    }

    [Fact]
    public void AStyleMayStillBeNamedPage()
    {
        // `page` opens a section only before a brace at top level.
        Assert.Empty(Errors("style page { width: 1px }\nstyle other extends page { }"));
    }

    // ------------------------------------------------------------ themed tokens, reduced motion

    private const string THEMED = """
        tokens { ink: #111111; edge: 1px solid ink; paper: #ffffff; gap: 4px }
        tokens @dark { ink: #eeeeee; paper: #000000 }
        style card {
            color: ink
            border: edge
            padding: gap
            background: #fafafa
            :hover { color: paper }
            variant on { color: paper; ::after { background: ink } }
        }
        """;

    [Fact]
    public void ADeclarationThatReadsAThemedTokenSaysAValueForEachTheme()
    {
        ResolvedStyle card = Compile(THEMED).Styles.FindStyle("card")!;
        StyleCondition dark = new StyleCondition(null, null, "dark");

        // Directly, and through a token that reads the themed one.
        Assert.Equal("#eeeeee", card.ValueText("color", dark));
        Assert.Equal("1px solid #eeeeee", card.ValueText("border", dark));
        Assert.True(card.Get(dark)!.Find("color")!.Themed);
        // Not themed, or a literal: said once.
        Assert.Null(card.ValueText("padding", dark));
        Assert.Null(card.ValueText("background", dark));
        Assert.Equal("#000000", card.ValueText("color", new StyleCondition(null, StyleState.Hover, "dark")));
        // In a variant and in a pseudo-element, in the same part.
        ResolvedVariant on = card.FindVariant("on")!;
        Assert.Equal(new[] { "base", "::after", "@dark", "@dark::after" },
            on.Blocks.Select(block => block.Condition.ToString()));
        string css = AtomicCssEmitter.Emit(Compile(THEMED).Styles).Css;
        Assert.Contains(":where(:root)[data-theme=dark] .lf-", css);
        Assert.Contains("::after{background:#eeeeee;}@media (prefers-color-scheme:dark){", css);
    }

    [Fact]
    public void AThemeBlockOfTheStyleKeepsTheLastWordWhereverItIsWritten()
    {
        const string moss = """
            tokens { ink: #111111 }
            tokens @dark { ink: #eeeeee }
            style before { @dark { color: #abcdef; :hover { color: #fedcba } } color: ink; :hover { color: ink } }
            style after { color: ink; :hover { color: ink } @dark { color: #abcdef; :hover { color: #fedcba } } }
            style inside { @dark { color: ink } }
            """;
        ResolvedStyleSheet sheet = Compile(moss).Styles;
        StyleCondition dark = new StyleCondition(null, null, "dark");
        StyleCondition darkHover = new StyleCondition(null, StyleState.Hover, "dark");

        foreach (string name in new[] { "before", "after" })
        {
            Assert.Equal("#abcdef", sheet.FindStyle(name)!.ValueText("color", dark));
            Assert.Equal("#fedcba", sheet.FindStyle(name)!.ValueText("color", darkHover));
            Assert.False(sheet.FindStyle(name)!.Get(dark)!.Find("color")!.Themed);
        }

        // Inside a theme's own block a token has that theme's value.
        Assert.Equal("#eeeeee", sheet.FindStyle("inside")!.ValueText("color", dark));
    }

    [Fact]
    public void AChildsDeclarationReplacesWhatItsParentsThemedTokenSaid()
    {
        ResolvedStyleSheet sheet = Compile("""
            tokens { ink: #111111; other: #222222 }
            tokens @dark { ink: #eeeeee; other: #dddddd }
            style parent { color: ink; background: ink }
            style literal extends parent { color: #333333 }
            style themed extends parent { color: other }
            style explicit extends parent { @dark { color: #444444 } }
            """).Styles;
        StyleCondition dark = new StyleCondition(null, null, "dark");

        // A literal in the child: the parent's dark value must not come back under the dark theme.
        Assert.Null(sheet.FindStyle("literal")!.ValueText("color", dark));
        Assert.Equal("#eeeeee", sheet.FindStyle("literal")!.ValueText("background", dark));
        Assert.Equal("#dddddd", sheet.FindStyle("themed")!.ValueText("color", dark));
        Assert.Equal("#444444", sheet.FindStyle("explicit")!.ValueText("color", dark));
        Assert.Equal("#eeeeee", sheet.FindStyle("parent")!.ValueText("color", dark));
    }

    [Fact]
    public void AThemedWholeKeepsThePartsWrittenBesideIt()
    {
        // `border` reads a themed token, so the compiler restates it under @dark. A rule under the theme weighs
        // more than a plain one: without the part restated too, the dark `border` would reset the 2px bottom width
        // that wins over it in the light theme.
        const string moss = """
            tokens { line: #e4e7ec }
            tokens @dark { line: #2d323c }
            style key { border: 1px solid line; border-bottom-width: 2px; padding: 0 4px }
            style before { border-bottom-width: 2px; border: 1px solid line }
            style parent { border: 1px solid line }
            style child extends parent { border-bottom-width: 3px }
            style restated extends key { border-bottom-width: 4px }
            style plain { border: 1px solid #cccccc; border-bottom-width: 2px }
            style explicit { border: 1px solid #cccccc; border-bottom-width: 2px; @dark { border: 1px solid #333333 } }
            """;
        ResolvedStyleSheet sheet = Compile(moss).Styles;
        StyleCondition dark = new StyleCondition(null, null, "dark");

        foreach (string name in new[] { "key", "before" })
        {
            ResolvedBlock block = sheet.FindStyle(name)!.Get(dark)!;
            Assert.Equal("1px solid #2d323c", block.Find("border")!.Value.ToCss());
            Assert.Equal("2px", block.Find("borderBottomWidth")!.Value.ToCss());
            Assert.True(block.Find("borderBottomWidth")!.Themed);
            // Only the parts of the themed whole: `padding` is said once.
            Assert.Equal(2, block.Declarations.Length);
        }

        // Through `extends` too: the part a child writes beside the whole it inherits, and the part it replaces.
        Assert.Equal("3px", sheet.FindStyle("child")!.ValueText("borderBottomWidth", dark));
        Assert.Equal("4px", sheet.FindStyle("restated")!.ValueText("borderBottomWidth", dark));
        Assert.Null(sheet.FindStyle("parent")!.ValueText("borderBottomWidth", dark));
        // Nothing themed, nothing restated; and a theme block the author writes is the author's.
        Assert.Null(sheet.FindStyle("plain")!.Get(dark));
        Assert.Null(sheet.FindStyle("explicit")!.ValueText("borderBottomWidth", dark));

        // In the CSS the part comes after the whole in both themes, with the same weight inside each.
        CssEmission emission = AtomicCssEmitter.Emit(Compile(
            "tokens { line: #e4e7ec }\ntokens @dark { line: #2d323c }\n"
            + "style key { border-bottom-width: 2px; border: 1px solid line }").Styles);
        string css = emission.Css;
        const string scope = ":where(:root)[data-theme=dark] .lf-";
        int whole = css.IndexOf("{border:1px solid #2d323c;}", StringComparison.Ordinal);
        int part = css.LastIndexOf("{border-bottom-width:2px;}", StringComparison.Ordinal);
        Assert.True(whole >= 0 && part > whole, css);
        Assert.Equal(scope, css.Substring(css.LastIndexOf(scope, whole, StringComparison.Ordinal), scope.Length));
        Assert.Contains("}" + scope, css[..part]);
        Assert.Equal(2, css.Split("[data-theme=dark] .lf-").Length - 1);
    }

    [Fact]
    public void AListTokenMayEndAValueItem()
    {
        // A token that is a comma-separated list stands for its items where it ends an item: its first item
        // continues the item, the others follow. `font: 11px mono` is the size and the three families.
        ResolvedStyleSheet sheet = Compile("""
            tokens { mono: "SF Mono", Menlo, monospace; two: opacity 100ms, color 200ms }
            style a { font: 600 11px 1.4 mono }
            style a-literal { font: 600 11px 1.4 "SF Mono", Menlo, monospace }
            style b { font-family: Inter, mono }
            style b-literal { font-family: Inter, "SF Mono", Menlo, monospace }
            style c { font-family: mono }
            style d { transition: width 50ms, two }
            style d-literal { transition: width 50ms, opacity 100ms, color 200ms }
            """).Styles;

        Assert.Equal(sheet.FindStyle("a-literal")!.ValueText("font"), sheet.FindStyle("a")!.ValueText("font"));
        Assert.Contains("Menlo, monospace", sheet.FindStyle("a")!.ValueText("font"));
        Assert.Equal(sheet.FindStyle("b-literal")!.ValueText("fontFamily"), sheet.FindStyle("b")!.ValueText("fontFamily"));
        Assert.StartsWith("Inter, ", sheet.FindStyle("b")!.ValueText("fontFamily"));
        Assert.Contains("monospace", sheet.FindStyle("c")!.ValueText("fontFamily"));
        Assert.Equal(sheet.FindStyle("d-literal")!.ValueText("transition"), sheet.FindStyle("d")!.ValueText("transition"));
        // Elsewhere in an item it has no meaning: still refused, where it stands.
        MossCompilation wrong = MossCompiler.Compile(
            "tokens { mono: \"SF Mono\", Menlo }\nstyle s { font: mono 11px }", FILE);
        LfDiagnostic diagnostic = Assert.Single(wrong.Diagnostics, item => item.IsError);
        Assert.Equal("LF1102", diagnostic.Code);
        Assert.Contains("comma-separated list", diagnostic.Message);
        Assert.Contains("end", diagnostic.Help);
    }

    [Theory]
    [InlineData("tokens { a: 1px } tokens @dark { b: 2px }", "LF1142", "not declared")]
    [InlineData("tokens { a: 1px } tokens @macos { a: 2px }", "LF1142", "`@dark` and `@light`")]
    [InlineData("tokens { a: 1px } tokens @dark { a: 2px; a: 3px }", "LF1109", "more than once")]
    [InlineData("tokens { a: 1px } tokens @dark { a: 2px } style s { @medium { width: a } }", "LF1142", "@medium")]
    [InlineData("tokens { a: 1px } tokens @dark { a: 2px } style s { @macos { width: a } }", "LF1142", "@macos")]
    [InlineData("tokens { a: 1px } tokens @dark { a: red } style s { width: a }", "LF1102", "")]
    [InlineData("tokens { a: 1px; b: a + 1px } tokens @dark { a: 2em } style s { width: b }", "LF1104", "")]
    public void AWrongThemedTokenIsDiagnosed(string source, string code, string message)
    {
        MossCompilation compilation = MossCompiler.Compile(source, FILE);

        Assert.Contains(compilation.Diagnostics, diagnostic => diagnostic.Code == code && diagnostic.IsError
            && (diagnostic.Message + " " + diagnostic.Help).Contains(message, StringComparison.Ordinal));
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == code);
    }

    [Fact]
    public void AThemedTokenIsFollowedNativelyThroughTheTheme()
    {
        MossCompilation compilation = Compile(THEMED);

        string Colour(string platform) => NativeStyleResolver.ActiveDeclarations(compilation.Styles,
            compilation.Styles.FindStyle("card")!, 800, NativeStates.None, platform)
            .Last(declaration => declaration.Property.Name == "color").Value.ToCss();

        Assert.Equal("#111111", Colour("macos native"));
        Assert.Equal("#eeeeee", Colour("macos dark native"));
    }

    [Fact]
    public void ReducedMotionIsABlockUnderItsMediaQuery()
    {
        MossCompilation compilation = Compile("""
            style s {
                transition: opacity 200ms
                :hover { transition: opacity 100ms }
                @reduced-motion { transition: none; animation: none }
            }
            """);
        string css = AtomicCssEmitter.Emit(compilation.Styles).Css;

        Assert.Contains("@media (prefers-reduced-motion:reduce){:root .lf-", css);
        Assert.Contains("{transition:none;}}", css);
        Assert.DoesNotContain("[data-platform=reduced-motion]", css);
        Assert.Equal("reduced-motion", MossPlatforms.Names[^2]);
        // Natively when the host names it, and then over the state's value.
        string Transition(string platform, NativeStates states) => NativeStyleResolver.ActiveDeclarations(
            compilation.Styles, compilation.Styles.FindStyle("s")!, 800, states, platform)
            .Last(declaration => declaration.Property.Name == "transition").Value.ToCss();
        Assert.StartsWith("opacity", Transition("macos native", NativeStates.None));
        Assert.Equal("none", Transition("macos reduced-motion native", NativeStates.None));
        Assert.Contains(MossCompiler.Compile("breakpoints { compact: 0px; reduced-motion: 9px }").Diagnostics,
            diagnostic => diagnostic.Code == "LF1113");
    }

    [Fact]
    public void PrintIsTheLastBlockUnderItsMediaQueryAndNeverAppliesNatively()
    {
        MossCompilation compilation = Compile("""
            style s {
                opacity: 0.5
                @print { opacity: 1; display: none }
                :hover { opacity: 0.8 }
                @reduced-motion { opacity: 0.9 }
            }
            """);
        string css = AtomicCssEmitter.Emit(compilation.Styles).Css;

        Assert.Matches(@"@media print\{:root \.lf-[0-9a-f]+\{display:none;\}\}", css);
        Assert.Matches(@"@media print\{:root \.lf-[0-9a-f]+\{opacity:1;\}\}", css);
        Assert.DoesNotContain("[data-platform=print]", css);
        // The last of the blocks: written before reduced motion in the source, emitted after it. Like every block of
        // its kind, its base comes before the states it ties with (a `:hover` wins over it).
        Assert.Equal("print", MossPlatforms.Names[^1]);
        Assert.True(css.IndexOf("@media print{", StringComparison.Ordinal)
            > css.IndexOf("@media (prefers-reduced-motion:reduce){", StringComparison.Ordinal));
        Assert.True(css.IndexOf("@media print{", StringComparison.Ordinal)
            < css.IndexOf(":hover{opacity:0.8;}", StringComparison.Ordinal));
        Assert.Equal(new (string?, string)[] { ("print", ":root ") }, MossPlatforms.WebForms("print"));
        // Natively never, even when a host names it: a native view is a screen.
        string Opacity(string platform) => NativeStyleResolver.ActiveDeclarations(compilation.Styles,
                compilation.Styles.FindStyle("s")!, 800, NativeStates.None, platform)
            .Last(declaration => declaration.Property.Name == "opacity").Value.ToCss();
        Assert.Equal("0.5", Opacity("macos native"));
        Assert.Equal("0.5", Opacity("macos print native"));
        Assert.Equal("0.9", Opacity("macos reduced-motion print native"));
        Assert.DoesNotContain("print", MossPlatforms.ActiveNames("windows print native"));
        // Reserved like the platforms' names.
        Assert.Contains(MossCompiler.Compile("breakpoints { compact: 0px; print: 9px }").Diagnostics,
            diagnostic => diagnostic.Code == "LF1113");
    }

    [Fact]
    public void PrintGoesWhereReducedMotionGoes()
    {
        CssEmission emission = Emit("""
            style toolbar { variant open { } }
            style s {
                variant compact { @print { display: none } }
                variant size: small | large { large { @print { padding: 0 } } }
                when compact { @print { margin: 0 } }
                when in toolbar(open) { @print { opacity: 0 } }
                @print { :hover { color: #000000 } ::after { content: none } }
            }
            page { body { @print { background: #ffffff } } }
            """);
        string css = emission.Css;

        Assert.Contains("@layer lf-elements{", css);
        Assert.Contains("@media print{:root body{background:#ffffff;}}", css);
        Assert.Matches(@"@media print\{:root \.lf-[0-9a-f]+:hover\{color:#000000;\}\}", css);
        Assert.Matches(@"@media print\{:root \.lf-[0-9a-f]+::after\{content:none;\}\}", css);
        Assert.Matches(@"@media print\{:root \.lfm-toolbar-[0-9a-f]+\.lfm-toolbar-open-[0-9a-f]+ " +
            @"\.lf-[0-9a-f]+\{opacity:0;\}\}", css);
        foreach (string declaration in new[] { "display:none;", "padding:0;", "margin:0;" })
        {
            Assert.Matches(@"@media print\{:root \.lf-[0-9a-f]+\{" + declaration + @"\}\}", css);
        }

        // Like the other blocks of its kind, it does not go inside a state or a breakpoint.
        Assert.Equal(Errors("style s { :hover { @macos { opacity: 1 } } }"),
            Errors("style s { :hover { @print { opacity: 1 } } }"));
        Assert.NotEmpty(Errors("style s { :hover { @print { opacity: 1 } } }"));
        Assert.Equal(Errors("style s { @medium { @macos { opacity: 1 } } }"),
            Errors("style s { @medium { @print { opacity: 1 } } }"));
    }

    [Fact]
    public void AWholeTheChildWritesReplacesThePartsItsParentWrote()
    {
        ResolvedStyleSheet sheet = Compile("""
            style parent { margin: 4px; margin-top: 8px; :hover { margin-top: 9px } }
            style whole extends parent { margin: 0 }
            style part extends parent { margin-top: 1px }
            style both extends parent { margin: 0; margin-top: 2px }
            """).Styles;

        Assert.Equal("8px", sheet.FindStyle("parent")!.ValueText("marginTop"));
        // The child's whole comes after the parent's part: the part is gone, in that condition only.
        Assert.Null(sheet.FindStyle("whole")!.ValueText("marginTop"));
        Assert.NotNull(sheet.FindStyle("whole")!.ValueText("margin"));
        Assert.Equal("9px", sheet.FindStyle("whole")!.ValueText("marginTop", new StyleCondition(null, StyleState.Hover)));
        Assert.Equal("1px", sheet.FindStyle("part")!.ValueText("marginTop"));
        Assert.Equal("4px", sheet.FindStyle("part")!.ValueText("margin"));
        // A part the child writes itself beside its whole stays, whatever the order.
        Assert.Equal("2px", sheet.FindStyle("both")!.ValueText("marginTop"));
    }

    // ------------------------------------------------------------ native, formatter

    [Theory]
    [InlineData("style s { :first-child { width: 1px } }")]
    [InlineData("style s { [hidden] { width: 1px } }")]
    [InlineData("style s { ::after { width: 1px } }")]
    [InlineData("style p { } style s { when in p { width: 1px } }")]
    [InlineData("style s { variant on { :last-child { width: 1px } } }")]
    [InlineData("page { div { width: 1px } } style s { width: 2px }")]
    public void TheNativeResolverReportsWhatOnlyABrowserDecidesAndDoesNotThrow(string moss)
    {
        MossCompilation compilation = MossCompiler.Compile(moss, FILE);
        Assert.DoesNotContain(compilation.Diagnostics, diagnostic => diagnostic.IsError);

        NativeStyleTree tree = NativeStyleResolver.ResolveTree(compilation, new Node(NodeKind.Box).WithStyles("s"),
            new NativeViewport(800, 600));

        Assert.False(tree.IsSuccess);
        LfDiagnostic reported = Assert.Single(tree.Diagnostics, diagnostic => diagnostic.IsError);
        Assert.Equal("LF1207", reported.Code);
        Assert.Contains(NativeStyleDiagnostics.All, descriptor => descriptor.Code == "LF1207");
        // The declarations a caller asks for directly leave those blocks out; nothing throws.
        ResolvedStyle style = compilation.Styles.FindStyle("s")!;
        Assert.DoesNotContain(NativeStyleResolver.ActiveDeclarations(compilation.Styles, style, 800,
                NativeStates.Hover | NativeStates.Focus, "macos native"),
            declaration => declaration.Value.ToCss() == "1px");
    }

    [Fact]
    public void TheRealFocusIsApproximatedNativelyByTheFocusState()
    {
        MossCompilation compilation = Compile("style s { width: 1px; :focused { width: 2px } :focus { height: 3px } }");
        ResolvedStyle style = compilation.Styles.FindStyle("s")!;

        string[] Active(NativeStates states) => NativeStyleResolver.ActiveDeclarations(compilation.Styles, style,
            800, states).Select(declaration => declaration.Value.ToCss()).ToArray();

        Assert.Equal(new[] { "1px" }, Active(NativeStates.None));
        Assert.Equal(new[] { "1px", "2px", "3px" }, Active(NativeStates.Focus));
        Assert.Equal(new[] { "1px" }, Active(NativeStates.Disabled));
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(compilation, new Node(NodeKind.Box).WithStyles("s"),
            new NativeViewport(800, 600));
        Assert.True(tree.IsSuccess, string.Join("\n", tree.Diagnostics));
    }

    [Fact]
    public void TheFormatterKeepsEveryNewFormAndIsIdempotent()
    {
        const string source = """
            tokens { ink: #111111 }
            tokens @dark { ink: #eeeeee }
            page {
              *, html { margin: 0 }
              ::scrollbar-thumb { :hover { opacity: 1 } }
              td { when in pane(focused) { opacity: 1 } }
            }
            style pane { variant focused { } variant size: a | b { } }
            style s {
              :first-child { :hover { opacity: 1 } }
              [hidden] { display: none }
              [data-v="x y"] { ::after { content: "" } }
              :focused { ::before { content: "a" } }
              @reduced-motion { transition: none }
              variant on { }
              when not on and in pane(focused and not size.a):hover and in pane[open=1] { color: ink }
            }
            """;

        string formatted = MossFormatter.Format(source);

        Assert.Equal(formatted, MossFormatter.Format(formatted));
        Assert.Contains("tokens @dark {", formatted);
        Assert.Contains("    *, html {", formatted);
        Assert.Contains("    ::scrollbar-thumb {", formatted);
        Assert.Contains("    [data-v=\"x y\"] {", formatted);
        Assert.Contains("    when not on and in pane(focused and not size.a):hover and in pane[open=\"1\"] {", formatted);
        MossModuleDescription before = MossModuleDescriber.Describe(source, FILE);
        MossModuleDescription after = MossModuleDescriber.Describe(formatted, FILE);
        Assert.True(before.IsSuccess, string.Join("\n", before.Diagnostics));
        Assert.Equal(before.Css, after.Css);
    }
}
