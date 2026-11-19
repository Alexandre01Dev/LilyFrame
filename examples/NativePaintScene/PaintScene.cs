using System.Text.Json;
using LillyFrame.Layout;

namespace NativePaintScene;

// Deliberately internal and fixture-specific: this is not a native renderer or a general LayoutNode exporter.
internal static class PaintScene
{
    internal const double WIDTH = 640;
    internal const double HEIGHT = 480;
    internal const int MAX_RECTANGLES = 10_000;
    internal const int MAX_JSON_BYTES = 1024 * 1024;
    private const double LIMIT = 16384;

    private sealed record Fixture(string Id, LayoutStyle Style, string Rgba, params Fixture[] Children);
    internal readonly record struct Rectangle(double X, double Y, double Width, double Height, string Rgba);

    // Values supplied to Length.Points are chosen as logical pixels for this demo. No CSS px/pt conversion.
    private static readonly Fixture FIXTURE = new("background", new LayoutStyle
    {
        Width = Length.Points(WIDTH),
        Height = Length.Points(HEIGHT),
        BoxSizing = BoxSizing.BorderBox,
        Direction = FlexDirection.Column,
        Padding = EdgeLengths.All(Length.Points(24)),
        RowGap = Length.Points(16)
    }, "#F5F5F5FF",
        new Fixture("header", new LayoutStyle
        {
            Height = Length.Points(72),
            Shrink = 0
        }, "#2457A7FF"),
        new Fixture("body", new LayoutStyle
        {
            Grow = 1,
            Padding = EdgeLengths.All(Length.Points(16)),
            AlignItems = Align.FlexStart
        }, "#2E7D3280",
            new Fixture("inset", new LayoutStyle
            {
                Width = Length.Points(160.5),
                Height = Length.Points(96.25),
                Shrink = 0
            }, "#EF6C00FF")));

    internal static LayoutNode CreateTree() => CreateNode(FIXTURE);

    private static LayoutNode CreateNode(Fixture fixture) => new(fixture.Style,
        fixture.Children.Select(CreateNode), id: fixture.Id);

    internal static byte[] CreateJson() => CreateJson(CreateTree());

    internal static byte[] CreateJson(LayoutNode tree)
    {
        ValidateTree(tree, FIXTURE);
        LayoutBox layout = LayoutEngine.Calculate(tree, new LayoutConstraints(WIDTH, HEIGHT));
        Rectangle[] rectangles = CollectRectangles(tree, layout);
        using MemoryStream buffer = new MemoryStream();
        using (Utf8JsonWriter writer = new Utf8JsonWriter(buffer))
        {
            // Explicit field writes prevent internal ids/styles or future properties from leaking onto the wire.
            writer.WriteStartObject();
            writer.WriteString("format", "lilly-paint-rects");
            writer.WriteNumber("version", 1);
            writer.WriteNumber("width", WIDTH);
            writer.WriteNumber("height", HEIGHT);
            writer.WriteStartArray("rectangles");
            foreach (Rectangle rectangle in rectangles)
            {
                writer.WriteStartObject();
                writer.WriteNumber("x", rectangle.X);
                writer.WriteNumber("y", rectangle.Y);
                writer.WriteNumber("width", rectangle.Width);
                writer.WriteNumber("height", rectangle.Height);
                writer.WriteString("rgba", rectangle.Rgba);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.WriteEndObject();
        }
        if (buffer.Length > MAX_JSON_BYTES)
        {
            throw new InvalidOperationException("The demo paint-list exceeds the 1 MiB wire limit.");
        }
        return buffer.ToArray();
    }

    internal static Rectangle[] CollectRectangles(LayoutNode tree, LayoutBox layout)
    {
        ValidateTree(tree, FIXTURE);
        ValidateDimension(WIDTH);
        ValidateDimension(HEIGHT);
        if (layout.Bounds != new LayoutRect(0, 0, WIDTH, HEIGHT))
        {
            throw new InvalidOperationException("The fixture root must exactly cover the 640 x 480 viewport.");
        }
        List<Rectangle> rectangles = [];
        Visit(tree, layout, FIXTURE, 0, 0, rectangles);
        if (rectangles.Count > MAX_RECTANGLES)
        {
            throw new InvalidOperationException("The demo paint-list exceeds 10000 rectangles.");
        }
        return rectangles.ToArray();
    }

    private static void ValidateTree(LayoutNode node, Fixture fixture)
    {
        // Exact resolved styles also reject clipping, hidden nodes, borders, reordered flex children, measured
        // content, etc. Adding support requires changing the fixture/tests explicitly, not silently approximating.
        if (node.Id != fixture.Id || node.Style != fixture.Style || node.Measurer is not null ||
            node.Children.Count != fixture.Children.Length)
        {
            throw new InvalidOperationException($"Unsupported scene/tree at '{fixture.Id}'; " +
                "only the fixed NativePaintScene fixture is paintable.");
        }
        for (int index = 0; index < fixture.Children.Length; index++)
        {
            ValidateTree(node.Children[index], fixture.Children[index]);
        }
    }

    private static void Visit(LayoutNode node, LayoutBox box, Fixture fixture, double parentX, double parentY,
        List<Rectangle> rectangles)
    {
        if (!ReferenceEquals(node, box.Node) || box.Children.Count != node.Children.Count)
        {
            throw new InvalidOperationException("Layout result and scene tree do not match by identity/shape.");
        }
        ValidateCoordinate(box.Bounds.X);
        ValidateCoordinate(box.Bounds.Y);
        // Bounds are parent-border-box relative; padding is already included by LayoutEngine, not added again.
        double x = parentX + box.Bounds.X;
        double y = parentY + box.Bounds.Y;
        Rectangle rectangle = new(x, y, box.Bounds.Width, box.Bounds.Height, fixture.Rgba);
        ValidateRectangle(rectangle);
        rectangles.Add(rectangle); // Depth-first pre-order is this fixture's explicit painter order.
        for (int index = 0; index < node.Children.Count; index++)
        {
            Visit(node.Children[index], box.Children[index], fixture.Children[index], x, y, rectangles);
        }
    }

    internal static void ValidateRectangle(Rectangle rectangle)
    {
        ValidateCoordinate(rectangle.X);
        ValidateCoordinate(rectangle.Y);
        ValidateDimension(rectangle.Width);
        ValidateDimension(rectangle.Height);
        if (rectangle.Rgba is not { Length: 9 } || rectangle.Rgba[0] != '#' ||
            rectangle.Rgba.AsSpan(1).ContainsAnyExcept("0123456789ABCDEF"))
        {
            throw new InvalidOperationException("Paint colors must be uppercase #RRGGBBAA, straight alpha.");
        }
    }

    internal static void ValidateDimension(double value)
    {
        if (!double.IsFinite(value) || value <= 0 || value > LIMIT)
        {
            throw new InvalidOperationException("Paint dimensions must be finite, > 0 and <= 16384 logical pixels.");
        }
    }

    private static void ValidateCoordinate(double value)
    {
        if (!double.IsFinite(value) || value < -LIMIT || value > LIMIT)
        {
            throw new InvalidOperationException("Paint coordinates must be finite and within [-16384, 16384].");
        }
    }
}
