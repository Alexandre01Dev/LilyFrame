using System.Collections.Immutable;
using LillyFrame.Model.Diagnostics;

namespace LillyFrame.Style.Fstyl.Syntax;

/// <summary>
/// Recursive-descent parser of .fstyl with error recovery: a malformed declaration is reported and skipped up to the
/// next line, <c>;</c> or <c>}</c>, so that one mistake yields one diagnostic and the rest of the file is still
/// checked. Comments and blank lines are kept as trivia for the formatter.
/// </summary>
public sealed class FstylParser
{
    /// <summary>The four interaction states (docs/spec.md §4.6).</summary>
    public static readonly ImmutableArray<string> STATES = ImmutableArray.Create("hover", "focus", "active", "disabled");

    private enum BlockContext
    {
        Tokens,
        Breakpoints,
        Style,
        State,
        Breakpoint,
        Keyframe,
    }

    private readonly ImmutableArray<FstylToken> _tokens;
    private readonly DiagnosticBag _diagnostics;
    private readonly SourceText _source;
    private readonly List<FstylToken> _pendingComments = new List<FstylToken>();
    private int _index;
    private bool _pendingBlankLine;

    private FstylParser(SourceText source, ImmutableArray<FstylToken> tokens, DiagnosticBag diagnostics)
    {
        _source = source;
        _tokens = tokens;
        _diagnostics = diagnostics;
    }

    public static FstylFile Parse(SourceText source, DiagnosticBag diagnostics)
    {
        ArgumentNullException.ThrowIfNull(source);
        ArgumentNullException.ThrowIfNull(diagnostics);
        ImmutableArray<FstylToken> tokens = FstylLexer.Lex(source, diagnostics);
        return new FstylParser(source, tokens, diagnostics).ParseFile();
    }

    // ------------------------------------------------------------ token cursor

    /// <summary>The current significant token; comments are moved to the pending trivia list.</summary>
    private FstylToken Current
    {
        get
        {
            while (_tokens[_index].Kind == FstylTokenKind.Comment)
            {
                _pendingComments.Add(_tokens[_index]);
                _index++;
            }

            return _tokens[_index];
        }
    }

    private FstylTokenKind Kind => Current.Kind;

    private FstylToken PeekSignificant(int offset)
    {
        int index = _index;
        int seen = -1;
        while (index < _tokens.Length - 1)
        {
            if (_tokens[index].Kind != FstylTokenKind.Comment)
            {
                seen++;
                if (seen == offset)
                {
                    return _tokens[index];
                }
            }

            index++;
        }

        return _tokens[^1];
    }

    private FstylToken Advance()
    {
        FstylToken token = Current;
        if (token.Kind != FstylTokenKind.EndOfFile)
        {
            _index++;
        }

        return token;
    }

    private bool Accept(FstylTokenKind kind)
    {
        if (Kind == kind)
        {
            Advance();
            return true;
        }

        return false;
    }

    private void SkipNewlines()
    {
        while (Kind == FstylTokenKind.Newline || Kind == FstylTokenKind.Semicolon)
        {
            FstylToken token = Advance();
            if (token.Kind == FstylTokenKind.Newline && token.Text.Count(c => c == '\n') >= 2)
            {
                _pendingBlankLine = true;
            }
        }
    }

    private FstylTrivia TakeLeading()
    {
        bool blank = _pendingBlankLine;
        _pendingBlankLine = false;
        if (_pendingComments.Count == 0)
        {
            return blank ? new FstylTrivia(true, ImmutableArray<string>.Empty) : FstylTrivia.None;
        }

        ImmutableArray<string> comments = _pendingComments.Select(c => c.Text.TrimEnd()).ToImmutableArray();
        _pendingComments.Clear();
        return new FstylTrivia(blank, comments);
    }

    /// <summary>Same-line comments that follow the construct just parsed.</summary>
    private string? TakeTrailing()
    {
        // Materialise comments up to the end of the line.
        _ = Current;
        List<FstylToken> sameLine = _pendingComments.Where(c => c.SameLine).ToList();
        if (sameLine.Count == 0)
        {
            return null;
        }

        _pendingComments.RemoveAll(c => c.SameLine);
        return string.Join(" ", sameLine.Select(c => c.Text.TrimEnd()));
    }

    private TextSpan Here => Current.Span;

    private void ReportExpected(string expected, string? help = null)
    {
        FstylToken token = Current;
        string found = Describe(token);
        _diagnostics.Report(FstylDiagnostics.ExpectedToken, token.Span, $"expected {expected}, found {found}", help);
    }

    private static string Describe(FstylToken token) => token.Kind switch
    {
        FstylTokenKind.EndOfFile => "end of file",
        FstylTokenKind.Newline => "end of line",
        _ => $"`{token.Text}`",
    };

    /// <summary>Skips to the end of the current line, a <c>;</c>, or an unbalanced <c>}</c> (not consumed).</summary>
    private void RecoverToLineEnd()
    {
        int depth = 0;
        while (Kind != FstylTokenKind.EndOfFile)
        {
            switch (Kind)
            {
                case FstylTokenKind.LBrace or FstylTokenKind.LParen:
                    depth++;
                    break;
                case FstylTokenKind.RParen when depth > 0:
                    depth--;
                    break;
                case FstylTokenKind.RBrace when depth > 0:
                    depth--;
                    break;
                case FstylTokenKind.RBrace:
                    return;
                case FstylTokenKind.Newline or FstylTokenKind.Semicolon when depth == 0:
                    return;
            }

            Advance();
        }
    }

    /// <summary>Skips a top-level construct: to the end of its brace block if it has one, else to end of line.</summary>
    private void RecoverTopLevel()
    {
        int depth = 0;
        while (Kind != FstylTokenKind.EndOfFile)
        {
            FstylToken token = Advance();
            if (token.Kind == FstylTokenKind.LBrace)
            {
                depth++;
            }
            else if (token.Kind == FstylTokenKind.RBrace)
            {
                depth--;
                if (depth <= 0)
                {
                    return;
                }
            }
            else if (token.Kind == FstylTokenKind.Newline && depth == 0)
            {
                return;
            }
        }
    }

    // ------------------------------------------------------------ file and items

    private FstylFile ParseFile()
    {
        ImmutableArray<ItemNode>.Builder items = ImmutableArray.CreateBuilder<ItemNode>();
        while (true)
        {
            SkipNewlines();
            if (Kind == FstylTokenKind.EndOfFile)
            {
                break;
            }

            FstylTrivia leading = TakeLeading();
            int before = _index;
            ItemNode? item = ParseItem();
            if (item is not null)
            {
                items.Add(item with { Leading = leading, TrailingComment = TakeTrailing() });
            }
            else if (_index == before)
            {
                Advance();
            }
        }

        FstylTrivia trailing = TakeLeading();
        return new FstylFile(items.ToImmutable(), trailing, _source);
    }

    private ItemNode? ParseItem()
    {
        FstylToken token = Current;
        if (token.Kind == FstylTokenKind.Identifier)
        {
            switch (token.Text)
            {
                case "tokens":
                {
                    Advance();
                    BlockNode body = ParseBlock(BlockContext.Tokens);
                    return new TokensNode(body, token.Span.Union(body.Span));
                }

                case "breakpoints":
                {
                    Advance();
                    BlockNode body = ParseBlock(BlockContext.Breakpoints);
                    return new BreakpointsNode(body, token.Span.Union(body.Span));
                }

                case "style":
                    return ParseStyle();
            }
        }

        if (token.Kind == FstylTokenKind.AtKeyword && token.Text == "@keyframes")
        {
            return ParseKeyframes();
        }

        string help = token.Kind == FstylTokenKind.Identifier && Suggestions.Best(token.Text,
            new[] { "tokens", "breakpoints", "style" }) is { } suggestion
            ? $"did you mean `{suggestion}`?"
            : "start the item with `tokens`, `breakpoints`, `style` or `@keyframes`";
        _diagnostics.Report(FstylDiagnostics.UnexpectedTopLevel, token.Span,
            $"unexpected {Describe(token)} at top level", help);
        RecoverTopLevel();
        return null;
    }

    private StyleNode? ParseStyle()
    {
        FstylToken keyword = Advance();
        if (Kind != FstylTokenKind.Identifier)
        {
            ReportExpected("a style name", "write `style name { … }`");
            RecoverTopLevel();
            return null;
        }

        FstylToken name = Advance();
        string? extends = null;
        TextSpan? extendsSpan = null;
        if (Kind == FstylTokenKind.Identifier && Current.Text == "extends")
        {
            Advance();
            if (Kind == FstylTokenKind.Identifier)
            {
                FstylToken parent = Advance();
                extends = parent.Text;
                extendsSpan = parent.Span;
            }
            else
            {
                ReportExpected("the name of the style to extend");
            }
        }

        if (Kind != FstylTokenKind.LBrace)
        {
            ReportExpected("`{`");
            RecoverTopLevel();
            return null;
        }

        BlockNode body = ParseBlock(BlockContext.Style);
        return new StyleNode(name.Text, name.Span, extends, extendsSpan, body, keyword.Span.Union(body.Span));
    }

    private KeyframesNode? ParseKeyframes()
    {
        FstylToken keyword = Advance();
        if (Kind != FstylTokenKind.Identifier)
        {
            ReportExpected("a keyframes name", "write `@keyframes name { from { … } to { … } }`");
            RecoverTopLevel();
            return null;
        }

        FstylToken name = Advance();
        if (!Accept(FstylTokenKind.LBrace))
        {
            ReportExpected("`{`");
            RecoverTopLevel();
            return null;
        }

        ImmutableArray<KeyframeNode>.Builder frames = ImmutableArray.CreateBuilder<KeyframeNode>();
        while (true)
        {
            SkipNewlines();
            if (Kind is FstylTokenKind.RBrace or FstylTokenKind.EndOfFile)
            {
                break;
            }

            FstylTrivia leading = TakeLeading();
            int before = _index;
            KeyframeNode? frame = ParseKeyframe();
            if (frame is not null)
            {
                frames.Add(frame with { Leading = leading, TrailingComment = TakeTrailing() });
            }
            else if (_index == before)
            {
                Advance();
            }
        }

        FstylTrivia dangling = TakeLeading();
        TextSpan end = Here;
        if (!Accept(FstylTokenKind.RBrace))
        {
            ReportExpected("`}` to close the keyframes");
        }

        return new KeyframesNode(name.Text, name.Span, frames.ToImmutable(), dangling, keyword.Span.Union(end));
    }

    private KeyframeNode? ParseKeyframe()
    {
        TextSpan start = Here;
        ImmutableArray<ValueNode>.Builder selectors = ImmutableArray.CreateBuilder<ValueNode>();
        while (true)
        {
            FstylToken token = Current;
            if (token.Kind == FstylTokenKind.Identifier)
            {
                Advance();
                selectors.Add(new IdentifierNode(token.Text, token.Span));
            }
            else if (token.Kind is FstylTokenKind.Dimension or FstylTokenKind.Number)
            {
                Advance();
                selectors.Add(new NumberNode(token.NumberValue, token.Unit, token.Span));
            }
            else
            {
                ReportExpected("a keyframe selector (`from`, `to` or a percentage)");
                RecoverToLineEnd();
                return null;
            }

            if (!Accept(FstylTokenKind.Comma))
            {
                break;
            }
        }

        if (Kind != FstylTokenKind.LBrace)
        {
            ReportExpected("`{`");
            RecoverToLineEnd();
            return null;
        }

        BlockNode body = ParseBlock(BlockContext.Keyframe);
        return new KeyframeNode(selectors.ToImmutable(), body, start.Union(body.Span));
    }

    // ------------------------------------------------------------ blocks and members

    private BlockNode ParseBlock(BlockContext context)
    {
        TextSpan open = Here;
        if (!Accept(FstylTokenKind.LBrace))
        {
            ReportExpected("`{`");
            return new BlockNode(ImmutableArray<MemberNode>.Empty, open);
        }

        ImmutableArray<MemberNode>.Builder members = ImmutableArray.CreateBuilder<MemberNode>();
        while (true)
        {
            SkipNewlines();
            if (Kind is FstylTokenKind.RBrace or FstylTokenKind.EndOfFile)
            {
                break;
            }

            FstylTrivia leading = TakeLeading();
            int before = _index;
            MemberNode? member = ParseMember(context);
            if (member is not null)
            {
                members.Add(member with { Leading = leading, TrailingComment = TakeTrailing() });
            }
            else if (_index == before)
            {
                Advance();
            }
        }

        FstylTrivia dangling = TakeLeading();
        TextSpan close = Here;
        if (!Accept(FstylTokenKind.RBrace))
        {
            _diagnostics.Report(FstylDiagnostics.ExpectedToken, close, "expected `}` to close the block",
                "add the missing `}`",
                _diagnostics.Replace(new TextSpan(close.Start, 0), "}", "insert `}`", mechanical: false));
        }

        return new BlockNode(members.ToImmutable(), open.Union(close)) { DanglingComments = dangling };
    }

    private MemberNode? ParseMember(BlockContext context)
    {
        FstylToken token = Current;
        if (token.Kind == FstylTokenKind.Colon)
        {
            return ParseStateBlock(context);
        }

        if (token.Kind == FstylTokenKind.AtKeyword)
        {
            return ParseBreakpointBlock(context);
        }

        if (token.Kind != FstylTokenKind.Identifier)
        {
            ReportExpected("a property name", "declarations are written `name: value`");
            RecoverToLineEnd();
            return null;
        }

        Advance();
        if (Kind == FstylTokenKind.LBrace)
        {
            _diagnostics.Report(FstylDiagnostics.InvalidNesting, token.Span,
                $"`{token.Text} {{ … }}` cannot appear inside a block",
                "states are written `:hover { … }` and breakpoints `@compact { … }`");
            ParseBlock(context);
            return null;
        }

        if (!Accept(FstylTokenKind.Colon))
        {
            ReportExpected($"`:` after `{token.Text}`", $"write `{token.Text}: value`");
            RecoverToLineEnd();
            return null;
        }

        if (IsValueEnd(Kind))
        {
            _diagnostics.Report(FstylDiagnostics.MissingValue, token.Span.Union(Here),
                $"`{token.Text}` has no value", $"write `{token.Text}: value` or remove the line");
            return new DeclarationNode(token.Text, token.Span, null, token.Span);
        }

        ValueListNode? value = ParseValueList();
        if (value is null)
        {
            RecoverToLineEnd();
            return null;
        }

        if (!IsValueEnd(Kind))
        {
            ReportExpected("end of the declaration", "put one declaration per line, or separate them with `;`");
            RecoverToLineEnd();
        }

        return new DeclarationNode(token.Text, token.Span, value, token.Span.Union(value.Span));
    }

    private MemberNode? ParseStateBlock(BlockContext context)
    {
        FstylToken colon = Advance();
        if (Kind != FstylTokenKind.Identifier || Current.SpaceBefore)
        {
            ReportExpected("a state name after `:`", "write `:hover { … }`");
            RecoverToLineEnd();
            return null;
        }

        FstylToken name = Advance();
        TextSpan nameSpan = colon.Span.Union(name.Span);
        BlockNode body = ParseBlock(BlockContext.State);
        TextSpan span = colon.Span.Union(body.Span);
        if (context is not (BlockContext.Style or BlockContext.Breakpoint))
        {
            _diagnostics.Report(FstylDiagnostics.InvalidNesting, nameSpan,
                $"a state block cannot appear inside {DescribeContext(context)}",
                "state blocks go directly inside a style or a breakpoint block");
            return null;
        }

        if (!STATES.Contains(name.Text))
        {
            string? suggestion = Suggestions.Best(name.Text, STATES);
            _diagnostics.Report(FstylDiagnostics.UnknownState, nameSpan, $"unknown state `:{name.Text}`",
                suggestion is null ? "use :hover, :focus, :active or :disabled" : $"did you mean `:{suggestion}`?",
                suggestion is null
                    ? Array.Empty<LfFix>()
                    : new[] { _diagnostics.Replace(name.Span, suggestion, $"replace with `:{suggestion}`", false) });
            return null;
        }

        return new StateBlockNode(name.Text, nameSpan, body, span);
    }

    private MemberNode? ParseBreakpointBlock(BlockContext context)
    {
        FstylToken at = Advance();
        string name = at.Text[1..];
        if (Kind != FstylTokenKind.LBrace)
        {
            ReportExpected($"`{{` after `{at.Text}`");
            RecoverToLineEnd();
            return null;
        }

        BlockNode body = ParseBlock(BlockContext.Breakpoint);
        if (context != BlockContext.Style)
        {
            _diagnostics.Report(FstylDiagnostics.InvalidNesting, at.Span,
                $"a breakpoint block cannot appear inside {DescribeContext(context)}",
                "breakpoint blocks go directly inside a style; put state blocks inside them, not the reverse");
            return null;
        }

        return new BreakpointBlockNode(name, at.Span, body, at.Span.Union(body.Span));
    }

    private static string DescribeContext(BlockContext context) => context switch
    {
        BlockContext.Tokens => "`tokens`",
        BlockContext.Breakpoints => "`breakpoints`",
        BlockContext.State => "a state block",
        BlockContext.Breakpoint => "a breakpoint block",
        BlockContext.Keyframe => "a keyframe",
        _ => "a style",
    };

    private static bool IsValueEnd(FstylTokenKind kind) => kind is FstylTokenKind.Newline
        or FstylTokenKind.Semicolon or FstylTokenKind.RBrace or FstylTokenKind.EndOfFile;

    // ------------------------------------------------------------ values

    private ValueListNode? ParseValueList(bool insideParens = false)
    {
        ImmutableArray<ValueSequenceNode>.Builder items = ImmutableArray.CreateBuilder<ValueSequenceNode>();
        TextSpan start = Here;
        while (true)
        {
            ValueSequenceNode? sequence = ParseSequence(insideParens);
            if (sequence is null)
            {
                return null;
            }

            items.Add(sequence);
            if (!Accept(FstylTokenKind.Comma))
            {
                break;
            }

            // A trailing comma continues the value on the next line.
            while (Kind == FstylTokenKind.Newline)
            {
                Advance();
            }
        }

        return new ValueListNode(items.ToImmutable(), start.Union(items[^1].Span));
    }

    private ValueSequenceNode? ParseSequence(bool insideParens)
    {
        ImmutableArray<ValueNode>.Builder components = ImmutableArray.CreateBuilder<ValueNode>();
        while (true)
        {
            if (insideParens)
            {
                while (Kind == FstylTokenKind.Newline)
                {
                    Advance();
                }
            }

            FstylTokenKind kind = Kind;
            if (kind is FstylTokenKind.Comma or FstylTokenKind.RParen || IsValueEnd(kind))
            {
                break;
            }

            ValueNode? component = ParseAdditive();
            if (component is null)
            {
                return null;
            }

            components.Add(component);
        }

        if (components.Count == 0)
        {
            ReportExpected("a value");
            return null;
        }

        return new ValueSequenceNode(components.ToImmutable(), components[0].Span.Union(components[^1].Span));
    }

    private ValueNode? ParseAdditive()
    {
        ValueNode? left = ParseMultiplicative();
        while (left is not null && Kind is FstylTokenKind.Plus or FstylTokenKind.Minus)
        {
            BinaryOperator op = Advance().Kind == FstylTokenKind.Plus ? BinaryOperator.Add : BinaryOperator.Subtract;
            ValueNode? right = ParseMultiplicative();
            if (right is null)
            {
                return null;
            }

            left = new BinaryNode(left, op, right, left.Span.Union(right.Span));
        }

        return left;
    }

    private ValueNode? ParseMultiplicative()
    {
        ValueNode? left = ParseUnary();
        while (left is not null && Kind is FstylTokenKind.Star or FstylTokenKind.Slash)
        {
            BinaryOperator op = Advance().Kind == FstylTokenKind.Star ? BinaryOperator.Multiply : BinaryOperator.Divide;
            ValueNode? right = ParseUnary();
            if (right is null)
            {
                return null;
            }

            left = new BinaryNode(left, op, right, left.Span.Union(right.Span));
        }

        return left;
    }

    private ValueNode? ParseUnary()
    {
        if (Kind == FstylTokenKind.Minus)
        {
            FstylToken minus = Advance();
            ValueNode? operand = ParseUnary();
            return operand is null ? null : new NegateNode(operand, minus.Span.Union(operand.Span));
        }

        return ParsePrimary();
    }

    private ValueNode? ParsePrimary()
    {
        FstylToken token = Current;
        switch (token.Kind)
        {
            case FstylTokenKind.Number:
            case FstylTokenKind.Dimension:
                Advance();
                return new NumberNode(token.NumberValue, token.Unit, token.Span);
            case FstylTokenKind.HexColor:
                Advance();
                return new HexColorNode(token.Text, token.Span);
            case FstylTokenKind.String:
                Advance();
                return new StringNode(token.Text, token.Span);
            case FstylTokenKind.Identifier:
            {
                Advance();
                if (Kind == FstylTokenKind.LParen && !Current.SpaceBefore)
                {
                    Advance();
                    ValueListNode? arguments = Kind == FstylTokenKind.RParen
                        ? new ValueListNode(ImmutableArray<ValueSequenceNode>.Empty, Here)
                        : ParseValueList(insideParens: true);
                    if (arguments is null)
                    {
                        return null;
                    }

                    TextSpan close = Here;
                    if (!Accept(FstylTokenKind.RParen))
                    {
                        ReportExpected($"`)` to close `{token.Text}(`");
                        return null;
                    }

                    return new FunctionNode(token.Text, token.Span, arguments, token.Span.Union(close));
                }

                return new IdentifierNode(token.Text, token.Span);
            }

            case FstylTokenKind.LParen:
            {
                Advance();
                ValueNode? inner = ParseAdditive();
                if (inner is null)
                {
                    return null;
                }

                TextSpan close = Here;
                if (!Accept(FstylTokenKind.RParen))
                {
                    ReportExpected("`)`");
                    return null;
                }

                return new ParenthesizedNode(inner, token.Span.Union(close));
            }

            case FstylTokenKind.Bad:
                // Already reported by the lexer.
                Advance();
                return null;
            default:
                ReportExpected("a value");
                return null;
        }
    }
}
