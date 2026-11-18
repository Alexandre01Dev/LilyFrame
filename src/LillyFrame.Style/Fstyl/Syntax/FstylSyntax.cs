using System.Collections.Immutable;
using LillyFrame.Model.Diagnostics;

namespace LillyFrame.Style.Fstyl.Syntax;

/// <summary>Comments and blank lines that precede a node; kept so that the formatter loses nothing.</summary>
public sealed record FstylTrivia(bool BlankLineBefore, ImmutableArray<string> Comments)
{
    public static FstylTrivia None { get; } = new FstylTrivia(false, ImmutableArray<string>.Empty);

    public bool HasComments => !Comments.IsDefaultOrEmpty;
}

/// <summary>Base of every syntax node.</summary>
public abstract record FstylNode(TextSpan Span);

// ---------------------------------------------------------------- values

/// <summary>A value expression.</summary>
public abstract record ValueNode(TextSpan Span) : FstylNode(Span);

/// <summary>A number, with an optional unit (<c>16px</c>, <c>1.6</c>, <c>50%</c>).</summary>
public sealed record NumberNode(double Value, string Unit, TextSpan Span) : ValueNode(Span);

public sealed record HexColorNode(string Text, TextSpan Span) : ValueNode(Span);

/// <summary>A double-quoted string; <see cref="Text"/> includes the quotes as written.</summary>
public sealed record StringNode(string Text, TextSpan Span) : ValueNode(Span)
{
    /// <summary>The string without quotes and with escapes resolved.</summary>
    public string Value
    {
        get
        {
            string inner = Text.Length >= 2 && Text.EndsWith('"') ? Text[1..^1] : Text.TrimStart('"');
            return inner.Replace("\\\"", "\"", StringComparison.Ordinal)
                .Replace("\\\\", "\\", StringComparison.Ordinal);
        }
    }
}

/// <summary>A keyword or a token reference (dotted names are always token references).</summary>
public sealed record IdentifierNode(string Name, TextSpan Span) : ValueNode(Span);

public sealed record FunctionNode(string Name, TextSpan NameSpan, ValueListNode Arguments, TextSpan Span)
    : ValueNode(Span);

public sealed record ParenthesizedNode(ValueNode Inner, TextSpan Span) : ValueNode(Span);

public sealed record NegateNode(ValueNode Operand, TextSpan Span) : ValueNode(Span);

public enum BinaryOperator
{
    Add,
    Subtract,
    Multiply,
    Divide,
}

public sealed record BinaryNode(ValueNode Left, BinaryOperator Operator, ValueNode Right, TextSpan Span)
    : ValueNode(Span);

/// <summary>Space-separated components (<c>1px solid color.hairline</c>).</summary>
public sealed record ValueSequenceNode(ImmutableArray<ValueNode> Components, TextSpan Span) : FstylNode(Span);

/// <summary>Comma-separated sequences (<c>background 160ms, shadow 160ms</c>).</summary>
public sealed record ValueListNode(ImmutableArray<ValueSequenceNode> Items, TextSpan Span) : FstylNode(Span);

// ---------------------------------------------------------------- members

/// <summary>A member of a block: a declaration, a state block or a breakpoint block.</summary>
public abstract record MemberNode(TextSpan Span) : FstylNode(Span)
{
    public FstylTrivia Leading { get; init; } = FstylTrivia.None;

    /// <summary>A comment on the same line after the member.</summary>
    public string? TrailingComment { get; init; }
}

/// <summary><c>name: value</c>.</summary>
public sealed record DeclarationNode(string Name, TextSpan NameSpan, ValueListNode? Value, TextSpan Span)
    : MemberNode(Span);

/// <summary>A <c>{ … }</c> body; <see cref="DanglingComments"/> are comments before the closing brace.</summary>
public sealed record BlockNode(ImmutableArray<MemberNode> Members, TextSpan Span) : FstylNode(Span)
{
    public FstylTrivia DanglingComments { get; init; } = FstylTrivia.None;

    public IEnumerable<DeclarationNode> Declarations => Members.OfType<DeclarationNode>();
}

/// <summary><c>:hover { … }</c>.</summary>
public sealed record StateBlockNode(string State, TextSpan StateSpan, BlockNode Body, TextSpan Span)
    : MemberNode(Span);

/// <summary><c>@compact { … }</c>.</summary>
public sealed record BreakpointBlockNode(string Breakpoint, TextSpan NameSpan, BlockNode Body, TextSpan Span)
    : MemberNode(Span);

// ---------------------------------------------------------------- items

/// <summary>A top-level item.</summary>
public abstract record ItemNode(TextSpan Span) : FstylNode(Span)
{
    public FstylTrivia Leading { get; init; } = FstylTrivia.None;

    /// <summary>A comment on the same line after the closing brace.</summary>
    public string? TrailingComment { get; init; }
}

/// <summary><c>tokens { name: value … }</c>.</summary>
public sealed record TokensNode(BlockNode Body, TextSpan Span) : ItemNode(Span);

/// <summary><c>breakpoints { compact: 0px … }</c>.</summary>
public sealed record BreakpointsNode(BlockNode Body, TextSpan Span) : ItemNode(Span);

/// <summary><c>style name [extends parent] { … }</c>.</summary>
public sealed record StyleNode(string Name, TextSpan NameSpan, string? Extends, TextSpan? ExtendsSpan, BlockNode Body,
    TextSpan Span) : ItemNode(Span);

/// <summary>One frame of a keyframes block: selectors (<c>from</c>, <c>to</c>, <c>50%</c>) and declarations.</summary>
public sealed record KeyframeNode(ImmutableArray<ValueNode> Selectors, BlockNode Body, TextSpan Span)
    : MemberNode(Span);

/// <summary><c>@keyframes name { from { … } 50% { … } to { … } }</c>.</summary>
public sealed record KeyframesNode(string Name, TextSpan NameSpan, ImmutableArray<KeyframeNode> Frames,
    FstylTrivia DanglingComments, TextSpan Span) : ItemNode(Span);

/// <summary>A parsed .fstyl file.</summary>
public sealed record FstylFile(ImmutableArray<ItemNode> Items, FstylTrivia TrailingComments, SourceText Source)
    : FstylNode(new TextSpan(0, Source.Text.Length));
