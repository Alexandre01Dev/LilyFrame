using System.Text.RegularExpressions;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;

namespace LilyFrame.Tests;

/// <summary>
/// Values the browser resolves at run time: <c>var()</c>, <c>env()</c>, a <c>calc()</c> the build cannot evaluate
/// (also <c>min()</c>, <c>max()</c>, <c>clamp()</c>), and the CSS-wide keywords. They bypass the property's grammar
/// and are emitted as CSS text (<see cref="RawCssValue"/>), composed from checked parts.
/// </summary>
public sealed partial class MossPropertyRunTimeValueTests
{
    [Theory]
    // var(): the custom property's name without its two dashes.
    [InlineData("color: var(tint)", "color:var(--tint);")]
    [InlineData("color: var(tint, #FF0000)", "color:var(--tint, #ff0000);")]
    [InlineData("color: var(ring-a, var(ring_b, currentColor))",
        "color:var(--ring-a, var(--ring_b, currentColor));")]
    [InlineData("font-family: var(mono, \"Fira Code\", monospace)",
        "font-family:var(--mono, \"Fira Code\", monospace);")]
    [InlineData("width: var(w)", "width:var(--w);")]
    [InlineData("opacity: var(alpha, 0.5)", "opacity:var(--alpha, 0.5);")]
    [InlineData("display: var(d)", "display:var(--d);")]
    [InlineData("z-index: var(z)", "z-index:var(--z);")]
    [InlineData("grid: repeat(var(columns), 1fr)", "grid-template-columns:repeat(var(--columns), 1fr);")]
    [InlineData("transform: translateX(var(dx)) scale(0.5)", "transform:translateX(var(--dx)) scale(0.5);")]
    [InlineData("backdrop-filter: blur(var(b))",
        "-webkit-backdrop-filter:blur(var(--b));backdrop-filter:blur(var(--b));")]
    [InlineData("user-select: var(u)", "-webkit-user-select:var(--u);user-select:var(--u);")]
    [InlineData("max-width: var(m)", "max-width:var(--m);")]
    [InlineData("content: var(label)", "content:var(--label);")]
    [InlineData("flex: var(grow) 1 0", "flex:var(--grow) 1 0;")]
    [InlineData("background: rgba(var(r), 0, 0, 0.5)", "background:rgba(var(--r), 0, 0, 0.5);")]
    // Nested in a value the grammar would otherwise read.
    [InlineData("background: linear-gradient(135deg, var(ring-a), var(ring-b))",
        "background:linear-gradient(135deg, var(--ring-a), var(--ring-b));")]
    [InlineData("shadow: inset 3px 0 0 var(tint)", "box-shadow:inset 3px 0 0 var(--tint);")]
    [InlineData("shadow: 0 0 0 4px var(edge), 0 10px 30px #00000080",
        "box-shadow:0 0 0 4px var(--edge), 0 10px 30px rgba(0, 0, 0, 0.502);")]
    [InlineData("padding: 0 var(gutter)", "padding:0 var(--gutter);")]
    [InlineData("margin: var(a) auto 0", "margin:var(--a) auto 0;")]
    // A border keeps MOSS's meaning: without a style it is solid.
    [InlineData("border: 1px solid var(tint)", "border:1px solid var(--tint);")]
    [InlineData("border: 1px var(tint)", "border:1px solid var(--tint);")]
    [InlineData("border: var(w) dashed #FF0000", "border:var(--w) dashed #ff0000;")]
    [InlineData("border: var(w) var(s) var(c)", "border:var(--w) var(--s) var(--c);")]
    [InlineData("border: var(all)", "border:var(--all);")]
    [InlineData("border-left: 1.5px dashed var(up)", "border-left:1.5px dashed var(--up);")]
    [InlineData("outline: 2px var(ring)", "outline:2px solid var(--ring);")]
    // A transition keeps its MOSS target names.
    [InlineData("transition: radius var(d), shadow 0.2s var(easing)",
        "transition:border-radius var(--d), box-shadow 0.2s var(--easing);")]
    [InlineData("transition: var(t)", "transition:var(--t);")]
    [InlineData("transition: opacity 1s, var(more)", "transition:opacity 1s, var(--more);")]
    // The font shorthand keeps its slash-free form.
    [InlineData("font: 10.5px var(mono)", "font:10.5px var(--mono);")]
    [InlineData("font: 11.5px 1.45 var(mono)", "font:11.5px/1.45 var(--mono);")]
    [InlineData("font: 600 12px var(lh) var(mono), monospace", "font:600 12px/var(--lh) var(--mono), monospace;")]
    [InlineData("font: var(size) 1.4 Inter", "font:var(--size)/1.4 Inter;")]
    [InlineData("font: var(whole)", "font:var(--whole);")]
    // env().
    [InlineData("padding-top: env(safe-area-inset-top)", "padding-top:env(safe-area-inset-top);")]
    [InlineData("padding-left: env(titlebar-area-x, 0px)", "padding-left:env(titlebar-area-x, 0px);")]
    [InlineData("height: env(viewport-segment-height 0 0, 100vh)", "height:env(viewport-segment-height 0 0, 100vh);")]
    // calc() the build cannot evaluate, with the spaces CSS requires.
    [InlineData("top: calc(100% + 6px)", "top:calc(100% + 6px);")]
    [InlineData("width: calc(100%-2rem)", "width:calc(100% - 2rem);")]
    [InlineData("width: calc(100% - 2 * 8px)", "width:calc(100% - 16px);")]
    [InlineData("width: calc((100% - 2 * var(gutter)) / 3)", "width:calc((100% - 2 * var(--gutter)) / 3);")]
    [InlineData("width: calc(-1 * var(w))", "width:calc(-1 * var(--w));")]
    [InlineData("width: calc(1em + -2px)", "width:calc(1em + -2px);")]
    [InlineData("margin-left: calc(0px - (var(a) + 1px))", "margin-left:calc(0px - (var(--a) + 1px));")]
    [InlineData("left: calc(50% - -var(half))", "left:calc(50% - (-1 * var(--half)));")]
    [InlineData("padding: 0 calc(100vw - env(titlebar-area-x, 0px) - env(titlebar-area-width, 100vw)) 0 " +
        "calc(env(titlebar-area-x, 6px) - 6px)",
        "padding:0 calc(100vw - env(titlebar-area-x, 0px) - env(titlebar-area-width, 100vw)) 0 " +
        "calc(env(titlebar-area-x, 6px) - 6px);")]
    // calc() the build can evaluate is a number like any other.
    [InlineData("min-height: calc(3 * 12px * 1.35 + 2px)", "min-height:50.6px;")]
    [InlineData("width: calc(100px - 2 * 8px)", "width:84px;")]
    [InlineData("opacity: calc(1 / 4)", "opacity:0.25;")]
    [InlineData("grow: calc(10px / 4px)", "flex-grow:2.5;")]
    // min(), max(), clamp().
    [InlineData("width: min(100%, 320px)", "width:min(100%, 320px);")]
    [InlineData("width: max(50% - 2 * 4px, var(floor))", "width:max(50% - 8px, var(--floor));")]
    [InlineData("font-size: clamp(12px, 1vw + 8px, 20px)", "font-size:clamp(12px, 1vw + 8px, 20px);")]
    // Value forms the browser draws: radial and conic gradients, color-mix.
    [InlineData("background: radial-gradient(circle at 50% 0%, #FF0000, #0000FF 70%)",
        "background:radial-gradient(circle at 50% 0%, #ff0000, #0000ff 70%);")]
    [InlineData("background: conic-gradient(from 90deg, #FF0000, #00FF00, #FF0000)",
        "background:conic-gradient(from 90deg, #ff0000, #00ff00, #ff0000);")]
    [InlineData("color: color-mix(in oklab, #FF0000 40%, white)", "color:color-mix(in oklab, #ff0000 40%, white);")]
    [InlineData("border: 1px solid color-mix(in srgb, var(tint), transparent)",
        "border:1px solid color-mix(in srgb, var(--tint), transparent);")]
    // The CSS-wide keywords, as the whole value.
    [InlineData("color: inherit", "color:inherit;")]
    [InlineData("font: inherit", "font:inherit;")]
    [InlineData("font-family: inherit", "font-family:inherit;")]
    [InlineData("border: initial", "border:initial;")]
    [InlineData("transition: unset", "transition:unset;")]
    [InlineData("animation: inherit", "animation:inherit;")]
    [InlineData("outline: unset", "outline:unset;")]
    [InlineData("max-height: initial", "max-height:initial;")]
    [InlineData("backdrop-filter: unset", "-webkit-backdrop-filter:unset;backdrop-filter:unset;")]
    [InlineData("app-region: inherit", "-webkit-app-region:inherit;app-region:inherit;")]
    public void RunTimeValuesAreEmittedAsCss(string declaration, string emitted)
    {
        MossCompilation compilation = MossCompiler.Compile("style t { " + declaration + " }");
        Assert.DoesNotContain(compilation.Diagnostics, diagnostic => diagnostic.IsError);

        Assert.Equal(emitted, Emit(compilation));
    }

    [Fact]
    public void GradientsAndColorMixTakeTokensIncludingThemedOnes()
    {
        const string moss = """
            tokens {
                bg: #ffffff
                glow: #3366ff
                frame: var(lily-window-background, radial-gradient(circle at 50% 0%, glow, bg))
            }
            tokens @dark {
                bg: #171717
            }
            style t {
                background: frame
                color: color-mix(in oklab, glow 30%, bg)
            }
            """;

        MossCompilation compilation = MossCompiler.Compile(moss);
        Assert.DoesNotContain(compilation.Diagnostics, diagnostic => diagnostic.IsError);
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        string css = emission.Css;
        Assert.Contains("radial-gradient(circle at 50% 0%, #3366ff,", css, StringComparison.Ordinal);
        Assert.Contains("color-mix(in oklab, #3366ff 30%,", css, StringComparison.Ordinal);
        Assert.Contains("var(--lily-window-background, radial-gradient(", css, StringComparison.Ordinal);
    }

    [Fact]
    public void AnUnknownFunctionStillSuggestsTheGradients()
    {
        MossCompilation compilation = MossCompiler.Compile("style t { background: radial-gradiant(#ff0000, #0000ff) }");
        Assert.Contains(compilation.Diagnostics, diagnostic => diagnostic.IsError &&
            (diagnostic.Help ?? "").Contains("radial-gradient", StringComparison.Ordinal));
    }

    [Fact]
    public void ARunTimeValueIsARawCssValueAndATypedOneIsNot()
    {
        MossCompilation compilation = MossCompiler.Compile(
            "style t { color: var(tint); width: calc(100% - 4px); height: calc(2 * 4px); margin: inherit; top: 0 }");

        Dictionary<string, StyleValue> values = compilation.Styles.FindStyle("t")!.Base.Declarations
            .ToDictionary(declaration => declaration.Property.Name, declaration => declaration.Value);
        Assert.Equal(new RawCssValue("var(--tint)"), values["color"]);
        Assert.Equal(new RawCssValue("calc(100% - 4px)"), values["width"]);
        Assert.Equal(new LengthValue(Length.Px(8)), values["height"]);
        Assert.Equal(new RawCssValue("inherit"), values["margin"]);
        Assert.IsType<LengthValue>(values["top"]);
    }

    [Fact]
    public void TokensAreSubstitutedInsideRunTimeFunctionsAndMayHoldThem()
    {
        const string moss = """
            tokens {
                gutter: 8px
                brand: #3366ff
                tint: var(tint, brand)
                inset: calc(100% - 2 * gutter)
            }
            style t {
                width: calc(100% - gutter * 2)
                color: tint
                border: 1px tint
                height: inset
                padding: calc(gutter / 2) var(pad, gutter)
            }
            """;

        MossCompilation compilation = MossCompiler.Compile(moss);
        Assert.DoesNotContain(compilation.Diagnostics, diagnostic => diagnostic.IsError);
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);

        string css = Rules(emission);
        Assert.Contains("width:calc(100% - 16px);", css, StringComparison.Ordinal);
        Assert.Contains("color:var(--tint, #3366ff);", css, StringComparison.Ordinal);
        Assert.Contains("border:1px solid var(--tint, #3366ff);", css, StringComparison.Ordinal);
        Assert.Contains("height:calc(100% - 16px);", css, StringComparison.Ordinal);
        Assert.Contains("padding:4px var(--pad, 8px);", css, StringComparison.Ordinal);
        // An untyped token is exported as its text, the run-time value included.
        Assert.Contains("--lf-tint:var(--tint, #3366ff);", emission.Css, StringComparison.Ordinal);
        Assert.Contains("--lf-inset:calc(100% - 16px);", emission.Css, StringComparison.Ordinal);
    }

    [Fact]
    public void RunTimeValuesWorkUnderConditionsVariantsAndInKeyframes()
    {
        const string moss = """
            @keyframes slide { from { left: calc(0px - var(w)) } to { left: 0; opacity: var(end, 1) } }
            style t {
                color: var(text)
                :hover { color: var(accent) }
                @compact { padding: env(safe-area-inset-left, 0px) }
                variant on { border-color: var(tint) }
            }
            """;

        MossCompilation compilation = MossCompiler.Compile(moss);
        Assert.DoesNotContain(compilation.Diagnostics, diagnostic => diagnostic.IsError);
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(emission.IsSuccess, string.Join("\n", emission.Diagnostics));

        Assert.Contains("{color:var(--text);}", emission.Css, StringComparison.Ordinal);
        Assert.Contains(":hover{color:var(--accent);}", emission.Css, StringComparison.Ordinal);
        Assert.Contains("{padding:env(safe-area-inset-left, 0px);}", emission.Css, StringComparison.Ordinal);
        Assert.Contains("{border-color:var(--tint);}", emission.Css, StringComparison.Ordinal);
        Assert.Contains("left:calc(0px - var(--w));", emission.Css, StringComparison.Ordinal);
        Assert.Contains("opacity:var(--end, 1);", emission.Css, StringComparison.Ordinal);
    }

    [Theory]
    // Properties that are not one CSS declaration, or whose value the build rewrites.
    [InlineData("ellipsis: inherit", "LF1102", "ellipsis")]
    [InlineData("ellipsis: var(on)", "LF1102", "ellipsis")]
    [InlineData("animation: var(name) 1s", "LF1102", "keyframes")]
    [InlineData("animation: fade var(duration)", "LF1102", "keyframes")]
    [InlineData("outline: 2px var(ring) offset 2px", "LF1102", "outline-offset")]
    // Malformed run-time functions.
    [InlineData("color: var()", "LF1102", "without its two dashes")]
    [InlineData("color: var(--tint)", "LF1102", "without its two dashes")]
    [InlineData("color: var(color.text)", "LF1102", "without its two dashes")]
    [InlineData("color: var(\"tint\")", "LF1102", "without its two dashes")]
    [InlineData("color: var(a b)", "LF1102", "without its two dashes")]
    [InlineData("width: env(12px)", "LF1102", "env(safe-area-inset-top)")]
    [InlineData("width: env(inset 1.5)", "LF1102", "env(safe-area-inset-top)")]
    [InlineData("width: calc(1px, 2px)", "LF1102", "one expression")]
    [InlineData("width: calc(100% 4px)", "LF1102", "one expression")]
    [InlineData("width: clamp(1px, 2px)", "LF1102", "clamp(200px, 50%, 600px)")]
    [InlineData("width: min(1px 2px)", "LF1102", "min(100%, 320px)")]
    // Arithmetic the browser would drop too.
    [InlineData("width: calc(100% + 6)", "LF1104", "unit")]
    [InlineData("width: calc(2px * 3px)", "LF1104", "plain number")]
    [InlineData("width: calc(10px / 2em)", "LF1104", "plain number")]
    [InlineData("width: calc(10px / 0)", "LF1117", "non-zero")]
    [InlineData("width: calc(100% - red)", "LF1117", "var() and env()")]
    [InlineData("width: calc(100% - #ff0000)", "LF1117", "var() and env()")]
    // Outside calc(), arithmetic is the build's: a run-time operand cannot be computed.
    [InlineData("width: var(w) * 2", "LF1117", "calc( )")]
    [InlineData("width: 100% - var(w)", "LF1117", "calc( )")]
    // A run-time value is CSS text, but what surrounds it is still checked where the grammar composes the CSS.
    [InlineData("border: -1px solid var(c)", "LF1102", "negative")]
    [InlineData("border: 10% var(c)", "LF1102", "percentage")]
    [InlineData("border: 1px wavy var(c)", "LF1102", "line style")]
    [InlineData("border: var(w) solid", "LF1102", "colour")]
    [InlineData("border: 1px solid var(c) var(d)", "LF1102", "width [style] colour")]
    [InlineData("transition: z-order var(d)", "LF1102", "transitionable")]
    [InlineData("font: var(size) var(mono), 12px", "LF1102", "family")]
    public void MisusedRunTimeValuesAreDiagnosed(string declaration, string code, string help)
    {
        MossCompilation compilation = MossCompiler.Compile(
            "@keyframes fade { from { opacity: 0 } to { opacity: 1 } }\nstyle t { " + declaration + " }");

        LfDiagnostic diagnostic = Assert.Single(compilation.Diagnostics, item => item.IsError);
        Assert.Equal(code, diagnostic.Code);
        Assert.Contains(help, diagnostic.Help ?? "", StringComparison.Ordinal);
        Assert.Equal(2, diagnostic.Location.Line);
    }

    [Fact]
    public void ACssWideKeywordIsOneOnlyAsTheWholeValue()
    {
        // Inside a larger value `inherit` is an ordinary word, checked by the property's grammar.
        Assert.Equal("LF1102", Assert.Single(MossCompiler.Compile("style t { margin: inherit 0 }").Diagnostics,
            diagnostic => diagnostic.IsError).Code);
        Assert.Equal("LF1102", Assert.Single(MossCompiler.Compile("style t { color: revert }").Diagnostics,
            diagnostic => diagnostic.IsError).Code);
        // A token of that name keeps its priority, as for every identifier.
        Assert.Equal("color:#ff0000;", Emit(MossCompiler.Compile(
            "tokens { inherit: #ff0000 } style t { color: inherit }")));
    }

    [Fact]
    public void NoEmitterThrowsOnARawValueAndEveryPropertyDeclaresWhatItAccepts()
    {
        // Every registry property, given a run-time value directly: an emitter either writes it or writes
        // nothing (ellipsis, which the grammar never hands one). None casts.
        RawCssValue raw = new RawCssValue("var(--x)");
        foreach (PropertyDefinition property in PropertyRegistry.All)
        {
            string[] css = property.EmitCss(raw, CssEmitContext.Default).Select(item => item.ToString()).ToArray();
            if (property.RunTimeValues == RunTimeValueSupport.None)
            {
                Assert.Empty(css);
            }
            else
            {
                Assert.NotEmpty(css);
                Assert.All(css, declaration => Assert.EndsWith(": var(--x)", declaration, StringComparison.Ordinal));
            }
        }

        Assert.Equal(new[] { "ellipsis", "lineClamp" }, PropertyRegistry.All
            .Where(property => property.RunTimeValues == RunTimeValueSupport.None).Select(property => property.Name));
        Assert.Equal(new[] { "animation" }, PropertyRegistry.All
            .Where(property => property.RunTimeValues == RunTimeValueSupport.CssWideKeywordsOnly)
            .Select(property => property.Name));
    }

    [Fact]
    public void ARawValueCannotCloseItsDeclaration()
    {
        // The CSS text is composed from atoms: a string stays a CSS string, whatever it holds.
        const string payload = "\\\"; } .proof { color: red } /* ";
        MossCompilation compilation = MossCompiler.Compile(
            "style t { content: var(label, \"" + payload + "\"); font-family: var(f, \"a;b}c\") }");
        Assert.DoesNotContain(compilation.Diagnostics, diagnostic => diagnostic.IsError);

        string css = AtomicCssEmitter.Emit(compilation.Styles).Css;
        Assert.DoesNotContain(".proof", QuotedString().Replace(css, "\"\""), StringComparison.Ordinal);
        Assert.Equal(2, ClassRule().Matches(QuotedString().Replace(css, "\"\"")).Count);
    }

    private static string Emit(MossCompilation compilation)
    {
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(emission.IsSuccess, string.Join("\n", emission.Diagnostics));
        return Rules(emission);
    }

    private static string Rules(CssEmission emission) =>
        string.Concat(ClassRule().Matches(emission.Css).Select(match => match.Groups[1].Value));

    [GeneratedRegex(@"\.lf-[0-9a-z]+\{([^{}]*)\}")]
    private static partial Regex ClassRule();

    [GeneratedRegex(@"""(?:[^""\\]|\\.)*""")]
    private static partial Regex QuotedString();
}
