using System.Collections.Immutable;
using LilyFrame.Model.Diagnostics;
using LilyFrame.Style.Properties;
using LilyFrame.Style.Values;

namespace LilyFrame.Style.Moss.Semantics;

/// <summary>Converts expanded .moss atoms to the registry's closed value types.</summary>
internal static class StyleValueParser
{
    private static readonly HashSet<string> COLOR_KEYWORDS = new(StringComparer.Ordinal)
    {
        "transparent", "currentColor", "black", "white", "red", "green", "blue", "yellow", "orange",
        "purple", "pink", "gray", "grey", "cyan", "magenta", "lime", "navy", "teal", "olive", "maroon",
        "silver", "aqua", "fuchsia", "rebeccapurple",
    };

    public static StyleValue? Parse(PropertyDefinition property, AtomList atoms, DiagnosticBag diagnostics,
        bool inKeyframes = false)
    {
        if (inKeyframes && property.Name is "transition" or "animation")
        {
            diagnostics.Report(MossDiagnostics.NotAnimatable, atoms.Span,
                $"`{property.MossName}` cannot be set in a keyframe",
                "animate a visual property such as `opacity`, `background` or `transform` instead");
            return null;
        }

        StyleValue? value = ParseKind(property, atoms, diagnostics);
        return value is null ? null : CheckLengths(property, value, atoms.Span, diagnostics);
    }

    /// <summary>
    /// Rejects lengths a browser would drop with the whole declaration, so that the emitted CSS always applies and
    /// a native target never has to guess: <c>fr</c> outside grid tracks, negative values where CSS forbids them,
    /// and percentages where CSS has none (stroke widths, outline offsets, shadows, letter-spacing).
    /// </summary>
    private static StyleValue? CheckLengths(PropertyDefinition property, StyleValue value, TextSpan span,
        DiagnosticBag diagnostics)
    {
        string? problem = value switch
        {
            LengthValue length when property.ValueKind == StyleValueKind.LineHeight =>
                Problem(length.Length, negative: false, percent: true),
            LengthValue length => Own(length.Length),
            EdgesValue edges => Own(edges.Top) ?? Own(edges.Right) ?? Own(edges.Bottom) ?? Own(edges.Left),
            CornersValue corners => Own(corners.TopLeft) ?? Own(corners.TopRight) ?? Own(corners.BottomRight)
                ?? Own(corners.BottomLeft),
            GapValue gap => Own(gap.Row) ?? Own(gap.Column),
            StrokeValue { IsNone: false } stroke => Problem(stroke.Width, negative: false, percent: false)
                ?? (stroke.Offset is { } offset ? Problem(offset, negative: true, percent: false) : null),
            ShadowListValue shadows => shadows.Layers.Select(layer =>
                    Problem(layer.X, negative: true, percent: false)
                    ?? Problem(layer.Y, negative: true, percent: false)
                    ?? Problem(layer.Blur, negative: false, percent: false)
                    ?? Problem(layer.Spread, negative: true, percent: false))
                .FirstOrDefault(item => item is not null),
            LinearGradientValue gradient => gradient.Stops.Select(stop => stop.Position is { } position
                    ? Problem(position, negative: true, percent: true)
                    : null)
                .FirstOrDefault(item => item is not null),
            _ => null,
        };
        if (problem is null)
        {
            return value;
        }

        diagnostics.Report(MossDiagnostics.InvalidValue, span,
            $"`{value.ToCss()}` is not a valid `{property.MossName}` value: {problem}",
            "a browser would drop this declaration; " + (problem.StartsWith("fr", StringComparison.Ordinal)
                ? "use px, %, em, rem, vw or vh (fr is for grid tracks only)"
                : "use a value CSS accepts for this property"));
        return null;

        string? Own(Length length) => Problem(length, property.NegativeLengths, property.PercentLengths);
    }

    private static string? Problem(Length length, bool negative, bool percent)
    {
        if (length.Unit == LengthUnit.Fr)
        {
            return "fr is not a length outside grid tracks";
        }

        if (!negative && length.Value < 0)
        {
            return "it cannot be negative";
        }

        return !percent && length.Unit == LengthUnit.Percent ? "it cannot be a percentage" : null;
    }

    private static StyleValue? ParseKind(PropertyDefinition property, AtomList atoms, DiagnosticBag diagnostics)
    {
        return property.ValueKind switch
        {
            StyleValueKind.Keyword => ParseKeyword(property, atoms, diagnostics),
            StyleValueKind.Length => ParseLength(atoms, diagnostics),
            StyleValueKind.LengthOrAuto => ParseLengthOr(atoms, diagnostics, allowAuto: true, allowNone: false),
            StyleValueKind.LengthOrNone => ParseLengthOr(atoms, diagnostics, allowAuto: true, allowNone: true),
            StyleValueKind.Gap => ParseGap(atoms, diagnostics),
            StyleValueKind.Edges => ParseEdges(atoms, diagnostics, allowAuto: false),
            StyleValueKind.EdgesOrAuto => ParseEdges(atoms, diagnostics, allowAuto: true),
            StyleValueKind.Corners => ParseCorners(atoms, diagnostics),
            StyleValueKind.NonNegativeNumber => ParseNumber(atoms, diagnostics, minimum: 0),
            StyleValueKind.UnitInterval => ParseNumber(atoms, diagnostics, minimum: 0, maximum: 1),
            StyleValueKind.Color => ParseColor(atoms, diagnostics),
            StyleValueKind.Background => ParseBackground(atoms, diagnostics),
            StyleValueKind.Border => ParseStroke(atoms, diagnostics, outline: false),
            StyleValueKind.Outline => ParseStroke(atoms, diagnostics, outline: true),
            StyleValueKind.ShadowList => ParseShadows(atoms, diagnostics),
            StyleValueKind.TransitionList => ParseTransitions(atoms, diagnostics),
            StyleValueKind.FontFamily => ParseFontFamilies(atoms, diagnostics),
            StyleValueKind.FontWeight => ParseFontWeight(atoms, diagnostics),
            StyleValueKind.LineHeight => ParseLineHeight(atoms, diagnostics),
            StyleValueKind.Bool => ParseBool(atoms, diagnostics),
            StyleValueKind.Transform => ParseFunctionList(atoms, diagnostics, isFilter: false),
            StyleValueKind.Filter => ParseFunctionList(atoms, diagnostics, isFilter: true),
            StyleValueKind.Animation => ParseAnimation(atoms, diagnostics),
            StyleValueKind.GridTemplate => ParseGridTemplate(atoms, diagnostics),
            _ => throw new InvalidOperationException($"No parser for {property.ValueKind}.")
        };
    }

    private static StyleValue? ParseKeyword(PropertyDefinition property, AtomList value, DiagnosticBag diagnostics)
    {
        if (!Single(value, diagnostics, out Atom? atom))
        {
            return null;
        }

        if (atom is KeywordAtom keyword && property.Keywords.Contains(keyword.Keyword, StringComparer.Ordinal))
        {
            return new KeywordValue(keyword.Keyword);
        }

        return WrongType(diagnostics, atom.Span, property, atom.Text,
            "use one of: " + string.Join(", ", property.Keywords));
    }

    private static StyleValue? ParseLength(AtomList value, DiagnosticBag diagnostics)
    {
        if (!Single(value, diagnostics, out Atom? atom))
        {
            return null;
        }

        return ReadLength(atom, diagnostics) is { } length ? new LengthValue(length) : null;
    }

    private static StyleValue? ParseLengthOr(AtomList value, DiagnosticBag diagnostics, bool allowAuto, bool allowNone)
    {
        if (!Single(value, diagnostics, out Atom? atom))
        {
            return null;
        }

        if (atom is KeywordAtom keyword)
        {
            if (allowAuto && keyword.Keyword == "auto")
            {
                return new LengthValue(Length.Auto);
            }

            if (allowNone && keyword.Keyword == "none")
            {
                return new KeywordValue("none");
            }
        }

        return ReadLength(atom, diagnostics) is { } length ? new LengthValue(length) : null;
    }

    private static StyleValue? ParseGap(AtomList value, DiagnosticBag diagnostics)
    {
        if (!Flat(value, diagnostics, out Atom[] atoms) || atoms.Length is < 1 or > 2)
        {
            return WrongType(diagnostics, value.Span, "gap", "expected one or two lengths",
                "write `gap: 8px` or `gap: 8px 12px`");
        }

        Length? first = ReadLength(atoms[0], diagnostics);
        Length? second = atoms.Length == 1 ? first : ReadLength(atoms[1], diagnostics);
        return first is { } row && second is { } column ? new GapValue(row, column) : null;
    }

    private static StyleValue? ParseEdges(AtomList value, DiagnosticBag diagnostics, bool allowAuto)
    {
        if (!Flat(value, diagnostics, out Atom[] atoms) || atoms.Length is < 1 or > 4)
        {
            return WrongType(diagnostics, value.Span, allowAuto ? "margin" : "padding", "expected one to four lengths",
                "write one to four CSS-order values");
        }

        List<Length> lengths = new List<Length>(atoms.Length);
        foreach (Atom atom in atoms)
        {
            Length? length = ReadLength(atom, diagnostics, allowAuto);
            if (length is null)
            {
                return null;
            }

            lengths.Add(length.Value);
        }

        return EdgesValue.FromCss(lengths);
    }

    private static StyleValue? ParseCorners(AtomList value, DiagnosticBag diagnostics)
    {
        if (!Flat(value, diagnostics, out Atom[] atoms) || atoms.Length is < 1 or > 4)
        {
            return WrongType(diagnostics, value.Span, "radius", "expected one to four lengths",
                "write one to four CSS-order corner radii");
        }

        List<Length> lengths = new List<Length>(atoms.Length);
        foreach (Atom atom in atoms)
        {
            Length? length = ReadLength(atom, diagnostics);
            if (length is null)
            {
                return null;
            }

            lengths.Add(length.Value);
        }

        return CornersValue.FromCss(lengths);
    }

    private static StyleValue? ParseNumber(AtomList value, DiagnosticBag diagnostics, double minimum,
        double maximum = double.PositiveInfinity)
    {
        if (!Single(value, diagnostics, out Atom? atom) || atom is not NumberAtom number || !number.IsUnitless
            || number.Value < minimum || number.Value > maximum)
        {
            return WrongType(diagnostics, value.Span, "number", "expected a unitless number in range",
                maximum == double.PositiveInfinity
                    ? $"write a number greater than or equal to {CssNumber.Format(minimum)}"
                    : $"write a number from {CssNumber.Format(minimum)} to {CssNumber.Format(maximum)}");
        }

        return new NumberValue(number.Value);
    }

    private static StyleValue? ParseColor(AtomList value, DiagnosticBag diagnostics)
    {
        if (!Single(value, diagnostics, out Atom? atom))
        {
            return null;
        }

        if (atom is ColorAtom color)
        {
            return new ColorValue(color.Color);
        }

        if (atom is KeywordAtom keyword && COLOR_KEYWORDS.Contains(keyword.Keyword))
        {
            return new KeywordValue(keyword.Keyword);
        }

        return WrongType(diagnostics, atom.Span, "colour", atom.Text,
            "use a hex colour, rgb()/hsl(), a colour token or a CSS colour name");
    }

    private static StyleValue? ParseBackground(AtomList value, DiagnosticBag diagnostics)
    {
        if (!Single(value, diagnostics, out Atom? atom))
        {
            return null;
        }

        if (atom is ColorAtom color)
        {
            return new ColorValue(color.Color);
        }

        if (atom is KeywordAtom keyword && COLOR_KEYWORDS.Contains(keyword.Keyword))
        {
            return new KeywordValue(keyword.Keyword);
        }

        if (atom is FunctionAtom { Name: "linear-gradient" } gradient)
        {
            return ParseGradient(gradient, diagnostics);
        }

        return WrongType(diagnostics, atom.Span, "background", atom.Text,
            "use a colour or `linear-gradient(angle, colour, colour, …)`");
    }

    private static StyleValue? ParseGradient(FunctionAtom function, DiagnosticBag diagnostics)
    {
        if (function.Arguments.Length < 3 || function.Arguments[0].Length != 1
            || function.Arguments[0][0] is not NumberAtom angleAtom)
        {
            return WrongType(diagnostics, function.Span, "linear-gradient", function.Text,
                "write an angle followed by at least two colour stops");
        }

        double degrees = angleAtom.Unit switch
        {
            "" or "deg" => angleAtom.Value,
            "turn" => angleAtom.Value * 360,
            "rad" => angleAtom.Value * 180 / Math.PI,
            _ => double.NaN,
        };
        if (double.IsNaN(degrees))
        {
            return WrongType(diagnostics, angleAtom.Span, "gradient angle", angleAtom.Text,
                "use deg, rad or turn");
        }

        ImmutableArray<GradientStop>.Builder stops = ImmutableArray.CreateBuilder<GradientStop>();
        foreach (ImmutableArray<Atom> argument in function.Arguments.Skip(1))
        {
            if (argument.Length is < 1 or > 2 || !TryReadColor(argument[0], out Color stopColor,
                    out string? namedColor))
            {
                return WrongType(diagnostics, function.Span, "gradient stop", string.Join(" ", argument),
                    "write a colour, optionally followed by a stop position");
            }

            if (namedColor is not null)
            {
                diagnostics.Report(MossDiagnostics.InvalidValue, argument[0].Span,
                    "named CSS colours are not supported as gradient stops yet",
                    "use a colour token or hex/rgb/hsl colour");
                return null;
            }

            Length? position = argument.Length == 2 ? ReadLength(argument[1], diagnostics) : null;
            if (argument.Length == 2 && position is null)
            {
                return null;
            }

            stops.Add(new GradientStop(stopColor, position));
        }

        return new LinearGradientValue(new Angle(degrees), stops.ToImmutable());
    }

    private static StyleValue? ParseStroke(AtomList value, DiagnosticBag diagnostics, bool outline)
    {
        string name = outline ? "outline" : "border";
        if (TryGetOnly(value, out Atom? only) && only is KeywordAtom { Keyword: "none" })
        {
            return StrokeValue.None;
        }

        if (!Flat(value, diagnostics, out Atom[] atoms) || atoms.Length < 2 || atoms.Length > (outline ? 5 : 3))
        {
            return WrongType(diagnostics, value.Span, name, "invalid stroke value",
                outline ? "write `width [style] colour [offset length]`" : "write `width [style] colour`");
        }

        Length? width = ReadLength(atoms[0], diagnostics);
        if (width is null)
        {
            return null;
        }

        int index = 1;
        string lineStyle = "solid";
        if (atoms[index] is KeywordAtom style && IsLineStyle(style.Keyword))
        {
            lineStyle = style.Keyword;
            index++;
        }

        if (index >= atoms.Length || !TryReadColor(atoms[index], out Color color, out string? colorName))
        {
            return WrongType(diagnostics, value.Span, name, "missing colour", "add a hex, rgb()/hsl() or named colour");
        }

        if (colorName is not null)
        {
            diagnostics.Report(MossDiagnostics.InvalidValue, atoms[index].Span,
                "named CSS colours are not supported for borders yet", "use a colour token or hex/rgb/hsl colour");
            return null;
        }

        index++;
        Length? offset = null;
        if (index < atoms.Length)
        {
            if (!outline || index + 1 >= atoms.Length || atoms[index] is not KeywordAtom { Keyword: "offset" })
            {
                return WrongType(diagnostics, atoms[index].Span, name, atoms[index].Text,
                    outline ? "write `offset length` after the colour" : "border accepts no extra values");
            }

            offset = ReadLength(atoms[index + 1], diagnostics);
            if (offset is null)
            {
                return null;
            }

            index += 2;
        }

        if (index != atoms.Length)
        {
            return WrongType(diagnostics, value.Span, name, "extra values", "remove the extra values");
        }

        return new StrokeValue(width.Value, lineStyle, color, offset);
    }

    private static StyleValue? ParseShadows(AtomList value, DiagnosticBag diagnostics)
    {
        if (TryGetOnly(value, out Atom? only) && only is KeywordAtom { Keyword: "none" })
        {
            return new ShadowListValue(ImmutableArray<ShadowLayer>.Empty);
        }

        ImmutableArray<ShadowLayer>.Builder layers = ImmutableArray.CreateBuilder<ShadowLayer>();
        foreach (ImmutableArray<Atom> sequence in value.Items)
        {
            bool inset = sequence.Any(atom => atom is KeywordAtom { Keyword: "inset" });
            List<Length> lengths = new List<Length>();
            Color? color = null;
            foreach (Atom atom in sequence)
            {
                if (atom is KeywordAtom { Keyword: "inset" })
                {
                    continue;
                }

                if (TryReadColor(atom, out Color parsedColor, out string? name))
                {
                    if (name is not null)
                    {
                        diagnostics.Report(MossDiagnostics.InvalidValue, atom.Span,
                            "named CSS colours are not supported in shadows yet",
                            "use a colour token or hex/rgb/hsl colour");
                        return null;
                    }

                    if (color is not null)
                    {
                        return WrongType(diagnostics, atom.Span, "shadow", atom.Text, "a shadow has one colour");
                    }

                    color = parsedColor;
                    continue;
                }

                Length? length = ReadLength(atom, diagnostics);
                if (length is null)
                {
                    return null;
                }

                lengths.Add(length.Value);
            }

            if (lengths.Count is < 2 or > 4)
            {
                return WrongType(diagnostics, value.Span, "shadow", "expected x, y, optional blur and spread",
                    "write `shadow: 0 2px 8px #00000040`");
            }

            layers.Add(new ShadowLayer(lengths[0], lengths[1], lengths.Count > 2 ? lengths[2] : Length.Zero,
                lengths.Count > 3 ? lengths[3] : Length.Zero, color ?? Color.FromRgb(0, 0, 0), inset));
        }

        return new ShadowListValue(layers.ToImmutable());
    }

    private static StyleValue? ParseTransitions(AtomList value, DiagnosticBag diagnostics)
    {
        ImmutableArray<TransitionItem>.Builder items = ImmutableArray.CreateBuilder<TransitionItem>();
        foreach (ImmutableArray<Atom> sequence in value.Items)
        {
            if (sequence.Length < 2 || sequence[0] is not KeywordAtom target
                || PropertyRegistry.TransitionTarget(target.Keyword) is not { } cssTarget)
            {
                return WrongType(diagnostics, value.Span, "transition", "unknown transition target",
                    "use a transitionable property name, such as `background` or `opacity`");
            }

            if (!TryDuration(sequence[1], out Duration duration))
            {
                return WrongType(diagnostics, sequence[1].Span, "transition duration", sequence[1].Text,
                    "use a non-negative time such as `160ms` or `0.2s`");
            }

            Easing easing = Easing.Ease;
            Duration delay = Duration.Zero;
            int index = 2;
            if (index < sequence.Length && IsEasing(sequence[index]))
            {
                Easing? parsedEasing = ParseEasing(sequence[index], diagnostics);
                if (parsedEasing is null)
                {
                    return null;
                }

                easing = parsedEasing;
                index++;
            }

            if (index < sequence.Length && TryDuration(sequence[index], out Duration parsedDelay))
            {
                delay = parsedDelay;
                index++;
            }

            if (index != sequence.Length)
            {
                return WrongType(diagnostics, sequence[index].Span, "transition", sequence[index].Text,
                    "write `property duration [easing] [delay]`");
            }

            items.Add(new TransitionItem(target.Keyword, cssTarget, duration, easing, delay));
        }

        return new TransitionListValue(items.ToImmutable());
    }

    private static StyleValue? ParseFontFamilies(AtomList value, DiagnosticBag diagnostics)
    {
        ImmutableArray<string>.Builder families = ImmutableArray.CreateBuilder<string>();
        foreach (ImmutableArray<Atom> sequence in value.Items)
        {
            if (sequence.Length == 0 || sequence.Any(atom => atom is not (StringAtom or KeywordAtom)))
            {
                return WrongType(diagnostics, value.Span, "font-family", value.Text,
                    "write comma-separated family names");
            }

            string family = sequence.Length == 1 && sequence[0] is StringAtom text
                ? text.Value
                : string.Join(" ", sequence.Select(atom => atom.Text));
            families.Add(family);
        }

        return new FontFamilyValue(families.ToImmutable());
    }

    private static StyleValue? ParseFontWeight(AtomList value, DiagnosticBag diagnostics)
    {
        if (!Single(value, diagnostics, out Atom? atom))
        {
            return null;
        }

        if (atom is KeywordAtom { Keyword: "normal" or "bold" } keyword)
        {
            return new KeywordValue(keyword.Keyword);
        }

        if (atom is NumberAtom number && number.IsUnitless && number.Value is >= 100 and <= 900
            && number.Value % 100 == 0)
        {
            return new NumberValue(number.Value);
        }

        return WrongType(diagnostics, atom.Span, "font-weight", atom.Text,
            "use normal, bold or a weight from 100 to 900 in steps of 100");
    }

    private static StyleValue? ParseLineHeight(AtomList value, DiagnosticBag diagnostics)
    {
        if (!Single(value, diagnostics, out Atom? atom))
        {
            return null;
        }

        if (atom is NumberAtom number)
        {
            if (number.IsUnitless && number.Value >= 0)
            {
                return new NumberValue(number.Value);
            }

            if (Length.TryParseUnit(number.Unit, out LengthUnit unit) && number.Value >= 0)
            {
                return new LengthValue(new Length(number.Value, unit));
            }
        }

        return WrongType(diagnostics, atom.Span, "line-height", atom.Text,
            "use a non-negative number or length");
    }

    private static StyleValue? ParseBool(AtomList value, DiagnosticBag diagnostics)
    {
        if (Single(value, diagnostics, out Atom? atom) && atom is KeywordAtom { Keyword: "true" or "false" } boolean)
        {
            return new BoolValue(boolean.Keyword == "true");
        }

        return WrongType(diagnostics, value.Span, "boolean", value.Text, "write `true` or `false`");
    }

    private static StyleValue? ParseFunctionList(AtomList value, DiagnosticBag diagnostics, bool isFilter)
    {
        if (TryGetOnly(value, out Atom? only) && only is KeywordAtom { Keyword: "none" })
        {
            return new FunctionListValue(ImmutableArray<CssFunction>.Empty);
        }

        ImmutableArray<CssFunction>.Builder functions = ImmutableArray.CreateBuilder<CssFunction>();
        string[] allowed = isFilter
            ? new[] { "blur", "brightness", "contrast", "saturate", "grayscale", "invert", "sepia", "hue-rotate" }
            : new[]
            {
                "translate", "translateX", "translateY", "rotate", "scale", "scaleX", "scaleY", "skew", "skewX",
                "skewY",
            };
        foreach (ImmutableArray<Atom> sequence in value.Items)
        {
            foreach (Atom atom in sequence)
            {
                if (atom is not FunctionAtom function || !allowed.Contains(function.Name, StringComparer.Ordinal))
                {
                    return WrongType(diagnostics, atom.Span, isFilter ? "filter" : "transform", atom.Text,
                        "use supported CSS functions with typed numeric arguments");
                }

                Atom[] arguments = function.Arguments.SelectMany(argument => argument).ToArray();
                if (!TryFormatFunctionArguments(function.Name, arguments, function.Span, diagnostics,
                        out ImmutableArray<string> formattedArguments))
                {
                    return null;
                }

                functions.Add(new CssFunction(function.Name, formattedArguments));
            }
        }

        return new FunctionListValue(functions.ToImmutable());
    }

    private static bool TryFormatFunctionArguments(string name, Atom[] atoms, TextSpan span,
        DiagnosticBag diagnostics, out ImmutableArray<string> formatted)
    {
        formatted = ImmutableArray<string>.Empty;
        int minimum = name switch
        {
            "translate" or "scale" or "skew" => 1,
            _ => 1,
        };
        int maximum = name switch
        {
            "translate" or "scale" or "skew" => 2,
            _ => 1,
        };
        if (atoms.Length < minimum || atoms.Length > maximum)
        {
            WrongType(diagnostics, span, name, name + "()",
                $"write {minimum}" + (minimum == maximum ? "" : $" to {maximum}") + " argument(s)");
            return false;
        }

        ImmutableArray<string>.Builder values = ImmutableArray.CreateBuilder<string>();
        foreach (Atom atom in atoms)
        {
            if (name is "translate" or "translateX" or "translateY")
            {
                Length? length = ReadLength(atom, diagnostics);
                if (length is null)
                {
                    return false;
                }

                if (length.Value.Unit == LengthUnit.Fr)
                {
                    WrongType(diagnostics, atom.Span, name, atom.Text, "transform translations cannot use fr units");
                    return false;
                }

                values.Add(length.Value.ToCss());
            }
            else if (name is "rotate" or "skew" or "skewX" or "skewY" or "hue-rotate")
            {
                if (atom is not NumberAtom angle || angle.Unit is not ("deg" or "rad" or "turn"))
                {
                    WrongType(diagnostics, atom.Span, name, atom.Text, "use an angle in deg, rad or turn");
                    return false;
                }

                values.Add(angle.Text);
            }
            else if (name is "blur")
            {
                Length? length = ReadLength(atom, diagnostics);
                if (length is null)
                {
                    return false;
                }

                if (length.Value.Value < 0 || length.Value.Unit is LengthUnit.Fr or LengthUnit.Percent)
                {
                    WrongType(diagnostics, atom.Span, name, atom.Text,
                        "blur radius must be a non-negative absolute length");
                    return false;
                }

                values.Add(length.Value.ToCss());
            }
            else if (name.StartsWith("scale", StringComparison.Ordinal))
            {
                if (atom is not NumberAtom { Unit: "" } number)
                {
                    WrongType(diagnostics, atom.Span, name, atom.Text, "scale factors are unitless numbers");
                    return false;
                }

                values.Add(CssNumber.Format(number.Value));
            }
            else
            {
                if (atom is not NumberAtom number || number.Unit is not ("" or "%") || number.Value < 0)
                {
                    WrongType(diagnostics, atom.Span, name, atom.Text,
                        "filter amounts are non-negative numbers or percentages");
                    return false;
                }

                values.Add(number.Text);
            }
        }

        formatted = values.ToImmutable();
        return true;
    }

    private static StyleValue? ParseAnimation(AtomList value, DiagnosticBag diagnostics)
    {
        if (!Flat(value, diagnostics, out Atom[] atoms) || atoms.Length < 2)
        {
            return WrongType(diagnostics, value.Span, "animation", value.Text,
                "write `keyframes duration [easing] [delay] [count|infinite] [direction] [fill]`");
        }

        if (atoms[0] is not KeywordAtom name || !TryDuration(atoms[1], out Duration duration))
        {
            return WrongType(diagnostics, value.Span, "animation", value.Text,
                "start with a keyframes name and a non-negative duration");
        }

        int index = 2;
        Easing easing = Easing.Ease;
        Duration delay = Duration.Zero;
        double? iterations = 1;
        string direction = "normal";
        string fill = "none";
        if (index < atoms.Length && IsEasing(atoms[index]))
        {
            Easing? parsedEasing = ParseEasing(atoms[index], diagnostics);
            if (parsedEasing is null)
            {
                return null;
            }

            easing = parsedEasing;
            index++;
        }

        if (index < atoms.Length && TryDuration(atoms[index], out Duration parsedDelay))
        {
            delay = parsedDelay;
            index++;
        }

        if (index < atoms.Length && atoms[index] is NumberAtom count && count.IsUnitless && count.Value >= 0)
        {
            iterations = count.Value;
            index++;
        }
        else if (index < atoms.Length && atoms[index] is KeywordAtom { Keyword: "infinite" })
        {
            iterations = null;
            index++;
        }

        if (index < atoms.Length && atoms[index] is KeywordAtom directionAtom
            && new[] { "normal", "reverse", "alternate", "alternate-reverse" }.Contains(directionAtom.Keyword))
        {
            direction = directionAtom.Keyword;
            index++;
        }

        if (index < atoms.Length && atoms[index] is KeywordAtom fillAtom
            && new[] { "none", "forwards", "backwards", "both" }.Contains(fillAtom.Keyword))
        {
            fill = fillAtom.Keyword;
            index++;
        }

        if (index != atoms.Length)
        {
            return WrongType(diagnostics, atoms[index].Span, "animation", atoms[index].Text,
                "remove the unsupported animation value or place optional values in CSS order");
        }

        return new AnimationValue(name.Keyword, duration, easing, delay, iterations, direction, fill);
    }

    private static StyleValue? ParseGridTemplate(AtomList value, DiagnosticBag diagnostics)
    {
        if (TryGetOnly(value, out Atom? only) && only is KeywordAtom { Keyword: "none" })
        {
            return new GridTemplateValue(ImmutableArray<string>.Empty);
        }

        if (value.Items.Length != 1)
        {
            return WrongType(diagnostics, value.Span, "grid", value.Text,
                "grid tracks are space-separated; commas are only used inside repeat() and minmax()");
        }

        List<string> tracks = new List<string>();
        foreach (Atom atom in value.Items[0])
        {
            string? track = FormatGridTrack(atom, diagnostics);
            if (track is null)
            {
                return null;
            }

            tracks.Add(track);
        }

        return tracks.Count == 0
            ? WrongType(diagnostics, value.Span, "grid", "empty track list", "declare at least one track")
            : new GridTemplateValue(tracks.ToImmutableArray());
    }

    private static string? FormatGridTrack(Atom atom, DiagnosticBag diagnostics)
    {
        if (atom is NumberAtom { Unit: "fr", Value: >= 0 } fraction)
        {
            return fraction.Text;
        }

        if (atom is KeywordAtom { Keyword: "auto" or "min-content" or "max-content" } keyword)
        {
            return keyword.Keyword;
        }

        if (atom is FunctionAtom { Name: "repeat" } repeat)
        {
            if (repeat.Arguments.Length != 2 || repeat.Arguments[0].Length != 1
                || !(repeat.Arguments[0][0] is NumberAtom { Unit: "", Value: > 0 } count
                    && count.Value == Math.Floor(count.Value)
                    || repeat.Arguments[0][0] is KeywordAtom { Keyword: "auto-fill" or "auto-fit" }))
            {
                WrongType(diagnostics, repeat.Span, "repeat()", repeat.Text,
                    "use `repeat(positive-integer, track-list)` or `repeat(auto-fill, track-list)`");
                return null;
            }

            List<string> nested = new List<string>();
            foreach (Atom nestedAtom in repeat.Arguments[1])
            {
                string? nestedTrack = FormatGridTrack(nestedAtom, diagnostics);
                if (nestedTrack is null)
                {
                    return null;
                }

                nested.Add(nestedTrack);
            }

            return nested.Count == 0 ? null : $"repeat({repeat.Arguments[0][0].Text}, {string.Join(" ", nested)})";
        }

        if (atom is FunctionAtom { Name: "minmax" } minmax)
        {
            if (minmax.Arguments.Length != 2 || minmax.Arguments.Any(argument => argument.Length != 1))
            {
                WrongType(diagnostics, minmax.Span, "minmax()", minmax.Text,
                    "use `minmax(min-track, max-track)` with one track in each argument");
                return null;
            }

            string? minimum = FormatGridTrack(minmax.Arguments[0][0], diagnostics);
            string? maximum = FormatGridTrack(minmax.Arguments[1][0], diagnostics);
            return minimum is null || maximum is null ? null : $"minmax({minimum}, {maximum})";
        }

        if (atom is not NumberAtom)
        {
            return WrongGridTrack(diagnostics, atom);
        }

        Length? length = ReadLength(atom, diagnostics);
        if (length is null)
        {
            return null;
        }

        return length.Value.Value >= 0 ? length.Value.ToCss() : WrongGridTrack(diagnostics, atom);
    }

    private static string? WrongGridTrack(DiagnosticBag diagnostics, Atom atom)
    {
        WrongType(diagnostics, atom.Span, "grid track", atom.Text,
            "use non-negative lengths, fr, auto, min-content, max-content, repeat() or minmax()");
        return null;
    }

    private static Length? ReadLength(Atom atom, DiagnosticBag diagnostics, bool allowAuto = false)
    {
        if (allowAuto && atom is KeywordAtom { Keyword: "auto" })
        {
            return Length.Auto;
        }

        if (atom is not NumberAtom number)
        {
            WrongType(diagnostics, atom.Span, "length", atom.Text, "use a number with a length unit");
            return null;
        }

        if (number.IsUnitless)
        {
            if (number.Value == 0)
            {
                return Length.Zero;
            }

            diagnostics.Report(MossDiagnostics.UnitlessLength, atom.Span,
                $"`{number.Text}` is a number, not a length", "add a unit such as `px`, `rem` or `%`");
            return null;
        }

        if (!Length.TryParseUnit(number.Unit, out LengthUnit unit))
        {
            WrongType(diagnostics, atom.Span, "length", number.Text, "use px, %, em, rem, vw, vh, ch or fr");
            return null;
        }

        return new Length(number.Value, unit);
    }

    private static bool TryDuration(Atom atom, out Duration duration)
    {
        duration = Duration.Zero;
        if (atom is not NumberAtom number || number.Value < 0)
        {
            return false;
        }

        double milliseconds = number.Unit switch
        {
            "ms" => number.Value,
            "s" => number.Value * 1000,
            _ => double.NaN,
        };
        if (!double.IsFinite(milliseconds))
        {
            return false;
        }

        duration = new Duration(milliseconds);
        return true;
    }

    private static bool IsEasing(Atom atom) =>
        atom is KeywordAtom keyword && Easing.KEYWORDS.Contains(keyword.Keyword)
        || atom is FunctionAtom { Name: "cubic-bezier" or "steps" };

    private static Easing? ParseEasing(Atom atom, DiagnosticBag diagnostics)
    {
        if (atom is KeywordAtom keyword && Easing.KEYWORDS.Contains(keyword.Keyword))
        {
            return Easing.Keyword(keyword.Keyword);
        }

        if (atom is not FunctionAtom function)
        {
            WrongType(diagnostics, atom.Span, "easing", atom.Text,
                "use an easing keyword, cubic-bezier() or steps()");
            return null;
        }

        if (function.Name == "cubic-bezier")
        {
            if (function.Arguments.Length != 4
                || function.Arguments.Any(argument => argument.Length != 1 || argument[0] is not NumberAtom
                    { Unit: "" }))
            {
                WrongType(diagnostics, function.Span, "cubic-bezier()", function.Text,
                    "write exactly four unitless numbers");
                return null;
            }

            double[] values = function.Arguments.Select(argument => ((NumberAtom)argument[0]).Value).ToArray();
            if (values[0] is < 0 or > 1 || values[2] is < 0 or > 1)
            {
                WrongType(diagnostics, function.Span, "cubic-bezier()", function.Text,
                    "the first and third control-point values must be between 0 and 1");
                return null;
            }

            return Easing.CubicBezier(values[0], values[1], values[2], values[3]);
        }

        if (function.Name == "steps" && function.Arguments.Length is 1 or 2
            && function.Arguments[0].Length == 1
            && function.Arguments[0][0] is NumberAtom { Unit: "", Value: >= 1 } count
            && count.Value <= int.MaxValue && count.Value == Math.Floor(count.Value))
        {
            string position = "end";
            if (function.Arguments.Length == 2)
            {
                if (function.Arguments[1].Length != 1)
                {
                    WrongType(diagnostics, function.Span, "steps()", function.Text,
                        "use one step position keyword");
                    return null;
                }

                position = function.Arguments[1][0].Text;
            }

            if (position is not ("start" or "end" or "jump-start" or "jump-end" or "jump-none" or "jump-both")
                || position == "jump-none" && count.Value < 2)
            {
                WrongType(diagnostics, function.Span, "steps()", function.Text,
                    "use a valid step position; jump-none requires at least two steps");
                return null;
            }

            return Easing.Steps((int)count.Value, position);
        }

        WrongType(diagnostics, function.Span, "easing", function.Text,
            "write `cubic-bezier(x1, y1, x2, y2)` or `steps(count[, position])`");
        return null;
    }

    private static bool TryReadColor(Atom atom, out Color color, out string? named)
    {
        if (atom is ColorAtom colorAtom)
        {
            color = colorAtom.Color;
            named = null;
            return true;
        }

        if (atom is KeywordAtom keyword && COLOR_KEYWORDS.Contains(keyword.Keyword))
        {
            color = Color.Transparent;
            named = keyword.Keyword;
            return true;
        }

        color = default;
        named = null;
        return false;
    }

    private static bool IsLineStyle(string keyword) => keyword is "none" or "solid" or "dashed" or "dotted" or "double";

    private static bool TryGetOnly(AtomList value, out Atom atom)
    {
        if (value.Items.Length == 1 && value.Items[0].Length == 1)
        {
            atom = value.Items[0][0];
            return true;
        }

        atom = new KeywordAtom(value.Text, value.Span);
        return false;
    }

    private static bool Single(AtomList value, DiagnosticBag diagnostics, out Atom atom)
    {
        if (value.Items.Length == 1 && value.Items[0].Length == 1)
        {
            atom = value.Items[0][0];
            return true;
        }

        atom = new KeywordAtom(value.Text, value.Span);
        WrongType(diagnostics, value.Span, "value", value.Text, "this property takes exactly one value");
        return false;
    }

    private static bool Flat(AtomList value, DiagnosticBag diagnostics, out Atom[] atoms)
    {
        if (value.Items.Length == 1)
        {
            atoms = value.Items[0].ToArray();
            return true;
        }

        atoms = Array.Empty<Atom>();
        WrongType(diagnostics, value.Span, "value", value.Text, "this property takes a space-separated value");
        return false;
    }

    private static StyleValue? WrongType(DiagnosticBag diagnostics, TextSpan span, string type, string actual,
        string help)
    {
        diagnostics.Report(MossDiagnostics.InvalidValue, span, $"`{actual}` is not a valid {type} value", help);
        return null;
    }

    private static StyleValue? WrongType(DiagnosticBag diagnostics, TextSpan span, PropertyDefinition property,
        string actual, string help) => WrongType(diagnostics, span, $"`{property.MossName}`", actual, help);
}
