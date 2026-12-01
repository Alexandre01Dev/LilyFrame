using System.Text.RegularExpressions;
using LilyFrame.Style.Moss;
using MossPreview;
using Xunit.Abstractions;

namespace LilyFrame.Tests;

public sealed class MossPreviewTests
{
    private readonly ITestOutputHelper _output;

    public MossPreviewTests(ITestOutputHelper output)
    {
        _output = output;
    }

    [Fact]
    public void ShowcaseCompilesIntoMappedStylesAndConditionalCss()
    {
        string path = Path.Combine(AppContext.BaseDirectory, "Fixtures", "showcase.moss");
        MossCompilation compilation = MossCompiler.Compile(File.ReadAllText(path), path);

        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
        Assert.Contains("background:#f7f6ef;", emission.Css, StringComparison.Ordinal);
        Assert.Contains("@media (max-width: 767.98px)", emission.Css, StringComparison.Ordinal);
        Assert.Contains("flex-direction:column;", emission.Css, StringComparison.Ordinal);
        Assert.Contains(":hover{background:#123f33;}", emission.Css, StringComparison.Ordinal);
        Assert.Contains(":focus-visible{outline:3px solid #1f5e4b;}", emission.Css, StringComparison.Ordinal);
        Assert.NotEmpty(emission.ClassesFor("page"));
        Assert.NotEmpty(emission.ClassesFor("action"));
        Assert.NotEqual(emission.ClassesFor("page").ToArray(), emission.ClassesFor("action").ToArray());
        Assert.All(emission.ClassesFor("page").Concat(emission.ClassesFor("action")),
            name => Assert.Contains("." + name, emission.Css, StringComparison.Ordinal));
        Assert.Contains(emission.ClassesFor("action"), name =>
            emission.Css.Contains($".{name}:hover{{background:#123f33;}}", StringComparison.Ordinal));
        Assert.Contains(emission.ClassesFor("action"), name =>
            emission.Css.Contains($".{name}:focus-visible{{outline:3px solid #1f5e4b;}}", StringComparison.Ordinal));
        Assert.Contains(emission.ClassesFor("section"), name =>
            emission.Css.Contains($".{name}{{flex-direction:column;}}", StringComparison.Ordinal));
    }

    [Fact]
    public void PreviewWritesMatchingHtmlAndCssAndProtectsExistingFiles()
    {
        string directory = Path.Combine(Path.GetTempPath(), "lily-moss-preview-" + Guid.NewGuid().ToString("N"));
        try
        {
            Directory.CreateDirectory(directory);
            StringWriter output = new StringWriter();
            StringWriter error = new StringWriter();
            Assert.Equal(0, Program.Run(new[] { directory }, output, error));
            Assert.Equal("", error.ToString());

            string htmlPath = Path.Combine(directory, "index.html");
            string cssPath = Path.Combine(directory, "style.css");
            string html = File.ReadAllText(htmlPath);
            string css = File.ReadAllText(cssPath);
            Assert.Contains("<link rel=\"stylesheet\" href=\"style.css\">", html, StringComparison.Ordinal);
            Assert.DoesNotContain("<style", html, StringComparison.OrdinalIgnoreCase);
            string fixture = Path.Combine(AppContext.BaseDirectory, "Fixtures", "showcase.moss");
            MossCompilation compilation = MossCompiler.Compile(File.ReadAllText(fixture), fixture);
            CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
            Assert.Contains($"<body class=\"{string.Join(" ", emission.ClassesFor("page"))}\"", html,
                StringComparison.Ordinal);
            Assert.Contains($"<a class=\"{string.Join(" ", emission.ClassesFor("action"))}\"", html,
                StringComparison.Ordinal);
            MatchCollection classAttributes = Regex.Matches(html, "class=\"([^\"]+)\"");
            Assert.NotEmpty(classAttributes);
            foreach (Match attribute in classAttributes)
            {
                foreach (string name in attribute.Groups[1].Value.Split(' '))
                {
                    Assert.Contains("." + name, css, StringComparison.Ordinal);
                }
            }

            File.WriteAllText(htmlPath, "existing html");
            File.WriteAllText(cssPath, "existing css");
            Assert.NotEqual(0, Program.Run(new[] { directory }, new StringWriter(), new StringWriter()));
            Assert.Equal("existing html", File.ReadAllText(htmlPath));
            Assert.Equal("existing css", File.ReadAllText(cssPath));
            File.Delete(htmlPath);
            Assert.NotEqual(0, Program.Run(new[] { directory }, new StringWriter(), new StringWriter()));
            Assert.False(File.Exists(htmlPath));
            Assert.Equal("existing css", File.ReadAllText(cssPath));
            File.Delete(cssPath);
            File.WriteAllText(htmlPath, "existing html only");
            Assert.NotEqual(0, Program.Run(new[] { directory }, new StringWriter(), new StringWriter()));
            Assert.Equal("existing html only", File.ReadAllText(htmlPath));
            Assert.False(File.Exists(cssPath));
            File.WriteAllText(cssPath, "existing css");
            StringWriter forceError = new StringWriter();
            Assert.NotEqual(0, Program.Run(new[] { directory, "--force" }, new StringWriter(), forceError));
            Assert.Contains("Usage:", forceError.ToString(), StringComparison.Ordinal);
            Assert.Equal("existing html only", File.ReadAllText(htmlPath));
            Assert.Equal("existing css", File.ReadAllText(cssPath));
        }
        finally
        {
            if (Directory.Exists(directory))
            {
                Directory.Delete(directory, recursive: true);
            }
        }
    }

    // Sheets that compile but cannot be emitted as CSS: two properties write overflow at one keyframe offset
    // (LF1122); a token exports the keyframes name `fade.in` as a literal word (LF1125).
    public static TheoryData<string, string> EmissionOnlyErrors() => new()
    {
        { "@keyframes fade { from { overflow: visible } 0% { ellipsis: true } } style page { animation: fade 1s }",
            "LF1122" },
        { "tokens { motion: fade.in 1s } @keyframes fade.in { from { opacity: 0 } } style page { animation: motion }",
            "LF1125" },
    };

    [Theory]
    [MemberData(nameof(EmissionOnlyErrors))]
    public void EmissionErrorsAreReportedAndNothingIsWritten(string source, string code)
    {
        MossCompilation compilation = MossCompiler.Compile(source, "emission.moss");
        Assert.True(compilation.IsSuccess, string.Join("\n", compilation.Diagnostics));
        Assert.False(AtomicCssEmitter.Emit(compilation.Styles).IsSuccess);
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        StringWriter output = new StringWriter();
        StringWriter error = new StringWriter();

        Assert.Equal(1, Program.Run(new[] { directory }, output, error, new Program.PreviewHooks(Source: source)));
        Assert.Empty(Directory.EnumerateFileSystemEntries(directory));
        Assert.Equal("", output.ToString());
        Assert.Contains($"error[{code}]: ", error.ToString(), StringComparison.Ordinal);
        Assert.Contains("MOSS CSS emission failed; no preview was written.", error.ToString(),
            StringComparison.Ordinal);
        Assert.DoesNotContain("Partial output may remain", error.ToString(), StringComparison.Ordinal);
    }

    [Fact]
    public void PreviewRequiresAnExplicitOutputDirectory()
    {
        StringWriter error = new StringWriter();
        Assert.NotEqual(0, Program.Run(Array.Empty<string>(), new StringWriter(), error));
        Assert.Contains("Usage:", error.ToString(), StringComparison.Ordinal);
    }

    [Fact]
    public void PreviewRejectsForceAndOptionLikePathsEvenForAnEmptyDirectory()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        string[][] invalidArgs =
        {
            new[] { directory, "--force" },
            new[] { "--force", directory },
            new[] { "--force" },
            new[] { "--directory" },
            new[] { directory, "extra" },
            new[] { " " }
        };

        foreach (string[] args in invalidArgs)
        {
            StringWriter error = new StringWriter();
            Assert.Equal(2, Program.Run(args, new StringWriter(), error));
            Assert.Contains("Usage:", error.ToString(), StringComparison.Ordinal);
            Assert.Empty(Directory.EnumerateFileSystemEntries(directory));
        }
    }

    [Fact]
    public void PreviewDoesNotCreateAMissingDirectoryOrUseAFileAsADirectory()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string missing = Path.Combine(temp.Path, "missing");
        string file = Path.Combine(temp.Path, "file");
        File.WriteAllText(file, "keep");

        foreach (string path in new[] { missing, file })
        {
            StringWriter error = new StringWriter();
            Assert.NotEqual(0, Program.Run(new[] { path }, new StringWriter(), error));
            Assert.Contains("already exist and be empty", error.ToString(), StringComparison.Ordinal);
        }

        Assert.False(Directory.Exists(missing));
        Assert.Equal("keep", File.ReadAllText(file));
    }

    [Theory]
    [InlineData("notes.txt", false)]
    [InlineData(".hidden", false)]
    [InlineData("unrelated-directory", true)]
    public void PreviewRefusesAnyExistingEntry(string name, bool isDirectory)
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        string entry = Path.Combine(directory, name);
        if (isDirectory)
        {
            Directory.CreateDirectory(entry);
        }
        else
        {
            File.WriteAllText(entry, "keep");
        }

        StringWriter error = new StringWriter();
        Assert.NotEqual(0, Program.Run(new[] { directory }, new StringWriter(), error));
        Assert.Contains("non-empty", error.ToString(), StringComparison.Ordinal);
        Assert.False(File.Exists(Path.Combine(directory, "index.html")));
        Assert.False(File.Exists(Path.Combine(directory, "style.css")));
        if (isDirectory)
        {
            Assert.True(Directory.Exists(entry));
        }
        else
        {
            Assert.Equal("keep", File.ReadAllText(entry));
        }
    }

    [Fact]
    public void PreviewRefusesDanglingSymlinkOrRegularFileFallback()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        string entry = Path.Combine(directory, "unrelated-link");
        string target = Path.Combine(temp.Path, "missing-target");
        bool symlinkCreated = false;
        try
        {
            File.CreateSymbolicLink(entry, target);
            symlinkCreated = true;
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or
                                           PlatformNotSupportedException or NotSupportedException)
        {
            _output.WriteLine($"Symbolic links unavailable ({exception.Message}); testing a real existing file.");
            WriteNewFile(entry, "fallback");
        }

        if (symlinkCreated)
        {
            _output.WriteLine("Testing a real dangling symbolic link.");
        }

        StringWriter error = new StringWriter();
        Assert.NotEqual(0, Program.Run(new[] { directory }, new StringWriter(), error));
        Assert.Contains("non-empty", error.ToString(), StringComparison.Ordinal);
        Assert.False(File.Exists(target));
        Assert.False(File.Exists(Path.Combine(directory, "index.html")));
        Assert.False(File.Exists(Path.Combine(directory, "style.css")));
        if (symlinkCreated)
        {
            Assert.Equal(target, new FileInfo(entry).LinkTarget);
        }
        else
        {
            Assert.Equal("fallback", File.ReadAllText(entry));
        }
    }

    [Fact]
    public void ConcurrentFirstFileIsNotOverwrittenOrRemoved()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        string htmlPath = Path.Combine(directory, "index.html");
        Program.PreviewHooks hooks = new Program.PreviewHooks(
            AfterDirectoryChecked: _ => File.WriteAllText(htmlPath, "concurrent html"));
        StringWriter error = new StringWriter();

        Assert.NotEqual(0, Program.Run(new[] { directory }, new StringWriter(), error, hooks));
        Assert.Equal("concurrent html", File.ReadAllText(htmlPath));
        Assert.False(File.Exists(Path.Combine(directory, "style.css")));
        Assert.Contains("Partial output may remain; no files were removed.", error.ToString(),
            StringComparison.Ordinal);
    }

    [Fact]
    public void ConcurrentSecondFileIsNotOverwrittenOrRemovedAndFullHtmlRemains()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string expectedHtml = GenerateExpectedHtml(temp);
        string directory = temp.CreateDirectory("output");
        string cssPath = Path.Combine(directory, "style.css");
        string otherPath = Path.Combine(directory, "concurrent-note");
        Program.PreviewHooks hooks = new Program.PreviewHooks(AfterHtmlWritten: _ =>
        {
            File.WriteAllText(cssPath, "concurrent css");
            File.WriteAllText(otherPath, "concurrent note");
        });
        StringWriter error = new StringWriter();

        Assert.NotEqual(0, Program.Run(new[] { directory }, new StringWriter(), error, hooks));
        Assert.Equal(expectedHtml, File.ReadAllText(Path.Combine(directory, "index.html")));
        Assert.Equal("concurrent css", File.ReadAllText(cssPath));
        Assert.Equal("concurrent note", File.ReadAllText(otherPath));
        Assert.Contains("Partial output may remain; no files were removed.", error.ToString(),
            StringComparison.Ordinal);
    }

    [Fact]
    public void FailureAfterHtmlReportsPartialOutputWithoutRemovingIt()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string expectedHtml = GenerateExpectedHtml(temp);
        string directory = temp.CreateDirectory("output");
        Program.PreviewHooks hooks = new Program.PreviewHooks(
            AfterHtmlWritten: _ => throw new IOException("injected failure"));
        StringWriter error = new StringWriter();

        Assert.NotEqual(0, Program.Run(new[] { directory }, new StringWriter(), error, hooks));
        Assert.Equal(expectedHtml, File.ReadAllText(Path.Combine(directory, "index.html")));
        Assert.False(File.Exists(Path.Combine(directory, "style.css")));
        Assert.Contains("injected failure", error.ToString(), StringComparison.Ordinal);
        Assert.Contains("Partial output may remain; no files were removed.", error.ToString(),
            StringComparison.Ordinal);
    }

    [Fact]
    public void ConcurrentSymlinkOrRegularFileCannotRedirectSecondOutput()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string expectedHtml = GenerateExpectedHtml(temp);
        string directory = temp.CreateDirectory("output");
        string cssPath = Path.Combine(directory, "style.css");
        string target = Path.Combine(temp.Path, "target");
        File.WriteAllText(target, "target contents");
        bool symlinkCreated = false;
        Program.PreviewHooks hooks = new Program.PreviewHooks(AfterHtmlWritten: _ =>
        {
            try
            {
                File.CreateSymbolicLink(cssPath, target);
                symlinkCreated = true;
            }
            catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or
                                               PlatformNotSupportedException or NotSupportedException)
            {
                _output.WriteLine($"Symbolic links unavailable ({exception.Message}); testing a real concurrent file.");
                WriteNewFile(cssPath, "concurrent css fallback");
            }

            if (symlinkCreated)
            {
                _output.WriteLine("Testing a real concurrent symbolic link.");
            }
        });
        StringWriter error = new StringWriter();

        Assert.NotEqual(0, Program.Run(new[] { directory }, new StringWriter(), error, hooks));
        Assert.Equal(expectedHtml, File.ReadAllText(Path.Combine(directory, "index.html")));
        Assert.Equal("target contents", File.ReadAllText(target));
        if (symlinkCreated)
        {
            Assert.Equal(target, new FileInfo(cssPath).LinkTarget);
            Assert.Equal("target contents", File.ReadAllText(cssPath));
        }
        else
        {
            Assert.Equal("concurrent css fallback", File.ReadAllText(cssPath));
        }

        Assert.Contains("Partial output may remain; no files were removed.", error.ToString(),
            StringComparison.Ordinal);
    }

    private static void WriteNewFile(string path, string content)
    {
        using FileStream file = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None);
        using StreamWriter writer = new StreamWriter(file);
        writer.Write(content);
    }

    private static string GenerateExpectedHtml(TemporaryDirectory temp)
    {
        string baseline = temp.CreateDirectory("baseline");
        StringWriter error = new StringWriter();
        Assert.Equal(0, Program.Run(new[] { baseline }, new StringWriter(), error));
        Assert.Equal("", error.ToString());
        return File.ReadAllText(Path.Combine(baseline, "index.html"));
    }

    private sealed class TemporaryDirectory : IDisposable
    {
        public string Path { get; } = System.IO.Path.Combine(System.IO.Path.GetTempPath(),
            "lily-moss-preview-" + Guid.NewGuid().ToString("N"));

        public TemporaryDirectory()
        {
            Directory.CreateDirectory(Path);
        }

        public string CreateDirectory(string name)
        {
            return Directory.CreateDirectory(System.IO.Path.Combine(Path, name)).FullName;
        }

        public void Dispose()
        {
            Directory.Delete(Path, recursive: true);
        }
    }
}
