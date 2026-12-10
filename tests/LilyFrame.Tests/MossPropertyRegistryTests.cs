using System.Text.RegularExpressions;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Properties;

namespace LilyFrame.Tests;

/// <summary>
/// The grammars of the web-only properties and of the values added to the existing ones: what each accepts, the
/// CSS it emits, and what it rejects (LF1102) instead of handing a browser a declaration it would drop.
/// </summary>
public sealed partial class MossPropertyRegistryTests
{
    private const string FADE = "@keyframes fade { from { opacity: 0 } to { opacity: 1 } }\n";

    [Theory]
    // Per-side and longhand forms.
    [InlineData("margin-top: 2px", "margin-top:2px;")]
    [InlineData("margin-right: -6px", "margin-right:-6px;")]
    [InlineData("margin-bottom: 5%", "margin-bottom:5%;")]
    [InlineData("margin-left: auto", "margin-left:auto;")]
    [InlineData("padding-top: 4px", "padding-top:4px;")]
    [InlineData("padding-right: 1em", "padding-right:1em;")]
    [InlineData("padding-bottom: 0", "padding-bottom:0;")]
    [InlineData("padding-left: 10%", "padding-left:10%;")]
    [InlineData("border-top: 1px solid #cccccc", "border-top:1px solid #cccccc;")]
    [InlineData("border-right: 2px #ff0000", "border-right:2px solid #ff0000;")]
    [InlineData("border-bottom: none", "border-bottom:none;")]
    [InlineData("border-left: 0", "border-left:0;")]
    [InlineData("border-left: 3px double currentColor", "border-left:3px double currentColor;")]
    [InlineData("border-color: #ff0000", "border-color:#ff0000;")]
    [InlineData("border-color: red transparent currentColor #00000080",
        "border-color:red transparent currentColor rgba(0, 0, 0, 0.502);")]
    [InlineData("border-style: dashed", "border-style:dashed;")]
    [InlineData("border-style: solid none dotted double", "border-style:solid none dotted double;")]
    [InlineData("border-width: 1px", "border-width:1px;")]
    [InlineData("border-width: 1px 2px 0 0.5em", "border-width:1px 2px 0 0.5em;")]
    [InlineData("border-top-width: 1px", "border-top-width:1px;")]
    [InlineData("border-right-width: 2px", "border-right-width:2px;")]
    [InlineData("border-bottom-width: 0.5em", "border-bottom-width:0.5em;")]
    [InlineData("border-left-width: 0", "border-left-width:0;")]
    [InlineData("row-gap: 2px", "row-gap:2px;")]
    [InlineData("column-gap: 5%", "column-gap:5%;")]
    [InlineData("overflow-x: auto", "overflow-x:auto;")]
    [InlineData("overflow-y: clip", "overflow-y:clip;")]
    [InlineData("outline-offset: -2px", "outline-offset:-2px;")]
    // Positioning.
    [InlineData("top: 0", "top:0;")]
    [InlineData("right: 12px", "right:12px;")]
    [InlineData("bottom: -3px", "bottom:-3px;")]
    [InlineData("left: 50%", "left:50%;")]
    [InlineData("left: auto", "left:auto;")]
    [InlineData("z-index: 10", "z-index:10;")]
    [InlineData("z-index: -1", "z-index:-1;")]
    [InlineData("z-index: auto", "z-index:auto;")]
    [InlineData("transform-origin: 0 0", "transform-origin:0 0;")]
    [InlineData("transform-origin: center", "transform-origin:center;")]
    [InlineData("transform-origin: top left", "transform-origin:top left;")]
    [InlineData("transform-origin: left 25%", "transform-origin:left 25%;")]
    [InlineData("transform-origin: 50% 100% 4px", "transform-origin:50% 100% 4px;")]
    // Shorthands.
    [InlineData("flex: none", "flex:none;")]
    [InlineData("flex: auto", "flex:auto;")]
    [InlineData("flex: 1", "flex:1;")]
    [InlineData("flex: 2 0", "flex:2 0;")]
    [InlineData("flex: 1 1 0", "flex:1 1 0;")]
    [InlineData("flex: 1 0px", "flex:1 0px;")]
    [InlineData("flex: 0 0 150px", "flex:0 0 150px;")]
    [InlineData("flex: 1 1 100%", "flex:1 1 100%;")]
    [InlineData("flex: 0 1 auto", "flex:0 1 auto;")]
    [InlineData("flex: 120px", "flex:120px;")]
    [InlineData("flex: 1 max-content", "flex:1 max-content;")]
    [InlineData("font: 13px Inter", "font:13px Inter;")]
    [InlineData("font: 13px 1.4 Inter, sans-serif", "font:13px/1.4 Inter, sans-serif;")]
    [InlineData("font: 600 13px 1.4 Inter, sans-serif", "font:600 13px/1.4 Inter, sans-serif;")]
    [InlineData("font: italic bold 1.2em 150% \"Segoe UI\", system-ui",
        "font:italic bold 1.2em/150% \"Segoe UI\", system-ui;")]
    [InlineData("font: normal 500 10.5px 16px Helvetica Neue", "font:normal 500 10.5px/16px \"Helvetica Neue\";")]
    [InlineData("font: 120% serif", "font:120% serif;")]
    // Text.
    [InlineData("white-space: nowrap", "white-space:nowrap;")]
    [InlineData("white-space: break-spaces", "white-space:break-spaces;")]
    [InlineData("text-overflow: clip", "text-overflow:clip;")]
    [InlineData("text-transform: capitalize", "text-transform:capitalize;")]
    [InlineData("font-style: oblique", "font-style:oblique;")]
    [InlineData("font-variant-numeric: normal", "font-variant-numeric:normal;")]
    [InlineData("font-variant-numeric: tabular-nums", "font-variant-numeric:tabular-nums;")]
    [InlineData("font-variant-numeric: slashed-zero tabular-nums lining-nums",
        "font-variant-numeric:lining-nums tabular-nums slashed-zero;")]
    [InlineData("word-break: keep-all", "word-break:keep-all;")]
    [InlineData("overflow-wrap: break-word", "overflow-wrap:break-word;")]
    [InlineData("vertical-align: middle", "vertical-align:middle;")]
    [InlineData("vertical-align: -0.25em", "vertical-align:-0.25em;")]
    [InlineData("vertical-align: 10%", "vertical-align:10%;")]
    // Interaction and window.
    [InlineData("pointer-events: auto", "pointer-events:auto;")]
    [InlineData("user-select: text", "-webkit-user-select:text;user-select:text;")]
    [InlineData("app-region: no-drag", "-webkit-app-region:no-drag;app-region:no-drag;")]
    // Others.
    [InlineData("box-sizing: content-box", "box-sizing:content-box;")]
    [InlineData("background-clip: text", "background-clip:text;")]
    [InlineData("color-scheme: dark", "color-scheme:dark;")]
    [InlineData("color-scheme: light dark", "color-scheme:light dark;")]
    [InlineData("color-scheme: only light", "color-scheme:only light;")]
    [InlineData("content: \"\"", "content:\"\";")]
    [InlineData("content: \"a \\\"b\\\" → c\"", "content:\"a \\\"b\\\" → c\";")]
    [InlineData("content: none", "content:none;")]
    [InlineData("border-collapse: separate", "border-collapse:separate;")]
    // Lists, decorations, clamps and the mobile and macOS text settings. The atoms of one property are sorted by
    // their CSS name (a composition keeps the order the property emits them in).
    [InlineData("list-style: none", "list-style:none;")]
    [InlineData("list-style: square", "list-style:square;")]
    [InlineData("listStyle: inside", "list-style:inside;")]
    [InlineData("text-decoration: none", "text-decoration:none;")]
    [InlineData("text-decoration: underline", "text-decoration:underline;")]
    [InlineData("textDecoration: line-through", "text-decoration:line-through;")]
    [InlineData("text-decoration: line-through", "text-decoration:line-through;")]
    [InlineData("text-decoration-color: #3d63dd", "text-decoration-color:#3d63dd;")]
    [InlineData("text-decoration-color: currentColor", "text-decoration-color:currentColor;")]
    [InlineData("text-underline-offset: 2px", "text-underline-offset:2px;")]
    [InlineData("text-underline-offset: -0.1em", "text-underline-offset:-0.1em;")]
    [InlineData("text-underline-offset: auto", "text-underline-offset:auto;")]
    [InlineData("text-decoration-thickness: 6px", "text-decoration-thickness:6px;")]
    [InlineData("textDecorationThickness: from-font", "text-decoration-thickness:from-font;")]
    [InlineData("text-decoration-thickness: auto", "text-decoration-thickness:auto;")]
    [InlineData("font-feature-settings: \"cv11\", \"ss03\"", "font-feature-settings:\"cv11\", \"ss03\";")]
    [InlineData("font-feature-settings: \"tnum\" on, \"liga\" 0", "font-feature-settings:\"tnum\" on, \"liga\" 0;")]
    [InlineData("font-feature-settings: normal", "font-feature-settings:normal;")]
    [InlineData("text-decoration-thickness: 1px", "text-decoration-thickness:1px;")]
    [InlineData("fontFeatureSettings: inherit", "font-feature-settings:inherit;")]
    [InlineData("clip: rect(0 0 0 0)", "clip:rect(0 0 0 0);")]
    [InlineData("clip: rect(1px, 20px, 10px, -2px)", "clip:rect(1px 20px 10px -2px);")]
    [InlineData("clip: auto", "clip:auto;")]
    [InlineData("line-clamp: 2",
        "-webkit-box-orient:vertical;-webkit-line-clamp:2;display:-webkit-box;overflow:hidden;")]
    [InlineData("lineClamp: none", "-webkit-line-clamp:none;")]
    [InlineData("order: 3", "order:3;")]
    [InlineData("order: -1", "order:-1;")]
    [InlineData("order: 0", "order:0;")]
    [InlineData("text-size-adjust: 100%", "-webkit-text-size-adjust:100%;text-size-adjust:100%;")]
    [InlineData("text-size-adjust: none", "-webkit-text-size-adjust:none;text-size-adjust:none;")]
    [InlineData("textSizeAdjust: auto", "-webkit-text-size-adjust:auto;text-size-adjust:auto;")]
    [InlineData("font-smoothing: antialiased", "-webkit-font-smoothing:antialiased;")]
    [InlineData("fontSmoothing: subpixel-antialiased", "-webkit-font-smoothing:subpixel-antialiased;")]
    [InlineData("scroll-padding-top: 48px", "scroll-padding-top:48px;")]
    [InlineData("scroll-padding-top: 10%", "scroll-padding-top:10%;")]
    [InlineData("scrollPaddingTop: auto", "scroll-padding-top:auto;")]
    // SVG painting.
    [InlineData("fill: none", "fill:none;")]
    [InlineData("fill: #185e3b", "fill:#185e3b;")]
    [InlineData("fill: currentColor", "fill:currentColor;")]
    [InlineData("stroke: teal", "stroke:teal;")]
    [InlineData("fill-opacity: 0.4", "fill-opacity:0.4;")]
    [InlineData("stroke-opacity: 1", "stroke-opacity:1;")]
    [InlineData("stroke-width: 1.5px", "stroke-width:1.5px;")]
    [InlineData("stroke-width: 0", "stroke-width:0;")]
    [InlineData("stroke-dasharray: 5 4", "stroke-dasharray:5 4;")]
    [InlineData("stroke-dasharray: 2px 3px 0.5em", "stroke-dasharray:2px 3px 0.5em;")]
    [InlineData("stroke-dasharray: none", "stroke-dasharray:none;")]
    [InlineData("paint-order: stroke", "paint-order:stroke;")]
    [InlineData("paint-order: markers fill", "paint-order:markers fill;")]
    [InlineData("paintOrder: normal", "paint-order:normal;")]
    // Values added to the existing properties.
    [InlineData("border: 0", "border:0;")]
    [InlineData("border: 0px", "border:0;")]
    [InlineData("border: 1px red", "border:1px solid red;")]
    [InlineData("outline: 0", "outline:0;")]
    [InlineData("outline: 2px dotted currentColor offset 1px", "outline:2px dotted currentColor;outline-offset:1px;")]
    [InlineData("background: none", "background:none;")]
    [InlineData("background: linear-gradient(90deg, currentColor 50%, transparent 50%)",
        "background:linear-gradient(90deg, currentColor 50%, transparent 50%);")]
    [InlineData("transition: none", "transition:none;")]
    [InlineData("transition: left 0.14s ease-out, top 140ms, z-index 1s linear, margin-top 1s, flex 2s, " +
        "border-bottom-width 1s", "transition:left 140ms ease-out, top 140ms ease, z-index 1000ms linear, " +
        "margin-top 1000ms ease, flex 2000ms ease, border-bottom-width 1000ms ease;")]
    [InlineData("animation: none", "animation:none;")]
    [InlineData("display: inline", "display:inline;")]
    [InlineData("display: inline-grid", "display:inline-grid;")]
    [InlineData("display: contents", "display:contents;")]
    [InlineData("font-weight: 1", "font-weight:1;")]
    [InlineData("font-weight: 650", "font-weight:650;")]
    [InlineData("font-weight: 1000", "font-weight:1000;")]
    [InlineData("cursor: zoom-in", "cursor:zoom-in;")]
    [InlineData("cursor: nwse-resize", "cursor:nwse-resize;")]
    [InlineData("width: min-content", "width:min-content;")]
    [InlineData("height: fit-content", "height:fit-content;")]
    [InlineData("min-width: max-content", "min-width:max-content;")]
    [InlineData("max-width: fit-content", "max-width:fit-content;")]
    [InlineData("min-height: min-content", "min-height:min-content;")]
    [InlineData("max-height: max-content", "max-height:max-content;")]
    [InlineData("basis: max-content", "flex-basis:max-content;")]
    public void AcceptedFormsEmitTheirCss(string declaration, string emitted)
    {
        Assert.Equal(emitted, Emit("style t { " + declaration + " }"));
    }

    /// <summary>The properties added for hand-written sheets: the two shorthands placed before their longhands,
    /// and everything after <c>position</c>.</summary>
    private static PropertyDefinition[] Added() => PropertyRegistry.All.Where(candidate =>
        candidate.Order > PropertyRegistry.Find("position")!.Order || candidate.Name is "flex" or "font").ToArray();

    public static TheoryData<string> NewProperties()
    {
        TheoryData<string> data = new TheoryData<string>();
        foreach (PropertyDefinition property in Added())
        {
            data.Add(property.Name);
        }

        return data;
    }

    [Theory]
    [MemberData(nameof(NewProperties))]
    public void ANewPropertyIsWebOnlyAndTakesBothItsNames(string name)
    {
        PropertyDefinition property = PropertyRegistry.Find(name)!;
        string value = MossNativeConsistencyTests.NATIVE_REJECTED.First(item => item.Property == name).Value;

        Assert.Equal(PropertyTier.Tier2, property.Tier);
        Assert.False(property.NativeSupported);
        Assert.False(property.Inherited);
        Assert.Same(property, PropertyRegistry.FindByMossName(property.MossName));
        string kebab = Emit(FADE + $"style t {{ {property.MossName}: {value} }}");
        Assert.NotEmpty(kebab);
        Assert.Equal(kebab, Emit(FADE + $"style t {{ {name}: {value} }}"));
        // Web-only: said once, as information, never an error.
        Assert.Contains(MossCompiler.Compile($"style t {{ {name}: {value} }}").Diagnostics,
            diagnostic => diagnostic.Code == "LF1118" && !diagnostic.IsError);
    }

    [Fact]
    public void ThereAreSixtySevenNewPropertiesAndTheOldOnesKeepTheirOrder()
    {
        string[] before =
        {
            "display", "direction", "wrap", "gap", "padding", "margin", "justify", "align", "alignSelf", "grow",
            "shrink", "basis", "width", "height", "minWidth", "maxWidth", "minHeight", "maxHeight", "background",
            "border", "radius", "shadow", "opacity", "overflow", "cursor", "fontFamily", "fontSize", "fontWeight",
            "lineHeight", "letterSpacing", "textAlign", "color", "ellipsis", "outline", "transition", "transform",
            "filter", "backdropFilter", "mixBlendMode", "animation", "grid", "position",
        };

        // Emission orders rules by registry order: the properties that existed keep their relative order, so the
        // CSS of an existing sheet does not change.
        Assert.Equal(before,
            PropertyRegistry.All.Select(property => property.Name).Where(name => before.Contains(name)));
        // 60 for hand-written sheets (text-decoration-thickness and font-feature-settings the last two), then the 7 of
        // SVG painting (fill to paint-order), last.
        Assert.Equal(67, Added().Length);
        Assert.Equal(before.Length + 67, PropertyRegistry.All.Length);
        Assert.Equal(new[] { "fill", "fillOpacity", "stroke", "strokeWidth", "strokeOpacity", "strokeDasharray",
            "paintOrder" }, PropertyRegistry.All.TakeLast(7).Select(property => property.Name));
    }

    [Theory]
    [InlineData("margin-top: -1fr")]
    [InlineData("padding-left: -1px")]
    [InlineData("padding-top: auto")]
    [InlineData("row-gap: -2px")]
    [InlineData("border-top: 10% #ffffff")]
    [InlineData("border-bottom: -1px #ffffff")]
    [InlineData("border-width: 10%")]
    [InlineData("border-width: -1px")]
    [InlineData("border-width: 1px 2px 3px 4px 5px")]
    [InlineData("border-top-width: 10%")]
    [InlineData("border-left-width: -1px")]
    [InlineData("border-style: wavy")]
    [InlineData("border-style: solid, dashed")]
    [InlineData("border-color: 1px")]
    [InlineData("border-color: red red red red red")]
    [InlineData("border: 2px")]
    [InlineData("outline-offset: 5%")]
    [InlineData("overflow-x: overlay")]
    [InlineData("top: 1fr")]
    [InlineData("left: none")]
    [InlineData("z-index: 1.5")]
    [InlineData("z-index: 2px")]
    [InlineData("z-index: none")]
    [InlineData("transform-origin: left left")]
    [InlineData("transform-origin: top 10px")]
    [InlineData("transform-origin: 10px left")]
    [InlineData("transform-origin: 0 0 10%")]
    [InlineData("transform-origin: 0 0 0 0")]
    [InlineData("transform-origin: middle")]
    [InlineData("flex: 1 2 3")]
    [InlineData("flex: 1 1 1 1")]
    [InlineData("flex: 1 -5px")]
    [InlineData("flex: auto 1")]
    [InlineData("flex: 1 1fr")]
    [InlineData("flex: 1, 1")]
    [InlineData("font: 13px")]
    [InlineData("font: Inter")]
    [InlineData("font: Inter 13px")]
    [InlineData("font: 13px 1.4")]
    [InlineData("font: -13px Inter")]
    [InlineData("font: 13px -1 Inter")]
    [InlineData("font: 1fr Inter")]
    [InlineData("font: 13px 1.4 2 Inter")]
    [InlineData("font: 1001 13px Inter")]
    [InlineData("font: bold italic 13px Inter")]
    [InlineData("white-space: wrap")]
    [InlineData("text-overflow: fade")]
    [InlineData("text-transform: upper")]
    [InlineData("font-style: slanted")]
    [InlineData("font-variant-numeric: lining-nums oldstyle-nums")]
    [InlineData("font-variant-numeric: tabular-nums tabular-nums")]
    [InlineData("font-variant-numeric: normal tabular-nums")]
    [InlineData("font-variant-numeric: small-caps")]
    [InlineData("word-break: all")]
    [InlineData("overflow-wrap: always")]
    [InlineData("vertical-align: center")]
    [InlineData("vertical-align: 1fr")]
    [InlineData("pointer-events: all")]
    [InlineData("user-select: never")]
    [InlineData("app-region: move")]
    [InlineData("box-sizing: padding-box")]
    [InlineData("background-clip: margin-box")]
    [InlineData("color-scheme: only")]
    [InlineData("color-scheme: light light")]
    [InlineData("content: 12px")]
    [InlineData("content: \"a\" \"b\"")]
    [InlineData("content: open-quote")]
    [InlineData("border-collapse: merge")]
    [InlineData("fill: auto")]
    [InlineData("fill: 2px")]
    [InlineData("stroke: red blue")]
    [InlineData("fill-opacity: 1.5")]
    [InlineData("stroke-width: -1px")]
    [InlineData("stroke-width: 1fr")]
    [InlineData("stroke-dasharray: -2 3")]
    [InlineData("stroke-dasharray: 2fr 3fr")]
    [InlineData("stroke-dasharray: none 4")]
    [InlineData("stroke-dasharray: dashed")]
    [InlineData("paint-order: fill fill")]
    [InlineData("paint-order: stroke fill markers")]
    [InlineData("text-decoration: 2px")]
    [InlineData("display: table")]
    [InlineData("font-weight: 0")]
    [InlineData("font-weight: 1001")]
    [InlineData("font-weight: 450.5")]
    [InlineData("font-weight: 400px")]
    [InlineData("cursor: hand")]
    [InlineData("width: content")]
    [InlineData("background: none none")]
    [InlineData("transition: none 1s")]
    [InlineData("transition: z-order 1s")]
    [InlineData("shadow: 0 0 4px red")]
    [InlineData("list-style: lower-roman")]
    [InlineData("list-style: none inside")]
    [InlineData("text-decoration: blink")]
    [InlineData("text-decoration: underline red")]
    [InlineData("text-decoration-color: 2px")]
    [InlineData("text-decoration-color: underline")]
    [InlineData("text-underline-offset: none")]
    [InlineData("text-underline-offset: 1fr")]
    [InlineData("text-decoration-thickness: thick")]
    [InlineData("font-feature-settings: \"cv1\"")]
    [InlineData("font-feature-settings: \"cv11\" -1")]
    [InlineData("font-feature-settings: cv11")]
    [InlineData("text-decoration-thickness: none")]
    [InlineData("text-decoration-thickness: red")]
    [InlineData("font-feature-settings: tnum")]
    [InlineData("font-feature-settings: 1px")]
    [InlineData("clip: none")]
    [InlineData("clip: rect(0 0 0)")]
    [InlineData("clip: rect(0 0 0 0 0)")]
    [InlineData("clip: rect(0 10% 0 0)")]
    [InlineData("clip: rect(0 1fr 0 0)")]
    [InlineData("clip: rect(0 auto 0 0)")]
    [InlineData("clip: rect(0 0, 0 0)")]
    [InlineData("clip: 0")]
    [InlineData("line-clamp: 0")]
    [InlineData("line-clamp: -1")]
    [InlineData("line-clamp: 1.5")]
    [InlineData("line-clamp: 2px")]
    [InlineData("line-clamp: auto")]
    [InlineData("line-clamp: var(lines)")]
    [InlineData("line-clamp: inherit")]
    [InlineData("order: 1.5")]
    [InlineData("order: auto")]
    [InlineData("order: 1px")]
    [InlineData("text-size-adjust: 1.2")]
    [InlineData("text-size-adjust: -10%")]
    [InlineData("text-size-adjust: 12px")]
    [InlineData("text-size-adjust: normal")]
    [InlineData("font-smoothing: grayscale")]
    [InlineData("font-smoothing: subpixel")]
    [InlineData("scroll-padding-top: -4px")]
    [InlineData("scroll-padding-top: none")]
    public void RejectedFormsAreInvalidValues(string declaration)
    {
        MossCompilation compilation = MossCompiler.Compile("style t { " + declaration + " }");

        LfDiagnostic diagnostic = Assert.Single(compilation.Diagnostics, item => item.IsError);
        Assert.Equal("LF1102", diagnostic.Code);
        Assert.False(string.IsNullOrWhiteSpace(diagnostic.Help));
    }

    [Theory]
    [InlineData("margin-top: 4")]
    [InlineData("top: 12")]
    [InlineData("transform-origin: 10 0")]
    [InlineData("flex: 1 -1")]
    [InlineData("flex: -1")]
    public void APlainNumberIsStillNotALength(string declaration)
    {
        MossCompilation compilation = MossCompiler.Compile("style t { " + declaration + " }");

        Assert.Equal("LF1105", Assert.Single(compilation.Diagnostics, item => item.IsError).Code);
    }

    [Fact]
    public void AnimationNoneNamesNoKeyframes()
    {
        // `none` alone is the keyword; with a duration it is a keyframes name, which must exist.
        Assert.Equal("animation:none;", Emit("style t { animation: none }"));
        Assert.Equal("LF1115", Assert.Single(MossCompiler.Compile("style t { animation: none 1s }").Diagnostics,
            diagnostic => diagnostic.IsError).Code);
    }

    [Fact]
    public void BorderZeroAndBorderNoneStayAsWritten()
    {
        // Both draw nothing; beside a `border-style` they differ (a zero width stays zero), so neither is
        // rewritten into the other.
        Assert.Equal("border:0;", Emit("style t { border: 0 }"));
        Assert.Equal("border:none;", Emit("style t { border: none }"));
        Assert.Equal("border:0;border-style:dashed;", Emit("style t { border-style: dashed; border: 0 }"));
    }

    [Fact]
    public void LineClampIsACompoundThatWinsOverDisplayAndOverflowAndOverlapsThemInAComposition()
    {
        // In one block its atoms come after `display` and `overflow`, as `ellipsis`'s after `overflow`.
        Assert.Equal("display:flex;overflow:auto;-webkit-box-orient:vertical;-webkit-line-clamp:2;" +
            "display:-webkit-box;overflow:hidden;", Emit("style t { line-clamp: 2; overflow: auto; display: flex }"));

        // A composition keeps the order the property emits its declarations in.
        MossComposition alone = MossStyleComposer.Compose(MossCompiler.Compile("style t { line-clamp: 3 }"),
            new[] { "t" });
        Assert.True(alone.IsSuccess, string.Join("\n", alone.Diagnostics));
        Assert.Contains("{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;overflow:hidden;}",
            alone.Css, StringComparison.Ordinal);

        // Its write set holds display and overflow: beside either, from the same style or another, it is LF1122.
        MossCompilation compilation = MossCompiler.Compile("style a { display: flex } style b { line-clamp: 2 } " +
            "style c { overflow: auto; line-clamp: 2 } style d { display: flex; line-clamp: none } " +
            "style e { line-clamp: 2; overflow-y: auto }");
        Assert.Contains(MossStyleComposer.Compose(compilation, new[] { "a", "b" }).Diagnostics,
            diagnostic => diagnostic.Code == "LF1122");
        Assert.Contains(MossStyleComposer.Compose(compilation, new[] { "c" }).Diagnostics,
            diagnostic => diagnostic.Code == "LF1122");
        // `none` writes the clamp alone; `overflow-y` is a part of it, written beside it.
        Assert.True(MossStyleComposer.Compose(compilation, new[] { "d" }).IsSuccess);
        Assert.True(MossStyleComposer.Compose(compilation, new[] { "e" }).IsSuccess);
    }

    [Fact]
    public void TextDecorationColorFollowsAThemedTokenAsColourDoes()
    {
        CssEmission emission = AtomicCssEmitter.Emit(MossCompiler.Compile("""
            tokens { accent: #3d63dd }
            tokens @dark { accent: #7b9bff }
            style link { text-decoration: underline; text-decoration-color: accent; color: accent }
            """).Styles);
        Assert.True(emission.IsSuccess, string.Join("\n", emission.Diagnostics));

        Assert.Matches(@"\.lf-[0-9a-f]+\{text-decoration-color:#3d63dd;\}", emission.Css);
        Assert.Matches(@":where\(:root\)\[data-theme=dark\] \.lf-[0-9a-f]+\{text-decoration-color:#7b9bff;\}",
            emission.Css);
        Assert.Matches(@"@media \(prefers-color-scheme:dark\)\{:where\(:root\):not\(\[data-theme\]\) " +
            @"\.lf-[0-9a-f]+\{text-decoration-color:#7b9bff;\}\}", emission.Css);
    }

    public static TheoryData<string, string> Refinements()
    {
        TheoryData<string, string> data = new TheoryData<string, string>();
        foreach (PropertyDefinition part in PropertyRegistry.All)
        {
            foreach (string whole in part.Refines)
            {
                data.Add(whole, part.Name);
            }
        }

        return data;
    }

    [Theory]
    [MemberData(nameof(Refinements))]
    public void APartWrittenBesideItsWholeIsEmittedAfterItAndComposes(string whole, string part)
    {
        // The part is written first: the order of the result is the registry's, never the source's.
        string moss = FADE + $"style t {{ {Sample(part)}; {Sample(whole)} }}";
        MossCompilation compilation = MossCompiler.Compile(moss);
        Assert.DoesNotContain(compilation.Diagnostics, diagnostic => diagnostic.IsError);
        Assert.True(PropertyRegistry.Find(whole)!.Order < PropertyRegistry.Find(part)!.Order);

        string partCss = Emit(FADE + $"style t {{ {Sample(part)} }}");
        string wholeCss = Emit(FADE + $"style t {{ {Sample(whole)} }}");
        Assert.Equal(wholeCss + partCss, Emit(moss));

        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "t" });
        Assert.True(composed.IsSuccess, string.Join("\n", composed.Diagnostics));
        Assert.Contains("{" + wholeCss + partCss + "}", composed.Css, StringComparison.Ordinal);
    }

    [Fact]
    public void APartAndItsWholeFromDifferentStylesStillCollideInAComposition()
    {
        // Composition picks one winner per MOSS property; across styles nothing says which of `margin` and
        // `margin-top` the author means to win, so it stays an error.
        MossCompilation compilation = MossCompiler.Compile(
            "style a { margin-top: 4px } style b { margin: 0 } style c { margin: 0; margin-top: 4px }");

        Assert.Contains(MossStyleComposer.Compose(compilation, new[] { "a", "b" }).Diagnostics,
            diagnostic => diagnostic.Code == "LF1122");
        Assert.Contains(MossStyleComposer.Compose(compilation, new[] { "b", "a" }).Diagnostics,
            diagnostic => diagnostic.Code == "LF1122");
        Assert.True(MossStyleComposer.Compose(compilation, new[] { "c" }).IsSuccess);
    }

    [Fact]
    public void APartAndItsWholeInOneKeyframeAreOrderedAndInTwoBlocksOfOneOffsetCollide()
    {
        CssEmission one = AtomicCssEmitter.Emit(MossCompiler.Compile(
            "@keyframes k { from { margin-top: 4px; margin: 0 } to { margin: 8px } }").Styles);
        Assert.True(one.IsSuccess, string.Join("\n", one.Diagnostics));
        Assert.Contains("margin:0;margin-top:4px;", one.Css, StringComparison.Ordinal);

        CssEmission two = AtomicCssEmitter.Emit(MossCompiler.Compile(
            "@keyframes k { from { margin: 0 } 0% { margin-top: 4px } to { margin: 8px } }").Styles);
        Assert.Contains(two.Diagnostics, diagnostic => diagnostic.Code == "LF1122");
    }

    [Fact]
    public void EveryCssNameTheRegistryEmitsHasAReviewedWriteSet()
    {
        // An unknown output name is LF1123: each property is composed alone, with every sample value it has.
        foreach ((string property, string value) in AllSamples())
        {
            MossCompilation compilation = MossCompiler.Compile(
                FADE + $"style t {{ {PropertyRegistry.Find(property)!.MossName}: {value} }}");
            MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "t" });
            Assert.True(composed.IsSuccess, property + ": " + string.Join("\n", composed.Diagnostics));
        }
    }

    private static IEnumerable<(string Property, string Value)> AllSamples() =>
        MossNativeConsistencyTests.SAMPLES.SelectMany(pair => pair.Value.Select(value => (pair.Key, value)))
            .Concat(MossNativeConsistencyTests.NATIVE_REJECTED.Select(item => (item.Property, item.Value)));

    /// <summary>A sample declaration of a registry property: its first sample that takes no other property
    /// (`ellipsis: true` writes `overflow`, `line-clamp: 2` writes `display` and `overflow`).</summary>
    private static string Sample(string property) =>
        PropertyRegistry.Find(property)!.MossName + ": " + property switch
        {
            "ellipsis" => "false",
            "lineClamp" => "none",
            _ => AllSamples().First(sample => sample.Property == property).Value,
        };

    private static string Emit(string moss)
    {
        MossCompilation compilation = MossCompiler.Compile(moss, "registry.moss");
        Assert.DoesNotContain(compilation.Diagnostics, diagnostic => diagnostic.IsError);
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(emission.IsSuccess, string.Join("\n", emission.Diagnostics));
        return string.Concat(ClassRule().Matches(emission.Css).Select(match => match.Groups[1].Value));
    }

    [GeneratedRegex(@"\.lf-[0-9a-z]+\{([^{}]*)\}")]
    private static partial Regex ClassRule();
}
