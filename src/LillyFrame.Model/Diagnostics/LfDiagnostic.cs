using System.Collections.Immutable;

namespace LillyFrame.Model.Diagnostics;

/// <summary>Severity of a LillyFrame diagnostic. LillyFrame is strict by default: rules are errors (D16).</summary>
public enum LfSeverity
{
    Error,
    Warning,
    Info,
}

/// <summary>One text replacement of a fix.</summary>
public sealed record LfTextEdit(SourceLocation Location, string NewText);

/// <summary>
/// A fix attached to a diagnostic. <see cref="IsMechanical"/> means applying the edits is always correct and an
/// automated tool (<c>lilly fix</c>, an AI agent) may apply it without asking (D17).
/// </summary>
public sealed record LfFix(string Title, ImmutableArray<LfTextEdit> Edits, bool IsMechanical = true);

/// <summary>A secondary location that explains a diagnostic (for example the other end of a cycle).</summary>
public sealed record LfRelatedLocation(SourceLocation Location, string Message);

/// <summary>
/// A LillyFrame diagnostic, shaped for humans and AI agents (D17): <b>what</b> (<see cref="Message"/>),
/// <b>why</b> (<see cref="Why"/>), <b>help</b> (<see cref="Help"/>), and the exact fix when it is mechanical.
/// Serialised by <see cref="LfDiagnosticJson"/> in a versioned JSON format.
/// </summary>
public sealed record LfDiagnostic(
    string Code,
    LfSeverity Severity,
    string Message,
    SourceLocation Location,
    string? Why = null,
    string? Help = null)
{
    public ImmutableArray<LfFix> Fixes { get; init; } = ImmutableArray<LfFix>.Empty;

    public ImmutableArray<LfRelatedLocation> Related { get; init; } = ImmutableArray<LfRelatedLocation>.Empty;

    public bool IsError => Severity == LfSeverity.Error;

    /// <summary>rustc-like one-line header: <c>error[LF1101]: message</c>.</summary>
    public override string ToString()
    {
        string severity = Severity.ToString().ToLowerInvariant();
        return $"{severity}[{Code}]: {Message} ({Location})";
    }
}
