using System.Text;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Model.Nodes;
using LillyFrame.Web;
using StaticHtmlPreview;

namespace LillyFrame.Tests;

public sealed class StaticHtmlPreviewTests
{
    [Fact]
    public void ExampleTreeEmitsSemanticTagsAndEscapesText()
    {
        HtmlEmissionResult result = StaticHtmlEmitter.Emit(Program.CreateExampleTree());

        Assert.True(result.IsSuccess, string.Join("\n", result.Diagnostics));
        Assert.Empty(result.Diagnostics);
        Assert.Contains("<h1>Static HTML from LillyFrame</h1>", result.Html, StringComparison.Ordinal);
        Assert.Contains("<p>This content is a typed C# Node tree", result.Html, StringComparison.Ordinal);
        Assert.Contains("<ul><li><span>A semantic heading &amp; paragraph.</span></li>", result.Html,
            StringComparison.Ordinal);
        Assert.Contains("<a href=\"/example\">Example root-relative link (no page included)</a>", result.Html,
            StringComparison.Ordinal);
    }

    [Fact]
    public void PreviewWrapsTheActualEmittedFragmentInAnUnstyledUtf8Document()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        HtmlEmissionResult result = StaticHtmlEmitter.Emit(Program.CreateExampleTree());
        StringWriter error = new StringWriter();

        Assert.True(result.IsSuccess);
        Assert.Equal(0, Program.Run(new[] { directory }, new StringWriter(), error));
        Assert.Equal("", error.ToString());
        string path = Path.Combine(directory, "index.html");
        string html = File.ReadAllText(path, Encoding.UTF8);
        Assert.StartsWith("<!doctype html>", html, StringComparison.Ordinal);
        Assert.Contains("<html lang=\"en\">", html, StringComparison.Ordinal);
        Assert.Contains("<meta charset=\"utf-8\">", html, StringComparison.Ordinal);
        Assert.Contains("<title>Static HTML preview | LillyFrame</title>", html, StringComparison.Ordinal);
        Assert.Contains($"<main>{result.Html}</main>", html, StringComparison.Ordinal);
        Assert.DoesNotContain("<style", html, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("<script", html, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("<link", html, StringComparison.OrdinalIgnoreCase);
        Assert.Single(Directory.EnumerateFileSystemEntries(directory));
        Assert.False(File.ReadAllBytes(path).AsSpan().StartsWith(Encoding.UTF8.Preamble));
    }

    [Fact]
    public void InvalidTreePrintsAllActualDiagnosticDetailsAndWritesNothing()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        Node invalid = new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Heading),
            new Node(NodeKind.Link).WithProp("text", PropValue.From("Missing href")));
        HtmlEmissionResult result = StaticHtmlEmitter.Emit(invalid);
        StringWriter error = new StringWriter();

        Assert.False(result.IsSuccess);
        Assert.Null(result.Html);
        Assert.True(result.Diagnostics.Length > 1);
        Assert.Equal(1, Program.Run(new[] { directory }, new StringWriter(), error, invalid, null));
        Assert.Contains(LfDiagnosticJson.Serialize(result.Diagnostics, indented: true), error.ToString(),
            StringComparison.Ordinal);
        Assert.Contains("no preview was written", error.ToString(), StringComparison.Ordinal);
        Assert.Empty(Directory.EnumerateFileSystemEntries(directory));
    }

    [Fact]
    public void RejectsInvalidArgumentsWithoutWriting()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        string[][] invalidArgs =
        {
            Array.Empty<string>(), new[] { "" }, new[] { " " }, new[] { "--force" }, new[] { "-f" },
            new[] { directory, "--force" }, new[] { directory, "extra" }, new[] { "--", directory }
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
    public void RejectsMissingDirectoryFileAndInvalidPathWithoutCreatingAnything()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string missing = Path.Combine(temp.Path, "missing");
        string existingFile = Path.Combine(temp.Path, "file");
        File.WriteAllText(existingFile, "keep");
        foreach (string path in new[] { missing, existingFile, "\0" })
        {
            StringWriter error = new StringWriter();
            Assert.NotEqual(0, Program.Run(new[] { path }, new StringWriter(), error));
            Assert.NotEqual("", error.ToString());
        }

        Assert.False(Directory.Exists(missing));
        Assert.Equal("keep", File.ReadAllText(existingFile));
        Assert.Single(Directory.EnumerateFileSystemEntries(temp.Path));
    }

    [Theory]
    [InlineData("index.html", false)]
    [InlineData(".hidden", false)]
    [InlineData("folder", true)]
    public void RejectsEveryExistingEntryWithoutModifyingIt(string name, bool isDirectory)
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
        Assert.Equal(1, Program.Run(new[] { directory }, new StringWriter(), error));
        Assert.Contains("non-empty", error.ToString(), StringComparison.Ordinal);
        Assert.Single(Directory.EnumerateFileSystemEntries(directory));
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
    public void ConcurrentTargetIsNotOverwrittenOrRemoved()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        string target = Path.Combine(directory, "index.html");
        Program.PreviewHooks hooks = new Program.PreviewHooks(
            AfterDirectoryChecked: _ => File.WriteAllText(target, "concurrent contents"));
        StringWriter error = new StringWriter();

        Assert.Equal(1, Program.Run(new[] { directory }, new StringWriter(), error, Program.CreateExampleTree(), hooks));
        Assert.Equal("concurrent contents", File.ReadAllText(target));
        Assert.Contains("Partial output may remain; no files were removed.", error.ToString(), StringComparison.Ordinal);
    }

    [Fact]
    public void ConcurrentSymlinkOrFileCannotRedirectTheOutput()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        string target = Path.Combine(temp.Path, "target");
        string link = Path.Combine(directory, "index.html");
        File.WriteAllText(target, "target contents");
        bool symlinkCreated = false;
        Program.PreviewHooks hooks = new Program.PreviewHooks(AfterDirectoryChecked: _ =>
        {
            try
            {
                File.CreateSymbolicLink(link, target);
                symlinkCreated = true;
            }
            catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or
                                               PlatformNotSupportedException or NotSupportedException)
            {
                File.WriteAllText(link, "fallback file: " + exception.Message);
            }
        });
        StringWriter error = new StringWriter();

        Assert.Equal(1, Program.Run(new[] { directory }, new StringWriter(), error, Program.CreateExampleTree(), hooks));
        Assert.Equal("target contents", File.ReadAllText(target));
        if (symlinkCreated)
        {
            Assert.Equal(target, new FileInfo(link).LinkTarget);
        }
        else
        {
            Assert.StartsWith("fallback file: ", File.ReadAllText(link), StringComparison.Ordinal);
        }

        Assert.Contains("Partial output may remain; no files were removed.", error.ToString(), StringComparison.Ordinal);
    }

    [Fact]
    public void WriteFailureReportsAndPreservesPartialOutput()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string directory = temp.CreateDirectory("output");
        Program.PreviewHooks hooks = new Program.PreviewHooks(AfterFileCreated: stream =>
        {
            stream.Write(Encoding.UTF8.GetBytes("partial"));
            throw new IOException("injected write failure");
        });
        StringWriter error = new StringWriter();

        Assert.Equal(1, Program.Run(new[] { directory }, new StringWriter(), error, Program.CreateExampleTree(), hooks));
        Assert.Equal("partial", File.ReadAllText(Path.Combine(directory, "index.html")));
        Assert.Contains("injected write failure", error.ToString(), StringComparison.Ordinal);
        Assert.Contains("Partial output may remain; no files were removed.", error.ToString(), StringComparison.Ordinal);
    }

    private sealed class TemporaryDirectory : IDisposable
    {
        public string Path { get; } = System.IO.Path.Combine(System.IO.Path.GetTempPath(),
            "lilly-static-preview-" + Guid.NewGuid().ToString("N"));

        public TemporaryDirectory()
        {
            Directory.CreateDirectory(Path);
        }

        public string CreateDirectory(string name) =>
            Directory.CreateDirectory(System.IO.Path.Combine(Path, name)).FullName;

        public void Dispose() => Directory.Delete(Path, recursive: true);
    }
}
