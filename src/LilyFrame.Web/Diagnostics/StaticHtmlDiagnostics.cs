using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;

namespace LilyFrame.Web.Diagnostics;

/// <summary>A stable entry in the static HTML emitter diagnostic catalogue.</summary>
public sealed record HtmlDiagnosticDefinition(string Code, string Summary, string Help);

/// <summary>Stable diagnostics produced by <see cref="StaticHtmlEmitter"/>.</summary>
public static class StaticHtmlDiagnostics
{
    /// <summary>A node kind is outside the deliberately small first-slice subset.</summary>
    public const string UnsupportedKind = "LF3001";

    /// <summary>A model feature or property has no supported HTML mapping.</summary>
    public const string UnsupportedFeature = "LF3002";

    /// <summary>A required property is missing or a property value is invalid.</summary>
    public const string InvalidProperty = "LF3003";

    /// <summary>The tree violates a model child policy or an HTML content/void-element rule.</summary>
    public const string InvalidTree = "LF3004";

    /// <summary>A hyperlink or image URL violates the emitter's strict URL policy.</summary>
    public const string UnsafeUri = "LF3005";

    /// <summary>An id is outside the safe identifier subset or is duplicated in the fragment.</summary>
    public const string InvalidId = "LF3006";

    /// <summary>A supported node does not meet the static emitter's accessibility requirements.</summary>
    public const string Accessibility = "LF3007";

    /// <summary>The tree exceeds a documented static emission depth or node-count limit.</summary>
    public const string ResourceLimit = "LF3008";

    /// <summary>A focusable node would remain keyboard-focusable inside an aria-hidden subtree.</summary>
    public const string FocusableInAriaHidden = "LF3009";

    private static readonly ImmutableArray<HtmlDiagnosticDefinition> DEFINITIONS = ImmutableArray.Create(
        new HtmlDiagnosticDefinition(UnsupportedKind, "Unsupported node kind",
            "Replace this node with a kind listed in docs/web-emitter.md."),
        new HtmlDiagnosticDefinition(UnsupportedFeature, "Unsupported model feature",
            "Remove the feature or use a renderer that explicitly supports its semantics."),
        new HtmlDiagnosticDefinition(InvalidProperty, "Missing or invalid property",
            "Supply a value with the declared type and within the node kind's documented constraints."),
        new HtmlDiagnosticDefinition(InvalidTree, "Invalid node tree",
            "Use children allowed by both the LilyFrame node policy and the emitted HTML content model."),
        new HtmlDiagnosticDefinition(UnsafeUri, "Unsafe or malformed URI",
            "Use an HTTPS URL or a single-slash root-relative path without whitespace, control characters, " +
            "or malformed escapes."),
        new HtmlDiagnosticDefinition(InvalidId, "Invalid or duplicate id",
            "Use a unique id beginning with an ASCII letter and containing only ASCII letters, digits, " +
            "hyphens, or underscores."),
        new HtmlDiagnosticDefinition(Accessibility, "Accessibility requirement not met",
            "Provide meaningful link text or image alternative text, or explicitly mark an image decorative."),
        new HtmlDiagnosticDefinition(ResourceLimit, "Static HTML resource limit exceeded",
            "Keep the tree within the maximum depth and node count documented in docs/web-emitter.md."),
        new HtmlDiagnosticDefinition(FocusableInAriaHidden, "Focusable node inside aria-hidden content",
            "Remove `hidden` from the Link or restructure it so it is outside the aria-hidden subtree; " +
            "the static subset does not suppress keyboard focus."));

    private static readonly ImmutableDictionary<string, HtmlDiagnosticDefinition> BY_CODE = DEFINITIONS
        .ToImmutableDictionary(definition => definition.Code, StringComparer.Ordinal);

    /// <summary>Gets the complete, stable catalogue of diagnostics emitted by the static HTML first slice.</summary>
    public static ImmutableArray<HtmlDiagnosticDefinition> All => DEFINITIONS;

    internal static LfDiagnostic Create(string code, string path, string message, string why)
    {
        HtmlDiagnosticDefinition definition = BY_CODE.GetValueOrDefault(code)
            ?? StaticHtmlPageDiagnostics.All.Single(candidate => candidate.Code == code);
        SourceLocation location = new SourceLocation(null, new TextSpan(0, 0), 1, 1, 1, 1);
        return new LfDiagnostic(code, LfSeverity.Error, $"{path}: {message}", location, why, definition.Help);
    }
}
