using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization;
using LillyFrame.Layout;
using Xunit;

namespace LillyFrame.Layout.Tests;

public sealed class FixtureTests
{
    private static readonly JsonSerializerOptions OPTIONS = CreateOptions();

    public static IEnumerable<object[]> Cases() {
        string path = Path.Combine(AppContext.BaseDirectory, "Fixtures", "flex.json");
        Fixture[] fixtures = JsonSerializer.Deserialize<Fixture[]>(File.ReadAllText(path), OPTIONS)!;
        return fixtures.Select(fixture => new object[] { fixture.Name, fixture });
    }

    [Theory]
    [MemberData(nameof(Cases))]
    public void SharedFixtureMatchesExpectedBoxes(string name, Fixture fixture) {
        LayoutBox result = LayoutEngine.Calculate(fixture.Tree.Build(), fixture.Available);
        Dictionary<string, LayoutRect> actual = Flatten(result).ToDictionary(pair => pair.Id, pair => pair.Rect);
        Assert.Equal(fixture.Expected.Count, actual.Count);
        foreach ((string id, double[] expected) in fixture.Expected) {
            Assert.True(actual.TryGetValue(id, out LayoutRect box), $"{name}: missing {id}");
            double[] values = [box.X, box.Y, box.Width, box.Height];
            for (int index = 0; index < 4; index++) {
                Assert.True(Math.Abs(expected[index] - values[index]) <= 0.00001,
                    $"{name}/{id}[{index}]: expected {expected[index]}, actual {values[index]}");
            }
        }
    }

    private static IEnumerable<(string Id, LayoutRect Rect)> Flatten(LayoutBox box) {
        yield return (box.Node.Id!, box.Bounds);
        foreach (LayoutBox child in box.Children) {
            foreach ((string id, LayoutRect rect) in Flatten(child)) {
                yield return (id, rect);
            }
        }
    }

    private static JsonSerializerOptions CreateOptions() {
        JsonSerializerOptions options = new() { PropertyNameCaseInsensitive = true };
        options.Converters.Add(new JsonStringEnumConverter(JsonNamingPolicy.KebabCaseLower));
        options.Converters.Add(new LengthConverter());
        options.Converters.Add(new EdgeLengthsConverter());
        return options;
    }

    public sealed record Fixture(string Name, FixtureNode Tree, Dictionary<string, double[]> Expected,
        LayoutConstraints Available = default);
    public sealed record FixtureNode(string Id, LayoutStyle Style, FixtureNode[]? Children = null)
    {
        public LayoutNode Build() => new(Style, Children?.Select(child => child.Build()), id: Id);
    }

    private sealed class LengthConverter : JsonConverter<Length>
    {
        public override Length Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) {
            if (reader.TokenType == JsonTokenType.Number) {
                return Length.Points(reader.GetDouble());
            }
            string text = reader.GetString()!;
            return text == "auto" ? Length.Auto : text.EndsWith('%')
                ? Length.Percent(double.Parse(text[..^1], CultureInfo.InvariantCulture))
                : throw new JsonException($"Unsupported length: {text}");
        }
        public override void Write(Utf8JsonWriter writer, Length value, JsonSerializerOptions options) =>
            throw new NotSupportedException();
    }

    private sealed class EdgeLengthsConverter : JsonConverter<EdgeLengths>
    {
        public override EdgeLengths Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options) {
            if (reader.TokenType != JsonTokenType.StartObject) {
                return EdgeLengths.All(JsonSerializer.Deserialize<Length>(ref reader, options));
            }
            using JsonDocument document = JsonDocument.ParseValue(ref reader);
            JsonElement root = document.RootElement;
            Length Edge(string name) => root.TryGetProperty(name, out JsonElement value)
                ? value.Deserialize<Length>(options) : Length.Zero;
            return new EdgeLengths(Edge("left"), Edge("top"), Edge("right"), Edge("bottom"));
        }
        public override void Write(Utf8JsonWriter writer, EdgeLengths value, JsonSerializerOptions options) =>
            throw new NotSupportedException();
    }
}
