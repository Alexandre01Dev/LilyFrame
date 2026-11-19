using System.Text.Json;
using System.Text.Json.Serialization;

using LillyFrame.Layout;

namespace LillyFrame.UI.Interop.Tests;

public sealed class LayoutOracleTests
{
    private const double ORACLE_TOLERANCE = 0.00001; // Same absolute tolerance as the L5 fixture tests.

    [Fact]
    public void FixedNestedFixtureMatchesActualL5LayoutEngineInSceneCoordinates()
    {
        FixtureNode fixture = ReadFixture("fixed padded row and nested column");
        List<UiNode> input = [];
        LayoutNode tree = Build(fixture, UiNode.ROOT, input);
        LayoutRect[] expected = InSceneCoordinates(LayoutEngine.Calculate(tree)).ToArray();
        using RustUiLayout layout = NativeLayoutTests.Open();
        UiRect[] actual = new UiRect[input.Count];

        Assert.Equal(UiLayoutStatus.Ok, layout.Layout(input.ToArray(), actual, out uint count));
        Assert.Equal((uint)expected.Length, count);
        for (int i = 0; i < actual.Length; i++)
        {
            Assert.Equal((uint)i, actual[i].NodeIndex);
            AssertClose(expected[i].X, actual[i].X);
            AssertClose(expected[i].Y, actual[i].Y);
            AssertClose(expected[i].Width, actual[i].Width);
            AssertClose(expected[i].Height, actual[i].Height);
        }
    }

    [Fact]
    public void L5AllowsOverflowThatTheRustSubsetExplicitlyRejects()
    {
        FixtureNode fixture = ReadFixture("zero shrink overflows");
        // L5's original children are auto-height. Fix their heights to isolate main-axis overflow.
        fixture = fixture with
        {
            Children = fixture.Children?.Select(child => child with { Style = child.Style with { Height = 1 } })
                .ToArray(),
        };
        List<UiNode> input = [];
        LayoutNode tree = Build(fixture, UiNode.ROOT, input);
        LayoutBox l5 = LayoutEngine.Calculate(tree);
        Assert.True(l5.Children[1].Bounds.Right > l5.Bounds.Right);
        using RustUiLayout layout = NativeLayoutTests.Open();
        UiRect[] actual = new UiRect[input.Count];
        Assert.Equal(UiLayoutStatus.GeometryLimit, layout.Layout(input.ToArray(), actual, out uint count));
        Assert.Equal(0u, count);
        Assert.All(actual, rect => Assert.Equal(default, rect));
    }

    private static FixtureNode ReadFixture(string name)
    {
        using FileStream stream = File.OpenRead(Path.Combine(AppContext.BaseDirectory, "Fixtures", "flex.json"));
        using JsonDocument document = JsonDocument.Parse(stream);
        JsonElement fixture = document.RootElement.EnumerateArray()
            .Single(element => element.GetProperty("name").GetString() == name);
        JsonSerializerOptions options = new()
        {
            PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        };
        return fixture.GetProperty("tree").Deserialize<FixtureNode>(options)
            ?? throw new JsonException($"Missing tree for L5 fixture '{name}'.");
    }

    // Test wiring only: feed the same fixture into two independent implementations.
    private static LayoutNode Build(FixtureNode fixture, uint parent, List<UiNode> input)
    {
        FixtureStyle style = fixture.Style;
        Assert.True(style.Direction is "row" or "column");
        Assert.True(style.BoxSizing == "border-box" || (style.BoxSizing == "content-box" && style.Padding == 0));
        bool row = style.Direction == "row";
        uint index = (uint)input.Count;
        input.Add(new UiNode(parent, row ? UiDirection.Row : UiDirection.Column, style.Width, style.Height,
            style.Padding, row ? style.ColumnGap : style.RowGap));
        LayoutStyle l5 = new()
        {
            Width = Length.Points(style.Width),
            Height = Length.Points(style.Height),
            Padding = EdgeLengths.All(Length.Points(style.Padding)),
            ColumnGap = Length.Points(style.ColumnGap),
            RowGap = Length.Points(style.RowGap),
            Direction = row ? FlexDirection.Row : FlexDirection.Column,
            BoxSizing = style.BoxSizing == "border-box" ? BoxSizing.BorderBox : BoxSizing.ContentBox,
            Shrink = style.Shrink,
        };
        return new LayoutNode(l5, fixture.Children?.Select(child => Build(child, index, input)), id: fixture.Id);
    }

    private static IEnumerable<LayoutRect> InSceneCoordinates(LayoutBox box, double x = 0, double y = 0)
    {
        LayoutRect rect = box.Bounds with { X = x + box.Bounds.X, Y = y + box.Bounds.Y };
        yield return rect;
        foreach (LayoutBox child in box.Children)
        {
            foreach (LayoutRect descendant in InSceneCoordinates(child, rect.X, rect.Y))
            {
                yield return descendant;
            }
        }
    }

    private static void AssertClose(double expected, double actual) =>
        Assert.InRange(Math.Abs(expected - actual), 0, ORACLE_TOLERANCE);

    private sealed record FixtureNode(string Id, FixtureStyle Style, FixtureNode[]? Children = null);

    private sealed record FixtureStyle(double Width, double Height, string Direction = "row", double Padding = 0,
        double ColumnGap = 0, double RowGap = 0, string BoxSizing = "content-box", double Shrink = 1);
}
