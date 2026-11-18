namespace LillyFrame.Model.Diagnostics;

/// <summary>A half-open range of UTF-16 code units in a source text.</summary>
public readonly record struct TextSpan(int Start, int Length)
{
    /// <summary>Offset one past the last character of the span.</summary>
    public int End => Start + Length;

    /// <summary>Creates a span from a start and an exclusive end offset.</summary>
    public static TextSpan FromBounds(int start, int end)
    {
        if (end < start)
        {
            throw new ArgumentException("End must not precede start.", nameof(end));
        }

        return new TextSpan(start, end - start);
    }

    /// <summary>The smallest span that covers both spans.</summary>
    public TextSpan Union(TextSpan other) => FromBounds(Math.Min(Start, other.Start), Math.Max(End, other.End));
}

/// <summary>A resolved location: file, span and 1-based line/column of both ends.</summary>
public sealed record SourceLocation(string? FilePath, TextSpan Span, int Line, int Column, int EndLine, int EndColumn)
{
    /// <summary>"path:line:column", the conventional editor-clickable form.</summary>
    public override string ToString() => $"{FilePath ?? "<source>"}:{Line}:{Column}";
}

/// <summary>An immutable source file with a line map, used to turn spans into locations.</summary>
public sealed class SourceText
{
    private readonly int[] _lineStarts;

    public SourceText(string text, string? filePath = null)
    {
        Text = text ?? throw new ArgumentNullException(nameof(text));
        FilePath = filePath;
        List<int> starts = new List<int> { 0 };
        for (int i = 0; i < text.Length; i++)
        {
            if (text[i] == '\n')
            {
                starts.Add(i + 1);
            }
        }

        _lineStarts = starts.ToArray();
    }

    public string Text { get; }

    public string? FilePath { get; }

    public int LineCount => _lineStarts.Length;

    /// <summary>1-based line and column of an offset (column counts UTF-16 code units).</summary>
    public (int Line, int Column) GetLineColumn(int offset)
    {
        offset = Math.Clamp(offset, 0, Text.Length);
        int index = Array.BinarySearch(_lineStarts, offset);
        if (index < 0)
        {
            index = ~index - 1;
        }

        return (index + 1, offset - _lineStarts[index] + 1);
    }

    /// <summary>The text of a 1-based line, without its line terminator.</summary>
    public string GetLine(int line)
    {
        if (line < 1 || line > _lineStarts.Length)
        {
            throw new ArgumentOutOfRangeException(nameof(line));
        }

        int start = _lineStarts[line - 1];
        int end = line < _lineStarts.Length ? _lineStarts[line] : Text.Length;
        return Text[start..end].TrimEnd('\n', '\r');
    }

    public string Slice(TextSpan span) => Text.Substring(span.Start, span.Length);

    public SourceLocation Locate(TextSpan span)
    {
        (int line, int column) = GetLineColumn(span.Start);
        (int endLine, int endColumn) = GetLineColumn(span.End);
        return new SourceLocation(FilePath, span, line, column, endLine, endColumn);
    }
}
