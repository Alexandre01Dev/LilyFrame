using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace LillyFrame.UI.Interop.Tests;

[Collection(NativeLifetimeCollection.NAME)]
public sealed class RustUiContextTests
{
    private static readonly UiRect SENTINEL = new(-1, -2, -3, -4, 0xabcdef01, uint.MaxValue);
    private static string Library => Environment.GetEnvironmentVariable("LILLYFRAME_RUST_UI_LIBRARY")
        ?? throw new InvalidOperationException("Run scripts/test-rust-ui.sh.");
    private static string FixtureDirectory => Environment.GetEnvironmentVariable("LILLYFRAME_RUST_UI_FIXTURE_DIR")
        ?? throw new InvalidOperationException("Run scripts/test-rust-ui.sh.");

    [Fact]
    public void ParityGrowthInvalidCapacityAndReusedOutput()
    {
        using RustUiLayout stateless = new(Library);
        using RustUiContext context = new(Library, 1);
        Assert.Equal(1u, context.AbiVersion);
        foreach (int size in new[] { 1, 100, 1000, 1 })
        {
            UiNode[] nodes = Row(size);
            UiRect[] expected = new UiRect[size + 1];
            UiRect[] actual = new UiRect[size + 1];
            for (int iteration = 0; iteration < 3; iteration++)
            {
                Array.Fill(expected, SENTINEL);
                Array.Fill(actual, SENTINEL);
                Assert.Equal(stateless.Layout(nodes, expected, out uint a), context.Layout(nodes, actual, out uint b));
                Assert.Equal(a, b);
                Assert.Equal(expected, actual);
                Assert.Equal(SENTINEL, actual[^1]);
            }
            Array.Fill(actual, SENTINEL);
            Assert.Equal(UiLayoutStatus.BufferTooSmall, context.Layout(nodes, actual.AsSpan(0, size - 1), out uint required));
            Assert.Equal((uint)size, required);
            Assert.All(actual, r => Assert.Equal(SENTINEL, r));
            nodes[^1] = new UiNode(size == 1 ? UiNode.ROOT : 0, UiDirection.Row, double.NaN, 1);
            Assert.Equal(UiLayoutStatus.InvalidNode, context.Layout(nodes, actual, out uint zero));
            Assert.Equal(0u, zero);
            Assert.All(actual, r => Assert.Equal(SENTINEL, r));
            Assert.Equal(UiLayoutStatus.Ok, context.Layout(Row(size), actual, out _));
        }
        UiNode[] nested = [new(UiNode.ROOT, UiDirection.Row, 20, 20, 1, 1, 0x12345678),
            new(0, UiDirection.Column, 10, 10, 1, 1, 0xdeadbeef),
            new(1, UiDirection.Row, 2, 2, rgba: 0xff00cc77), new(1, UiDirection.Row, 2, 3)];
        UiRect[] left = new UiRect[4];
        UiRect[] right = new UiRect[4];
        Assert.Equal(UiLayoutStatus.Ok, stateless.Layout(nested, left, out _));
        Assert.Equal(UiLayoutStatus.Ok, context.Layout(nested, right, out _));
        Assert.Equal(left, right);
        nested[3] = new UiNode(3, UiDirection.Row, 2, 3);
        Assert.Equal(UiLayoutStatus.InvalidTree, context.Layout(nested, right, out _));
        Assert.Equal(left, right);
    }

    [Fact]
    public void AliasedViewsAndCountAreRejectedWithoutWrites()
    {
        using RustUiContext context = new(Library);
        byte[] shared = new byte[128];
        MemoryMarshal.Cast<byte, UiNode>(shared.AsSpan(0, 48))[0] = Row(1)[0];
        byte[] before = (byte[])shared.Clone();
        uint count = 50;
        Assert.Throws<ArgumentException>(() => context.Layout(MemoryMarshal.Cast<byte, UiNode>(shared.AsSpan(0, 48)),
            MemoryMarshal.Cast<byte, UiRect>(shared.AsSpan(40, 40)), out count));
        Assert.Equal(50u, count);
        Assert.Equal(before, shared);
        UiNode[] nodes = Row(1);
        UiRect[] rects = [SENTINEL];
        foreach (bool input in new[] { true, false })
        {
            Assert.Throws<ArgumentException>(() =>
            {
                Span<uint> words = input ? MemoryMarshal.Cast<UiNode, uint>(nodes.AsSpan())
                    : MemoryMarshal.Cast<UiRect, uint>(rects.AsSpan());
                context.Layout(nodes, rects, out words[0]);
            });
        }
        Assert.Equal(SENTINEL, rects[0]);
        Assert.Equal(Row(1)[0], nodes[0]);
    }

    [Fact]
    public void EmptyAndMisalignedBuffersReturnErrorsWithoutOutputWrites()
    {
        using RustUiContext context = new(Library);
        UiRect[] output = [SENTINEL];
        Assert.Equal(UiLayoutStatus.InvalidCount, context.Layout(ReadOnlySpan<UiNode>.Empty, output, out uint count));
        Assert.Equal(0u, count);
        Assert.Equal(UiLayoutStatus.BufferTooSmall, context.Layout(Row(1), Span<UiRect>.Empty, out count));
        Assert.Equal(1u, count);
        Span<ulong> words = stackalloc ulong[7];
        Span<UiNode> misaligned = MemoryMarshal.Cast<byte, UiNode>(MemoryMarshal.AsBytes(words).Slice(1, 48));
        Assert.Equal(UiLayoutStatus.InvalidArgument, context.Layout(misaligned, output, out count));
        Assert.Equal(0u, count);
        Assert.Equal(SENTINEL, output[0]);
        Assert.Throws<ArgumentOutOfRangeException>(() => new RustUiContext(Library, 10001));
        Assert.Throws<ArgumentException>(() => new RustUiContext("relative/path"));
    }

    [Fact]
    public async Task DisposeRacingCallsAndIndependentContexts()
    {
        using RustUiContext context = new(Library);
        using RustUiContext other = new(Library);
        UiNode[] nodes = Row(1000);
        TaskCompletionSource start = new(TaskCreationOptions.RunContinuationsAsynchronously);
        Task[] workers = Enumerable.Range(0, 4).Select(async worker =>
        {
            UiRect[] output = new UiRect[nodes.Length];
            await start.Task;
            for (int i = 0; i < 50; i++)
            {
                Array.Fill(output, SENTINEL);
                try
                {
                    Assert.Equal(UiLayoutStatus.Ok, context.Layout(nodes, output, out uint count));
                    Assert.Equal((uint)nodes.Length, count);
                }
                catch (ObjectDisposedException)
                {
                    Assert.All(output, r => Assert.Equal(SENTINEL, r));
                    break;
                }
                Assert.Equal(UiLayoutStatus.Ok, other.Layout(nodes, output, out _));
            }
        }).ToArray();
        Task disposer = Task.Run(async () => { await start.Task; context.Dispose(); context.Dispose(); });
        start.SetResult();
        await Task.WhenAll(workers.Append(disposer));
        Assert.Throws<ObjectDisposedException>(() => context.Layout(nodes, new UiRect[nodes.Length], out _));
    }

    [Fact]
    public async Task ManagedCountRemainsCorrectDuringCompactingCollections()
    {
        using RustUiContext context = new(Library);
        UiNode[] nodes = Row(1000);
        UiRect[] output = new UiRect[nodes.Length];
        uint[] count = [99];
        TaskCompletionSource start = new(TaskCreationOptions.RunContinuationsAsynchronously);
        Task calls = Task.Run(async () =>
        {
            await start.Task;
            for (int i = 0; i < 500; i++)
            {
                Assert.Equal(UiLayoutStatus.Ok, context.Layout(nodes, output, out count[0]));
                Assert.Equal(1000u, count[0]);
                Assert.Equal(new UiRect(998, 0, 1, 1, 0xdeadbeef, 999), output[^1]);
            }
        });
        Task collections = Task.Run(async () =>
        {
            await start.Task;
            for (int i = 0; i < 50; i++)
            {
                GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
            }
        });
        start.SetResult();
        await Task.WhenAll(calls, collections);
    }

    [Fact]
    public void LiveContextWorksAcrossCollections()
    {
        using RustUiContext context = new(Library);
        UiNode[] nodes = Row(100);
        UiRect[] output = new UiRect[nodes.Length];
        for (int i = 0; i < 3; i++)
        {
            Collect();
            Assert.Equal(UiLayoutStatus.Ok, context.Layout(nodes, output, out uint count));
            Assert.Equal(100u, count);
            Assert.Equal(new UiRect(98, 0, 1, 1, 0xdeadbeef, 99), output[^1]);
        }
    }

    [Fact]
    public void MissingExportsAndWrongVersionReleaseModuleImmediately()
    {
        foreach ((string name, Type expected) in new[] { ("lf_ui_missing_batch", typeof(EntryPointNotFoundException)),
                     ("lf_ui_wrong_abi", typeof(NotSupportedException)) })
        {
            string path = Path.Combine(FixtureDirectory, $"lib{name}.{Extension}");
            Assert.False(IsLoaded(path));
            IntPtr probe = NativeLibrary.Load(path);
            Assert.True(IsLoaded(path));
            NativeLibrary.Free(probe);
            Assert.False(IsLoaded(path));
            Exception error = Assert.Throws(expected, () => new RustUiContext(path));
            Assert.Contains(path, error.Message, StringComparison.Ordinal);
            Assert.False(IsLoaded(path));
        }
    }

    [Fact]
    public void MissingLaterContextExportsAlsoReleaseModule()
    {
        using FixtureWorkspace workspace = new();
        string marker = workspace.Marker;
        foreach ((string missing, string symbol) in new[]
                 { ("destroy", "lf_ui_context_destroy"), ("batch", "lf_ui_context_layout_batch") })
        {
            string path = BuildFixture(workspace, missing);
            Assert.False(IsLoaded(path));
            IntPtr probe = NativeLibrary.Load(path);
            Assert.True(IsLoaded(path));
            NativeLibrary.Free(probe);
            Assert.False(IsLoaded(path));
            EntryPointNotFoundException error = Assert.Throws<EntryPointNotFoundException>(() => new RustUiContext(path));
            Assert.Contains(symbol, error.Message, StringComparison.Ordinal);
            Assert.False(IsLoaded(path));
            Assert.False(File.Exists(marker));
        }
    }

    [Fact]
    public void SafeHandleDestroysBeforeModuleReleaseOnDisposeAndFinalization()
    {
        using FixtureWorkspace workspace = new();
        string marker = workspace.Marker;
        string path = BuildFixture(workspace);
        try
        {
            Assert.False(IsLoaded(path));
            IntPtr probe = NativeLibrary.Load(path);
            Assert.True(IsLoaded(path));
            NativeLibrary.Free(probe);
            Assert.False(IsLoaded(path));
            Assert.Throws<InvalidOperationException>(() => new RustUiContext(path, 9));
            Assert.False(IsLoaded(path));
            Assert.False(File.Exists(marker));
            using (RustUiContext context = new(path))
            {
                Assert.True(IsLoaded(path));
                context.Dispose();
                context.Dispose();
                Assert.Equal("destroyed", File.ReadAllText(marker));
                Assert.False(IsLoaded(path));
            }
            File.Delete(marker);
            WeakReference<RustUiContext> weak = Abandon(path);
            Collect();
            Assert.False(weak.TryGetTarget(out _));
            Assert.Equal("destroyed", File.ReadAllText(marker));
            Assert.False(IsLoaded(path));
        }
        finally
        {
            File.Delete(marker);
        }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference<RustUiContext> Abandon(string path)
    {
        RustUiContext context = new(path);
        Assert.True(IsLoaded(path));
        return new WeakReference<RustUiContext>(context);
    }

    private static void Collect()
    {
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
    }

    private static UiNode[] Row(int size)
    {
        UiNode[] nodes = new UiNode[size];
        nodes[0] = new UiNode(UiNode.ROOT, UiDirection.Row, size, 1, rgba: 0x12345678);
        nodes.AsSpan(1).Fill(new UiNode(0, UiDirection.Column, 1, 1, rgba: 0xdeadbeef));
        return nodes;
    }

    private static string Extension => OperatingSystem.IsMacOS() ? "dylib" : "so";

    private static string BuildFixture(FixtureWorkspace workspace, string? missing = null)
    {
        DirectoryInfo? directory = new(AppContext.BaseDirectory);
        while (directory is not null && !File.Exists(Path.Combine(directory.FullName, "LillyFrame.sln")))
        {
            directory = directory.Parent;
        }
        string source = Path.Combine(directory?.FullName ?? throw new InvalidOperationException("Repository missing."),
            "tests/LillyFrame.UI.Interop.Tests/NativeFixtures/reuse_fixture.rs");
        string path = workspace.LibraryPath(missing);
        ProcessStartInfo info = new("rustc") { RedirectStandardError = true, UseShellExecute = false };
        info.Environment["LILLYFRAME_REUSE_DESTROY_MARKER"] = workspace.Marker;
        info.ArgumentList.Add("--target");
        info.ArgumentList.Add(RustHost());
        if (missing is not null)
        {
            info.ArgumentList.Add("--cfg");
            info.ArgumentList.Add($"fixture_no_{missing}");
        }
        foreach (string argument in new[] { "--edition", "2024", "--crate-type", "cdylib", "-C", "panic=abort",
                     "--crate-name", "lf_ui_reuse_lifetime", source, "-o", path })
        {
            info.ArgumentList.Add(argument);
        }
        using Process process = Process.Start(info) ?? throw new InvalidOperationException("rustc could not start.");
        string error = process.StandardError.ReadToEnd();
        process.WaitForExit();
        Assert.True(process.ExitCode == 0, error);
        return path;
    }

    private static string RustHost()
    {
        ProcessStartInfo info = new("rustc")
        {
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
        };
        info.ArgumentList.Add("-vV");
        using Process process = Process.Start(info) ?? throw new InvalidOperationException("rustc could not start.");
        string output = process.StandardOutput.ReadToEnd();
        string error = process.StandardError.ReadToEnd();
        process.WaitForExit();
        Assert.True(process.ExitCode == 0, error);
        string? line = output.Split('\n').SingleOrDefault(item => item.StartsWith("host: ", StringComparison.Ordinal));
        string host = line?[6..].Trim() ?? throw new InvalidOperationException("rustc did not report its host.");
        if (host.Length == 0 || !host.All(character => char.IsAsciiLetterOrDigit(character)
                || character is '.' or '_' or '-'))
        {
            throw new InvalidOperationException("rustc reported an invalid host triple.");
        }
        return host;
    }

    // Every test owns a fresh build subdirectory. Delete only the names it created; never recursively
    // remove or overwrite files in the caller-supplied fixture directory.
    private sealed class FixtureWorkspace : IDisposable
    {
        private readonly string _directory;
        private readonly List<string> _libraries = [];

        public FixtureWorkspace()
        {
            if (!Path.IsPathFullyQualified(FixtureDirectory) || !Directory.Exists(FixtureDirectory))
            {
                throw new InvalidOperationException("The fixture build directory must exist and be absolute.");
            }
            // mktemp creates the directory exclusively, rather than checking then creating it.
            ProcessStartInfo info = new("mktemp")
            {
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
            };
            info.ArgumentList.Add("-d");
            info.ArgumentList.Add(Path.Combine(FixtureDirectory, "context-test.XXXXXXXX"));
            using Process process = Process.Start(info) ?? throw new InvalidOperationException("mktemp could not start.");
            string created = process.StandardOutput.ReadToEnd().TrimEnd('\r', '\n');
            string error = process.StandardError.ReadToEnd();
            process.WaitForExit();
            Assert.True(process.ExitCode == 0, error);
            _directory = Path.GetFullPath(created);
            if (Path.GetDirectoryName(_directory) != Path.TrimEndingDirectorySeparator(Path.GetFullPath(FixtureDirectory)))
            {
                throw new IOException("mktemp returned a directory outside the fixture build directory.");
            }
            Marker = Path.Combine(_directory, "destroy-marker");
        }

        public string Marker { get; }

        public string LibraryPath(string? missing)
        {
            string path = Path.Combine(_directory, $"liblf_ui_reuse_lifetime_{missing ?? "full"}.{Extension}");
            if (Path.Exists(path))
            {
                throw new IOException($"Fixture output already exists: {path}");
            }
            _libraries.Add(path);
            return path;
        }

        public void Dispose()
        {
            File.Delete(Marker);
            foreach (string library in _libraries)
            {
                File.Delete(library);
            }
            Directory.Delete(_directory);
        }
    }

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate IntPtr DlOpen([MarshalAs(UnmanagedType.LPUTF8Str)] string path, int flags);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int DlClose(IntPtr handle);

    private static bool IsLoaded(string path)
    {
        int flags = 1 | (OperatingSystem.IsMacOS() ? 0x10 : 0x4);
        IntPtr scope = NativeLibrary.GetMainProgramHandle();
        bool free = false;
        if (!NativeLibrary.TryGetExport(scope, "dlopen", out IntPtr open))
        {
            scope = NativeLibrary.Load("libdl.so.2");
            free = true;
            open = NativeLibrary.GetExport(scope, "dlopen");
        }
        try
        {
            IntPtr handle = Marshal.GetDelegateForFunctionPointer<DlOpen>(open)(path, flags);
            if (handle == IntPtr.Zero) { return false; }
            Assert.Equal(0, Marshal.GetDelegateForFunctionPointer<DlClose>(NativeLibrary.GetExport(scope, "dlclose"))(handle));
            return true;
        }
        finally
        {
            if (free) { NativeLibrary.Free(scope); }
        }
    }
}
