using System.Text;
using LilyFrame.Style.Moss;

namespace LilyFrame.Tests;

/// <summary>
/// The examples of the MOSS forms (<c>examples/moss/*.moss</c>): each one compiles without an error to the CSS
/// committed next to it (<c>name.css</c>), and is formatted stably. An example is a small sheet that shows one form
/// and what it is emitted as; a form without its example fails <see cref="EveryFormHasItsExample"/>.
/// Regenerate the CSS with <c>LILYFRAME_UPDATE_GOLDENS=1</c> and review the diff.
/// </summary>
public sealed class MossExamplesTests
{
    /// <summary>The examples, one per form of the language added with variants and after.</summary>
    private static readonly string[] EXAMPLES =
    {
        "attributes", "extends-variants", "list-tokens", "page", "platforms", "print", "properties",
        "pseudo-elements", "reduced-motion", "run-time-values", "structural", "themed-shorthand", "themed-tokens",
        "themes", "variants", "when-in", "when-not",
    };

    private static string Directory => Path.GetFullPath(Path.Combine(MossLayoutParityTests.FixtureSourceDirectory(),
        "..", "..", "..", "examples", "moss"));

    public static TheoryData<string> Names()
    {
        TheoryData<string> data = new TheoryData<string>();
        foreach (string name in EXAMPLES)
        {
            data.Add(name);
        }

        return data;
    }

    [Fact]
    public void EveryFormHasItsExample()
    {
        string[] sheets = System.IO.Directory.GetFiles(Directory, "*.moss").Select(file => Path.GetFileNameWithoutExtension(file) ?? "")
            .Order(StringComparer.Ordinal).ToArray();

        Assert.Equal(EXAMPLES, sheets);
    }

    [Theory]
    [MemberData(nameof(Names))]
    public void AnExampleCompilesToTheCssCommittedNextToIt(string name)
    {
        string source = File.ReadAllText(Path.Combine(Directory, name + ".moss"));

        MossModuleDescription module = MossModuleDescriber.Describe(source, name + ".moss");

        Assert.True(module.IsSuccess, string.Join("\n", module.Diagnostics.Where(diagnostic => diagnostic.IsError)
            .Select(diagnostic => $"{diagnostic.Line}:{diagnostic.Column} {diagnostic.Code} {diagnostic.Message}")));
        Assert.NotEmpty(module.Css);
        // One rule per line, so that the committed file reads and diffs as a listing of what the form emits.
        string actual = Listing(module.Css);
        string path = Path.Combine(Directory, name + ".css");
        if (Environment.GetEnvironmentVariable("LILYFRAME_UPDATE_GOLDENS") == "1")
        {
            File.WriteAllText(path, actual, new UTF8Encoding(false));
        }

        Assert.True(File.Exists(path), $"{name}.css is missing; generate it with LILYFRAME_UPDATE_GOLDENS=1");
        Assert.Equal(File.ReadAllText(path).Replace("\r\n", "\n", StringComparison.Ordinal), actual);
        // The listing is the sheet: without its line breaks it is the emitted CSS, byte for byte.
        Assert.Equal(module.Css, actual.Replace("\n", "", StringComparison.Ordinal));
    }

    [Theory]
    [MemberData(nameof(Names))]
    public void AnExampleIsFormattedStablyAndMeansTheSameFormatted(string name)
    {
        string source = File.ReadAllText(Path.Combine(Directory, name + ".moss"));

        string formatted = MossFormatter.Format(source);

        Assert.Equal(formatted, MossFormatter.Format(formatted));
        Assert.Equal(MossModuleDescriber.Describe(source, name + ".moss").Css,
            MossModuleDescriber.Describe(formatted, name + ".moss").Css);
    }

    /// <summary>
    /// The CSS with a line break after each rule and each statement, and around the content of each at-rule block.
    /// Only line breaks are added, and only between rules: removing them gives the CSS back.
    /// </summary>
    private static string Listing(string css)
    {
        StringBuilder text = new StringBuilder();
        int depth = 0;
        bool quoted = false;
        // The depth at which each open block is an at-rule block (it holds rules, not declarations).
        Stack<bool> groups = new Stack<bool>();
        int start = 0;
        for (int index = 0; index < css.Length; index++)
        {
            char character = css[index];
            if (character == '"' && (index == 0 || css[index - 1] != '\\'))
            {
                quoted = !quoted;
            }

            if (quoted)
            {
                text.Append(character);
                continue;
            }

            text.Append(character);
            if (character == '{')
            {
                string head = css[start..index];
                bool group = head.StartsWith("@layer", StringComparison.Ordinal)
                    || head.StartsWith("@media", StringComparison.Ordinal)
                    || head.StartsWith("@keyframes", StringComparison.Ordinal);
                groups.Push(group);
                depth++;
                if (group)
                {
                    text.Append('\n');
                    start = index + 1;
                }
            }
            else if (character == '}')
            {
                groups.Pop();
                depth--;
                text.Append('\n');
                start = index + 1;
            }
            else if (character == ';' && depth == 0)
            {
                text.Append('\n');
                start = index + 1;
            }
        }

        return text.ToString();
    }
}
