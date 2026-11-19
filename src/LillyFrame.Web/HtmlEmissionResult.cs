using System.Collections.Immutable;
using LillyFrame.Model.Diagnostics;

namespace LillyFrame.Web;

/// <summary>The result of emitting one static HTML fragment.</summary>
public sealed class HtmlEmissionResult
{
    internal HtmlEmissionResult(string? html, ImmutableArray<LfDiagnostic> diagnostics)
    {
        if (diagnostics.IsDefault)
        {
            throw new ArgumentException("Diagnostics cannot be a default immutable array.", nameof(diagnostics));
        }

        if (diagnostics.IsEmpty != (html is not null))
        {
            throw new ArgumentException("HTML is present exactly when emission succeeds.", nameof(html));
        }

        Html = html;
        Diagnostics = diagnostics;
    }

    /// <summary>Gets the complete HTML fragment on success; otherwise <see langword="null"/>.</summary>
    public string? Html { get; }

    /// <summary>Gets the errors found while emitting. A nonempty array means no HTML was returned.</summary>
    public ImmutableArray<LfDiagnostic> Diagnostics { get; }

    /// <summary>Gets whether emission succeeded and <see cref="Html"/> contains the complete fragment.</summary>
    public bool IsSuccess => Diagnostics.IsEmpty;
}
