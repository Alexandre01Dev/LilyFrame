using System.Collections.Immutable;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Values;

namespace LilyFrame.Tests;

public sealed class MossTokenExportTests
{
    private const string MOTION = "tokens { motion: fade.in 1s } " +
        "@keyframes fade.in { from { opacity: 0 } } style x { animation: motion }";

    [Fact]
    public void UntypedKeyframeTokenCannotSilentlyExportADifferentAnimationValue()
    {
        MossCompilation compilation = Compile(MOTION);
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        AssertFailure(emission, "LF1125");
        Assert.All(emission.Diagnostics, diagnostic =>
        {
            Assert.False(string.IsNullOrWhiteSpace(diagnostic.Why));
            Assert.False(string.IsNullOrWhiteSpace(diagnostic.Help));
        });
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" });
        Assert.False(composed.IsSuccess);
        Assert.Empty(composed.Css);
        Assert.Empty(composed.Classes);
        Assert.Contains(composed.Diagnostics, diagnostic => diagnostic.Code == "LF1125");
    }

    [Fact]
    public void PublicAnimationValueMustReferenceAnExistingKeyframeDefinition()
    {
        MossCompilation compilation = Compile("style x { animation: fade 1s } " +
            "@keyframes fade { from { opacity: 0 } }");
        ResolvedStyle style = compilation.Styles.Styles[0];
        ResolvedDeclaration declaration = style.Base.Declarations[0];
        compilation = compilation with
        {
            Styles = compilation.Styles with
            {
                Styles = ImmutableArray.Create(style with
                {
                    Blocks = ImmutableArray.Create(style.Base with
                    {
                        Declarations = ImmutableArray.Create(declaration with
                        {
                            Value = Assert.IsType<AnimationValue>(declaration.Value) with { Keyframes = "ghost" },
                        }),
                    }),
                }),
            },
        };
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1115");
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" });
        Assert.False(composed.IsSuccess);
        Assert.Empty(composed.Css);
        Assert.Contains(composed.Diagnostics, diagnostic => diagnostic.Code == "LF1115");
    }

    [Fact]
    public void ExplicitAnimationExportUsesTheSameMappedValueAsTheClassWithoutChangingTypedExpansion()
    {
        MossCompilation compilation = Compile(MOTION);
        CssTokenExports exports = CssTokenExports.None.WithProperty("motion", "animation");
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles, exports);
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" }, exports);
        Assert.True(atomic.IsSuccess, string.Join("\n", atomic.Diagnostics));
        Assert.True(composed.IsSuccess, string.Join("\n", composed.Diagnostics));
        const string mapped = "lf-kf-fade\\2e in 1000ms ease 0ms 1 normal none";
        foreach (string css in new[] { atomic.Css, composed.Css })
        {
            Assert.Contains("--lf-motion:" + mapped + ";", css, StringComparison.Ordinal);
            Assert.Contains("animation:" + mapped + ";", css, StringComparison.Ordinal);
            Assert.Contains("@keyframes lf-kf-fade\\2e in{", css, StringComparison.Ordinal);
            Assert.DoesNotContain("--lf-motion:fade.in", css, StringComparison.Ordinal);
        }

        Assert.Equal("fade.in 1s", compilation.Styles.FindToken("motion")!.Text);
        Assert.Equal("fade.in", Assert.IsType<AnimationValue>(
            compilation.Styles.FindStyle("x")!.Base.Declarations[0].Value).Keyframes);
        Assert.Equal(atomic.ClassesFor("x").ToArray(),
            AtomicCssEmitter.Emit(compilation.Styles, CssTokenExports.None).ClassesFor("x").ToArray());
        Assert.Equal(composed.Classes.ToArray(),
            MossStyleComposer.Compose(compilation, new[] { "x" }, CssTokenExports.None).Classes.ToArray());
    }

    [Fact]
    public void OmittingCssExportsPreservesTypedMossWithAnimationTokenFragmentsAndAliases()
    {
        MossCompilation compilation = Compile("tokens { name: fade.in; motion: name 1s } " +
            "@keyframes fade.in { from { opacity: 0 } } style x { animation: motion }");
        CssEmission omitted = AtomicCssEmitter.Emit(compilation.Styles, CssTokenExports.None);
        Assert.True(omitted.IsSuccess);
        Assert.DoesNotContain(":root", omitted.Css, StringComparison.Ordinal);
        Assert.Contains("animation:lf-kf-fade\\2e in ", omitted.Css, StringComparison.Ordinal);
        Assert.True(MossStyleComposer.Compose(compilation, new[] { "x" }, CssTokenExports.None).IsSuccess);
        CssEmission selected = AtomicCssEmitter.Emit(compilation.Styles,
            CssTokenExports.None.WithProperty("motion", "animation"));
        Assert.True(selected.IsSuccess);
        Assert.Contains("--lf-motion:lf-kf-fade\\2e in ", selected.Css, StringComparison.Ordinal);
        Assert.DoesNotContain("--lf-name:", selected.Css, StringComparison.Ordinal);
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles,
            CssTokenExports.Default.WithProperty("motion", "animation")), "LF1125");
    }

    [Fact]
    public void OneUntypedTokenCanStillExpandInSeveralPropertiesWithoutBlindCssRewriting()
    {
        MossCompilation compilation = Compile("tokens { name: fade.in } @keyframes fade.in { from { opacity: 0 } } " +
            "style animation { animation: name 1s } style text { fontFamily: name }");
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1125");
        CssEmission exportForFont = AtomicCssEmitter.Emit(compilation.Styles,
            CssTokenExports.None.WithProperty("name", "font-family"));
        Assert.True(exportForFont.IsSuccess);
        Assert.Contains("--lf-name:\"fade.in\";", exportForFont.Css, StringComparison.Ordinal);
        Assert.Contains("font-family:\"fade.in\";", exportForFont.Css, StringComparison.Ordinal);
        Assert.Contains("animation:lf-kf-fade\\2e in ", exportForFont.Css, StringComparison.Ordinal);
        Assert.DoesNotContain("--lf-name:lf-kf-", exportForFont.Css, StringComparison.Ordinal);
        // A fragment is not a complete animation value; no heuristic appends a duration or picks another meaning.
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles,
            CssTokenExports.None.WithProperty("name", "animation")), "LF1102");
    }

    [Fact]
    public void LiteralAndNonAnimationTokensKeepTheirOutputUnlessANameIsActuallyAmbiguous()
    {
        MossCompilation compilation = Compile("tokens { space: 4px; family: \"A fade.in family\"; " +
            "function: blur(2px); weight: 400 } @keyframes blur { from { opacity: 0 } } " +
            "@keyframes fade.in { from { opacity: 0 } } style x { padding: space }");
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(emission.IsSuccess);
        Assert.Contains("--lf-space:4px;", emission.Css, StringComparison.Ordinal);
        Assert.Contains("--lf-family:\"A fade.in family\";", emission.Css, StringComparison.Ordinal);
        Assert.Contains("--lf-function:blur(2px);", emission.Css, StringComparison.Ordinal);
        Assert.Contains("--lf-weight:400;", emission.Css, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("fade.in")]
    [InlineData("\"fade.in\"")]
    [InlineData("repeat(2, fade.in)")]
    public void MatchingNamesFailClosedWithoutGuessingEvenForStringsUnusedTokensOrNestedArguments(string value)
    {
        MossCompilation compilation = Compile("tokens { ambiguous: " + value + " } " +
            "@keyframes fade.in { from { opacity: 0 } } style x { opacity: 1 }");
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1125");
        Assert.False(MossStyleComposer.Compose(compilation, Array.Empty<string>()).IsSuccess);
        Assert.True(AtomicCssEmitter.Emit(compilation.Styles, CssTokenExports.None).IsSuccess);
    }

    [Theory]
    [InlineData("motion", "missing-property", "LF1125")]
    [InlineData("missing-token", "animation", "LF1103")]
    [InlineData("Motion", "animation", "LF1103")]
    [InlineData("motion", "fontFamily", "LF1102")]
    public void InvalidExportViewsFailWithDiagnosticsAndNoPartialCss(string token, string property, string code)
    {
        MossCompilation compilation = Compile(MOTION);
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles,
            CssTokenExports.None.WithProperty(token, property)), code);
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" },
            CssTokenExports.None.WithProperty(token, property));
        Assert.False(composed.IsSuccess);
        Assert.Empty(composed.Css);
        Assert.Empty(composed.Classes);
        Assert.Contains(composed.Diagnostics, diagnostic => diagnostic.Code == code);
    }

    [Theory]
    [InlineData("true", "ellipsis")]
    [InlineData("1px #fff offset 2px", "outline")]
    [InlineData("blur(2px)", "backdropFilter")]
    public void OneCustomPropertyCannotSilentlyDropMultiDeclarationMappingEffects(string value, string property)
    {
        MossCompilation compilation = Compile($"tokens {{ value: {value} }} style x {{ {property}: value }}");
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles,
            CssTokenExports.None.WithProperty("value", property)), "LF1125");
        Assert.True(AtomicCssEmitter.Emit(compilation.Styles, CssTokenExports.None).IsSuccess);
        Assert.True(MossStyleComposer.Compose(compilation, new[] { "x" }, CssTokenExports.None).IsSuccess);
    }

    [Fact]
    public void ExportPolicyIsDeterministicAndDoesNotMutateSharedDefaultInstances()
    {
        MossCompilation compilation = Compile("tokens { motion: fade.in 1s; font: \"fade.in\" } " +
            "@keyframes fade.in { from { opacity: 0 } } style x { animation: motion; fontFamily: font }");
        CssTokenExports first = CssTokenExports.Default.WithProperty("motion", "animation")
            .WithProperty("font", "fontFamily");
        CssTokenExports second = CssTokenExports.Default.WithProperty("font", "font-family")
            .WithProperty("motion", "animation");
        CssEmission one = AtomicCssEmitter.Emit(compilation.Styles, first);
        CssEmission two = AtomicCssEmitter.Emit(compilation.Styles, second);
        Assert.True(one.IsSuccess);
        Assert.Equal(one.Css, two.Css);
        Assert.Equal(one.Css, AtomicCssEmitter.Emit(compilation.Styles, first).Css);
        Assert.Empty(CssTokenExports.Default.PropertyByToken);
        Assert.False(CssTokenExports.None.IncludeUnspecified);
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1125");
    }

    [Fact]
    public void PublicTokenAnimationViewAlsoRejectsAGhostWithoutReparsingSyntheticSource()
    {
        MossCompilation compilation = Compile("tokens { motion: ghost 1s } style x { color: #fff }");
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles,
            CssTokenExports.None.WithProperty("motion", "animation"));
        AssertFailure(emission, "LF1115");
        Assert.Contains(emission.Diagnostics, diagnostic =>
            diagnostic.Message.Contains("ghost", StringComparison.Ordinal));
        Assert.All(emission.Diagnostics, diagnostic => Assert.Equal("token-export.moss", diagnostic.Location.FilePath));
    }

    [Fact]
    public void ExistingNormalizedTokenCollisionChecksAreNotBypassedByOmittingExports()
    {
        MossCompilation compilation = MossCompiler.Compile("tokens { color.text: #fff; color-text: #000 } " +
            "style x { color: color.text }");
        Assert.False(compilation.IsSuccess);
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles, CssTokenExports.None), "LF1124");
    }

    [Theory]
    [InlineData("fade")]
    [InlineData("fade-in")]
    [InlineData("fade_in")]
    [InlineData("fade.in")]
    public void ExplicitAnimationViewsAlsoCorrectTheNamespaceForPublishedSimpleNames(string name)
    {
        MossCompilation compilation = Compile($"tokens {{ motion: {name} 1s }} " +
            $"@keyframes {name} {{ from {{ opacity: 0 }} }} style x {{ animation: motion }}");
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1125");
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles,
            CssTokenExports.None.WithProperty("motion", "animation"));
        Assert.True(emission.IsSuccess);
        string nameInCss = LilyFrame.Style.Properties.CssEmitContext.Default.KeyframesName(name);
        Assert.Contains("--lf-motion:" + nameInCss + " ", emission.Css, StringComparison.Ordinal);
        Assert.Contains("@keyframes " + nameInCss + "{", emission.Css, StringComparison.Ordinal);
    }

    [Fact]
    public void ExternalVarFixtureIsTheActualExplicitExportOutputNotAHandRewrittenToken()
    {
        string directory = Path.Combine(AppContext.BaseDirectory, "Fixtures");
        MossCompilation compilation = Compile(File.ReadAllText(Path.Combine(directory, "token-export.moss")));
        CssTokenExports exports = CssTokenExports.Default.WithProperty("motion", "animation")
            .WithProperty("family", "fontFamily");
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1125");
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles, exports);
        Assert.True(emission.IsSuccess);
        // (Line ends as the emitter writes them: a checkout with core.autocrlf makes the fixture's CRLF.)
        Assert.Equal(File.ReadAllText(Path.Combine(directory, "token-export.css")).ReplaceLineEndings("\n"), emission.Css + "\n");
        string consumer = File.ReadAllText(Path.Combine(directory, "token-export-consumer.css"));
        Assert.Contains("animation: var(--lf-motion)", consumer, StringComparison.Ordinal);
        Assert.Contains("font-family: var(--lf-family)", consumer, StringComparison.Ordinal);
        Assert.True(MossStyleComposer.Compose(compilation, new[] { "x" }, exports).IsSuccess);
    }

    [Fact]
    public void InvalidPublicExportPolicyDataProducesDiagnosticsInsteadOfNullDereferences()
    {
        MossCompilation compilation = Compile(MOTION);
        // Deliberately violate nullable annotations to exercise the public configuration boundary.
        CssTokenExports[] invalid =
        {
            CssTokenExports.None with { PropertyByToken = null! },
            CssTokenExports.None.WithProperty("motion", null!),
        };
        foreach (CssTokenExports policy in invalid)
        {
            AssertFailure(AtomicCssEmitter.Emit(compilation.Styles, policy), "LF1125");
        }
    }

    [Fact]
    public void AnIdentifierSharedByKeyframesTransitionTargetAndFontKeepsItsExplicitPropertyMeaning()
    {
        MossCompilation compilation = Compile("tokens { effect: radius 1s; family: radius } " +
            "@keyframes radius { from { opacity: 0 } } style x { transition: effect; fontFamily: family }");
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1125");
        CssTokenExports exports = CssTokenExports.Default.WithProperty("effect", "transition")
            .WithProperty("family", "fontFamily");
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles, exports);
        Assert.True(emission.IsSuccess);
        Assert.Contains("--lf-effect:border-radius 1000ms ease;", emission.Css, StringComparison.Ordinal);
        Assert.Contains("--lf-family:radius;", emission.Css, StringComparison.Ordinal);
        Assert.DoesNotContain("--lf-effect:lf-kf-", emission.Css, StringComparison.Ordinal);
        Assert.Contains("@keyframes lf-kf-radius{", emission.Css, StringComparison.Ordinal);
    }

    private static MossCompilation Compile(string source)
    {
        MossCompilation compilation = MossCompiler.Compile(source, "token-export.moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        return compilation;
    }

    private static void AssertFailure(CssEmission emission, string code)
    {
        Assert.False(emission.IsSuccess);
        Assert.Empty(emission.Css);
        Assert.Empty(emission.ClassesByStyle);
        Assert.Contains(emission.Diagnostics, diagnostic => diagnostic.Code == code && diagnostic.IsError);
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == code);
    }
}
