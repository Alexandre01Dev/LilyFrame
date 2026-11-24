using System.Text;
using System.Text.Json;
using LilyFrame.Layout;
using LilyFrame.Model.Nodes;
using LilyFrame.Style.Moss;
using LilyFrame.Style.Native;
using LilyFrame.Style.Values;

namespace LilyFrame.Tests;

// Shared by MossLayoutParityTests and, linked, by tests/LilyFrame.Style.Core.Tests (the same pages on the Rust core).
internal sealed record ParityCase(string Name, string Source, double ViewportWidth, double ViewportHeight,
    string Moss, Node Root, IReadOnlyDictionary<string, double[]> Expected, double? Advance = null);

/// <summary>
/// The host's text measurement for the parity pages: a monospace font of a known advance (em), letter spacing after
/// every character as browsers add it, greedy line breaking at spaces unless the node does not wrap
/// (<see cref="NativeTextStyle.NoWrap"/>), and lines of <see cref="NativeTextStyle.LineHeightPoints"/>.
/// </summary>
internal sealed class MonospaceMeasurer(string text, NativeTextStyle style, double advance) : IContentMeasurer
{
    private double Character => (advance * style.FontSize) + style.LetterSpacing;

    public double FullWidth => text.Length * Character;

    public LayoutSize Measure(MeasureRequest request)
    {
        string[] words = text.Split(' ');
        double limit = request.Width.Mode switch
        {
            MeasureMode.Exactly or MeasureMode.AtMost => request.Width.Size,
            MeasureMode.MinContent => 0,
            _ => double.PositiveInfinity,
        };
        List<int> lines = new List<int>();
        int current = -1;
        foreach (string word in words)
        {
            int candidate = current < 0 ? word.Length : current + 1 + word.Length;
            // A line holds up to one layout unit more than its room (Chromium's AvailableWidthToFit).
            if (current >= 0 && !style.NoWrap && Snapped(candidate * Character) > limit + Unit + 1e-9)
            {
                lines.Add(current);
                current = word.Length;
            }
            else
            {
                current = candidate;
            }
        }

        lines.Add(current);
        double width = Snapped(lines.Max() * Character);
        return new LayoutSize(width, lines.Count * style.LineHeightPoints);
    }

    /// <summary>Chromium's layout unit, 1/64 px.</summary>
    private const double Unit = 1.0 / 64;

    /// <summary>
    /// A line's width rounded up to the layout unit, as Chromium takes a text's width (<c>ShapeResult::SnappedWidth</c>)
    /// and as the Rust core's text measurement does.
    /// </summary>
    private static double Snapped(double width) => Math.Ceiling((width * 64) - 1e-6) / 64;
}

/// <summary>Loads the parity cases: converted flex.json fixtures, then Fixtures/moss-parity.json.</summary>
internal static class ParityCases
{
    private static readonly Lazy<(IReadOnlyList<ParityCase> Cases, IReadOnlyList<string> Skipped)> LOADED =
        new Lazy<(IReadOnlyList<ParityCase>, IReadOnlyList<string>)>(Load);

    public static IReadOnlyList<ParityCase> All => LOADED.Value.Cases;

    public static IReadOnlyList<string> SkippedFlexFixtures => LOADED.Value.Skipped;

    private static (IReadOnlyList<ParityCase>, IReadOnlyList<string>) Load()
    {
        List<ParityCase> cases = new List<ParityCase>();
        List<string> skipped = new List<string>();
        string fixtures = Path.Combine(AppContext.BaseDirectory, "Fixtures");
        using (JsonDocument flex = JsonDocument.Parse(File.ReadAllText(Path.Combine(fixtures, "flex.json"))))
        {
            foreach (JsonElement fixture in flex.RootElement.EnumerateArray())
            {
                string name = fixture.GetProperty("name").GetString()!;
                if (fixture.TryGetProperty("oracle", out JsonElement oracle) && !oracle.GetBoolean())
                {
                    skipped.Add(name + ": oracle false");
                    continue;
                }

                StringBuilder moss = new StringBuilder();
                string? reason = null;
                Node root = FlexNode(fixture.GetProperty("tree"), moss, ref reason);
                if (reason is not null)
                {
                    skipped.Add(name + ": " + reason);
                    continue;
                }

                cases.Add(new ParityCase("flex: " + name, "flex.json", 1000, 800, moss.ToString(), root,
                    Expected(fixture.GetProperty("expected"))));
            }
        }

        using (JsonDocument parity = JsonDocument.Parse(File.ReadAllText(Path.Combine(fixtures,
                   "moss-parity.json"))))
        {
            foreach (JsonElement item in parity.RootElement.EnumerateArray())
            {
                string moss = item.GetProperty("moss").GetString()!;
                HashSet<string> styles = MossCompiler.Compile(moss).Styles.Styles.Select(style => style.Name)
                    .ToHashSet(StringComparer.Ordinal);
                JsonElement viewport = item.GetProperty("viewport");
                cases.Add(new ParityCase(item.GetProperty("name").GetString()!, "moss-parity.json",
                    viewport[0].GetDouble(), viewport[1].GetDouble(), moss,
                    ParityNode(item.GetProperty("tree"), styles), Expected(item.GetProperty("expected")),
                    item.TryGetProperty("advance", out JsonElement advance) ? advance.GetDouble() : null));
            }
        }

        return (cases, skipped);
    }

    private static Dictionary<string, double[]> Expected(JsonElement expected) =>
        expected.EnumerateObject().ToDictionary(property => property.Name,
            property => property.Value.EnumerateArray()
                .Select(value => value.ValueKind == JsonValueKind.Null ? double.NaN : value.GetDouble()).ToArray(),
            StringComparer.Ordinal);

    private static Node ParityNode(JsonElement element, HashSet<string> styles)
    {
        string id = element.GetProperty("id").GetString()!;
        NodeKind kind = element.TryGetProperty("kind", out JsonElement kindElement)
            ? Enum.Parse<NodeKind>(kindElement.GetString()!)
            : NodeKind.Box;
        Node node = new Node(kind).WithProp("id", PropValue.From(id));
        if (kind == NodeKind.Image)
        {
            node = node.WithProp("src", PropValue.From("/pixel.png")).WithProp("decorative", PropValue.From(true));
        }

        if (element.TryGetProperty("text", out JsonElement text))
        {
            node = node.WithProp("text", PropValue.From(text.GetString()!));
        }

        string style = element.TryGetProperty("style", out JsonElement styleElement)
            ? styleElement.GetString()!
            : id;
        if (styles.Contains(style))
        {
            node = node.WithStyles(style);
        }

        Node[] children = element.TryGetProperty("children", out JsonElement childElements)
            ? childElements.EnumerateArray().Select(child => ParityNode(child, styles)).ToArray()
            : Array.Empty<Node>();
        return children.Length == 0 ? node : node.WithChildren(children);
    }

    // flex.json style keys (LayoutStyle names) → MOSS declarations. Anything else makes the fixture inexpressible.
    private static Node FlexNode(JsonElement element, StringBuilder moss, ref string? reason)
    {
        string id = element.GetProperty("id").GetString()!;
        List<string> declarations = new List<string>();
        string rowGap = "0";
        string columnGap = "0";
        bool hasGap = false;
        foreach (JsonProperty property in element.GetProperty("style").EnumerateObject())
        {
            string? declaration = property.Name switch
            {
                "width" or "height" or "minWidth" or "minHeight" or "maxWidth" or "maxHeight" or "basis" =>
                    $"{PropertyName(property.Name)}: {Length(property.Value)}",
                "grow" or "shrink" => $"{property.Name}: {Number(property.Value.GetDouble())}",
                "direction" or "wrap" or "display" or "overflow" =>
                    $"{property.Name}: {property.Value.GetString()}",
                "justifyContent" => $"justify: {property.Value.GetString()}",
                "alignItems" => $"align: {property.Value.GetString()}",
                "alignSelf" => $"align-self: {property.Value.GetString()}",
                "padding" or "margin" => $"{property.Name}: {Edges(property.Value)}",
                "border" => Border(property.Value),
                "rowGap" or "columnGap" => "",
                _ => null,
            };
            if (declaration is null)
            {
                reason ??= $"`{property.Name}` is not a MOSS property";
                continue;
            }

            if (property.Name == "rowGap")
            {
                rowGap = Length(property.Value);
                hasGap = true;
            }
            else if (property.Name == "columnGap")
            {
                columnGap = Length(property.Value);
                hasGap = true;
            }
            else
            {
                declarations.Add(declaration);
            }
        }

        if (hasGap)
        {
            declarations.Add($"gap: {rowGap} {columnGap}");
        }

        Node node = new Node(NodeKind.Box).WithProp("id", PropValue.From(id));
        if (declarations.Count != 0)
        {
            moss.Append("style ").Append(id).Append(" { ").Append(string.Join("; ", declarations)).Append(" }\n");
            node = node.WithStyles(id);
        }

        List<Node> children = new List<Node>();
        if (element.TryGetProperty("children", out JsonElement childElements))
        {
            foreach (JsonElement child in childElements.EnumerateArray())
            {
                children.Add(FlexNode(child, moss, ref reason));
            }
        }

        return children.Count == 0 ? node : node.WithChildren(children.ToArray());
    }

    private static string PropertyName(string name) => Style.Properties.PropertyRegistry.ToKebab(name);

    private static string Number(double value) => CssNumber.Format(value);

    private static string Length(JsonElement value) => value.ValueKind == JsonValueKind.Number
        ? value.GetDouble() == 0 ? "0" : Number(value.GetDouble()) + "px"
        : value.GetString()!;

    private static string Edges(JsonElement value)
    {
        if (value.ValueKind != JsonValueKind.Object)
        {
            return Length(value);
        }

        string Edge(string name) => value.TryGetProperty(name, out JsonElement edge) ? Length(edge) : "0";
        return $"{Edge("top")} {Edge("right")} {Edge("bottom")} {Edge("left")}";
    }

    private static string? Border(JsonElement value)
    {
        double[] widths = value.ValueKind == JsonValueKind.Object
            ? new[] { "left", "top", "right", "bottom" }
                .Select(edge => value.TryGetProperty(edge, out JsonElement width) ? width.GetDouble() : 0).ToArray()
            : new[] { value.GetDouble() };
        return widths.Distinct().Count() == 1
            ? $"border: {Number(widths[0])}px solid #000000"
            : null;
    }
}
