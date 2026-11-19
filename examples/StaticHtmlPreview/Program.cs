using System.Text;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Model.Nodes;
using LillyFrame.Web;

namespace StaticHtmlPreview;

/// <summary>Opt-in local demonstration of the static HTML emitter.</summary>
public static class Program
{
    /// <summary>Runs the preview generator from the command line.</summary>
    public static int Main(string[] args) => Run(args, Console.Out, Console.Error);

    /// <summary>Emits the example tree and writes a document into an existing empty directory.</summary>
    public static int Run(string[] args, TextWriter output, TextWriter error) =>
        Run(args, output, error, CreateExampleTree(), null);

    // Per-invocation hooks test races and write failures without changing the command-line interface.
    internal sealed record PreviewHooks(Action<string>? AfterDirectoryChecked = null,
        Action<Stream>? AfterFileCreated = null);

    internal static int Run(string[] args, TextWriter output, TextWriter error, Node tree, PreviewHooks? hooks)
    {
        if (args.Length != 1 || string.IsNullOrWhiteSpace(args[0]) ||
            args[0].StartsWith("-", StringComparison.Ordinal))
        {
            error.WriteLine("Usage: StaticHtmlPreview <existing-empty-output-directory>");
            return 2;
        }

        bool outputMayRemain = false;
        try
        {
            string directory = Path.GetFullPath(args[0]);
            if (!Directory.Exists(directory))
            {
                error.WriteLine("The output directory must already exist and be empty.");
                return 1;
            }

            if (Directory.EnumerateFileSystemEntries(directory).Any())
            {
                error.WriteLine("Refusing to write to a non-empty output directory.");
                return 1;
            }

            HtmlEmissionResult result = StaticHtmlEmitter.Emit(tree);
            if (!result.IsSuccess)
            {
                // The versioned representation includes all diagnostic details, including related locations and fixes.
                error.WriteLine(LfDiagnosticJson.Serialize(result.Diagnostics, indented: true));
                error.WriteLine("Static HTML emission failed; no preview was written.");
                return 1;
            }

            string document = WrapFragment(result.Html ?? throw new InvalidOperationException(
                "Successful static HTML emission returned no fragment."));
            string path = Path.Combine(directory, "index.html");
            hooks?.AfterDirectoryChecked?.Invoke(directory);

            // Protect the target even if it appeared after the directory check. Parent paths are not sandboxed.
            outputMayRemain = true;
            using (FileStream file = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                hooks?.AfterFileCreated?.Invoke(file);
                using StreamWriter writer = new StreamWriter(file, new UTF8Encoding(false));
                writer.Write(document);
            }

            output.WriteLine("Emitted the typed Node tree with StaticHtmlEmitter.");
            output.WriteLine($"Wrote {path}");
            return 0;
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or
                                           ArgumentException or NotSupportedException or
                                           System.Security.SecurityException or InvalidOperationException)
        {
            error.WriteLine($"Could not create static HTML preview: {exception.Message}");
            if (outputMayRemain)
            {
                error.WriteLine("Partial output may remain; no files were removed.");
            }

            return 1;
        }
    }

    internal static Node CreateExampleTree()
    {
        // Only documented kinds and props are used: the emitter validates HTML shape and accessible names.
        return new Node(NodeKind.Box).WithChildren(
            new Node(NodeKind.Heading)
                .WithProp("level", PropValue.From(1.0))
                .WithProp("text", PropValue.From("Static HTML from LillyFrame")),
            new Node(NodeKind.Paragraph).WithProp("text", PropValue.From(
                "This content is a typed C# Node tree emitted by StaticHtmlEmitter, not compiled from .flet or MOSS.")),
            new Node(NodeKind.Heading)
                .WithProp("level", PropValue.From(2.0))
                .WithProp("text", PropValue.From("What this example contains")),
            new Node(NodeKind.List).WithChildren(
                new Node(NodeKind.ListItem).WithChildren(
                    new Node(NodeKind.Text).WithProp("text", PropValue.From("A semantic heading & paragraph."))),
                new Node(NodeKind.ListItem).WithChildren(
                    new Node(NodeKind.Text).WithProp("text", PropValue.From("A list and a labeled link.")))),
            new Node(NodeKind.Paragraph).WithProp("text", PropValue.From(
                "The example link below uses a root-relative path. No linked page is included; when opened as a " +
                "local file it does not point back to this preview.")),
            new Node(NodeKind.Paragraph).WithChildren(
                new Node(NodeKind.Link)
                    .WithProp("href", PropValue.From("/example"))
                    .WithProp("text", PropValue.From("Example root-relative link (no page included)"))));
    }

    private static string WrapFragment(string fragment) => $$"""
        <!doctype html>
        <html lang="en">
        <head>
          <meta charset="utf-8">
          <meta name="viewport" content="width=device-width, initial-scale=1">
          <title>Static HTML preview | LillyFrame</title>
        </head>
        <body>
        <main>{{fragment}}</main>
        </body>
        </html>
        """;
}
