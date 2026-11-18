using LillyFrame.Model.Diagnostics;

namespace LillyFrame.Style.Fstyl.Syntax;

public enum FstylTokenKind
{
    Identifier,
    AtKeyword,
    Number,
    Dimension,
    HexColor,
    String,
    LBrace,
    RBrace,
    LParen,
    RParen,
    Colon,
    Semicolon,
    Comma,
    Plus,
    Minus,
    Star,
    Slash,
    Newline,
    Comment,
    Bad,
    EndOfFile,
}

/// <summary>
/// A .fstyl token. <see cref="Text"/> is the exact source slice. Numbers carry their value and unit
/// (<see cref="Unit"/> is empty for plain numbers). Comments carry <see cref="SameLine"/>: true when a token precedes
/// them on the same line (a trailing comment).
/// </summary>
public sealed record FstylToken(FstylTokenKind Kind, string Text, TextSpan Span)
{
    public double NumberValue { get; init; }

    public string Unit { get; init; } = "";

    public bool SameLine { get; init; }

    /// <summary>True when whitespace (or a comment) separates this token from the previous one.</summary>
    public bool SpaceBefore { get; init; }

    public override string ToString() => $"{Kind} '{Text}' @{Span.Start}";
}
