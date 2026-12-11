using System.Collections.Immutable;
using System.Globalization;
using System.Text;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;

namespace LilyFrame.Tests;

public sealed class MossKeyframeContractTests
{
    [Theory]
    [InlineData("from { overflow: visible } 0% { ellipsis: true }")]
    [InlineData("to { overflow: visible } 100% { ellipsis: true }")]
    [InlineData("from, 50% { overflow: visible } 50%, to { ellipsis: true }")]
    [InlineData("0.00001% { overflow: visible } from { ellipsis: true }")]
    public void EffectsFromDifferentPropertiesAtTheSameEmittedOffsetAreRejected(string frames)
    {
        MossCompilation compilation = Compile("@keyframes fade { " + frames + " } style x { animation: fade 1s }");
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1122");
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" });
        Assert.False(composed.IsSuccess);
        Assert.Empty(composed.Css);
        Assert.Empty(composed.Classes);
        Assert.Contains(composed.Diagnostics, diagnostic => diagnostic.Code == "LF1122");
    }

    [Fact]
    public void DottedKeyframeNamesUseOneCssIdentifierInDeclarationAndAnimation()
    {
        MossCompilation compilation = Compile("@keyframes fade.in { from { opacity: 0 } to { opacity: 1 } } " +
            "style x { animation: fade.in 1s }");
        foreach (string css in new[] { AtomicCssEmitter.Emit(compilation.Styles).Css,
                     MossStyleComposer.Compose(compilation, new[] { "x" }).Css })
        {
            Assert.Contains("@keyframes lf-kf-fade\\2e in{", css, StringComparison.Ordinal);
            Assert.Contains("animation:lf-kf-fade\\2e in ", css, StringComparison.Ordinal);
        }
    }

    [Fact]
    public void AtomicStyleMappingMustBeRegisteredBeforeItsDelegateCanRun()
    {
        MossCompilation compilation = Compile("style x { opacity: 1 }");
        ResolvedStyle style = compilation.Styles.Styles[0];
        ResolvedDeclaration declaration = style.Base.Declarations[0];
        int invocations = 0;
        PropertyDefinition custom = declaration.Property with
        {
            EmitCss = (_, _) =>
            {
                invocations++;
                return ImmutableArray.Create(new CssDeclaration("opacity", "1;} .proof{color:red"));
            },
        };
        ResolvedBlock block = style.Base with
        {
            Declarations = ImmutableArray.Create(declaration with { Property = custom }),
        };
        ResolvedStyleSheet sheet = compilation.Styles with
        {
            Styles = ImmutableArray.Create(style with { Blocks = ImmutableArray.Create(block) }),
        };
        CssEmission emission = AtomicCssEmitter.Emit(sheet);
        Assert.Equal(0, invocations);
        AssertFailure(emission, "LF1123");
    }

    [Fact]
    public void DefaultTokenArrayIsEquivalentToAnEmptyArray()
    {
        ResolvedStyleSheet sheet = Compile("style x { color: #fff }").Styles;
        CssEmission expected = AtomicCssEmitter.Emit(sheet);
        CssEmission actual = AtomicCssEmitter.Emit(sheet with { Tokens = default });
        Assert.True(actual.IsSuccess);
        Assert.Equal(expected.Css, actual.Css);
        Assert.Equal(expected.ClassesFor("x").ToArray(), actual.ClassesFor("x").ToArray());
    }

    [Fact]
    public void DefaultDiagnosticsRepresentNoErrors()
    {
        CssEmission emission = new CssEmission("", ImmutableSortedDictionary<string, ImmutableArray<string>>.Empty)
        {
            Diagnostics = default,
        };
        Assert.True(emission.IsSuccess);
    }

    [Theory]
    [InlineData("from { overflow: visible } to { ellipsis: true }")]
    [InlineData("from, 25% { overflow: visible } 50%, to { ellipsis: true }")]
    [InlineData("from { opacity: 0 } 0% { opacity: 0 }")]
    [InlineData("from { opacity: 0 } 0% { opacity: 1 }")]
    [InlineData("from { overflow: visible } 0% { ellipsis: false }")]
    [InlineData("from { outline: 1px #fff offset 2px } 0% { outline: none }")]
    [InlineData("from { overflow: visible } to { ellipsis: true } from { overflow: hidden }")]
    public void SeparateOffsetsAndRepeatedCanonicalPropertiesRemainValid(string frames)
    {
        MossCompilation compilation = Compile("@keyframes fade { " + frames + " } style x { animation: fade 1s }");
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles);
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" });
        Assert.True(atomic.IsSuccess, string.Join("\n", atomic.Diagnostics));
        Assert.True(composed.IsSuccess, string.Join("\n", composed.Diagnostics));
    }

    [Fact]
    public void MultiSelectorBlocksKeepTheirSelectorsAndHistoricalStableOutputOrder()
    {
        MossCompilation compilation = Compile("@keyframes fade { " +
            "50%, to { opacity: 0.1 } from, to { opacity: 0.2 } to { opacity: 0.3 } to { opacity: 0.3 } } " +
            "style x { animation: fade 1s }");
        const string expected = "@keyframes lf-kf-fade{0%, 100%{opacity:0.2;}" +
            "50%, 100%{opacity:0.1;}100%{opacity:0.3;}100%{opacity:0.3;}}";
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles);
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" });
        Assert.True(atomic.IsSuccess);
        Assert.True(composed.IsSuccess);
        Assert.EndsWith(expected, atomic.Css, StringComparison.Ordinal);
        Assert.Contains(expected, composed.Css, StringComparison.Ordinal);
        // No flattening or deduplication: all four blocks still participate in the browser's emitted-block cascade.
        Assert.Equal(4, atomic.Css.Split("{opacity:0.", StringSplitOptions.None).Length - 1);
    }

    [Fact]
    public void CrossBlockOverlapIsRejectedEvenWhenValuesAgreeOrAnIntermediateGroupOmitsTheEffect()
    {
        foreach (string frames in new[]
                 {
                     "from { overflow: hidden } 0% { ellipsis: true }",
                     "from { ellipsis: true } 0% { ellipsis: false } 0% { overflow: visible }",
                     "from, 50% { ellipsis: true } 50% { overflow: visible }",
                 })
        {
            AssertFailure(AtomicCssEmitter.Emit(Compile("@keyframes fade { " + frames + " }").Styles), "LF1122");
        }
    }

    [Theory]
    [InlineData("fade", "lf-kf-fade")]
    [InlineData("fade-in", "lf-kf-fade-in")]
    [InlineData("fade_in", "lf-kf-fade_in")]
    [InlineData("_fade", "lf-kf-_fade")]
    [InlineData("fade.in", "lf-kf-fade\\2e in")]
    [InlineData("fade.a9", "lf-kf-fade\\2e a9")]
    [InlineData("none", "lf-kf-none")]
    public void SourceNamesMapToValidDistinctIdentifiersAndReferences(string name, string expected)
    {
        MossCompilation compilation = Compile($"@keyframes {name} {{ from {{ opacity: 0 }} }} " +
            $"style x {{ animation: {name} 1s }}");
        Assert.Equal(expected, CssEmitContext.Default.KeyframesName(name));
        Assert.Equal("lf-kf-" + name, DecodeIdentifier(expected));
        foreach (string css in new[] { AtomicCssEmitter.Emit(compilation.Styles).Css,
                     MossStyleComposer.Compose(compilation, new[] { "x" }).Css })
        {
            Assert.Contains("@keyframes " + expected + "{", css, StringComparison.Ordinal);
            Assert.Contains("animation:" + expected + " ", css, StringComparison.Ordinal);
        }
    }

    [Fact]
    public void EscapingIsInjectiveForDotsHyphensUnderscoresAndEscapeLikeNames()
    {
        string[] names = { "fade.in", "fade-in", "fade_in", "fade\\2e in", "café", "Élan.🐸", "\ufffd" };
        string[] emitted = names.Select(CssEmitContext.Default.KeyframesName).ToArray();
        Assert.Equal(names.Length, emitted.Distinct(StringComparer.Ordinal).Count());
        for (int index = 0; index < names.Length; index++)
        {
            Assert.Equal("lf-kf-" + names[index], DecodeIdentifier(emitted[index]));
        }

        MossCompilation compilation = Compile("@keyframes fade.in { from { opacity: 0 } } " +
            "@keyframes fade-in { from { opacity: 0.5 } } @keyframes fade_in { from { opacity: 1 } } " +
            "style dotted { animation: fade.in 1s } style dashed { animation: fade-in 1s } " +
            "style underscored { animation: fade_in 1s }");
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(atomic.IsSuccess);
        Assert.Equal(3, atomic.Css.Split("@keyframes ", StringSplitOptions.None).Length - 1);
        Assert.Equal(3, new[] { "dotted", "dashed", "underscored" }
            .Select(name => Assert.Single(atomic.ClassesFor(name))).Distinct(StringComparer.Ordinal).Count());
    }

    [Fact]
    public void DottedNamesResolveThroughTokensExtendsAndConditionalAnimationReferences()
    {
        MossCompilation compilation = Compile("tokens { motion: fade.in 1s } " +
            "@keyframes fade.in { from { opacity: 0 } } style parent { animation: motion } " +
            "style child extends parent { @compact { animation: fade.in 2s } }");
        Assert.Equal("fade.in", Assert.IsType<AnimationValue>(
            compilation.Styles.FindStyle("child")!.Base.Declarations[0].Value).Keyframes);
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1125");
        CssTokenExports exports = CssTokenExports.Default.WithProperty("motion", "animation");
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles, exports);
        Assert.True(atomic.IsSuccess);
        Assert.Contains("--lf-motion:lf-kf-fade\\2e in 1000ms", atomic.Css, StringComparison.Ordinal);
        Assert.Contains("animation:lf-kf-fade\\2e in 2000ms", atomic.Css, StringComparison.Ordinal);
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "parent" }, exports);
        Assert.True(composed.IsSuccess);
        Assert.Contains("animation:lf-kf-fade\\2e in 1000ms", composed.Css, StringComparison.Ordinal);
    }

    [Fact]
    public void DeclaredTokenPriorityAndUnknownDottedTokenDiagnosticsArePreserved()
    {
        MossCompilation compilation = Compile("tokens { fade.in: other 2s } " +
            "@keyframes fade.in { from { opacity: 0 } } @keyframes other { from { opacity: 1 } } " +
            "style x { animation: fade.in }");
        Assert.Equal("other", Assert.IsType<AnimationValue>(
            compilation.Styles.FindStyle("x")!.Base.Declarations[0].Value).Keyframes);
        Assert.Contains(MossCompiler.Compile("style x { animation: missing.in 1s }").Diagnostics,
            diagnostic => diagnostic.Code == "LF1103");
    }

    [Fact]
    public void LexerStillRejectsUnicodeIdentifiersWhilePublicUnicodeNamesCanBeSerialized()
    {
        MossCompilation rejected = MossCompiler.Compile("@keyframes café { from { opacity: 0 } }");
        Assert.False(rejected.IsSuccess);
        Assert.Contains(rejected.Diagnostics, diagnostic => diagnostic.Code == "LF1001");
        MossCompilation compilation = Compile("@keyframes fade { from { opacity: 0 } } style x { animation: fade 1s }");
        ResolvedStyle style = compilation.Styles.Styles[0];
        ResolvedDeclaration declaration = style.Base.Declarations[0];
        const string name = "Élan.🐸";
        compilation = compilation with
        {
            Styles = compilation.Styles with
            {
                Keyframes = ImmutableArray.Create(compilation.Styles.Keyframes[0] with { Name = name }),
                Styles = ImmutableArray.Create(style with
                {
                    Blocks = ImmutableArray.Create(style.Base with
                    {
                        Declarations = ImmutableArray.Create(declaration with
                        {
                            Value = Assert.IsType<AnimationValue>(declaration.Value) with { Keyframes = name },
                        }),
                    }),
                }),
            },
        };
        string identifier = CssEmitContext.Default.KeyframesName(name);
        Assert.Equal("lf-kf-" + name, DecodeIdentifier(identifier));
        foreach (string css in new[] { AtomicCssEmitter.Emit(compilation.Styles).Css,
                     MossStyleComposer.Compose(compilation, new[] { "x" }).Css })
        {
            Assert.Contains("@keyframes " + identifier + "{", css, StringComparison.Ordinal);
            Assert.Contains("animation:" + identifier + " ", css, StringComparison.Ordinal);
        }
    }

    [Fact]
    public void StandardLegacyStylesRetainTheirIndependentAtomBehavior()
    {
        MossCompilation compilation = Compile("style x { overflow: visible; ellipsis: true; " +
            ":hover { color: #fff } @compact { padding: 1px } }");
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(atomic.IsSuccess);
        Assert.Contains("overflow:visible;", atomic.Css, StringComparison.Ordinal);
        Assert.Contains("overflow:hidden;", atomic.Css, StringComparison.Ordinal);
        Assert.Contains(":hover", atomic.Css, StringComparison.Ordinal);
        Assert.Contains("@media", atomic.Css, StringComparison.Ordinal);
        Assert.NotEmpty(atomic.ClassesFor("x"));
    }

    [Fact]
    public void CustomMappingsInAnyStyleConditionFailWithoutPartialOutputOrInvocation()
    {
        MossCompilation compilation = Compile("style good { color: #fff } " +
            "style x { :hover { opacity: 1 } @compact { opacity: 0.5 } }");
        ResolvedStyle style = compilation.Styles.FindStyle("x")!;
        foreach (ResolvedBlock selected in style.Blocks.Where(block => !block.Declarations.IsEmpty))
        {
            ResolvedDeclaration declaration = selected.Declarations[0];
            int invocations = 0;
            PropertyDefinition custom = declaration.Property with
            {
                EmitCss = (_, _) =>
                {
                    invocations++;
                    return ImmutableArray.Create(new CssDeclaration("color", "red"));
                },
            };
            ResolvedBlock changed = selected with
            {
                Declarations = ImmutableArray.Create(declaration with { Property = custom }),
            };
            ResolvedStyle changedStyle = style with
            {
                Blocks = style.Blocks.Select(block => block == selected ? changed : block).ToImmutableArray(),
            };
            CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles with
            {
                Styles = ImmutableArray.Create(compilation.Styles.FindStyle("good")!, changedStyle),
            });
            Assert.Equal(0, invocations);
            AssertFailure(emission, "LF1123");
        }
    }

    [Fact]
    public void DefaultTopLevelCollectionsAndCompilationDiagnosticsAreNormalizedByBothPaths()
    {
        MossCompilation compilation = Compile("") with { Diagnostics = default };
        compilation = compilation with
        {
            Styles = compilation.Styles with { Tokens = default, Styles = default, Keyframes = default,
                Breakpoints = default },
        };
        Assert.True(compilation.IsSuccess);
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(atomic.IsSuccess);
        Assert.Empty(atomic.Css);
        MossComposition composed = MossStyleComposer.Compose(compilation, Array.Empty<string>());
        Assert.True(composed.IsSuccess);
        Assert.Empty(composed.Css);
        Assert.True((composed with { Diagnostics = default }).IsSuccess);
    }

    [Fact]
    public void DefaultNestedOptionalCollectionsAreEmptyButRequiredFrameSelectorsAreErrors()
    {
        MossCompilation compilation = Compile("style x { color: #fff } @keyframes fade { from { opacity: 0 } }");
        ResolvedStyle style = compilation.Styles.Styles[0];
        ResolvedKeyframes keyframes = compilation.Styles.Keyframes[0];
        ResolvedStyleSheet valid = compilation.Styles with
        {
            Styles = ImmutableArray.Create(style with { Blocks = default }),
            Keyframes = ImmutableArray.Create(keyframes with
            {
                Frames = ImmutableArray.Create(keyframes.Frames[0] with { Declarations = default }),
            }),
        };
        CssEmission atomic = AtomicCssEmitter.Emit(valid);
        Assert.True(atomic.IsSuccess);
        Assert.Contains("@keyframes lf-kf-fade{0%{}}", atomic.Css, StringComparison.Ordinal);
        Assert.True(MossStyleComposer.Compose(compilation with { Styles = valid }, new[] { "x" }).IsSuccess);
        AssertFailure(AtomicCssEmitter.Emit(valid with
        {
            Keyframes = ImmutableArray.Create(keyframes with { Frames = default }),
        }), "LF1116");
        AssertFailure(AtomicCssEmitter.Emit(valid with
        {
            Keyframes = ImmutableArray.Create(keyframes with
            {
                Frames = ImmutableArray.Create(keyframes.Frames[0] with { Offsets = default }),
            }),
        }), "LF1116");
    }

    [Theory]
    [InlineData(double.NaN)]
    [InlineData(double.PositiveInfinity)]
    [InlineData(-1)]
    [InlineData(101)]
    public void InvalidPublicOffsetsFailWithDiagnosticsInsteadOfInvalidCss(double offset)
    {
        MossCompilation compilation = Compile("@keyframes fade { from { opacity: 0 } }");
        ResolvedKeyframes keyframes = compilation.Styles.Keyframes[0];
        ResolvedStyleSheet sheet = compilation.Styles with
        {
            Keyframes = ImmutableArray.Create(keyframes with
            {
                Frames = ImmutableArray.Create(keyframes.Frames[0] with { Offsets = ImmutableArray.Create(offset) }),
            }),
        };
        AssertFailure(AtomicCssEmitter.Emit(sheet), "LF1116");
        Assert.False(MossStyleComposer.Compose(compilation with { Styles = sheet }, Array.Empty<string>()).IsSuccess);
    }

    [Theory]
    [InlineData("")]
    [InlineData("bad\0name")]
    public void NonRepresentablePublicNamesAreRejectedInsteadOfLossilyColliding(string name)
    {
        MossCompilation compilation = Compile("@keyframes fade { from { opacity: 0 } }");
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles with
        {
            Keyframes = ImmutableArray.Create(compilation.Styles.Keyframes[0] with { Name = name }),
        }), "LF1116");
    }

    [Fact]
    public void LoneUtf16SurrogatesInPublicNamesAreNotNormalizedIntoAnotherIdentifier()
    {
        // Construct in method IL, not InlineData's UTF-8 attribute metadata, which replaces lone surrogates.
        foreach (string name in new[] { "bad\ud800name", "bad\udc00name" })
        {
            Assert.Contains(name, char.IsSurrogate);
            MossCompilation compilation = Compile("@keyframes fade { from { opacity: 0 } }");
            AssertFailure(AtomicCssEmitter.Emit(compilation.Styles with
            {
                Keyframes = ImmutableArray.Create(compilation.Styles.Keyframes[0] with { Name = name }),
            }), "LF1116");
        }
    }

    [Fact]
    public void MultiSelectorAuditInvokesEachApprovedMappingOnlyOnce()
    {
        MossCompilation compilation = Compile("@keyframes fade { from, 50%, to { opacity: 0.5 } }");
        ResolvedKeyframes keyframes = compilation.Styles.Keyframes[0];
        ResolvedKeyframe frame = keyframes.Frames[0];
        int invocations = 0;
        frame = frame with
        {
            Declarations = ImmutableArray.Create(frame.Declarations[0] with
            {
                Value = new CountingStyleValue(() => invocations++),
            }),
        };
        compilation = compilation with
        {
            Styles = compilation.Styles with
            {
                Keyframes = ImmutableArray.Create(keyframes with { Frames = ImmutableArray.Create(frame) }),
            },
        };
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(atomic.IsSuccess);
        Assert.Equal(1, invocations);
        Assert.Contains("0%, 50%, 100%{opacity:0.5;}", atomic.Css, StringComparison.Ordinal);
        invocations = 0;
        Assert.True(MossStyleComposer.Compose(compilation, Array.Empty<string>()).IsSuccess);
        Assert.Equal(1, invocations);
    }

    private sealed record CountingStyleValue(Action Count) : StyleValue
    {
        public override string ToCss()
        {
            Count();
            return "0.5";
        }
    }

    [Fact]
    public void NonRepresentablePublicAnimationReferenceFailsBeforeIdentifierSerialization()
    {
        MossCompilation compilation = Compile("@keyframes fade { from { opacity: 0 } } style x { animation: fade 1s }");
        ResolvedStyle style = compilation.Styles.Styles[0];
        ResolvedDeclaration declaration = style.Base.Declarations[0];
        foreach (string name in new[] { "", "bad\0name", "bad\ud800name" })
        {
            MossCompilation changed = compilation with
            {
                Styles = compilation.Styles with
                {
                    Styles = ImmutableArray.Create(style with
                    {
                        Blocks = ImmutableArray.Create(style.Base with
                        {
                            Declarations = ImmutableArray.Create(declaration with
                            {
                                Value = Assert.IsType<AnimationValue>(declaration.Value) with { Keyframes = name },
                            }),
                        }),
                    }),
                },
            };
            AssertFailure(AtomicCssEmitter.Emit(changed.Styles), "LF1116");
            MossComposition composed = MossStyleComposer.Compose(changed, new[] { "x" });
            Assert.False(composed.IsSuccess);
            Assert.Empty(composed.Css);
            Assert.Empty(composed.Classes);
            Assert.Contains(composed.Diagnostics, diagnostic => diagnostic.Code == "LF1116");
        }
    }

    [Fact]
    public void MissingPublicBreakpointProducesADiagnosticRatherThanFirstThrowing()
    {
        MossCompilation compilation = Compile("style x { @compact { color: #fff } }");
        AssertFailure(AtomicCssEmitter.Emit(compilation.Styles with { Breakpoints = default }), "LF1112");
    }

    // Independent CSS Syntax identifier-token consumer for the finite emitted identifier cases, not a browser.
    private static string DecodeIdentifier(string css)
    {
        StringBuilder text = new StringBuilder();
        for (int index = 0; index < css.Length;)
        {
            char c = css[index++];
            if (c != '\\')
            {
                Assert.True(char.IsAsciiLetterOrDigit(c) || c is '-' or '_' || c >= 0xa0,
                    $"unescaped non-identifier character U+{(int)c:X4}");
                text.Append(c);
                continue;
            }

            int start = index;
            while (index < css.Length && index - start < 6 && Uri.IsHexDigit(css[index]))
            {
                index++;
            }

            Assert.True(index > start);
            int scalar = int.Parse(css[start..index], NumberStyles.HexNumber, CultureInfo.InvariantCulture);
            Assert.True(scalar > 0 && scalar <= 0x10ffff && scalar is not (>= 0xd800 and <= 0xdfff));
            text.Append(char.ConvertFromUtf32(scalar));
            if (index < css.Length && css[index] == ' ')
            {
                index++;
            }
        }

        return text.ToString();
    }

    [Fact]
    public void ManualCssomFixtureMatchesActualCompilerAndEmitterOutput()
    {
        string directory = Path.Combine(AppContext.BaseDirectory, "Fixtures");
        string source = File.ReadAllText(Path.Combine(directory, "keyframe-contract.moss"));
        // (Line ends as the emitter writes them: a checkout with core.autocrlf makes the fixture's CRLF.)
        string expected = File.ReadAllText(Path.Combine(directory, "keyframe-contract.css")).ReplaceLineEndings("\n");
        CssEmission emission = AtomicCssEmitter.Emit(Compile(source).Styles);
        Assert.True(emission.IsSuccess);
        Assert.Equal(expected, emission.Css + "\n");
    }

    private static MossCompilation Compile(string source)
    {
        MossCompilation compilation = MossCompiler.Compile(source, "keyframe-contract.moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        return compilation;
    }

    private static void AssertFailure(CssEmission emission, string code)
    {
        Assert.False(emission.IsSuccess);
        Assert.Empty(emission.Css);
        Assert.Empty(emission.ClassesByStyle);
        Assert.Contains(emission.Diagnostics, diagnostic => diagnostic.Code == code && diagnostic.IsError);
    }
}
