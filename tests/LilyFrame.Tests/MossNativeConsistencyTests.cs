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
                "linear-gradient(0.25turn, #000000, #ffffff 0, #ff0000)", "#ff000080", "none",
                "linear-gradient(90deg, currentColor 50%, transparent 50%)",
                "linear-gradient(180deg, red, navy 40%, currentColor)" },
            ["border"] = new[] { "1px #ffffff", "2px dashed #ff000080", "none", "0.5em dotted #00ff00",
                "3px double rgba(0, 0, 0, 0.25)", "1px none #ffffff", "0", "2px solid transparent",
                "1.5px solid currentColor", "1px red" },
            ["radius"] = new[] { "4px", "4px 8px", "1px 2px 3px 4px", "1em", "0", "1px 2px 3px" },
            ["shadow"] = new[] { "none", "0 2px 8px #00000040", "inset 1px 1px #ff0000", "0 1px 2px 3px #000000",
                "-2px -2px 4px #00ff00, 0 0 1em #0000ff" },
            ["opacity"] = new[] { "0", "0.5", "1" },
            ["overflow"] = new[] { "visible", "hidden", "scroll", "auto" },
            ["cursor"] = new[] { "default", "pointer", "text", "move", "grab", "grabbing", "not-allowed", "wait",
                "crosshair", "ew-resize", "ns-resize", "help", "auto" },
            ["fontFamily"] = new[] { "Inter", "\"Helvetica Neue\", Arial, sans-serif", "serif" },
            ["fontSize"] = new[] { "12px", "1.5em", "120%", "2rem", "3vw" },
            ["fontWeight"] = new[] { "normal", "bold", "100", "600", "900", "1", "550", "650", "1000" },
            ["lineHeight"] = new[] { "1.6", "24px", "150%", "1.5em", "0", "normal" },
            ["letterSpacing"] = new[] { "0.5px", "-1px", "0.1em", "0" },
            ["textAlign"] = new[] { "left", "right", "center", "justify", "start", "end" },
            ["color"] = new[] { "#EDEDF2", "rgba(255, 255, 255, 0.5)", "red", "transparent", "currentColor" },
            ["ellipsis"] = new[] { "true", "false" },
            ["outline"] = new[] { "2px #4CC2FF", "3px dashed #ff0000 offset 2px", "none",
                "1px solid #000000 offset -1px", "0", "2px solid currentColor offset 1px", "1px dotted teal" },
            ["transition"] = new[] { "background 140ms ease-out", "color 200ms",
                "opacity 1s linear 50ms, border-color 100ms cubic-bezier(0.1, 0.2, 0.3, 0.4)",
                "all 0.3s steps(4, end)", "none", "left 0.14s ease-out, top 0.14s ease-out, width 0.14s ease-out" },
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
            ("position", "absolute", "LF1201"),
            // The web-only parts and properties: one sample each, reported as a whole.
            ("flex", "1 1 0", "LF1201"),
            ("font", "600 13px 1.4 Inter, sans-serif", "LF1201"),
            ("rowGap", "2px", "LF1201"),
            ("columnGap", "1em", "LF1201"),
            ("paddingTop", "4px", "LF1201"),
            ("paddingRight", "10px", "LF1201"),
            ("paddingBottom", "7px", "LF1201"),
            ("paddingLeft", "18px", "LF1201"),
            ("marginTop", "2px", "LF1201"),
            ("marginRight", "-6px", "LF1201"),
            ("marginBottom", "12px", "LF1201"),
            ("marginLeft", "auto", "LF1201"),
            ("borderWidth", "1px 2px", "LF1201"),
            ("borderStyle", "dashed", "LF1201"),
            ("borderColor", "#ff0000 currentColor", "LF1201"),
            ("borderTop", "1px solid #cccccc", "LF1201"),
            ("borderRight", "1px solid #cccccc", "LF1201"),
            ("borderBottom", "0", "LF1201"),
            ("borderLeft", "1.5px dashed #00ff00", "LF1201"),
            ("borderTopWidth", "1px", "LF1201"),
            ("borderRightWidth", "1px", "LF1201"),
            ("borderBottomWidth", "2px", "LF1201"),
            ("borderLeftWidth", "1px", "LF1201"),
            ("borderCollapse", "collapse", "LF1201"),
            ("backgroundClip", "padding-box", "LF1201"),
            ("boxSizing", "border-box", "LF1201"),
            ("overflowX", "auto", "LF1201"),
            ("overflowY", "hidden", "LF1201"),
            ("whiteSpace", "nowrap", "LF1201"),
            ("textOverflow", "ellipsis", "LF1201"),
            ("textTransform", "uppercase", "LF1201"),
            ("fontStyle", "italic", "LF1201"),
            ("fontVariantNumeric", "tabular-nums", "LF1201"),
            ("wordBreak", "break-all", "LF1201"),
            ("overflowWrap", "anywhere", "LF1201"),
            ("verticalAlign", "1px", "LF1201"),
            ("outlineOffset", "-2px", "LF1201"),
            ("top", "calc(100% + 6px)", "LF1201"),
            ("right", "0", "LF1201"),
            ("bottom", "-3px", "LF1201"),
            ("left", "50%", "LF1201"),
            ("zIndex", "10", "LF1201"),
            ("transformOrigin", "0 0", "LF1201"),
            ("pointerEvents", "none", "LF1201"),
            ("userSelect", "none", "LF1201"),
            ("appRegion", "drag", "LF1201"),
            ("colorScheme", "light dark", "LF1201"),
            ("content", "\"\"", "LF1201"),
            ("lineClamp", "2", "LF1201"),
            ("listStyle", "none", "LF1201"),
            ("textDecoration", "underline", "LF1201"),
            ("textDecorationColor", "#3d63dd", "LF1201"),
            ("textUnderlineOffset", "2px", "LF1201"),
            ("textDecorationThickness", "6px", "LF1201"),
            ("fontFeatureSettings", "\"cv11\"", "LF1201"),
            ("clip", "rect(0 0 0 0)", "LF1201"),
            ("order", "-1", "LF1201"),
            ("textSizeAdjust", "100%", "LF1201"),
            ("fontSmoothing", "antialiased", "LF1201"),
            ("scrollPaddingTop", "48px", "LF1201"),
            ("fill", "none", "LF1201"),
            ("fillOpacity", "0.5", "LF1201"),
            ("stroke", "#185e3b", "LF1201"),
            ("strokeWidth", "1.5px", "LF1201"),
            ("strokeOpacity", "0.55", "LF1201"),
            ("strokeDasharray", "5 4", "LF1201"),
            ("paintOrder", "stroke", "LF1201"),
            // Keywords of native-supported properties the native renderer does not have yet.
            ("display", "inline-block", "LF1204"),
            ("display", "inline-flex", "LF1204"),
            ("display", "grid", "LF1204"),
            ("display", "inline", "LF1204"),
            ("display", "inline-grid", "LF1204"),
            ("display", "contents", "LF1204"),
            ("cursor", "none", "LF1204"),
            ("cursor", "context-menu", "LF1204"),
            ("cursor", "progress", "LF1204"),
            ("cursor", "cell", "LF1204"),
            ("cursor", "vertical-text", "LF1204"),
            ("cursor", "alias", "LF1204"),
            ("cursor", "copy", "LF1204"),
            ("cursor", "no-drop", "LF1204"),
            ("cursor", "e-resize", "LF1204"),
            ("cursor", "n-resize", "LF1204"),
            ("cursor", "ne-resize", "LF1204"),
            ("cursor", "nw-resize", "LF1204"),
            ("cursor", "s-resize", "LF1204"),
            ("cursor", "se-resize", "LF1204"),
            ("cursor", "sw-resize", "LF1204"),
            ("cursor", "w-resize", "LF1204"),
            ("cursor", "nesw-resize", "LF1204"),
            ("cursor", "nwse-resize", "LF1204"),
            ("cursor", "col-resize", "LF1204"),
            ("cursor", "row-resize", "LF1204"),
            ("cursor", "all-scroll", "LF1204"),
            ("cursor", "zoom-in", "LF1204"),
            ("cursor", "zoom-out", "LF1204"),
            ("width", "max-content", "LF1204"),
            ("height", "min-content", "LF1204"),
            ("minWidth", "fit-content", "LF1204"),
            ("maxWidth", "max-content", "LF1204"),
            ("minHeight", "min-content", "LF1204"),
            ("maxHeight", "fit-content", "LF1204"),
            ("basis", "max-content", "LF1204"),
            // Values the browser resolves at run time.
            ("color", "var(tint)", "LF1204"),
            ("background", "linear-gradient(135deg, var(ring-a), var(ring-b))", "LF1204"),
            ("border", "1px solid var(tint)", "LF1204"),
            ("shadow", "inset 3px 0 0 var(tint)", "LF1204"),
            ("padding", "0 calc(100vw - env(titlebar-area-x, 0px)) 0 calc(env(titlebar-area-x, 6px) - 6px)",
                "LF1204"),
            ("width", "calc(100% - 8px)", "LF1204"),
            ("fontFamily", "var(mono)", "LF1204"),
            ("fontSize", "inherit", "LF1204"),
            ("color", "inherit", "LF1204"),
            ("opacity", "initial", "LF1204"),
            ("transition", "unset", "LF1204"),
            ("outline", "2px solid var(text)", "LF1204"));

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
        // Every keyword is sampled (and so compared with the browser model), or declared without a native
        // equivalent in NATIVE_REJECTED (and so checked to be reported): `baseline`, the display types and cursors
        // the native renderer lacks.
        Assert.All(PropertyRegistry.All.Where(p => p.ValueKind == StyleValueKind.Keyword && p.NativeSupported),
            p => Assert.Equal(p.Keywords.Where(keyword => !NATIVE_REJECTED.Contains((p.Name, keyword, "LF1204")))
                    .Order(StringComparer.Ordinal),
                SAMPLES[p.Name].Order(StringComparer.Ordinal)));
        // The same for the extra keywords of the size properties: none is sampled, each is declared rejected.
        Assert.All(NativePropertyMap.ReportedKeywords, pair => Assert.All(pair.Value, keyword =>
        {
            Assert.Contains(keyword, PropertyRegistry.Find(pair.Key)!.Keywords);
            Assert.DoesNotContain(keyword, SAMPLES[pair.Key]);
        }));
        Assert.All(new[] { "basis", "width", "height", "minWidth", "maxWidth", "minHeight", "maxHeight" },
            name => Assert.Equal(PropertyRegistry.Find(name)!.Keywords.Order(StringComparer.Ordinal),
                NativePropertyMap.ReportedKeywords[name].Order(StringComparer.Ordinal)));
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

    /// <summary>
    /// CSS properties that inherit in browsers (CSS 2.1 property index, CSS Text 3/4, CSS Fonts 4, CSS UI 4), among
    /// those a MOSS property could emit. Written out here, independently of the registry flags it checks.
    /// </summary>
    private static readonly HashSet<string> CSS_INHERITED = new HashSet<string>(StringComparer.Ordinal)
    {
        "color", "cursor", "direction", "font", "font-family", "font-size", "font-style", "font-variant",
        "font-weight", "letter-spacing", "line-height", "list-style", "quotes", "text-align", "text-indent",
        "text-transform", "visibility", "white-space", "word-spacing", "word-break", "overflow-wrap", "hyphens",
        "tab-size", "text-shadow", "caret-color", "accent-color", "pointer-events", "font-variant-numeric",
        "color-scheme", "border-collapse", "text-underline-offset", "font-feature-settings", "text-size-adjust", "-webkit-text-size-adjust",
        "-webkit-font-smoothing",
        // SVG's presentation properties, inherited (SVG 2 §13.1, Fill and Stroke Properties; paint-order §13.6).
        "fill", "fill-opacity", "stroke", "stroke-width", "stroke-opacity", "stroke-dasharray", "paint-order",
    };

    [Fact]
    public void RegistryPropertiesInheritExactlyWhenTheirCssPropertiesDo()
    {
        // A registry property is inherited when every CSS property it emits inherits, and not when none does. The
        // one mixed property is ellipsis: overflow and text-overflow do not inherit, white-space does; the native
        // resolver inherits that longhand alone (NativeTextStyle.NoWrap), which the chains below check.
        // `InheritedInCss` is what CSS does; `Inherited` also promises a native meaning, so it is the same flag
        // for a native-supported property and is never set on a web-only one (the browser inherits by itself).
        Assert.All(PropertyRegistry.All, p => Assert.Equal(p.NativeSupported && p.InheritedInCss, p.Inherited));
        IEnumerable<(string Property, string Value)> samples = SAMPLES
            .Select(pair => (pair.Key, pair.Value[0]))
            .Concat(NATIVE_REJECTED.Where(item => item.Code == "LF1201").Select(item => (item.Property, item.Value)));
        List<string> mixed = new List<string>();
        foreach ((string property, string value) in samples)
        {
            string moss = "@keyframes fade { from { opacity: 0 } to { opacity: 1 } }\n" +
                $"style s {{ {PropertyRegistry.Find(property)!.MossName}: {value} }}";
            string[] css = CssOracle.ParseAtoms(AtomicCssEmitter.Emit(Compile(moss).Styles).Css)
                .Select(rule => rule.Property).Distinct().ToArray();
            int inherited = css.Count(CSS_INHERITED.Contains);
            if (inherited != 0 && inherited != css.Length)
            {
                mixed.Add(property);
                Assert.False(PropertyRegistry.Find(property)!.Inherited, property);
                Assert.False(PropertyRegistry.Find(property)!.InheritedInCss, property);
                continue;
            }

            Assert.True(PropertyRegistry.Find(property)!.InheritedInCss == (inherited != 0),
                $"`{property}` emits {string.Join(", ", css)}; registry InheritedInCss = " +
                PropertyRegistry.Find(property)!.InheritedInCss);
        }

        Assert.Equal(new[] { "ellipsis" }, mixed);
    }

    public static TheoryData<string> InheritedProperties()
    {
        TheoryData<string> data = new TheoryData<string>();
        foreach (string name in PropertyRegistry.InheritedNames.Append("ellipsis"))
        {
            data.Add(name);
        }

        return data;
    }

    [Theory]
    [MemberData(nameof(InheritedProperties))]
    public void ChainsInheritAlikeOnBothTargets(string focus)
    {
        // Seeded chains of four to six nested Boxes: the focus property is set, overridden or left alone at random
        // levels, under states and breakpoints, with font sizes changing on the way (em letter spacing, em line
        // heights) and other properties around it. Every level is compared with the browser model.
        Random random = new Random(focus.Aggregate(4242, (hash, character) => (hash * 31) + character));
        string[] others = SAMPLES.Keys.Where(name => name is not ("display" or "margin" or "fontSize") && name != focus)
            .ToArray();
        string[] states = { "hover", "focus", "active", "disabled" };
        string[] breakpoints = { "compact", "medium", "wide" };
        double[] widths = { 320, 767, 768, 1000, 1199, 1200 };
        int compared = 0;
        for (int chain = 0; chain < 40; chain++)
        {
            int depth = random.Next(4, 7);
            StringBuilder moss = new StringBuilder();
            for (int level = 0; level < depth; level++)
            {
                moss.Append("style l").Append(level).Append(" {\n");
                if (random.Next(2) == 0)
                {
                    moss.Append(Declaration(focus, random));
                }

                if (focus != "fontSize" && random.Next(3) == 0)
                {
                    moss.Append(Declaration("fontSize", random));
                }

                moss.Append(Block(random, others, 0, 2));
                if (random.Next(3) == 0)
                {
                    moss.Append(':').Append(states[random.Next(states.Length)]).Append(" {\n")
                        .Append(Declaration(focus, random)).Append("}\n");
                }

                if (random.Next(3) == 0)
                {
                    moss.Append('@').Append(breakpoints[random.Next(breakpoints.Length)]).Append(" {\n")
                        .Append(Declaration(focus, random)).Append("}\n");
                }

                moss.Append("}\n");
            }

            double width = widths[random.Next(widths.Length)];
            NativeStates[] levelStates = Enumerable.Range(0, depth).Select(_ => (NativeStates)random.Next(16))
                .ToArray();
            AssertChainMeansTheSame(moss.ToString(), depth, width, levelStates);
            compared += depth;
        }

        Assert.True(compared >= 160, compared.ToString(System.Globalization.CultureInfo.InvariantCulture));
    }

    private static string Declaration(string property, Random random)
    {
        string[] values = SAMPLES[property];
        return PropertyRegistry.Find(property)!.MossName + ": " + values[random.Next(values.Length)] + "\n";
    }

    private static void AssertChainMeansTheSame(string moss, int depth, double width, NativeStates[] states)
    {
        MossCompilation compilation = Compile(moss);
        CssEmission css = AtomicCssEmitter.Emit(compilation.Styles);
        List<CssOracle.Rule> rules = CssOracle.ParseAtoms(css.Css);
        List<SortedDictionary<string, string>> web = CssOracle.ComputeChain(Enumerable.Range(0, depth)
            .Select(level => (IReadOnlyDictionary<string, string>)CssOracle.Cascade(rules,
                css.ClassesFor("l" + level), width, states[level]))
            .ToList(), width);

        Model.Nodes.Node node = new Model.Nodes.Node(Model.Nodes.NodeKind.Box).WithStyles("l" + (depth - 1));
        for (int level = depth - 2; level >= 0; level--)
        {
            node = new Model.Nodes.Node(Model.Nodes.NodeKind.Box).WithStyles("l" + level).WithChildren(node);
        }

        NativeStyleTree tree = NativeStyleResolver.ResolveTree(compilation, node,
            new NativeViewport(width, CssOracle.VIEWPORT_HEIGHT), CssOracle.METRICS with
            {
                States = (_, path) => states[path.Count(character => character == '[')],
            });

        Assert.True(tree.IsSuccess, string.Join("\n", tree.Diagnostics) + "\n" + moss);
        NativeNode current = tree.Root!;
        for (int level = 0; level < depth; level++)
        {
            SortedDictionary<string, string> projected = CssOracle.Project(current.Style);
            string[] differences = web[level].Keys.Where(key => web[level][key] != projected[key])
                .Select(key => $"{key}: web `{web[level][key]}`, native `{projected[key]}`").ToArray();
            Assert.True(differences.Length == 0,
                $"level {level} at {width}px:\n{string.Join("\n", differences)}\n--- moss\n{moss}");
            current = level + 1 < depth ? current.Children.Single() : current;
        }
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
