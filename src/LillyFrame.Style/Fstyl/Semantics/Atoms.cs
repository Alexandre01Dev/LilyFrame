using System.Collections.Immutable;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Style.Values;

namespace LillyFrame.Style.Fstyl.Semantics;

/// <summary>
/// A fully expanded value component: tokens substituted, arithmetic evaluated, colour functions applied.
/// Property value parsers consume atoms; their spans point at the source that produced them (the use site of a token).
/// </summary>
public abstract record Atom(TextSpan Span)
{
    /// <summary>Canonical text, used for token custom properties and messages.</summary>
    public abstract string Text { get; }
}

public sealed record NumberAtom(double Value, string Unit, TextSpan Span) : Atom(Span)
{
    public override string Text => CssNumber.Format(Value) + Unit;

    public bool IsUnitless => Unit.Length == 0;
}

public sealed record ColorAtom(Color Color, TextSpan Span) : Atom(Span)
{
    public override string Text => Color.ToCss();
}

public sealed record StringAtom(string Value, TextSpan Span) : Atom(Span)
{
    public override string Text => "\"" + Value.Replace("\"", "\\\"", StringComparison.Ordinal) + "\"";
}

public sealed record KeywordAtom(string Keyword, TextSpan Span) : Atom(Span)
{
    public override string Text => Keyword;
}

/// <summary>A non-colour function kept for the property parser (linear-gradient, cubic-bezier, rotate…).</summary>
public sealed record FunctionAtom(string Name, ImmutableArray<ImmutableArray<Atom>> Arguments, TextSpan Span)
    : Atom(Span)
{
    public override string Text =>
        $"{Name}({string.Join(", ", Arguments.Select(argument => string.Join(" ", argument.Select(a => a.Text))))})";
}

/// <summary>An expanded value: comma-separated items of space-separated atoms.</summary>
public sealed record AtomList(ImmutableArray<ImmutableArray<Atom>> Items, TextSpan Span)
{
    public string Text => string.Join(", ", Items.Select(item => string.Join(" ", item.Select(atom => atom.Text))));

    public bool IsSingle => Items.Length == 1 && Items[0].Length == 1;
}
