using LillyFrame.Style.Moss;

namespace LillyFrame.Tests;

public sealed class MossCssWebTests
{
    private const string ROUND_TRIP_SOURCE = """
        @import url("./theme.css") layer(theme);
        @import "tailwindcss";
        @layer reset, theme, base, components, utilities;
        /* Preserve comments, whitespace, and future syntax. 🐸 */
        :root {
            --brand: oklch(0.7 0.18 250);
            --future-call: style(tokens(--brand));
        }
        #app > .card:is(.active, :hover), .card\:featured {
            color: var(--brand);
            width: calc(100% - 2rem);
            background-image: url("data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%3E%F0%9F%90%B8%3C/svg%3E");
        }
        @layer utilities {
            @container sidebar (width > 20rem) {
                .card:has(> img)::before { content: "🐸"; }
            }
            @container sidebar style(--contrast: high) {
                .card { --future-token-call: tokens(style(--brand)); }
            }
        }
        @media screen and (min-width: 48rem) {
            .card:focus-visible { outline: 2px solid color(display-p3 0.2 0.7 1); }
        }
        @supports (color: color-mix(in oklab, red, blue)) {
            .card { color: color-mix(in oklab, red, blue); }
        }
        @keyframes pulse { from { opacity: 0.5; } to { opacity: 1; } }
        .card { animation: pulse 1s steps(2, end) infinite; }
        """;

    [Fact]
    public void StandardCssIsPreservedExactlyWithExplicitPassThroughProvenance()
    {
        string source = ROUND_TRIP_SOURCE.Replace("\n", "\r\n", StringComparison.Ordinal);
        MossCssWebDocument document = MossCssWebCompiler.Preserve(source, "assets/site.css");

        Assert.Equal(source, document.Css);
        Assert.Same(source, document.GetCssForEmission("assets/site.css"));
        Assert.Equal("assets/site.css", document.AssetPath);
        Assert.Equal(MossCssWebProcessing.PassThrough, document.Processing);
        Assert.StartsWith("@import", document.Css, StringComparison.Ordinal);
        Assert.Contains("\r\n", document.Css, StringComparison.Ordinal);
        Assert.DoesNotContain("\n", document.Css.Replace("\r\n", string.Empty, StringComparison.Ordinal),
            StringComparison.Ordinal);
        Assert.Contains("🐸", document.Css, StringComparison.Ordinal);
        Assert.Contains("style(tokens(--brand))", document.Css, StringComparison.Ordinal);
        Assert.Contains("@import \"tailwindcss\";", document.Css, StringComparison.Ordinal);
    }

    [Fact]
    public void TailwindStyleGeneratedCssFixtureIsPreservedExactly()
    {
        string source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures",
            "moss-web-tailwind-generated.css"));
        MossCssWebDocument document = MossCssWebCompiler.Preserve(source, "styles/app.css");

        Assert.Equal(source, document.GetCssForEmission("styles/app.css"));
        Assert.Contains("@layer theme, base, components, utilities;", document.Css, StringComparison.Ordinal);
        Assert.Contains(".md\\:grid-cols-2", document.Css, StringComparison.Ordinal);
        Assert.Contains("calc(var(--spacing) * 4)", document.Css, StringComparison.Ordinal);
    }

    [Fact]
    public void StandardCssRequiresExplicitAssetRebasingWhenOutputPathChanges()
    {
        MossCssWebDocument document = MossCssWebCompiler.Preserve("@import \"./theme.css\";", "css/app.css");

        Assert.Throws<InvalidOperationException>(() => document.GetCssForEmission("dist/app.css"));
    }

    [Fact]
    public void StandardCssRequiresAStableAssetPath()
    {
        Assert.Throws<ArgumentNullException>(() => MossCssWebCompiler.Preserve("body {}", null!));
        Assert.Throws<ArgumentException>(() => MossCssWebCompiler.Preserve("body {}", "  "));
    }
}
