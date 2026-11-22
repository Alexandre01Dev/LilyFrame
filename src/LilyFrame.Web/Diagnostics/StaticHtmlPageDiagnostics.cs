using System.Collections.Immutable;

namespace LilyFrame.Web.Diagnostics;

/// <summary>
/// Stable diagnostics produced only by <see cref="StaticHtmlEmitter.EmitPage"/>, in addition to the fragment
/// diagnostics of <see cref="StaticHtmlDiagnostics"/> and the MOSS diagnostics of a failed stylesheet.
/// </summary>
public static class StaticHtmlPageDiagnostics
{
    /// <summary>A node references a style the MOSS stylesheet does not declare.</summary>
    public const string UnknownStyle = "LF3010";

    /// <summary>A node references more than one MOSS style.</summary>
    public const string MultipleStyles = "LF3011";

    /// <summary>A page option (title, language, stylesheet href, page defaults) is invalid.</summary>
    public const string InvalidPageOption = "LF3012";

    private static readonly ImmutableArray<HtmlDiagnosticDefinition> DEFINITIONS = ImmutableArray.Create(
        new HtmlDiagnosticDefinition(UnknownStyle, "Unknown MOSS style",
            "Declare the style in the .moss sheet or correct the node's style name."),
        new HtmlDiagnosticDefinition(MultipleStyles, "More than one MOSS style on a node",
            "Declare `style combined extends first { … }` in .moss and reference that single style."),
        new HtmlDiagnosticDefinition(InvalidPageOption, "Invalid page option",
            "Give a non-empty title, a language tag such as `en` or `fr-CA`, and a stylesheet href that is a " +
            "relative asset path, a single-slash root-relative path or an HTTPS URL."));

    /// <summary>Gets the complete, stable catalogue of page-only diagnostics.</summary>
    public static ImmutableArray<HtmlDiagnosticDefinition> All => DEFINITIONS;
}
