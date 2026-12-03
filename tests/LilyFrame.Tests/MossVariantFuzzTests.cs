using System.Text;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;

namespace LilyFrame.Tests;

/// <summary>
/// Hostile input on the variant syntax: seeded random token soups and random damage to a valid sheet must end in
/// diagnostics, never in an exception or a parser that does not finish.
/// </summary>
public sealed class MossVariantFuzzTests
{
    private static readonly string[] FRAGMENTS =
    {
        "style", "variant", "when", "and", "default", "extends", "tokens", "breakpoints", "@keyframes", "{", "}", "{",
        "}", ":", "|", ";", "\n", ",", "(", ")", ".", "-", "+", "*", "/", "@", "#", "\"", "/*", "*/", "//", "a", "b",
        "s", "size", "selected", "size.small", "a.b.c", "small", "large", ":hover", ":focus", ":nope", "@medium",
        "@macos", "@mobile", "@native", "@windows11", "@tiny", "color", "padding", "width", "red", "#fff", "8px",
        "1.5", "50%", "from", "to", "default default", "| |", "variant variant", "when when", "and and", ": :",
        "variant a {", "variant a: x | y {", "when a and b.x {", "x {", "width: 1px", "é", "🐸", "\0",
    };

    private const string VALID = MossVariantTests.ITEM + """

        style other extends item {
            variant tone: calm | default loud { loud { color: #f00; @mobile { color: #0f0 } } }
            when tone.loud and selected { :hover { opacity: 0.5 } }
        }
        """;

    [Fact]
    public void RandomTokenSoupsEndInDiagnosticsNeverInAnException()
    {
        Random random = new Random(1203);
        int failed = 0;
        for (int draw = 0; draw < 4000; draw++)
        {
            StringBuilder text = new StringBuilder();
            int length = random.Next(1, 60);
            for (int index = 0; index < length; index++)
            {
                text.Append(FRAGMENTS[random.Next(FRAGMENTS.Length)]);
                text.Append(random.Next(4) switch { 0 => "", 1 => "\n", _ => " " });
            }

            failed += Check(text.ToString()) ? 0 : 1;
        }

        // Nearly every soup is wrong; the point is that each one came back.
        Assert.True(failed > 3000, failed.ToString(System.Globalization.CultureInfo.InvariantCulture));
    }

    [Fact]
    public void RandomDamageToAValidSheetEndsInDiagnosticsNeverInAnException()
    {
        Assert.True(Check(VALID));
        Random random = new Random(20261203);
        int failed = 0;
        int succeeded = 0;
        for (int draw = 0; draw < 4000; draw++)
        {
            StringBuilder text = new StringBuilder(VALID);
            int edits = random.Next(1, 4);
            for (int edit = 0; edit < edits; edit++)
            {
                int at = random.Next(text.Length + 1);
                switch (random.Next(4))
                {
                    case 0:
                        text.Remove(at, Math.Min(random.Next(1, 12), text.Length - at));
                        break;
                    case 1:
                        text.Insert(at, FRAGMENTS[random.Next(FRAGMENTS.Length)]);
                        break;
                    case 2:
                        int count = Math.Min(random.Next(1, 30), text.Length - at);
                        text.Insert(at, text.ToString(at, count));
                        break;
                    default:
                        text.Length = at;
                        break;
                }
            }

            if (Check(text.ToString()))
            {
                succeeded++;
            }
            else
            {
                failed++;
            }
        }

        // Both outcomes happen: the damage is neither always fatal nor always harmless.
        Assert.True(failed > 500, failed.ToString(System.Globalization.CultureInfo.InvariantCulture));
        Assert.True(succeeded > 20, succeeded.ToString(System.Globalization.CultureInfo.InvariantCulture));
    }

    [Theory]
    [InlineData("style s { variant")]
    [InlineData("style s { variant a")]
    [InlineData("style s { variant a:")]
    [InlineData("style s { variant a: x |")]
    [InlineData("style s { variant a: x | default")]
    [InlineData("style s { variant a: default default default {")]
    [InlineData("style s { variant a: x {{{{{{{{")]
    [InlineData("style s { variant a: x { x { x { x { x {")]
    [InlineData("style s { when")]
    [InlineData("style s { when a and")]
    [InlineData("style s { when a.b.c.d and e {")]
    [InlineData("style s { when and and and { } }")]
    [InlineData("style s { variant when { } when variant { } }")]
    [InlineData("variant a { } when a { }")]
    [InlineData("style s { variant a: | | | { } }")]
    [InlineData("style s { variant a: x |\n\n\n\n")]
    [InlineData("style s { variant a { } } } } } when a { }")]
    public void TruncatedAndNestedHeadersAreDiagnosed(string source)
    {
        Assert.False(Check(source));
    }

    /// <summary>Compares two sequences of class tokens item by item (an ImmutableArray compares by identity).</summary>
    private static void Same(IEnumerable<string> expected, IEnumerable<string> actual) =>
        Assert.Equal(expected.ToArray(), actual.ToArray());

    /// <summary>
    /// Runs the whole pipeline on <paramref name="text"/> within a time limit and checks what holds for any input.
    /// Returns whether the module is valid.
    /// </summary>
    private static bool Check(string text)
    {
        bool valid = false;
        System.Runtime.ExceptionServices.ExceptionDispatchInfo? failure = null;
        Thread thread = new Thread(() =>
        {
            try
            {
                valid = Run(text);
            }
            catch (Exception exception)
            {
                // Carried to the test's thread and thrown again there, with its stack.
                failure = System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(exception);
            }
        })
        {
            IsBackground = true,
        };
        thread.Start();
        Assert.True(thread.Join(TimeSpan.FromSeconds(30)), "the compiler did not finish on:\n" + text);
        failure?.Throw();
        return valid;
    }

    private static bool Run(string text)
    {
        MossCompilation compilation = MossCompiler.Compile(text, "fuzz.moss");
        foreach (LfDiagnostic diagnostic in compilation.Diagnostics)
        {
            Assert.InRange(diagnostic.Location.Span.Start, 0, text.Length);
            Assert.InRange(diagnostic.Location.Span.End, diagnostic.Location.Span.Start, text.Length);
            Assert.StartsWith("LF1", diagnostic.Code);
        }

        MossModuleDescription module = MossModuleDescriber.Describe(text, "fuzz.moss");
        string formatted = MossFormatter.Format(text);
        if (!module.IsSuccess)
        {
            // A failure says why, describes nothing, and leaves the text as it was.
            Assert.Contains(module.Diagnostics, diagnostic => diagnostic.IsError);
            Assert.Equal("", module.Css);
            Assert.Empty(module.Styles);
            return false;
        }

        Assert.True(compilation.IsSuccess);
        // A valid module survives formatting: the same styles, the same classes, and a stable text.
        Assert.Equal(formatted, MossFormatter.Format(formatted));
        MossModuleDescription again = MossModuleDescriber.Describe(formatted, "fuzz.moss");
        Assert.True(again.IsSuccess, text + "\n---\n" + formatted);
        Assert.Equal(module.Css, again.Css);
        foreach (MossStyleDescription style in module.Styles)
        {
            // The default assignment is always computable.
            Same(style.ClassesFor(null), again.ClassesFor(style.Name, null));
        }

        return true;
    }
}
