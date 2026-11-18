using System.Text;

namespace LillyFrame.Model.Diagnostics;

/// <summary>Human-readable, rustc-like rendering of diagnostics (header, source excerpt, why, help, fixes).</summary>
public static class LfDiagnosticRenderer
{
    public static string Render(LfDiagnostic diagnostic, SourceText? source = null)
    {
        ArgumentNullException.ThrowIfNull(diagnostic);
        StringBuilder builder = new StringBuilder();
        string severity = diagnostic.Severity.ToString().ToLowerInvariant();
        builder.Append(severity).Append('[').Append(diagnostic.Code).Append("]: ").AppendLine(diagnostic.Message);
        builder.Append("  --> ").AppendLine(diagnostic.Location.ToString());
        if (source is not null && diagnostic.Location.Line <= source.LineCount)
        {
            string line = source.GetLine(diagnostic.Location.Line);
            string gutter = diagnostic.Location.Line.ToString(System.Globalization.CultureInfo.InvariantCulture);
            builder.Append(' ', gutter.Length + 1).AppendLine("|");
            builder.Append(gutter).Append(" | ").AppendLine(line);
            int width = diagnostic.Location.EndLine == diagnostic.Location.Line
                ? Math.Max(1, diagnostic.Location.EndColumn - diagnostic.Location.Column)
                : Math.Max(1, line.Length - diagnostic.Location.Column + 1);
            builder.Append(' ', gutter.Length + 1).Append("| ")
                .Append(' ', Math.Max(0, diagnostic.Location.Column - 1)).Append('^', width).AppendLine();
        }

        if (diagnostic.Why is not null)
        {
            builder.Append("  = why: ").AppendLine(diagnostic.Why);
        }

        if (diagnostic.Help is not null)
        {
            builder.Append("  = help: ").AppendLine(diagnostic.Help);
        }

        foreach (LfFix fix in diagnostic.Fixes)
        {
            builder.Append("  = fix").Append(fix.IsMechanical ? "" : " (suggested)").Append(": ").AppendLine(fix.Title);
        }

        return builder.ToString();
    }
}
