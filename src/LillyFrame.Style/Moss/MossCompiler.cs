using System.Collections.Immutable;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Style.Moss.Semantics;
using LillyFrame.Style.Moss.Syntax;

namespace LillyFrame.Style.Moss;

/// <summary>One parse-and-resolve result for a .moss source file.</summary>
public sealed record MossCompilation(
    MossFile Syntax,
    ResolvedStyleSheet Styles,
    ImmutableArray<LfDiagnostic> Diagnostics)
{
    public bool IsSuccess => Diagnostics.IsDefaultOrEmpty || Diagnostics.All(diagnostic => !diagnostic.IsError);
}

/// <summary>Public entry point for parsing and resolving .moss files.</summary>
public static class MossCompiler
{
    /// <summary>Parses and resolves source text, retaining diagnostics instead of throwing on user input errors.
    /// </summary>
    public static MossCompilation Compile(string text, string? filePath = null)
    {
        ArgumentNullException.ThrowIfNull(text);
        SourceText source = new SourceText(text, filePath);
        DiagnosticBag diagnostics = new DiagnosticBag(source);
        MossFile syntax = MossParser.Parse(source, diagnostics);
        ResolvedStyleSheet styles = MossResolver.Resolve(syntax, diagnostics);
        return new MossCompilation(syntax, styles, diagnostics.Items.ToImmutableArray());
    }
}
