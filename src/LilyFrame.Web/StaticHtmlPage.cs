using System.Collections.Immutable;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.RegularExpressions;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Page;
using LilyFrame.Web.Diagnostics;

namespace LilyFrame.Web;

/// <summary>Options of a complete static page.</summary>
/// <param name="Title">The document title; required, non-blank.</param>
public sealed record HtmlPageOptions(string Title)
{
    /// <summary>The <c>lang</c> of the document, a BCP 47 tag such as <c>en</c> or <c>fr-CA</c>.</summary>
    public string Language { get; init; } = "en";

    /// <summary>
    /// The <c>href</c> of the external stylesheet: a relative asset path (<c>styles.css</c>,
    /// <c>assets/app.css</c>), a single-slash root-relative path, or an HTTPS URL. The host writes
    /// <see cref="HtmlPageResult.Css"/> to that location; nothing is inlined.
    /// </summary>
    public string StylesheetHref { get; init; } = "styles.css";

    /// <summary>The page defaults; the native resolver must use the same ones.</summary>
    public PageDefaults Defaults { get; init; } = PageDefaults.Standard;
}

/// <summary>A complete static page: HTML and its one external stylesheet, or diagnostics and neither.</summary>
public sealed class HtmlPageResult
{
    internal HtmlPageResult(string? html, string? css, string stylesheetHref,
        ImmutableArray<LfDiagnostic> diagnostics)
    {
        bool failed = diagnostics.Any(diagnostic => diagnostic.IsError);
        if (failed == (html is not null) || (html is null) != (css is null))
        {
            throw new ArgumentException("HTML and CSS are present exactly when emission succeeds.", nameof(html));
        }

        Html = html;
        Css = css;
        StylesheetHref = stylesheetHref;
        Diagnostics = diagnostics;
    }

    /// <summary>The complete HTML document on success; otherwise null.</summary>
    public string? Html { get; }

    /// <summary>The stylesheet the page links on success (base rules, then the atomic MOSS classes); otherwise null.
    /// </summary>
    public string? Css { get; }

    /// <summary>Where the page expects <see cref="Css"/>: the <c>href</c> of its <c>link</c> element.</summary>
    public string StylesheetHref { get; }

    /// <summary>Diagnostics. Errors mean no output; a successful page can carry MOSS information diagnostics.
    /// </summary>
    public ImmutableArray<LfDiagnostic> Diagnostics { get; }

    /// <summary>Whether the page was emitted.</summary>
    public bool IsSuccess => Html is not null;
}

public static partial class StaticHtmlEmitter
{
    private static readonly Regex LANGUAGE_TAG = new Regex("^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$",
        RegexOptions.CultureInvariant);

    private static readonly Regex ASSET_SEGMENT = new Regex("^[A-Za-z0-9_~@+-][A-Za-z0-9._~@+-]*$",
        RegexOptions.CultureInvariant);

    /// <summary>
    /// Emits a complete HTML page for <paramref name="root"/>, styled by <paramref name="styles"/>. Each node
    /// references at most one MOSS style by name (<see cref="Node.Styles"/>) and gets that style's atomic classes
    /// (<see cref="CssEmission.ClassesFor(string)"/>). The CSS is returned separately for an external
    /// <c>&lt;link rel="stylesheet"&gt;</c>; no <c>style</c> element, inline style, script or event attribute is
    /// ever emitted. Fails closed: MOSS errors (of compilation or of CSS emission), invalid options and every
    /// fragment rule give diagnostics and no output.
    /// </summary>
    /// <exception cref="ArgumentNullException">An argument is null.</exception>
    public static HtmlPageResult EmitPage(Node root, MossCompilation styles, HtmlPageOptions options)
    {
        ArgumentNullException.ThrowIfNull(root);
        ArgumentNullException.ThrowIfNull(styles);
        ArgumentNullException.ThrowIfNull(options);
        string href = options.StylesheetHref ?? "";
        if (!styles.IsSuccess)
        {
            return new HtmlPageResult(null, null, href, styles.Diagnostics);
        }

        List<LfDiagnostic> diagnostics = ValidatePageOptions(options);
        if (diagnostics.Count != 0)
        {
            return new HtmlPageResult(null, null, href, diagnostics.ToImmutableArray());
        }

        CssEmission css = AtomicCssEmitter.Emit(styles.Styles);
        // A compiled sheet can still fail CSS emission (overlapping keyframe effects, an unreviewed mapping, an
        // ambiguous token export). Its CSS and classes are then empty: fail, rather than write an unstyled page.
        if (!css.IsSuccess)
        {
            return new HtmlPageResult(null, null, href, css.Diagnostics);
        }

        EmissionContext context = new EmissionContext(styles.Styles, css);
        if (context.ValidateTreeBounds(root))
        {
            context.EmitNode(root, parent: null, path: NodePath.Root, insideLink: false, ariaHiddenAncestor: false);
        }

        if (context.Diagnostics.Count != 0)
        {
            return new HtmlPageResult(null, null, href, context.Diagnostics.ToImmutableArray());
        }

        StringBuilder html = new StringBuilder();
        html.Append("<!doctype html>\n")
            .Append("<html lang=\"").Append(HtmlEncoder.Default.Encode(options.Language)).Append("\">\n")
            .Append("<head>\n")
            .Append("<meta charset=\"utf-8\">\n")
            .Append("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n")
            .Append("<title>").Append(HtmlEncoder.Default.Encode(options.Title)).Append("</title>\n")
            .Append("<link rel=\"stylesheet\" href=\"").Append(HtmlEncoder.Default.Encode(href)).Append("\">\n")
            .Append("</head>\n")
            .Append("<body>").Append(context.Output).Append("</body>\n")
            .Append("</html>\n");
        // The base rules are outside every layer when the MOSS rules are, and in the page's layer, the lowest, when
        // the sheet is layered: outside a layer they would win over every layered MOSS rule despite `:where()`.
        string baseCss = PageBaseStylesheet.Css(options.Defaults);
        string stylesheet = (css.IsLayered ? "@layer " + MossLayers.PAGE + "{" + baseCss + "}" : baseCss) + "\n"
            + css.Css + "\n";
        return new HtmlPageResult(html.ToString(), stylesheet, href,
            styles.Diagnostics.Where(diagnostic => !diagnostic.IsError).ToImmutableArray());
    }

    private static List<LfDiagnostic> ValidatePageOptions(HtmlPageOptions options)
    {
        List<LfDiagnostic> diagnostics = new List<LfDiagnostic>();
        void Invalid(string message, string why) => diagnostics.Add(StaticHtmlDiagnostics.Create(
            StaticHtmlPageDiagnostics.InvalidPageOption, "page", message, why));

        if (string.IsNullOrWhiteSpace(options.Title) || options.Title.Any(char.IsControl))
        {
            Invalid("The page title is empty or contains control characters.",
                "Every page needs a meaningful <title>; assistive technologies announce it first.");
        }

        if (options.Language is null || !LANGUAGE_TAG.IsMatch(options.Language))
        {
            Invalid($"`{options.Language}` is not a supported language tag.",
                "The lang attribute selects pronunciation and hyphenation; use a tag such as `en` or `fr-CA`.");
        }

        if (!IsStylesheetHref(options.StylesheetHref))
        {
            Invalid($"`{options.StylesheetHref}` is not an accepted stylesheet href.",
                "The stylesheet is an external asset: a relative path of plain segments, a single-slash " +
                "root-relative path, or an HTTPS URL, without queries or escapes.");
        }

        if (options.Defaults is null)
        {
            Invalid("The page defaults are missing.", "The page needs the defaults both targets start from.");
        }
        else
        {
            try
            {
                options.Defaults.Validate();
            }
            catch (ArgumentException exception)
            {
                Invalid(exception.Message, "The page defaults start every inherited value on both targets.");
            }
        }

        return diagnostics;
    }

    private static bool IsStylesheetHref(string? href)
    {
        if (string.IsNullOrEmpty(href) || href.Any(character => char.IsControl(character)
                || char.IsWhiteSpace(character) || character is '\\' or '"' or '\'' or '<' or '>' or '%' or '?'
                    or '#'))
        {
            return false;
        }

        if (href.StartsWith("https://", StringComparison.Ordinal) || href.StartsWith('/'))
        {
            return EmissionContext.IsSafeUri(href);
        }

        string[] segments = href.Split('/');
        return segments.All(segment => ASSET_SEGMENT.IsMatch(segment) && !segment.EndsWith('.'));
    }
}
