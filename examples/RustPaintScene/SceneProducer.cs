using System.Globalization;
using System.Text.Json;

using LillyFrame.UI.Interop;

namespace RustPaintScene;

/// <summary>Produces a fixed experimental paint list, with geometry and colors returned by Rust.</summary>
public static class SceneProducer
{
    private const int WIDTH = 640;
    private const int HEIGHT = 480;
    private const int MAX_BYTES = 1024 * 1024;
    private const int MAX_RECTS = 10000;
    private const double LIMIT = 16384;

    /// <summary>Loads trusted executable code, calls layout once, and validates before serializing.</summary>
    public static byte[] Create(string trustedAbsoluteLibraryPath)
    {
        UiNode[] nodes =
        [
            new(UiNode.ROOT, UiDirection.Column, WIDTH, HEIGHT, 20, 12, 0xF5F5F5FF),
            new(0, UiDirection.Row, 600, 60, 10.5, 8, 0x243447FF),
            new(1, UiDirection.Row, 170, 39, rgba: 0x56C4A5FF),
            new(1, UiDirection.Row, 400, 39, rgba: 0x7797C080),
            new(0, UiDirection.Row, 600, 300, 12.25, 10, 0xDCE7F0FF),
            new(4, UiDirection.Column, 220, 275.5, 10, 10, 0x385A7CFF),
            new(5, UiDirection.Row, 200, 60, rgba: 0xF0B35AFF),
            new(5, UiDirection.Row, 200, 180, rgba: 0x70D0B480),
            new(4, UiDirection.Column, 345.5, 275.5, 12, 10, 0xFFFFFFFF),
            new(8, UiDirection.Row, 321.5, 80, rgba: 0xC56C73FF),
            new(8, UiDirection.Row, 321.5, 150, rgba: 0x6B83D080),
            new(0, UiDirection.Row, 600, 50, rgba: 0x293A4BFF),
        ];
        UiRect[] rects = new UiRect[nodes.Length];
        using RustUiLayout layout = new(trustedAbsoluteLibraryPath);
        UiLayoutStatus status = layout.Layout(nodes, rects, out uint count);
        if (status != UiLayoutStatus.Ok || count != nodes.Length)
        {
            throw new InvalidOperationException($"Rust layout failed: {status}, count={count}.");
        }
        return Serialize(rects);
    }

    /// <summary>Strictly validates and serializes rectangles in their given painter order.</summary>
    public static byte[] Serialize(ReadOnlySpan<UiRect> rects)
    {
        if (rects.Length is < 1 or > MAX_RECTS)
        {
            throw new InvalidDataException("Invalid rectangle count.");
        }
        UiRect root = rects[0];
        if (root.X != 0 || root.Y != 0 || root.Width != WIDTH || root.Height != HEIGHT)
        {
            throw new InvalidDataException("Expected a 640 x 480 root at the origin.");
        }

        using MemoryStream stream = new();
        using (Utf8JsonWriter writer = new(stream, new JsonWriterOptions { Indented = true }))
        {
            writer.WriteStartObject();
            writer.WriteString("format", "lilly-paint-rects");
            writer.WriteNumber("version", 1);
            writer.WriteNumber("width", WIDTH);
            writer.WriteNumber("height", HEIGHT);
            writer.WriteStartArray("rectangles");
            for (int i = 0; i < rects.Length; i++)
            {
                UiRect rect = rects[i];
                if (rect.NodeIndex != (uint)i || !ValidNumber(rect.X, false) || !ValidNumber(rect.Y, false)
                    || !ValidNumber(rect.Width, true) || !ValidNumber(rect.Height, true) || (rect.Rgba & 0xFF) == 0
                    || rect.X < 0 || rect.Y < 0 || rect.X + rect.Width > WIDTH || rect.Y + rect.Height > HEIGHT)
                {
                    throw new InvalidDataException($"Rectangle {i} is invalid, invisible, or outside the host viewport.");
                }
                writer.WriteStartObject();
                writer.WriteNumber("x", rect.X);
                writer.WriteNumber("y", rect.Y);
                writer.WriteNumber("width", rect.Width);
                writer.WriteNumber("height", rect.Height);
                writer.WriteString("rgba", "#" + rect.Rgba.ToString("X8", CultureInfo.InvariantCulture));
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
            writer.WriteEndObject();
        }
        if (stream.Length > MAX_BYTES)
        {
            throw new InvalidDataException("Scene exceeds 1 MiB.");
        }
        return stream.ToArray();
    }

    private static bool ValidNumber(double value, bool positive) =>
        double.IsFinite(value) && value >= -LIMIT && value <= LIMIT && (!positive || value > 0)
        && double.IsFinite((float)value) && (double)(float)value == value;
}
