using System.Collections.Immutable;
using LillyFrame.Model.Diagnostics;
using LillyFrame.Style.Moss.Syntax;
using LillyFrame.Style.Values;

namespace LillyFrame.Style.Moss.Semantics;

/// <summary>
/// Expands value syntax into atoms: substitutes tokens (lazily, with cycle detection), evaluates same-unit
/// arithmetic, and applies the colour functions. Name lookup rule: an identifier that names a declared token is a
/// token reference (so a token may be called <c>ease</c>); otherwise a declared keyframes name is a keyword, even
/// when dotted. Remaining dotted identifiers are unknown tokens (LF1103); other plain identifiers are keywords,
/// checked later by the property's value grammar.
/// </summary>
internal sealed class ValueExpander
{
    /// <summary>Functions kept as <see cref="FunctionAtom"/> for property parsers.</summary>
    public static readonly ImmutableArray<string> VALUE_FUNCTIONS = ImmutableArray.Create(
        "linear-gradient", "cubic-bezier", "steps", "repeat", "minmax",
        "translate", "translateX", "translateY", "rotate", "scale", "scaleX", "scaleY", "skew", "skewX", "skewY",
        "blur", "brightness", "contrast", "saturate", "grayscale", "invert", "sepia", "hue-rotate");

    public static readonly ImmutableArray<string> COLOR_FUNCTIONS = ImmutableArray.Create("rgb", "rgba", "hsl", "hsla");

    private readonly DiagnosticBag _diagnostics;
    private readonly Dictionary<string, TokenEntry> _tokens;
    private readonly IReadOnlySet<string> _keyframeNames;

    public ValueExpander(DiagnosticBag diagnostics, Dictionary<string, TokenEntry> tokens,
        IReadOnlySet<string> keyframeNames)
    {
        _diagnostics = diagnostics;
        _tokens = tokens;
        _keyframeNames = keyframeNames;
    }

    internal sealed class TokenEntry
    {
        public TokenEntry(DeclarationNode declaration)
        {
            Declaration = declaration;
        }

        public DeclarationNode Declaration { get; }

        public AtomList? Value { get; set; }

        public bool Resolving { get; set; }

        public bool Failed { get; set; }
    }

    /// <summary>Expands a token's value (memoised); null when it is invalid (already reported).</summary>
    public AtomList? ResolveToken(string name)
    {
        TokenEntry entry = _tokens[name];
        if (entry.Value is not null || entry.Failed)
        {
            return entry.Value;
        }

        if (entry.Resolving)
        {
            return null;
        }

        if (entry.Declaration.Value is null)
        {
            entry.Failed = true;
            return null;
        }

        entry.Resolving = true;
        AtomList? value = Expand(entry.Declaration.Value);
        entry.Resolving = false;
        entry.Value = value;
        entry.Failed = value is null;
        return value;
    }

    public AtomList? Expand(ValueListNode list)
    {
        ImmutableArray<ImmutableArray<Atom>>.Builder items = ImmutableArray.CreateBuilder<ImmutableArray<Atom>>();
        bool ok = true;
        foreach (ValueSequenceNode sequence in list.Items)
        {
            // A sequence made of one token reference whose value is a comma list stands for the whole list.
            if (list.Items.Length == 1 && sequence.Components.Length == 1
                && sequence.Components[0] is IdentifierNode single && _tokens.ContainsKey(single.Name))
            {
                AtomList? whole = ExpandReference(single);
                if (whole is null)
                {
                    return null;
                }

                return Relocate(whole, single.Span);
            }

            ImmutableArray<Atom>.Builder atoms = ImmutableArray.CreateBuilder<Atom>();
            foreach (ValueNode component in sequence.Components)
            {
                if (component is IdentifierNode identifier && _tokens.ContainsKey(identifier.Name))
                {
                    AtomList? value = ExpandReference(identifier);
                    if (value is null)
                    {
                        ok = false;
                        continue;
                    }

                    if (value.Items.Length != 1)
                    {
                        _diagnostics.Report(MossDiagnostics.InvalidValue, identifier.Span,
                            $"token `{identifier.Name}` is a comma-separated list and cannot be part of a larger value",
                            "use the token as the whole value, or split it into several tokens");
                        ok = false;
                        continue;
                    }

                    atoms.AddRange(value.Items[0].Select(atom => Relocate(atom, identifier.Span)));
                    continue;
                }

                Atom? expanded = ExpandSingle(component);
                if (expanded is null)
                {
                    ok = false;
                    continue;
                }

                atoms.Add(expanded);
            }

            items.Add(atoms.ToImmutable());
        }

        return ok ? new AtomList(items.ToImmutable(), list.Span) : null;
    }

    private AtomList? ExpandReference(IdentifierNode identifier)
    {
        TokenEntry entry = _tokens[identifier.Name];
        if (entry.Resolving)
        {
            _diagnostics.Report(MossDiagnostics.TokenCycle, identifier.Span,
                $"token `{identifier.Name}` refers to itself",
                "replace the reference with a value");
            entry.Failed = true;
            return null;
        }

        return ResolveToken(identifier.Name);
    }

    private static AtomList Relocate(AtomList list, TextSpan span) => new AtomList(
        list.Items.Select(item => item.Select(atom => Relocate(atom, span)).ToImmutableArray()).ToImmutableArray(),
        span);

    private static Atom Relocate(Atom atom, TextSpan span) => atom with { Span = span };

    /// <summary>Expands one component to exactly one atom.</summary>
    private Atom? ExpandSingle(ValueNode node)
    {
        switch (node)
        {
            case NumberNode number:
                return new NumberAtom(number.Value, number.Unit, number.Span);
            case HexColorNode hex:
                return Color.TryParseHex(hex.Text, out Color color) ? new ColorAtom(color, hex.Span) : null;
            case StringNode text:
                return new StringAtom(text.Value, text.Span);
            case IdentifierNode identifier when _tokens.ContainsKey(identifier.Name):
            {
                AtomList? value = ExpandReference(identifier);
                if (value is null)
                {
                    return null;
                }

                if (!value.IsSingle)
                {
                    _diagnostics.Report(MossDiagnostics.InvalidArithmetic, identifier.Span,
                        $"token `{identifier.Name}` is `{value.Text}`, not a single value",
                        "arithmetic and function arguments take single values");
                    return null;
                }

                return Relocate(value.Items[0][0], identifier.Span);
            }

            // Declared tokens retain their historical priority. A declared keyframes name can otherwise be a
            // dotted keyword, including inside an animation shorthand stored in a token.
            case IdentifierNode identifier when _keyframeNames.Contains(identifier.Name):
                return new KeywordAtom(identifier.Name, identifier.Span);
            case IdentifierNode identifier when identifier.Name.Contains('.', StringComparison.Ordinal):
            {
                string? suggestion = Suggestions.Best(identifier.Name, _tokens.Keys);
                _diagnostics.Report(MossDiagnostics.UnknownToken, identifier.Span,
                    $"unknown token `{identifier.Name}`",
                    suggestion is null
                        ? "declare it in `tokens { }`"
                        : $"did you mean `{suggestion}`?",
                    suggestion is null
                        ? Array.Empty<LfFix>()
                        : new[] { _diagnostics.Replace(identifier.Span, suggestion, $"use `{suggestion}`", false) });
                return null;
            }

            case IdentifierNode identifier:
                return new KeywordAtom(identifier.Name, identifier.Span);
            case ParenthesizedNode parenthesized:
                return ExpandSingle(parenthesized.Inner) is { } inner ? inner with { Span = node.Span } : null;
            case NegateNode negate:
            {
                Atom? operand = ExpandSingle(negate.Operand);
                if (operand is null)
                {
                    return null;
                }

                if (operand is not NumberAtom n)
                {
                    _diagnostics.Report(MossDiagnostics.InvalidArithmetic, negate.Span,
                        $"cannot negate `{operand.Text}`", "only numbers can be negated");
                    return null;
                }

                return new NumberAtom(-n.Value, n.Unit, negate.Span);
            }

            case BinaryNode binary:
                return EvaluateBinary(binary);
            case FunctionNode function:
                return ExpandFunction(function);
            default:
                throw new InvalidOperationException($"Unexpected value node {node.GetType().Name}.");
        }
    }

    private Atom? EvaluateBinary(BinaryNode binary)
    {
        Atom? leftAtom = ExpandSingle(binary.Left);
        Atom? rightAtom = ExpandSingle(binary.Right);
        if (leftAtom is null || rightAtom is null)
        {
            return null;
        }

        string symbol = binary.Operator switch
        {
            BinaryOperator.Add => "+",
            BinaryOperator.Subtract => "-",
            BinaryOperator.Multiply => "*",
            _ => "/",
        };
        if (leftAtom is not NumberAtom left || rightAtom is not NumberAtom right)
        {
            Atom bad = leftAtom is NumberAtom ? rightAtom : leftAtom;
            _diagnostics.Report(MossDiagnostics.InvalidArithmetic, bad.Span,
                $"`{bad.Text}` is not a number and cannot be used with `{symbol}`",
                "arithmetic applies to numbers and lengths only");
            return null;
        }

        switch (binary.Operator)
        {
            case BinaryOperator.Add:
            case BinaryOperator.Subtract:
                if (left.Unit != right.Unit)
                {
                    ReportUnitMismatch(binary, left, right, symbol,
                        "both sides of + and - must have the same unit");
                    return null;
                }

                return new NumberAtom(binary.Operator == BinaryOperator.Add ? left.Value + right.Value
                    : left.Value - right.Value, left.Unit, binary.Span);
            case BinaryOperator.Multiply:
                if (!left.IsUnitless && !right.IsUnitless)
                {
                    ReportUnitMismatch(binary, left, right, symbol,
                        $"multiply by a plain number, for example `{left.Text} * 2`");
                    return null;
                }

                return new NumberAtom(left.Value * right.Value, left.IsUnitless ? right.Unit : left.Unit,
                    binary.Span);
            default:
                if (right.Value == 0)
                {
                    _diagnostics.Report(MossDiagnostics.InvalidArithmetic, binary.Right.Span, "division by zero",
                        "divide by a non-zero number");
                    return null;
                }

                if (right.IsUnitless)
                {
                    return new NumberAtom(left.Value / right.Value, left.Unit, binary.Span);
                }

                if (left.Unit == right.Unit)
                {
                    return new NumberAtom(left.Value / right.Value, "", binary.Span);
                }

                ReportUnitMismatch(binary, left, right, symbol,
                    $"divide by a plain number, for example `{left.Text} / 2`");
                return null;
        }
    }

    private void ReportUnitMismatch(BinaryNode binary, NumberAtom left, NumberAtom right, string symbol, string help)
    {
        string leftUnit = left.IsUnitless ? "a plain number" : $"`{left.Unit}`";
        string rightUnit = right.IsUnitless ? "a plain number" : $"`{right.Unit}`";
        _diagnostics.Report(MossDiagnostics.UnitMismatch, binary.Span,
            $"cannot compute `{left.Text} {symbol} {right.Text}`: {leftUnit} and {rightUnit} differ", help);
    }

    private Atom? ExpandFunction(FunctionNode function)
    {
        bool isColor = COLOR_FUNCTIONS.Contains(function.Name);
        if (!isColor && !VALUE_FUNCTIONS.Contains(function.Name))
        {
            string? suggestion = Suggestions.Best(function.Name, COLOR_FUNCTIONS.Concat(VALUE_FUNCTIONS));
            _diagnostics.Report(MossDiagnostics.UnknownFunction, function.NameSpan,
                $"unknown function `{function.Name}()`",
                suggestion is null
                    ? "values contain no logic; compute the value in Froglet and pass it in"
                    : $"did you mean `{suggestion}()`?",
                suggestion is null
                    ? Array.Empty<LfFix>()
                    : new[] { _diagnostics.Replace(function.NameSpan, suggestion, $"use `{suggestion}()`", false) });
            return null;
        }

        AtomList? arguments = function.Arguments.Items.IsEmpty
            ? new AtomList(ImmutableArray<ImmutableArray<Atom>>.Empty, function.Span)
            : Expand(function.Arguments);
        if (arguments is null)
        {
            return null;
        }

        return isColor
            ? EvaluateColor(function, arguments)
            : new FunctionAtom(function.Name, arguments.Items, function.Span);
    }

    private Atom? EvaluateColor(FunctionNode function, AtomList arguments)
    {
        bool hsl = function.Name.StartsWith("hsl", StringComparison.Ordinal);
        string usage = hsl ? "hsl(hue, saturation%, lightness%[, alpha])" : "rgb(red, green, blue[, alpha])";
        if (arguments.Items.Length is not (3 or 4) || arguments.Items.Any(item => item.Length != 1
                || item[0] is not NumberAtom))
        {
            _diagnostics.Report(MossDiagnostics.InvalidValue, function.Span,
                $"`{function.Name}()` takes 3 or 4 comma-separated numbers", $"write {usage}");
            return null;
        }

        NumberAtom[] n = arguments.Items.Select(item => (NumberAtom)item[0]).ToArray();
        double alpha = 1;
        if (n.Length == 4)
        {
            if (!TryUnit(n[3], 1, "alpha", out alpha))
            {
                return null;
            }
        }

        if (hsl)
        {
            double hue = n[0].Unit switch
            {
                "" or "deg" => n[0].Value,
                "turn" => n[0].Value * 360,
                "rad" => n[0].Value * 180 / Math.PI,
                _ => double.NaN,
            };
            if (double.IsNaN(hue) || n[1].Unit != "%" || n[2].Unit != "%")
            {
                _diagnostics.Report(MossDiagnostics.InvalidValue, function.Span,
                    "`hsl()` takes a hue in degrees and a saturation and lightness in percent", $"write {usage}");
                return null;
            }

            return new ColorAtom(Color.FromHsl(hue, n[1].Value / 100, n[2].Value / 100, alpha), function.Span);
        }

        byte[] channels = new byte[3];
        for (int i = 0; i < 3; i++)
        {
            double value = n[i].Unit == "%" ? n[i].Value * 2.55 : n[i].Value;
            if ((n[i].Unit is not ("" or "%")) || value < 0 || value > 255)
            {
                _diagnostics.Report(MossDiagnostics.InvalidValue, n[i].Span,
                    $"colour channel `{n[i].Text}` is out of range", "channels are 0 to 255, or 0% to 100%");
                return null;
            }

            channels[i] = (byte)Math.Round(value, MidpointRounding.AwayFromZero);
        }

        return new ColorAtom(new Color(channels[0], channels[1], channels[2], Math.Round(alpha, 4)), function.Span);
    }

    private bool TryUnit(NumberAtom atom, double max, string what, out double value)
    {
        value = atom.Unit == "%" ? atom.Value / 100 : atom.Value;
        if ((atom.Unit is not ("" or "%")) || value < 0 || value > max)
        {
            _diagnostics.Report(MossDiagnostics.InvalidValue, atom.Span, $"{what} `{atom.Text}` is out of range",
                $"{what} is a number from 0 to {max}, or a percentage");
            return false;
        }

        return true;
    }
}
