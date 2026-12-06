using System.Text;
using System.Text.RegularExpressions;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;

namespace LilyFrame.Tests;

/// <summary>
/// Acceptance test of the property registry against a real, hand-written sheet: every declaration of the Scalpel
/// inspector's style sheet (<c>native/unbound-electron/tools/scalpel-window/v3/scalpel.css</c>, linked as a fixture)
/// has a typed MOSS form that compiles and emits. Selectors, pseudo-elements, at-rules and themes are not what is
/// tested: each declaration is compiled alone, as <c>style t { property: value }</c>.
/// <para>
/// The translation from CSS to MOSS is the small mechanical table of <see cref="ToMoss"/>:
/// </para>
/// <list type="number">
/// <item>The property keeps its CSS name, except the nine registry properties MOSS names differently
/// (<see cref="RENAMED"/>: <c>align-items</c> is <c>align</c>, <c>border-radius</c> is <c>radius</c>…).</item>
/// <item><c>-webkit-app-region</c> and <c>-webkit-user-select</c> are dropped: <c>app-region</c> and
/// <c>user-select</c> emit the prefixed declaration too.</item>
/// <item><c>var(--x)</c> is written <c>var(x)</c>.</item>
/// <item>In <c>font</c>, the slash between the size and the line height is a space (<c>13px/1.4</c> is
/// <c>13px 1.4</c>): in MOSS <c>/</c> divides.</item>
/// <item>In <c>font</c> and <c>font-family</c>, a family that starts with a hyphen is quoted
/// (<c>-apple-system</c> is <c>"-apple-system"</c>): a MOSS identifier cannot start with a hyphen. It is emitted
/// unquoted.</item>
/// </list>
/// Custom property definitions (<c>--x: …</c>) are skipped: they are the sheet's themes.
/// </summary>
public sealed partial class MossPropertyScalpelSheetTests
{
    private const string KEYFRAMES = "@keyframes pulse { 50% { opacity: 0.25 } }\n" +
        "@keyframes zone-in { from { opacity: 0 } to { opacity: 1 } }\n" +
        "@keyframes zone-out { from { opacity: 1 } to { opacity: 0 } }\n";

    /// <summary>CSS properties whose registry property has another MOSS name.</summary>
    private static readonly Dictionary<string, string> RENAMED = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["align-items"] = "align",
        ["flex-direction"] = "direction",
        ["flex-wrap"] = "wrap",
        ["flex-grow"] = "grow",
        ["flex-shrink"] = "shrink",
        ["justify-content"] = "justify",
        ["border-radius"] = "radius",
        ["box-shadow"] = "shadow",
        ["grid-template-columns"] = "grid",
    };

    [Fact]
    public void EveryDeclarationOfTheScalpelSheetCompilesAndEmits()
    {
        List<(string Property, string Value)> declarations = Declarations(ReadSheet());
        Dictionary<string, string?> verdicts = new Dictionary<string, string?>(StringComparer.Ordinal);
        List<string> failures = new List<string>();
        int compiled = 0;
        foreach ((string property, string value) in declarations)
        {
            string? moss = ToMoss(property, value);
            if (moss is null)
            {
                continue;
            }

            compiled++;
            if (!verdicts.TryGetValue(moss, out string? problem))
            {
                verdicts[moss] = problem = Problem(moss);
            }

            if (problem is not null)
            {
                failures.Add($"{property}: {value}\n    as `{moss}`\n    {problem}");
            }
        }

        // Collected, then asserted: one run lists every declaration that has no MOSS form yet.
        Assert.True(failures.Count == 0, $"{failures.Count} of {compiled} declarations do not compile " +
            $"({failures.Distinct().Count()} distinct):\n" + string.Join("\n", failures.Distinct()));
        // 1 482 when the gap report was written; the sheet has grown since. A lower count means the splitter lost
        // rules, not that the sheet shrank.
        Assert.True(compiled >= 1482, $"only {compiled} declarations were read from the sheet");
        Assert.True(verdicts.Count >= 480, $"only {verdicts.Count} distinct declarations were read");
    }

    [Fact]
    public void TheSplitterReadsRulesMediaBlocksKeyframesAndSkipsCustomProperties()
    {
        const string css = """
            /* a comment with { braces } and a: declaration; */
            :root { --bg: #fff; color-scheme: light }
            .a, .b > c { margin: 0 auto; content: "x;y{}" }
            @media (prefers-color-scheme: dark) { :root { --bg: #000 } .a { color: var(--bg) } }
            @keyframes pulse { 50% { opacity: 0.25; } }
            .top { padding: 0 calc(100vw - env(titlebar-area-x, 0px)); }
            """;

        Assert.Equal(new[]
        {
            ("--bg", "#fff"), ("color-scheme", "light"), ("margin", "0 auto"), ("content", "\"x;y{}\""),
            ("--bg", "#000"), ("color", "var(--bg)"), ("opacity", "0.25"),
            ("padding", "0 calc(100vw - env(titlebar-area-x, 0px))"),
        }, Declarations(css));
    }

    [Theory]
    [InlineData("align-items", "center", "align: center")]
    [InlineData("box-shadow", "0 0 0 2px var(--accent-soft)", "shadow: 0 0 0 2px var(accent-soft)")]
    [InlineData("color", "var(--tint)", "color: var(tint)")]
    [InlineData("font", "11.5px/1.45 var(--mono)", "font: 11.5px 1.45 var(mono)")]
    [InlineData("font", "13px/1.4 -apple-system, BlinkMacSystemFont, \"Segoe UI\", system-ui, sans-serif",
        "font: 13px 1.4 \"-apple-system\", BlinkMacSystemFont, \"Segoe UI\", system-ui, sans-serif")]
    [InlineData("margin", "0 -4px 0 -4px", "margin: 0 -4px 0 -4px")]
    [InlineData("padding", "0 calc(env(titlebar-area-x, 6px) - 6px)",
        "padding: 0 calc(env(titlebar-area-x, 6px) - 6px)")]
    [InlineData("-webkit-app-region", "drag", null)]
    [InlineData("-webkit-user-select", "none", null)]
    [InlineData("--tint", "#ff0000", null)]
    public void TheTranslationTableIsMechanical(string property, string value, string? moss)
    {
        Assert.Equal(moss, ToMoss(property, value));
    }

    /// <summary>
    /// One declaration per new property and per newly accepted value form, as the sheet writes it, with the exact
    /// CSS the atomic emitter writes for it.
    /// </summary>
    [Theory]
    // Properties missing from the registry.
    [InlineData("flex: none", "flex:none;")]
    [InlineData("flex: 1", "flex:1;")]
    [InlineData("flex: 1 1 0", "flex:1 1 0;")]
    [InlineData("flex: 0 0 150px", "flex:0 0 150px;")]
    [InlineData("flex: 0 1 auto", "flex:0 1 auto;")]
    [InlineData("white-space: nowrap", "white-space:nowrap;")]
    [InlineData("white-space: pre-wrap", "white-space:pre-wrap;")]
    [InlineData("border-color: var(--tint)", "border-color:var(--tint);")]
    [InlineData("border-color: rgba(255, 255, 255, 0.5)", "border-color:rgba(255, 255, 255, 0.5);")]
    [InlineData("font: 13px/1.4 -apple-system, BlinkMacSystemFont, \"Segoe UI\", system-ui, sans-serif",
        "font:13px/1.4 -apple-system, BlinkMacSystemFont, \"Segoe UI\", system-ui, sans-serif;")]
    [InlineData("font: 600 10.5px var(--mono)", "font:600 10.5px var(--mono);")]
    [InlineData("font: 500 10.5px/16px var(--mono)", "font:500 10.5px/16px var(--mono);")]
    [InlineData("font: inherit", "font:inherit;")]
    [InlineData("margin-left: auto", "margin-left:auto;")]
    [InlineData("margin-right: -6px", "margin-right:-6px;")]
    [InlineData("margin-top: 2px", "margin-top:2px;")]
    [InlineData("margin-bottom: 12px", "margin-bottom:12px;")]
    [InlineData("border-bottom: 1px solid var(--line)", "border-bottom:1px solid var(--line);")]
    [InlineData("border-bottom: 0", "border-bottom:0;")]
    [InlineData("border-left: 1.5px dashed var(--up)", "border-left:1.5px dashed var(--up);")]
    [InlineData("border-top: 1px solid var(--line-2)", "border-top:1px solid var(--line-2);")]
    [InlineData("border-right: 1px solid var(--panel)", "border-right:1px solid var(--panel);")]
    [InlineData("border-bottom-width: 2px", "border-bottom-width:2px;")]
    [InlineData("border-style: dashed", "border-style:dashed;")]
    [InlineData("text-overflow: ellipsis", "text-overflow:ellipsis;")]
    [InlineData("z-index: 10", "z-index:10;")]
    [InlineData("top: calc(100% + 6px)", "top:calc(100% + 6px);")]
    [InlineData("top: -3px", "top:-3px;")]
    [InlineData("right: 12px", "right:12px;")]
    [InlineData("bottom: auto", "bottom:auto;")]
    [InlineData("left: 50%", "left:50%;")]
    [InlineData("padding-top: 4px", "padding-top:4px;")]
    [InlineData("padding-right: 10px", "padding-right:10px;")]
    [InlineData("padding-bottom: 7px", "padding-bottom:7px;")]
    [InlineData("padding-left: 18px", "padding-left:18px;")]
    [InlineData("pointer-events: none", "pointer-events:none;")]
    [InlineData("app-region: drag", "-webkit-app-region:drag;app-region:drag;")]
    [InlineData("user-select: none", "-webkit-user-select:none;user-select:none;")]
    [InlineData("font-style: italic", "font-style:italic;")]
    [InlineData("text-transform: uppercase", "text-transform:uppercase;")]
    [InlineData("background-clip: padding-box", "background-clip:padding-box;")]
    [InlineData("box-sizing: border-box", "box-sizing:border-box;")]
    [InlineData("vertical-align: 1px", "vertical-align:1px;")]
    [InlineData("color-scheme: light", "color-scheme:light;")]
    [InlineData("content: \"\"", "content:\"\";")]
    [InlineData("word-break: break-all", "word-break:break-all;")]
    [InlineData("border-collapse: collapse", "border-collapse:collapse;")]
    [InlineData("font-variant-numeric: tabular-nums", "font-variant-numeric:tabular-nums;")]
    [InlineData("overflow-wrap: anywhere", "overflow-wrap:anywhere;")]
    [InlineData("overflow-x: auto", "overflow-x:auto;")]
    [InlineData("row-gap: 2px", "row-gap:2px;")]
    [InlineData("transform-origin: 0 0", "transform-origin:0 0;")]
    [InlineData("outline-offset: -2px", "outline-offset:-2px;")]
    // Values the registry's properties rejected.
    [InlineData("border: 0", "border:0;")]
    [InlineData("border: 2px solid transparent", "border:2px solid transparent;")]
    [InlineData("border: 1.5px solid currentColor", "border:1.5px solid currentColor;")]
    [InlineData("border: 1px solid var(--tint)", "border:1px solid var(--tint);")]
    [InlineData("background: none", "background:none;")]
    [InlineData("background: linear-gradient(90deg, currentColor 50%, transparent 50%)",
        "background:linear-gradient(90deg, currentColor 50%, transparent 50%);")]
    [InlineData("background: linear-gradient(135deg, var(--ring-a), var(--ring-b))",
        "background:linear-gradient(135deg, var(--ring-a), var(--ring-b));")]
    [InlineData("display: inline-block", "display:inline-block;")]
    [InlineData("display: grid", "display:grid;")]
    [InlineData("display: inline-flex", "display:inline-flex;")]
    [InlineData("transition: none", "transition:none;")]
    [InlineData("transition: left 0.14s ease-out, top 0.14s ease-out, width 0.14s ease-out, height 0.14s ease-out",
        "transition:left 140ms ease-out, top 140ms ease-out, width 140ms ease-out, height 140ms ease-out;")]
    [InlineData("font-weight: 650", "font-weight:650;")]
    [InlineData("font-weight: 550", "font-weight:550;")]
    [InlineData("cursor: col-resize", "cursor:col-resize;")]
    [InlineData("cursor: row-resize", "cursor:row-resize;")]
    [InlineData("color: inherit", "color:inherit;")]
    [InlineData("color: var(--tint)", "color:var(--tint);")]
    [InlineData("box-shadow: inset 3px 0 0 var(--tint)", "box-shadow:inset 3px 0 0 var(--tint);")]
    [InlineData("box-shadow: 0 0 0 4px var(--drop-edge), 0 10px 30px var(--ring-shadow)",
        "box-shadow:0 0 0 4px var(--drop-edge), 0 10px 30px var(--ring-shadow);")]
    [InlineData("padding: 0 calc(100vw - env(titlebar-area-x, 0px) - env(titlebar-area-width, 100vw)) 0 " +
        "calc(env(titlebar-area-x, 6px) - 6px)",
        "padding:0 calc(100vw - env(titlebar-area-x, 0px) - env(titlebar-area-width, 100vw)) 0 " +
        "calc(env(titlebar-area-x, 6px) - 6px);")]
    [InlineData("min-height: calc(3 * 12px * 1.35 + 2px)", "min-height:50.6px;")]
    [InlineData("width: max-content", "width:max-content;")]
    [InlineData("animation: none", "animation:none;")]
    [InlineData("outline: 2px solid var(--text)", "outline:2px solid var(--text);")]
    [InlineData("font-family: var(--mono)", "font-family:var(--mono);")]
    public void RepresentativeDeclarationsEmitTheSameCss(string cssDeclaration, string emitted)
    {
        (string property, string value) = Assert.Single(Declarations(".x { " + cssDeclaration + " }"));
        string moss = ToMoss(property, value) ?? throw new InvalidOperationException("dropped by the table");

        MossCompilation compilation = MossCompiler.Compile(KEYFRAMES + "style t { " + moss + " }", "scalpel.moss");
        Assert.DoesNotContain(compilation.Diagnostics, diagnostic => diagnostic.IsError);
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(emission.IsSuccess, string.Join("\n", emission.Diagnostics));

        Assert.Equal(emitted, ClassRules(emission));
    }

    [Fact]
    public void TheFormatterKeepsRunTimeValues()
    {
        // The formatter prints values from the syntax tree: var(), env() and calc() must come back unchanged in
        // meaning, and formatting must be idempotent.
        const string source = "style t {\n" +
            "    color: var(tint)\n" +
            "    background: linear-gradient(135deg, var(ring-a), var(ring-b, #ffffff))\n" +
            "    border: 1px solid var(line)\n" +
            "    top: calc(100% + 6px)\n" +
            "    width: calc((100% - 2 * var(gutter)) / 3)\n" +
            "    padding: 0 calc(100vw - env(titlebar-area-x, 0px) - env(titlebar-area-width, 100vw)) 0 " +
            "calc(env(titlebar-area-x, 6px) - 6px)\n" +
            "    font: 600 10.5px 16px var(mono)\n" +
            "    margin-left: inherit\n" +
            "}\n";

        string formatted = MossFormatter.Format(source);

        Assert.Equal(formatted, MossFormatter.Format(formatted));
        Assert.Equal(ClassRules(AtomicCssEmitter.Emit(MossCompiler.Compile(source).Styles)),
            ClassRules(AtomicCssEmitter.Emit(MossCompiler.Compile(formatted).Styles)));
        Assert.Contains("width:calc((100% - 2 * var(--gutter)) / 3);",
            ClassRules(AtomicCssEmitter.Emit(MossCompiler.Compile(formatted).Styles)), StringComparison.Ordinal);
    }

    /// <summary>The first error of compiling and emitting one declaration alone, or null.</summary>
    private static string? Problem(string moss)
    {
        MossCompilation compilation = MossCompiler.Compile(KEYFRAMES + "style t { " + moss + " }", "scalpel.moss");
        LfDiagnostic? error = compilation.Diagnostics.FirstOrDefault(diagnostic => diagnostic.IsError);
        if (error is not null)
        {
            return $"{error.Code}: {error.Message} ({error.Help})";
        }

        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        error = emission.Diagnostics.FirstOrDefault(diagnostic => diagnostic.IsError);
        if (error is not null)
        {
            return $"emission {error.Code}: {error.Message}";
        }

        return emission.ClassesFor("t").IsEmpty ? "the style emitted no class" : null;
    }

    /// <summary>The declarations of the class rules of an emission, in sheet order: <c>a:b;c:d;</c>.</summary>
    private static string ClassRules(CssEmission emission) =>
        string.Concat(ClassRule().Matches(emission.Css).Select(match => match.Groups[1].Value));

    /// <summary>One CSS declaration as a MOSS declaration, or null when the table drops it.</summary>
    private static string? ToMoss(string property, string value)
    {
        if (property.StartsWith("--", StringComparison.Ordinal)
            || property is "-webkit-app-region" or "-webkit-user-select")
        {
            return null;
        }

        string moss = CssVariable().Replace(value, "var(");
        if (property == "font")
        {
            moss = FontSlash().Replace(moss, " ", 1);
        }

        if (property is "font" or "font-family")
        {
            moss = HyphenFamily().Replace(moss, "\"$0\"");
        }

        return RENAMED.GetValueOrDefault(property, property) + ": " + moss;
    }

    /// <summary>
    /// A small, tolerant CSS splitter: comments removed, strings respected, every block that holds declarations
    /// read (rules inside <c>@media</c>, keyframes), preludes ignored.
    /// </summary>
    private static List<(string Property, string Value)> Declarations(string css)
    {
        List<(string, string)> declarations = new List<(string, string)>();
        StringBuilder text = new StringBuilder();
        char quote = '\0';
        foreach (char character in Comment().Replace(css, ""))
        {
            if (quote != '\0')
            {
                text.Append(character);
                quote = character == quote ? '\0' : quote;
            }
            else if (character is '"' or '\'')
            {
                text.Append(character);
                quote = character;
            }
            else if (character == '{')
            {
                // What precedes an opening brace is a selector or an at-rule prelude.
                text.Clear();
            }
            else if (character == '}')
            {
                declarations.AddRange(SplitBlock(text.ToString()));
                text.Clear();
            }
            else
            {
                text.Append(character);
            }
        }

        return declarations;
    }

    private static IEnumerable<(string, string)> SplitBlock(string block)
    {
        StringBuilder current = new StringBuilder();
        int depth = 0;
        char quote = '\0';
        foreach (char character in block + ";")
        {
            if (quote != '\0')
            {
                quote = character == quote ? '\0' : quote;
            }
            else if (character is '"' or '\'')
            {
                quote = character;
            }
            else if (character is '(' or ')')
            {
                depth += character == '(' ? 1 : -1;
            }
            else if (character == ';' && depth == 0)
            {
                string declaration = current.ToString().Trim();
                current.Clear();
                int colon = declaration.IndexOf(':', StringComparison.Ordinal);
                if (colon > 0)
                {
                    yield return (declaration[..colon].Trim(),
                        Spaces().Replace(declaration[(colon + 1)..].Trim(), " "));
                }

                continue;
            }

            current.Append(character);
        }
    }

    private static string ReadSheet() =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures", "scalpel-v3.css"));

    [GeneratedRegex(@"/\*.*?\*/", RegexOptions.Singleline)]
    private static partial Regex Comment();

    [GeneratedRegex(@"\s+")]
    private static partial Regex Spaces();

    [GeneratedRegex(@"var\(\s*--")]
    private static partial Regex CssVariable();

    [GeneratedRegex(@"/")]
    private static partial Regex FontSlash();

    // A hyphen that starts a word (not one inside a name, a number or a string) and the name that follows.
    [GeneratedRegex(@"(?<![\w""-])-[A-Za-z][\w-]*")]
    private static partial Regex HyphenFamily();

    [GeneratedRegex(@"\.lf-[0-9a-z]+\{([^{}]*)\}")]
    private static partial Regex ClassRule();
}
