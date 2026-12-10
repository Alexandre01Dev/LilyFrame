using LilyFrame.Layout;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Native;
using LilyFrame.Style.Values;
using LilyFrame.Web;
using LayoutLength = LilyFrame.Layout.Length;

namespace LilyFrame.Tests;

/// <summary>One MOSS stylesheet for every platform: @windows, @macos, @web… blocks, natively and on the web.</summary>
public sealed class MossPlatformTests
{
    private const string Moss = """
        style bar {
            height: 40px
            color: #333333
            :hover { color: #111111 }
            @macos { height: 52px }
            @windows11 {
                height: 48px
                :hover { color: #0078D4 }
            }
            @web { color: #222222 }
        }
        style install { @native { display: none } }
        """;

    private static NativeNode Resolve(string platform)
    {
        Node page = new Node(NodeKind.Box).WithChildren(new Node(NodeKind.Box).WithStyles("bar"),
            new Node(NodeKind.Box).WithStyles("install"));
        MossCompilation moss = NativeStyleResolverTests.Compile(Moss);
        NativeStyleTree tree = NativeStyleResolver.ResolveTree(moss, page, new NativeViewport(800, 600) { Platform = platform });
        Assert.True(tree.IsSuccess, string.Join(Environment.NewLine, tree.Diagnostics));
        return tree.Root!;
    }

    private static Color BarColor(string platform, NativeStates states) =>
        NativeStyleResolver.ResolveStyle(NativeStyleResolverTests.Compile(Moss).Styles, "bar",
            new NativeViewport(800, 600) { Platform = platform }, states).Style!.Text.Color;

    [Fact]
    public void EachPlatformTakesItsBlocksNatively()
    {
        Assert.Equal(LayoutLength.Points(52), Resolve("macos native").Children[0].Style.Layout.Height);
        Assert.Equal(LayoutLength.Points(48), Resolve("windows windows11 native").Children[0].Style.Layout.Height);
        Assert.Equal(LayoutLength.Points(40), Resolve("windows windows10 native").Children[0].Style.Layout.Height);
        Assert.Equal(LayoutLength.Points(40), Resolve("").Children[0].Style.Layout.Height);
        // Shown on the web only: hidden natively.
        Assert.Equal(Display.None, Resolve("linux native").Children[1].Style.Layout.Display);
        Assert.NotEqual(Display.None, Resolve("linux web").Children[1].Style.Layout.Display);
        Assert.Equal(Color.FromRgb(0x22, 0x22, 0x22), Resolve("linux web").Children[0].Style.Text.Color);
    }

    [Fact]
    public void AStateBeatsAPlatformsBaseAndAPlatformsStateBeatsBoth()
    {
        // As the web's cascade has it: [platform] .bar (0,2,0) before .bar:hover (0,2,0); [platform] .bar:hover (0,3,0).
        Assert.Equal(Color.FromRgb(0x11, 0x11, 0x11), BarColor("linux web", NativeStates.Hover));
        Assert.Equal(Color.FromRgb(0x00, 0x78, 0xD4), BarColor("windows windows11 native", NativeStates.Hover));
    }

    [Fact]
    public void OnTheWebThePlatformIsAnAttributeTheHostSetsOnTheRoot()
    {
        // Hosts set data-platform (windows, macos, linux, android, ios, or web in a browser) and data-form-factor on
        // the root element themselves: the rules select on those, and the page needs no script to name its platform
        // (before: data-lily-platform and data-lily-target, set by an inline navigator.platform script).
        MossCompilation moss = NativeStyleResolverTests.Compile(Moss);
        string css = AtomicCssEmitter.Emit(moss.Styles).Css;
        Assert.Contains("[data-platform=macos] .", css);
        Assert.Contains("[data-platform=web] .", css);
        Assert.Contains(":where(:root):not([data-platform=web]) .", css);
        Assert.DoesNotContain("data-lily", css);
        // A platform's base comes before the state rules it ties with.
        Assert.True(css.IndexOf("[data-platform=macos] .", StringComparison.Ordinal)
            < css.IndexOf(":hover", StringComparison.Ordinal));
        HtmlPageResult page = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box).WithStyles("bar"), moss, new HtmlPageOptions("Platforms"));
        Assert.True(page.IsSuccess, string.Join(Environment.NewLine, page.Diagnostics));
        // No script any more, with platform blocks or without.
        Assert.DoesNotContain("<script", page.Html);
        Assert.DoesNotContain("data-lily", page.Html);
        HtmlPageResult plain = StaticHtmlEmitter.EmitPage(new Node(NodeKind.Box).WithStyles("s"),
            NativeStyleResolverTests.Compile("style s { height: 1px }"), new HtmlPageOptions("Plain"));
        Assert.DoesNotContain("<script", plain.Html);
    }

    [Theory]
    [InlineData("windows", "[data-platform=windows] ")]
    [InlineData("macos", "[data-platform=macos] ")]
    [InlineData("linux", "[data-platform=linux] ")]
    [InlineData("android", "[data-platform=android] ")]
    [InlineData("ios", "[data-platform=ios] ")]
    [InlineData("web", "[data-platform=web] ")]
    [InlineData("native", ":where(:root):not([data-platform=web]) ")]
    [InlineData("mobile", "[data-form-factor=mobile] ")]
    [InlineData("tablet", "[data-form-factor=tablet] ")]
    [InlineData("desktop", "[data-form-factor=desktop] ")]
    [InlineData("windows10", "[data-platform-version=windows10] ")]
    [InlineData("windows11", "[data-platform-version=windows11] ")]
    [InlineData("light", ":where(:root)[data-theme=light] ")]
    [InlineData("dark", ":where(:root)[data-theme=dark] ")]
    public void EachPlatformBlockHasItsSelectorOfOneAttributesWeight(string platform, string selector)
    {
        Assert.True(MossPlatforms.IsPlatform(platform));
        Assert.Equal(selector, MossPlatforms.WebSelector(platform));
        // Whatever the platform, the rule weighs a class and an attribute: it ties with a state's rule.
        Assert.Equal(2, LayeredCss.Specificity(selector + ".c"));
        MossCompilation moss = MossCompiler.Compile($"style s {{ @{platform} {{ height: 2px }} }}", "p.moss");
        Assert.True(moss.IsSuccess, string.Join(Environment.NewLine, moss.Diagnostics));
        Assert.Contains(selector + ".lf-", AtomicCssEmitter.Emit(moss.Styles).Css);
    }

    [Fact]
    public void ThePlatformAndThemeNamesAreInCascadeOrder()
    {
        Assert.Equal(new[]
        {
            "windows", "macos", "linux", "android", "ios", "windows10", "windows11", "mobile", "tablet", "desktop",
            "web", "native", "light", "dark", "reduced-motion", "print",
        }, MossPlatforms.Names);
        Assert.True(MossPlatforms.IsTheme("dark"));
        Assert.False(MossPlatforms.IsTheme("native"));
        Assert.Equal(7, MossPlatforms.IndexOf("mobile"));
        Assert.Equal(-1, MossPlatforms.IndexOf("phone"));
        Assert.False(MossPlatforms.IsPlatform("phone"));
        Assert.True(MossPlatforms.IsFormFactor("tablet"));
        Assert.False(MossPlatforms.IsFormFactor("android"));
        Assert.True(MossPlatforms.IsTarget("native"));
        Assert.False(MossPlatforms.IsTarget("desktop"));
    }

    private const string Devices = """
        style bar {
            height: 40px
            :hover { height: 41px }
            @android { height: 56px }
            @ios { height: 44px; :hover { height: 45px } }
            @mobile { height: 48px }
            @tablet { height: 64px }
            @desktop { color: #444444 }
        }
        """;

    private static string DeviceHeight(string platform, NativeStates states = NativeStates.None)
    {
        MossCompilation moss = NativeStyleResolverTests.Compile(Devices);
        return NativeStyleResolver.ActiveDeclarations(moss.Styles, moss.Styles.FindStyle("bar")!, 800, states, platform)
            .Last(declaration => declaration.Property.Name == "height").Value.ToCss();
    }

    [Fact]
    public void TheNewBlocksResolveNatively()
    {
        Assert.Equal("40px", DeviceHeight("linux desktop native"));
        Assert.Equal("56px", DeviceHeight("android native"));
        Assert.Equal("44px", DeviceHeight("ios native"));
        Assert.Equal("64px", DeviceHeight("windows tablet native"));
        // A system and a form factor together: the form factor's block is the later one.
        Assert.Equal("48px", DeviceHeight("android mobile native"));
        Assert.Equal("64px", DeviceHeight("ios tablet native"));
        // A state wins over a platform's base, and the platform's own state over both.
        Assert.Equal("41px", DeviceHeight("android mobile native", NativeStates.Hover));
        Assert.Equal("45px", DeviceHeight("ios mobile native", NativeStates.Hover));
        Assert.Equal(Color.FromRgb(0x44, 0x44, 0x44), NativeStyleResolver.ResolveStyle(
            NativeStyleResolverTests.Compile(Devices).Styles, "bar",
            new NativeViewport(800, 600) { Platform = "macos desktop native" }, NativeStates.None).Style!.Text.Color);
    }

    [Theory]
    [InlineData("android", "mobile", "android mobile native", NativeStates.None)]
    [InlineData("android", "mobile", "android mobile native", NativeStates.Hover)]
    [InlineData("ios", "tablet", "ios tablet native", NativeStates.None)]
    [InlineData("ios", "mobile", "ios mobile native", NativeStates.Hover)]
    [InlineData("web", "desktop", "web desktop", NativeStates.Hover)]
    [InlineData("linux", "desktop", "linux desktop native", NativeStates.None)]
    public void TheCssAndTheNativeResolverAgreeOnDevices(string platform, string formFactor, string names,
        NativeStates states)
    {
        CssEmission emission = AtomicCssEmitter.Emit(NativeStyleResolverTests.Compile(Devices).Styles);
        Dictionary<string, string> root = new Dictionary<string, string>
        {
            ["data-platform"] = platform, ["data-form-factor"] = formFactor,
        };

        Dictionary<string, string> computed = LayeredCss.Parse(emission.Css).Cascade(emission.ClassesFor("bar"), 800,
            states, root);

        Assert.Equal(DeviceHeight(names, states), computed["height"]);
    }

    [Fact]
    public void TwoPlatformsRulesAreOrderedByTheirNamesNotByTheStylesThatWriteThem()
    {
        // `a` is emitted first and has only @mobile. Its atom, which `b` shares, must still come after `b`'s
        // @android atom: on an Android phone the form factor's block is the later one, as natively.
        MossCompilation moss = NativeStyleResolverTests.Compile(
            "style a { @mobile { height: 1px } }\nstyle b { @android { height: 2px } @mobile { height: 1px } }");
        CssEmission emission = AtomicCssEmitter.Emit(moss.Styles);
        Dictionary<string, string> phone = new Dictionary<string, string>
        {
            ["data-platform"] = "android", ["data-form-factor"] = "mobile",
        };

        Assert.True(emission.Css.IndexOf("[data-platform=android]", StringComparison.Ordinal)
            < emission.Css.IndexOf("[data-form-factor=mobile]", StringComparison.Ordinal));
        Assert.Equal("1px", LayeredCss.Parse(emission.Css).Cascade(emission.ClassesFor("b"), 800, NativeStates.None,
            phone)["height"]);
        Assert.Equal("1px", NativeStyleResolver.ActiveDeclarations(moss.Styles, moss.Styles.FindStyle("b")!, 800,
            NativeStates.None, "android mobile native").Last().Value.ToCss());
    }

    // ------------------------------------------------------------ themes

    private const string Themed = """
        style card {
            color: #111111
            background: #ffffff
            :hover { color: #222222 }
            @medium { color: #333333 }
            @macos { color: #444444 }
            @dark {
                color: #eeeeee
                background: #000000
                :hover { color: #ffffff }
            }
            @light { background: #fafafa }
        }
        """;

    private static Dictionary<string, string> ThemedCss(NativeStates states, params string[] root)
    {
        CssEmission emission = AtomicCssEmitter.Emit(NativeStyleResolverTests.Compile(Themed).Styles);
        Dictionary<string, string> attributes = new Dictionary<string, string>();
        for (int index = 0; index < root.Length; index += 2)
        {
            attributes.Add(root[index], root[index + 1]);
        }

        // 800: inside @medium.
        return LayeredCss.Parse(emission.Css).Cascade(emission.ClassesFor("card"), 800, states, attributes);
    }

    [Fact]
    public void AThemeBlockIsEmittedForTheChosenThemeAndForTheSystemsWhenNoneIsChosen()
    {
        string css = AtomicCssEmitter.Emit(NativeStyleResolverTests.Compile(
            "style s { color: #111111; @dark { color: #eeeeee; :hover { color: #ffffff } } }").Styles).Css;

        string dark = css[css.IndexOf(":where(:root)[data-theme=dark]", StringComparison.Ordinal)..];
        string name = dark[(dark.IndexOf('.') + 1)..dark.IndexOf('{')];
        Assert.StartsWith($":where(:root)[data-theme=dark] .{name}{{color:#eeeeee;}}"
            + $"@media (prefers-color-scheme:dark){{:where(:root):not([data-theme]) .{name}{{color:#eeeeee;}}}}", dark);
        Assert.Contains(":hover{color:#ffffff;}@media (prefers-color-scheme:dark){:where(:root):not([data-theme]) .",
            dark);
        // (Closed by its lf-base layer.)
        Assert.EndsWith(":hover{color:#ffffff;}}}", dark);
    }

    [Fact]
    public void AThemeAppliesByTheRootsAttributeOrWithoutOneByTheSystemsPreference()
    {
        // Chosen on the root.
        Assert.Equal("#000000", ThemedCss(NativeStates.None, "data-theme", "dark")["background"]);
        Assert.Equal("#fafafa", ThemedCss(NativeStates.None, "data-theme", "light")["background"]);
        // Not chosen: the system's preference (light when it states none, as a browser has it).
        Assert.Equal("#000000", ThemedCss(NativeStates.None, "prefers-color-scheme", "dark")["background"]);
        Assert.Equal("#fafafa", ThemedCss(NativeStates.None, "prefers-color-scheme", "light")["background"]);
        Assert.Equal("#fafafa", ThemedCss(NativeStates.None)["background"]);
        // A choice wins over the system's preference, both ways.
        Assert.Equal("#fafafa", ThemedCss(NativeStates.None, "data-theme", "light", "prefers-color-scheme", "dark")
            ["background"]);
        Assert.Equal("#000000", ThemedCss(NativeStates.None, "data-theme", "dark", "prefers-color-scheme", "light")
            ["background"]);
        // Another value of the attribute is neither theme: the plain declarations.
        Assert.Equal("#ffffff", ThemedCss(NativeStates.None, "data-theme", "sepia", "prefers-color-scheme", "dark")
            ["background"]);
    }

    [Fact]
    public void AThemeWinsOverPlainBreakpointAndPlatformDeclarationsAndLosesToAState()
    {
        // Light: the breakpoint's colour over the base's; on macOS the platform's over both.
        Assert.Equal("#333333", ThemedCss(NativeStates.None, "data-theme", "light")["color"]);
        Assert.Equal("#444444", ThemedCss(NativeStates.None, "data-theme", "light", "data-platform", "macos")["color"]);
        // Dark: the theme's over the base's, the breakpoint's and the platform's (themes come after platforms).
        Assert.Equal("#eeeeee", ThemedCss(NativeStates.None, "data-theme", "dark")["color"]);
        Assert.Equal("#eeeeee", ThemedCss(NativeStates.None, "data-theme", "dark", "data-platform", "macos")["color"]);
        Assert.Equal("#eeeeee", ThemedCss(NativeStates.None, "prefers-color-scheme", "dark", "data-platform", "macos")
            ["color"]);
        // As with a platform, a plain state wins over a theme's base, and the theme's own state over both.
        Assert.Equal("#222222", ThemedCss(NativeStates.Hover, "data-theme", "light")["color"]);
        Assert.Equal("#ffffff", ThemedCss(NativeStates.Hover, "data-theme", "dark")["color"]);
        Assert.Equal("#ffffff", ThemedCss(NativeStates.Hover, "prefers-color-scheme", "dark")["color"]);
    }

    [Theory]
    [InlineData("", "light", NativeStates.None)]
    [InlineData("macos desktop native", "light", NativeStates.Hover)]
    [InlineData("light", "light", NativeStates.None)]
    [InlineData("dark", "dark", NativeStates.None)]
    [InlineData("macos dark native", "dark", NativeStates.None)]
    [InlineData("macos dark native", "dark", NativeStates.Hover)]
    public void NativelyTheThemeIsLightUnlessTheHostNamesDark(string platform, string theme, NativeStates states)
    {
        MossCompilation moss = NativeStyleResolverTests.Compile(Themed);
        Dictionary<string, string> native = new Dictionary<string, string>();
        foreach (LilyFrame.Style.Moss.Semantics.ResolvedDeclaration declaration in NativeStyleResolver
                     .ActiveDeclarations(moss.Styles, moss.Styles.FindStyle("card")!, 800, states, platform))
        {
            native[declaration.Property.MossName] = declaration.Value.ToCss();
        }

        string[] root = platform.Contains("macos", StringComparison.Ordinal)
            ? new[] { "data-theme", theme, "data-platform", "macos" }
            : new[] { "data-theme", theme };
        Assert.Equal(ThemedCss(states, root).OrderBy(pair => pair.Key), native.OrderBy(pair => pair.Key));
        Assert.Equal(theme == "dark" ? "#000000" : "#fafafa", native["background"]);
        Assert.Equal(new[] { "light" }, MossPlatforms.ActiveNames(""));
        Assert.Equal(new[] { "macos", "native", "dark" }, MossPlatforms.ActiveNames("dark macos native"));
    }

    [Fact]
    public void AThemeBlockGoesWhereAPlatformBlockGoesAndItsNamesAreReserved()
    {
        // In a variant, an option and a `when`; each stays in its part's layer.
        MossCompilation moss = NativeStyleResolverTests.Compile("""
            style s {
                color: #111111
                @dark { color: #222222 }
                variant on { color: #333333; @dark { color: #444444 } }
                variant kind: a | b { b { @dark { color: #555555 } } }
                when on and kind.b { @dark { color: #666666 } }
            }
            """);
        CssEmission emission = AtomicCssEmitter.Emit(moss.Styles);
        LayeredCss model = LayeredCss.Parse(emission.Css);
        Dictionary<string, string> dark = new Dictionary<string, string> { ["data-theme"] = "dark" };
        Dictionary<string, string> light = new Dictionary<string, string> { ["data-theme"] = "light" };
        string ColorOf(Dictionary<string, string> root, params string[] pairs)
        {
            Dictionary<string, string> values = new Dictionary<string, string>();
            for (int index = 0; index < pairs.Length; index += 2)
            {
                values.Add(pairs[index], pairs[index + 1]);
            }

            return model.Cascade(emission.ClassesFor("s", values), 800, NativeStates.None, root)["color"];
        }

        Assert.Equal("#222222", ColorOf(dark));
        Assert.Equal("#444444", ColorOf(dark, "on", "true"));
        // The variant's plain colour is in a higher layer than the base's dark colour.
        Assert.Equal("#333333", ColorOf(light, "on", "true"));
        Assert.Equal("#555555", ColorOf(dark, "kind", "b"));
        Assert.Equal("#666666", ColorOf(dark, "on", "true", "kind", "b"));
        Assert.Equal(new[] { "lf-base", "lf-variants.v0", "lf-variants.v1", "lf-combos.c0" }, model.Rules
            .Where(rule => rule.Selector.StartsWith(":where(:root)[data-theme=dark]", StringComparison.Ordinal))
            .Select(rule => rule.Layer).ToArray());
        // Reserved, as the platforms' names; a theme block is not allowed where a platform block is not.
        Assert.Contains(MossCompiler.Compile("breakpoints { compact: 0px; dark: 900px }").Diagnostics,
            d => d.Code == "LF1113" && d.Message.Contains("names a theme", StringComparison.Ordinal));
        Assert.Contains(MossCompiler.Compile("style s { :hover { @dark { color: #111111 } } }").Diagnostics,
            d => d.Code == "LF1013");
        Assert.Contains(MossCompiler.Compile("style s { @medium { @dark { color: #111111 } } }").Diagnostics,
            d => d.Code == "LF1013");
    }

    [Fact]
    public void NativeIsEveryRootThatIsNotTheWeb()
    {
        CssEmission emission = AtomicCssEmitter.Emit(NativeStyleResolverTests.Compile(
            "style s { height: 1px; @native { height: 2px } @web { height: 3px } }").Styles);
        LayeredCss model = LayeredCss.Parse(emission.Css);

        string Height(params string[] attributes)
        {
            Dictionary<string, string> root = new Dictionary<string, string>();
            for (int index = 0; index < attributes.Length; index += 2)
            {
                root.Add(attributes[index], attributes[index + 1]);
            }

            return model.Cascade(emission.ClassesFor("s"), 800, NativeStates.None, root)["height"];
        }

        Assert.Equal("3px", Height("data-platform", "web"));
        Assert.Equal("2px", Height("data-platform", "macos"));
        Assert.Equal("2px", Height("data-platform", "android", "data-form-factor", "mobile"));
        // A root no host marked is not the web: native.
        Assert.Equal("2px", Height());
    }

    [Fact]
    public void AWindowsGenerationAppliesNativelyAndSaysItHasNoWebAttribute()
    {
        MossCompilation moss = MossCompiler.Compile("style s { @windows11 { height: 2px } @windows { width: 1px } }",
            "p.moss");

        // Information, not an error: the block is valid and applies natively (EachPlatformTakesItsBlocksNatively).
        Assert.True(moss.IsSuccess);
        LilyFrame.Model.Diagnostics.LfDiagnostic info = Assert.Single(moss.Diagnostics);
        Assert.Equal("LF1134", info.Code);
        Assert.Equal(LilyFrame.Model.Diagnostics.LfSeverity.Info, info.Severity);
        Assert.Contains("@windows11", info.Message);
        Assert.Contains("data-platform-version", info.Help);
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == "LF1134");
        Assert.True(MossPlatforms.WebAttributeIsUnset("windows10"));
        Assert.False(MossPlatforms.WebAttributeIsUnset("windows"));
        // The rule is emitted under an attribute of its own, so that it never applies to every Windows.
        string css = AtomicCssEmitter.Emit(moss.Styles).Css;
        Assert.Contains("[data-platform-version=windows11] .", css);
        Assert.Contains("[data-platform=windows] .", css);
    }

    [Fact]
    public void APlatformsNameIsNotABreakpoints()
    {
        MossCompilation moss = MossCompiler.Compile("breakpoints {\n    compact: 0px\n    macos: 900px\n}\nstyle s { height: 1px }", "p.moss");
        Assert.Contains(moss.Diagnostics, d => d.Code == "LF1113" && d.Message.Contains("names a platform", StringComparison.Ordinal));
        Assert.True(MossPlatforms.IsPlatform("windows11"));
        Assert.True(MossPlatforms.Matches("windows", "windows windows11 native"));
        Assert.False(MossPlatforms.Matches("macos", "windows windows11 native"));
        foreach (string platform in MossPlatforms.Names)
        {
            Assert.Contains(MossCompiler.Compile($"breakpoints {{ compact: 0px; {platform}: 900px }}").Diagnostics,
                d => d.Code == "LF1113" && d.Message.Contains(
                    MossPlatforms.IsTheme(platform) ? "names a theme" : "names a platform", StringComparison.Ordinal));
        }
    }
}
