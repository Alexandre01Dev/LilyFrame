using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Moss.Syntax;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Moss.Semantics;

/// <summary>
/// Expands value syntax into atoms: substitutes tokens (lazily, with cycle detection), evaluates same-unit
/// arithmetic, and applies the colour functions. Name lookup rule: an identifier that names a declared token is a
/// token reference (so a token may be called <c>ease</c>); otherwise a declared keyframes name is a keyword, even
/// when dotted. Remaining dotted identifiers are unknown tokens (LF1103); other plain identifiers are keywords,
/// checked later by the property's value grammar.
/// <para>
/// Run-time functions (<see cref="RUN_TIME_FUNCTIONS"/>) are not evaluated: their arguments are serialized to CSS
/// text, tokens substituted, and they become a <see cref="RawAtom"/>. <c>var(name)</c> names a custom property a
/// script or another sheet sets, written without its two dashes; <c>calc()</c> is folded to a number when every
/// operand is known at build time and has a compatible unit.
/// </para>
/// </summary>
internal sealed class ValueExpander
{
    /// <summary>Functions kept as <see cref="FunctionAtom"/> for property parsers.</summary>
    public static readonly ImmutableArray<string> VALUE_FUNCTIONS = ImmutableArray.Create(
        "linear-gradient", "cubic-bezier", "steps", "repeat", "minmax", "rect",
        "translate", "translateX", "translateY", "rotate", "scale", "scaleX", "scaleY", "skew", "skewX", "skewY",
        "blur", "brightness", "contrast", "saturate", "grayscale", "invert", "sepia", "hue-rotate");

    public static readonly ImmutableArray<string> COLOR_FUNCTIONS = ImmutableArray.Create("rgb", "rgba", "hsl", "hsla");

    /// <summary>
    /// CSS value forms the browser draws and MOSS does not model: their arguments are expanded (tokens substituted,
    /// constants folded) and the whole becomes a <see cref="RawAtom"/>, as a colour function with a run-time channel
    /// does. A native target reads them as run-time values.
    /// </summary>
    public static readonly ImmutableArray<string> BROWSER_FUNCTIONS = ImmutableArray.Create(
        "radial-gradient", "conic-gradient", "color-mix");

    /// <summary>Functions the browser evaluates; they expand to a <see cref="RawAtom"/> (a foldable <c>calc()</c>
    /// to a <see cref="NumberAtom"/>).</summary>
    public static readonly ImmutableArray<string> RUN_TIME_FUNCTIONS = ImmutableArray.Create(
        "var", "env", "calc", "min", "max", "clamp");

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
            for (int position = 0; position < sequence.Components.Length; position++)
            {
                ValueNode component = sequence.Components[position];
                if (component is IdentifierNode identifier && _tokens.ContainsKey(identifier.Name))
                {
                    AtomList? value = ExpandReference(identifier);
                    if (value is null)
                    {
                        ok = false;
                        continue;
                    }

                    if (value.Items.Length != 1 && position == sequence.Components.Length - 1)
                    {
                        // A list token that ends an item stands for its items there: the first continues the
                        // item, the others follow (`font: 11px mono`, `font-family: Inter, mono`).
                        atoms.AddRange(value.Items[0].Select(atom => Relocate(atom, identifier.Span)));
                        for (int item = 1; item < value.Items.Length; item++)
                        {
                            items.Add(atoms.ToImmutable());
                            atoms = ImmutableArray.CreateBuilder<Atom>();
                            atoms.AddRange(value.Items[item].Select(atom => Relocate(atom, identifier.Span)));
                        }

                        continue;
                    }

                    if (value.Items.Length != 1)
                    {
                        _diagnostics.Report(MossDiagnostics.InvalidValue, identifier.Span,
                            $"token `{identifier.Name}` is a comma-separated list and cannot be part of a larger value",
                            "use the token as the whole value or at the end of an item (`font: 11px mono`), or "
                            + "split it into several tokens");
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
                bad is RawAtom
                    ? "a run-time value cannot be computed at build time; wrap the expression in `calc( )`"
                    : "arithmetic applies to numbers and lengths only");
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
        if (RUN_TIME_FUNCTIONS.Contains(function.Name))
        {
            return ExpandRunTime(function);
        }

        if (BROWSER_FUNCTIONS.Contains(function.Name))
        {
            AtomList? passed = function.Arguments.Items.IsEmpty ? null : Expand(function.Arguments);
            if (passed is null)
            {
                return function.Arguments.Items.IsEmpty
                    ? WrongRunTime(function, $"`{function.Name}()` takes arguments",
                        function.Name == "color-mix"
                            ? "write `color-mix(in oklab, primary 40%, bg)`"
                            : $"write `{function.Name}(circle at 50% 0%, primary, bg)`")
                    : null;
            }

            return new RawAtom($"{function.Name}({passed.Text})", function.Span);
        }

        bool isColor = COLOR_FUNCTIONS.Contains(function.Name);
        if (!isColor && !VALUE_FUNCTIONS.Contains(function.Name))
        {
            string? suggestion = Suggestions.Best(function.Name,
                COLOR_FUNCTIONS.Concat(VALUE_FUNCTIONS).Concat(RUN_TIME_FUNCTIONS).Concat(BROWSER_FUNCTIONS));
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

        if (isColor && arguments.ContainsRaw)
        {
            // rgba(var(r), 0, 0, 0.5): a channel only the browser knows, so the browser computes the colour.
            return new RawAtom($"{function.Name}({arguments.Text})", function.Span);
        }

        return isColor
            ? EvaluateColor(function, arguments)
            : new FunctionAtom(function.Name, arguments.Items, function.Span);
    }

    // ------------------------------------------------------------ run-time functions

    private Atom? ExpandRunTime(FunctionNode function)
    {
        ImmutableArray<ValueSequenceNode> items = function.Arguments.Items;
        switch (function.Name)
        {
            case "var":
            {
                if (items.IsEmpty || items[0].Components.Length != 1
                    || items[0].Components[0] is not IdentifierNode name
                    || name.Name.Contains('.', StringComparison.Ordinal))
                {
                    return WrongRunTime(function, "`var()` takes the name of a custom property, then an optional " +
                        "fallback", "write the name without its two dashes: `var(tint)` is the CSS `var(--tint)`, " +
                        "`var(tint, #ffffff)` adds a fallback; a MOSS token is used by its name alone");
                }

                string? fallback = Fallback(function, items);
                return fallback is null ? null : new RawAtom($"var(--{name.Name}{fallback})", function.Span);
            }

            case "env":
            {
                if (items.IsEmpty || items[0].Components[0] is not IdentifierNode name
                    || name.Name.Contains('.', StringComparison.Ordinal)
                    || items[0].Components.Skip(1).Any(component => component is not NumberNode
                    {
                        Unit: "", Value: >= 0
                    } index || index.Value != Math.Floor(index.Value)))
                {
                    return WrongRunTime(function, "`env()` takes the name of an environment variable, then an " +
                        "optional fallback", "write `env(safe-area-inset-top)` or `env(titlebar-area-x, 0px)`");
                }

                string indices = string.Concat(items[0].Components.Skip(1)
                    .Select(component => " " + CssNumber.Format(((NumberNode)component).Value)));
                string? fallback = Fallback(function, items);
                return fallback is null ? null : new RawAtom($"env({name.Name}{indices}{fallback})", function.Span);
            }

            case "calc":
            {
                if (items.Length != 1 || items[0].Components.Length != 1)
                {
                    return WrongRunTime(function, "`calc()` takes one expression",
                        "write one expression with `+`, `-`, `*` and `/`, for example `calc(100% - 2 * 8px)`");
                }

                MathTerm? term = Operand(items[0].Components[0]);
                if (term is null)
                {
                    return null;
                }

                return term.Number is { } number
                    ? number with { Span = function.Span }
                    : new RawAtom($"calc({term.Css})", function.Span);
            }

            default:
            {
                bool clamp = function.Name == "clamp";
                if (items.IsEmpty || clamp && items.Length != 3
                    || items.Any(item => item.Components.Length != 1))
                {
                    return WrongRunTime(function, clamp
                            ? "`clamp()` takes a minimum, a preferred value and a maximum"
                            : $"`{function.Name}()` takes comma-separated expressions",
                        clamp ? "write `clamp(200px, 50%, 600px)`" : $"write `{function.Name}(100%, 320px)`");
                }

                List<string> arguments = new List<string>(items.Length);
                foreach (ValueSequenceNode item in items)
                {
                    MathTerm? term = Operand(item.Components[0]);
                    if (term is null)
                    {
                        return null;
                    }

                    arguments.Add(term.Css);
                }

                return new RawAtom($"{function.Name}({string.Join(", ", arguments)})", function.Span);
            }
        }
    }

    private RawAtom? WrongRunTime(FunctionNode function, string message, string help)
    {
        _diagnostics.Report(MossDiagnostics.InvalidValue, function.Span, message, help);
        return null;
    }

    /// <summary>The fallback of var()/env() as CSS text with its leading comma: every argument after the first,
    /// expanded as an ordinary value (it may hold commas). Empty without a fallback; null when it is invalid.
    /// </summary>
    private string? Fallback(FunctionNode function, ImmutableArray<ValueSequenceNode> items)
    {
        if (items.Length == 1)
        {
            return "";
        }

        AtomList? fallback = Expand(new ValueListNode(items.RemoveAt(0), function.Span));
        return fallback is null ? null : ", " + fallback.Text;
    }

    /// <summary>One operand of a math function: a number known at build time, or CSS text.</summary>
    private sealed record MathTerm(NumberAtom? Number, string Css)
    {
        public static MathTerm Of(NumberAtom number) => new MathTerm(number, number.Text);

        public static MathTerm Of(string css) => new MathTerm(null, css);
    }

    /// <summary>
    /// Serializes an expression inside a math function. Sub-expressions whose operands are all known and compatible
    /// are folded, as MOSS arithmetic does; the rest is written for the browser, with the spaces CSS requires around
    /// <c>+</c> and <c>-</c>. The parser's tree already carries precedence, and its parentheses are kept.
    /// </summary>
    private MathTerm? Operand(ValueNode node)
    {
        switch (node)
        {
            case ParenthesizedNode parenthesized:
                return Operand(parenthesized.Inner) switch
                {
                    null => null,
                    { Number: not null } folded => folded,
                    { } text => MathTerm.Of($"({text.Css})"),
                };
            case NegateNode negate:
                return Operand(negate.Operand) switch
                {
                    null => null,
                    { Number: { } number } => MathTerm.Of(new NumberAtom(-number.Value, number.Unit, negate.Span)),
                    { } text => MathTerm.Of($"(-1 * {text.Css})"),
                };
            case BinaryNode binary:
                return MathBinary(binary);
            default:
            {
                Atom? atom = ExpandSingle(node);
                switch (atom)
                {
                    case null:
                        return null;
                    case NumberAtom number:
                        return MathTerm.Of(number);
                    case RawAtom raw:
                        return MathTerm.Of(raw.Css);
                    default:
                        _diagnostics.Report(MossDiagnostics.InvalidArithmetic, atom.Span,
                            $"`{atom.Text}` is not a number and cannot be used in a math function",
                            "calc(), min(), max() and clamp() take numbers, lengths, var() and env()");
                        return null;
                }
            }
        }
    }

    private MathTerm? MathBinary(BinaryNode binary)
    {
        MathTerm? left = Operand(binary.Left);
        MathTerm? right = Operand(binary.Right);
        if (left is null || right is null)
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
        if (right.Number is { Value: 0 } && binary.Operator == BinaryOperator.Divide)
        {
            _diagnostics.Report(MossDiagnostics.InvalidArithmetic, binary.Right.Span, "division by zero",
                "divide by a non-zero number");
            return null;
        }

        if (left.Number is { } a && right.Number is { } b)
        {
            switch (binary.Operator)
            {
                case BinaryOperator.Add or BinaryOperator.Subtract when a.Unit == b.Unit:
                    return MathTerm.Of(new NumberAtom(binary.Operator == BinaryOperator.Add ? a.Value + b.Value
                        : a.Value - b.Value, a.Unit, binary.Span));
                case BinaryOperator.Add or BinaryOperator.Subtract when a.IsUnitless || b.IsUnitless:
                    // CSS has no `1 + 2px` either: the browser would drop the declaration.
                    ReportUnitMismatch(binary, a, b, symbol, "a plain number cannot be added to a length; give " +
                        "both sides a unit (units may differ inside calc())");
                    return null;
                case BinaryOperator.Multiply when a.IsUnitless || b.IsUnitless:
                    return MathTerm.Of(new NumberAtom(a.Value * b.Value, a.IsUnitless ? b.Unit : a.Unit,
                        binary.Span));
                case BinaryOperator.Multiply:
                    ReportUnitMismatch(binary, a, b, symbol,
                        $"multiply by a plain number, for example `{a.Text} * 2`");
                    return null;
                case BinaryOperator.Divide when b.IsUnitless:
                    return MathTerm.Of(new NumberAtom(a.Value / b.Value, a.Unit, binary.Span));
                case BinaryOperator.Divide when a.Unit == b.Unit:
                    return MathTerm.Of(new NumberAtom(a.Value / b.Value, "", binary.Span));
                case BinaryOperator.Divide:
                    ReportUnitMismatch(binary, a, b, symbol,
                        $"divide by a plain number, for example `{a.Text} / 2`");
                    return null;
            }
        }

        // Mixed units (`100% + 6px`) or a run-time operand: the browser computes it.
        return MathTerm.Of($"{left.Css} {symbol} {right.Css}");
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
