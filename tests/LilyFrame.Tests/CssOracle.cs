using System.Globalization;
using System.Text;
using LilyFrame.Layout;
using LilyFrame.Style.Native;
using LilyFrame.Style.Page;
using LilyFrame.Style.Values;
using LayoutLength = LilyFrame.Layout.Length;

namespace LilyFrame.Tests;

/// <summary>
/// A small, independent model of what a browser does with the CSS LilyFrame emits, used as the test oracle of the
/// native resolver: it parses the atomic stylesheet, runs the cascade (media queries, pseudo-classes, specificity,
/// source order) for one element, and computes CSS values (em, rem, vw, vh, ch, inherit, currentColor, unitless
/// line heights, gradient stop fix-up, shorthand expansion). Both sides are projected onto the same normalized
/// longhands, so a difference names the property that means something else natively.
/// </summary>
internal static class CssOracle
{
    public const double VIEWPORT_HEIGHT = 700;

    /// <summary>The host metric both sides assume for <c>ch</c>: half the font size.</summary>
    public static readonly NativeStyleOptions METRICS = new NativeStyleOptions
    {
        ZeroAdvance = font => font.FontSize / 2,
    };

    private static readonly Dictionary<string, Color> NAMED = new Dictionary<string, Color>(StringComparer.Ordinal)
    {
        // CSS Color 4 named colours, written out independently of the resolver's table.
        ["transparent"] = new Color(0, 0, 0, 0), ["black"] = Rgb(0x000000), ["white"] = Rgb(0xffffff),
        ["red"] = Rgb(0xff0000), ["green"] = Rgb(0x008000), ["blue"] = Rgb(0x0000ff), ["yellow"] = Rgb(0xffff00),
        ["orange"] = Rgb(0xffa500), ["purple"] = Rgb(0x800080), ["pink"] = Rgb(0xffc0cb), ["gray"] = Rgb(0x808080),
        ["grey"] = Rgb(0x808080), ["cyan"] = Rgb(0x00ffff), ["aqua"] = Rgb(0x00ffff), ["magenta"] = Rgb(0xff00ff),
        ["fuchsia"] = Rgb(0xff00ff), ["lime"] = Rgb(0x00ff00), ["navy"] = Rgb(0x000080), ["teal"] = Rgb(0x008080),
        ["olive"] = Rgb(0x808000), ["maroon"] = Rgb(0x800000), ["silver"] = Rgb(0xc0c0c0),
        ["rebeccapurple"] = Rgb(0x663399),
    };

    public sealed record Rule(string? Media, string Class, string? Pseudo, string Property, string Value, int Order);

    /// <summary>Parses atomic CSS: <c>.c{p:v;}</c>, <c>.c:hover{…}</c>, <c>@media q{…}</c>, those of the
    /// <c>lf-base</c> layer as if outside it (every sheet is layered; a sheet without variants has all its atoms in
    /// that one layer); skips the rest (the layer statement, the variants' layers).</summary>
    public static List<Rule> ParseAtoms(string css)
    {
        string statement = css.StartsWith("@layer ", StringComparison.Ordinal) ? css[..(css.IndexOf(';') + 1)] : "";
        css = css[statement.Length..];
        const string BASE = "@layer " + LilyFrame.Style.Moss.MossLayers.BASE + "{";
        int layer = css.IndexOf(BASE, StringComparison.Ordinal);
        if (layer >= 0)
        {
            int end = SkipBlock(css, layer);
            css = css[..layer] + css[(layer + BASE.Length)..(end - 1)] + css[end..];
        }

        List<Rule> rules = new List<Rule>();
        int index = 0;
        while (index < css.Length)
        {
            if (css.AsSpan(index).StartsWith("@media ", StringComparison.Ordinal))
            {
                int open = css.IndexOf('{', index);
                string media = css[(index + 7)..open].Trim();
                index = open + 1;
                while (css[index] != '}')
                {
                    index = ReadRule(css, index, media, rules);
                }

                index++;
            }
            else if (css[index] == '@' || css[index] == ':')
            {
                index = SkipBlock(css, index);
            }
            else
            {
                index = ReadRule(css, index, null, rules);
            }
        }

        return rules;
    }

    /// <summary>The winning declaration of each emitted property for an element with these classes.</summary>
    public static Dictionary<string, string> Cascade(List<Rule> rules, IReadOnlyCollection<string> classes,
        double width, NativeStates states)
    {
        Dictionary<string, (int Specificity, string Value)> winners = new(StringComparer.Ordinal);
        foreach (Rule rule in rules)
        {
            if (!classes.Contains(rule.Class) || !MediaMatches(rule.Media, width) || !PseudoMatches(rule.Pseudo,
                    states))
            {
                continue;
            }

            int specificity = rule.Pseudo is null ? 1 : 2;
            if (!winners.TryGetValue(rule.Property, out var current) || specificity >= current.Specificity)
            {
                winners[rule.Property] = (specificity, rule.Value);
            }
        }

        return winners.ToDictionary(pair => pair.Key, pair => pair.Value.Value, StringComparer.Ordinal);
    }

    /// <summary>
    /// Computes the normalized longhands of a Box (<c>div</c>) at the page root: the base stylesheet's
    /// <c>html</c> and <c>div</c> rules first, then the winning MOSS declarations.
    /// </summary>
    public static SortedDictionary<string, string> ComputeBox(IReadOnlyDictionary<string, string> declarations,
        double viewportWidth) => ComputeChain(new[] { declarations }, viewportWidth)[0];

    /// <summary>
    /// Computes a chain of nested Boxes (<c>div</c> in <c>div</c> …) under the page root: level 0 is the root, each
    /// next level its only child. Inherited properties take their parent's computed value, as in CSS.
    /// </summary>
    public static List<SortedDictionary<string, string>> ComputeChain(
        IReadOnlyList<IReadOnlyDictionary<string, string>> levels, double viewportWidth)
    {
        List<(string Selector, List<(string Property, string Value)> Body)> rules = BaseRules().ToList();
        Element html = new Element(null, viewportWidth);
        foreach ((string selector, List<(string Property, string Value)> body) in rules)
        {
            if (selector == ":where(html)")
            {
                body.ForEach(declaration => html.Set(declaration.Property, declaration.Value));
            }
        }

        html.Normalize();
        List<SortedDictionary<string, string>> computed = new List<SortedDictionary<string, string>>();
        Element parent = html;
        foreach (IReadOnlyDictionary<string, string> declarations in levels)
        {
            Element div = new Element(parent, viewportWidth);
            foreach ((string selector, List<(string Property, string Value)> body) in rules)
            {
                if (selector != ":where(html)" && !selector.Contains('>', StringComparison.Ordinal)
                    && selector[7..^1].Split(',').Contains("div", StringComparer.Ordinal))
                {
                    body.ForEach(declaration => div.Set(declaration.Property, declaration.Value));
                }
            }

            div.Apply(declarations);
            computed.Add(div.Normalize());
            parent = div;
        }

        return computed;
    }

    /// <summary>Projects a native style onto the same normalized longhands.</summary>
    public static SortedDictionary<string, string> Project(NativeStyle style)
    {
        LayoutStyle layout = style.Layout;
        SortedDictionary<string, string> values = new SortedDictionary<string, string>(StringComparer.Ordinal)
        {
            ["display"] = Kebab(layout.Display.ToString()),
            ["position"] = Kebab(layout.Position.ToString()),
            ["box-sizing"] = Kebab(layout.BoxSizing.ToString()),
            ["flex-direction"] = Kebab(layout.Direction.ToString()),
            ["flex-wrap"] = layout.Wrap == FlexWrap.NoWrap ? "nowrap" : Kebab(layout.Wrap.ToString()),
            ["justify-content"] = Kebab(layout.JustifyContent.ToString()),
            ["align-items"] = Kebab(layout.AlignItems.ToString()),
            ["align-self"] = Kebab(layout.AlignSelf.ToString()),
            ["flex-grow"] = Number(layout.Grow),
            ["flex-shrink"] = Number(layout.Shrink),
            ["flex-basis"] = Length(layout.Basis, "auto"),
            ["width"] = Length(layout.Width, "auto"),
            ["height"] = Length(layout.Height, "auto"),
            ["min-width"] = Length(layout.MinWidth, "auto"),
            ["min-height"] = Length(layout.MinHeight, "auto"),
            ["max-width"] = Length(layout.MaxWidth, "none"),
            ["max-height"] = Length(layout.MaxHeight, "none"),
            ["padding"] = Edges(layout.Padding),
            ["margin"] = Edges(layout.Margin),
            ["row-gap"] = Length(layout.RowGap, "auto"),
            ["column-gap"] = Length(layout.ColumnGap, "auto"),
            ["overflow"] = Kebab(layout.Overflow.ToString()),
            ["background"] = style.Box.Background switch
            {
                null => "none",
                { Color: { } color } => "color " + ColorText(color),
                { Gradient: { } gradient } => "gradient " + Number(gradient.AngleDegrees) + "deg " + string.Join(
                    " ", gradient.Stops.Select(stop => ColorText(stop.Color) + "@" + Number(stop.Offset))),
                _ => "invalid",
            },
            ["border-width"] = Px(layout.Border.Top) + " " + Px(layout.Border.Right) + " " + Px(layout.Border.Bottom)
                + " " + Px(layout.Border.Left),
            ["border-style"] = Kebab(style.Box.Border.Style.ToString()),
            ["border-color"] = style.Box.Border.Style == NativeLineStyle.None ? "-" : ColorText(style.Box.Border.Color),
            ["border-radius"] = Px(style.Box.Radius.TopLeft) + " " + Px(style.Box.Radius.TopRight) + " "
                + Px(style.Box.Radius.BottomRight) + " " + Px(style.Box.Radius.BottomLeft),
            ["box-shadow"] = style.Box.Shadows.IsEmpty ? "none" : string.Join(", ", style.Box.Shadows.Select(shadow =>
                (shadow.Inset ? "inset " : "") + Px(shadow.X) + " " + Px(shadow.Y) + " " + Px(shadow.Blur) + " "
                + Px(shadow.Spread) + " " + ColorText(shadow.Color))),
            ["opacity"] = Number(style.Box.Opacity),
            ["outline"] = style.Box.Outline is { } outline
                ? Px(outline.Width) + " " + Kebab(outline.Style.ToString()) + " " + ColorText(outline.Color) + " "
                  + Px(outline.Offset)
                : "none",
            ["cursor"] = Kebab(style.Cursor.ToString()),
            ["font-family"] = string.Join("|", style.Text.FontFamily),
            ["font-size"] = Px(style.Text.FontSize),
            ["font-weight"] = style.Text.FontWeight.ToString(CultureInfo.InvariantCulture),
            ["line-height"] = style.Text.LineHeight.IsNormal ? "normal"
                : style.Text.LineHeight.IsFactor ? "x" + Number(style.Text.LineHeight.Value)
                : Px(style.Text.LineHeight.Value),
            ["letter-spacing"] = Px(style.Text.LetterSpacing),
            ["text-align"] = Kebab(style.Text.Align.ToString()),
            ["color"] = ColorText(style.Text.Color),
            ["text-overflow"] = style.Text.Ellipsis ? "ellipsis" : "clip",
            ["white-space"] = style.Text.NoWrap ? "nowrap" : "normal",
            ["transition"] = style.Transitions.IsEmpty ? "none" : string.Join(", ", style.Transitions.Select(item =>
                $"{item.CssProperty} {Number(item.DurationMs)}ms {item.Easing.Css} {Number(item.DelayMs)}ms")),
        };
        return values;
    }

    private static IEnumerable<(string Selector, List<(string, string)> Body)> BaseRules()
    {
        string css = PageBaseStylesheet.Css(PageDefaults.Standard);
        int index = 0;
        while (index < css.Length)
        {
            int open = css.IndexOf('{', index);
            int close = css.IndexOf('}', open);
            yield return (css[index..open], Declarations(css[(open + 1)..close]));
            index = close + 1;
        }
    }

    private static int ReadRule(string css, int index, string? media, List<Rule> rules)
    {
        int open = css.IndexOf('{', index);
        int close = css.IndexOf('}', open);
        string selector = css[index..open];
        int colon = selector.IndexOf(':', 1);
        string className = colon < 0 ? selector[1..] : selector[1..colon];
        string? pseudo = colon < 0 ? null : selector[colon..];
        foreach ((string property, string value) in Declarations(css[(open + 1)..close]))
        {
            rules.Add(new Rule(media, className, pseudo, property, value, rules.Count));
        }

        return close + 1;
    }

    private static int SkipBlock(string css, int index)
    {
        int depth = 0;
        for (int position = css.IndexOf('{', index); position < css.Length; position++)
        {
            depth += css[position] == '{' ? 1 : css[position] == '}' ? -1 : 0;
            if (depth == 0)
            {
                return position + 1;
            }
        }

        throw new FormatException("Unbalanced CSS block.");
    }

    private static List<(string, string)> Declarations(string body) => body
        .Split(';', StringSplitOptions.RemoveEmptyEntries)
        .Select(item => (item[..item.IndexOf(':')].Trim(), item[(item.IndexOf(':') + 1)..].Trim()))
        .ToList();

    private static bool MediaMatches(string? media, double width)
    {
        if (media is null || media == "all")
        {
            return true;
        }

        foreach (string part in media.Split(" and "))
        {
            string inner = part.Trim('(', ')');
            double bound = double.Parse(inner[(inner.IndexOf(':') + 1)..].Trim()[..^2], CultureInfo.InvariantCulture);
            if (inner.StartsWith("min-width", StringComparison.Ordinal) ? width < bound : width > bound)
            {
                return false;
            }
        }

        return true;
    }

    private static bool PseudoMatches(string? pseudo, NativeStates states) => pseudo switch
    {
        null => true,
        ":hover" => states.HasFlag(NativeStates.Hover),
        ":focus-visible" => states.HasFlag(NativeStates.Focus),
        ":active" => states.HasFlag(NativeStates.Active),
        ":disabled" => states.HasFlag(NativeStates.Disabled),
        _ => throw new FormatException("Unknown pseudo-class " + pseudo),
    };

    /// <summary>One element's specified-to-computed CSS values.</summary>
    private sealed class Element(Element? parent, double viewportWidth)
    {
        private readonly Dictionary<string, string> _specified = new(StringComparer.Ordinal);

        public double FontSize { get; private set; } = 16;

        public Color Color { get; private set; } = Rgb(0);

        public string FontFamily { get; private set; } = "serif";

        public string FontWeight { get; private set; } = "400";

        public string LineHeight { get; private set; } = "normal";

        public double LetterSpacing { get; private set; }

        public string TextAlign { get; private set; } = "left";

        public string WhiteSpace { get; private set; } = "normal";

        public string Cursor { get; private set; } = "auto";

        public void Set(string property, string value) => _specified[property] = value;

        public void Apply(IReadOnlyDictionary<string, string> declarations)
        {
            foreach ((string property, string value) in declarations)
            {
                Set(property, value);
            }
        }

        public SortedDictionary<string, string> Normalize()
        {
            // Font size first (em and % refer to the parent), then colour (currentColor), then the rest.
            double parentSize = parent?.FontSize ?? 16;
            FontSize = Get("font-size") switch
            {
                null or "inherit" => parentSize,
                { } text when text.EndsWith("em", StringComparison.Ordinal) && !text.EndsWith("rem",
                    StringComparison.Ordinal) => parentSize * Num(text[..^2]),
                { } text when text.EndsWith('%') => parentSize * Num(text[..^1]) / 100,
                { } text => Absolute(text, parentSize),
            };
            Color = Get("color") switch
            {
                null or "inherit" or "currentColor" => parent?.Color ?? Rgb(0),
                { } text => ParseColor(text),
            };
            FontFamily = Get("font-family") is { } family and not "inherit"
                ? string.Join("|", SplitTop(family).Select(item => item.Trim().Trim('"')))
                : parent?.FontFamily ?? "serif";
            FontWeight = Get("font-weight") switch
            {
                null or "inherit" => parent?.FontWeight ?? "400",
                "normal" => "400",
                "bold" => "700",
                { } text => text,
            };
            LineHeight = Get("line-height") switch
            {
                null or "inherit" => parent?.LineHeight ?? "normal",
                "normal" => "normal",
                { } text when double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out double f) =>
                    "x" + Number(f),
                { } text when text.EndsWith('%') => Px(FontSize * Num(text[..^1]) / 100),
                { } text => Px(Absolute(text, FontSize)),
            };
            // The other inherited properties: absent or `inherit` takes the parent's computed value (the initial
            // value at the top). Letter spacing computes to an absolute length, so a child inherits pixels.
            LetterSpacing = Get("letter-spacing") switch
            {
                null or "inherit" => parent?.LetterSpacing ?? 0,
                "normal" => 0,
                { } text => Absolute(text, FontSize),
            };
            TextAlign = Get("text-align") switch
            {
                null or "inherit" => parent?.TextAlign ?? "left",
                "start" or "left" => "left",
                "end" or "right" => "right",
                { } other => other,
            };
            WhiteSpace = Get("white-space") is { } whiteSpace and not "inherit"
                ? whiteSpace
                : parent?.WhiteSpace ?? "normal";
            Cursor = Get("cursor") is { } cursor and not "inherit" ? cursor : parent?.Cursor ?? "auto";

            SortedDictionary<string, string> values = new SortedDictionary<string, string>(StringComparer.Ordinal)
            {
                ["display"] = Get("display") ?? "inline",
                ["position"] = Get("position") ?? "static",
                ["box-sizing"] = Get("box-sizing") ?? "content-box",
                ["flex-direction"] = Get("flex-direction") ?? "row",
                ["flex-wrap"] = Get("flex-wrap") ?? "nowrap",
                ["flex-grow"] = Number(Num(Get("flex-grow") ?? "0")),
                ["flex-shrink"] = Number(Num(Get("flex-shrink") ?? "1")),
                ["flex-basis"] = Size(Get("flex-basis") ?? "auto"),
                ["width"] = Size(Get("width") ?? "auto"),
                ["height"] = Size(Get("height") ?? "auto"),
                ["min-width"] = Size(Get("min-width") ?? "auto"),
                ["min-height"] = Size(Get("min-height") ?? "auto"),
                ["max-width"] = Size(Get("max-width") ?? "none"),
                ["max-height"] = Size(Get("max-height") ?? "none"),
                ["padding"] = Box(Get("padding") ?? "0"),
                ["margin"] = Box(Get("margin") ?? "0"),
                ["overflow"] = Get("overflow") ?? "visible",
                ["opacity"] = Number(Num(Get("opacity") ?? "1")),
                ["cursor"] = Cursor,
                ["font-family"] = FontFamily,
                ["font-size"] = Px(FontSize),
                ["font-weight"] = FontWeight,
                ["line-height"] = LineHeight,
                ["letter-spacing"] = Px(LetterSpacing),
                ["color"] = ColorText(Color),
                ["text-overflow"] = Get("text-overflow") ?? "clip",
                ["white-space"] = WhiteSpace,
                ["text-align"] = TextAlign,
                ["transition"] = Transition(Get("transition") ?? "none"),
                ["box-shadow"] = Shadows(Get("box-shadow") ?? "none"),
                ["background"] = Background(Get("background") ?? "none"),
            };
            string[] gap = (Get("gap") ?? "normal").Split(' ');
            values["row-gap"] = gap[0] == "normal" ? Px(0) : Size(gap[0]);
            values["column-gap"] = gap[0] == "normal" ? Px(0) : Size(gap.Length > 1 ? gap[1] : gap[0]);
            bool reversedMain = values["flex-direction"].EndsWith("reverse", StringComparison.Ordinal);
            values["justify-content"] = Flow(Get("justify-content") ?? "normal", reversedMain, "flex-start");
            values["align-items"] = Flow(Get("align-items") ?? "normal", values["flex-wrap"] == "wrap-reverse",
                "stretch");
            values["align-self"] = Flow(Get("align-self") ?? "auto", false, "auto");
            Stroke(Get("border") ?? "medium none currentColor", out double borderWidth, out string borderStyle,
                out Color borderColor);
            values["border-width"] = string.Join(" ", Enumerable.Repeat(Px(borderStyle == "none" ? 0 : borderWidth),
                4));
            values["border-style"] = borderStyle;
            values["border-color"] = borderStyle == "none" ? "-" : ColorText(borderColor);
            string[] radius = Expand(Get("border-radius") ?? "0").Select(item => Px(Absolute(item, FontSize)))
                .ToArray();
            values["border-radius"] = string.Join(" ", radius);
            Stroke(Get("outline") ?? "medium none currentColor", out double outlineWidth, out string outlineStyle,
                out Color outlineColor);
            values["outline"] = outlineStyle == "none"
                ? "none"
                : Px(outlineWidth) + " " + outlineStyle + " " + ColorText(outlineColor) + " "
                  + Px(Get("outline-offset") is { } offset ? Absolute(offset, FontSize) : 0);
            return values;
        }

        private string? Get(string property) => _specified.GetValueOrDefault(property);

        private static string Flow(string value, bool reversed, string normal) => value switch
        {
            "normal" => normal,
            "start" => reversed ? "flex-end" : "flex-start",
            "end" => reversed ? "flex-start" : "flex-end",
            _ => value,
        };

        private double Absolute(string text, double fontSize)
        {
            if (text == "0")
            {
                return 0;
            }

            (string unit, double factor) = text switch
            {
                _ when text.EndsWith("rem", StringComparison.Ordinal) => ("rem", 16.0),
                _ when text.EndsWith("px", StringComparison.Ordinal) => ("px", 1.0),
                _ when text.EndsWith("em", StringComparison.Ordinal) => ("em", fontSize),
                _ when text.EndsWith("vw", StringComparison.Ordinal) => ("vw", viewportWidth / 100),
                _ when text.EndsWith("vh", StringComparison.Ordinal) => ("vh", VIEWPORT_HEIGHT / 100),
                _ when text.EndsWith("ch", StringComparison.Ordinal) => ("ch", fontSize / 2),
                _ => throw new FormatException($"`{text}` is not an absolute length."),
            };
            return Num(text[..^unit.Length]) * factor;
        }

        private string Size(string text) => text switch
        {
            "auto" or "none" => text,
            _ when text.EndsWith('%') => Number(Num(text[..^1])) + "%",
            _ => Px(Absolute(text, FontSize)),
        };

        private string Box(string text) => string.Join(" ", Expand(text).Select(Size));

        private void Stroke(string text, out double width, out string style, out Color color)
        {
            width = 0;
            style = "none";
            color = Color;
            if (text == "none")
            {
                return;
            }

            foreach (string token in SplitSpaces(text))
            {
                if (token is "none" or "solid" or "dashed" or "dotted" or "double")
                {
                    style = token;
                }
                else if (token == "medium")
                {
                    width = 3;
                }
                else if (token == "currentColor")
                {
                    color = Color;
                }
                else if (token.StartsWith('#') || token.StartsWith("rgba(", StringComparison.Ordinal)
                         || NAMED.ContainsKey(token))
                {
                    color = ParseColor(token);
                }
                else
                {
                    width = Absolute(token, FontSize);
                }
            }
        }

        private string Shadows(string text) => text == "none"
            ? "none"
            : string.Join(", ", SplitTop(text).Select(layer =>
            {
                List<string> tokens = SplitSpaces(layer.Trim());
                bool inset = tokens.Remove("inset");
                Color color = ParseColor(tokens[^1]);
                double[] lengths = tokens.Take(tokens.Count - 1).Select(item => Absolute(item, FontSize)).ToArray();
                return (inset ? "inset " : "") + Px(lengths[0]) + " " + Px(lengths[1]) + " "
                    + Px(lengths.Length > 2 ? lengths[2] : 0) + " " + Px(lengths.Length > 3 ? lengths[3] : 0) + " "
                    + ColorText(color);
            }));

        private string Background(string text)
        {
            if (text == "none")
            {
                return "none";
            }

            if (!text.StartsWith("linear-gradient(", StringComparison.Ordinal))
            {
                return "color " + ColorText(text == "currentColor" ? Color : ParseColor(text));
            }

            List<string> arguments = SplitTop(text["linear-gradient(".Length..^1]).Select(item => item.Trim())
                .ToList();
            double angle = Num(arguments[0][..^3]);
            List<(Color Color, double? Position)> stops = arguments.Skip(1).Select(stop =>
            {
                List<string> tokens = SplitSpaces(stop);
                double? position = tokens.Count == 2
                    ? tokens[1].EndsWith('%') ? Num(tokens[1][..^1]) / 100 : Absolute(tokens[1], FontSize)
                    : null;
                return (tokens[0] == "currentColor" ? Color : ParseColor(tokens[0]), position);
            }).ToList();
            // CSS Images 3 colour-stop fix-up, written independently of the resolver.
            double?[] positions = stops.Select(stop => stop.Position).ToArray();
            positions[0] ??= 0;
            positions[^1] ??= 1;
            double max = double.NegativeInfinity;
            for (int index = 0; index < positions.Length; index++)
            {
                if (positions[index] is { } value)
                {
                    positions[index] = max = Math.Max(max, value);
                }
            }

            int start = 0;
            for (int index = 1; index < positions.Length; index++)
            {
                if (positions[index] is null)
                {
                    continue;
                }

                for (int gap = start + 1; gap < index; gap++)
                {
                    positions[gap] = positions[start] + ((positions[index] - positions[start]) * (gap - start)
                        / (index - start));
                }

                start = index;
            }

            return "gradient " + Number(angle) + "deg " + string.Join(" ",
                stops.Select((stop, index) => ColorText(stop.Color) + "@" + Number(positions[index]!.Value)));
        }

        private static string Transition(string text) => text == "none"
            ? "none"
            : string.Join(", ", SplitTop(text).Select(item =>
            {
                List<string> tokens = SplitSpaces(item.Trim());
                string delay = tokens.Count > 3 ? tokens[3] : "0ms";
                return $"{tokens[0]} {Number(Num(tokens[1][..^2]))}ms {tokens[2]} {Number(Num(delay[..^2]))}ms";
            }));
    }

    public static Color ParseColor(string text)
    {
        if (NAMED.TryGetValue(text, out Color named))
        {
            return named;
        }

        if (text.StartsWith('#'))
        {
            int value = int.Parse(text[1..], NumberStyles.HexNumber, CultureInfo.InvariantCulture);
            return Rgb(value);
        }

        string[] parts = text["rgba(".Length..^1].Split(',').Select(part => part.Trim()).ToArray();
        return new Color(byte.Parse(parts[0], CultureInfo.InvariantCulture),
            byte.Parse(parts[1], CultureInfo.InvariantCulture), byte.Parse(parts[2], CultureInfo.InvariantCulture),
            Num(parts[3]));
    }

    private static Color Rgb(int value) => Color.FromRgb((byte)(value >> 16), (byte)(value >> 8), (byte)value);

    private static string[] Expand(string text)
    {
        string[] parts = SplitSpaces(text).ToArray();
        return parts.Length switch
        {
            1 => new[] { parts[0], parts[0], parts[0], parts[0] },
            2 => new[] { parts[0], parts[1], parts[0], parts[1] },
            3 => new[] { parts[0], parts[1], parts[2], parts[1] },
            _ => parts,
        };
    }

    // Splits on spaces and commas outside parentheses.
    private static List<string> SplitSpaces(string text) => Split(text, ' ');

    private static List<string> SplitTop(string text) => Split(text, ',');

    private static List<string> Split(string text, char separator)
    {
        List<string> parts = new List<string>();
        StringBuilder current = new StringBuilder();
        int depth = 0;
        foreach (char character in text)
        {
            depth += character == '(' ? 1 : character == ')' ? -1 : 0;
            if (character == separator && depth == 0)
            {
                if (current.Length != 0)
                {
                    parts.Add(current.ToString());
                }

                current.Clear();
            }
            else
            {
                current.Append(character);
            }
        }

        if (current.Length != 0)
        {
            parts.Add(current.ToString());
        }

        return parts;
    }

    private static double Num(string text) => double.Parse(text, NumberStyles.Float, CultureInfo.InvariantCulture);

    private static string Number(double value) =>
        Math.Round(value, 6).ToString("0.######", CultureInfo.InvariantCulture);

    private static string Px(double value) => Number(value) + "px";

    private static string ColorText(Color color) =>
        $"rgba({color.R},{color.G},{color.B},{Number(Math.Round(color.A, 4))})";

    private static string Length(LayoutLength length, string auto) => length.Unit switch
    {
        Layout.LengthUnit.Auto => auto,
        Layout.LengthUnit.Percent => Number(length.Value) + "%",
        _ => Px(length.Value),
    };

    private static string Edges(EdgeLengths edges) => string.Join(" ",
        new[] { edges.Top, edges.Right, edges.Bottom, edges.Left }.Select(edge => Length(edge, "auto")));

    private static string Kebab(string pascal) => Style.Properties.PropertyRegistry.ToKebab(
        char.ToLowerInvariant(pascal[0]) + pascal[1..]);
}
