using System.Collections.Immutable;
using System.Globalization;
using System.Text;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Moss.Semantics;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;

namespace LilyFrame.Tests;

public sealed class MossEmissionSafetyTests
{
    private const string PAYLOAD = "X\\\";color:red;} .proof{color:blue}/*";

    [Fact]
    public void FontAndTokenInjectionRemainInsideOneCssStringInBothEmitters()
    {
        MossCompilation compilation = Compile("tokens { family: " + MossString(PAYLOAD) + " } " +
            "style x { font-family: family }");
        Assert.Equal(PAYLOAD, Assert.IsType<FontFamilyValue>(
            compilation.Styles.FindStyle("x")!.Base.Declarations[0].Value).Families[0]);
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles);
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" });
        Assert.True(composed.IsSuccess);
        foreach (string css in new[] { atomic.Css, composed.Css })
        {
            AssertCssStringAfter(css, "--lf-family:", PAYLOAD);
            AssertCssStringAfter(css, "font-family:", PAYLOAD);
            string structure = WithoutStrings(css);
            Assert.DoesNotContain(".proof", structure, StringComparison.Ordinal);
            // (The atomic sheet's atom is in its lf-base layer: one block more.)
            int blocks = css == atomic.Css ? 3 : 2;
            Assert.Equal(blocks, structure.Count(c => c == '{'));
            Assert.Equal(blocks, structure.Count(c => c == '}'));
        }
    }

    [Fact]
    public void EveryEmittedKeyframeIsAuditedEvenWhenUnusedByTheSelectedStyle()
    {
        MossCompilation compilation = Compile("@keyframes fade { from { overflow: visible; ellipsis: true } } " +
            "style x { animation: fade 1s } style unused { padding: 1px }");
        foreach (string[] names in new[] { new[] { "x" }, new[] { "unused" }, Array.Empty<string>() })
        {
            MossComposition result = MossStyleComposer.Compose(compilation, names);
            Assert.False(result.IsSuccess);
            Assert.Empty(result.Css);
            Assert.Empty(result.Classes);
            Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == "LF1122");
        }
    }

    [Fact]
    public void NormalizedTokenNameCollisionIsAResolutionError()
    {
        MossCompilation compilation = MossCompiler.Compile("tokens { color.accent: #fff; color-accent: #000 } " +
            "style x { color: color.accent }");
        Assert.False(compilation.IsSuccess);
        Assert.Contains(compilation.Diagnostics, diagnostic => diagnostic.Code == "LF1124");
    }

    [Theory]
    [InlineData("a\\\"b", "\"a\\\\\\\"b\"")]
    [InlineData("tail\\", "\"tail\\\\\"")]
    [InlineData("\r\n\f\0", "\"\\d \\a \\c \\fffd \"")]
    [InlineData("\u0001aF09", "\"\\1 aF09\"")]
    [InlineData("\n1", "\"\\a 1\"")]
    [InlineData("\0F", "\"\\fffd F\"")]
    [InlineData("\t Z", "\"\\9  Z\"")]
    [InlineData("\u007f9\u0085a", "\"\\7f 9\\85 a\"")]
    [InlineData("É漢字 🐸 e\u0301", "\"É漢字 🐸 e\u0301\"")]
    [InlineData("", "\"\"")]
    [InlineData("12", "\"12\"")]
    [InlineData("</style> & <tag>", "\"</style> & <tag>\"")]
    public void DecodedStringsUseTheSameCanonicalCssSerializationEverywhere(string value, string expected)
    {
        Assert.Equal(expected, new StringAtom(value, new TextSpan(0, 0)).Text);
        Assert.Equal(expected, new FontFamilyValue(ImmutableArray.Create(value)).ToCss());
        MossCompilation compilation = WithDecodedFamily(value);
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles);
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" });
        Assert.True(atomic.IsSuccess);
        Assert.True(composed.IsSuccess);
        foreach (string css in new[] { atomic.Css, composed.Css })
        {
            Assert.Contains("--lf-family:" + expected + ";", css, StringComparison.Ordinal);
            Assert.Contains("font-family:" + expected + ";", css, StringComparison.Ordinal);
            AssertCssStringAfter(css, "--lf-family:", value.Replace("\0", "\ufffd", StringComparison.Ordinal));
            AssertCssStringAfter(css, "font-family:", value.Replace("\0", "\ufffd", StringComparison.Ordinal));
        }
    }

    [Fact]
    public void EveryControlHasATerminatedEscapeAndAllBackslashQuoteRunsStayInTheirString()
    {
        foreach (int scalar in Enumerable.Range(0, 32).Concat(Enumerable.Range(127, 33)))
        {
            string value = ((char)scalar) + "0Af ";
            string serialized = new StringAtom(value, new TextSpan(0, 0)).Text;
            int index = 0;
            Assert.Equal(value.Replace("\0", "\ufffd", StringComparison.Ordinal), ReadCssString(serialized, ref index));
            Assert.Equal(serialized.Length, index);
        }

        for (int count = 0; count <= 8; count++)
        {
            string value = new string('\\', count) + "\"" + PAYLOAD + new string('\\', count);
            MossCompilation compilation = Compile("tokens { family: " + MossString(value) + " } " +
                "style x { fontFamily: family }");
            AssertCssStringAfter(AtomicCssEmitter.Emit(compilation.Styles).Css, "font-family:", value);
            AssertCssStringAfter(MossStyleComposer.Compose(compilation, new[] { "x" }).Css, "--lf-family:", value);
            MossCompilation formatted = Compile(MossFormatter.Format(compilation.Syntax));
            Assert.Equal(compilation.Styles.FindToken("family")!.Text, formatted.Styles.FindToken("family")!.Text);
        }
    }

    [Fact]
    public void ExistingSimpleFontOutputAndUnicodeScalarsArePreserved()
    {
        Assert.Equal("Inter, sans-serif", new FontFamilyValue(ImmutableArray.Create("Inter", "sans-serif")).ToCss());
        string unicode = "É漢字 🐸 e\u0301 / tail\\";
        int index = 0;
        string serialized = new StringAtom(unicode, new TextSpan(0, 0)).Text;
        Assert.Equal(unicode, ReadCssString(serialized, ref index));
        Assert.Equal(serialized.Length, index);
        // CSS represents scalar values, not lone UTF-16 surrogates or NUL.
        Assert.Equal("\"\ufffdX\"", new StringAtom("\ud800X", new TextSpan(0, 0)).Text);
    }

    [Fact]
    public void InjectionInInheritedConditionalFontAndKeyframeAssetsIsAlsoQuoted()
    {
        MossCompilation compilation = Compile("tokens { family: " + MossString(PAYLOAD) + " } " +
            "style parent { :hover { fontFamily: family } @compact { fontFamily: family } } " +
            "style child extends parent { } @keyframes face { from { fontFamily: family } }");
        CssEmission atomic = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(atomic.IsSuccess);
        Assert.DoesNotContain(".proof", WithoutStrings(atomic.Css), StringComparison.Ordinal);
        Assert.Equal(4, atomic.Css.Split("font-family:", StringSplitOptions.None).Length);
        Assert.False(MossStyleComposer.Compose(compilation, new[] { "child" }).IsSuccess);
    }

    [Fact]
    public void KeyframeAuditProtectsAtomicOutputAndConditionalAnimationAssets()
    {
        MossCompilation compilation = Compile("@keyframes fade { from { overflow: visible; ellipsis: true } } " +
            "style parent { @compact { animation: fade 1s } } style child extends parent { }");
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        AssertAtomicFailure(emission, "LF1122");
        Assert.Contains(emission.Diagnostics, diagnostic => diagnostic.Message.Contains("@keyframes fade / 0%",
            StringComparison.Ordinal));
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "child" });
        Assert.False(composed.IsSuccess);
        Assert.Empty(composed.Css);
    }

    [Fact]
    public void NonOverlappingFramesAreAuditedIndividuallyAndPreserveAssets()
    {
        MossCompilation compilation = Compile("@keyframes fade { " +
            "from { overflow: visible; ellipsis: false; outline: 1px #fff offset 2px } " +
            "to { ellipsis: true; opacity: 1; border: 1px #000; radius: 2px } } " +
            "style x { animation: fade 1s }");
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        MossComposition composed = MossStyleComposer.Compose(compilation, new[] { "x" });
        Assert.True(emission.IsSuccess, string.Join("\n", emission.Diagnostics));
        Assert.True(composed.IsSuccess, string.Join("\n", composed.Diagnostics));
        foreach (string css in new[] { emission.Css, composed.Css })
        {
            Assert.Contains("@keyframes lf-kf-fade{0%{overflow:visible;", css, StringComparison.Ordinal);
            Assert.Contains("100%{border:1px solid #000000;", css, StringComparison.Ordinal);
            Assert.Contains("outline-offset:2px;", css, StringComparison.Ordinal);
        }
    }

    [Fact]
    public void CustomMappingInAnyKeyframeFailsBeforeItsDelegateIsInvoked()
    {
        MossCompilation compilation = Compile("@keyframes unused { from { opacity: 0 } } style x { color: #fff }");
        ResolvedKeyframes keyframes = compilation.Styles.Keyframes[0];
        ResolvedKeyframe frame = keyframes.Frames[0];
        ResolvedDeclaration declaration = frame.Declarations[0];
        int invocations = 0;
        PropertyDefinition custom = declaration.Property with
        {
            EmitCss = (_, _) =>
            {
                invocations++;
                return ImmutableArray.Create(new CssDeclaration("overflow", "visible"));
            },
        };
        frame = frame with { Declarations = ImmutableArray.Create(declaration with { Property = custom }) };
        compilation = compilation with
        {
            Styles = compilation.Styles with
            {
                Keyframes = ImmutableArray.Create(keyframes with { Frames = ImmutableArray.Create(frame) }),
            },
        };
        AssertAtomicFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1123");
        foreach (string[] names in new[] { new[] { "x" }, Array.Empty<string>() })
        {
            MossComposition result = MossStyleComposer.Compose(compilation, names);
            Assert.False(result.IsSuccess);
            Assert.Empty(result.Css);
            Assert.Empty(result.Classes);
            Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == "LF1123");
        }

        Assert.Equal(0, invocations);
    }

    [Theory]
    [InlineData("color.accent", "color-accent")]
    [InlineData("color-accent", "color.accent")]
    [InlineData("a.b-c", "a-b.c")]
    public void TokenCollisionPreventsAtomicAndComposedOutputIncludingUnusedAssets(string first, string second)
    {
        MossCompilation compilation = MossCompiler.Compile($"tokens {{ {first}: #fff }} " +
            $"tokens {{ {second}: #000 }} style parent {{ color: {first} }} " +
            $"style child extends parent {{ @compact {{ color: {second} }} }} style empty {{ }}", "tokens.moss");
        Assert.False(compilation.IsSuccess);
        LfDiagnostic diagnostic = Assert.Single(compilation.Diagnostics.Where(item => item.Code == "LF1124"));
        Assert.True(diagnostic.IsError);
        Assert.False(string.IsNullOrWhiteSpace(diagnostic.Why));
        Assert.False(string.IsNullOrWhiteSpace(diagnostic.Help));
        Assert.Contains(MossDiagnostics.All, descriptor => descriptor.Code == "LF1124");
        AssertAtomicFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1124");
        foreach (string[] names in new[] { new[] { "parent" }, new[] { "child" }, new[] { "empty" },
                     Array.Empty<string>() })
        {
            MossComposition result = MossStyleComposer.Compose(compilation, names);
            Assert.False(result.IsSuccess);
            Assert.Empty(result.Css);
            Assert.Empty(result.Classes);
            Assert.Contains(result.Diagnostics, item => item.Code == "LF1124");
        }
    }

    [Fact]
    public void RenamingCollidingTokenAndReferencesFixesTheErrorWithoutChangingLegacyNames()
    {
        MossCompilation compilation = Compile("tokens { color.accent: #fff; color-secondary: #000; " +
            "Color.accent: #abc; coloraccent: #123 } " +
            "style parent { color: color.accent } style child extends parent { background: color-secondary }");
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.True(emission.IsSuccess);
        Assert.Contains("--lf-color-accent:#ffffff;", emission.Css, StringComparison.Ordinal);
        Assert.Contains("--lf-color-secondary:#000000;", emission.Css, StringComparison.Ordinal);
        Assert.Contains("--lf-Color-accent:#aabbcc;", emission.Css, StringComparison.Ordinal);
        Assert.True(MossStyleComposer.Compose(compilation, new[] { "child" }).IsSuccess);
    }

    [Fact]
    public void HandBuiltTokenArraysCannotBypassTheEmitterCollisionCheck()
    {
        MossCompilation compilation = Compile("tokens { color.accent: #fff } style x { color: color.accent }");
        ResolvedToken token = compilation.Styles.Tokens[0];
        compilation = compilation with
        {
            Styles = compilation.Styles with
            {
                Tokens = ImmutableArray.Create(token, token with { Name = "color-accent" }),
            },
        };
        AssertAtomicFailure(AtomicCssEmitter.Emit(compilation.Styles), "LF1124");
        MossComposition result = MossStyleComposer.Compose(compilation, new[] { "x" });
        Assert.False(result.IsSuccess);
        Assert.Empty(result.Css);
        Assert.Empty(result.Classes);
        Assert.Contains(result.Diagnostics, diagnostic => diagnostic.Code == "LF1124");
    }

    private static void AssertAtomicFailure(CssEmission emission, string code)
    {
        Assert.False(emission.IsSuccess);
        Assert.Empty(emission.Css);
        Assert.Empty(emission.ClassesByStyle);
        Assert.Contains(emission.Diagnostics, diagnostic => diagnostic.Code == code && diagnostic.IsError);
    }

    private static MossCompilation WithDecodedFamily(string value)
    {
        MossCompilation compilation = Compile("tokens { family: \"placeholder\" } style x { fontFamily: family }");
        ResolvedStyle style = compilation.Styles.Styles[0];
        ResolvedDeclaration declaration = style.Base.Declarations[0];
        TextSpan span = declaration.Span;
        AtomList atoms = new AtomList(ImmutableArray.Create(ImmutableArray.Create<Atom>(new StringAtom(value, span))),
            span);
        ResolvedBlock block = style.Base with
        {
            Declarations = ImmutableArray.Create(declaration with
            {
                Value = new FontFamilyValue(ImmutableArray.Create(value)),
            }),
        };
        return compilation with
        {
            Styles = compilation.Styles with
            {
                Tokens = ImmutableArray.Create(new ResolvedToken("family", atoms, span)),
                Styles = ImmutableArray.Create(style with { Blocks = ImmutableArray.Create(block) }),
            },
        };
    }

    private static MossCompilation Compile(string source)
    {
        MossCompilation compilation = MossCompiler.Compile(source, "emission-safety.moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        return compilation;
    }

    private static string MossString(string value) => "\"" + value.Replace("\\", "\\\\", StringComparison.Ordinal)
        .Replace("\"", "\\\"", StringComparison.Ordinal) + "\"";

    private static void AssertCssStringAfter(string css, string prefix, string expected)
    {
        int index = css.IndexOf(prefix, StringComparison.Ordinal);
        Assert.True(index >= 0, prefix);
        index += prefix.Length;
        Assert.Equal(expected, ReadCssString(css, ref index));
        Assert.Equal(';', css[index]);
    }

    // Independent, deliberately narrow CSS Syntax string-token consumer. This is not a browser or CSS validator.
    // It rejects raw newlines/controls and consumes escaped code points with CSS's six-hex-digit/whitespace rules.
    private static string ReadCssString(string css, ref int index)
    {
        Assert.Equal('"', css[index++]);
        StringBuilder decoded = new StringBuilder();
        while (index < css.Length)
        {
            char c = css[index++];
            if (c == '"')
            {
                return decoded.ToString();
            }

            if (c != '\\')
            {
                Assert.False(char.IsControl(c), $"raw control U+{(int)c:X4}");
                decoded.Append(c);
                continue;
            }

            Assert.True(index < css.Length, "backslash at EOF");
            Assert.DoesNotContain(css[index], new[] { '\r', '\n', '\f' });
            if (Uri.IsHexDigit(css[index]))
            {
                int start = index;
                while (index < css.Length && index - start < 6 && Uri.IsHexDigit(css[index]))
                {
                    index++;
                }

                int scalar = int.Parse(css[start..index], NumberStyles.HexNumber, CultureInfo.InvariantCulture);
                decoded.Append(scalar == 0 || scalar > 0x10ffff || scalar is >= 0xd800 and <= 0xdfff
                    ? "\ufffd" : char.ConvertFromUtf32(scalar));
                if (index < css.Length && css[index] is ' ' or '\t' or '\n' or '\r' or '\f')
                {
                    char whitespace = css[index++];
                    if (whitespace == '\r' && index < css.Length && css[index] == '\n')
                    {
                        index++;
                    }
                }
            }
            else
            {
                decoded.Append(css[index++]);
            }
        }

        Assert.Fail("unclosed CSS string");
        return "";
    }

    private static string WithoutStrings(string css)
    {
        StringBuilder structure = new StringBuilder();
        for (int index = 0; index < css.Length;)
        {
            if (css[index] == '"')
            {
                ReadCssString(css, ref index);
                structure.Append("\"\"");
            }
            else
            {
                structure.Append(css[index++]);
            }
        }

        return structure.ToString();
    }
}
