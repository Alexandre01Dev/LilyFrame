using System.Text;
using System.Text.Json;

using RustPaintScene;

namespace LillyFrame.UI.Interop.Tests;

public sealed class RustPaintSceneTests
{
    [Fact]
    public void ActualRustBatchProducesExactSchemaGeometryColorsAndPainterOrder()
    {
        // The script supplies the real library; its absence is an error, never a skipped test.
        string path = Environment.GetEnvironmentVariable("LILLYFRAME_RUST_UI_LIBRARY")
            ?? throw new InvalidOperationException("Run scripts/test-rust-ui.sh to provide the real Rust library.");
        byte[] bytes = SceneProducer.Create(path);
        Assert.InRange(bytes.Length, 1, 1024 * 1024);
        using Scratch scratch = new();
        string output = Path.Combine(scratch.Directory, "scene.json");
        SceneFile.WriteNew(output, bytes);
        Assert.Equal(bytes, File.ReadAllBytes(output));
        using JsonDocument document = JsonDocument.Parse(bytes);
        JsonElement root = document.RootElement;
        AssertFields(root, "format", "version", "width", "height", "rectangles");
        Assert.Equal("lilly-paint-rects", root.GetProperty("format").GetString());
        Assert.Equal(1, root.GetProperty("version").GetInt32());
        Assert.Equal(640, root.GetProperty("width").GetInt32());
        Assert.Equal(480, root.GetProperty("height").GetInt32());
        (double X, double Y, double Width, double Height, string Color)[] expected =
        [
            (0, 0, 640, 480, "#F5F5F5FF"),
            (20, 20, 600, 60, "#243447FF"),
            (30.5, 30.5, 170, 39, "#56C4A5FF"),
            (208.5, 30.5, 400, 39, "#7797C080"),
            (20, 92, 600, 300, "#DCE7F0FF"),
            (32.25, 104.25, 220, 275.5, "#385A7CFF"),
            (42.25, 114.25, 200, 60, "#F0B35AFF"),
            (42.25, 184.25, 200, 180, "#70D0B480"),
            (262.25, 104.25, 345.5, 275.5, "#FFFFFFFF"),
            (274.25, 116.25, 321.5, 80, "#C56C73FF"),
            (274.25, 206.25, 321.5, 150, "#6B83D080"),
            (20, 404, 600, 50, "#293A4BFF"),
        ];
        JsonElement array = root.GetProperty("rectangles");
        Assert.Equal(JsonValueKind.Array, array.ValueKind);
        Assert.Equal(expected.Length, array.GetArrayLength());
        for (int i = 0; i < expected.Length; i++)
        {
            JsonElement rect = array[i];
            AssertFields(rect, "x", "y", "width", "height", "rgba");
            Assert.Equal(expected[i].X, rect.GetProperty("x").GetDouble());
            Assert.Equal(expected[i].Y, rect.GetProperty("y").GetDouble());
            Assert.Equal(expected[i].Width, rect.GetProperty("width").GetDouble());
            Assert.Equal(expected[i].Height, rect.GetProperty("height").GetDouble());
            Assert.Equal(expected[i].Color, rect.GetProperty("rgba").GetString());
        }
    }

    [Fact]
    public void CommandRejectsOptionsAndExtrasAndWritesOnceWithActualLibrary()
    {
        using Scratch scratch = new();
        string path = Path.Combine(scratch.Directory, "scene.json");
        string library = Environment.GetEnvironmentVariable("LILLYFRAME_RUST_UI_LIBRARY")
            ?? throw new InvalidOperationException("Run scripts/test-rust-ui.sh to provide the real Rust library.");
        using StringWriter output = new();
        using StringWriter error = new();
        Assert.Equal(2, SceneCommand.Run([], output, error));
        Assert.Equal(2, SceneCommand.Run(["--option", path], output, error));
        Assert.Equal(2, SceneCommand.Run([library, path, "extra"], output, error));
        Assert.Equal(1, SceneCommand.Run(["relative.dylib", path], output, error));
        Assert.False(File.Exists(path));
        Assert.Equal(0, SceneCommand.Run([library, path], output, error));
        Assert.Contains("one Rust layout batch", output.ToString(), StringComparison.Ordinal);
        byte[] first = File.ReadAllBytes(path);
        Assert.Equal(1, SceneCommand.Run([library, path], output, error));
        Assert.Equal(first, File.ReadAllBytes(path));
    }

    [Fact]
    public void ProducerRequiresAnAbsoluteRealLibrary()
    {
        Assert.Throws<ArgumentException>(() => SceneProducer.Create("relative.dylib"));
        Assert.Throws<DllNotFoundException>(() => SceneProducer.Create("/no-such-lillyframe-library.dylib"));
    }

    [Fact]
    public void SerializerRejectsInvalidNoopOutOfRangeNonFloatAndUnorderedOutput()
    {
        UiRect root = new(0, 0, 640, 480, 0xF5F5F5FF, 0);
        Assert.Throws<InvalidDataException>(() => SceneProducer.Serialize([]));
        Assert.Throws<InvalidDataException>(() => SceneProducer.Serialize([new(0, 0, 1, 1, 0xFF, 0)]));
        UiRect[] bad =
        [
            new(double.NaN, 0, 1, 1, 0xFF, 1),
            new(double.PositiveInfinity, 0, 1, 1, 0xFF, 1),
            new(16385, 0, 1, 1, 0xFF, 1),
            new(-1, 0, 1, 1, 0xFF, 1),
            new(0, 0, 0, 1, 0xFF, 1),
            new(0, 0, -1, 1, 0xFF, 1),
            new(0, 0, 1, 16385, 0xFF, 1),
            new(639, 0, 2, 1, 0xFF, 1),
            new(0, 0, 1, 1, 0xAABBCC00, 1),
            new(0, 0, 1, 1, 0xFF, 2),
            new(0.1, 0, 1, 1, 0xFF, 1),
        ];
        foreach (UiRect invalid in bad)
        {
            Assert.Throws<InvalidDataException>(() => SceneProducer.Serialize([root, invalid]));
        }
        UiRect[] tooMany = new UiRect[10001];
        tooMany[0] = root;
        Assert.Throws<InvalidDataException>(() => SceneProducer.Serialize(tooMany));
    }

    [Fact]
    public void OutputRequiresNewFileInEmptyPrivateDirectoryAndDoesNotOverwrite()
    {
        using Scratch scratch = new();
        string path = Path.Combine(scratch.Directory, "scene.json");
        Assert.Throws<ArgumentException>(() => SceneFile.ValidateDestination("relative.json"));
        Assert.Throws<ArgumentException>(() => SceneFile.ValidateDestination(Path.Combine(scratch.Directory, ".", "x")));
        Assert.Throws<IOException>(() => SceneFile.ValidateDestination(Path.Combine(scratch.Directory, "missing", "x")));
        Assert.Throws<InvalidDataException>(() => SceneFile.WriteNew(path, []));
        Assert.False(File.Exists(path));
        SceneFile.WriteNew(path, Encoding.UTF8.GetBytes("first"));
        Assert.Throws<IOException>(() => SceneFile.WriteNew(path, Encoding.UTF8.GetBytes("second")));
        Assert.Equal("first", File.ReadAllText(path));
        Assert.Throws<IOException>(() => SceneFile.WriteNew(Path.Combine(scratch.Directory, "other"), [1]));
        Assert.False(File.Exists(Path.Combine(scratch.Directory, "other")));
    }

    [Fact]
    public void RejectsDirectDirectoryAndDestinationSymlinksWithoutTouchingTargets()
    {
        using Scratch scratch = new();
        string target = Path.Combine(scratch.Directory, "target");
        File.WriteAllText(target, "keep");
        string link = Path.Combine(scratch.Directory, "scene.json");
        File.CreateSymbolicLink(link, target);
        Assert.Throws<IOException>(() => SceneFile.WriteNew(link, [1]));
        Assert.Equal("keep", File.ReadAllText(target));
        using Scratch other = new();
        string dirLink = Path.Combine(scratch.Directory, "dirlink");
        System.IO.Directory.CreateSymbolicLink(dirLink, other.Directory);
        Assert.Throws<IOException>(() => SceneFile.WriteNew(Path.Combine(dirLink, "out"), [1]));
        Assert.Empty(System.IO.Directory.EnumerateFileSystemEntries(other.Directory));
    }

    [Fact]
    public void SymlinkAppearingAfterValidationCannotOverwriteItsTarget()
    {
        using Scratch output = new();
        using Scratch other = new();
        string target = Path.Combine(other.Directory, "keep");
        File.WriteAllText(target, "original");
        string link = Path.Combine(output.Directory, "scene.json");
        Assert.Throws<IOException>(() => SceneFile.WriteNew(link, [1], () => File.CreateSymbolicLink(link, target)));
        Assert.Equal("original", File.ReadAllText(target));
        Assert.NotNull(new FileInfo(link).LinkTarget);
    }

    [Fact]
    public void RejectsInsecureDirectoryPermissionsBeforeCreatingOutput()
    {
        using Scratch scratch = new();
        string path = Path.Combine(scratch.Directory, "out");
        if (OperatingSystem.IsWindows())
        {
            Assert.Throws<PlatformNotSupportedException>(() => SceneFile.ValidateDestination(path));
            return;
        }
        File.SetUnixFileMode(scratch.Directory, UnixFileMode.UserRead | UnixFileMode.UserWrite |
            UnixFileMode.UserExecute | UnixFileMode.GroupRead);
        Assert.Throws<IOException>(() => SceneFile.WriteNew(path, [1]));
        Assert.False(File.Exists(path));
    }

    [Fact]
    public async Task CompetingCreatesNeverOverwriteTheWinner()
    {
        using Scratch scratch = new();
        string path = Path.Combine(scratch.Directory, "scene.json");
        Task<bool>[] writers = Enumerable.Range(0, 2).Select(i => Task.Run(() =>
        {
            try
            {
                SceneFile.WriteNew(path, Encoding.UTF8.GetBytes($"writer{i}"));
                return true;
            }
            catch (IOException)
            {
                return false;
            }
        })).ToArray();
        bool[] results = await Task.WhenAll(writers);
        Assert.Single(results, result => result);
        Assert.Equal(results[0] ? "writer0" : "writer1", File.ReadAllText(path));
    }

    private static void AssertFields(JsonElement element, params string[] fields)
    {
        Assert.Equal(JsonValueKind.Object, element.ValueKind);
        Assert.Equal(fields.Order(StringComparer.Ordinal),
            element.EnumerateObject().Select(property => property.Name).Order(StringComparer.Ordinal));
    }

    private sealed class Scratch : IDisposable
    {
        public string Directory { get; } = Path.Combine(Path.GetTempPath(), "lilly-paint-test-" + Guid.NewGuid());

        public Scratch()
        {
            if (OperatingSystem.IsWindows())
            {
                System.IO.Directory.CreateDirectory(Directory);
            }
            else
            {
                System.IO.Directory.CreateDirectory(Directory, UnixFileMode.UserRead | UnixFileMode.UserWrite |
                    UnixFileMode.UserExecute);
            }
        }

        public void Dispose() => System.IO.Directory.Delete(Directory, recursive: true);
    }
}
