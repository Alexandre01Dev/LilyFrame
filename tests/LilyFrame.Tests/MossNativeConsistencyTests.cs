using System.Collections.Immutable;
using System.Text;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Style.Properties;

namespace LilyFrame.Tests;

/// <summary>
/// The web and native meanings of every registry property are the same. For each sample value, the CSS
/// <see cref="AtomicCssEmitter"/> emits is evaluated by <see cref="CssOracle"/> (a browser-like cascade and computed
/// values) and compared, longhand by longhand, with <see cref="NativeStyleResolver"/>'s result. The sample table is
/// keyed by the registry: a property added to the registry without samples (or without an explicit web-only status)
/// fails <see cref="EveryRegistryPropertyHasSamplesOrIsDeclaredWebOnly"/>.
/// </summary>
public sealed class MossNativeConsistencyTests
{
    private const double WIDTH = 1000;

    /// <summary>Sample MOSS values for every native-supported property.</summary>
    public static readonly ImmutableSortedDictionary<string, string[]> SAMPLES =
        new Dictionary<string, string[]>
        {
            ["display"] = new[] { "flex", "block", "none" },
            ["direction"] = new[] { "row", "column", "row-reverse", "column-reverse" },
            ["wrap"] = new[] { "nowrap", "wrap", "wrap-reverse" },
            ["gap"] = new[] { "8px", "4px 12px", "1em", "5%", "0.5rem 2vw", "0" },
            ["padding"] = new[] { "8px", "8px 14px", "1px 2px 3px", "1px 2px 3px 4px", "10%", "1em 2rem", "3ch" },
            ["margin"] = new[] { "auto", "0 auto", "-4px 8px", "5% 1vh", "1em auto 2px", "1px 2px 3px -4px" },
            ["justify"] = new[] { "flex-start", "flex-end", "center", "space-between", "space-around",
                "space-evenly", "start", "end" },
            ["align"] = new[] { "flex-start", "flex-end", "center", "stretch", "start", "end" },
            ["alignSelf"] = new[] { "auto", "flex-start", "flex-end", "center", "stretch", "start", "end" },
            ["grow"] = new[] { "0", "1", "2.5" },
            ["shrink"] = new[] { "0", "1", "3" },
            ["basis"] = new[] { "auto", "0", "120px", "25%", "3em" },
            ["width"] = new[] { "auto", "100px", "50%", "10vw", "2em", "3ch" },
            ["height"] = new[] { "auto", "40px", "50%", "10vh", "1.5rem" },
            ["minWidth"] = new[] { "auto", "0", "40px", "10%" },
            ["maxWidth"] = new[] { "none", "auto", "300px", "80%", "20rem" },
            ["minHeight"] = new[] { "auto", "0", "4em" },
            ["maxHeight"] = new[] { "none", "auto", "50vh" },
            ["background"] = new[] { "#112233", "rgba(10, 20, 30, 0.5)", "transparent", "red", "currentColor",
                "linear-gradient(90deg, #ff0000, #0000ff)",
                "linear-gradient(45deg, #ff0000 10%, #00ff00, #0000ff 80%)",
                "linear-gradient(0.25turn, #000000, #ffffff 0, #ff0000)", "#ff000080" },
            ["border"] = new[] { "1px #ffffff", "2px dashed #ff000080", "none", "0.5em dotted #00ff00",
                "3px double rgba(0, 0, 0, 0.25)", "1px none #ffffff" },
            ["radius"] = new[] { "4px", "4px 8px", "1px 2px 3px 4px", "1em", "0", "1px 2px 3px" },
            ["shadow"] = new[] { "none", "0 2px 8px #00000040", "inset 1px 1px #ff0000", "0 1px 2px 3px #000000",
                "-2px -2px 4px #00ff00, 0 0 1em #0000ff" },
            ["opacity"] = new[] { "0", "0.5", "1" },
            ["overflow"] = new[] { "visible", "hidden", "scroll", "auto" },
            ["cursor"] = new[] { "default", "pointer", "text", "move", "grab", "grabbing", "not-allowed", "wait",
                "crosshair", "ew-resize", "ns-resize", "help" },
            ["fontFamily"] = new[] { "Inter", "\"Helvetica Neue\", Arial, sans-serif", "serif" },
            ["fontSize"] = new[] { "12px", "1.5em", "120%", "2rem", "3vw" },
            ["fontWeight"] = new[] { "normal", "bold", "100", "600", "900" },
            ["lineHeight"] = new[] { "1.6", "24px", "150%", "1.5em", "0" },
            ["letterSpacing"] = new[] { "0.5px", "-1px", "0.1em", "0" },
            ["textAlign"] = new[] { "left", "right", "center", "justify", "start", "end" },
            ["color"] = new[] { "#EDEDF2", "rgba(255, 255, 255, 0.5)", "red", "transparent", "currentColor" },
            ["ellipsis"] = new[] { "true", "false" },
            ["outline"] = new[] { "2px #4CC2FF", "3px dashed #ff0000 offset 2px", "none",
                "1px solid #000000 offset -1px" },
            ["transition"] = new[] { "background 140ms ease-out", "color 200ms",
                "opacity 1s linear 50ms, border-color 100ms cubic-bezier(0.1, 0.2, 0.3, 0.4)",
                "all 0.3s steps(4, end)" },
        }.ToImmutableSortedDictionary(StringComparer.Ordinal);

    /// <summary>Values valid in MOSS and on the web that have no equal native meaning yet, with their diagnostic.
    /// </summary>
    public static readonly ImmutableArray<(string Property, string Value, string Code)> NATIVE_REJECTED =
        ImmutableArray.Create(
            ("align", "baseline", "LF1204"),
            ("alignSelf", "baseline", "LF1204"),
            ("radius", "50%", "LF1204"),
            ("background", "linear-gradient(90deg, #ff0000 2em, #0000ff)", "LF1204"),
            ("transform", "rotate(45deg)", "LF1201"),
            ("filter", "blur(2px)", "LF1201"),
            ("backdropFilter", "blur(4px)", "LF1201"),
            ("mixBlendMode", "multiply", "LF1201"),
            ("animation", "fade 1s", "LF1201"),
            ("grid", "repeat(2, 1fr)", "LF1201"),
            ("position", "absolute", "LF1201"));

    public static TheoryData<string, string> Samples()
    {
        TheoryData<string, string> data = new TheoryData<string, string>();
        foreach ((string property, string[] values) in SAMPLES)
        {
            foreach (string value in values)
            {
                data.Add(property, value);
            }
        }

        return data;
    }

    [Theory]
    [MemberData(nameof(Samples))]
    public void TheEmittedCssAndTheNativeStyleMeanTheSame(string property, string value)
    {
        string moss = $"style s {{ {PropertyRegistry.Find(property)!.MossName}: {value} }}";

        AssertSameMeaning(moss, "s", WIDTH, NativeStates.None);
    }

    [Theory]
    [InlineData("direction: row-reverse; justify: start", 1000, NativeStates.None)]
    [InlineData("direction: row-reverse; justify: end", 1000, NativeStates.None)]
    [InlineData("direction: column-reverse; justify: start", 1000, NativeStates.None)]
    [InlineData("direction: column-reverse; justify: end", 1000, NativeStates.None)]
    [InlineData("wrap: wrap-reverse; align: start", 1000, NativeStates.None)]
    [InlineData("wrap: wrap-reverse; align: end", 1000, NativeStates.None)]
    [InlineData("font-size: 20px; padding: 1em; line-height: 150%; letter-spacing: 0.1em; width: 2ch", 1000,
        NativeStates.None)]
    [InlineData("font-size: 2em; line-height: 1.5em; radius: 0.5em; shadow: 1em 1em 1em #000000", 1000,
        NativeStates.None)]
    [InlineData("color: #ff0000; background: currentColor", 1000, NativeStates.None)]
    [InlineData("overflow: scroll; ellipsis: true", 1000, NativeStates.None)]
    [InlineData("ellipsis: true; :hover { overflow: visible }", 1000, NativeStates.Hover)]
    [InlineData("overflow: auto; :hover { ellipsis: true }", 1000, NativeStates.Hover)]
    [InlineData("outline: 2px #ff0000 offset 3px; :hover { outline: 1px dotted #00ff00 }", 1000, NativeStates.Hover)]
    [InlineData("border: 2px solid #ff0000; :hover { border: none }", 1000, NativeStates.Hover)]
    [InlineData("max-width: 100px; @medium { max-width: auto }", 1000, NativeStates.None)]
    [InlineData("padding: 4px; :hover { padding: 8px } :disabled { padding: 1px } @medium { :hover { padding: 16px } }",
        1000, NativeStates.Hover | NativeStates.Disabled)]
    [InlineData("padding: 4px; :hover { padding: 8px } :disabled { padding: 1px } @medium { :hover { padding: 16px } }",
        500, NativeStates.Hover | NativeStates.Disabled)]
    [InlineData("gap: 1em; font-size: 10px; @wide { font-size: 20px }", 1300, NativeStates.None)]
    public void InteractingDeclarationsMeanTheSame(string body, double width, NativeStates states)
    {
        AssertSameMeaning($"style s {{ {body} }}", "s", width, states);
    }

    [Fact]
    public void SharedAtomsKeepRegistryPrecedenceWhateverStyleRegisteredThemFirst()
    {
        // `a` registers `overflow:hidden` from `overflow` before `b` reuses it from `ellipsis`: in `b`, ellipsis
        // (later in the registry) must still win over `overflow: visible`, on the web as natively.
        const string moss = "style a { overflow: hidden }\nstyle b { overflow: visible; ellipsis: true }\n" +
            "style c { ellipsis: true; overflow: scroll }";

        AssertSameMeaning(moss, "b", WIDTH, NativeStates.None);
        AssertSameMeaning(moss, "c", WIDTH, NativeStates.None);
    }

    [Fact]
    public void EveryRegistryPropertyHasSamplesOrIsDeclaredWebOnly()
    {
        string[] webOnly = NATIVE_REJECTED.Where(item => item.Code == "LF1201").Select(item => item.Property)
            .Order(StringComparer.Ordinal).ToArray();

        Assert.Equal(PropertyRegistry.All.Where(p => p.NativeSupported).Select(p => p.Name)
            .Order(StringComparer.Ordinal), SAMPLES.Keys);
        Assert.Equal(PropertyRegistry.All.Where(p => !p.NativeSupported).Select(p => p.Name)
            .Order(StringComparer.Ordinal), webOnly);
        Assert.All(PropertyRegistry.All.Where(p => p.ValueKind == StyleValueKind.Keyword && p.NativeSupported),
            p => Assert.Equal(p.Keywords.Where(keyword => keyword != "baseline").Order(StringComparer.Ordinal),
                SAMPLES[p.Name].Order(StringComparer.Ordinal)));
    }

    [Fact]
    public void EverySampleCompilesAndEveryEmittedCssPropertyIsInterpreted()
    {
        HashSet<string> interpreted = new HashSet<string>(StringComparer.Ordinal)
        {
            "display", "flex-direction", "flex-wrap", "gap", "padding", "margin", "justify-content", "align-items",
            "align-self", "flex-grow", "flex-shrink", "flex-basis", "width", "height", "min-width", "max-width",
            "min-height", "max-height", "background", "border", "border-radius", "box-shadow", "opacity", "overflow",
            "cursor", "font-family", "font-size", "font-weight", "line-height", "letter-spacing", "text-align",
            "color", "text-overflow", "white-space", "outline", "outline-offset", "transition",
        };
        foreach ((string property, string[] values) in SAMPLES)
        {
            foreach (string value in values)
            {
                MossCompilation compilation = Compile($"style s {{ {PropertyRegistry.Find(property)!.MossName}: " +
                    $"{value} }}");
                Assert.All(CssOracle.ParseAtoms(AtomicCssEmitter.Emit(compilation.Styles).Css),
                    rule => Assert.Contains(rule.Property, interpreted));
            }
        }
    }

    public static TheoryData<string, string, string> Rejected()
    {
        TheoryData<string, string, string> data = new TheoryData<string, string, string>();
        foreach ((string property, string value, string code) in NATIVE_REJECTED)
        {
            data.Add(property, value, code);
        }

        return data;
    }

    [Theory]
    [MemberData(nameof(Rejected))]
    public void ValuesWithoutANativeMeaningAreDiagnosedNeverDropped(string property, string value, string code)
    {
        string moss = $"@keyframes fade {{ from {{ opacity: 0 }} to {{ opacity: 1 }} }}\n" +
            $"style s {{ {PropertyRegistry.Find(property)!.MossName}: {value} }}";
        MossCompilation compilation = Compile(moss);

        NativeStyleResult result = NativeStyleResolver.ResolveStyle(compilation.Styles, "s",
            new NativeViewport(WIDTH, CssOracle.VIEWPORT_HEIGHT), options: CssOracle.METRICS);

        Assert.Null(result.Style);
        LfDiagnostic diagnostic = Assert.Single(result.Diagnostics);
        Assert.Equal(code, diagnostic.Code);
        Assert.Equal(2, diagnostic.Location.Line);
        Assert.NotEmpty(AtomicCssEmitter.Emit(compilation.Styles).ClassesFor("s"));
    }

    [Fact]
    public void RandomSheetsCascadeAlikeOnBothTargets()
    {
        // Seeded, so deterministic: sheets of several styles sharing atoms, with states and breakpoints, checked at
        // widths around every breakpoint boundary and under every state combination the draw picks.
        Random random = new Random(20261122);
        string[] properties = SAMPLES.Keys.ToArray();
        string[] states = { "hover", "focus", "active", "disabled" };
        string[] breakpoints = { "compact", "medium", "wide" };
        double[] widths = { 0, 320, 767, 768, 1000, 1199, 1200, 1920 };
        int checkedStyles = 0;
        for (int sheet = 0; sheet < 60; sheet++)
        {
            StringBuilder moss = new StringBuilder();
            for (int style = 0; style < 5; style++)
            {
                moss.Append("style s").Append(style).Append(" {\n").Append(Block(random, properties, 1, 5));
                if (random.Next(2) == 0)
                {
                    moss.Append(':').Append(states[random.Next(states.Length)]).Append(" {\n")
                        .Append(Block(random, properties, 1, 3)).Append("}\n");
                }

                if (random.Next(2) == 0)
                {
                    moss.Append('@').Append(breakpoints[random.Next(breakpoints.Length)]).Append(" {\n")
                        .Append(Block(random, properties, 1, 3));
                    if (random.Next(2) == 0)
                    {
                        moss.Append(':').Append(states[random.Next(states.Length)]).Append(" {\n")
                            .Append(Block(random, properties, 1, 3)).Append("}\n");
                    }

                    moss.Append("}\n");
                }

                moss.Append("}\n");
            }

            for (int style = 0; style < 5; style++)
            {
                for (int draw = 0; draw < 3; draw++)
                {
                    AssertSameMeaning(moss.ToString(), "s" + style, widths[random.Next(widths.Length)],
                        (NativeStates)random.Next(16));
                    checkedStyles++;
                }
            }
        }

        Assert.Equal(900, checkedStyles);
    }

    [Fact]
    public void OnlyOverflowIsWrittenByTwoRegistryProperties()
    {
        // The native resolver applies declarations per registry property; CSS cascades per CSS property. They agree
        // because each CSS property comes from one registry property, except `overflow` (overflow and ellipsis),
        // whose order the emitter and the resolver both fix by registry order.
        Dictionary<string, HashSet<string>> writers = new Dictionary<string, HashSet<string>>(StringComparer.Ordinal);
        foreach ((string property, string[] values) in SAMPLES)
        {
            foreach (string value in values)
            {
                MossCompilation compilation = Compile($"style s {{ {PropertyRegistry.Find(property)!.MossName}: " +
                    $"{value} }}");
                foreach (CssOracle.Rule rule in CssOracle.ParseAtoms(AtomicCssEmitter.Emit(compilation.Styles).Css))
                {
                    if (!writers.TryGetValue(rule.Property, out HashSet<string>? names))
                    {
                        writers[rule.Property] = names = new HashSet<string>(StringComparer.Ordinal);
                    }

                    names.Add(property);
                }
            }
        }

        KeyValuePair<string, HashSet<string>> shared = Assert.Single(writers, pair => pair.Value.Count > 1);
        Assert.Equal("overflow", shared.Key);
        Assert.Equal(new[] { "ellipsis", "overflow" }, shared.Value.Order(StringComparer.Ordinal));
    }

    private static string Block(Random random, string[] properties, int minimum, int maximum)
    {
        StringBuilder block = new StringBuilder();
        foreach (string property in properties.OrderBy(_ => random.Next()).Take(random.Next(minimum, maximum + 1)))
        {
            string[] values = SAMPLES[property];
            block.Append(PropertyRegistry.Find(property)!.MossName).Append(": ")
                .Append(values[random.Next(values.Length)]).Append('\n');
        }

        return block.ToString();
    }

    private static void AssertSameMeaning(string moss, string style, double width, NativeStates states)
    {
        MossCompilation compilation = Compile(moss);
        CssEmission css = AtomicCssEmitter.Emit(compilation.Styles);
        Dictionary<string, string> winners = CssOracle.Cascade(CssOracle.ParseAtoms(css.Css),
            css.ClassesFor(style), width, states);
        SortedDictionary<string, string> web = CssOracle.ComputeBox(winners, width);

        NativeStyleResult native = NativeStyleResolver.ResolveStyle(compilation.Styles, style,
            new NativeViewport(width, CssOracle.VIEWPORT_HEIGHT), states, CssOracle.METRICS);

        Assert.True(native.IsSuccess, string.Join("\n", native.Diagnostics));
        SortedDictionary<string, string> projected = CssOracle.Project(native.Style!);
        Assert.Equal(web.Keys, projected.Keys);
        string[] differences = web.Keys.Where(key => web[key] != projected[key])
            .Select(key => $"{key}: web `{web[key]}`, native `{projected[key]}`").ToArray();
        Assert.True(differences.Length == 0,
            $"style {style} at {width}px, states {states}:\n{string.Join("\n", differences)}\n--- moss\n{moss}");
    }

    private static MossCompilation Compile(string moss)
    {
        MossCompilation compilation = MossCompiler.Compile(moss, "sample.moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics) + "\n" + moss);
        return compilation;
    }
}
