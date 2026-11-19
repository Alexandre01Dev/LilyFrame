using System.Text.RegularExpressions;
using LillyFrame.Style.Moss;
using MossPreview;

namespace LillyFrame.Tests;

public sealed class MossPreviewTests
{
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
        string directory = Path.Combine(Path.GetTempPath(), "lilly-moss-preview-" + Guid.NewGuid().ToString("N"));
        try
        {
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
            Assert.Equal(0, Program.Run(new[] { directory, "--force" }, new StringWriter(), new StringWriter()));
            Assert.Equal(html, File.ReadAllText(htmlPath));
            Assert.Equal(css, File.ReadAllText(cssPath));
        }
        finally
        {
            if (Directory.Exists(directory))
            {
                Directory.Delete(directory, recursive: true);
            }
        }
    }

    [Fact]
    public void PreviewRequiresAnExplicitOutputDirectory()
    {
        StringWriter error = new StringWriter();
        Assert.NotEqual(0, Program.Run(Array.Empty<string>(), new StringWriter(), error));
        Assert.Contains("Usage:", error.ToString(), StringComparison.Ordinal);
    }
}
