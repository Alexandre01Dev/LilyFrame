using LilyFrame.Model.Diagnostics;

namespace LilyFrame.Style.Moss.Syntax;

public enum MossTokenKind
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

    /// <summary><c>|</c>, between the options of a choice variant.</summary>
    Pipe,

    /// <summary><c>[</c>, opening an attribute condition (<c>[hidden] { … }</c>).</summary>
    LBracket,

    RBracket,

    /// <summary><c>=</c>, between an attribute and its value.</summary>
    Equals,
    Newline,
    Comment,
    Bad,
    EndOfFile,
}

/// <summary>
/// A .moss token. <see cref="Text"/> is the exact source slice. Numbers carry their value and unit
/// (<see cref="Unit"/> is empty for plain numbers). Comments carry <see cref="SameLine"/>: true when a token precedes
/// them on the same line (a trailing comment).
/// </summary>
public sealed record MossToken(MossTokenKind Kind, string Text, TextSpan Span)
{
    public double NumberValue { get; init; }

    public string Unit { get; init; } = "";

    public bool SameLine { get; init; }

    /// <summary>True when whitespace (or a comment) separates this token from the previous one.</summary>
    public bool SpaceBefore { get; init; }

    public override string ToString() => $"{Kind} '{Text}' @{Span.Start}";
}
