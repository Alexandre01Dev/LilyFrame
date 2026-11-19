using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Xml.Linq;
using LillyFrame.Layout;
using NativePaintScene;
using PaintProgram = NativePaintScene.Program;

namespace LillyFrame.Tests;

public sealed class NativePaintSceneTests
{
    private const string EXPECTED_JSON =
        """{"format":"lilly-paint-rects","version":1,"width":640,"height":480,"rectangles":[""" +
        """{"x":0,"y":0,"width":640,"height":480,"rgba":"#F5F5F5FF"},""" +
        """{"x":24,"y":24,"width":592,"height":72,"rgba":"#2457A7FF"},""" +
        """{"x":24,"y":112,"width":592,"height":344,"rgba":"#2E7D3280"},""" +
        """{"x":40,"y":128,"width":160.5,"height":96.25,"rgba":"#EF6C00FF"}]}""";

    [Fact]
    public void RealLayoutProducesExpectedGeometryAndAccumulatesParentBorderBoxOffsets()
    {
        LayoutNode tree = PaintScene.CreateTree();
        LayoutBox layout = LayoutEngine.Calculate(tree, new LayoutConstraints(640, 480));

        Assert.Equal(new LayoutRect(0, 0, 640, 480), layout.Bounds);
        Assert.Equal(new LayoutRect(24, 24, 592, 72), layout.Children[0].Bounds);
        Assert.Equal(new LayoutRect(24, 112, 592, 344), layout.Children[1].Bounds);
        Assert.Equal(new LayoutRect(16, 16, 160.5, 96.25), layout.Children[1].Children[0].Bounds);
        Assert.Equal(new[]
        {
            new PaintScene.Rectangle(0, 0, 640, 480, "#F5F5F5FF"),
            new PaintScene.Rectangle(24, 24, 592, 72, "#2457A7FF"),
            new PaintScene.Rectangle(24, 112, 592, 344, "#2E7D3280"),
            new PaintScene.Rectangle(40, 128, 160.5, 96.25, "#EF6C00FF")
        }, PaintScene.CollectRectangles(tree, layout));
        Assert.Equal(new[] { "background", "header", "body", "inset" },
            Flatten(tree).Select(node => node.Id));
        Assert.All(Flatten(tree).SelectMany(node => new[] { node.Style.Width, node.Style.Height }), length =>
            Assert.NotEqual(LengthUnit.Percent, length.Unit));
    }

    [Fact]
    public void JsonIsByteDeterministicAndInvariantUnderNonEnglishCulture()
    {
        CultureInfo previous = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
            byte[] first = PaintScene.CreateJson();
            Assert.Equal(Encoding.UTF8.GetBytes(EXPECTED_JSON), first);
            Assert.Equal(first, PaintScene.CreateJson());
            Assert.True(first.Length <= PaintScene.MAX_JSON_BYTES);
            Assert.False(first.AsSpan().StartsWith(Encoding.UTF8.Preamble));
        }
        finally
        {
            CultureInfo.CurrentCulture = previous;
        }
    }

    [Fact]
    public void WireHasExactlyVersionOneFieldsAndOnlyOrderedRectangleOperations()
    {
        using JsonDocument document = JsonDocument.Parse(PaintScene.CreateJson());
        JsonElement root = document.RootElement;
        Assert.Equal(new[] { "format", "version", "width", "height", "rectangles" },
            root.EnumerateObject().Select(property => property.Name));
        Assert.Equal("lilly-paint-rects", root.GetProperty("format").GetString());
        Assert.Equal("1", root.GetProperty("version").GetRawText());
        Assert.Equal(640, root.GetProperty("width").GetDouble());
        Assert.Equal(480, root.GetProperty("height").GetDouble());
        JsonElement[] rectangles = root.GetProperty("rectangles").EnumerateArray().ToArray();
        Assert.Equal(4, rectangles.Length);
        Assert.InRange(rectangles.Length, 0, PaintScene.MAX_RECTANGLES);
        foreach (JsonElement rectangle in rectangles)
        {
            Assert.Equal(new[] { "x", "y", "width", "height", "rgba" },
                rectangle.EnumerateObject().Select(property => property.Name));
            foreach (string field in new[] { "x", "y", "width", "height" })
            {
                Assert.Equal(JsonValueKind.Number, rectangle.GetProperty(field).ValueKind);
                Assert.True(double.IsFinite(rectangle.GetProperty(field).GetDouble()));
            }
            Assert.Matches("^#[0-9A-F]{8}$", rectangle.GetProperty("rgba").GetString());
        }
        // RGB bytes are not premultiplied by 0x80 alpha, and no alpha-bearing operation is discarded.
        Assert.Equal("#2E7D3280", rectangles[2].GetProperty("rgba").GetString());
        Assert.Equal(EXPECTED_JSON, root.GetRawText());
    }

    [Theory]
    [InlineData("#12345600")]
    [InlineData("#FFFFFF01")]
    [InlineData("#2E7D3280")]
    [InlineData("#000000FF")]
    public void ColorSubsetAcceptsAllAlphaBytesIncludingTransparentWithoutNormalizingRgb(string rgba)
    {
        PaintScene.Rectangle rectangle = new(0, 0, 1, 1, rgba);
        PaintScene.ValidateRectangle(rectangle);
        Assert.Equal(rgba, rectangle.Rgba);
    }

    [Theory]
    [InlineData("#aabbccFF")]
    [InlineData("#AABBCCff")]
    [InlineData("#AABBCC")]
    [InlineData("#1234567G")]
    [InlineData("red")]
    [InlineData(" #12345678")]
    [InlineData("")]
    [InlineData(null)]
    public void RejectsUnsupportedColorSyntax(string? rgba) => Assert.Throws<InvalidOperationException>(() =>
        PaintScene.ValidateRectangle(new PaintScene.Rectangle(0, 0, 1, 1, rgba!))); // Deliberate invalid test input.

    [Fact]
    public void ContractAcceptsInclusiveCoordinateLimitsAndPositiveFractionalDimensions()
    {
        PaintScene.ValidateRectangle(new PaintScene.Rectangle(-16384, 16384, 0.125, 16384, "#12345600"));
        PaintScene.ValidateRectangle(new PaintScene.Rectangle(16384, -16384, 16384, 0.25, "#FFFFFFFF"));
        PaintScene.ValidateDimension(0.125); // Same scalar check is used for viewport and rectangle dimensions.
        PaintScene.ValidateDimension(16384);
    }

    [Theory]
    [InlineData(0)]
    [InlineData(-1)]
    [InlineData(16384.001)]
    [InlineData(double.NaN)]
    [InlineData(double.PositiveInfinity)]
    [InlineData(double.NegativeInfinity)]
    public void RejectsUnsupportedDimensions(double value)
    {
        Assert.Throws<InvalidOperationException>(() => PaintScene.ValidateDimension(value));
        Assert.Throws<InvalidOperationException>(() => PaintScene.ValidateRectangle(
            new PaintScene.Rectangle(0, 0, value, 1, "#FFFFFFFF")));
        Assert.Throws<InvalidOperationException>(() => PaintScene.ValidateRectangle(
            new PaintScene.Rectangle(0, 0, 1, value, "#FFFFFFFF")));
    }

    [Theory]
    [InlineData(-16384.001)]
    [InlineData(16384.001)]
    [InlineData(double.NaN)]
    [InlineData(double.PositiveInfinity)]
    [InlineData(double.NegativeInfinity)]
    public void RejectsUnsupportedCoordinates(double value)
    {
        Assert.Throws<InvalidOperationException>(() => PaintScene.ValidateRectangle(
            new PaintScene.Rectangle(value, 0, 1, 1, "#FFFFFFFF")));
        Assert.Throws<InvalidOperationException>(() => PaintScene.ValidateRectangle(
            new PaintScene.Rectangle(0, value, 1, 1, "#FFFFFFFF")));
    }

    [Fact]
    public void RejectsUnknownMissingDuplicateOrReorderedSceneNodes()
    {
        LayoutNode tree = PaintScene.CreateTree();
        LayoutNode header = tree.Children[0];
        LayoutNode body = tree.Children[1];
        LayoutNode[] invalidTrees =
        [
            Clone(tree, id: "unknown"),
            Clone(tree, children: []),
            Clone(tree, children: [header, body, new LayoutNode(id: "unknown")]),
            Clone(tree, children: [header, header]),
            Clone(tree, children: [body, header]),
            Clone(tree, children: [Clone(header, id: "body"), body]),
            Clone(tree, children: [header, Clone(body, children: [new LayoutNode(id: "unknown")])])
        ];
        Assert.All(invalidTrees, invalid =>
            Assert.Throws<InvalidOperationException>(() => PaintScene.CreateJson(invalid)));
    }

    [Fact]
    public void RejectsUnpaintableStylesAndMeasuredContentInsteadOfApproximating()
    {
        LayoutNode tree = PaintScene.CreateTree();
        LayoutStyle[] unsupported =
        [
            tree.Style with { Overflow = Overflow.Clip },
            tree.Style with { Overflow = Overflow.Hidden },
            tree.Style with { Border = Edges.All(1) },
            tree.Style with { Display = Display.None },
            tree.Style with { Order = 1 },
            tree.Style with { Width = Length.Percent(100) },
            tree.Style with { Direction = FlexDirection.ColumnReverse }
        ];
        Assert.All(unsupported, style => Assert.Throws<InvalidOperationException>(() =>
            PaintScene.CreateJson(Clone(tree, style: style))));
        LayoutNode header = tree.Children[0];
        LayoutNode measuredHeader = new(header.Style, measurer: new UnsupportedMeasurer(), id: header.Id);
        Assert.Throws<InvalidOperationException>(() =>
            PaintScene.CreateJson(Clone(tree, children: [measuredHeader, tree.Children[1]])));
    }

    [Fact]
    public void RejectsLayoutFromAnotherTreeAndInvalidViewportBounds()
    {
        LayoutNode tree = PaintScene.CreateTree();
        LayoutBox otherLayout = LayoutEngine.Calculate(PaintScene.CreateTree());
        Assert.Throws<InvalidOperationException>(() => PaintScene.CollectRectangles(tree, otherLayout));
        LayoutBox layout = LayoutEngine.Calculate(tree);
        foreach (LayoutRect bounds in new[]
                 {
                     new LayoutRect(1, 0, 640, 480), new LayoutRect(0, 0, 641, 480),
                     new LayoutRect(0, 0, double.NaN, 480), new LayoutRect(double.PositiveInfinity, 0, 640, 480)
                 })
        {
            Assert.Throws<InvalidOperationException>(() =>
                PaintScene.CollectRectangles(tree, layout with { Bounds = bounds }));
        }
    }

    [Fact]
    public void WritesExactJsonToOnlyTheExplicitNewFile()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        StringWriter error = new StringWriter();
        Assert.Equal(0, PaintProgram.Run([temp.Target], new StringWriter(), error));
        Assert.Equal("", error.ToString());
        Assert.Equal(Encoding.UTF8.GetBytes(EXPECTED_JSON), File.ReadAllBytes(temp.Target));
        Assert.Equal(new[] { temp.Target }, Directory.GetFileSystemEntries(temp.Path));
    }

    [Fact]
    public void RejectsMissingExtraAndForceArgumentsWithoutWriting()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string[][] invalid = [[], [""], [" "], ["--force"], [temp.Target, "--force"], [temp.Target, "extra"]];
        foreach (string[] args in invalid)
        {
            StringWriter error = new StringWriter();
            Assert.Equal(2, PaintProgram.Run(args, new StringWriter(), error));
            Assert.Contains("Usage:", error.ToString(), StringComparison.Ordinal);
        }
        Assert.Empty(Directory.GetFileSystemEntries(temp.Path));
    }

    [Fact]
    public void RejectsUnsafePathsWithoutCreatingDirectoriesOrFiles()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string missingDirectory = System.IO.Path.Combine(temp.Path, "missing");
        string[] paths =
        [
            "scene.json", "\0", temp.Path, temp.Target + ".txt",
            System.IO.Path.Combine(temp.Path, "..", "scene.json"),
            System.IO.Path.Combine(temp.Path, ".", "scene.json"),
            System.IO.Path.Combine(missingDirectory, "scene.json"),
            System.IO.Path.Combine(System.IO.Path.GetTempPath(), "scene.json"),
            System.IO.Path.Combine(System.IO.Path.GetPathRoot(temp.Path) ?? "/", "scene.json"),
            System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "scene.json")
        ];
        foreach (string path in paths)
        {
            StringWriter error = new StringWriter();
            Assert.Equal(1, PaintProgram.Run([path], new StringWriter(), error));
            Assert.NotEmpty(error.ToString());
        }
        Assert.False(Directory.Exists(missingDirectory));
        Assert.Empty(Directory.GetFileSystemEntries(temp.Path));
    }

    [Theory]
    [InlineData("scene.json", false)]
    [InlineData(".keep", false)]
    [InlineData("folder", true)]
    public void RejectsAnyPreexistingEntryWithoutOverwriteOrDeletion(string name, bool directory)
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        string entry = System.IO.Path.Combine(temp.Path, name);
        if (directory)
        {
            Directory.CreateDirectory(entry);
        }
        else
        {
            File.WriteAllText(entry, "keep");
        }
        Assert.Equal(1, PaintProgram.Run([temp.Target], new StringWriter(), new StringWriter()));
        Assert.Single(Directory.GetFileSystemEntries(temp.Path));
        Assert.True(directory ? Directory.Exists(entry) : File.ReadAllText(entry) == "keep");
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void RejectsExistingAndDanglingTargetSymlinksWithoutFollowingOrDeleting(bool dangling)
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        using TemporaryDirectory destination = new TemporaryDirectory();
        if (!dangling)
        {
            File.WriteAllText(destination.Target, "keep");
        }
        File.CreateSymbolicLink(temp.Target, destination.Target);
        Assert.Equal(1, PaintProgram.Run([temp.Target], new StringWriter(), new StringWriter()));
        Assert.Equal(destination.Target, new FileInfo(temp.Target).LinkTarget);
        Assert.True(dangling ? !File.Exists(destination.Target) : File.ReadAllText(destination.Target) == "keep");
    }

    [Fact]
    public void RejectsSymlinkDirectoryWithoutWritingThroughIt()
    {
        using TemporaryDirectory destination = new TemporaryDirectory();
        string link = destination.Path + "-link";
        try
        {
            Directory.CreateSymbolicLink(link, destination.Path);
            string target = System.IO.Path.Combine(link, "scene.json");
            Assert.Equal(1, PaintProgram.Run([target], new StringWriter(), new StringWriter()));
            Assert.Empty(Directory.GetFileSystemEntries(destination.Path));
            Assert.Equal(destination.Path, new DirectoryInfo(link).LinkTarget);
        }
        finally
        {
            Directory.Delete(link); // Test-owned link only; the producer never deletes anything.
        }
    }

    [Theory]
    [InlineData(false, false)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public void ConcurrentTargetOrSymlinkIsNotOverwrittenOrRemoved(bool symlink, bool dangling)
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        using TemporaryDirectory destination = new TemporaryDirectory();
        if (!dangling)
        {
            File.WriteAllText(destination.Target, "destination contents");
        }
        PaintProgram.WriteHooks hooks = new(BeforeFileCreated: path =>
        {
            if (symlink)
            {
                File.CreateSymbolicLink(path, destination.Target);
            }
            else
            {
                File.WriteAllText(path, "concurrent contents");
            }
        });
        Assert.Equal(1, PaintProgram.Run([temp.Target], new StringWriter(), new StringWriter(), hooks));
        Assert.True(dangling ? !File.Exists(destination.Target) :
            File.ReadAllText(destination.Target) == "destination contents");
        if (symlink)
        {
            Assert.Equal(destination.Target, new FileInfo(temp.Target).LinkTarget);
        }
        else
        {
            Assert.Equal("concurrent contents", File.ReadAllText(temp.Target));
        }
    }

    [Fact]
    public void WriteErrorPreservesPartialFileAndRequiresFreshDirectoryForRetry()
    {
        using TemporaryDirectory temp = new TemporaryDirectory();
        PaintProgram.WriteHooks hooks = new(AfterFileCreated: stream =>
        {
            stream.Write("partial"u8);
            throw new IOException("injected write failure");
        });
        StringWriter error = new StringWriter();
        Assert.Equal(1, PaintProgram.Run([temp.Target], new StringWriter(), error, hooks));
        Assert.Equal("partial", File.ReadAllText(temp.Target));
        Assert.Contains("injected write failure", error.ToString(), StringComparison.Ordinal);
        Assert.Contains("Partial output may remain; no files were removed.", error.ToString(),
            StringComparison.Ordinal);
        Assert.Equal(1, PaintProgram.Run([temp.Target], new StringWriter(), new StringWriter()));
        Assert.Equal("partial", File.ReadAllText(temp.Target));
    }

    [Fact]
    public void ExampleProjectDependsOnlyOnLayoutWithoutPackagesOrRenderingLibraries()
    {
        DirectoryInfo? root = new DirectoryInfo(AppContext.BaseDirectory);
        while (root is not null && !File.Exists(System.IO.Path.Combine(root.FullName, "LillyFrame.sln")))
        {
            root = root.Parent;
        }
        Assert.NotNull(root);
        XDocument project = XDocument.Load(System.IO.Path.Combine(root.FullName,
            "examples/NativePaintScene/NativePaintScene.csproj"));
        Assert.Empty(project.Descendants("PackageReference"));
        Assert.Equal("../../src/LillyFrame.Layout/LillyFrame.Layout.csproj",
            (string?)Assert.Single(project.Descendants("ProjectReference")).Attribute("Include"));
        Assert.DoesNotContain(typeof(PaintProgram).Assembly.GetReferencedAssemblies(), reference =>
            reference.Name?.Contains("Skia", StringComparison.OrdinalIgnoreCase) == true ||
            reference.Name?.Contains("FrogEngine", StringComparison.OrdinalIgnoreCase) == true);
    }

    private static LayoutNode Clone(LayoutNode node, LayoutStyle? style = null,
        LayoutNode[]? children = null, string? id = null) =>
        new(style ?? node.Style, children ?? node.Children, node.Measurer, id ?? node.Id);

    private static IEnumerable<LayoutNode> Flatten(LayoutNode node) =>
        new[] { node }.Concat(node.Children.SelectMany(Flatten));

    private sealed class UnsupportedMeasurer : IContentMeasurer
    {
        public LayoutSize Measure(MeasureRequest request) => throw new InvalidOperationException("Must not measure.");
    }

    private sealed class TemporaryDirectory : IDisposable
    {
        public string Path { get; } = Directory.CreateTempSubdirectory("lilly-native-paint-").FullName;
        public string Target => System.IO.Path.Combine(Path, "scene.json");
        public void Dispose() => Directory.Delete(Path, recursive: true); // Test-owned fixtures only.
    }
}
