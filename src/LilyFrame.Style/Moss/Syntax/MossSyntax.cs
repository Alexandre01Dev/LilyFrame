using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;

namespace LilyFrame.Style.Moss.Syntax;

/// <summary>Comments and blank lines that precede a node; kept so that the formatter loses nothing.</summary>
public sealed record MossTrivia(bool BlankLineBefore, ImmutableArray<string> Comments)
{
    public static MossTrivia None { get; } = new MossTrivia(false, ImmutableArray<string>.Empty);

    public bool HasComments => !Comments.IsDefaultOrEmpty;
}

/// <summary>Base of every syntax node.</summary>
public abstract record MossNode(TextSpan Span);

// ---------------------------------------------------------------- values

/// <summary>A value expression.</summary>
public abstract record ValueNode(TextSpan Span) : MossNode(Span);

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
public sealed record ValueSequenceNode(ImmutableArray<ValueNode> Components, TextSpan Span) : MossNode(Span);

/// <summary>Comma-separated sequences (<c>background 160ms, shadow 160ms</c>).</summary>
public sealed record ValueListNode(ImmutableArray<ValueSequenceNode> Items, TextSpan Span) : MossNode(Span);

// ---------------------------------------------------------------- members

/// <summary>A member of a block: a declaration, a state block, a breakpoint or platform block, a variant or a
/// <c>when</c>.</summary>
public abstract record MemberNode(TextSpan Span) : MossNode(Span)
{
    public MossTrivia Leading { get; init; } = MossTrivia.None;

    /// <summary>A comment on the same line after the member.</summary>
    public string? TrailingComment { get; init; }
}

/// <summary><c>name: value</c>.</summary>
public sealed record DeclarationNode(string Name, TextSpan NameSpan, ValueListNode? Value, TextSpan Span)
    : MemberNode(Span);

/// <summary>A <c>{ … }</c> body; <see cref="DanglingComments"/> are comments before the closing brace.</summary>
public sealed record BlockNode(ImmutableArray<MemberNode> Members, TextSpan Span) : MossNode(Span)
{
    public MossTrivia DanglingComments { get; init; } = MossTrivia.None;

    public IEnumerable<DeclarationNode> Declarations => Members.OfType<DeclarationNode>();
}

/// <summary><c>:hover { … }</c>.</summary>
public sealed record StateBlockNode(string State, TextSpan StateSpan, BlockNode Body, TextSpan Span)
    : MemberNode(Span);

/// <summary><c>@compact { … }</c>.</summary>
public sealed record BreakpointBlockNode(string Breakpoint, TextSpan NameSpan, BlockNode Body, TextSpan Span)
    : MemberNode(Span);

/// <summary>One option in the header of a choice variant (<c>small | default medium | large</c>).</summary>
public sealed record VariantOptionSyntax(string Name, TextSpan Span, bool IsDefault);

/// <summary>
/// <c>variant name { … }</c> (a yes/no variant: <see cref="IsChoice"/> false, the body holds the declarations that
/// apply when it is on) or <c>variant name: a | b | c { a { … } … }</c> (a choice: the body holds
/// <see cref="VariantOptionBlockNode"/> members only).
/// </summary>
public sealed record VariantNode(string Name, TextSpan NameSpan, bool IsChoice,
    ImmutableArray<VariantOptionSyntax> Options, BlockNode Body, TextSpan Span) : MemberNode(Span);

/// <summary>The block of one option inside a choice variant (<c>small { … }</c>).</summary>
public sealed record VariantOptionBlockNode(string Option, TextSpan NameSpan, BlockNode Body, TextSpan Span)
    : MemberNode(Span);

/// <summary>One term of a <c>when</c>: a yes/no variant (<see cref="Option"/> null) or <c>variant.option</c>;
/// <see cref="Negated"/> for <c>not variant</c>.</summary>
public sealed record WhenTermSyntax(string Variant, string? Option, TextSpan Span)
{
    public bool Negated { get; init; }
}

/// <summary>
/// An ancestor term of a <c>when</c>: <c>in style</c>, <c>in style(focused and not size.small)</c>,
/// <c>in style:hover</c>, <c>in style[open]</c>. It holds when an ancestor element has that style in that condition.
/// </summary>
public sealed record WhenAncestorSyntax(string Style, TextSpan StyleSpan, ImmutableArray<WhenTermSyntax> Terms,
    string? State, string? AttributeName, string? AttributeValue, TextSpan Span);

/// <summary><c>when a and not b.c and in pane(focused) { … }</c>: declarations for one precise combination of the
/// element's variants and of its ancestors' conditions.</summary>
public sealed record WhenNode(ImmutableArray<WhenTermSyntax> Terms, BlockNode Body, TextSpan Span)
    : MemberNode(Span)
{
    public ImmutableArray<WhenAncestorSyntax> Ancestors { get; init; } = ImmutableArray<WhenAncestorSyntax>.Empty;
}

/// <summary><c>[name] { … }</c> or <c>[name=value] { … }</c>: declarations while the element has the attribute.
/// </summary>
public sealed record AttributeBlockNode(string Name, string? Value, TextSpan NameSpan, BlockNode Body, TextSpan Span)
    : MemberNode(Span);

/// <summary><c>::after { … }</c>: declarations of a pseudo-element of the element.</summary>
public sealed record ElementBlockNode(string Element, TextSpan NameSpan, BlockNode Body, TextSpan Span)
    : MemberNode(Span);

/// <summary>One rule of a <c>page</c> section: element selectors (<c>*</c>, a tag name, <c>::scrollbar</c>) and
/// a body.</summary>
public sealed record PageRuleNode(ImmutableArray<string> Selectors, TextSpan SelectorSpan, BlockNode Body,
    TextSpan Span) : MemberNode(Span);

// ---------------------------------------------------------------- items

/// <summary>A top-level item.</summary>
public abstract record ItemNode(TextSpan Span) : MossNode(Span)
{
    public MossTrivia Leading { get; init; } = MossTrivia.None;

    /// <summary>A comment on the same line after the closing brace.</summary>
    public string? TrailingComment { get; init; }
}

/// <summary><c>tokens { name: value … }</c>, or <c>tokens @dark { … }</c>: the values some tokens take under a
/// theme (<see cref="Theme"/>).</summary>
public sealed record TokensNode(BlockNode Body, TextSpan Span) : ItemNode(Span)
{
    public string? Theme { get; init; }

    public TextSpan? ThemeSpan { get; init; }
}

/// <summary><c>page { button { … } * { … } }</c>: rules for elements by their tag, for the whole page.</summary>
public sealed record PageNode(BlockNode Body, TextSpan Span) : ItemNode(Span);

/// <summary>
/// <c>page scoped</c> (or <c>page global</c>, the default): where the page base (<see cref="Page.PageBaseStylesheet"/>)
/// applies. Scoped, it resets only what sits inside an element marked <c>data-lf-root</c>, for a component embedded
/// in a page that is not LilyFrame's own.
/// </summary>
public sealed record PageResetNode(string Mode, TextSpan ModeSpan, TextSpan Span) : ItemNode(Span);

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
    MossTrivia DanglingComments, TextSpan Span) : ItemNode(Span);

/// <summary>A parsed .moss file.</summary>
public sealed record MossFile(ImmutableArray<ItemNode> Items, MossTrivia TrailingComments, SourceText Source)
    : MossNode(new TextSpan(0, Source.Text.Length));
