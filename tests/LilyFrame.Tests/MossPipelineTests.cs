using System.Text.Json;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Syntax;

namespace LilyFrame.Tests;

public sealed class MossPipelineTests
{
    private const string VALID_SOURCE = """
        tokens { space.md: 16px; ease: 140ms ease-out }
        breakpoints { compact: 0px; medium: 768px }
        style base { padding: space.md; color: #EDEDF2; transition: background ease }
        style card extends base {
            padding: 8px 12px
            :hover { background: rgba(20, 30, 40, 0.5) }
            @medium { gap: 1rem; :focus { opacity: 0.9 } }
        }
        style grid {
            grid: repeat(3, minmax(0, 1fr))
            position: relative
            transform: translateX(1px) rotate(45deg)
            filter: blur(2px) brightness(80%)
        }
        @keyframes fade { from { opacity: 0 } to { opacity: 1 } }
        """;

    [Fact]
    public void EventSiteFixtureParsesAndResolves()
    {
        string path = Path.Combine(AppContext.BaseDirectory, "Fixtures", "event-site.moss");
        string source = File.ReadAllText(path);

        MossCompilation compilation = MossCompiler.Compile(source, path);

        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        Assert.Equal(24, compilation.Styles.Styles.Length);
        Assert.NotEmpty(compilation.Styles.Tokens);
        Assert.NotEmpty(compilation.Styles.Breakpoints);
        Assert.Equal("#0e0e11", compilation.Styles.FindStyle("page")!.ValueText("background"));
        string formatted = MossFormatter.Format(source);
        Assert.Equal(formatted, MossFormatter.Format(formatted));
        Assert.NotEmpty(AtomicCssEmitter.Emit(compilation.Styles).Css);
    }

    [Fact]
    public void ParserKeepsTokensAndRecoversAfterMalformedDeclaration()
    {
        SourceText source = new SourceText("style bad { opacity: ; width: 10px }\nstyle good { opacity: 1 }");
        DiagnosticBag diagnostics = new DiagnosticBag(source);

        MossFile parsed = MossParser.Parse(source, diagnostics);

        Assert.Contains(diagnostics.Items, item => item.Code == "LF1012");
        SourceText tokenSource = new SourceText("style opacity: 1");
        Assert.Equal(new[] { "Identifier", "Identifier", "Colon", "Number" },
            MossLexer.Lex(tokenSource, new DiagnosticBag(tokenSource)).Take(4)
                .Select(token => token.Kind.ToString()));
        Assert.Contains(parsed.Items.OfType<StyleNode>(), style => style.Name == "good");
    }

    [Fact]
    public void FormatterIsIdempotentAndRetainsComments()
    {
        string source = "// title\nstyle card{padding:8px  12px;\n:focus{color:#ABC}}\n";

        string formatted = MossFormatter.Format(source);

        Assert.Contains("// title", formatted, StringComparison.Ordinal);
        Assert.Equal(formatted, MossFormatter.Format(formatted));
    }

    [Fact]
    public void ResolutionFlattensExtendsAndKeepsConditionsSeparate()
    {
        MossCompilation compilation = MossCompiler.Compile(VALID_SOURCE);
        ResolvedStyle child = compilation.Styles.FindStyle("card")!;

        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        Assert.Equal("8px 12px", child.ValueText("padding"));
        Assert.Equal("#ededf2", child.ValueText("color"));
        Assert.Equal("rgba(20, 30, 40, 0.5)", child.ValueText("background",
            new StyleCondition(null, StyleState.Hover)));
        Assert.Equal("1rem", child.ValueText("gap", new StyleCondition("medium", null)));
        Assert.Equal("0.9", child.ValueText("opacity", new StyleCondition("medium", StyleState.Focus)));
        Assert.Equal("repeat(3, minmax(0, 1fr))", compilation.Styles.FindStyle("grid")!.ValueText("grid"));
        Assert.Equal("relative", compilation.Styles.FindStyle("grid")!.ValueText("position"));
        Assert.Equal("translateX(1px) rotate(45deg)",
            compilation.Styles.FindStyle("grid")!.ValueText("transform"));
        Assert.Equal("blur(2px) brightness(80%)", compilation.Styles.FindStyle("grid")!.ValueText("filter"));
        Assert.Equal("0", compilation.Styles.FindKeyframes("fade")!.Frames[0].Offsets[0].ToString());
    }

    [Fact]
    public void AtomicEmissionIsStableAndMapsStylesToAtomicClasses()
    {
        MossCompilation compilation = MossCompiler.Compile(VALID_SOURCE);
        CssEmission first = AtomicCssEmitter.Emit(compilation.Styles);
        CssEmission second = AtomicCssEmitter.Emit(compilation.Styles);

        Assert.Equal(first.Css, second.Css);
        Assert.Equal(first.ClassesFor("card").ToArray(), second.ClassesFor("card").ToArray());
        Assert.NotEmpty(first.ClassesFor("card"));
        Assert.Contains(":root{", first.Css, StringComparison.Ordinal);
        Assert.Contains("--lf-space-md:16px;", first.Css, StringComparison.Ordinal);
        Assert.Contains("--lf-ease:140ms ease-out;", first.Css, StringComparison.Ordinal);
        Assert.Contains("@media (min-width: 768px)", first.Css, StringComparison.Ordinal);
        Assert.Contains(":hover", first.Css, StringComparison.Ordinal);
        Assert.Contains("@keyframes lf-kf-fade", first.Css, StringComparison.Ordinal);
    }

    [Fact]
    public void DiagnosticsHaveHumanAndVersionedJsonForms()
    {
        MossCompilation compilation = MossCompiler.Compile("style x { opacity: red }", "page.moss");
        LfDiagnostic diagnostic = Assert.Single(compilation.Diagnostics);

        string rendered = LfDiagnosticRenderer.Render(diagnostic, compilation.Syntax.Source);
        using JsonDocument json = JsonDocument.Parse(LfDiagnosticJson.Serialize(compilation.Diagnostics));

        Assert.Contains("error[LF1102]", rendered, StringComparison.Ordinal);
        Assert.Contains("help:", rendered, StringComparison.Ordinal);
        Assert.Equal(LfDiagnosticJson.FORMAT_VERSION, json.RootElement.GetProperty("version").GetInt32());
        Assert.Equal("LF1102", json.RootElement.GetProperty("diagnostics")[0].GetProperty("code").GetString());
        Assert.Equal("page.moss", json.RootElement.GetProperty("diagnostics")[0].GetProperty("location")
            .GetProperty("file").GetString());
    }

    [Fact]
    public void RegistryContainsPlannedPropertiesAndInheritsWhatCssInherits()
    {
        // Inheritance follows CSS (decision of 2026-11-22, replacing "exactly five"): the CSS-inherited registry
        // properties are checked one by one against CSS in MossNativeConsistencyTests.
        string[] planned =
        {
            "display", "direction", "wrap", "gap", "padding", "margin", "justify", "align", "alignSelf", "grow",
            "shrink", "basis", "width", "height", "minWidth", "maxWidth", "minHeight", "maxHeight", "background",
            "border", "radius", "shadow", "opacity", "overflow", "cursor", "fontFamily", "fontSize", "fontWeight",
            "lineHeight", "letterSpacing", "textAlign", "color", "ellipsis", "outline", "transition", "transform",
            "filter", "backdropFilter", "mixBlendMode", "animation", "grid", "position",
            // The parts of the shorthands above and the web-only properties of hand-written sheets.
            "flex", "font", "rowGap", "columnGap", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft",
            "marginTop", "marginRight", "marginBottom", "marginLeft", "borderWidth", "borderStyle", "borderColor",
            "borderTop", "borderRight", "borderBottom", "borderLeft", "borderTopWidth", "borderRightWidth",
            "borderBottomWidth", "borderLeftWidth", "borderCollapse", "backgroundClip", "boxSizing", "overflowX",
            "overflowY", "whiteSpace", "textOverflow", "textTransform", "fontStyle", "fontVariantNumeric",
            "wordBreak", "overflowWrap", "verticalAlign", "outlineOffset", "top", "right", "bottom", "left",
            "zIndex", "transformOrigin", "pointerEvents", "userSelect", "appRegion", "colorScheme", "content",
            // Added to port a hand-written sheet (list markers, decorations, clamps, print).
            "lineClamp", "listStyle", "textDecoration", "textDecorationColor", "textUnderlineOffset", "clip", "order",
            "textDecorationThickness", "fontFeatureSettings",
            "textSizeAdjust", "fontSmoothing", "scrollPaddingTop",
            // SVG painting.
            "fill", "fillOpacity", "stroke", "strokeWidth", "strokeOpacity", "strokeDasharray", "paintOrder",
        };

        Assert.All(planned, name => Assert.NotNull(PropertyRegistry.Find(name)));
        string[] inherited =
        {
            "cursor", "fontFamily", "fontSize", "fontWeight", "lineHeight", "letterSpacing", "textAlign", "color",
        };
        Assert.Equal(inherited, PropertyRegistry.InheritedNames);
        Assert.Equal(inherited.Order(StringComparer.Ordinal),
            PropertyRegistry.All.Where(property => property.Inherited).Select(property => property.Name)
                .Order(StringComparer.Ordinal));
        Assert.All(PropertyRegistry.All.Where(property => property.Tier == PropertyTier.Tier1),
            property => Assert.True(property.NativeSupported, property.Name));
        Assert.All(PropertyRegistry.All.Where(property => property.Tier == PropertyTier.Tier2),
            property => Assert.False(property.NativeSupported, property.Name));
        Assert.Equal(planned.Length, PropertyRegistry.All.Length);
    }

    [Fact]
    public void NodeKindsAreClosedAndAccessibilityRequirementsAreData()
    {
        Assert.Equal(19, NodeKinds.All.Length);
        Assert.False(typeof(Node).GetProperty(nameof(Node.Kind))!.GetSetMethod(nonPublic: true)!.IsPublic);
        Assert.Contains(NodeKinds.Get(NodeKind.Image).A11y, requirement => requirement.Id == "image-alt");
        Assert.Contains(NodeKinds.Get(NodeKind.Button).A11y, requirement => requirement.Id == "accessible-name");
        Assert.Throws<ArgumentOutOfRangeException>(() => new Node((NodeKind)999));

        Node text = new Node(NodeKind.Text).WithProp("text", PropValue.From("Save"));
        Node tree = new Node(NodeKind.Button).WithChildren(text);
        Assert.Empty(A11yEvaluator.Evaluate(tree));
        Assert.Throws<ArgumentException>(() => new Node(NodeKind.Image).WithProp("title", PropValue.From("wrong")));
        Assert.Throws<ArgumentException>(() => new Node(NodeKind.Image).WithChildren(new Node(NodeKind.Text)));
        Assert.Throws<ArgumentException>(() => new Node(NodeKind.Text).WithHandler("click", "handler"));
        Assert.Empty(A11yEvaluator.Evaluate(new Node(NodeKind.Link).WithProp("hidden", PropValue.From(true))));
    }

    [Theory]
    [InlineData("style x { color: red $ }", "LF1001")]
    [InlineData("style x { font-family: \"unterminated }", "LF1002")]
    [InlineData("/* no end", "LF1003")]
    [InlineData("style x { color: #12zz }", "LF1004")]
    [InlineData("style x { width: 12piz }", "LF1005")]
    [InlineData("style x", "LF1010")]
    [InlineData("unknown { }", "LF1011")]
    [InlineData("style x { color: }", "LF1012")]
    [InlineData("style x { invalid { opacity: 1 } }", "LF1013")]
    [InlineData("style x { :hovr { opacity: 1 } }", "LF1014")]
    [InlineData("style x { opacityy: 1 }", "LF1101")]
    [InlineData("style x { opacity: red }", "LF1102")]
    [InlineData("style x { line-height: tall }", "LF1102")]
    [InlineData("style x { transform: rotate(0) }", "LF1102")]
    [InlineData("style x { transition: opacity 1s steps(0) }", "LF1102")]
    [InlineData("style x { color: color.missing }", "LF1103")]
    [InlineData("tokens { bad: 1px + 1em }", "LF1104")]
    [InlineData("style x { width: 12 }", "LF1105")]
    [InlineData("style x { } style x { }", "LF1106")]
    [InlineData("style x extends missing { }", "LF1107")]
    [InlineData("style x extends y { } style y extends x { }", "LF1108")]
    [InlineData("tokens { a: 1px; a: 2px }", "LF1109")]
    [InlineData("tokens { a: b; b: a }", "LF1110")]
    [InlineData("style x { background: unknown-function(2px) }", "LF1111")]
    [InlineData("breakpoints { compact: 0px } style x { @tiny { opacity: 1 } }", "LF1112")]
    [InlineData("breakpoints { medium: 800px; compact: 0px }", "LF1113")]
    [InlineData("style x { opacity: 0.2; opacity: 0.3 }", "LF1114")]
    [InlineData("style x { animation: fade 1s }", "LF1115")]
    [InlineData("@keyframes fade { 120% { opacity: 1 } }", "LF1116")]
    [InlineData("style x { width: 10px / 0 }", "LF1117")]
    [InlineData("style x { transform: rotate(0deg) }", "LF1118")]
    [InlineData("@keyframes fade { to { transition: none } }", "LF1119")]
    public void EveryMossDiagnosticCodeHasATriggeringTest(string source, string code)
    {
        MossCompilation compilation = MossCompiler.Compile(source);

        Assert.Contains(compilation.Diagnostics, diagnostic => diagnostic.Code == code);
    }

    [Fact]
    public void OutOfRangeNumericLiteralHasADiagnostic()
    {
        string number = new string('9', 400);
        MossCompilation compilation = MossCompiler.Compile($"style x {{ opacity: {number} }}");

        Assert.Contains(compilation.Diagnostics, diagnostic => diagnostic.Code == "LF1006");
    }
}
