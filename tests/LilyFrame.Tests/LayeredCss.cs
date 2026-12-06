using LilyFrame.Style.Native;

namespace LilyFrame.Tests;

/// <summary>
/// A structural model of the CSS the MOSS emitter writes, with cascade layers: it parses <c>@layer</c> statements
/// and blocks, <c>@media</c> blocks and rules, and runs the cascade for one element as CSS Cascade 5 defines it
/// (layer order first, then specificity, then source order; rules outside every layer win over layered ones). It is
/// written from the CSS specifications, not from the emitter, so that it can check the emitter's precedence claims.
/// </summary>
internal sealed class LayeredCss
{
    public sealed record Rule(string? Layer, string? Media, string Selector, string Property, string Value, int Order);

    /// <summary>The children of each layer (the top level is ""), in order of first appearance.</summary>
    private readonly Dictionary<string, List<string>> _children = new(StringComparer.Ordinal);

    public List<Rule> Rules { get; } = new List<Rule>();

    /// <summary>Every layer name, fully qualified, in order of first appearance.</summary>
    public List<string> Layers { get; } = new List<string>();

    public static LayeredCss Parse(string css)
    {
        LayeredCss model = new LayeredCss();
        int end = model.ParseRules(css, 0, null, null);
        Assert.Equal(css.Length, end);
        return model;
    }

    /// <summary>The winning value of each property for an element with these classes.</summary>
    /// <remarks><paramref name="rootAttributes"/> holds the root element's attributes; a
    /// <c>data-theme</c> key is the attribute, and the key <c>prefers-color-scheme</c> the system's preference.</remarks>
    public Dictionary<string, string> Cascade(IReadOnlyCollection<string> classes, double width, NativeStates states,
        IReadOnlyDictionary<string, string> rootAttributes)
    {
        Dictionary<string, (int[] Layer, int Specificity, int Order, string Value)> winners =
            new(StringComparer.Ordinal);
        foreach (Rule rule in Rules)
        {
            if (!MediaMatches(rule.Media, width, rootAttributes) || !Matches(rule.Selector, classes, states, rootAttributes))
            {
                continue;
            }

            (int[] Layer, int Specificity, int Order, string Value) candidate =
                (LayerRank(rule.Layer), Specificity(rule.Selector), rule.Order, rule.Value);
            if (!winners.TryGetValue(rule.Property, out var current) || Wins(candidate, current))
            {
                winners[rule.Property] = candidate;
            }
        }

        return winners.ToDictionary(pair => pair.Key, pair => pair.Value.Value, StringComparer.Ordinal);
    }

    /// <summary>
    /// The rank of a layer as a path of sibling positions; null (no layer) is above every layer. Longer is not
    /// higher: a layer's own rules win over its sub-layers' (CSS Cascade 5 §6.4.3).
    /// </summary>
    public int[] LayerRank(string? layer)
    {
        if (layer is null)
        {
            return new[] { int.MaxValue };
        }

        List<int> rank = new List<int>();
        string parent = "";
        foreach (string part in layer.Split('.'))
        {
            rank.Add(_children[parent].IndexOf(part));
            parent = parent.Length == 0 ? part : parent + "." + part;
        }

        return rank.ToArray();
    }

    public static int CompareLayers(int[] left, int[] right)
    {
        for (int index = 0; index < Math.Min(left.Length, right.Length); index++)
        {
            if (left[index] != right[index])
            {
                return left[index].CompareTo(right[index]);
            }
        }

        // The shorter path is the parent: its own rules come after its sub-layers'.
        return right.Length.CompareTo(left.Length);
    }

    /// <summary>
    /// Specificity of the selectors the emitter writes, counted as Selectors 4 §17 says: a class, an attribute
    /// selector and a pseudo-class weigh one each (there are no ids or type selectors); <c>:where()</c> weighs
    /// nothing and <c>:not()</c> what its argument weighs.
    /// </summary>
    public static int Specificity(string selector)
    {
        string weighed = selector;
        int where;
        while ((where = weighed.IndexOf(":where(", StringComparison.Ordinal)) >= 0)
        {
            weighed = weighed.Remove(where, Balanced(weighed, where + 6) + 1 - where);
        }

        weighed = weighed.Replace(":not(", "(", StringComparison.Ordinal);
        return weighed.Count(character => character is '.' or '[' or ':');
    }

    private static bool Wins((int[] Layer, int Specificity, int Order, string Value) candidate,
        (int[] Layer, int Specificity, int Order, string Value) current)
    {
        int layers = CompareLayers(candidate.Layer, current.Layer);
        if (layers != 0)
        {
            return layers > 0;
        }

        return candidate.Specificity != current.Specificity
            ? candidate.Specificity > current.Specificity
            : candidate.Order > current.Order;
    }

    private static bool Matches(string selector, IReadOnlyCollection<string> classes, NativeStates states,
        IReadOnlyDictionary<string, string> rootAttributes)
    {
        int space = selector.LastIndexOf(' ');
        string subject = space < 0 ? selector : selector[(space + 1)..];
        if (!subject.StartsWith('.'))
        {
            // Not an atom (the page's base rules, the tokens' :root): no part in an element's atomic cascade.
            return false;
        }

        if (space >= 0 && !RootMatches(selector[..space], rootAttributes))
        {
            return false;
        }

        int colon = subject.IndexOf(':', StringComparison.Ordinal);
        string name = colon < 0 ? subject[1..] : subject[1..colon];
        if (!classes.Contains(name))
        {
            return false;
        }

        return colon < 0 || subject[colon..] switch
        {
            ":hover" => states.HasFlag(NativeStates.Hover),
            ":focus-visible" => states.HasFlag(NativeStates.Focus),
            ":active" => states.HasFlag(NativeStates.Active),
            ":disabled" => states.HasFlag(NativeStates.Disabled),
            _ => throw new InvalidOperationException($"Unknown pseudo-class in `{selector}`."),
        };
    }

    private static bool RootMatches(string ancestor, IReadOnlyDictionary<string, string> attributes)
    {
        // [a=v]; :where(:root)[a=v]; :where(:root):not([a=v]); :where(:root):not([a]).
        const string ROOT = ":where(:root)";
        string rest = ancestor.StartsWith(ROOT, StringComparison.Ordinal) ? ancestor[ROOT.Length..] : ancestor;
        bool negated = rest.StartsWith(":not(", StringComparison.Ordinal) && rest.EndsWith(')');
        string attribute = negated ? rest[5..^1] : rest;
        Assert.True(attribute.StartsWith('[') && attribute.EndsWith(']'), $"unknown ancestor `{ancestor}`");
        string[] parts = attribute[1..^1].Split('=');
        bool holds = parts.Length == 1
            ? attributes.ContainsKey(parts[0])
            : attributes.TryGetValue(parts[0], out string? value) && value == parts[1];
        Assert.InRange(parts.Length, 1, 2);
        return negated ? !holds : holds;
    }

    /// <summary>
    /// Width features against the viewport; <c>prefers-color-scheme</c> against the entry of that name in the
    /// root's description (the system's preference, <c>light</c> when absent, as in a browser).
    /// </summary>
    private static bool MediaMatches(string? media, double width, IReadOnlyDictionary<string, string> environment)
    {
        if (media is null || media == "all")
        {
            return true;
        }

        foreach (string part in media.Split(" and "))
        {
            string[] pair = part.Trim('(', ')').Split(':');
            string feature = pair[0].Trim();
            string operand = pair[1].Trim();
            bool holds = feature switch
            {
                "min-width" => width >= Pixels(operand),
                "max-width" => width <= Pixels(operand),
                "prefers-color-scheme" => environment.GetValueOrDefault("prefers-color-scheme", "light") == operand,
                _ => throw new InvalidOperationException($"Unknown media feature in `{media}`."),
            };
            if (!holds)
            {
                return false;
            }
        }

        return true;
    }

    private static double Pixels(string text) =>
        double.Parse(text[..^2], System.Globalization.CultureInfo.InvariantCulture);

    private int ParseRules(string css, int index, string? layer, string? media)
    {
        while (index < css.Length && css[index] != '}')
        {
            if (char.IsWhiteSpace(css[index]))
            {
                index++;
                continue;
            }

            int open = css.IndexOf('{', index);
            int semicolon = css.IndexOf(';', index);
            if (css.AsSpan(index).StartsWith("@layer ", StringComparison.Ordinal)
                && semicolon >= 0 && (open < 0 || semicolon < open))
            {
                // A statement: @layer a, b.c;
                foreach (string name in css[(index + 7)..semicolon].Split(','))
                {
                    Register(Qualify(layer, name.Trim()));
                }

                index = semicolon + 1;
                continue;
            }

            Assert.True(open >= 0, "a rule without a block at " + index);
            string head = css[index..open].Trim();
            if (head.StartsWith("@layer ", StringComparison.Ordinal))
            {
                string name = Qualify(layer, head[7..].Trim());
                Register(name);
                index = ParseRules(css, open + 1, name, media);
            }
            else if (head.StartsWith("@media ", StringComparison.Ordinal))
            {
                Assert.Null(media);
                index = ParseRules(css, open + 1, layer, head[7..].Trim());
            }
            else if (head.StartsWith('@'))
            {
                // @keyframes: no part in the cascade of declarations.
                index = Balanced(css, open);
            }
            else
            {
                int close = css.IndexOf('}', open);
                foreach (string declaration in css[(open + 1)..close].Split(';',
                             StringSplitOptions.RemoveEmptyEntries))
                {
                    int colon = declaration.IndexOf(':', StringComparison.Ordinal);
                    foreach (string selector in head.Split(','))
                    {
                        Rules.Add(new Rule(layer, media, selector.Trim(), declaration[..colon].Trim(),
                            declaration[(colon + 1)..].Trim(), Rules.Count));
                    }
                }

                index = close;
            }

            Assert.True(index < css.Length && css[index] == '}', "an unclosed block");
            index++;
        }

        return index;
    }

    private static string Qualify(string? parent, string name) => parent is null ? name : parent + "." + name;

    private void Register(string layer)
    {
        string parent = "";
        foreach (string part in layer.Split('.'))
        {
            if (!_children.TryGetValue(parent, out List<string>? children))
            {
                children = new List<string>();
                _children.Add(parent, children);
            }

            string qualified = parent.Length == 0 ? part : parent + "." + part;
            if (!children.Contains(part))
            {
                children.Add(part);
                Layers.Add(qualified);
            }

            parent = qualified;
        }
    }

    /// <summary>The index of the bracket that closes the one at <paramref name="open"/>.</summary>
    private static int Balanced(string text, int open)
    {
        char opening = text[open];
        char closing = opening == '{' ? '}' : ')';
        int depth = 0;
        for (int index = open; index < text.Length; index++)
        {
            if (text[index] == opening)
            {
                depth++;
            }
            else if (text[index] == closing && --depth == 0)
            {
                return index;
            }
        }

        throw new InvalidOperationException("Unbalanced brackets.");
    }
}
