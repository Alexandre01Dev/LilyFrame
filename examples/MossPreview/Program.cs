using System.Net;
using System.Text;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss;

namespace MossPreview;

/// <summary>A small, opt-in demonstration of typed MOSS CSS emission.</summary>
public static class Program
{
    /// <summary>Runs the preview generator from the command line.</summary>
    public static int Main(string[] args) => Run(args, Console.Out, Console.Error);

    /// <summary>Compiles the bundled example and writes a handcrafted page to the requested directory.</summary>
    public static int Run(string[] args, TextWriter output, TextWriter error) => Run(args, output, error, null);

    // Per-invocation hooks let tests reproduce filesystem races without global state or timing assumptions.
    // Source, when set, is the MOSS text compiled instead of the bundled showcase.moss.
    internal sealed record PreviewHooks(
        Action<string>? AfterDirectoryChecked = null,
        Action<string>? AfterHtmlWritten = null,
        string? Source = null);

    internal static int Run(string[] args, TextWriter output, TextWriter error, PreviewHooks? hooks)
    {
        if (args.Length != 1 || string.IsNullOrWhiteSpace(args[0]) ||
            args[0].StartsWith("--", StringComparison.Ordinal))
        {
            return Usage(error);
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

            string sourcePath = Path.Combine(AppContext.BaseDirectory, "showcase.moss");
            MossCompilation compilation = MossCompiler.Compile(hooks?.Source ?? File.ReadAllText(sourcePath),
                sourcePath);
            foreach (LfDiagnostic diagnostic in compilation.Diagnostics)
            {
                error.Write(LfDiagnosticRenderer.Render(diagnostic, compilation.Syntax.Source));
            }

            if (!compilation.IsSuccess)
            {
                error.WriteLine("MOSS compilation failed; no preview was written.");
                return 1;
            }

            // A compiled sheet can still fail CSS emission; its CSS and classes are then empty. Report why and stop
            // before anything is written.
            CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
            if (!emission.IsSuccess)
            {
                foreach (LfDiagnostic diagnostic in emission.Diagnostics)
                {
                    error.Write(LfDiagnosticRenderer.Render(diagnostic, compilation.Syntax.Source));
                }

                error.WriteLine("MOSS CSS emission failed; no preview was written.");
                return 1;
            }

            string html = RenderHtml(emission);
            string htmlPath = Path.Combine(directory, "index.html");
            string cssPath = Path.Combine(directory, "style.css");
            hooks?.AfterDirectoryChecked?.Invoke(directory);

            // Each CreateNew protects its own path, but the pair is not an atomic transaction.
            // A failed open can still leave output behind, so report conservatively from this point on.
            outputMayRemain = true;
            using (FileStream htmlFile = new FileStream(htmlPath, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            using (StreamWriter htmlWriter = new StreamWriter(htmlFile, new UTF8Encoding(false)))
            {
                htmlWriter.Write(html);
            }

            hooks?.AfterHtmlWritten?.Invoke(directory);
            using (FileStream cssFile = new FileStream(cssPath, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            using (StreamWriter cssWriter = new StreamWriter(cssFile, new UTF8Encoding(false)))
            {
                cssWriter.Write(emission.Css);
            }

            output.WriteLine("Compiled showcase.moss with the LilyFrame MOSS compiler.");
            output.WriteLine("Wrote handcrafted HTML and generated CSS:");
            output.WriteLine($"  {htmlPath}");
            output.WriteLine($"  {cssPath}");
            return 0;
        }
        catch (Exception exception)
        {
            ReportError(error, exception, outputMayRemain);
            return 1;
        }
    }

    private static void ReportError(TextWriter error, Exception exception, bool outputMayRemain)
    {
        error.WriteLine($"Could not create MOSS preview: {exception.Message}");
        if (outputMayRemain)
        {
            error.WriteLine("Partial output may remain; no files were removed.");
        }
    }

    private static int Usage(TextWriter error)
    {
        error.WriteLine("Usage: MossPreview <existing-empty-output-directory>");
        return 2;
    }

    private static string RenderHtml(CssEmission emission)
    {
        string Classes(string styleName)
        {
            var classes = emission.ClassesFor(styleName);
            if (classes.IsEmpty)
            {
                throw new InvalidOperationException($"The example MOSS style '{styleName}' has no CSS classes.");
            }

            return WebUtility.HtmlEncode(string.Join(" ", classes));
        }

        // HTML is intentionally handcrafted; only its escaped class attributes come from the compiler.
        return $$"""
            <!doctype html>
            <html lang="en">
            <head>
              <meta charset="utf-8">
              <meta name="viewport" content="width=device-width, initial-scale=1">
              <title>MOSS preview | LilyFrame</title>
              <link rel="stylesheet" href="style.css">
            </head>
            <body class="{{Classes("page")}}" id="top">
              <div class="{{Classes("shell")}}">
                <header class="{{Classes("header")}}">
                  <span class="{{Classes("brand")}}">LilyFrame / MOSS</span>
                  <nav aria-label="Page navigation">
                    <a class="{{Classes("action")}}" href="#how">Explore the example</a>
                  </nav>
                </header>
                <main>
                  <section class="{{Classes("hero")}}" aria-labelledby="page-title">
                    <p class="{{Classes("eyebrow")}}">A SMALL, REAL PREVIEW</p>
                    <h1 class="{{Classes("title")}}" id="page-title">Styles with a little more structure.</h1>
                    <p class="{{Classes("intro")}}">This page pairs handcrafted HTML with CSS compiled from named
                      MOSS styles. Resize the window, or use a keyboard to explore the link above.</p>
                  </section>
                  <section class="{{Classes("section")}}" id="how" aria-label="About this preview">
                    <article class="{{Classes("card")}}">
                      <h2 class="{{Classes("heading")}}">Named styles</h2>
                      <p>MOSS describes typed style values. The compiler turns them into reusable CSS classes.</p>
                    </article>
                    <article class="{{Classes("card")}}">
                      <h2 class="{{Classes("heading")}}">Room to grow</h2>
                      <p>This is an example, not a generated LilyFrame website. Web and native tooling is still
                        in development.</p>
                    </article>
                  </section>
                </main>
                <footer class="{{Classes("footer")}}">
                  Made locally with MOSS &middot; <a href="#top">Back to top</a>
                </footer>
              </div>
            </body>
            </html>
            """;
    }
}
