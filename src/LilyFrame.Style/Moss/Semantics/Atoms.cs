using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Moss.Semantics;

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
    public override string Text => CssString.Serialize(Value);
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

/// <summary>
/// CSS text the browser resolves at run time: <c>var()</c>, <c>env()</c>, a <c>calc()</c> (or <c>min()</c>,
/// <c>max()</c>, <c>clamp()</c>) the build cannot evaluate, or a colour function with such an argument. The text is
/// composed by <see cref="ValueExpander"/> from checked parts, never copied from the source. A value that contains
/// one is not checked against its property's grammar (<see cref="Values.RawCssValue"/>).
/// </summary>
public sealed record RawAtom(string Css, TextSpan Span) : Atom(Span)
{
    public override string Text => Css;
}

/// <summary>An expanded value: comma-separated items of space-separated atoms.</summary>
public sealed record AtomList(ImmutableArray<ImmutableArray<Atom>> Items, TextSpan Span)
{
    public string Text => string.Join(", ", Items.Select(item => string.Join(" ", item.Select(atom => atom.Text))));

    public bool IsSingle => Items.Length == 1 && Items[0].Length == 1;

    /// <summary>Whether a run-time atom occurs anywhere in the value, function arguments included.</summary>
    public bool ContainsRaw => Items.Any(item => item.Any(IsOrContainsRaw));

    private static bool IsOrContainsRaw(Atom atom) => atom is RawAtom
        || atom is FunctionAtom function && function.Arguments.Any(argument => argument.Any(IsOrContainsRaw));
}
