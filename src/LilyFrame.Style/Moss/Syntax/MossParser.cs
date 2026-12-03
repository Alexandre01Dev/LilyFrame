using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;

namespace LilyFrame.Style.Moss.Syntax;

/// <summary>
/// Recursive-descent parser of .moss with error recovery: a malformed declaration is reported and skipped up to the
/// next line, <c>;</c> or <c>}</c>, so that one mistake yields one diagnostic and the rest of the file is still
/// checked. Comments and blank lines are kept as trivia for the formatter.
/// </summary>
public sealed class MossParser
{
    /// <summary>The four interaction states (docs/spec.md §4.6).</summary>
    public static readonly ImmutableArray<string> STATES = ImmutableArray.Create(
        "hover", "focus", "active", "disabled");

    private enum BlockContext
    {
        Tokens,
        Breakpoints,
        Style,
        State,
        Breakpoint,
        Keyframe,

        /// <summary>The body of a yes/no variant, of a choice's option or of a <c>when</c>: as a style's, without
        /// variants.</summary>
        Variant,

        /// <summary>The body of a choice variant: option blocks only.</summary>
        Choice,
    }

    /// <summary>The words the variant syntax reserves: none can name a variant or an option.</summary>
    public static readonly ImmutableArray<string> VARIANT_KEYWORDS = ImmutableArray.Create(
        "variant", "when", "and", "default");

    private readonly ImmutableArray<MossToken> _tokens;
    private readonly DiagnosticBag _diagnostics;
    private readonly SourceText _source;
    private readonly List<MossToken> _pendingComments = new List<MossToken>();
    private int _index;
    private bool _pendingBlankLine;

    private MossParser(SourceText source, ImmutableArray<MossToken> tokens, DiagnosticBag diagnostics)
    {
        _source = source;
        _tokens = tokens;
        _diagnostics = diagnostics;
    }

    public static MossFile Parse(SourceText source, DiagnosticBag diagnostics)
    {
        ArgumentNullException.ThrowIfNull(source);
        ArgumentNullException.ThrowIfNull(diagnostics);
        ImmutableArray<MossToken> tokens = MossLexer.Lex(source, diagnostics);
        return new MossParser(source, tokens, diagnostics).ParseFile();
    }

    // ------------------------------------------------------------ token cursor

    /// <summary>The current significant token; comments are moved to the pending trivia list.</summary>
    private MossToken Current
    {
        get
        {
            while (_tokens[_index].Kind == MossTokenKind.Comment)
            {
                _pendingComments.Add(_tokens[_index]);
                _index++;
            }

            return _tokens[_index];
        }
    }

    private MossTokenKind Kind => Current.Kind;

    private MossToken PeekSignificant(int offset)
    {
        int index = _index;
        int seen = -1;
        while (index < _tokens.Length - 1)
        {
            if (_tokens[index].Kind != MossTokenKind.Comment)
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

    private MossToken Advance()
    {
        MossToken token = Current;
        if (token.Kind != MossTokenKind.EndOfFile)
        {
            _index++;
        }

        return token;
    }

    private bool Accept(MossTokenKind kind)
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
        while (Kind == MossTokenKind.Newline || Kind == MossTokenKind.Semicolon)
        {
            MossToken token = Advance();
            if (token.Kind == MossTokenKind.Newline && token.Text.Count(c => c == '\n') >= 2)
            {
                _pendingBlankLine = true;
            }
        }
    }

    private MossTrivia TakeLeading()
    {
        bool blank = _pendingBlankLine;
        _pendingBlankLine = false;
        if (_pendingComments.Count == 0)
        {
            return blank ? new MossTrivia(true, ImmutableArray<string>.Empty) : MossTrivia.None;
        }

        ImmutableArray<string> comments = _pendingComments.Select(c => c.Text.TrimEnd()).ToImmutableArray();
        _pendingComments.Clear();
        return new MossTrivia(blank, comments);
    }

    /// <summary>Same-line comments that follow the construct just parsed.</summary>
    private string? TakeTrailing()
    {
        // Materialise comments up to the end of the line.
        _ = Current;
        List<MossToken> sameLine = _pendingComments.Where(c => c.SameLine).ToList();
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
        MossToken token = Current;
        string found = Describe(token);
        _diagnostics.Report(MossDiagnostics.ExpectedToken, token.Span, $"expected {expected}, found {found}", help);
    }

    private static string Describe(MossToken token) => token.Kind switch
    {
        MossTokenKind.EndOfFile => "end of file",
        MossTokenKind.Newline => "end of line",
        _ => $"`{token.Text}`",
    };

    /// <summary>Skips to the end of the current line, a <c>;</c>, or an unbalanced <c>}</c> (not consumed).</summary>
    private void RecoverToLineEnd()
    {
        int depth = 0;
        while (Kind != MossTokenKind.EndOfFile)
        {
            switch (Kind)
            {
                case MossTokenKind.LBrace or MossTokenKind.LParen:
                    depth++;
                    break;
                case MossTokenKind.RParen when depth > 0:
                    depth--;
                    break;
                case MossTokenKind.RBrace when depth > 0:
                    depth--;
                    break;
                case MossTokenKind.RBrace:
                    return;
                case MossTokenKind.Newline or MossTokenKind.Semicolon when depth == 0:
                    return;
            }

            Advance();
        }
    }

    /// <summary>Skips a top-level construct to the end of its brace block if it has one, else to end of line.
    /// </summary>
    private void RecoverTopLevel()
    {
        int depth = 0;
        while (Kind != MossTokenKind.EndOfFile)
        {
            MossToken token = Advance();
            if (token.Kind == MossTokenKind.LBrace)
            {
                depth++;
            }
            else if (token.Kind == MossTokenKind.RBrace)
            {
                depth--;
                if (depth <= 0)
                {
                    return;
                }
            }
            else if (token.Kind == MossTokenKind.Newline && depth == 0)
            {
                return;
            }
        }
    }

    // ------------------------------------------------------------ file and items

    private MossFile ParseFile()
    {
        ImmutableArray<ItemNode>.Builder items = ImmutableArray.CreateBuilder<ItemNode>();
        while (true)
        {
            SkipNewlines();
            if (Kind == MossTokenKind.EndOfFile)
            {
                break;
            }

            MossTrivia leading = TakeLeading();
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

        MossTrivia trailing = TakeLeading();
        return new MossFile(items.ToImmutable(), trailing, _source);
    }

    private ItemNode? ParseItem()
    {
        MossToken token = Current;
        if (token.Kind == MossTokenKind.Identifier)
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

        if (token.Kind == MossTokenKind.AtKeyword && token.Text == "@keyframes")
        {
            return ParseKeyframes();
        }

        string help = token.Kind == MossTokenKind.Identifier && Suggestions.Best(token.Text,
            new[] { "tokens", "breakpoints", "style" }) is { } suggestion
            ? $"did you mean `{suggestion}`?"
            : "start the item with `tokens`, `breakpoints`, `style` or `@keyframes`";
        _diagnostics.Report(MossDiagnostics.UnexpectedTopLevel, token.Span,
            $"unexpected {Describe(token)} at top level", help);
        RecoverTopLevel();
        return null;
    }

    private StyleNode? ParseStyle()
    {
        MossToken keyword = Advance();
        if (Kind != MossTokenKind.Identifier)
        {
            ReportExpected("a style name", "write `style name { … }`");
            RecoverTopLevel();
            return null;
        }

        MossToken name = Advance();
        string? extends = null;
        TextSpan? extendsSpan = null;
        if (Kind == MossTokenKind.Identifier && Current.Text == "extends")
        {
            Advance();
            if (Kind == MossTokenKind.Identifier)
            {
                MossToken parent = Advance();
                extends = parent.Text;
                extendsSpan = parent.Span;
            }
            else
            {
                ReportExpected("the name of the style to extend");
            }
        }

        if (Kind != MossTokenKind.LBrace)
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
        MossToken keyword = Advance();
        if (Kind != MossTokenKind.Identifier)
        {
            ReportExpected("a keyframes name", "write `@keyframes name { from { … } to { … } }`");
            RecoverTopLevel();
            return null;
        }

        MossToken name = Advance();
        if (!Accept(MossTokenKind.LBrace))
        {
            ReportExpected("`{`");
            RecoverTopLevel();
            return null;
        }

        ImmutableArray<KeyframeNode>.Builder frames = ImmutableArray.CreateBuilder<KeyframeNode>();
        while (true)
        {
            SkipNewlines();
            if (Kind is MossTokenKind.RBrace or MossTokenKind.EndOfFile)
            {
                break;
            }

            MossTrivia leading = TakeLeading();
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

        MossTrivia dangling = TakeLeading();
        TextSpan end = Here;
        if (!Accept(MossTokenKind.RBrace))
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
            MossToken token = Current;
            if (token.Kind == MossTokenKind.Identifier)
            {
                Advance();
                selectors.Add(new IdentifierNode(token.Text, token.Span));
            }
            else if (token.Kind is MossTokenKind.Dimension or MossTokenKind.Number)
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

            if (!Accept(MossTokenKind.Comma))
            {
                break;
            }
        }

        if (Kind != MossTokenKind.LBrace)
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
        if (!Accept(MossTokenKind.LBrace))
        {
            ReportExpected("`{`");
            return new BlockNode(ImmutableArray<MemberNode>.Empty, open);
        }

        ImmutableArray<MemberNode>.Builder members = ImmutableArray.CreateBuilder<MemberNode>();
        while (true)
        {
            SkipNewlines();
            if (Kind is MossTokenKind.RBrace or MossTokenKind.EndOfFile)
            {
                break;
            }

            MossTrivia leading = TakeLeading();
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

        MossTrivia dangling = TakeLeading();
        TextSpan close = Here;
        if (!Accept(MossTokenKind.RBrace))
        {
            _diagnostics.Report(MossDiagnostics.ExpectedToken, close, "expected `}` to close the block",
                "add the missing `}`",
                _diagnostics.Replace(new TextSpan(close.Start, 0), "}", "insert `}`", mechanical: false));
        }

        return new BlockNode(members.ToImmutable(), open.Union(close)) { DanglingComments = dangling };
    }

    private MemberNode? ParseMember(BlockContext context)
    {
        MossToken token = Current;
        if (token.Kind == MossTokenKind.Colon)
        {
            return ParseStateBlock(context);
        }

        if (token.Kind == MossTokenKind.AtKeyword)
        {
            return ParseBreakpointBlock(context);
        }

        if (context == BlockContext.Choice)
        {
            return ParseOptionBlock();
        }

        if (token.Kind != MossTokenKind.Identifier)
        {
            ReportExpected("a property name", "declarations are written `name: value`");
            RecoverToLineEnd();
            return null;
        }

        // `variant name …` and `when term …`: a keyword followed by a name. A declaration has a colon there.
        if (token.Text is "variant" or "when" && PeekSignificant(1).Kind == MossTokenKind.Identifier)
        {
            return token.Text == "variant" ? ParseVariant(context) : ParseWhen(context);
        }

        Advance();
        if (Kind == MossTokenKind.LBrace)
        {
            _diagnostics.Report(MossDiagnostics.InvalidNesting, token.Span,
                $"`{token.Text} {{ … }}` cannot appear inside a block",
                "states are written `:hover { … }` and breakpoints `@compact { … }`");
            ParseBlock(context);
            return null;
        }

        if (!Accept(MossTokenKind.Colon))
        {
            ReportExpected($"`:` after `{token.Text}`", $"write `{token.Text}: value`");
            RecoverToLineEnd();
            return null;
        }

        if (IsValueEnd(Kind))
        {
            _diagnostics.Report(MossDiagnostics.MissingValue, token.Span.Union(Here),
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
        MossToken colon = Advance();
        if (Kind != MossTokenKind.Identifier || Current.SpaceBefore)
        {
            ReportExpected("a state name after `:`", "write `:hover { … }`");
            RecoverToLineEnd();
            return null;
        }

        MossToken name = Advance();
        TextSpan nameSpan = colon.Span.Union(name.Span);
        BlockNode body = ParseBlock(BlockContext.State);
        TextSpan span = colon.Span.Union(body.Span);
        if (context is not (BlockContext.Style or BlockContext.Breakpoint or BlockContext.Variant))
        {
            _diagnostics.Report(MossDiagnostics.InvalidNesting, nameSpan,
                $"a state block cannot appear inside {DescribeContext(context)}",
                "state blocks go directly inside a style, a variant, a `when` or a breakpoint block");
            return null;
        }

        if (!STATES.Contains(name.Text))
        {
            string? suggestion = Suggestions.Best(name.Text, STATES);
            _diagnostics.Report(MossDiagnostics.UnknownState, nameSpan, $"unknown state `:{name.Text}`",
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
        MossToken at = Advance();
        string name = at.Text[1..];
        if (Kind != MossTokenKind.LBrace)
        {
            ReportExpected($"`{{` after `{at.Text}`");
            RecoverToLineEnd();
            return null;
        }

        BlockNode body = ParseBlock(BlockContext.Breakpoint);
        if (context is not (BlockContext.Style or BlockContext.Variant))
        {
            _diagnostics.Report(MossDiagnostics.InvalidNesting, at.Span,
                $"a breakpoint block cannot appear inside {DescribeContext(context)}",
                "breakpoint blocks go directly inside a style, a variant or a `when`; put state blocks inside "
                + "them, not the reverse");
            return null;
        }

        return new BreakpointBlockNode(name, at.Span, body, at.Span.Union(body.Span));
    }

    // ------------------------------------------------------------ variants

    /// <summary><c>variant name { … }</c> or <c>variant name: a | default b | c { a { … } … }</c>.</summary>
    private MemberNode? ParseVariant(BlockContext context)
    {
        MossToken keyword = Advance();
        MossToken name = Advance();
        bool isChoice = false;
        ImmutableArray<VariantOptionSyntax>.Builder options = ImmutableArray.CreateBuilder<VariantOptionSyntax>();
        if (Accept(MossTokenKind.Colon))
        {
            isChoice = true;
            while (true)
            {
                // The list may continue on the next line after a `|`.
                while (options.Count > 0 && Kind == MossTokenKind.Newline)
                {
                    Advance();
                }

                if (Kind != MossTokenKind.Identifier)
                {
                    ReportExpected("an option name",
                        $"write `variant {name.Text}: first | second {{ … }}`; `default` before an option marks the "
                        + "default one");
                    RecoverVariant();
                    return null;
                }

                MossToken option = Advance();
                bool isDefault = false;
                if (option.Text == "default" && Kind == MossTokenKind.Identifier)
                {
                    isDefault = true;
                    option = Advance();
                }

                options.Add(new VariantOptionSyntax(option.Text, option.Span, isDefault));
                if (!Accept(MossTokenKind.Pipe))
                {
                    break;
                }
            }
        }

        if (Kind != MossTokenKind.LBrace)
        {
            ReportExpected(isChoice ? "`|` or `{`" : "`{` or `:`",
                $"write `variant {name.Text} {{ … }}` or `variant {name.Text}: first | second {{ … }}`");
            RecoverVariant();
            return null;
        }

        BlockNode body = ParseBlock(isChoice ? BlockContext.Choice : BlockContext.Variant);
        if (context != BlockContext.Style)
        {
            _diagnostics.Report(MossDiagnostics.InvalidNesting, keyword.Span.Union(name.Span),
                $"a variant cannot be declared inside {DescribeContext(context)}",
                "variants are declared directly inside a style");
            return null;
        }

        return new VariantNode(name.Text, name.Span, isChoice, options.ToImmutable(), body,
            keyword.Span.Union(body.Span));
    }

    /// <summary>One option's block in a choice variant: <c>name { … }</c>.</summary>
    private MemberNode? ParseOptionBlock()
    {
        MossToken token = Current;
        if (token.Kind != MossTokenKind.Identifier || PeekSignificant(1).Kind != MossTokenKind.LBrace)
        {
            ReportExpected("an option block",
                "a choice variant holds one `option { … }` block per option; declarations go inside them");
            RecoverVariant();
            return null;
        }

        Advance();
        BlockNode body = ParseBlock(BlockContext.Variant);
        return new VariantOptionBlockNode(token.Text, token.Span, body, token.Span.Union(body.Span));
    }

    /// <summary><c>when a and b.c { … }</c>.</summary>
    private MemberNode? ParseWhen(BlockContext context)
    {
        MossToken keyword = Advance();
        ImmutableArray<WhenTermSyntax>.Builder terms = ImmutableArray.CreateBuilder<WhenTermSyntax>();
        while (true)
        {
            if (Kind != MossTokenKind.Identifier)
            {
                ReportExpected("a variant name or `variant.option`", "write `when selected and size.small { … }`");
                RecoverVariant();
                return null;
            }

            MossToken term = Advance();
            int dot = term.Text.IndexOf('.', StringComparison.Ordinal);
            terms.Add(dot < 0
                ? new WhenTermSyntax(term.Text, null, term.Span)
                : new WhenTermSyntax(term.Text[..dot], term.Text[(dot + 1)..], term.Span));
            if (Kind == MossTokenKind.Identifier && Current.Text == "and")
            {
                Advance();
                continue;
            }

            break;
        }

        if (Kind != MossTokenKind.LBrace)
        {
            ReportExpected("`and` or `{`", "conditions are joined by `and`: `when selected and size.small { … }`");
            RecoverVariant();
            return null;
        }

        BlockNode body = ParseBlock(BlockContext.Variant);
        if (context != BlockContext.Style)
        {
            _diagnostics.Report(MossDiagnostics.InvalidNesting, keyword.Span,
                $"a `when` cannot appear inside {DescribeContext(context)}",
                "`when` blocks go directly inside a style");
            return null;
        }

        return new WhenNode(terms.ToImmutable(), body, keyword.Span.Union(body.Span));
    }

    /// <summary>
    /// After a malformed variant, option or <c>when</c> header: skips the rest of the line and, when the line opens a
    /// block, that whole block, so that its declarations are not read as the enclosing block's.
    /// </summary>
    private void RecoverVariant()
    {
        int depth = 0;
        while (Kind != MossTokenKind.EndOfFile)
        {
            switch (Kind)
            {
                case MossTokenKind.LBrace:
                    depth++;
                    break;
                case MossTokenKind.RBrace when depth > 0:
                    depth--;
                    if (depth == 0)
                    {
                        Advance();
                        return;
                    }

                    break;
                case MossTokenKind.RBrace:
                    return;
                case MossTokenKind.Newline or MossTokenKind.Semicolon when depth == 0:
                    return;
            }

            Advance();
        }
    }

    private static string DescribeContext(BlockContext context) => context switch
    {
        BlockContext.Tokens => "`tokens`",
        BlockContext.Breakpoints => "`breakpoints`",
        BlockContext.State => "a state block",
        BlockContext.Breakpoint => "a breakpoint block",
        BlockContext.Keyframe => "a keyframe",
        BlockContext.Variant => "a variant or a `when`",
        BlockContext.Choice => "a choice variant",
        _ => "a style",
    };

    private static bool IsValueEnd(MossTokenKind kind) => kind is MossTokenKind.Newline
        or MossTokenKind.Semicolon or MossTokenKind.RBrace or MossTokenKind.EndOfFile;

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
            if (!Accept(MossTokenKind.Comma))
            {
                break;
            }

            // A trailing comma continues the value on the next line.
            while (Kind == MossTokenKind.Newline)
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
                while (Kind == MossTokenKind.Newline)
                {
                    Advance();
                }
            }

            MossTokenKind kind = Kind;
            if (kind is MossTokenKind.Comma or MossTokenKind.RParen || IsValueEnd(kind))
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
        while (left is not null && Kind is MossTokenKind.Plus or MossTokenKind.Minus)
        {
            BinaryOperator op = Advance().Kind == MossTokenKind.Plus ? BinaryOperator.Add : BinaryOperator.Subtract;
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
        while (left is not null && Kind is MossTokenKind.Star or MossTokenKind.Slash)
        {
            BinaryOperator op = Advance().Kind == MossTokenKind.Star ? BinaryOperator.Multiply : BinaryOperator.Divide;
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
        if (Kind == MossTokenKind.Minus)
        {
            MossToken minus = Advance();
            ValueNode? operand = ParseUnary();
            return operand is null ? null : new NegateNode(operand, minus.Span.Union(operand.Span));
        }

        return ParsePrimary();
    }

    private ValueNode? ParsePrimary()
    {
        MossToken token = Current;
        switch (token.Kind)
        {
            case MossTokenKind.Number:
            case MossTokenKind.Dimension:
                Advance();
                return new NumberNode(token.NumberValue, token.Unit, token.Span);
            case MossTokenKind.HexColor:
                Advance();
                return new HexColorNode(token.Text, token.Span);
            case MossTokenKind.String:
                Advance();
                return new StringNode(token.Text, token.Span);
            case MossTokenKind.Identifier:
            {
                Advance();
                if (Kind == MossTokenKind.LParen && !Current.SpaceBefore)
                {
                    Advance();
                    ValueListNode? arguments = Kind == MossTokenKind.RParen
                        ? new ValueListNode(ImmutableArray<ValueSequenceNode>.Empty, Here)
                        : ParseValueList(insideParens: true);
                    if (arguments is null)
                    {
                        return null;
                    }

                    TextSpan close = Here;
                    if (!Accept(MossTokenKind.RParen))
                    {
                        ReportExpected($"`)` to close `{token.Text}(`");
                        return null;
                    }

                    return new FunctionNode(token.Text, token.Span, arguments, token.Span.Union(close));
                }

                return new IdentifierNode(token.Text, token.Span);
            }

            case MossTokenKind.LParen:
            {
                Advance();
                ValueNode? inner = ParseAdditive();
                if (inner is null)
                {
                    return null;
                }

                TextSpan close = Here;
                if (!Accept(MossTokenKind.RParen))
                {
                    ReportExpected("`)`");
                    return null;
                }

                return new ParenthesizedNode(inner, token.Span.Union(close));
            }

            case MossTokenKind.Bad:
                // Already reported by the lexer.
                Advance();
                return null;
            default:
                ReportExpected("a value");
                return null;
        }
    }
}
