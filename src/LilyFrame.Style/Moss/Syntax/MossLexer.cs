using System.Collections.Immutable;
using System.Globalization;
using LilyFrame.Model.Diagnostics;

namespace LilyFrame.Style.Moss.Syntax;

/// <summary>
/// Lexer of the .moss language. Newlines are tokens (they end declarations); runs of newlines collapse into one
/// token whose text holds them all, so that the formatter can see blank lines. Identifiers may contain inner hyphens
/// and dots (<c>ease-out</c>, <c>color.accent</c>). A minus sign directly followed by a digit and preceded by
/// whitespace or punctuation is part of a negative number (<c>0 -4px</c>); otherwise it is an operator.
/// </summary>
public static class MossLexer
{
    public static readonly ImmutableArray<string> LENGTH_UNITS =
        ImmutableArray.Create("px", "%", "em", "rem", "vw", "vh", "ch", "fr");

    public static readonly ImmutableArray<string> TIME_UNITS = ImmutableArray.Create("ms", "s");

    public static readonly ImmutableArray<string> ANGLE_UNITS = ImmutableArray.Create("deg", "rad", "turn");

    public static IEnumerable<string> AllUnits => LENGTH_UNITS.Concat(TIME_UNITS).Concat(ANGLE_UNITS);

    public static ImmutableArray<MossToken> Lex(SourceText source, DiagnosticBag diagnostics)
    {
        ArgumentNullException.ThrowIfNull(source);
        ArgumentNullException.ThrowIfNull(diagnostics);
        return new Scanner(source.Text, diagnostics).Run();
    }

    private static bool IsIdentStart(char c) => char.IsAsciiLetter(c) || c == '_';

    private static bool IsIdentPart(char c) => char.IsAsciiLetterOrDigit(c) || c == '_';

    private sealed class Scanner
    {
        private readonly string _text;
        private readonly DiagnosticBag _diagnostics;
        private readonly ImmutableArray<MossToken>.Builder _tokens = ImmutableArray.CreateBuilder<MossToken>();
        private int _position;
        private bool _space;
        private bool _tokenOnLine;

        public Scanner(string text, DiagnosticBag diagnostics)
        {
            _text = text;
            _diagnostics = diagnostics;
        }

        private char Current => Peek(0);

        private char Peek(int offset) => _position + offset < _text.Length ? _text[_position + offset] : '\0';

        public ImmutableArray<MossToken> Run()
        {
            while (_position < _text.Length)
            {
                char c = Current;
                int start = _position;
                if (c is ' ' or '\t' or '\r')
                {
                    _position++;
                    _space = true;
                    continue;
                }

                if (c == '\n')
                {
                    while (_position < _text.Length && _text[_position] is '\n' or ' ' or '\t' or '\r')
                    {
                        _position++;
                    }

                    // Keep only the line breaks in the token text; trailing indentation is whitespace.
                    int end = _position;
                    while (end > start && _text[end - 1] is ' ' or '\t')
                    {
                        end--;
                    }

                    Add(MossTokenKind.Newline, start, end);
                    _space = true;
                    _tokenOnLine = false;
                    continue;
                }

                if (c == '/' && Peek(1) == '/')
                {
                    while (_position < _text.Length && _text[_position] != '\n')
                    {
                        _position++;
                    }

                    AddComment(start);
                    continue;
                }

                if (c == '/' && Peek(1) == '*')
                {
                    int close = _text.IndexOf("*/", _position + 2, StringComparison.Ordinal);
                    if (close < 0)
                    {
                        _position = _text.Length;
                        _diagnostics.Report(MossDiagnostics.UnterminatedComment, TextSpan.FromBounds(start, start + 2),
                            "unterminated block comment", "close the comment with `*/`");
                    }
                    else
                    {
                        _position = close + 2;
                    }

                    AddComment(start);
                    continue;
                }

                if (IsIdentStart(c))
                {
                    ScanIdentifier(MossTokenKind.Identifier, start);
                    continue;
                }

                if (c == '@' && IsIdentStart(Peek(1)))
                {
                    _position++;
                    ScanIdentifier(MossTokenKind.AtKeyword, start);
                    continue;
                }

                if (char.IsAsciiDigit(c) || (c == '.' && char.IsAsciiDigit(Peek(1))))
                {
                    ScanNumber(start, negative: false);
                    continue;
                }

                if (c == '-' && (char.IsAsciiDigit(Peek(1)) || (Peek(1) == '.' && char.IsAsciiDigit(Peek(2))))
                    && StartsNegativeNumber())
                {
                    _position++;
                    ScanNumber(start, negative: true);
                    continue;
                }

                if (c == '#')
                {
                    ScanHex(start);
                    continue;
                }

                if (c == '"')
                {
                    ScanString(start);
                    continue;
                }

                MossTokenKind? punctuation = c switch
                {
                    '{' => MossTokenKind.LBrace,
                    '}' => MossTokenKind.RBrace,
                    '(' => MossTokenKind.LParen,
                    ')' => MossTokenKind.RParen,
                    ':' => MossTokenKind.Colon,
                    ';' => MossTokenKind.Semicolon,
                    ',' => MossTokenKind.Comma,
                    '+' => MossTokenKind.Plus,
                    '-' => MossTokenKind.Minus,
                    '*' => MossTokenKind.Star,
                    '/' => MossTokenKind.Slash,
                    '|' => MossTokenKind.Pipe,
                    '[' => MossTokenKind.LBracket,
                    ']' => MossTokenKind.RBracket,
                    '=' => MossTokenKind.Equals,
                    _ => null,
                };
                _position++;
                if (punctuation is { } kind)
                {
                    Add(kind, start, _position);
                    continue;
                }

                // Consume a whole surrogate pair so that the diagnostic points at one character.
                if (char.IsHighSurrogate(c) && char.IsLowSurrogate(Current))
                {
                    _position++;
                }

                string character = _text[start.._position];
                _diagnostics.Report(MossDiagnostics.UnexpectedCharacter, TextSpan.FromBounds(start, _position),
                    $"unexpected character `{character}`", "remove it; .moss values contain no logic or selectors");
                Add(MossTokenKind.Bad, start, _position);
            }

            _tokens.Add(new MossToken(MossTokenKind.EndOfFile, "", new TextSpan(_text.Length, 0))
            {
                SpaceBefore = _space,
            });
            return _tokens.ToImmutable();
        }

        private bool StartsNegativeNumber()
        {
            if (_tokens.Count == 0)
            {
                return true;
            }

            MossToken previous = _tokens[^1];
            if (_space)
            {
                return true;
            }

            return previous.Kind is MossTokenKind.LParen or MossTokenKind.Comma or MossTokenKind.Colon
                or MossTokenKind.Newline or MossTokenKind.Star or MossTokenKind.Slash or MossTokenKind.Plus
                or MossTokenKind.Minus or MossTokenKind.LBrace or MossTokenKind.Semicolon;
        }

        private void ScanIdentifier(MossTokenKind kind, int start)
        {
            while (true)
            {
                char c = Current;
                if (IsIdentPart(c))
                {
                    _position++;
                }
                else if ((c == '-' && IsIdentPart(Peek(1))) || (c == '.' && IsIdentStart(Peek(1))))
                {
                    _position++;
                }
                else
                {
                    break;
                }
            }

            Add(kind, start, _position);
        }

        private void ScanNumber(int start, bool negative)
        {
            int digitsStart = _position;
            while (char.IsAsciiDigit(Current))
            {
                _position++;
            }

            if (Current == '.' && char.IsAsciiDigit(Peek(1)))
            {
                _position++;
                while (char.IsAsciiDigit(Current))
                {
                    _position++;
                }
            }

            bool validNumber = double.TryParse(_text.AsSpan(digitsStart, _position - digitsStart),
                NumberStyles.Float, CultureInfo.InvariantCulture, out double value) && double.IsFinite(value);
            if (negative)
            {
                value = -value;
            }

            int unitStart = _position;
            if (Current == '%')
            {
                _position++;
            }
            else
            {
                while (char.IsAsciiLetter(Current))
                {
                    _position++;
                }
            }

            string unit = _text[unitStart.._position];
            if (unit.Length > 0 && !AllUnits.Contains(unit))
            {
                string? suggestion = Suggestions.Best(unit, AllUnits);
                _diagnostics.Report(MossDiagnostics.UnknownUnit, TextSpan.FromBounds(unitStart, _position),
                    $"unknown unit `{unit}`",
                    suggestion is null
                        ? "use one of: " + string.Join(" ", AllUnits)
                        : $"did you mean `{suggestion}`?",
                    suggestion is null
                        ? Array.Empty<LfFix>()
                        : new[]
                        {
                            _diagnostics.Replace(TextSpan.FromBounds(unitStart, _position), suggestion,
                                $"replace `{unit}` with `{suggestion}`", mechanical: false),
                        });
            }

            if (!validNumber)
            {
                _diagnostics.Report(MossDiagnostics.InvalidNumber, TextSpan.FromBounds(start, _position),
                    "numeric literal is outside the finite number range", "use a finite number with fewer digits");
                Add(MossTokenKind.Bad, start, _position);
                return;
            }

            Add(unit.Length == 0 ? MossTokenKind.Number : MossTokenKind.Dimension, start, _position,
                value, unit);
        }

        private void ScanHex(int start)
        {
            _position++;
            while (char.IsAsciiLetterOrDigit(Current))
            {
                _position++;
            }

            string text = _text[start.._position];
            if (!Values.Color.TryParseHex(text, out _))
            {
                _diagnostics.Report(MossDiagnostics.InvalidHexColor, TextSpan.FromBounds(start, _position),
                    $"invalid hex colour `{text}`", "write #rgb, #rgba, #rrggbb or #rrggbbaa");
            }

            Add(MossTokenKind.HexColor, start, _position);
        }

        private void ScanString(int start)
        {
            _position++;
            while (_position < _text.Length && _text[_position] is not ('"' or '\n'))
            {
                _position += _text[_position] == '\\' && _position + 1 < _text.Length ? 2 : 1;
            }

            if (Current == '"')
            {
                _position++;
            }
            else
            {
                _diagnostics.Report(MossDiagnostics.UnterminatedString, TextSpan.FromBounds(start, _position),
                    "unterminated string", "close the string with `\"` before the end of the line",
                    _diagnostics.Replace(new TextSpan(_position, 0), "\"", "insert the closing quote",
                        mechanical: true));
            }

            Add(MossTokenKind.String, start, _position);
        }

        private void AddComment(int start)
        {
            _tokens.Add(new MossToken(MossTokenKind.Comment, _text[start.._position],
                TextSpan.FromBounds(start, _position))
            {
                SameLine = _tokenOnLine,
                SpaceBefore = _space,
            });
            _space = true;
        }

        private void Add(MossTokenKind kind, int start, int end, double number = 0, string unit = "")
        {
            _tokens.Add(new MossToken(kind, _text[start..end], TextSpan.FromBounds(start, end))
            {
                NumberValue = number,
                Unit = unit,
                SpaceBefore = _space,
            });
            _space = false;
            if (kind != MossTokenKind.Newline)
            {
                _tokenOnLine = true;
            }
        }
    }
}
