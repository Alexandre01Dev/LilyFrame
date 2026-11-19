using System.Net;
using System.Text;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Style.Moss;

namespace MossPreview;

/// <summary>A small, opt-in demonstration of typed MOSS CSS emission.</summary>
public static class Program
{
    /// <summary>Runs the preview generator from the command line.</summary>
    public static int Main(string[] args) => Run(args, Console.Out, Console.Error);

    /// <summary>Compiles the bundled example and writes a handcrafted page to the requested directory.</summary>
    public static int Run(string[] args, TextWriter output, TextWriter error)
    {
        bool force = false;
        string? outputDirectory = null;
        foreach (string arg in args)
        {
            if (arg == "--force" && !force)
            {
                force = true;
            }
            else if (!arg.StartsWith("--", StringComparison.Ordinal) && outputDirectory is null &&
                     !string.IsNullOrWhiteSpace(arg))
            {
                outputDirectory = arg;
            }
            else
            {
                return Usage(error);
            }
        }

        if (outputDirectory is null)
        {
            return Usage(error);
        }

        try
        {
            string sourcePath = Path.Combine(AppContext.BaseDirectory, "showcase.moss");
            MossCompilation compilation = MossCompiler.Compile(File.ReadAllText(sourcePath), sourcePath);
            foreach (LfDiagnostic diagnostic in compilation.Diagnostics)
            {
                error.Write(LfDiagnosticRenderer.Render(diagnostic, compilation.Syntax.Source));
            }

            if (!compilation.IsSuccess)
            {
                error.WriteLine("MOSS compilation failed; no preview was written.");
                return 1;
            }

            CssEmission emission = AtomicCssEmitter.Emit(compilation.Styles);
            string html = RenderHtml(emission);
            string directory = Path.GetFullPath(outputDirectory);
            string htmlPath = Path.Combine(directory, "index.html");
            string cssPath = Path.Combine(directory, "style.css");
            Directory.CreateDirectory(directory);
            if (!force && (File.Exists(htmlPath) || Directory.Exists(htmlPath) ||
                           File.Exists(cssPath) || Directory.Exists(cssPath)))
            {
                error.WriteLine($"Refusing to overwrite {htmlPath} or {cssPath}; pass --force to replace them.");
                return 1;
            }

            // CreateNew also prevents overwriting a file created between the existence check and opening it.
            FileMode mode = force ? FileMode.Create : FileMode.CreateNew;
            using FileStream htmlFile = new FileStream(htmlPath, mode, FileAccess.Write, FileShare.None);
            using FileStream cssFile = new FileStream(cssPath, mode, FileAccess.Write, FileShare.None);
            using StreamWriter htmlWriter = new StreamWriter(htmlFile, new UTF8Encoding(false));
            using StreamWriter cssWriter = new StreamWriter(cssFile, new UTF8Encoding(false));
            htmlWriter.Write(html);
            cssWriter.Write(emission.Css);
            htmlWriter.Flush();
            cssWriter.Flush();

            output.WriteLine("Compiled showcase.moss with the LillyFrame MOSS compiler.");
            output.WriteLine("Wrote handcrafted HTML and generated CSS:");
            output.WriteLine($"  {htmlPath}");
            output.WriteLine($"  {cssPath}");
            return 0;
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or ArgumentException
                                          or NotSupportedException)
        {
            error.WriteLine($"Could not create MOSS preview: {exception.Message}");
            return 1;
        }
        catch (InvalidOperationException exception)
        {
            error.WriteLine($"Could not create MOSS preview: {exception.Message}");
            return 1;
        }
    }

    private static int Usage(TextWriter error)
    {
        error.WriteLine("Usage: MossPreview <output-directory> [--force]");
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
              <title>MOSS preview | LillyFrame</title>
              <link rel="stylesheet" href="style.css">
            </head>
            <body class="{{Classes("page")}}" id="top">
              <div class="{{Classes("shell")}}">
                <header class="{{Classes("header")}}">
                  <span class="{{Classes("brand")}}">LillyFrame / MOSS</span>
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
                      <p>This is an example, not a generated LillyFrame website. Web and native tooling is still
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
