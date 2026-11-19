using System.Collections.Immutable;
using LillyFrame.Model.Diagnostics;

namespace LillyFrame.Web.Diagnostics;

/// <summary>Stable diagnostics for the experimental XML-compatible markup ingress slice.</summary>
public sealed record MarkupImportDiagnosticDefinition(string Code, string Summary, string Help);

/// <summary>Diagnostics produced by <see cref="XmlCompatibleMarkupImporter"/>.</summary>
public static class MarkupImportDiagnostics
{
    /// <summary>The source is not well-formed XML-compatible fragment markup.</summary>
    public const string InvalidXml = "LF3010";

    /// <summary>A markup construct is outside the intentionally small import grammar.</summary>
    public const string UnsupportedConstruct = "LF3011";

    /// <summary>The markup cannot be represented by the static HTML node/emitter semantics.</summary>
    public const string SemanticMismatch = "LF3012";

    /// <summary>The source exceeds a documented parser resource limit.</summary>
    public const string ResourceLimit = "LF3013";

    private static readonly ImmutableArray<MarkupImportDiagnosticDefinition> DEFINITIONS = ImmutableArray.Create(
        new MarkupImportDiagnosticDefinition(InvalidXml, "Invalid XML-compatible markup",
            "Use a well-formed XML fragment: quote every attribute, close every non-void element, and use only " +
            "the five predefined XML entities or valid numeric references."),
        new MarkupImportDiagnosticDefinition(UnsupportedConstruct, "Unsupported markup construct",
            "Remove the construct or translate it explicitly. This importer does not recover HTML5, discard source, " +
            "or guess how an unknown feature should map."),
        new MarkupImportDiagnosticDefinition(SemanticMismatch, "Markup semantics cannot be represented",
            "Restructure the fragment to fit the documented LillyFrame node and static-emitter subset; no partial " +
            "node is returned."),
        new MarkupImportDiagnosticDefinition(ResourceLimit, "Markup import resource limit exceeded",
            "Reduce source length, nesting depth, or element/text-node count to stay within the documented limits."));

    private static readonly ImmutableDictionary<string, MarkupImportDiagnosticDefinition> BY_CODE = DEFINITIONS
        .ToImmutableDictionary(definition => definition.Code, StringComparer.Ordinal);

    /// <summary>Gets the complete diagnostic catalogue for this importer.</summary>
    public static ImmutableArray<MarkupImportDiagnosticDefinition> All => DEFINITIONS;

    internal static LfDiagnostic Create(string code, SourceLocation location, string message, string why)
    {
        MarkupImportDiagnosticDefinition definition = BY_CODE[code];
        return new LfDiagnostic(code, LfSeverity.Error, message, location, why, definition.Help);
    }
}
