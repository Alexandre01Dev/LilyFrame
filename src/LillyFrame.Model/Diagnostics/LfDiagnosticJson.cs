using System.Text;
using System.Text.Json;

namespace LillyFrame.Model.Diagnostics;

/// <summary>
/// Versioned JSON form of LillyFrame diagnostics (D17), stable for tools and AI agents.
/// Shape: <c>{"version":1,"diagnostics":[{"code","severity","message","why","help","location",
/// "related","fixes"}]}</c>. Fields are always written in this order; absent optional text is <c>null</c>.
/// </summary>
public static class LfDiagnosticJson
{
    public const int FORMAT_VERSION = 1;

    public static string Serialize(IEnumerable<LfDiagnostic> diagnostics, bool indented = false)
    {
        ArgumentNullException.ThrowIfNull(diagnostics);
        using MemoryStream stream = new MemoryStream();
        using (Utf8JsonWriter writer = new Utf8JsonWriter(stream, new JsonWriterOptions { Indented = indented }))
        {
            writer.WriteStartObject();
            writer.WriteNumber("version", FORMAT_VERSION);
            writer.WriteStartArray("diagnostics");
            foreach (LfDiagnostic diagnostic in diagnostics)
            {
                WriteDiagnostic(writer, diagnostic);
            }

            writer.WriteEndArray();
            writer.WriteEndObject();
        }

        return Encoding.UTF8.GetString(stream.ToArray());
    }

    private static void WriteDiagnostic(Utf8JsonWriter writer, LfDiagnostic diagnostic)
    {
        writer.WriteStartObject();
        writer.WriteString("code", diagnostic.Code);
        writer.WriteString("severity", diagnostic.Severity.ToString().ToLowerInvariant());
        writer.WriteString("message", diagnostic.Message);
        writer.WriteString("why", diagnostic.Why);
        writer.WriteString("help", diagnostic.Help);
        writer.WritePropertyName("location");
        WriteLocation(writer, diagnostic.Location);
        writer.WriteStartArray("related");
        foreach (LfRelatedLocation related in diagnostic.Related)
        {
            writer.WriteStartObject();
            writer.WriteString("message", related.Message);
            writer.WritePropertyName("location");
            WriteLocation(writer, related.Location);
            writer.WriteEndObject();
        }

        writer.WriteEndArray();
        writer.WriteStartArray("fixes");
        foreach (LfFix fix in diagnostic.Fixes)
        {
            writer.WriteStartObject();
            writer.WriteString("title", fix.Title);
            writer.WriteBoolean("mechanical", fix.IsMechanical);
            writer.WriteStartArray("edits");
            foreach (LfTextEdit edit in fix.Edits)
            {
                writer.WriteStartObject();
                writer.WritePropertyName("location");
                WriteLocation(writer, edit.Location);
                writer.WriteString("newText", edit.NewText);
                writer.WriteEndObject();
            }

            writer.WriteEndArray();
            writer.WriteEndObject();
        }

        writer.WriteEndArray();
        writer.WriteEndObject();
    }

    private static void WriteLocation(Utf8JsonWriter writer, SourceLocation location)
    {
        writer.WriteStartObject();
        writer.WriteString("file", location.FilePath);
        writer.WriteNumber("start", location.Span.Start);
        writer.WriteNumber("length", location.Span.Length);
        writer.WriteNumber("line", location.Line);
        writer.WriteNumber("column", location.Column);
        writer.WriteNumber("endLine", location.EndLine);
        writer.WriteNumber("endColumn", location.EndColumn);
        writer.WriteEndObject();
    }
}
